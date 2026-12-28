# J14j — Windows, WSL et shells : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** plan de parité (spec §10.1, §14.1). Part de J14a et J14b fusionnés ; tourne en parallèle des autres plans
de parité (au plus deux agents lourds). Numéros : table de `2026-12-28-j14a-socle.md` et spec §14.1 (`TerminalInfo` 68
`shell_kind`, `Spawn` 48 `bundled_conpty` (`pty_host.proto`), capacité `terminal.shell_kind.v1` ; variante
`register_cli = 7` de `WslHostAction` (J11g) ; `Request` 402, `MachineState` 10–19 et `ExtrasChanged` 31–39 **non pris**).

**Réconciliation inter-jalons (2026-12-28, spec §4.8 et §15) — prime sur la suite du plan.** WSL appartient à J11g
(`2026-12-28-j11g-wsl.md` : `hosts/wsl/`, `wsl_distro_list` 300, `wsl_host_action` 301, `wsl_project_move` 302,
`WslDistro`, `CAP_WSL`, `nyris wsl list|add|start|stop|move`, démon invité qui relaie les hooks et lance agents, Codex
et git dans la distribution). Ce plan **n'ajoute** que :
- `shell_kind` (tâches 1 à 3) et le ConPTY livré (tâche 4), le terminal administrateur (tâche 5), les hooks, notifications
  et badge **Windows** (tâche 6) — inchangés ;
- `register_cli` (tâche 7 réduite) : variante `WslRegisterCli register_cli = 7` de `WslHostAction` (J11g), geste humain,
  `LocalOnly` dans `link/scope.rs` ; elle écrit `~/.local/bin/nyris` (lien vers `~/.nyris/bin/nyris`, la commande du démon
  invité de J11g) et la ligne « Nyris » de `~/.profile` ; distribution sans démon invité → refus avec la raison ;
- `nyris wsl register <distro>` dans `crates/nyris-cli/src/wsl.rs` de J11g (Modify), et le bouton « Inscrire la commande
  `nyris` » sur la page WSL de J11g (`crates/nyris-app/src/wsl/`).
Sont **retirés** : `WslOp`, `WslList`, `WslStart`, `WslDistro`, `WslState`, `WslChanged`, `CAP_WSL`, le module
`crates/nyris-daemon/src/wsl/`, `nyris wsl list|start`, la liste des distributions de la page Windows (elle renvoie à la
page de J11g) et toute la tâche 8 (agents, Codex et git sous WSL : démon invité de J11g).

**Portées (réconciliation du 2026-12-28, spec §15.1).** Chaque tâche de ce plan qui ajoute une requête (ou une variante
d'une requête existante) ajoute au même commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc
`// J14J`), selon la table du §15.1 de la spec, avec sa ligne de `scope_rule_exhaustive`.

**Goal :** « les chemins collés sont cités selon le vrai shell du terminal ; Windows a un terminal administrateur séparé,
le ConPTY livré, les hooks d'agents, les notifications et le badge ; WSL est servi par `wsl.exe` et l'interopérabilité,
CLI, agents, Codex et git compris » — *réconciliation du 2026-12-28 : WSL est servi par le démon invité de J11g ; ce plan
y ajoute l'inscription de la commande `nyris`* (spec §4.8, §5.16, R13, R38).

**Architecture :**
- **Protocole** : `terminal.proto` (`TerminalInfo` 68) ; `pty_host.proto` (`Spawn` 48) ; variante `register_cli` de `WslHostAction`
  (`hosts.proto`, J11g) ; ni `WslOp`, ni `MachineState.wsl`, ni `Request` 402.
- **Runtime** : `crates/nyris-runtime/src/quote.rs` (`ShellKind`, `quote::for_shell` à côté de `quote_word`).
- **Démon** : `crates/nyris-daemon/src/terminals/{shell.rs,shell_kind.rs}` ; `crates/nyris-daemon/src/hosts/wsl/register_cli.rs`
  (module `hosts/wsl/` de J11g) ; hooks Windows de J6b ;
  notifications et badge sous Windows (`crates/nyris-app/src/attention/windows.rs`).
- **pty-host** : `crates/nyris-pty-host/src/windows_conpty.rs` (chargement de `conpty.dll` livrée).
- **Élévation** : crate neuf `crates/nyris-elevate` (binaire `nyris-elevate.exe`, fenêtre gpui minimale avec un terminal
  sur ConPTY, Windows seulement) ; `packaging/windows/nyris.nsi` (J14b) gagne le binaire.
- **App** : `terminal/clipboard.rs` (citation selon le shell), page `Windows` (`register_block`), page Terminal
  (« Citer les chemins selon », « ConPTY »), commande « Nouveau terminal administrateur ».
- **CLI** : `crates/nyris-cli/src/wsl.rs` (J11g) gagne `nyris wsl register <distro>`.

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0`, gpui-kit `1.0.0`, `windows` 0.62 (`ShellExecuteExW`, `LoadLibraryExW`,
`ToastNotificationManager`, `ITaskbarList3`, `RtlGetVersion`), `windows-sys` 0.61 (au lock), `nyris-term` (émulateur de
J2) et le rendu de terminal de l'app (réutilisés par `nyris-elevate`), `encoding` UTF-16 par `String::from_utf16_lossy`.
Aucun crate tiers neuf.

**Spec :** §2 objectif 10 ; §4.8 ; §5.16 en entier ; §5.4 (disposition Windows, AppUserModelID) ; §5.22 ligne J14j ;
§5.24 lignes J14j ; §8 (agent local : l'administrateur n'est pas une frontière) ; §9 (`quote_for_shell_*`) ; §11.1
l. 779–781, 805 (WSL) ; §11.2 (J2 §8, J6 §8 l. 256, 270, J6b, J6c) ; §12 Rulings 12, 37, 38 ; §14 R13, R38.

**Sources (MIT) :** Orca `aa011193` : `src/main/windows/` (élévation, ConPTY de repli, job objects : déjà repris en J2c2),
`src/wsl-guest/` (forme des relais de WSL, non reprise : remplacée par l'interopérabilité), `src/renderer/src/components/
settings/wsl/` (page WSL), `shell-path-quoting.ts` (règles de J2c1). Windows Terminal (MIT, Microsoft) : `conpty.dll`,
`OpenConsole.exe` (livrés par J14b). En-tête de chaque fichier repris.

## Carte du parallélisme

Ordre : **1 → 2 → 3 → (4 ∥ 5) → 6 → 7 → 8 → 9 → 10**. 4 (ConPTY livré, pty-host) et 5 (administrateur, crate neuf)
sont disjoints.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{terminal,pty_host,extras,settings,daemon}.proto`, `nyris-protocol`, `client.rs`, `server.rs` |
| 2 | runtime, démon, app | 2, 3 | `nyris-runtime/src/quote.rs`, `terminals/{shell,shell_kind}.rs`, `nyris-app/src/terminal/clipboard.rs` |
| 3 | pty-host | 4 | `nyris-pty-host/src/{windows_conpty.rs,session.rs}` |
| 3 | élévation | 5 | `crates/nyris-elevate/*`, `packaging/windows/nyris.nsi` |
| 4 | démon, app | 6 | hooks de J6b, `nyris-app/src/attention/windows.rs` |
| 5 | démon | 7, 8 | `nyris-daemon/src/wsl/*`, `scm/exec.rs`, détection d'agents (J6a) |
| 6 | app, CLI | 9 | page `Windows`, `nyris-cli/src/wsl.rs` |
| 7 | seule | 10 | bout en bout, notices, `features.md` |

## Global Constraints

**Citation (spec §5.16, R38)** : « `pwsh` → `'…'` avec `'` doublé » et « les apostrophes typographiques U+2018 à U+201B
sont doublées comme `'` » ; « `cmd` → `"…"` et refus de `%`, `!`, `^`, `"` (règle de J2c1) » ; « `fish` → `'…'` avec
`\'` et `\\` » ; « `nushell` → `` `…` `` (refus d'un `` ` ``) » ; `posix` : règle actuelle de `quote_word(word,
false)` ; réglage `terminal.paste_quoting` `shell` (défaut) | `os` ; `quote_word` reste inchangée (R38 : `for_shell`
s'ajoute à côté).

**Administrateur (Ruling 37)** : « une fenêtre élevée séparée, lancée par le démon en intégrité moyenne et jamais
pilotée par lui » ; « aucun tube vers le démon, aucun agent, aucun relais vers le téléphone ; bandeau d'erreur
« Administrateur » permanent » ; « le mode administrateur n'est pas une frontière de sécurité » (dit dans la fenêtre) ;
au chemin B, « le lanceur n'est pas signé » (dit) ; jamais depuis la CLI d'un agent (geste humain).

**ConPTY livré (R13)** : `terminal.conpty` `système` (défaut) | `livré` ; `LoadLibraryExW` avec
`LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR` sur `app-<version>\conpty\conpty.dll` ; proposé d'office sous Windows 10 avant 22H2 ;
« un pty-host qui ne le connaît pas l'ignore : le choix ne prend effet qu'avec un pty-host de J14j ou plus récent, et la
page Terminal le dit » ; DLL absente → système et avis dans le terminal.

**WSL (Ruling 12, 38)** : « le démon Windows exécute dans la distribution par `wsl.exe -d <distro> --` ; les hooks de la
distribution appellent `nyris.exe` par l'interopérabilité » ; interopérabilité coupée → refus avec la raison ; « git d'un
dépôt WSL exécuté dans la distribution » ; WSL 1 listé « non pris en charge » ; ce qui relève des hôtes distants (démon
dans la distribution, relais vers le téléphone) reste à J11.

**Interface** : bandeau « Administrateur » en couleur d'erreur, jamais ambre ; textes au catalogue (J14i, `fr` et `en`) ;
tailles par `zoom::scaled`.

**Machine et tests** : portes de J14a ; **porte Windows obligatoire** sur toutes les tâches (`cargo clippy -j 3 --target
x86_64-pc-windows-msvc --workspace --all-targets -- -D warnings`) ; tests Windows réels en CI `windows-latest` (`#[cfg(
windows)]`) ; WSL n'existe pas sur les runners : toute la logique WSL se teste avec un faux `wsl.exe` (binaire de test
de `nyris-fake-forge`, sortie UTF-16 enregistrée) ; aucun test ne demande l'élévation (le lancement `runas` est injecté).

## Review Focus

1. **Aucun chemin collé n'est mal cité** dans `pwsh` (apostrophes typographiques comprises), `cmd`, `fish` et `nushell`
   ; un caractère non protégeable est refusé avec le toast de J2c1. → tâche 2 (`quote_for_shell_*`).
2. **La fenêtre administrateur n'a aucun canal vers le démon** ni vers le téléphone, et ne s'ouvre jamais depuis un
   agent. → tâche 5 (`elevate_has_no_daemon_pipe`, `elevate_refused_from_agent`).
3. **`conpty.dll` n'est chargée que depuis le dossier de l'installation**, jamais par le chemin de recherche. → tâche 4
   (`bundled_conpty_loads_from_install_dir_only`).
4. **Un hook posé dans une distribution atteint le démon Windows par `nyris.exe`**, et l'interopérabilité coupée est dite.
   → tâche 7 (`wsl_hook_reaches_windows_daemon`, `wsl_interop_off_refused`).
5. **Le genre de shell suit le programme réel** (`wsl.exe` → `posix`, `pwsh` sous Unix → `pwsh`). → tâche 3
   (`shell_kind_from_program`).

---

### Task 1 : contrats (`shell_kind`, `Spawn` 48, `register_cli`)

**Files :** Modify `proto/nyris/v1/{terminal.proto,pty_host.proto,extras.proto,settings.proto,daemon.proto}`,
`crates/nyris-protocol/src/lib.rs`, `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs` ; Test :
`#[cfg(test)]`.

**Interfaces :**
- Produces :
  - `terminal.proto` : `enum ShellKind { SHELL_KIND_UNKNOWN = 0; SHELL_KIND_POSIX = 1; SHELL_KIND_FISH = 2;
    SHELL_KIND_PWSH = 3; SHELL_KIND_CMD = 4; SHELL_KIND_NUSHELL = 5; }` (section `// J14j`) ; `TerminalInfo` 68
    `ShellKind shell_kind` ;
  - `pty_host.proto` : `Spawn` 48 `bool bundled_conpty` ;
  - `hosts.proto` (J11g) : `WslHostAction.action` gagne `WslRegisterCli register_cli = 7;` (`WslRegisterCli {}` : la
    distribution est `WslHostAction.distro`) ; `WslDistro` (J11g) gagne `bool cli_registered` au premier numéro libre ;
  - `nyris-protocol` : `CAP_SHELL_KIND = "terminal.shell_kind.v1"` ; `register_cli` : geste humain, refusé sans `wsl.v1`
    (capacité de J11g) ;
- [ ] **Step 0 :** `grep -nE "= 68;"` dans `TerminalInfo`, `grep -nE "= 48;"` dans `Spawn`, `= 7;` dans `WslHostAction.action`
  libres ; `hosts/wsl/` et `nyris wsl` de J11g présents (sinon arrêt).
- [ ] **Step 1 : tests rouges** : `shell_kind_roundtrip_old_terminal_info_unknown` ; `spawn_bundled_conpty_roundtrip` ;
  `register_cli_roundtrip` ; `register_cli_needs_human`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p
  nyris-daemon -- --test-threads=3 shell_kind_ spawn_bundled wsl_ register_cli` → FAIL. **Step 3–4 :** écrire ; →
  PASS ; portes ; porte Windows. **Step 5 :** commit « protocole : shell_kind, ConPTY livré, register_cli ».

### Task 2 : `quote::for_shell` et citation dans l'app

**Files :** Modify `crates/nyris-runtime/src/quote.rs`, `crates/nyris-app/src/terminal/clipboard.rs` (l. 60–64
`quote_paths`) ; Test : `#[cfg(test)]` des deux.

**Interfaces :** `pub enum ShellKind { Posix, Fish, Pwsh, Cmd, Nushell, Unknown }` (miroir de l'enum protobuf, `From`
des deux côtés) ; `pub fn for_shell(path: &str, kind: ShellKind, windows_client: bool) -> Option<String>` (`Unknown` →
`quote_word(path, windows_client)`, règle actuelle) ; `quote_paths(paths, target: QuoteTarget)` où `QuoteTarget::{Os {
windows }, Shell(ShellKind)}` ; le réglage `terminal.paste_quoting` choisit ; le genre vient de `TerminalInfo.shell_kind`
(démon sans `terminal.shell_kind.v1` → OS).
- [ ] **Step 1 : tests rouges** : `quote_for_shell_pwsh` (`C:\a b\it's` → `'C:\a b\it''s'`) ;
  `quote_for_shell_pwsh_typographic_apostrophes` (U+2018, U+2019, U+201A, U+201B doublés) ; `quote_for_shell_cmd`
  (espace → `"…"` ; `%`, `!`, `^`, `"` → `None`) ; `quote_for_shell_fish` (`it's\x` → `'it\'s\\x'`) ;
  `quote_for_shell_nushell` (`` ` `` → `None`) ; `quote_for_shell_posix_same_as_quote_word` ;
  `paste_follows_terminal_shell` (terminal `pwsh` sous macOS, client macOS → forme `pwsh`) ;
  `paste_quoting_os_setting`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-app -- --test-threads=3 quote_for_shell
  paste_follows paste_quoting` → FAIL. **Step 3–4 :** implémenter ; → PASS ; portes. **Step 5 :** commit « chemins
  collés cités selon le vrai shell ».

### Task 3 : genre de shell déduit par le démon

**Files :** Create `crates/nyris-daemon/src/terminals/shell_kind.rs` ; Modify `crates/nyris-daemon/src/terminals/
{shell.rs,mod.rs}` (remplissage de `TerminalInfo.shell_kind`), suivi du processus au premier plan de J6a s'il est sur
`main` ; Test : `#[cfg(test)]`.

**Interfaces :** `pub fn shell_kind_from_program(argv0: &str) -> ShellKind` (nom de fichier sans extension, casse
ignorée : `bash`, `zsh`, `sh`, `dash`, `ksh`, `wsl` → `Posix` ; `fish` → `Fish` ; `pwsh`, `powershell` → `Pwsh` ;
`cmd` → `Cmd` ; `nu` → `Nushell` ; autre → `Unknown`) ; au lancement : depuis l'`argv` réel de `shell.rs` (y compris
`windows_shell` `wsl`, `cmd`, PowerShell) ; ensuite, si J6a donne le processus au premier plan **et** qu'il est un shell
de la liste (un shell lancé dans un shell), il remplace ; sinon le genre du lancement reste ; diffusé par la mise à jour
de `TerminalInfo` existante.
- [ ] **Step 1 : tests rouges** : `shell_kind_from_program` (table) ; `wsl_shell_is_posix` ;
  `pwsh_on_unix_is_pwsh` ; `foreground_nested_shell_updates_kind` (si J6a présent, sinon `#[ignore]` avec la raison).
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « démon : genre du
  shell ».

### Task 4 : ConPTY livré dans le pty-host

**Files :** Modify `crates/nyris-pty-host/src/{windows_conpty.rs,session.rs,server.rs}`, `crates/nyris-daemon/src/
terminals/session.rs` (pose `Spawn.bundled_conpty` d'après `terminal.conpty`) ; Test : `#[cfg(test)]`, `#[cfg(windows)]`.

**Interfaces :** `enum ConPtyApi { System, Bundled(Library) }` ; `fn load_bundled(install_dir: &Path) ->
io::Result<BundledConPty>` : `LoadLibraryExW(<install>\conpty\conpty.dll, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR)` puis
`GetProcAddress` de `CreatePseudoConsole`, `ResizePseudoConsole`, `ClosePseudoConsole` ; la racine d'installation vient
de l'exécutable du pty-host (`current_exe`), jamais du `PATH` ni du dossier courant ; échec → `System` et ligne d'avis
« ConPTY livré introuvable : ConPTY du système » écrite dans le terminal ; `spawn_conpty` (l. 594) prend `ConPtyApi` ;
le démon propose `livré` d'office si `RtlGetVersion` < 10.0.19045 (Windows 10 22H2) et que le réglage n'a jamais été
choisi (une fois, par un avis) ; le choix vaut pour les terminaux créés ensuite.
- [ ] **Step 1 : tests rouges** : `bundled_conpty_loads_from_install_dir_only` (dossier courant piégé avec une fausse
  `conpty.dll` : jamais chargée ; logique de chemin testée partout, chargement réel `#[cfg(windows)]`) ;
  `bundled_missing_falls_back_with_notice` ; `old_pty_host_ignores_field` (pty-host de test sans le champ : terminal
  créé) ; `conpty_offered_once_before_22h2`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-pty-host -p nyris-daemon -- --test-threads=3 bundled_
  old_pty_host conpty_offered` → FAIL. **Step 3–4 :** implémenter ; → PASS ; porte Windows. **Step 5 :** commit
  « pty-host : ConPTY livré ».

### Task 5 : terminal administrateur (`nyris-elevate.exe`)

**Files :** Create `crates/nyris-elevate/{Cargo.toml,src/main.rs,src/window.rs}` (Windows seulement ; ailleurs un
`main` qui sort avec 1) ; Modify `packaging/windows/nyris.nsi` (J14b : binaire dans `app-<version>\`),
`crates/nyris-app/src/{commands.rs,menus.rs}` (« Nouveau terminal administrateur ») ; Test : `#[cfg(test)]`.

**Interfaces :**
- Produces : l'app (jamais le démon pour une CLI d'agent : la commande est une action de l'app, refusée si l'appel vient
  du relais AppCommand d'un agent) lance `ShellExecuteExW` verbe `runas` sur `app-<version>\nyris-elevate.exe --shell
  <powershell|pwsh|cmd> --cwd <dossier>` (arguments validés : shell dans la liste, dossier existant) ;
  `nyris-elevate.exe` : fenêtre gpui seule, un terminal (`nyris-term` + rendu de terminal de l'app, réutilisé par une
  dépendance de chemin vers les modules publics existants ; si ce rendu n'est pas séparable sans réécriture, la tâche
  l'extrait d'abord dans `nyris-ui` et l'écrit dans les écarts), ConPTY du système (ou livré si `terminal.conpty =
  livré`, lu dans `settings.json` en lecture seule), job object comme J2c2 ; **aucun** socket, tube, jeton ni connexion
  au démon ; aucun agent ; bandeau d'erreur permanent « Administrateur — ce terminal a tous les droits ; ce mode ne
  protège pas d'un programme qui tourne déjà sous votre compte » (+ « lanceur non signé » si `install.json` dit
  `signing: none`) ; fermer la fenêtre ferme le shell.
- [ ] **Step 1 : tests rouges** : `elevate_has_no_daemon_pipe` (les dépendances de `nyris-elevate` dans `cargo metadata`
  n'incluent ni `nyris-runtime::client` ni aucun module de transport ; contrôle par la liste des crates et une recherche
  `syn` de `Endpoint`/`connect`) ; `elevate_args_validated` ; `elevate_refused_from_agent` ; `elevate_banner_unsigned`
  ; `nsis_includes_elevate`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-elevate -p nyris-app -- --test-threads=3 elevate_ nsis_includes`
  → FAIL. **Step 3–4 :** implémenter ; → PASS ; porte Windows. **Step 5 :** commit « terminal administrateur Windows ».

### Task 6 : hooks d'agents, notifications et badge sous Windows

**Files :** Modify la pose des hooks de J6b (chemin et forme des commandes sous Windows, retrait du refus
`UNSUPPORTED`), `crates/nyris-app/src/attention/` (création de `windows.rs`) ; Test : tests de J6b relancés en CI
Windows, `#[cfg(test)]`.

**Interfaces :** commande de hook Windows : `"<bin_dir>\current\nyris.exe" hook <agent> <événement>` (chemin cité
pour `cmd` par `quote_word(_, true)`, `hook_binary()` de J14c) ; refus de J6b « Hooks sous Windows : J14 » retiré ;
notifications : `ToastNotificationManager::CreateToastNotifierWithId("dev.nyris.app")`, contenu XML échappé, argument
d'activation `nyris://open?workspace=<id>` routé par J14h ; badge : `ITaskbarList3::SetOverlayIcon` avec une icône de
compte (1 à 9, « 9+ ») et un texte accessible ; hors installateur (pas d'AppUserModelID), avis unique « Notifications
Windows : installez Nyris ».
- [ ] **Step 1 : tests rouges** : `windows_hook_command_quoted` ; `j6b_hooks_supported_on_windows` (le refus a
  disparu) ; `toast_xml_escapes_text` ; `toast_activation_routes_workspace` ; `bare_binary_notice_once` ;
  `overlay_count_caps_9plus`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; porte Windows et tests de J6b sur `windows-latest`. **Step 5 :**
  commit « Windows : hooks, notifications, badge ».

### Task 7 : WSL — inscription de la commande `nyris` (réduite, réconciliation du 2026-12-28)

**Files :** Create `crates/nyris-daemon/src/hosts/wsl/register_cli.rs` ; Modify `crates/nyris-daemon/src/hosts/wsl/mod.rs`
(J11g, bras `register_cli`), `link/scope.rs` ; Test : `crates/nyris-daemon/tests/wsl.rs` (J11g, complété) avec le faux
`wsl.exe` de `nyris-fake-wsl` (J11g).

Seuls `cli::register` / `unregister` ci-dessous restent, appliqués à la commande du démon invité de J11g (lien vers
`~/.nyris/bin/nyris`, pas de script d'interopérabilité) ; `list::distros`, `exec::run`, `interop` et `WslStart` sont ceux
de J11g ; les tests gardés sont `wsl_register_cli_writes_script_and_profile_once` (lien et ligne écrits une fois),
`wsl_unregister_removes_line` et `register_cli_without_guest_refused`.

**Interfaces :**
- Produces : `list::distros() -> Result<Vec<WslDistro>, WslError>` (`wsl.exe -l -v`, sortie UTF-16LE décodée, BOM
  retiré, colonnes NOM, ÉTAT, VERSION, `*` du défaut ; WSL absent → `available: false`) ; `exec::run(distro, argv:
  &[&str], cwd_linux: Option<&str>) -> Command` (`wsl.exe -d <distro> [--cd <cwd>] --exec <argv>`, jamais `sh -c` avec
  une chaîne de l'utilisateur ; quand un shell est nécessaire, argv fixe `sh -lc '<script constant>'` + arguments
  positionnels) ; `interop(distro) -> bool` (`--exec sh -c 'test -e /proc/sys/fs/binfmt_misc/WSLInterop'` puis
  `/etc/wsl.conf` `[interop] enabled`) ; `cli::register(distro)` : écrit `~/.local/bin/nyris` (script `sh` de trois
  lignes : `exec "$(wslpath -u '<bin_dir>\current\nyris.exe')" "$@"`, chemin Windows cité), ajoute au `~/.profile` une
  ligne marquée `# Nyris` qui met `~/.local/bin` dans le `PATH` si absent ; retrait de cette ligne exposé à la
  désinstallation de J14h (`register_step`) ; `WslStart` → `wsl.exe -d <distro> --exec true` ; `WslChanged` émis quand
  l'état change (relecture toutes les 30 s quand la page est ouverte, sinon à la demande).
- [ ] **Step 1 : tests rouges** (faux `wsl.exe`) : `wsl_list_parses_utf16` ; `wsl1_marked_unsupported` ;
  `wsl_absent_unavailable` ; `wsl_exec_never_shell_string` ; `wsl_interop_off_refused` ;
  `wsl_register_cli_writes_script_and_profile_once` ; `wsl_hook_reaches_windows_daemon` (le script écrit, exécuté par
  le faux `wsl.exe`, appelle le chemin de `nyris.exe` attendu avec les mêmes arguments) ; `wsl_unregister_removes_line`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-fake-forge && NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test
  -j 3 -p nyris-daemon --test wsl -- --test-threads=3` → FAIL. **Step 3–4 :** implémenter ; → PASS ; porte Windows.
  **Step 5 :** commit « WSL : distributions, interopérabilité, CLI ».

### Task 8 : *(retirée par la réconciliation du 2026-12-28 : agents, Codex et git dans une distribution sont servis par le démon invité de J11g)*

**Files (retirés, ne pas construire : la suite de cette tâche reste comme trace) :** `crates/nyris-daemon/src/wsl/agents.rs` ; Modify la détection d'agents de J6a, la pose des hooks de
J6b (configuration de la distribution), le verrou de `CODEX_HOME` de J6d, `crates/nyris-daemon/src/scm/exec.rs` ; Test :
`tests/wsl.rs`.

**Interfaces :** détection : pour chaque distribution en marche, `exec::run(d, ["sh", "-lc", "for a in \"$@\"; do
command -v \"$a\"; done", "sh", <noms du catalogue>…])` ; agents montrés « Claude (Ubuntu) » ; lancement par le shell
WSL de J2c2 (`terminal.windows_shell = wsl`, `wsl_distro`) ; hooks : `~/.claude/settings.json` et configuration de Codex
**de la distribution**, lus et écrits par `wsl.exe --exec` (`cat`, écriture par `tee` d'un fichier temporaire puis `mv`,
entrées marquées « Nyris » comme J6b) appelant `nyris hook` (script de la tâche 7) ; Codex : `CODEX_HOME` Linux de la
distribution, verrou pris côté Windows par `\\wsl.localhost\<distro>\<chemin>` ; git : `scm::exec` choisit, pour un
dépôt dont le chemin commence par `\\wsl.localhost\<distro>\` ou `\\wsl$\<distro>\`, `wsl.exe -d <distro> --cd <chemin
linux> --exec git …` (chemin traduit par une fonction pure `unc_to_linux`) avec la neutralisation de J5 (variables
`GIT_*` de l'environnement Windows non transmises).
- [ ] **Step 1 : tests rouges** : `wsl_agents_detected_per_distro` ; `wsl_hooks_written_in_distro_marked` ;
  `codex_home_linux_lock_windows_path` ; `unc_to_linux` (`\\wsl.localhost\Ubuntu\home\x\p` → `/home/x/p`, `\\wsl$\…`
  aussi) ; `git_in_wsl_repo_runs_in_distro` ; `git_neutralization_kept_in_wsl`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; porte Windows. **Step 5 :** commit « WSL : agents, Codex, git ».

### Task 9 : page Windows, page Terminal, `nyris wsl register` (ajouté à la CLI de J11g)

**Files :** Modify les blocs `Page::Windows` et `Page::Terminal` (`register_block` de J14a) ; Modify
`crates/nyris-cli/src/wsl.rs` (J11g : sous-commande `register`) et son guide ; Test : `#[cfg(test)]`,
`crates/nyris-cli/tests/wsl.rs`.

**Interfaces :** page Windows (Windows seulement) : distributions (nom, état, version, interopérabilité, CLI inscrite),
« Démarrer », « Inscrire la commande `nyris` » (geste humain), raison quand l'interopérabilité est coupée ; « Nouveau
terminal administrateur » et son explication ; page Terminal : « Citer les chemins selon : shell du terminal | OS »,
« ConPTY : système | livré » (Windows ; « prend effet au prochain redémarrage des terminaux » si le pty-host est plus
ancien) ; CLI : `nyris wsl list [--json]`, `nyris wsl start <distro>`, `nyris wsl register <distro>` (humain ; 3 depuis
un agent) ; hors Windows : code 1 « WSL n'existe que sous Windows ».
- [ ] **Step 1 : tests rouges** : `windows_page_lists_distros` ; `windows_page_interop_off_reason` ;
  `terminal_page_quoting_and_conpty` ; `cli_wsl_list_json` ; `cli_wsl_register_from_agent_exit_3` ;
  `cli_wsl_off_windows_exit_1`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « Réglages Windows et
  CLI wsl ».

### Task 10 : bout en bout, notices, `features.md` (seule)

- [ ] **Step 1 :** bout en bout sur `windows-latest` : terminal PowerShell → `shell_kind = pwsh` → chemin collé cité ;
  ConPTY livré choisi → nouveau terminal créé par la DLL du dossier d'installation (fichiers de J14b présents dans
  l'artefact de `package-check`) ; hooks de J6b sous Windows ; toast créé (sans affichage vérifié : noté « non vérifié »
  pour le propriétaire) ; WSL : scénario complet sur faux `wsl.exe` ; `doctor` (J14g, si fusionné) gagne `wsl` et
  `conpty`.
- [ ] **Step 2 :** notices (Windows Terminal déjà citée par J14b ; fichiers d'Orca repris). `docs/features.md` : l. 779
  `[x]` « fenêtre élevée séparée (J14 §5.16) » ; l. 780 `[x]` ; l. 781 `[x]` ; l. 805 (partie WSL) `[x]` ; l. 97, 98, 103
  annotées « fait (J14j) » ; reports J6 (WSL, enveloppe de Codex, hooks Windows, notifications Windows) annotés.
- [ ] **Step 3 :** portes complètes ; porte Windows. **Step 4 :** commit « J14j : bout en bout et features.md ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Démon dans la distribution, relais WSL vers le téléphone, projets `\\wsl.localhost` comme hôtes | J11 ; J14k3 si reporté |
| Retrait de la ligne `# Nyris` de `~/.profile` à la désinstallation | J14h (`register_step`, branché ici) |
| Textes des pages dans les neuf autres langues | J14o (passe finale de J14i) |

## Self-review

- **Couverture** : §5.16 chemins collés → 1, 2, 3 ; administrateur → 5, 9 ; ConPTY → 1, 4, 9 ; hooks Windows → 6 ;
  notifications Windows → 6 ; WSL (CLI, agents, Codex, git) → 7, 8, 9 ; R13 → 1, 4 ; R38 → 2 ; §11.1 l. 779–781, 805 →
  10.
- **Types** : `ShellKind` (T1 protobuf, T2 runtime, `From` dans les deux sens) ; `WslDistro` / `WslState` (T1) seuls
  états montrés par T9 ; `exec::run` (T7) seul lanceur dans une distribution, repris par T8.
- **Écarts tranchés** : `ExtrasChanged` : la bande de J14j est 31–39 (la spec §10.2 donne `Event` 69 à J14j sans bande ;
  les bandes de J14l, J14m, J14n occupent 1–29 et `30` est `reserved_none`) ; `WslState` est défini dans `extras.proto`
  et `settings.proto` l'importe (règle R11 : pas d'import circulaire, `extras.proto` n'importe pas `settings.proto`) ;
  le rendu de terminal de `nyris-elevate` peut demander une extraction préalable dans `nyris-ui` (dit en tâche 5).
- **Proportion** : signatures, valeurs, assertions ; aucun corps.
