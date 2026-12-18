# J2 (terminal) : reconnaissance

Date : 2026-12-18. Branche `j1-design`. Recherche en lecture seule : aucun code du dépôt modifié, rien compilé ni exécuté.
Les conclusions tirées de la lecture du code, non vérifiées par exécution, sont marquées **(déduit)**.

Conventions de chemins :
- `R` = registre cargo (`~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f`). `alacritty_terminal-0.26.0` et `vte-0.15.0` n'y étaient pas ; ils ont été téléchargés par `cargo fetch` dans un projet jetable hors dépôt (aucun fichier Cargo du dépôt touché).
- `orca:<chemin>@aa011193` = clone superficiel d'Orca (MIT) du 2026-12-17, conservé dans le dossier de travail de la session. Les sources d'Orca ne sont **pas** sous `~/projects` ni `~/VM` ; seul ce clone existe.
- Les chemins sans préfixe sont relatifs à la racine du dépôt Nyris.

Licences : seules des sources Apache-2.0 (gpui, gpui_platform_macos, gpui-component, alacritty_terminal, vte) et MIT (Orca) ont été lues. Les crates `terminal` et `terminal_view` de Zed (GPL) n'ont pas été ouvertes.

---

## 0. L'essentiel

1. **Trou n°1 : l'écran principal n'est plus lisible en alt-screen.** Dans `alacritty_terminal` 0.26, `Term::inactive_grid` est privé, sans accesseur (`term/mod.rs:287`). Tant que `ALT_SCREEN` est actif (vim, less, htop, tmux), le tampon principal et tout son historique sont inaccessibles par l'API publique. `swap_alt()` (public, `term/mod.rs:714-733`) n'est pas un contournement propre (voir §2.4).
2. **J0 ne contient aucun terminal** : le `nyris-pty-host` répond seulement à `Ping` (`crates/nyris-pty-host/src/main.rs:12-21`), le démon n'a ni session ni émulateur, `proto/` n'a aucun message de terminal, le CLI n'a pas de verbe terminal.
3. **Le protocole J0 est en requête/réponse stricte** : la connexion cliente (`crates/nyris-runtime/src/client.rs:126-168`), la boucle `serve` du démon (`crates/nyris-daemon/src/server.rs:225-262`) et le ping du pty-host (`crates/nyris-daemon/src/pty_host.rs:56-82`) échouent ou ferment la connexion à la première trame de flux. Un lecteur et un écrivain séparés, avec démultiplexage, sont un prérequis.
4. **Le pty-host est un enfant stdio du démon** (`kill_on_drop(true)`, sort à l'EOF de stdin) : les shells meurent avec le démon. Le handover d'Orca suppose un hôte détaché avec son propre socket (`orca:native/orca-terminal-host/README.md`). Décision de périmètre à prendre (§7).
5. **GPUI** fournit tout le nécessaire pour une grille (`shape_line` avec `force_width`, `paint_quad`, `Element`, `EntityInputHandler`), et `gpui-kit` / `gpui-component` n'ont **aucun** élément terminal. Il faut écrire l'élément.
6. **Thème** : `nyris-ui` n'a pas de palette ANSI (6 couleurs `base.*`, ni noir, ni blanc, ni vives). La police mono embarquée n'a ni gras ni italique.
7. **Habitudes d'Orca** relevées dans la base vivante : SF Mono 14 / 500, interligne 1, curseur bloc clignotant, 5000 lignes d'historique, thème sombre **One Dark** (et non Ghostty Default comme dit la note du vault), clair Tango.

---

## 1. Ce que J0 a déjà posé pour les terminaux

### 1.1 Inventaire

| Élément | État | Preuve |
|---|---|---|
| `nyris-pty-host` | Binaire de 22 lignes : lit des `PtyHostFrame` sur stdin, répond `Pong` au `Ping`, sort à l'EOF. Aucun PTY, ni `libc` dans ses dépendances (seulement `nyris-protocol` et `tokio`). | `crates/nyris-pty-host/src/main.rs:1-22`, `crates/nyris-pty-host/Cargo.toml` |
| Lancement du pty-host | Enfant du démon, stdin/stdout en tubes, `stderr` jeté, `kill_on_drop(true)`. `stop()` ferme stdin puis `kill` après 2 s. | `crates/nyris-daemon/src/pty_host.rs:38-54`, `:84-90` |
| Santé du pty-host | `alive()` envoie un `Ping` et lit **la trame suivante** ; tout autre chose que le `Pong` du bon nonce (ou un délai > 1 s) condamne le pty-host pour la vie du démon (commentaire `ponytail:`). | `crates/nyris-daemon/src/pty_host.rs:56-82`, note du vault « dette technique reportée de J0 » (« Avant J2 : ping raté ») |
| Démon | Une table de connexions, deux méthodes (`GetStatus`, `Shutdown`). Aucune session, aucun `Term`, aucun `alacritty_terminal`. `pty_host` est un `Mutex<PtyHost>` dans `State`. | `crates/nyris-daemon/src/server.rs:63-69`, `:247-257`, `crates/nyris-daemon/Cargo.toml` (pas de dépendance VT) |
| Base SQLite | Migration 0001 : `meta` et `devices`. Aucune table de terminal. | `crates/nyris-daemon/migrations/0001_init.sql:1-9`, `crates/nyris-daemon/src/db.rs:8` |
| Protocole | `Envelope` (Hello, HelloAck, HelloRejected, Request, Response, Event, StreamData). `Request` : `GetStatus`, `Shutdown`. `Event` : `ShuttingDown`. **`StreamData { stream_id, seq, data }` existe déjà** mais n'est lu ni écrit nulle part. `capabilities` est vide des deux côtés. `Status.pty_host_alive`. | `proto/nyris/v1/daemon.proto:3-14`, `:39`, `:59`, `:62`, `crates/nyris-daemon/src/server.rs:210` |
| Protocole pty-host | `Ping` et `Pong` seulement. | `proto/nyris/v1/pty_host.proto:1-6` |
| Tramage | `u32` BE + protobuf, 16 MiB max, `PROTOCOL_VERSION = 1`. `read_frame` n'est **pas annulable** en cours de trame (préfixe, puis corps) : la règle R14 impose de ne plus relire après un abandon. | `crates/nyris-protocol/src/lib.rs:13-16`, `crates/nyris-protocol/src/frame.rs:40-67` |
| CLI | `nyris status [--json]` (affiche `pty_host_alive`) et `nyris daemon stop`. | `crates/nyris-cli/src/main.rs:30-49`, `:77-100` |
| App | Une fenêtre, une connexion unique consommée par `conn.closed()` qui **jette toute trame** autre que `ShuttingDown`. La zone principale est un état vide (« Rien d'ouvert pour l'instant »). Contexte de clavier `Workspace`, région `Main` pour F6. | `crates/nyris-app/src/shell.rs:129-170`, `:227-263`, `:332-355`, `crates/nyris-runtime/src/client.rs:108-122` |
| Démon détaché de l'app | Oui : `spawn_detached` (`setsid` sous Unix, `DETACHED_PROCESS` sous Windows). Fermer l'app ne tue donc pas le démon. | `crates/nyris-runtime/src/client.rs:351-390`, `crates/nyris-app/src/main.rs:83-90` |
| Thème | `atelier.json` : `mono_font.family = JetBrains Mono`, `mono_font.size = 12`, six couleurs `base.*` (rouge, vert, jaune, bleu, magenta, cyan). Ni noir, ni blanc, ni variantes vives, ni clé de palette de terminal. | `crates/nyris-ui/themes/atelier.json:10-11`, `:52-57`, `:145-150` |
| Polices embarquées | Geist (3 graisses), JetBrains Mono **Regular et Medium seulement** (ni Bold, ni Italic). SF Mono n'est pas embarquée. | `crates/nyris-ui/src/fonts.rs:8-12` |
| Icône | `IconName::Terminal` chargée. | `crates/nyris-ui/src/assets.rs:14`, `:66` |

### 1.2 Écarts à combler pour « ouvrir un shell dans un dossier, le voir, taper, redimensionner, survivre au redémarrage de l'app »

Chaîne cible : app → démon → pty-host → shell.

**A. nyris-pty-host (PTY réels)**
- Reprendre d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », aucun en-tête par fichier, `publish = false`) : `unix_pty.rs` (826 lignes, fork/exec sans allocation après `fork`), `windows_conpty.rs` (1210), `process_inspect.rs` (509), `pty_session.rs` (1934), idée de `wire.rs` (152). Total de la crate : 7675 lignes ; dépendances `serde`, `serde_json`, `libc` seulement (`orca:native/orca-terminal-host/Cargo.toml`).
- Remplacer son fil JSON (`CMD_JSON`, `CMD_WRITE`, `EVT_DATA`, `orca:native/orca-terminal-host/README.md` section « Wire Protocol ») par des messages `PtyHostFrame` protobuf : `Spawn`, `Write`, `Resize`, `Pause`/`Resume`, `Kill`/`Signal`, `Dispose`, `Inspect` ; événements `Data`, `Exit`, `InputClosed`.
- Ajouter à `nyris-pty-host` les dépendances `libc` (Unix) et `windows-sys` (Windows) ; elles sont déjà dans `[workspace.dependencies]` (`Cargo.toml` racine).
- Règles d'Orca à garder : pas d'émulation VT dans l'hôte, écritures bornées (16 MiB) sur un thread dédié avec maîtres `O_NONBLOCK`, `IUTF8`, pause/reprise de la lecture pour la contre-pression (`orca:native/orca-terminal-host/README.md`, section « What It Does »).

**B. Protocole (`nyris-protocol`)**
- Requêtes : créer un terminal (`cwd`, shell, arguments, environnement, `cols`, `rows`), lister, s'attacher (`terminal_id`, `cols`, `rows`) → réponse portant `stream_id` et l'instantané, écrire (octets d'entrée), redimensionner, fermer/tuer.
- Événements : sortie du processus, titre, cwd, cloche, `DataGap`, fermeture du flux.
- Flux : réutiliser `StreamData { stream_id, seq, data }` pour la sortie ; l'instantané peut dépasser 16 MiB sur un historique dense, donc le découper en morceaux (Orca : `orca:src/main/daemon/history/seed-transfer/terminal-history-seed-chunks.ts`).
- Capacités : première ligne publiée dans `HelloAck.capabilities` (aujourd'hui vide). Règle du spec §6 et cicatrice d'Orca n°13 : tout changement de comportement du fil est un bump de version ou une capacité, jamais silencieux.

**C. Démon**
- Table de sessions (UUIDv7), un `Term` + un `Processor` par terminal, boucle `pty-host → émulateur → diffusion aux clients abonnés` avec numéro de séquence, contre-pression par session (seuils d'Orca : 256 KiB / 128 KiB par session, 4 MiB / 1 MiB globaux, `docs/research/2026-12-17-orca-demon-relay.md:80-87`).
- Un écrivain par connexion (canal sortant) et un lecteur : la boucle `serve` actuelle traite une requête à la fois dans une seule tâche et ferme la connexion sur toute trame qui n'est pas une `Request` (`crates/nyris-daemon/src/server.rs:238-241`).
- `PtyHost::alive` doit cesser de lire « la trame suivante » : dès que la sortie transite sur le même tube, un `Data` entre le `Ping` et le `Pong` ferait déclarer le pty-host mort (`crates/nyris-daemon/src/pty_host.rs:66-82`). Il faut un démultiplexeur sur le tube du pty-host.
- Migration SQLite 0002 (table des terminaux : identifiant, cwd, shell, dimensions, dates de création et de fin, code de sortie) ; journal et points de reprise dans des fichiers, hors SQLite (spec §7).
- Politique d'environnement : le démon hérite aujourd'hui de **tout** l'environnement du premier client (note du vault « Avant J2 : Environnement du démon »). À décider avant de lancer des shells (voir §6).

**D. Client partagé (`nyris-runtime`)**
- `Connection` (`crates/nyris-runtime/src/client.rs:70-75`) possède un `Stream` et fait `call()` = écrire puis lire jusqu'à la réponse, en traitant toute autre trame comme une erreur (`:157`) ; `closed()` en jette toutes les autres (`:108-122`). Il faut lecteur et écrivain séparés (`into_split`), démultiplexage par `id` de réponse et par `stream_id`, et une API d'abonnement à un flux.
- Reprise après coupure : se reconnecter, s'attacher de nouveau, appliquer l'instantané, puis les trames de `seq` supérieure.

**E. App**
- Un élément GPUI de grille (§3), un `Entity` par terminal, branché sur la région `Main` ; en J2 un seul terminal visible suffit (onglets et splits viennent en J4, mais la liste J2 réclame déjà les splits : `docs/features.md:98`).
- Entrée clavier / IME / souris / défilement (§3.3-3.4), réglages (police, taille, curseur, historique), commande de palette « Nouveau terminal ».
- La zone `Main` doit passer le focus au terminal et laisser passer les raccourcis de l'app (politique à choisir, §6).

**F. CLI (optionnel mais utile aux tests)**
- `nyris terminal new|list|send|read` : permet des tests d'intégration sans interface graphique (équivalent du `orca terminal …` de la skill `orca-cli`).

**G. Thème et polices**
- Palette ANSI 16 + curseur + sélection par thème ; Orca la définit en TypeScript MIT (`orca:src/shared/terminal-themes/popular-dark-core.ts`, par exemple « One Dark » `:28-51`), donc réutilisable avec mention dans `THIRD_PARTY_NOTICES.md`.
- Gras et italique de la police mono ; SF Mono via lookup système par nom.

---

## 2. `alacritty_terminal` 0.26.0

### 2.1 Licence, version, dépendances

- `alacritty_terminal` 0.26.0 : licence **Apache-2.0** (`R/alacritty_terminal-0.26.0/Cargo.toml`, `LICENSE-APACHE` présent), `edition = "2024"`, `rust-version = "1.85.0"` (le dépôt épingle 1.100.1, `rust-toolchain.toml`). Feature `serde` par défaut.
- `vte` 0.15.0 : `Apache-2.0 OR MIT`, `rust-version = "1.62.1"` (`R/vte-0.15.0/Cargo.toml:14,41`). `alacritty_terminal` le ré-exporte (`src/lib.rs:20`, `pub use vte`).
- Dépendances tirées : `base64`, `bitflags`, `home`, `libc`, `log`, `parking_lot`, `polling`, `regex-automata`, `serde`, plus `rustix-openpty`, `signal-hook`, `miow`, `windows-sys` pour son module `tty` que Nyris n'utilisera pas (le démon ne possède pas les PTY).
- Une mention dans `THIRD_PARTY_NOTICES.md` est nécessaire pour les deux crates.

### 2.2 Alimenter l'émulateur

```text
let mut term = Term::new(Config { scrolling_history, kitty_keyboard: true, .. }, &dimensions, listener);
let mut processor: vte::ansi::Processor = Processor::new();   // StdSyncHandler par défaut
processor.advance(&mut term, bytes);                           // &[u8], UTF-8 coupé accepté
```

- `Term::new<D: Dimensions>(config, &dimensions, event_proxy)` (`term/mod.rs:410`). `Processor::advance<H: Handler>(&mut self, &mut H, &[u8])` (`R/vte-0.15.0/src/ansi.rs:298`). Le parseur garde son état d'une trame à l'autre.
- `Config` (`term/mod.rs:334-370`) : `scrolling_history` (défaut **10000**, Orca : 5000), `default_cursor_style`, `kitty_keyboard` (défaut **`false`** : `term/mod.rs:350`, `:1276-1324` ignorent les séquences kitty tant qu'il est faux), `osc52` (défaut `OnlyCopy`), `semantic_escape_chars`.
- `T: EventListener` reçoit les `Event` (`src/event.rs:12-58`) : `Title`, `ResetTitle`, `ClipboardStore`, `ClipboardLoad`, `ColorRequest`, `PtyWrite`, `TextAreaSizeRequest`, `CursorBlinkingChange`, `Wakeup`, `Bell`, `Exit`, `ChildExit`. Les réponses aux requêtes du terminal (DA, DSR, DECRQM, couleurs, taille) sortent par `Event::PtyWrite` (`term/mod.rs:1262-1342`, `:2090`, `:2147`, `:2270`).
- **Synchronized updates (mode 2026)** : le `Processor` retient les octets d'une mise à jour synchronisée jusqu'à 150 ms ou 2 Mio (`vte ansi.rs:36`, `:39`, `:375`). L'hôte doit surveiller `processor.sync_timeout()` (`:292`) et appeler `stop_sync` à l'échéance (`:315`). **Avant tout instantané**, appeler `stop_sync`, sinon le numéro de séquence compte des octets que la grille ne montre pas encore (déduit).
- `Term::resize(Dimensions)` (`term/mod.rs:655`) refait le reflow du tampon principal, réinitialise la région de défilement (`:701`) et recrée les tabulations si le nombre de colonnes change (`:681-686`).
- Sécurité : le parseur ne gère ni DCS (sixel, passthrough tmux, XTGETTCAP : `vte ansi.rs:1311-1327`, `hook`/`put`/`unhook` journalisent « unhandled »), ni APC (kitty graphics), ni OSC 1337 (images iTerm). Les images en ligne (`docs/features.md:102`) exigent un scanner d'octets parallèle (déduit).

### 2.3 Lire l'état

| Besoin | API | Réf. |
|---|---|---|
| Cellules visibles + position | `term.renderable_content()` → `display_iter`, `cursor`, `display_offset`, `colors`, `mode`, `selection` | `term/mod.rs:637`, `:2393-2412` |
| Grille brute, historique compris | `term.grid()` / `grid_mut()` ; indexation `grid[Line][Column]`, lignes négatives = historique ; `history_size()`, `screen_lines()`, `columns()` | `term/mod.rs:645-653`, `grid/mod.rs:486-520` |
| Cellule | `Cell { c: char, fg: Color, bg: Color, flags: Flags, extra: Option<Arc<CellExtra>> }`, 24 octets | `term/cell.rs:134`, `:139-145`, test de taille `:303` |
| Attributs | `Flags` (16 bits) : INVERSE, BOLD, ITALIC, UNDERLINE, WRAPLINE, WIDE_CHAR, WIDE_CHAR_SPACER, DIM, HIDDEN, STRIKEOUT, LEADING_WIDE_CHAR_SPACER, DOUBLE_UNDERLINE, UNDERCURL, DOTTED_UNDERLINE, DASHED_UNDERLINE | `term/cell.rs:15-36` |
| Extra rare | `zerowidth()`, `underline_color()`, `hyperlink()` (OSC 8) | `term/cell.rs:125-130`, `:160-190` |
| Curseur | `grid().cursor` et `grid().saved_cursor` (champs **publics**) : `point`, `template` (stylo), `charsets`, `input_needs_wrap` ; forme/visibilité dans `RenderableCursor` ; `cursor_style()` | `grid/mod.rs:34-53`, `term/mod.rs:942`, `:2365-2390` |
| Modes | `term.mode()` → `TermMode` (bitflags 23 bits) : SHOW_CURSOR, APP_CURSOR, APP_KEYPAD, MOUSE_REPORT_CLICK/MOTION/DRAG, SGR_MOUSE, UTF8_MOUSE, BRACKETED_PASTE, FOCUS_IN_OUT, ALT_SCREEN, LINE_WRAP, ORIGIN, INSERT, LINE_FEED_NEW_LINE, ALTERNATE_SCROLL, URGENCY_HINTS, et les 5 bits kitty | `term/mod.rs:53-88`, `:709` |
| Couleurs dynamiques | `term.colors()` : 269 entrées `Option<Rgb>` (OSC 4, 10, 11, 12) | `term/mod.rs:952`, `term/color.rs:7-27` |
| Dommages | `term.damage()` → `TermDamage::Full` ou `Partial(itérateur de LineDamageBounds)`, puis `reset_damage()` | `term/mod.rs:178-187`, `:458`, `:489` |
| Sélection / recherche | `term.selection: Option<Selection>`, `selection_to_string()`, `RegexSearch`, `search_next`, `regex_search_left/right` | `selection.rs:93,119`, `term/mod.rs:529`, `term/search.rs:25,121,228,244` |
| Défilement | `term.scroll_display(Scroll::{Delta, PageUp, PageDown, Top, Bottom})` | `term/mod.rs:389`, `grid/mod.rs:73` |
| Titre | **non lisible** : à suivre via `Event::Title` / `ResetTitle`. `set_options` ré-émet le titre courant (`term/mod.rs:499-510`) | voir §2.4 |

`Grid<T>` dérive `Serialize`/`Deserialize` **mais saute `cursor` et `saved_cursor`** (`#[serde(skip)]`, `grid/mod.rs:109-117`) ; le format est de plus lié aux structures internes d'alacritty (`Storage` avec `zero`, `visible_lines`). Ce n'est pas une base de contrat protobuf que Kotlin et Swift devraient lire (déduit).

### 2.4 Ce qu'on peut et ne peut pas capturer pour un instantané

**Constat principal** : `inactive_grid: Grid<Cell>` est privé (`term/mod.rs:287`), sans getter ni `pub fn` qui l'expose (recherche exhaustive : lignes 287, 416, 426, 513, 678, 717, 723, 731, 1837, 1842, toutes internes). En alt-screen, le tampon **principal et son historique** vivent dans `inactive_grid` et sont donc illisibles par l'API publique. Orca contourne ce cas en capturant le tampon normal à part (`scrollbackAnsi` : `orca:src/main/daemon/protocol/terminal-snapshot.ts`, champ commenté « Normal buffer captured separately while snapshotAnsi holds an alternate buffer »).

`swap_alt()` n'est pas un contournement propre. Trace de `term/mod.rs:714-733`, démarrée en alt-screen :
1. Premier appel (mode `ALT_SCREEN` actif) : saute le bloc d'initialisation, échange les piles de modes clavier et les grilles, bascule le bit. Le tampon principal devient `grid()`.
2. Lecture de `grid()` : possible.
3. Second appel pour revenir (mode `ALT_SCREEN` absent) : exécute le bloc « entrée en alt » : écrase le curseur de la grille alt par celui du principal (`:717`), écrase `saved_cursor` du principal (`:720`), et **efface la grille alt** (`inactive_grid.reset_region(..)`, `:723`).
Un clone préalable de `grid()` (`Grid: Clone`, curseurs publics inclus) permettrait de réécrire `*term.grid_mut() = clone`, mais le `saved_cursor` du principal reste perdu et le `Term` vivant est muté pendant la capture. Non recommandé (déduit).

Tableau des états :

| État | Lisible ? | Comment | Restaurable ? |
|---|---|---|---|
| Cellules de la grille active, historique compris, drapeaux, couleurs, zéro-largeur, lien OSC 8, couleur de soulignement | Oui | `grid()` | Oui : `grid_mut()` + indexation, ou re-jeu ANSI (déduit) |
| Tampon principal **pendant** l'alt-screen | **Non** | `inactive_grid` privé | Via re-jeu ANSI seulement |
| Curseur actif et `saved_cursor`, stylo (`template`), jeux de caractères G0-G3 du curseur, `input_needs_wrap` | Oui | champs publics `grid().cursor` / `saved_cursor` (du **tampon actif** seulement) | Oui : champs publics modifiables |
| `TermMode` (souris, SGR, collage encadré, curseur applicatif, pavé applicatif, origine, insertion, wrap, focus, bits kitty courants) | Oui | `mode()` | Oui, en rejouant `set_private_mode` / `set_mode` (méthodes publiques du trait `Handler` implémenté par `Term`) |
| Couleurs dynamiques OSC 4/10/11/12 | Oui | `colors()` | Oui (`Handler::set_color`) |
| Forme du curseur (DECSCUSR) | Oui | `cursor_style()` | Oui (`Handler::set_cursor_style`) |
| Titre | **Non** (champ `title` privé, `term/mod.rs:313`) | suivi côté hôte via `Event::Title` / `ResetTitle` | Oui (`Handler::set_title`) |
| Pile de titres (`push_title`) | **Non** (`title_stack` privé, `:316`) | suivi manuel impossible sans wrapper | Perdue |
| Tabulations | **Non** (`tabs: TabStops` privé, `:2323`, sans getter) | à reconstruire : défaut tous les 8 si jamais modifiées | Défaut seulement, sauf suivi par wrapper de `set_horizontal_tabstop` / `clear_tabs` |
| Région de défilement DECSTBM | **Non** (`scroll_region` privé) | suivi par wrapper de `set_scrolling_region` | Oui si suivie (`Handler::set_scrolling_region`) |
| Jeu de caractères actif GL / SO-SI (`active_charset`) | **Non** (privé) | wrapper | Oui si suivi (`Handler::set_active_charset`) |
| Pile des modes clavier kitty et sa jumelle inactive | **Non** (`keyboard_mode_stack`, `inactive_keyboard_mode_stack`, privés) ; seuls les 5 bits du sommet sont dans `mode()` | wrapper de `push_keyboard_mode` / `pop_keyboard_modes` | Le sommet seulement, sans la pile |
| État du parseur `vte` (séquence d'échappement interrompue) | **Non** (privé à `Processor`) | scanner d'octets parallèle (Orca : `pendingEscapeTailAnsi`) | Oui avec scanner |
| Tampon de mise à jour synchronisée | Partiellement | `sync_timeout()`, `sync_bytes_count()` (`vte ansi.rs:362`) | À vider via `stop_sync` avant l'instantané |
| cwd (OSC 7) et repères de shell (OSC 133) | **Non géré par `vte`** : le dispatch OSC n'a que 0/2, 4, 8, 10-12, 22, 50, 52, 104, 110-112 (`vte ansi.rs:1350-1521`) | scanner d'octets parallèle (Orca : `orca:src/main/daemon/emulation/terminal-osc-cwd-title-scanner.ts`) ou inspection du processus (macOS : `libproc`, repris dans `process_inspect.rs`) | Méta-donnée du démon, pas de l'émulateur |
| Images en ligne (sixel, iTerm, kitty) | Non gérées | — | — |
| Sélection, curseur vi, focus | Publics (`selection`, `vi_mode_cursor`, `is_focused`) mais état de **vue**, pas de session | — | Hors instantané |

Conséquence : **restaurer est facile, lire est incomplet**. `Term` implémente le trait public `vte::ansi::Handler` (`vte ansi.rs:495-732`) ; un client peut donc reconstruire l'état en appelant `set_private_mode`, `set_scrolling_region`, `set_horizontal_tabstop`, `configure_charset`, `push_keyboard_mode`, `set_title`, etc., ou en rejouant des séquences ANSI. Ce qui manque, ce sont les accesseurs en lecture.

### 2.5 Options pour fermer l'écart (sans trancher)

**(a) Petit fork d'`alacritty_terminal` avec accesseurs en lecture** (grille inactive, `tabs`, `scroll_region`, `active_charset`, `title`, `title_stack`, piles clavier).
- Pour : instantané exact, une seule source de vérité, pas de duplication d'état.
- Contre : dépendance git à porter à chaque montée de version. Les recherches du 2026-12-17 notent que Zed épingle déjà un fork d'alacritty et qu'ELYTerminal (MIT) fork alacritty et vte (`docs/research/2026-12-17-stack-rust.md:103-105`, non revérifié ici).

**(b) Enveloppe `Handler`** : un type qui implémente `vte::ansi::Handler` en déléguant à `Term` et en enregistrant l'état privé au passage (région de défilement, tabulations, charset actif, titre et pile, pile clavier), et qui **clone le tampon principal à l'entrée en alt-screen** (mode 1049).
- Pour : pas de fork, tout le code est à nous.
- Contre : le trait `Handler` compte 75 méthodes à déléguer (`vte ansi.rs:495-732`) ; le clone du principal coûte environ 24 Mo à 5000 lignes × 200 colonnes (24 octets par cellule, `term/cell.rs:303`) pendant toute la durée de l'alt-screen ; un `Term::resize` pendant l'alt-screen rend la copie périmée, il faut lui appliquer `Grid::resize(true, lignes, colonnes)` (public : `grid/resize.rs:14`) (déduit).

**(c) Repli prévu par le spec : `libghostty-vt`** (MIT/Apache, jeune, demande Zig, `docs/research/2026-12-17-stack-rust.md:107-110`). Non étudié ici.

### 2.6 Format d'instantané : deux familles

- **Instantané structuré** (grille de lignes en séquences d'attributs, plus métadonnées) : test et « golden files » faciles, fidélité explicite (largeur, `WRAPLINE`), restauration dans un `Term` par `grid_mut()` + appels `Handler`. Le spec §8 le prévoit (« format à nous »). Un client mobile sans émulateur peut le rendre directement.
- **Instantané ANSI** (comme Orca : `snapshotAnsi`, `scrollbackAnsi`, `rehydrateSequences`, `frameRestoreAnsi`, `orca:src/main/daemon/protocol/terminal-snapshot.ts`) : n'importe quel émulateur l'avale (SwiftTerm sur iOS, Termux sur Android, d'après les recherches du 2026-12-17). Il faut écrire un sérialiseur grille → ANSI, car alacritty n'en a pas (spec §8). Les deux familles dépendent du même accès en lecture de §2.4.
- Les deux sont compatibles : le sérialiseur ANSI peut être une fonction de l'instantané structuré (déduit).
- Contenu minimal à embarquer, d'après la liste des modes d'Orca (`orca:src/main/daemon/protocol/terminal-modes.ts`) et §2.4 : `cols`, `rows`, nombre de lignes d'historique, tampon actif, **tampon principal séparé si alt-screen**, curseur, `saved_cursor`, `TermMode` brut, souris SGR « pixels » (mode 1016, non géré par alacritty : aucun bit correspondant dans `TermMode`), drapeaux clavier kitty, `modifyOtherKeys` (non géré non plus), titre, cwd (suivi par le démon), couleurs dynamiques, région de défilement, charset actif, `seq`, liens OSC 8, queue d'échappement partielle.

### 2.7 Pièges aux frontières d'un instantané

1. **Mise à jour synchronisée** (`Processor` retient jusqu'à 150 ms) : voir §2.2.
2. **Séquence d'échappement coupée à la frontière** : l'état du parseur est privé ; si le démon prend l'instantané au milieu d'une séquence, le client, qui repart à zéro, interprétera mal la suite. Orca conserve `pendingEscapeTailAnsi` « restored last » (`orca:src/main/daemon/history/restoration/terminal-checkpoint-serializer.ts:23-25`, `:202`). Variante : ne prendre l'instantané qu'à une frontière où le parseur est au repos (scanner d'octets léger côté démon).
3. **Réponses du terminal pendant un re-jeu** : un re-jeu (restauration à froid, instantané appliqué à un `Term` neuf) ne doit jamais renvoyer de `PtyWrite` au PTY. Orca réserve les réponses aux écritures « live » (`orca:src/main/daemon/emulation/headless-emulator.ts:45`, `:54-55`, option `forwardQueryReplies`, commentaire « seed, hydration and snapshot writes must never reply »). Dans Nyris : jeter les `Event::PtyWrite` d'un `Term` en restauration.
4. **Qui répond aux requêtes (DA1, DSR 5n/6n, OSC 10/11, XTWINOPS) quand plusieurs émulateurs lisent les mêmes octets ?** Le démon n'a pas les couleurs du thème ni les dimensions en pixels ; l'app oui, mais peut être fermée alors qu'un agent attend la réponse. Orca répond côté client quand il y en a un (« terminalModelQueryAuthority » dans les réglages) et a un répondeur DA au démarrage côté démon (`orca:src/main/daemon/emulation/startup-device-attributes-responder.ts`). Décision à prendre (§6, risque 6).
5. **Redimensionnement** : le journal doit enregistrer les `Resize` entre les blocs d'octets (trame `RESIZE` d'OCKL), sinon un re-jeu reflue différemment.

---

## 3. Rendre une grille de terminal dans GPUI 0.3.0

Toutes les références sont des sources Apache-2.0 : `R/gpui-0.3.0/src`, `R/gpui_platform_macos-0.3.0/src`, `R/gpui-component-1.0.0/src`.

### 3.1 Primitives

| Besoin | Primitive | Réf. |
|---|---|---|
| Élément personnalisé | `trait Element` : `request_layout`, `prepaint`, `paint` | `element.rs:53-106` |
| Dessin rapide sans type dédié | `canvas(prepaint, paint)` : deux `FnOnce + 'static`, ne peut pas emprunter la vue (déduit) | `elements/canvas.rs:10-19` |
| Fond d'un rectangle | `window.paint_quad(fill(bounds, couleur))` ; `outline(...)` pour un curseur creux ; les bornes sont alignées sur les pixels physiques | `window.rs:5493-5516`, `:8867`, `:8879` |
| Ligne de texte | `window.text_system().shape_line(text: SharedString, font_size, &[TextRun], force_width: Option<Pixels>)` → `ShapedLine`, **une seule ligne sans `\n`** | `text_system.rs:784-826` |
| Cellules calées | `force_width = Some(largeur_de_cellule)` : place chaque glyphe de base en `n × force_width` et laisse les marques de largeur nulle collées à leur base (`apply_force_width_to_layout`) | `text_system/line_layout.rs:958-982` |
| Styles par plage | `TextRun { len (octets UTF-8), font, color, background_color, underline, strikethrough }` | `text_system.rs:1186-1200` |
| Peindre | `ShapedLine::paint(origin, line_height, TextAlign, align_width, window, cx)` et `paint_background(...)` (fonds des `TextRun`) | `text_system/line.rs:107`, `:158` |
| Souligné, barré | `window.paint_underline`, `paint_strikethrough`, `UnderlineStyle` (ondulé possible) | `window.rs:5623`, `:5637` |
| Redessiner | `cx.notify()` de la vue ; `window.request_animation_frame()` pour le clignotement du curseur | `window.rs:3389` |
| Curseur de souris | `window.set_cursor_style(style, &hitbox)` | `window.rs:4936` |

Piste de rendu (déduit) : une `ShapedLine` par ligne de l'écran, **un `TextRun` par plage de cellules de même style** ; fonds fusionnés par plages horizontales en `paint_quad` (ou `TextRun.background_color` + `paint_background`) ; curseur et sélection en dernier. Les dommages d'alacritty (`TermDamage`) servent à n'invalider que les lignes changées dans un cache de `ShapedLine` propre à la vue. Le cache de mise en page de GPUI est déjà clé sur le texte, les runs et `force_width` (`line_layout.rs:1002-1037`).

### 3.2 Métriques d'une cellule monospace

- Le moteur de texte de l'`App` (`cx.text_system()`, type `TextSystem`) porte `advance(font_id, size, 'm')`, `em_advance`, `ch_advance`, `ascent`, `descent` (`text_system.rs:406`, `:444`, `:458`, `:480`, `:486`) ; le `WindowTextSystem` de la fenêtre n'expose que `layout_width`, `em_layout_width`, `ascent`, `descent`, `shape_line` (`:736-741`, `:784`, `:1020`, `:1037`). Il faut `resolve_font(&Font)` pour obtenir le `FontId` (`:354`).
- Largeur de cellule = `advance('m').width` (ou `'0'`) pour la police et la taille choisies. Hauteur = `(ascent + descent) × facteur d'interligne` (Orca : 1,0). `baseline_offset(font_id, size, line_height)` donne le calage vertical (`:491`).
- Les quads sont alignés sur les pixels de l'écran (`paint_quad` appelle `snap_bounds`, `window.rs:5495`) alors que `force_width` place les glyphes à `n × cell_w` sans arrondi. Une largeur de cellule fractionnaire risque donc des coutures d'un pixel entre fonds ; la pratique courante est d'arrondir la largeur au pixel physique (`(w × scale).round() / scale`) (déduit).
- Dimensions du PTY : `cols = floor(largeur_utile / cell_w)`, `rows = floor(hauteur_utile / cell_h)`, avec `window.scale_factor()` (`window.rs:3818`).

### 3.3 Entrée clavier et IME

**Chemin des touches sur macOS** (`R/gpui_platform_macos-0.3.0/src/window.rs:2980-3130`), résumé :
- Touche imprimable sans Ctrl, Fonction ni Cmd (`key_char` non nul) : GPUI appelle d'abord le rappel d'événement (liaisons de touches et `on_key_down`). Si rien n'a arrêté la propagation, la frappe part vers le système d'IME (`inputContext handleEvent:`), qui rappelle `insertText:` → `EntityInputHandler::replace_text_in_range`.
- Touche sans `key_char` (flèches, Échap, touches de fonction) sans Ctrl/Fn/Cmd : envoyée au système d'IME d'abord, qui rappelle `doCommandBySelector:` si elle ne la traite pas ; puis rappel d'événement.
- Pendant une composition (`marked_text_range` non vide) : IME d'abord.
- Touche maintenue (`is_held`) avec `key_char` : si l'`InputHandler` répond `apple_press_and_hold_enabled() == false`, le texte est inséré directement (`:3097`), donc le terminal doit répondre **faux** pour que la répétition fonctionne au lieu d'ouvrir le menu d'accents (`platform.rs:2388`, `:2709`).
- IME à composition (japonais, coréen, chinois) : `query_prefers_ime_for_printable_keys` (`platform.rs:2519`) fait passer les caractères imprimables à l'IME avant les liaisons.

Conséquences pour une vue terminal :
1. `track_focus`, `key_context("Terminal")`, puis `on_key_down` (`elements/div.rs:519`) ou `capture_key_down` (`:535`) pour tout ce qui doit être **encodé** en séquences (Ctrl, Alt, flèches, touches de fonction, Entrée, Tab, Retour arrière) ; l'écouteur doit arrêter la propagation, sinon la même frappe repart à l'IME.
2. Le **texte** (caractères simples, accents, touches mortes, IME) passe par `window.handle_input(&focus_handle, ElementInputHandler::new(bounds, entity), cx)` pendant `paint` (`window.rs:6380-6393`) ; `replace_text_in_range` écrit les octets UTF-8 dans le PTY ; `replace_and_mark_text_in_range` alimente une surimpression de pré-édition (clavier AZERTY : touches mortes `^` et `¨`). Sans `handle_input`, les touches mortes ne composent pas. Le trait attendu est `EntityInputHandler` (`input.rs:6-60`).
3. Deux chemins pour une même touche → doublon. Règle : tout ce qu'`on_key_down` encode est consommé ; le reste va à `replace_text_in_range`.
4. `Keystroke { modifiers, key, key_char }` (`platform/keystroke.rs:18-33`) : `key` est la touche sans modificateur (« s » pour Option-s), `key_char` le caractère produit (« ß »). **Option-comme-Alt** : envoyer `ESC` + `keystroke.key` ; sinon utiliser `key_char`. `Modifiers` ne distingue pas Option gauche et droite (`platform/keystroke.rs:492-515`) : les modes `left` / `right` d'Orca ne sont pas réalisables sans hook plateforme. Le mode « auto » d'Orca vaut vrai sur disposition US/ABC et faux sinon (`orca:src/renderer/src/lib/keyboard-layout/detect-option-as-alt.ts:46-90`) ; sur AZERTY, Option compose donc par défaut.
5. Interaction avec le keymap de J1 : l'app lie déjà des touches au contexte `Workspace` (`crates/nyris-app/src/keymap/defaults.rs:46-53`, `crates/nyris-app/src/shell.rs:232`). L'ordre exact entre liaisons et `on_key_down` dans le dispatch GPUI n'a pas été vérifié (déduit : à tester) ; Orca a une politique `terminalShortcutPolicy` (valeur du propriétaire : `orca-first`) : les raccourcis de l'app passent avant le terminal.

**Encodage xterm des touches** (norme xterm, connaissance générale, non vérifiée par exécution) :

| Touche | Séquence |
|---|---|
| Entrée / Tab / Maj-Tab / Retour arrière / Échap | `\r` / `\t` / `\e[Z` / `\x7f` / `\e` |
| Flèches | `\e[A` `\e[B` `\e[C` `\e[D` ; en mode curseur applicatif (`APP_CURSOR`) : `\eOA`… |
| Avec modificateurs | `\e[1;<m>A` avec `m = 1 + Maj + 2·Alt + 4·Ctrl + 8·Méta` |
| Début, fin | `\e[H`, `\e[F` (applicatif : `\eOH`, `\eOF`) |
| Insérer, Suppr, Page préc., Page suiv. | `\e[2~`, `\e[3~`, `\e[5~`, `\e[6~` |
| F1 à F4 | `\eOP`, `\eOQ`, `\eOR`, `\eOS` |
| F5 à F12 | `\e[15~`, `\e[17~`, `\e[18~`, `\e[19~`, `\e[20~`, `\e[21~`, `\e[23~`, `\e[24~` |
| Ctrl + lettre | octet `lettre & 0x1f` ; Ctrl-Espace = `\x00` |
| Alt + x | `\e` puis x |
| Protocole clavier kitty | `CSI u` quand `DISAMBIGUATE_ESC_CODES` etc. sont actifs (bits dans `TermMode`, `term/mod.rs:75-79`) ; exige `Config.kitty_keyboard = true` |
| Collage | encadré par `\e[200~` … `\e[201~` si `BRACKETED_PASTE` |
| Focus | `\e[I` / `\e[O` si `FOCUS_IN_OUT` |
| Souris | SGR : `\e[<b;x;yM` / `m` si `SGR_MOUSE` et un mode souris actif ; Maj force la sélection locale |

Habitudes macOS d'Orca à reproduire : Cmd-Gauche/Droite → début/fin de ligne (`\x01` / `\x05`, ou `\e[H` / `\e[F` quand kitty est actif) (`orca:src/renderer/src/components/terminal-pane/input/keyboard/terminal-command-arrow.ts:17-31`).

### 3.4 Souris, sélection, défilement

- Événements : `MouseDownEvent { button, position, modifiers, click_count, first_mouse }` (`interactive.rs:148-163`), `MouseUpEvent` (`:185`), `MouseMoveEvent { position, pressed_button, modifiers }` (`:494-503`), `ScrollWheelEvent` avec `ScrollDelta::{Pixels, Lines}` (`:575-580`). Écouteurs : `on_mouse_down/up/move`, `on_scroll_wheel`, `on_drag` (`elements/div.rs:125-400`).
- Position → cellule : `((pos − bounds.origin) / cell_size)`, plafonnée à la grille.
- Sélection : utiliser `alacritty_terminal::selection::Selection` (`SelectionType` : `Simple`, `Block`, `Semantic`, `Lines`, `selection.rs:93`), `click_count` 2 et 3 → mot et ligne ; copie par `selection_to_string()` (`term/mod.rs:529`) puis `cx.write_to_clipboard` (`app.rs:2122`) ; sélection primaire Linux : `write_to_primary` / `read_from_primary` (`app.rs:2129-2136`).
- Défilement : `scroll_display(Scroll::Delta(n))` ; en alt-screen sans mode souris, `ALTERNATE_SCROLL` (activé par défaut, `term/mod.rs:113-120`) traduit la molette en flèches ; les deltas en pixels demandent un accumulateur de fractions de ligne (Orca : sensibilité 1,15, rapide 5, TUI 1).
- Recherche : `RegexSearch` d'alacritty (`term/search.rs`), à habiller (barre de recherche, J2 `docs/features.md:99`).
- Liens : hyperliens OSC 8 déjà dans la cellule (`term/cell.rs:44`, `:125`) ; la détection d'URL et de chemins est à écrire (Orca : popover d'actions, `docs/features.md:100`).

### 3.5 `gpui-kit` et `gpui-component`

**Aucun élément terminal.** Recherche de « terminal » dans `gpui-component-1.0.0`, `gpui-kit-1.0.0`, `gpui-kit-assets-1.0.0` : aucune occurrence ; dans `gpui-base-1.0.0` : un exemple de doc dans `dock/mod.rs:158` (`DockLayout::tabs().panel(terminal.clone())`) et des commentaires de gestes de défilement (sens « terminal » = fin de geste). Il faut écrire l'élément. `gpui-base` offre cependant un `dock` (panneaux, splits) et des onglets que J4 réutilisera.

---

## 4. Persistance après redémarrage de la machine

### 4.1 Le journal OCKL d'Orca et ses points de reprise

Sources : `orca:src/main/daemon/history/storage/terminal-history-log.ts`, `terminal-history-session-writer.ts`, `history-manager.ts`, `…/restoration/terminal-checkpoint-serializer.ts`, `history-reader.ts`, `terminal-history-metadata.ts`, `terminal-history-file-limits.ts`.

- **Un dossier par session**, contenant `output.log` (journal), `checkpoint.json` (point de reprise) et `meta.json` (`terminal-history-session-writer.ts:41-42`, `terminal-history-metadata.ts:36`). Les noms de dossiers dérivent de l'identifiant de session.
- **Format du journal** (`terminal-history-log.ts`) : en-tête de 9 octets = `"OCKL"` + version `u8` (1) + génération `u32` LE (`:5-7`, `:26-32`). Puis trames `[type u8][longueur u32 LE][charge]` : `BATCH 0x01` (charge = numéro de séquence `u32`), `OUTPUT 0x02` (texte UTF-8), `RESIZE 0x03` (`cols u16`, `rows u16`), `CLEAR 0x04` (`:9-12`, `:48-86`).
- **Lecture** : s'arrête proprement à une queue déchirée (`truncatedTail`, `:100-112`) ; **rejette tout le journal** si la séquence a un trou (`:119-121`) pour ne pas rejouer à travers des octets manquants.
- **Taille bornée** : le journal est plafonné à 5 MiB ; au-delà, `appendIncrements` renvoie `needs-checkpoint` (`terminal-history-session-writer.ts:26`, `:49-58`, `terminal-history-file-limits.ts:2`).
- **Point de reprise** : un instantané complet écrit en `checkpoint.json.tmp` puis `rename` (`:99-105`), après quoi le journal est recréé avec la génération + 1 (`:106-110`). Contenu (`terminal-checkpoint-serializer.ts:14-39`) : `snapshotAnsi`, `scrollbackAnsi`, `oscLinks`, `rehydrateSequences`, `pendingEscapeTailAnsi`, `cwd`, `cols`, `rows`, `modes`, `scrollbackLines`, `lastTitle`, `terminalOwner`, `generation`, `pendingOutputSeq`, `checkpointedAt`. Plafond de 200 Mo ; au-delà, recherche dichotomique du nombre de lignes d'historique à conserver (`:218-251`, `terminal-history-file-limits.ts:4`).
- **Restauration à froid** : un `Term` neuf rejoue `scrollbackAnsi`, puis `rehydrateSequences`, puis `snapshotAnsi`, puis réapplique les drapeaux clavier kitty, puis `pendingEscapeTailAnsi` en dernier (`terminal-checkpoint-serializer.ts:196-203`) ; ensuite les lots du journal de génération correspondante. Un seul rejeu à la fois (`PrioritySemaphore(1)`, `history-reader.ts:44`).
- **Quand restaurer** : `meta.json` porte `endedAt` ; une session terminée proprement (`endedAt !== null`) n'est pas restaurée, sauf option explicite (`history-reader.ts:69`, `:106`). Un `kill` du démon ou un redémarrage de machine laisse `endedAt` à `null`, d'où la restauration.
- **Limite constatée** : Orca journalise la sortie sous forme de **chaîne** UTF-8 (`Buffer.from(record.data, 'utf8')`, `:53`), donc perd les octets non valides ; Nyris doit journaliser des **octets bruts**.
- Retenue d'Orca : l'historique d'une session close est conservé pour un nombre borné de sessions (`terminal-history-restorable-retention.ts`, non lu en détail).

### 4.2 Esquisse pour Nyris (non tranchée, à valider par le spike du §2)

1. **Journal** : fichier par terminal, mêmes principes (en-tête magique + version + génération, trames préfixées par leur longueur, lots numérotés, queue déchirée tolérée, trou de séquence = journal rejeté), mais charges en **octets**. Le démon y écrit les octets de la sortie du PTY **avant** de les diffuser, par lots groupés (écriture asynchrone, `fsync` périodique ; durabilité visée = au plus quelques secondes perdues).
2. **Point de reprise** : l'instantané de §2.6 sérialisé en protobuf (ou `bincode`/`postcard` interne), écrit à côté par `rename`, déclenché par la taille du journal, par le temps (par exemple toutes les 30 s d'activité) et à l'arrêt propre du démon. Le coût de sérialisation d'un historique de 5000 × 200 est à mesurer (inconnu).
3. **`meta`** : cwd, shell, dimensions, `started_at`, `ended_at`, `exit_code` dans SQLite (migration 0002), pas dans le fichier. Le cwd vient du scanner OSC 7 ou de la sonde du processus (§2.4).
4. **Restauration** : au démarrage du démon, tout terminal sans `ended_at` dont le processus n'existe plus est « mort à froid » : instancier un `Term`, rejouer point de reprise puis journal (réponses `PtyWrite` jetées), afficher l'historique, puis relancer un shell dans le même cwd. La relance des **agents** est du ressort de J6 (spec §19 bis).
5. **Séparation des cas** : l'app qui se ferme ne touche à rien ; un démon qui redémarre sans que le pty-host meure reprend les PTY vivants (handover, §7) ; seul le cas « machine redémarrée » ou « pty-host mort » passe par la restauration à froid.
6. **Hygiène** : dossier 0700, fichiers 0600, réparation de droits à l'ouverture (Orca : `terminal-history-permission-repair.ts`, `PRIVATE_FILE_MODE`), plafond de sessions conservées, effacement du journal d'un terminal fermé volontairement.

---

## 5. Réglages de terminal du propriétaire dans Orca

Source : base `profile-state.db` du profil local d'Orca (`~/Library/Application Support/orca/profiles/<profil>/`), table `profile_state_documents`, domaine `settings`, lue en lecture seule. Le fichier `orca-data.json` voisin est **périmé** (dernière écriture le 2026-10-09) et diffère : thème sombre `Ghostty Default Style Dark` et `skipCloseTerminalWithRunningProcessConfirm = false` y figurent encore. Seules les clés liées au terminal sont reproduites ci-dessous.

| Clé Orca | Valeur vivante | Défaut d'Orca ? |
|---|---|---|
| `terminalFontFamily` | `SF Mono` | oui (défaut selon la plateforme, non revérifié) |
| `terminalFontSize` | 14 | oui (`default-global-settings.ts:84`) |
| `terminalFontWeight` / `terminalFontWeightBold` | 500 / 700 | oui (`terminal-fonts.ts:1`) |
| `terminalLineHeight` | 1 | oui (`:89`) |
| `terminalLigatures` | `auto` (uniquement pour les polices à ligatures connues) | oui (`:97`) |
| `terminalGpuAcceleration` | `auto` | oui (`:95`) |
| `terminalCursorStyle` / `terminalCursorBlink` | `block` / `true` | oui (`:101`, `:103`) |
| `terminalThemeDark` | **`One Dark`** | **non** (défaut : `Ghostty Default Style Dark`, `:104`) |
| `terminalThemeLight` / `terminalUseSeparateLightTheme` | `Builtin Tango Light` / `true` | oui |
| `terminalScrollbackRows` | 5000 | oui (`terminal-scrollback-policy.ts:1`) |
| `terminalScrollSensitivity` / `FastScrollSensitivity` / `TuiScrollSensitivity` | 1,15 / 5 / 1 | oui (`:90-93`) |
| `terminalScrollOnUserInput` | `true` | oui |
| `terminalClipboardOnSelect` | `false` | oui (`:139`) |
| `terminalCopyTrimsGutter` | `true` | oui |
| `terminalRightClickToPaste` | `false` | oui (macOS) |
| `terminalUrlMiddleClickBehavior` / `terminalLinkClickBehavior` | `open` / `actions` (popover d'actions) | non revérifié |
| `terminalAllowOsc52Clipboard` | `true` | oui |
| `terminalMacOptionAsAlt` | `auto` | oui (`:274`) |
| `terminalJISYenToBackslash` | `false` | — |
| `terminalFocusFollowsMouse` | `false` | oui |
| `terminalMouseHideWhileTyping` | `false` | oui |
| `terminalInactivePaneOpacity` / `ActivePaneOpacity` / `PaneOpacityTransitionMs` | 0,9 / 1 / 140 | non revérifié |
| `terminalDividerThicknessPx` / `DividerColorDark` / `DividerColorLight` | 3 / `#3f3f46` / `#d4d4d8` | oui |
| `terminalInlineImages` / `terminalDroppedImagesPreview` | `true` / `true` | oui |
| `terminalDefaultShell` | vide (shell système) | oui |
| `terminalShortcutPolicy` | `orca-first` (les raccourcis de l'app passent avant le terminal) | non revérifié |
| `terminalScopeHistoryByWorktree` | `true` (historique de commandes par worktree) | non revérifié |
| `terminalHiddenViewParking` / `HiddenWorktreeRetentionBudget` / `HiddenOutputTailReplay` | `true` | non revérifié |
| `skipCloseTerminalWithRunningProcessConfirm` | **`true`** (fermer sans confirmation) | non |
| `terminalCustomThemes` | vide | oui |
| `terminalQuickCommands` | vide | non revérifié (le défaut vient de `getDefaultTerminalQuickCommands()`, `default-global-settings.ts:129`) |

Lecture : parmi les clés comparées aux défauts du code d'Orca (colonne de droite), seuls le thème sombre et la confirmation de fermeture diffèrent ; le reste est le comportement par défaut d'Orca, qui définit donc l'essentiel de ses habitudes. À noter : la note du vault « Nyris – architecture et périmètre » (ligne 55) dit « thème terminal Ghostty Default (sombre) » ; la base vivante dit One Dark (domaine `settings` modifié le 2026-12-18). Palette One Dark d'Orca (MIT) : fond `#282c34`, premier plan `#abb2bf`, curseur `#528bff`, sélection `#3e4451`, noir `#282c34`, rouge `#e06c75`, vert `#98c379`, jaune `#e5c07b`, bleu `#61afef`, magenta `#c678dd`, cyan `#56b6c2`, blanc `#abb2bf`, noir vif `#5c6370`, blanc vif `#ffffff` (`orca:src/shared/terminal-themes/popular-dark-core.ts:28-51`).

Ce qui n'a pas été reporté ici : aucun e-mail, jeton, ni chemin personnel.

---

## 6. Risques et inconnues, par ordre de gravité

1. **Instantané fidèle avec `alacritty_terminal`** (risque n°1 du spec §21, confirmé et aggravé). Tampon principal illisible en alt-screen ; tabulations, région de défilement, charset actif, titre, piles de titre et de clavier privés ; parseur et tampon de mise à jour synchronisée à vider ; OSC 7 et 133 non gérés par `vte`. Toute approche (fork, enveloppe `Handler`, `libghostty-vt`) a un coût. **Décision à prendre après un spike** : sérialiser puis restaurer un corpus (shell, `less`, `vim`, `htop`, `tmux`, Claude Code en TUI, `vttest`) et comparer grille, curseur et modes. Non fait ici.
2. **Réécriture de la plomberie réseau de J0** : connexion multiplexée côté client et démon, pty-host démultiplexé, contre-pression par session, abandon de toute lecture en cours de trame (R14) conservé. Les tests de J0 (`crates/nyris-daemon/tests/server.rs`, `crates/nyris-daemon/tests/client.rs`) supposent le requête/réponse strict.
3. **Périmètre du pty-host** : hôte détaché + handover (environ 2000 lignes de `server.rs` côté Orca) ou simple enfant stdio en J2. À trancher (§7).
4. **Rendu et fluidité (120 fps, spec §2)** : coût d'une `ShapedLine` par ligne et par image, cache de lignes sur dommages, ligatures avec `force_width`, emoji et largeur double (`MissingGlyph`, `text_system.rs:71-106`), soulignés variés, coutures au pixel (§3.2), police gras / italique absente (JetBrains Mono embarquée sans Bold ni Italic), SF Mono à résoudre par nom, glyphes de repli (symboles Powerline / Nerd Font).
5. **Entrée** : AZERTY (touches mortes via `EntityInputHandler`), Option-comme-Alt sans distinction gauche / droite, protocole clavier kitty, conflit avec le keymap de l'app (ordre de dispatch non vérifié), `apple_press_and_hold`.
6. **Qui répond aux requêtes du terminal** (DA, DSR, OSC 10/11, XTWINOPS) avec un émulateur dans le démon et un dans chaque client : risque de double réponse ou d'absence de réponse quand l'app est fermée (un agent attend). Un `Term` en restauration ne doit pas répondre (§2.7).
7. **Restauration à froid** : coût de sérialisation périodique, cohérence journal / point de reprise après un arrêt brutal, plafonds disque, cwd sans OSC 7, détection de la fin propre. Le choix « journal d'octets » diffère d'Orca (chaînes).
8. **Environnement et lancement du shell** : le démon hérite de l'environnement du premier client (dette notée) ; le `PATH` d'une app lancée depuis le Finder diffère de celui d'un terminal ; shell de connexion, détection « shell prêt », variables d'environnement par terminal. Orca : `orca:src/main/providers`, wrappers de shell.
9. **Mémoire** : un `Term` de 5000 × 200 pèse environ 24 Mo (24 octets × 1 M de cellules), **deux fois** (démon + client) par terminal ouvert (déduit). Il faudra le stationnement des terminaux cachés (Orca : `terminalHiddenViewParking`, `docs/features.md:113`) et un plafond de terminaux.
10. **Taille d'instantané** : 16 MiB par trame (`MAX_FRAME_LEN`) ; un historique dense de 5000 × 200 cellules dépasse sans compression ; découpage en morceaux obligatoire (§1.2 B).
11. **Fenêtre de panne du ping** : un seul `Ping` lent condamne le pty-host (`pty_host.rs:74-81`) ; tolérance et relance à ajouter avant que de vrais shells en dépendent.
12. **Windows et Linux** : ConPTY, objets Job, Wayland / X11 ; couverts par CI seulement (spec §17). Le code d'Orca est la référence ; les cicatrices sont listées dans `docs/research/2026-12-17-orca-demon-relay.md:107-124` (règles 21-24).
13. **Licences** : ajouter `alacritty_terminal`, `vte`, le code vendu d'Orca (mention « Copyright (c) 2026 Lovecast Inc. ») et les thèmes de terminal repris à `THIRD_PARTY_NOTICES.md`.
14. **Inconnues non mesurées** : si `Term<T>` est `Send` (attendu oui si `T: Send`, non compilé), temps de sérialisation et de restauration d'un historique plein, débit maximal du `Processor` dans le démon (cible : saturer un lien local sans bloquer l'exécuteur ; à placer sur un thread dédié), comportement du dispatch de touches GPUI face aux liaisons de l'app.

---

## 7. Questions de périmètre à trancher avant d'écrire le plan J2

1. **Handover du pty-host en J2 ou plus tard ?** La condition de reprise de J2 (`docs/features.md:87`) parle de « fermer, mettre à jour ou relancer **l'app** » : le démon seul, détaché, y suffit déjà. La case « live daemon handover » est dans la liste J2 (`docs/features.md:92`), et le spec §19 bis traite « redémarrage du démon » comme un redémarrage de machine (restauration à froid). Un pty-host détaché avec socket, jeton et handover double la surface du pty-host ; le garder en stdio pour J2 et traiter la mise à jour du démon en J14 est une option. À trancher par le propriétaire.
2. **Famille d'instantané** (structuré, ANSI ou les deux) et **stratégie d'accès** aux états privés (fork, enveloppe, `libghostty-vt`) : décider après le spike.
3. **Qui répond aux requêtes du terminal** quand l'app est fermée.
4. **Splits et palettes de thèmes importés** (OpenVSX, Ghostty, Kitty, Warp, `docs/features.md:85`, `:105-109`) : dans J2 ou après un premier terminal fonctionnel.
5. **Politique de raccourcis** : app d'abord (habitude Orca `orca-first`) ou terminal d'abord.

---

## 8. Méthode et limites

- Lu : `docs/superpowers/specs/2026-12-17-nyris-architecture-design.md` (§5-8, 19 bis, 21), `docs/features.md` (J2), `docs/research/*.md`, tout le code J0 pertinent, `alacritty_terminal-0.26.0` (`term/mod.rs`, `term/cell.rs`, `grid/`, `event.rs`, `selection.rs`), `vte-0.15.0/src/ansi.rs`, `gpui-0.3.0` (texte, fenêtre, éléments, entrées), `gpui_platform_macos-0.3.0/src/window.rs`, présence de « terminal » dans `gpui-component`, `gpui-base`, `gpui-kit`, Orca (`native/orca-terminal-host`, `src/main/daemon/history`, `src/main/daemon/protocol`, entrée clavier du renderer), et la base de réglages vivante d'Orca.
- Pas lu : Zed (GPL), ELYTerminal et sheprd (cités par les recherches du 2026-12-17 comme références MIT / Apache, non rouverts ici).
- Rien compilé : un projet jetable a servi à télécharger `alacritty_terminal`, mais n'a pas été construit (machine chargée). Toute conclusion de comportement à l'exécution est marquée (déduit).
- Aucune écriture dans le vault Obsidian ni dans le dépôt, hors ce fichier. Une note de vault est à écrire par la session principale pour le piège « tampon principal illisible en alt-screen » une fois le spike fait.
