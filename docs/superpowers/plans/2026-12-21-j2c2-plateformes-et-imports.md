# J2c2 — Plateformes et imports du terminal : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J2c compte 25 tâches, coupées en deux plans. **J2c1** (`2026-12-21-j2c1-fonctions-quotidiennes.md`,
14 tâches) porte l'usage quotidien et se fait d'abord. **J2c2** (ce plan, 11 tâches) porte les plateformes et les
imports : bornes du démon et du pty-host, arbre de processus, Windows (job objects, choix du shell, ConPTY), thèmes
du terminal, palette externe, imports Ghostty / Kitty / Warp, dispositions nommées, terminal flottant, puis la clôture
de J2. Il part de la branche où J2c1 est fini. **J2 n'est fini qu'après J2c1 et J2c2.**

**Goal :** que les terminaux de Nyris tiennent sur les trois plateformes (bornes, arbre de processus, Windows), qu'on
y retrouve ses thèmes et réglages d'un autre terminal, et qu'un terminal flottant soit à une touche ; puis fermer J2
avec chaque ligne du backlog faite ou déplacée avec sa raison.

**Architecture :** approche A inchangée. Le pty-host gagne deux capacités annoncées (`pty.kill_tree.v1`,
`pty.conpty_inherit_cursor.v1`) que le démon n'utilise que si l'hôte les annonce. Le démon garde plusieurs
dispositions par nom (`main`, `floating`). L'app tient une palette de terminal par nom (intégrées, fichiers
utilisateur, palette externe) et un second `Workspace` pour le terminal flottant.

**Tech Stack :** Rust 1.100, gpui `=0.3.0`, gpui-kit `1.0.0`, tokio 1.54, prost, rusqlite, `windows-sys`, `libc`,
`notify`, `toml` (tous déjà au `Cargo.lock`), `alacritty_terminal` 0.26.0 et `vte` vendus (démon seulement).

**Spec :** `docs/superpowers/specs/2026-12-18-j2-terminal-design.md` (§5.1, §5.3, §5.7 point 2 et Windows, §7
« J2c », §8). Reports : tableau en fin de plan, sources `.superpowers/sdd/2026-12-18-j2a-socle-terminal/progress.md`
(l. 59, 62, 138, 147, 153–164) et marqueurs du code. Plan voisin : `2026-12-21-j2c1-fonctions-quotidiennes.md`.
Backlog : `docs/features.md` lignes 81–118.

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. »)** : clone à
`/private/tmp/claude-502/s/059139923432/scratchpad/orca` (commit `aa011193`) ; s'il a disparu, `git clone
https://github.com/stablyai/orca.git` puis `git checkout aa011193`. Chaque valeur reprise cite son fichier.

## Global Constraints

- **Jamais de code des crates `terminal`, `terminal_view`, `settings` de Zed (GPL-3.0), ni ouvertes ni lues** ; le
  dire à chaque sous-agent. Code et valeurs d'Orca permis (MIT) avec mention dans `THIRD_PARTY_NOTICES.md` (le
  pty-host reprend déjà `native/orca-terminal-host/src/windows_conpty.rs` sous cette licence).
- `gpui`, `gpui_platform`, `gpui_util` `=0.3.0` ; `gpui-kit = "1.0.0"`, jamais la feature `gpui-fast`.
- **L'app n'a pas d'émulateur** : `cargo tree -p nyris-app -i alacritty_terminal` doit échouer.
- Correctifs vendus d'`alacritty_terminal` et de `vte` : minimes, chaque ligne marquée `nyris-patch`, listée dans le
  `PATCHES.md` du dossier.
- **Pty-host** : tout ajout est une capacité nouvelle annoncée dans `HostHello.capabilities` ; le démon ne s'en sert
  que si l'hôte l'annonce et garde l'ancien comportement sinon (spec §5.7 point 2) ; le binaire du pty-host n'est pas
  remplacé tant que des PTY vivent (handover) : les tests lancent un hôte neuf.
- Protocole additif. Numéros pris par J2c1 : `Request` 19–20, `Response` 11–12, `StyleRun` 7, `Row` 3,
  `TerminalSnapshot` 17–18, `Frame` 17, `TerminalKill` 2, `LayoutSet` 2, `Layout` 2, `LayoutChanged` 2, migration
  `0004`. Pris ici : `Spawn.inherit_cursor` 7, `Kill.tree` 3, `LayoutGet.name` 1, `LayoutSet.name` 3, `Layout.name` 3,
  `LayoutChanged.name` 3, migration `0005_named_layouts.sql`.
- Code propre à Windows sous `#[cfg(windows)]` ; ses fonctions pures (citation, choix du shell, détection msys)
  testées sur les trois plateformes, comme `windows_conpty.rs` aujourd'hui.
- Aucun octet tapé perdu ni doublé (file d'entrée de J2b) ; aucun octet de sortie perdu : le pty-host garde les
  octets jusqu'à l'accusé du démon.
- Raccourcis : `use_key_equivalents = false` ; macOS ⌘ pour l'app ; Linux et Windows Ctrl+Maj+lettre (ou
  Ctrl+Alt comme Orca quand c'est la valeur d'Orca) ; littéraux seulement ; chaque action `nyris::` a sa
  `CommandInfo` : `every_command_has_label_and_category` compte **22** commandes « Terminal » au départ (fin de
  J2c1), chaque tâche donne le nouveau total ; chaque raccourci a sa ligne dans `defaults_cover_spec_table`.
- Réglages : `settings.json`, sous-clé `terminal` ; clés inconnues gardées ; fichier invalide au lancement → aucune
  écriture ; écriture par `menus::save_settings`. Les réglages lus par le démon passent par `shell::terminal_setting`
  et ne valent que pour les terminaux créés ensuite.
- Interface en français ; couleurs de l'app par le thème, du terminal par sa palette ; libellés accessibles.
- Tests : GPUI qui appellent `nyris_ui::init` → `cx.executor().allow_parking()` ; tests de `nyris-app` dans le crate ;
  tests avec démon via `test_support.rs`, binaires construits avant (`nice -n 10 cargo build -j 3 -p nyris-daemon -p
  nyris-pty-host`), sautés s'ils manquent sauf `NYRIS_REQUIRE_DAEMON_TESTS=1` ; contenu de shell sous `#[cfg(unix)]`
  (ou `#[cfg(windows)]` pour les tests propres à Windows, vérifiés par la CI) ; attente de signaux réels, jamais de
  `sleep` ; sous `dash`, comparer par `contains` ; tout processus lancé par un test est tué à la fin du test.
- Machine : `nice -n 10 cargo … -j 3`, tests `-- --test-threads=3`, `uptime` avant un build complet, aucun processus
  laissé derrière soi, une seule app lancée à la fois.
- Portes par tâche : `cargo fmt --all`, `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`,
  `nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`. CI verte sur macOS, Linux, Windows.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, message en français terminé par
  la ligne `Claude-Session:` fournie au dispatch.

## Review Focus

1. **Plafond de terminaux atteint** : création refusée net, jamais de terminal à moitié créé ; restauration jamais
   refusée → `create_over_limit_refused`, `restore_ignores_limit` (Task 1).
2. **Fermeture d'un terminal** : petit-enfant qui ignore SIGHUP tué après 2 s, tâche `nohup` en arrière-plan épargnée,
   PID réutilisé jamais tué → `kill_tree_reaps_grandchild`, `nohup_background_job_survives`,
   `kill_tree_checks_identity` (Task 2).
3. **Script `.cmd` / `.bat` avec `&`, `|`, `"`, `%` dans ses arguments** : aucune injection →
   `batch_args_quoted_safely` (Task 4).
4. **Import d'une configuration** : rien d'écrit avant « Appliquer », clés inconnues gardées →
   `import_preview_does_not_write`, `import_apply_keeps_unknown_keys` (Task 8).
5. **Un terminal n'appartient qu'à une disposition** : la principale n'adopte jamais un terminal du flottant ; un
   ancien client lit la principale → `reconcile_skips_terminals_of_other_layouts`, `old_client_reads_main_layout`
   (Task 9).

---

### Task 1 : bornes — plafond de terminaux, boîte d'envoi du pty-host, tampon OSC, restauration, journal du pty-host

**Files :** Modify `crates/nyris-daemon/src/terminals/{mod.rs,shell.rs,restore.rs}`, `crates/nyris-pty-host/src/{server.rs,main.rs}`,
`crates/nyris-pty-host/Cargo.toml`, `third_party/vte/src/lib.rs`, `third_party/vte/PATCHES.md`,
`crates/nyris-app/src/workspace.rs` ; Test `crates/nyris-daemon/tests/{terminals.rs,persistence.rs}`, tests de
`server.rs` et de `vte`.

**Interfaces :**
- Consumes : `Terminals::{create, restore_all}`, `shell::terminal_setting`, `server.rs:167`
  (`mpsc::unbounded_channel` par client), `Parser` de `vte` (`osc_raw: Vec<u8>` sans borne avec `std`),
  `crates/nyris-daemon/src/logging.rs` (`init(logs_dir)`).
- Produces :
  - `fn terminal_limit(settings: &Path) -> usize` : `terminal.max_terminals` s'il est réglé (borné à 1..=4096),
    sinon `min(ceil(limite_système / 2), 4096)` (Orca `src/main/daemon/admission/host-terminal-policy.ts:127-131`),
    limite système lue par `sysctl -n kern.tty.ptmx_max` (macOS) ou `/proc/sys/kernel/pty/max` (Linux) (Orca
    `system-pty-limit.ts:44,54`), à défaut **256** (Orca `host-terminal-ledger.ts:24`). Comptés : terminaux non
    sortis. `TerminalCreate` au-delà → erreur `limit` « N terminaux ouverts, le maximum : fermez-en un d'abord »,
    vérifiée avant toute écriture en base ; la restauration et la relance ne sont jamais refusées. L'app montre
    l'erreur en toast.
  - Pty-host : boîte d'envoi par client bornée (`mpsc::channel(1024)` trames) ; pleine → connexion du client fermée
    et journalisée (le démon se reconnecte et reprend à l'offset accusé : rien de perdu), jamais d'attente qui
    bloquerait la lecture des PTY des autres clients (M9).
  - `vte` (`nyris-patch`) : `osc_raw` avec `std` borné à 160 Kio (au-dessus des 128 Kio de base64 d'OSC 52) ; au-delà,
    la séquence est ignorée jusqu'à son terminateur et l'analyseur repart propre.
  - `restore_all` : chaque restauration dans `tokio::task::spawn_blocking`, dans l'ordre, pour que les workers Tokio
    servent les connexions pendant ce temps (M5).
  - Pty-host : journal `tracing` dans `logs/pty-host.log.*`, même mise en place que `nyris-daemon/src/logging.rs`
    (report mineur de J2a).

- [ ] **Step 1 : tests rouges** : `terminals.rs` `create_over_limit_refused` (`max_terminals: 2` → troisième création
  `limit`, `terminal_list` en compte 2, aucun dossier créé) ; `persistence.rs` `restore_ignores_limit` (3 terminaux,
  plafond passé à 1, redémarrage → 3 restaurés) ; `shell.rs` `terminal_limit_from_system_or_default` (fonction pure
  sur la valeur lue) ; `server.rs` `full_outbox_disconnects_client_without_loss` (client qui ne lit pas →
  déconnecté ; reconnecté, il relit depuis l'offset accusé) ; `vte` `oversized_osc_is_dropped_and_parser_recovers` ;
  `persistence.rs` `status_answers_during_restore` (crochet `#[cfg(test)]` qui retient la restauration jusqu'à un
  signal ; `GetStatus` répond pendant ce temps).
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « démon : plafond de terminaux, boîte d'envoi bornée, OSC borné, restauration hors des workers ».

### Task 2 : arbre de processus sous Unix

**Files :** Create `crates/nyris-pty-host/src/process_tree.rs` ; Modify `proto/nyris/v1/pty_host.proto`,
`crates/nyris-pty-host/src/{server.rs,session.rs,process_inspect.rs}`, `crates/nyris-daemon/src/{pty_host.rs,terminals/mod.rs}` ;
Test `crates/nyris-pty-host/tests/host.rs`, `crates/nyris-daemon/tests/terminals.rs`.

**Interfaces :**
- Consumes : `Kill { pty_id, signal }` (0 = SIGHUP), `Session::kill`, `process_inspect::foreground_pgrp`,
  `Terminals::kill`, `HostHello.capabilities`.
- Produces :
  - Proto : `Kill { string pty_id = 1; int32 signal = 2; bool tree = 3; }`, capacité `pty.kill_tree.v1`.
  - `process_tree.rs` : `pub struct ProcId { pub pid: i32, pub start: u64 }` (identité : pid + instant de départ) ;
    `pub fn descendants(root: i32) -> Vec<(ProcId, i32 /* pgid */)>` (macOS `proc_listallpids` + `proc_pidinfo`
    `PROC_PIDTBSDINFO` ; Linux `/proc/<pid>/stat`) ; `pub fn alive(id: ProcId) -> bool`.
  - `tree = true` (Unix) : instantané des descendants, SIGHUP au groupe du shell et au groupe au premier plan, puis
    après **2 s** (Orca `src/main/pty/process-retirement/pty-descendant-termination.ts`, `DESCENDANT_KILL_GRACE_MS`)
    SIGKILL aux descendants encore vivants **de même identité** qui étaient dans l'un de ces deux groupes ; une tâche
    d'arrière-plan d'un autre groupe garde ce que SIGHUP a décidé (Orca `pty-shell-job-preservation.ts`).
  - Démon : `Terminals::kill` envoie `tree = true` si l'hôte annonce `pty.kill_tree.v1`, l'ancien `Kill` sinon.

- [ ] **Step 1 : tests rouges** (`#[cfg(unix)]`) : `kill_tree_reaps_grandchild` (le shell lance
  `sh -c 'trap "" HUP; echo $$ > <fichier>; sleep 300'` → après `TerminalKill`, ce pid a disparu dans les 5 s ; attente
  sur l'état du processus, pas un `sleep`) ; `nohup_background_job_survives` (`nohup sleep 300 & echo $! > <fichier>` →
  vivant après le kill ; tué par le test à la fin) ; `kill_tree_checks_identity` (fonction pure : même pid, autre
  départ → jamais tué) ; `old_host_gets_plain_kill` (hôte sans la capacité → `tree` absent).
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « pty-host : fermeture de l'arbre de processus sous Unix ».

### Task 3 : Windows — job objects, arbre de processus, tests sans orphelins

**Files :** Modify `crates/nyris-pty-host/src/{windows_conpty.rs,session.rs,server.rs}`,
`crates/nyris-pty-host/Cargo.toml` (fonctions `windows-sys` utiles), `crates/nyris-daemon/tests/persistence.rs`.

**Interfaces :**
- Consumes : `windows_conpty.rs` (création ConPTY, `resolve_executable`), `Session::kill` (Windows aujourd'hui sans
  arbre), capacité `pty.kill_tree.v1` (Task 2).
- Produces :
  - Chaque enfant dans son job object créé suspendu puis repris, `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` ; sortie
    (`BREAKAWAY_OK`) permise sauf pour un shell msys / cygwin (Orca `native/orca-terminal-host/src/windows_conpty.rs:495-515`
    `is_msys_or_cygwin_shell`, `:990` ; `src/main/windows/windows-kill-on-close-job.ts`) ;
    `pub fn is_msys_or_cygwin_shell(resolved: &Path) -> bool` (pur, testé partout).
  - `Kill { tree: true }` sous Windows → `TerminateJobObject` ; capacité `pty.kill_tree.v1` annoncée aussi sous
    Windows. Le pty-host qui meurt ferme ses jobs : plus d'orphelin après un test.
  - Report « PID réutilisé » : le test de redémarrage simulé ne compare plus les pid ; il pose une variable dans
    l'ancien shell (`$env:NYRIS_MARK` / `x=…`) et vérifie qu'elle est absente du nouveau.

- [ ] **Step 1 : tests rouges** : `is_msys_or_cygwin_shell_detects_dll` (dossier temporaire avec `msys-2.0.dll`) ;
  `#[cfg(windows)] kill_tree_ends_child_processes` (`ping -t 127.0.0.1` lancé depuis le shell → disparu après
  `TerminalKill`) ; `#[cfg(windows)] host_exit_leaves_no_orphan` ; `simulated_reboot_restores_with_separator`
  réécrit (marqueur au lieu des pid).
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt ; CI Windows verte.
- [ ] **Step 5 :** commit « pty-host : job objects et arbre de processus sous Windows ».

### Task 4 : shell par défaut, choix sous Windows, scripts `.cmd` / `.bat`

**Files :** Modify `crates/nyris-daemon/src/terminals/shell.rs`, `crates/nyris-pty-host/src/{session.rs,windows_conpty.rs}` ;
Test tests de `shell.rs` et de `windows_conpty.rs`, `crates/nyris-daemon/tests/terminals.rs`.

**Interfaces :**
- Consumes : `shell::{default_shell, command, integration_enabled, terminal_setting}`, `session.rs:494` (`.cmd` /
  `.bat` refusés, `%ComSpec% /c` noté pour J2c), `is_windows_batch_file`, `resolve_executable`.
- Produces :
  - Réglages lus par le démon : `terminal.shell` (nom dans `PATH` ou chemin absolu) et `terminal.shell_args`
    (tableau) remplacent `default_shell()` ; sous Windows sans `terminal.shell`, `terminal.windows_shell` :
    `"powershell"` (défaut, PowerShell 7 si présent sinon Windows PowerShell, comme `default_shell` aujourd'hui et
    Orca `src/main/providers/shell-launch/windows/powershell-executable.ts`), `"cmd"`, `"wsl"` (`wsl.exe`, plus
    `-d <terminal.wsl_distro>` s'il est réglé). Shell introuvable → terminal créé avec le shell par défaut et un
    message dans le flux (« shell `x` introuvable, shell par défaut lancé »).
  - L'intégration au shell (OSC 133 / 7) ne s'injecte que pour les shells qu'elle connaît ; les autres partent sans.
  - Pty-host : `.cmd` / `.bat` lancés par `<ComSpec> /d /s /v:off /c "<arguments cités>"` (Orca
    `windows_conpty.rs:102-160`, `quote_cmd_batch_arg` : `"` et `%` refusés, faute de citation sûre, CVE-2024-24576) ;
    `ComSpec` absolu requis, sinon `C:\Windows\System32\cmd.exe` ; `pub fn batch_command_line(comspec: &str, script:
    &Path, args: &[String]) -> Result<String, String>` pur.

- [ ] **Step 1 : tests rouges** : `shell_setting_overrides_default`, `shell_args_passed`, `windows_shell_choice_builds_argv`
  (`cmd`, `wsl` avec et sans distro, `powershell`), `missing_shell_falls_back_with_notice` ; `batch_args_quoted_safely`
  (`a&b`, `x|y` cités ; `"` et `%` refusés) ; `comspec_fallback_when_relative` ; `#[cfg(windows)] cmd_script_runs`.
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt ; CI Windows verte.
- [ ] **Step 5 :** commit « terminal : shell par défaut réglable, choix Windows, scripts .cmd et .bat ».

### Task 5 : ConPTY — curseur hérité à la relance, sauts de ligne CRLF recollés

**Files :** Modify `proto/nyris/v1/pty_host.proto`, `crates/nyris-pty-host/src/{windows_conpty.rs,session.rs,server.rs}`,
`crates/nyris-daemon/src/terminals/{mod.rs,session.rs}`, `third_party/alacritty_terminal/src/term/mod.rs`,
`third_party/alacritty_terminal/PATCHES.md`, `crates/nyris-term/src/emulator.rs` ; Test `crates/nyris-term/tests/roundtrip.rs`.

**Interfaces :**
- Consumes : `Spawn`, `Terminals::reborn` (shell relancé après redémarrage, écran restauré), `Term::carriage_return`
  / `linefeed`, drapeau de fin de ligne en attente (`input_needs_wrap`), `EmulatorOptions`, `Emulator::{new, restore}`.
- Produces :
  - Proto : `Spawn { …; bool inherit_cursor = 7; }`, capacité `pty.conpty_inherit_cursor.v1` (Windows seulement) :
    `PSEUDOCONSOLE_INHERIT_CURSOR` à la création ; le démon le pose sur `reborn` pour que ConPTY n'efface pas l'écran
    restauré à sa première peinture (report J2a l. 138). La requête de position que ConPTY envoie alors reçoit sa
    réponse de l'émulateur du démon, comme toute requête.
  - Correctif vendu (`nyris-patch`) : `Config.join_crlf_at_margin: bool` (faux par défaut) ; vrai, un `\r\n` reçu
    quand la ligne est pleine et le retour à la ligne en attente marque la rangée comme repliée (`WRAPLINE`) au lieu
    d'une coupure dure. `EmulatorOptions` (J2c1 Task 9) gagne `join_crlf_at_margin: bool` (faux par défaut), posé par
    le démon pour les terminaux ConPTY seulement.

- [ ] **Step 1 : tests rouges** : `conpty_crlf_at_margin_joins_line` (80 colonnes, `a` ×80 + `\r\n` + `b` →
  `logical_lines` = `["aaa…ab"]`) ; `crlf_join_off_by_default` ; `crlf_before_margin_stays_hard` ;
  `#[cfg(windows)] reborn_keeps_screen_with_inherit_cursor` ; `old_host_spawns_without_inherit_cursor`.
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt ; CI Windows verte.
- [ ] **Step 5 :** commit « ConPTY : curseur hérité à la relance, lignes repliées recollées ».

### Task 6 : thèmes du terminal — palettes nommées et fichiers utilisateur

**Files :** Modify `crates/nyris-app/src/terminal/{theme.rs,view.rs,element.rs}`, `crates/nyris-app/src/{settings.rs,main.rs,workspace.rs}`,
`crates/nyris-runtime/src/paths.rs`.

**Interfaces :**
- Consumes : `TermPalette`, `ONE_DARK`, `TANGO_LIGHT`, `palette_for(ThemeMode)`, `TerminalView.palette:
  &'static TermPalette`, `Paths`, `notify`, `ThemeMode`.
- Produces :
  - `Paths::terminal_themes_dir(&self) -> PathBuf` (`<data_dir>/terminal-themes`).
  - Fichier de thème JSON : `{ "name", "mode": "dark" | "light", "foreground", "background", "cursor",
    "cursor_text"?, "selection_background", "selection_foreground"?, "ansi": [16 × "#rrggbb"] }` ;
    `pub fn parse_theme(json: &str) -> Result<TermPalette, String>`.
  - Global `TermThemes` : intégrées (« One Dark », « Tango Light ») + fichiers du dossier, rechargés à chaque
    changement (`notify`) ; fichier invalide → ignoré avec un toast qui nomme le fichier et la raison.
  - Réglages `terminal.theme_dark` (défaut « One Dark ») et `terminal.theme_light` (défaut « Tango Light ») ; nom
    inconnu → intégrée du mode et toast. `palette_for` devient `TermThemes::palette(&self, mode, &TerminalSettings)
    -> Arc<TermPalette>` ; `TerminalView.palette: Arc<TermPalette>` ; changement de thème ou de fichier → toutes les
    vues repeignent.

- [ ] **Step 1 : tests rouges** : `theme_file_parses`, `theme_file_rejects_bad_color` (message avec la clé),
  `setting_selects_named_theme`, `unknown_theme_falls_back` ; `#[gpui::test] theme_dir_change_repaints` (fichier
  modifié → couleur peinte changée).
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « terminal : thèmes nommés et fichiers de thème ».

### Task 7 : suivi de la palette externe

**Files :** Create `crates/nyris-app/src/terminal/external_palette.rs` ; Modify `crates/nyris-app/src/terminal/{mod.rs,theme.rs}`, `crates/nyris-app/src/main.rs`.

**Interfaces :**
- Consumes : `TermThemes` (Task 6), `notify`, `toml`.
- Produces :
  - Sources (Orca `src/main/theme/external-palette-watcher.ts:53-71`) : `$XDG_CONFIG_HOME/nyris/theme.toml` (défaut
    `~/.config/nyris/theme.toml`), puis Omarchy `$XDG_STATE_HOME/omarchy/current/theme/colors.toml` (défaut
    `~/.local/state/omarchy/current/theme/colors.toml`), dossiers parents surveillés (un lien `current` remplacé est
    vu) ; relecture 150 ms après le dernier changement (`DEFAULT_DEBOUNCE_MS`, l. 17).
  - `pub fn parse_external(toml: &str) -> Result<TermPalette, String>` : clés et synonymes d'Orca
    (`src/shared/terminal-themes/external-palette-toml.ts:15-41` : `background`, `foreground`,
    `selection_background` | `selection`, `cursor` | `accent`, `color0`…`color15` et noms `black`…`bright_white`,
    `mode`, `name`).
  - Palette nommée « Externe » dans `TermThemes`, choisie par `terminal.theme_dark` / `theme_light` = « Externe » ;
    fichier absent → « Externe » retombe sur l'intégrée du mode.

- [ ] **Step 1 : tests rouges** : `external_palette_parses_omarchy_colors` (fichier d'exemple Omarchy),
  `external_palette_aliases`, `missing_external_falls_back` ; `#[gpui::test] external_file_change_repaints_after_debounce`
  (horloge avancée de 150 ms).
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « terminal : palette externe suivie ».

### Task 8 : imports Ghostty, Kitty et Warp avec aperçu

**Files :** Create `crates/nyris-app/src/terminal/import/{mod.rs,ghostty.rs,kitty.rs,warp.rs,preview.rs}` ; Modify
`crates/nyris-app/src/{commands.rs,settings.rs}`, `crates/nyris-app/src/terminal/mod.rs`.

**Interfaces :**
- Consumes : `TerminalSettings`, `menus::save_settings`, `Paths::terminal_themes_dir` (Task 6), `AlertDialog` /
  `Checkbox` gpui-kit, `cx.prompt_for_paths` (choix d'un fichier).
- Produces :
  - `pub struct Imported { pub settings: Vec<(String /* clé terminal.* */, serde_json::Value)>, pub theme:
    Option<(String, TermPalette)>, pub ignored: Vec<String> }`.
  - Ghostty (`ghostty.rs`) : fichiers `$XDG_CONFIG_HOME/ghostty/config`, `config.ghostty`, puis
    `~/Library/Application Support/com.mitchellh.ghostty/` (Orca `src/main/ghostty/discovery.ts`) ; format `clé = valeur`,
    `config-file` suivis une fois ; clés reprises (Orca `src/main/ghostty/mapper.ts`) : `font-family`, `font-size`,
    `cursor-style`, `cursor-style-blink`, `macos-option-as-alt`, `window-padding-x`, `window-padding-y`,
    `focus-follows-mouse`, `palette = N=#hex`, `background`, `foreground`, `cursor-color`, `selection-background`,
    `selection-foreground`, `theme = <nom>` résolu dans le dossier de thèmes de Ghostty s'il existe (Orca
    `theme-resolution.ts`) ; les autres clés → `ignored`.
  - Kitty (`kitty.rs`) : `$KITTY_CONFIG_DIRECTORY/kitty.conf`, sinon `$XDG_CONFIG_HOME/kitty/kitty.conf` (Orca
    `src/main/kitty/discovery.ts`), `include` suivis une fois ; clés (Orca `src/main/kitty/mapper.ts`) : `font_family`,
    `font_size`, `cursor_shape`, `cursor_blink_interval`, `macos_option_as_alt`, `window_padding_width`, `color0`…`color15`,
    `background`, `foreground`, `cursor`, `selection_background`, `selection_foreground`.
  - Warp (`warp.rs`) : thèmes YAML de `~/.warp/themes/` (macOS), `$XDG_DATA_HOME/warp-terminal/themes/` (Linux),
    `%LOCALAPPDATA%\Warp\themes\` (Windows) (Orca `src/main/warp-themes/discovery.ts`) ; lecteur YAML minimal pour la
    forme fixe des thèmes Warp (`background`, `foreground`, `accent`, `terminal_colors.normal|bright.<couleur>`) ;
    100 fichiers et 1 s d'analyse au plus (Orca `parser.ts`, `MAX_PARSE_MS`).
  - Action `ImportTerminalConfig` « Importer la configuration d'un terminal… » (catégorie Terminal, **23**, sans
    raccourci) : dialogue des sources trouvées (+ « Choisir un fichier… ») → aperçu (Orca
    `src/main/terminal-config-import/preview.ts`) : une ligne par réglage « actuel → importé » avec case à cocher, le
    thème importé avec un échantillon de ses 16 couleurs, les clés ignorées listées ; « Appliquer » écrit les réglages
    cochés par `save_settings` et le thème dans `terminal-themes/<nom>.json` (choisi pour le mode du thème) ; « Annuler »
    n'écrit rien.

- [ ] **Step 1 : tests rouges** : `ghostty_maps_known_keys` (fichier d'exemple → réglages et palette ; clés inconnues
  dans `ignored`), `ghostty_follows_config_file_once` (boucle évitée), `kitty_maps_known_keys`,
  `warp_theme_parses`, `warp_scan_bounded` ; `#[gpui::test] import_preview_does_not_write` (aperçu ouvert puis
  annulé → `settings.json` et dossier de thèmes intacts) ; `import_apply_keeps_unknown_keys` ;
  `every_command_has_label_and_category` (23).
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « terminal : imports Ghostty, Kitty et Warp avec aperçu ».

### Task 9 : dispositions nommées

**Files :** Create `crates/nyris-daemon/migrations/0005_named_layouts.sql` ; Modify `proto/nyris/v1/daemon.proto`,
`crates/nyris-daemon/src/{db.rs,server.rs}`, `crates/nyris-runtime/src/{client.rs,layout.rs}`, `crates/nyris-cli/src/main.rs`,
`crates/nyris-app/src/workspace.rs`.

**Interfaces :**
- Consumes : table `layout` (id 1, `tree`, `version` de J2c1), `Db::layout_get(&self) -> rusqlite::Result<(String, u64)>`,
  `Db::layout_set(&self, tree: &str, expected: Option<u64>) -> rusqlite::Result<Result<u64, u64>>`,
  `Connection::layout_get(&self) -> Result<v1::Layout, ClientError>`, `Connection::layout_set(&self, tree_json: &str,
  expected: Option<u64>) -> Result<u64, ClientError>` (réponse `Layout` portant la version écrite ; J2c1 Task 2),
  `layout::reconcile`, `Workspace` (version tenue par l'écrivain, `conflict` → relecture).
- Produces :
  - Migration : `CREATE TABLE layouts (name TEXT PRIMARY KEY, tree TEXT NOT NULL, version INTEGER NOT NULL DEFAULT 0);`
    puis la ligne de `layout` copiée sous le nom `main`, puis `DROP TABLE layout;`.
  - Proto : `LayoutGet { string name = 1; }`, `LayoutSet { …; string name = 3; }`, `Layout { …; string name = 3; }`,
    `LayoutChanged { …; string name = 3; }` ; nom vide = `main` (un ancien client lit et écrit la principale).
  - `Db::layout_get(&self, name: &str)`, `Db::layout_set(&self, name: &str, tree: &str, expected: Option<u64>)` ;
    `Connection::layout_get(&self, name: &str) -> Result<v1::Layout, ClientError>`, `Connection::layout_set(&self,
    name: &str, tree_json: &str, expected: Option<u64>) -> Result<u64, ClientError>` ; constantes `layout::MAIN = "main"`, `layout::FLOATING = "floating"`.
  - `pub fn reconcile(tree: Option<Node>, terminals: &[v1::TerminalInfo], adopt: Option<&HashSet<String>>)
    -> (Option<Node>, Vec<String>)` : `None` → n'adopte aucun terminal hors de l'arbre (flottant) ; `Some(autres)` →
    adopte les terminaux vivants absents de l'arbre **et** de `autres` (principale, `autres` = panneaux du flottant).
  - `Workspace::new(layout: &'static str, …)` ; `LayoutChanged` filtré par nom ; la CLI `term new` écrit dans `main`.

- [ ] **Step 1 : tests rouges** : `db.rs` `migration_0005_moves_layout_to_main` ; `terminals.rs` `layouts_are_independent`,
  `old_client_reads_main_layout` (requête sans nom) ; `layout.rs` `reconcile_skips_terminals_of_other_layouts`,
  `floating_never_adopts` ; `workspace.rs` `#[gpui::test] main_ignores_floating_terminals`.
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « démon : dispositions nommées ».

### Task 10 : terminal flottant

**Files :** Create `crates/nyris-app/src/floating.rs` ; Modify `crates/nyris-app/src/{shell.rs,workspace.rs,commands.rs,keymap/defaults.rs,main.rs}`.

**Interfaces :**
- Consumes : `Workspace::new(layout::FLOATING, …)` (Task 9), `Shell` (rendu de la fenêtre principale, routage des
  commandes), `Workspace::{new_terminal, close_active, focus_active}`.
- Produces :
  - Action `ToggleFloatingTerminal` « Terminal flottant » (catégorie Terminal, **24**) : `cmd-alt-a` (macOS),
    `ctrl-alt-a` (Linux, Windows), global, actif aussi dans un terminal (Orca `definitions-core-1.ts:280-287`,
    `floatingTerminal.toggle`, `Mod+Alt+A`).
  - Panneau superposé dans la fenêtre principale (Orca `floating-terminal/geometry/floating-terminal-panel-bounds.ts:1-4`) :
    920×560 par défaut, minimum 420×280, centré, 36 px au-dessus du bas ; agrandi : marge de 12 px ; déplacé par son
    en-tête, redimensionné par le coin bas-droit, borné à la fenêtre ; position non gardée d'un lancement à l'autre.
  - Premier affichage avec une disposition `floating` vide → terminal neuf dans le dossier personnel. Commandes du
    terminal (scinder, fermer, focus) routées vers le `Workspace` qui a le focus. Dernier panneau fermé → panneau
    caché.
  - Caché : le `Workspace` flottant lâche ses `TerminalView` (flux détachés, rien n'est peint ni gardé en mémoire
    côté app ; les terminaux tournent dans le démon) ; réaffiché, il se réattache (instantané neuf). C'est le
    stationnement des terminaux cachés pour J2.

- [ ] **Step 1 : tests rouges** : `#[gpui::test] toggle_floating_creates_terminal_once`, `hiding_floating_detaches_views`
  (aucun lien ouvert caché ; terminal vivant dans `terminal_list`), `commands_target_focused_workspace`,
  `floating_bounds_clamped_to_min_and_window` ; `every_command_has_label_and_category` (24) ;
  `defaults_cover_spec_table`.
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « app : terminal flottant ».

### Task 11 : vérification, documentation, clôture de J2

**Files :** Modify `docs/features.md`, `docs/superpowers/specs/2026-12-18-j2-terminal-design.md` (§8), `THIRD_PARTY_NOTICES.md`,
`third_party/{alacritty_terminal,vte}/PATCHES.md` (relecture).

**Interfaces :**
- Consumes : tout J2.
- Produces : J2 clos : chaque ligne J2 de `docs/features.md` cochée ou déplacée avec sa raison et son jalon.

- [ ] **Step 1 :** `cargo tree -p nyris-app -i alacritty_terminal` échoue ; suite complète `--workspace`, clippy, fmt ;
  CI verte sur les trois plateformes.
- [ ] **Step 2 : vérification manuelle** (résultats dans le rapport) : macOS (propriétaire) : terminal flottant
  ⌘⌥A, import de sa configuration Ghostty ou Kitty s'il en a une, thème « Externe » avec un `theme.toml`, fermeture
  d'un panneau qui lance `npm run dev` (plus aucun processus `node` ensuite) ; Linux (machine ou VM disponible,
  sinon noté « non vérifié ») : copier / coller sous Wayland et sous X11, collage primaire au clic milieu, plafond de
  terminaux ; Windows (idem) : PowerShell, `cmd`, WSL, un script `.cmd`, redémarrage simulé sans écran effacé, fenêtre
  redimensionnée puis copie d'une longue ligne (recollée).
- [ ] **Step 3 :** `docs/features.md` : cocher plafond et nettoyage des descendants, shell par défaut et choix
  Windows, job objects et arbre de processus, imports Ghostty / Kitty / Warp avec aperçu, palette externe, terminal
  flottant, stationnement (flottant) ; déplacer avec leur raison (décisions ci-dessous) : mode administrateur Windows
  et ConPTY de repli (J14), plafonds Linux (J11), OpenVSX (J14), fenêtre de terminal autonome (J10), stationnement des
  onglets cachés (J4) ; spec §8 complété des mêmes déplacements ; notices Orca complètes.
- [ ] **Step 4 :** commit « terminal : vérification et clôture de J2 ».

---

## Reports : où ils vont

| Report (source) | Sort |
|---|---|
| M5 `restore_all` bloquant (J2a l. 153) | Task 1 |
| M9 boîte d'envoi du pty-host sans borne, « avec le plafond de terminaux » (J2a l. 153) | Task 1 |
| Tampon OSC brut de `vte` sans borne avec `std` (J2a l. 153) | Task 1 |
| Pty-host sans journal (J2a, mineur) | Task 1 |
| M7 boucle de vidage avec un petit-enfant, arbre de processus (J2a l. 153) | Task 2 (Unix), Task 3 (Windows) |
| Course non testée faute de double du pty-host (J2a l. 164) | **Écarté** : les tests d'arbre de processus (Tasks 2, 3) passent par le vrai chemin du kill ; un double du pty-host coûterait plus que le risque |
| Orphelins des tests Windows sans job objects (J2a l. 59) | Task 3 |
| PID réutilisé sous Windows (J2a l. 147, spec §7) | Task 3 |
| `PSEUDOCONSOLE_INHERIT_CURSOR` (J2a l. 138) | Task 5 |
| Sauts de ligne CRLF de ConPTY (J2a l. 147, spec §7) | Task 5 |
| `%ComSpec% /c` pour `.cmd` / `.bat` (`nyris-pty-host/src/session.rs:494`) | Task 4 |
| En-tête de `windows_conpty.rs` : `conpty.dll` embarquée et repli | Déplacé en J14 (décision 9) |
| En-tête de `windows_conpty.rs` : job objects, détection msys | Task 3 |
| En-tête de `windows_conpty.rs` : `.cmd` / `.bat` refusés | Task 4 |
| Spec §7 et `features.md` : plafond, descendants, choix du shell, imports, palette externe, terminal flottant | Tasks 1, 2, 4, 6–10 |
| Spec §7 : mode administrateur, ConPTY de repli, plafonds Linux, OpenVSX, fenêtre autonome, stationnement | Décisions 9, 11, 12, 15, 20, 19 |

## Décisions du planificateur

1. **Plafond de terminaux d'Orca** : moitié de la limite de PTY du système, 4096 au plus, 256 si elle est illisible ;
   `terminal.max_terminals` pour le changer ; jamais appliqué à la restauration ni à la relance.
2. **Boîte d'envoi pleine → client déconnecté** plutôt qu'une attente : les octets restent chez le pty-host jusqu'à
   l'accusé, rien ne se perd, et un démon lent ne bloque pas la lecture des autres PTY.
3. **Tampon OSC de `vte` borné à 160 Kio**, au-dessus de la borne OSC 52 de J2c1 (128 Kio de base64).
4. **Restauration dans `spawn_blocking`, toujours en série** : le démon répond pendant la restauration sans charger
   la machine de restaurations parallèles.
5. **Fermeture d'un terminal : SIGHUP, 2 s, puis SIGKILL** aux descendants de même identité (pid + départ) des groupes
   du shell et du premier plan ; une tâche `nohup` d'arrière-plan survit (Orca).
6. **Windows : un job par terminal, fermé avec le pty-host**, sortie permise sauf pour msys / cygwin (Orca).
7. **Shell par défaut et choix Windows réglés dans `settings.json`** (fenêtre de réglages en J14) ; défaut
   PowerShell, version 7 si présente (Orca).
8. **`.cmd` / `.bat` par `cmd.exe /d /s /v:off /c`** avec la citation d'Orca ; `"` et `%` refusés plutôt que mal cités.
9. **ConPTY de repli (`conpty.dll` embarquée) déplacé en J14** : Nyris n'a pas d'installateur avant J14 pour livrer
   `conpty.dll` et `OpenConsole.exe` ; le ConPTY du système marche sur les Windows pris en charge.
10. **Lignes CRLF recollées seulement pour ConPTY** : une ligne pleine suivie de `\r\n` y est un repli ; ailleurs ce
    serait deviner. *Retirée après la CI Windows : le recollage fusionnait de vraies lignes (spec J2 §8).*
11. **Mode administrateur Windows déplacé en J14** : il faut un lanceur élevé signé et un second pty-host élevé, donc
    l'empaquetage.
12. **Plafonds Linux (scopes systemd, mémoire) déplacés en J11** : Orca les range sous `src/main/server`, pour les
    machines distantes qui font tourner beaucoup d'agents ; le poste de bureau n'en a pas besoin.
13. **Thèmes : deux intégrés plus des fichiers JSON** ; le catalogue de thèmes d'Orca n'est pas recopié, les imports
    et les fichiers couvrent les autres.
14. **Palette externe choisie par le nom « Externe »** plutôt qu'appliquée d'office : les couleurs ne changent pas
    sans qu'on l'ait demandé.
15. **Import OpenVSX (thèmes VS Code) déplacé en J14** (réglages et thèmes) : il faut un client réseau, un lecteur
    d'archives `.vsix` (aucun crate zip au `Cargo.lock`) et la conversion des thèmes VS Code (JSON avec commentaires).
16. **Imports : réglages du terminal et palette seulement**, aperçu obligatoire ; ce qui n'a pas d'équivalent dans
    Nyris est listé « ignoré ».
17. **Dispositions nommées à noms fixes** (`main`, `floating`), sans liste ni suppression : rien d'autre ne les
    demande en J2.
18. **Terminal flottant superposé à la fenêtre principale** (comme Orca), position non gardée d'un lancement à
    l'autre ; onglets navigateur et Markdown du « Floating Workspace » d'Orca en J12 et J9.
19. **Stationnement : le flottant caché lâche ses vues** ; le stationnement des onglets cachés vient avec les onglets
    (J4).
20. **Fenêtre de terminal autonome déplacée en J10** : chez Orca, `standalone-terminal` est un terminal miroir pour
    les cartes de tableau de bord (`open-standalone-terminal.ts`), pas une fenêtre ; `TerminalView::new(terminal_id,
    link, settings, …)` est déjà autonome ; une vraie fenêtre système de terminal, si elle est demandée, viendra avec
    les fenêtres (J4).
21. **Test de redémarrage Windows : marqueur au lieu des pid** (un pid réutilisé n'est pas une erreur).
22. **Linux et Windows vérifiés à la main seulement si une machine est disponible**, sinon notés « non vérifié » ;
    la CI couvre les tests.
