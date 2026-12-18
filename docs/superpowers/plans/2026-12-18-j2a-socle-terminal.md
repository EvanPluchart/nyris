# J2a — Socle du terminal : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** des shells réels, détenus par un pty-host détaché, émulés par le démon, visibles par n'importe quel client
(images + instantanés), qui survivent à la fermeture de l'app, à la relance du démon et au redémarrage de la machine.

**Architecture:** le protocole passe en multiplexé (requêtes, événements et flux entrelacés). `nyris-pty-host`
devient un processus autonome à socket propre qui garde les octets jusqu'à l'accusé du démon. Le démon fait tourner
un `alacritty_terminal::Term` par terminal (thread dédié), journalise les octets, écrit des points de reprise, et
sert aux clients des instantanés puis des images de lignes modifiées.

**Tech Stack:** Rust 1.100, tokio 1.54, prost/protox, rusqlite, `alacritty_terminal` 0.26.0 (correctif vendu),
code PTY repris d'Orca (MIT).

**Spec:** `docs/superpowers/specs/2026-12-18-j2-terminal-design.md` (§5.1–5.4, §5.7, §6, §7 « J2a »). Relevés :
`docs/design/j2-terminal-recon.md`, `docs/design/j2-spike-alacritty.md`. Architecture : 
`docs/superpowers/specs/2026-12-17-nyris-architecture-design.md` (§5 règles d'exploitation, §6 protocole).

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. »)** : clone à
`/private/tmp/claude-502/s/059139923432/scratchpad/orca` (commit `aa011193`) ; s'il a disparu :
`git clone https://github.com/stablyai/orca.git` puis `git checkout aa011193` dans le scratchpad. Fichiers utiles :
`native/orca-terminal-host/src/{unix_pty.rs, windows_conpty.rs, process_inspect.rs, pty_session.rs, server.rs}`,
`src/main/daemon/history` (journal OCKL), `src/main/providers` (intégration au shell).

## Global Constraints

- Jamais de code des crates `terminal` / `terminal_view` de Zed (GPL-3.0). Code d'Orca permis (MIT) avec mention.
- `alacritty_terminal = "=0.26.0"` ; correctif vendu sous `third_party/alacritty_terminal/` via `[patch.crates-io]`,
  accesseurs publics et correctifs minimes documentés ligne à ligne dans `PATCHES.md` (bornes des titres,
  `Row::grow`), plus `vte` vendu (`third_party/vte/`) pour l'état sûr du parseur.
- `THIRD_PARTY_NOTICES.md` mentionne `alacritty_terminal`, `vte`, et chaque fichier repris d'Orca.
- Aucun octet de sortie perdu : le pty-host garde les octets d'un PTY jusqu'à l'accusé du démon ; au-delà de
  **8 MiB** non accusés par PTY, il **cesse de lire** ce PTY (jamais d'écrasement).
- Le démon accuse un décalage dès que les octets sont écrits dans le journal (`write`) ; `fsync` groupé **toutes les
  1 s**.
- Contre-pression de session (Orca) : pause de la lecture au-delà de **256 KiB** en attente de traitement, reprise
  sous **128 KiB**.
- Images vers un client : au plus **une toutes les 8 ms**, fusionnées ; jamais de file sans fin.
- Point de reprise : toutes les **5 MiB** de journal ou **60 s** d'activité, écrit par `rename` atomique ; le journal
  repart de zéro après.
- Historique : **5000** lignes par défaut.
- Pty-host : se retire seul après **60 s** sans PTY et sans démon. Protocole additif ; socket nommé par version
  **majeure** seulement (`pty-host-v1`).
- Client pilote : seul le dernier client qui a tapé ou pris le focus redimensionne ; le CLI ne redimensionne jamais ;
  avant tout client, réponses OSC 10/11 avec la palette One Dark et `CSI 14t` avec une cellule de **8×17 px**.
- Variables des shells : `TERM=xterm-256color`, `COLORTERM=truecolor`, `TERM_PROGRAM=Nyris`.
- Résolution de l'environnement de connexion : délai maximal **5 s**, repli sur l'environnement du démon.
- Règles d'exploitation (architecture §5) : seul le publieur remplace un socket après preuve de mort, jamais
  d'`unlink` dans un `Drop`, jamais tuer un processus trouvé par son nom.
- Machine : `nice -n 10 cargo … -j 3`, tests `-- --test-threads=3`. CI verte sur macOS, Linux, Windows.
- Messages de commit en français, terminés par la ligne `Claude-Session:` fournie au dispatch.

## Review Focus

1. **Sortie en rafale** (`yes`, `cat` d'un gros fichier) : ni exécuteur bloqué, ni octet perdu, ni mémoire sans
   borne → test `flood_keeps_daemon_responsive` (Task 6).
2. **Caractères larges et combinants** (日本, é décomposé, emoji) coupés en fin de ligne ou en bord de morceau
   d'instantané → corpus de Task 2 et test `snapshot_chunks_keep_wide_chars` (Task 6).
3. **Démon tué pendant l'écriture d'un point de reprise** : l'ancien reste valide → test
   `torn_checkpoint_keeps_previous` (Task 7).
4. **Client qui se déconnecte au milieu d'un flux** : les autres clients et le terminal continuent, aucune fuite →
   test `client_drop_mid_stream` (Task 6).
5. **Pty-host plus ancien que le démon** : le démon n'utilise que les capacités annoncées → test
   `daemon_uses_only_announced_capabilities` (Task 5).

---

### Task 1 : protocole multiplexé (client et serveur)

**Files :** Modify `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs`,
`proto/nyris/v1/daemon.proto` ; Create `crates/nyris-runtime/src/mux.rs` ; Test `crates/nyris-daemon/tests/mux.rs`.

**Interfaces :**
- Produces : `Connection` (même nom, API conservée : `hello_ack`, `status`, `shutdown`, `closed`) plus
  `Connection::request(&self, method: v1::request::Method) -> Result<v1::response::Result, ClientError>` (plusieurs
  appels concurrents permis, `&self`), `Connection::events(&self) -> tokio::sync::broadcast::Receiver<v1::Event>`,
  `Connection::subscribe(&self, stream_id: u64) -> tokio::sync::mpsc::Receiver<v1::StreamData>`.
- Côté démon : `serve` lit en continu, traite chaque requête dans sa propre tâche, écrit par un canal unique vers
  une tâche écrivain par connexion ; `pub(crate) struct ConnHandle { tx: mpsc::Sender<v1::Envelope>, id: u64 }`
  pour pousser événements et flux.
- Capacité publiée dans `HelloAck.capabilities` : `"mux.v1"`.

- [ ] Step 1 : tests rouges dans `tests/mux.rs` : `concurrent_requests_resolve_by_id` (10 `status()` concurrents
  sur une connexion, tous répondent), `event_between_responses_is_not_an_error` (le démon émet un `Event` entre deux
  réponses ; `request` réussit et `events()` le reçoit), `stream_data_routed_by_stream_id`, `closed_reports_shutting_down`
  (test J0 conservé), `hello_ack_announces_mux_v1`.
- [ ] Step 2 : `nice -n 10 cargo test -j 3 -p nyris-daemon --test mux` → échecs attendus.
- [ ] Step 3 : implémenter ; `read_frame` n'est pas annulable en cours de trame (règle R14 de J0) : une seule tâche
  lectrice par connexion, jamais de `select!` qui l'abandonne.
- [ ] Step 4 : toute la suite J0 + nouveaux tests verts ; clippy `-D warnings`, fmt.
- [ ] Step 5 : commit « protocole : connexion multiplexée (requêtes, événements, flux) ».

### Task 2 : émulateur du démon — correctif vendu, instantané, restauration

**Files :** Create `third_party/alacritty_terminal/` (copie 0.26.0 + correctif), `third_party/alacritty_terminal/PATCHES.md`,
`crates/nyris-term/` (nouvelle crate, sans E/S : `src/{lib.rs, snapshot.rs, emulator.rs}`) ; Modify `Cargo.toml`
racine (`[patch.crates-io]`, membre), `THIRD_PARTY_NOTICES.md` ; Test `crates/nyris-term/tests/roundtrip.rs` et
corpus `crates/nyris-term/tests/corpus/*.bin`.

**Interfaces :**
- Produces : `pub struct Emulator` (`new(cols: u16, rows: u16, scrollback: usize) -> Emulator`,
  `feed(&mut self, bytes: &[u8])`, `resize(&mut self, cols: u16, rows: u16)`,
  `take_replies(&mut self) -> Vec<u8>` (réponses DA, DSR, OSC 10/11, `CSI 14t` à écrire dans le PTY),
  `set_reply_palette(&mut self, palette: ReplyPalette)`, `set_cell_size(&mut self, w: u16, h: u16)`,
  `snapshot(&self) -> Snapshot`, `restore(snapshot: &Snapshot, scrollback: usize) -> Emulator` (ne répond à rien
  pendant la restauration), `visible_rows(&self) -> Vec<Row>`, `scrollback_rows(&self, range: Range<usize>) -> Vec<Row>`,
  `title(&self) -> Option<&str>`, `alt_screen(&self) -> bool`).
- `pub struct Snapshot { cols, rows, primary: Grid, alt: Option<Grid>, cursor: Cursor, saved_cursor: Option<Cursor>,
  modes: u32, scroll_region: (u16, u16), tabs: Vec<u16>, charset: u8, title: Option<String>, title_stack: Vec<String> }` ;
  `Grid { rows: Vec<Row>, scrollback: Vec<Row> }` ; `Row { runs: Vec<StyleRun>, wrapped: bool }` ;
  `StyleRun { text: String, fg: Color, bg: Color, flags: u16, widths: Vec<u8> }` (encodage en suites de styles, spike
  §8). `Snapshot::encode(&self) -> Vec<u8>` / `decode(&[u8]) -> Result<Snapshot, SnapshotError>` en protobuf
  (`proto/nyris/v1/terminal.proto`, message `TerminalSnapshot`), `Snapshot::chunks(&self, max: usize) -> Vec<Vec<u8>>`.
- Lecture de la grille principale en écran alternatif : soit l'accesseur du correctif, soit la technique
  `swap_alt` du spike (§2) — le correctif est requis pour `tabs`, `scroll_region`, `active_charset`, `title_stack`.

- [ ] Step 1 : enregistrer le corpus (octets bruts, fichiers `.bin`) : invite + sortie colorée + `é`, `日本`, emoji ;
  plus de lignes que l'écran ; `\e[?1049h` + dessin + `\e[?1049l` ; tabulations posées (`\eH`) ; région de défilement
  (`\e[5;20r`) ; SO/SI ; titres empilés (`\e[22t`). Générer par script dans le test, pas de capture manuelle.
- [ ] Step 2 : tests rouges `roundtrip_at_every_cut` (pour chaque fichier, couper à N points dont en plein alt-screen,
  `snapshot` → `encode` → `decode` → `restore`, rejouer la suite sur l'original et la copie, comparer cellule par
  cellule, historique compris), `restore_sends_no_replies`, `replies_to_da_and_dsr`, `osc11_uses_reply_palette`,
  `snapshot_size_budget` (120×40, 5000 lignes de 40 caractères : encodé < 1 MiB).
- [ ] Step 3 : vendre le correctif (≤ 15 lignes d'accesseurs), implémenter `Emulator` et `Snapshot`.
- [ ] Step 4 : tests verts, clippy, fmt.
- [ ] Step 5 : commit « terminal : émulateur du démon, instantané fidèle (correctif alacritty vendu) ».

### Task 3 : pty-host détaché, PTY Unix

**Files :** Modify `crates/nyris-pty-host/{Cargo.toml, src/main.rs}`, `proto/nyris/v1/pty_host.proto` ; Create
`crates/nyris-pty-host/src/{unix_pty.rs, session.rs, server.rs, retention.rs}` ; Move
`crates/nyris-daemon/src/endpoint.rs` → `crates/nyris-runtime/src/endpoint.rs` (réexporté pour le démon) ; Modify
`crates/nyris-runtime/src/paths.rs` ; Test `crates/nyris-pty-host/tests/host.rs`.

**Interfaces :**
- `pty_host.proto` (base figée) : `HostHello { major, minor, capabilities[] }`, requêtes `Spawn { pty_id, argv[],
  cwd, env[] (clé=valeur), cols, rows }`, `Write { pty_id, data }`, `Resize { pty_id, cols, rows }`,
  `Kill { pty_id, signal }`, `List {}`, `Ack { pty_id, offset }` ; réponses `SpawnOk { pid }`, `ListOk { ptys[] :
  { pty_id, pid, cols, rows, acked_offset, next_offset, exited, exit_code } }`, `Err` ; événements `Data { pty_id,
  offset, data }` (offset = position du premier octet dans le flux du PTY), `Exit { pty_id, code, signal }`.
  `Ping`/`Pong` conservés.
- `Paths::pty_host_endpoint() -> Result<Endpoint, PathsError>` (nom `pty-host-v1`),
  `Paths::pty_host_lock_path() -> PathBuf`, `Paths::pty_host_token_path() -> PathBuf`.
- Après `HostHello`, le pty-host renvoie depuis `acked_offset` tous les octets non accusés de chaque PTY.
- Capacités de la base : `"pty.base.v1"`.

- [ ] Step 1 : tests rouges : `spawn_echo_reads_output` (`sh -c 'printf hi'` → `Data` contient `hi`, puis `Exit`
  code 0), `resize_reaches_child` (`stty size` après `Resize { 100, 30 }` → `30 100`), `unacked_bytes_replayed_on_reconnect`
  (lire sans accuser, se déconnecter, se reconnecter : mêmes octets, même offset), `ack_releases_bytes`,
  `cap_pauses_reading` (sans démon, sortie > 8 MiB : le pty-host cesse de lire, le processus est bloqué, rien n'est
  écrasé ; un `Ack` relance la lecture), `idle_exit_after_60s` (horloge simulée ou délai injectable),
  `survives_client_disconnect` (le shell vit après la fermeture du socket client).
- [ ] Step 2 : rouge.
- [ ] Step 3 : porter `unix_pty.rs` d'Orca (fork/exec sans allocation après `fork`, `O_NONBLOCK`, `IUTF8`, écritures
  bornées 16 MiB sur thread dédié) ; publier le socket avec `endpoint::publish` + verrou `pty-host-v1.lock` + jeton ;
  un seul client attaché à la fois (le suivant est accepté quand l'ancien est fermé). Sous Windows, ce task compile
  avec un `unimplemented`-free stub qui renvoie `Err { code: "unsupported" }` à `Spawn` ; les tests Unix sont
  `#[cfg(unix)]`.
- [ ] Step 4 : verts, clippy, fmt.
- [ ] Step 5 : commit « pty-host : processus détaché, PTY Unix, octets gardés jusqu'à l'accusé ».

### Task 4 : ConPTY de base (Windows)

**Files :** Create `crates/nyris-pty-host/src/windows_conpty.rs` ; Modify `crates/nyris-pty-host/{Cargo.toml, src/session.rs}`
; Test : les tests de Task 3 deviennent multiplateformes (`cmd /c echo hi` sous Windows via un helper
`fn echo_argv(text) -> Vec<String>`).

**Interfaces :** même protocole que Task 3 ; `windows-sys` (déjà dans l'espace de travail).

- [ ] Step 1 : rendre les tests de Task 3 multiplateformes (sauf `resize_reaches_child`, version Windows : `mode con`
  ou lecture de la taille via PowerShell `$Host.UI.RawUI.WindowSize`).
- [ ] Step 2 : rouge sous Windows (CI) — vérification locale : `cargo check --target x86_64-pc-windows-msvc` si la
  cible est installée, sinon `cargo clippy` local + CI.
- [ ] Step 3 : porter la partie de base de `windows_conpty.rs` d'Orca (créer, E/S, redimensionner, sortie) ; repli
  ConPTY, job objects, admin : J2c.
- [ ] Step 4 : vert sur les 3 OS (pousser la branche et lire la CI est réservé au contrôleur ; l'implémenteur
  vérifie la compilation Windows et signale ce qu'il n'a pas pu exécuter).
- [ ] Step 5 : commit « pty-host : ConPTY de base sous Windows ».

### Task 5 : démon ↔ pty-host détaché et handover

**Files :** Rewrite `crates/nyris-daemon/src/pty_host.rs` ; Modify `crates/nyris-daemon/src/server.rs` ; Test
`crates/nyris-daemon/tests/pty_host.rs`.

**Interfaces :**
- Consumes : protocole Task 3 ; `nyris_runtime::endpoint::probe`.
- Produces : `pub struct PtyHostClient` (`connect_or_launch(paths: &Paths, bin: &Path) -> io::Result<PtyHostClient>`
  : sonde le socket, lance le binaire détaché (`spawn_detached` de `nyris-runtime`) s'il est absent, attend la
  publication ; `capabilities(&self) -> &[String]` ; `spawn`, `write`, `resize`, `kill`, `list`, `ack` ;
  `events(&self) -> mpsc::Receiver<PtyEvent>`), `enum PtyEvent { Data { pty_id, offset, data }, Exit { pty_id, code, signal }, Lost }`.
- `Status.pty_host_alive` vient de la connexion vivante (plus de `Ping` qui lit « la trame suivante »).

- [ ] Step 1 : tests rouges : `daemon_restart_keeps_pty` (démarrer le démon, créer un PTY `sh`, arrêter le démon
  proprement, le relancer : `list` montre le même `pty_id` vivant), `daemon_kill9_keeps_pty` (idem avec arrêt brutal
  du processus démon lancé par le test, par son PID), `daemon_uses_only_announced_capabilities` (pty-host simulé qui
  n'annonce que `pty.base.v1` : le démon n'envoie aucune requête hors base), `status_reports_pty_host_alive`.
- [ ] Step 2 : rouge.
- [ ] Step 3 : implémenter ; le démon ne tue jamais le pty-host à l'arrêt.
- [ ] Step 4 : verts (tests J0 du démon compris), clippy, fmt.
- [ ] Step 5 : commit « démon : pty-host détaché, reprise après relance ».

### Task 6 : sessions de terminal, instantanés et images

**Files :** Create `crates/nyris-daemon/src/terminals/{mod.rs, session.rs, frames.rs}`, `proto/nyris/v1/terminal.proto`
(complété) ; Modify `proto/nyris/v1/daemon.proto` (requêtes et événements), `crates/nyris-daemon/src/server.rs`,
`crates/nyris-runtime/src/client.rs` (méthodes typées) ; Test `crates/nyris-daemon/tests/terminals.rs`.

**Interfaces :**
- Requêtes (`Request.method`) : `TerminalCreate { cwd, argv[] (vide = shell par défaut), env[], cols, rows, background }`
  → `TerminalCreated { terminal_id }` ; `TerminalList` → `Terminals { items[] : { terminal_id, cwd, title, pid,
  exited, exit_code, background } }` ; `TerminalAttach { terminal_id, cols, rows }` → `TerminalAttached { stream_id }`
  puis sur le flux : morceaux `SnapshotChunk { index, total, data }`, puis `Frame` ; `TerminalInput { terminal_id, data }` ;
  `TerminalResize { terminal_id, cols, rows }` ; `TerminalScrollback { terminal_id, start, count }` → `Rows` ;
  `TerminalKill { terminal_id }` ; `TerminalSetClientInfo { palette, cell_w, cell_h }` (pilote).
- `Frame { seq, rows[] : { index, row: Row }, scrolled_into_history, cursor, modes, title? }` (encodé en protobuf,
  envoyé dans `StreamData.data`).
- Événements : `TerminalExited { terminal_id, code }`, `TerminalTitle`, `TerminalBell`.
- Méthodes client : `Connection::terminal_create`, `terminal_attach -> TerminalStream`
  (`next(&mut self) -> Option<TerminalUpdate>` avec `enum TerminalUpdate { Snapshot(Snapshot), Frame(Frame) }`),
  `terminal_input`, `terminal_resize`, `terminal_scrollback`, `terminal_kill`, `terminal_list`.
- Un thread par terminal fait tourner l'`Emulator` (Task 2) ; images calculées par client à partir des empreintes
  des lignes déjà envoyées ; seul le pilote (dernier client ayant envoyé `TerminalInput` ou `TerminalResize`)
  redimensionne.

- [ ] Step 1 : tests rouges : `create_attach_echo` (créer `sh`, attacher, envoyer `echo hello\n`, une image contient
  `hello`), `two_clients_same_grid`, `only_pilot_resizes`, `scrollback_on_demand`, `exit_event_and_code`,
  `flood_keeps_daemon_responsive` (`yes` pendant 3 s : `status()` répond en < 200 ms, la mémoire du démon reste
  bornée, aucun trou de séquence), `client_drop_mid_stream` (un client se coupe en plein flux : l'autre continue),
  `snapshot_chunks_keep_wide_chars` (morceaux de 64 Ko : les caractères larges ne sont pas coupés),
  `replies_reach_pty` (`printf '\e[c'` reçoit une réponse DA sans client attaché).
- [ ] Step 2 : rouge.
- [ ] Step 3 : implémenter ; contre-pression 256 KiB / 128 KiB ; images au plus toutes les 8 ms.
- [ ] Step 4 : verts, clippy, fmt.
- [ ] Step 5 : commit « démon : sessions de terminal, instantanés et images par client ».

### Task 7 : journal, points de reprise, restauration

**Files :** Create `crates/nyris-daemon/src/terminals/{journal.rs, checkpoint.rs, restore.rs}`,
`crates/nyris-daemon/migrations/0002_terminals.sql` ; Modify `crates/nyris-daemon/src/{db.rs, terminals/session.rs}`,
`crates/nyris-runtime/src/paths.rs` (`terminals_dir()`) ; Test `crates/nyris-daemon/tests/persistence.rs`.

**Interfaces :**
- Fichiers par terminal sous `terminals_dir()/<terminal_id>/` : `journal.bin` (trames `[u32 len][u64 seq][u64 offset][data]`),
  `checkpoint.bin` (instantané encodé + `offset` du dernier octet inclus), écrit en `checkpoint.bin.tmp` puis `rename`.
- Migration `0002` : `terminals(id TEXT PK, cwd TEXT, argv TEXT, background INTEGER, created_at INTEGER,
  exited_at INTEGER NULL, exit_code INTEGER NULL)`, `layout(id INTEGER PK CHECK (id = 1), tree TEXT NOT NULL)`.
- Requêtes : `LayoutGet` → `Layout { tree_json }`, `LayoutSet { tree_json }` (arbre opaque pour le démon, défini en J2b).
- Accusé : `ack(pty_id, offset)` envoyé au pty-host après `write` dans le journal ; `fsync` groupé toutes les 1 s.
- Démarrage du démon : pour chaque terminal non sorti en base : si son PTY est vivant (handover) → `restore`
  (point de reprise + journal) puis lecture des octets non accusés ; sinon (redémarrage machine) → restaurer, écrire
  le séparateur `\r\n\e[2m── Session précédente — <date locale> ──\e[0m\r\n`, lancer un shell neuf dans le même
  dossier, même `terminal_id`.

- [ ] Step 1 : tests rouges : `kill9_restores_exact_screen` (sortie colorée + vim simulé (octets du corpus) ; tuer
  le démon par PID ; relancer ; l'instantané servi égale celui d'avant, cellule par cellule), `torn_journal_tail_tolerated`,
  `sequence_gap_falls_back_to_checkpoint`, `torn_checkpoint_keeps_previous` (`.tmp` à moitié écrit ignoré),
  `simulated_reboot_restores_with_separator` (tuer pty-host et démon, relancer : historique + séparateur + nouveau
  shell, même dossier), `exited_terminals_not_restored`, `checkpoint_every_5mib`.
- [ ] Step 2 : rouge.
- [ ] Step 3 : implémenter.
- [ ] Step 4 : verts, clippy, fmt.
- [ ] Step 5 : commit « démon : journal, points de reprise et restauration des terminaux ».

### Task 8 : shell, environnement de connexion, intégration au shell

**Files :** Create `crates/nyris-daemon/src/terminals/{shell.rs, login_env.rs, osc.rs}`,
`crates/nyris-daemon/shell-integration/{zsh/.zshenv, zsh/.zshrc, bash/rcfile.bash, fish/nyris.fish, pwsh/nyris.ps1}`,
`crates/nyris-pty-host/src/process_inspect.rs` (repris d'Orca, capacité `pty.inspect.v1`) ; Test
`crates/nyris-daemon/tests/shell.rs`.

**Interfaces :**
- `fn default_shell() -> Vec<String>` (Unix : `$SHELL` de l'utilisateur sinon `/bin/sh`, avec `-l` ; Windows :
  `pwsh.exe` sinon `powershell.exe`).
- `async fn resolve_login_env(shell: &[String], timeout: Duration) -> Option<Vec<(String, String)>>` (shell interactif
  de connexion qui affiche l'environnement entre deux marqueurs ; délai 5 s ; `None` → environnement du démon).
- Intégration (réglage `terminal.shell_integration`, vrai par défaut, lu dans `settings.json`) : zsh par `ZDOTDIR`
  qui charge d'abord les fichiers de l'utilisateur (`$NYRIS_USER_ZDOTDIR` ou `$HOME`), bash par `--rcfile` qui charge
  `~/.bashrc`, fish par `XDG_DATA_DIRS`, PowerShell par `-NoExit -Command . nyris.ps1` ; émettent OSC 133 A/B/C/D
  (avec code de sortie) et OSC 7.
- `osc.rs` : intercepte dans le flux OSC 7 (`file://host/path`) et OSC 133, publie `TerminalCwd { terminal_id, cwd }`
  et `TerminalCommand { terminal_id, phase, exit_code? }`, marque « shell prêt » au premier `A`.
- Repli cwd : `Inspect { pty_id }` → `cwd` du processus au premier plan (capacité `pty.inspect.v1`).

- [ ] Step 1 : tests rouges : `zsh_integration_emits_osc133_and_cwd` et `bash_integration_emits_osc133_and_cwd`
  (ignorés avec un message si le shell est absent), `user_rc_still_loaded` (un `.zshrc` de test qui exporte une
  variable : elle est visible), `login_env_timeout_falls_back` (shell factice qui dort 10 s), `osc_split_across_chunks`,
  `inspect_reports_cwd_after_cd` (sans intégration).
- [ ] Step 2 : rouge.
- [ ] Step 3 : implémenter.
- [ ] Step 4 : verts, clippy, fmt.
- [ ] Step 5 : commit « terminal : shell de connexion, environnement et intégration au shell ».

### Task 9 : CLI `nyris term` et test d'acceptation

**Files :** Modify `crates/nyris-cli/src/main.rs` ; Create `crates/nyris-cli/tests/term.rs`, `tests/acceptance/`
(ou dans `crates/nyris-cli/tests/`) ; Modify `docs/features.md` (cases J2a cochées), `THIRD_PARTY_NOTICES.md`.

**Interfaces :**
- `nyris term new [DOSSIER] [--background] [--json]` → affiche l'identifiant ; sans `--background`, ajoute un panneau
  à droite du panneau actif via `LayoutGet`/`LayoutSet` (arbre JSON : `{"split":"h|v","children":[...]}` ou
  `{"terminal":"<id>"}`, panneau actif `"active": true`) ; arbre vide → le nouveau terminal devient la racine.
- `nyris term list [--json]`, `nyris term send <ID> <TEXTE>` (sans retour à la ligne implicite ; `--enter` en ajoute
  un), `nyris term kill <ID>`, `nyris term read <ID> [--lines N]` (texte visible, pour les tests et les agents).

- [ ] Step 1 : tests rouges : `cli_new_send_read` (`new` → `send 'echo hi' --enter` → `read` contient `hi`),
  `cli_list_json`, `cli_kill`, `new_adds_pane_to_layout`, et le test d'acceptation `terminals_survive_everything`
  (créer 2 terminaux avec sortie ; fermer la connexion cliente (= fermer l'app) ; relancer le démon ; tuer le démon
  par PID et le relancer ; simuler un redémarrage (tuer pty-host et démon) : à chaque étape `read` montre la sortie
  attendue, et après le redémarrage simulé le séparateur et un shell neuf).
- [ ] Step 2 : rouge.
- [ ] Step 3 : implémenter.
- [ ] Step 4 : verts sur la machine ; clippy, fmt.
- [ ] Step 5 : commit « CLI : nyris term (new, list, send, read, kill) et test d'acceptation J2a ».
