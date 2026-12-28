# J12k — Computer use sous Windows et Linux, SnapShot KDE et Hyprland : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12 compte quinze plans, dans l'ordre de R55 : **J12a → (J12b ∥ J12c) → (J12d ∥ J12e) → (J12f ∥
J12i) → (J12g ∥ J12h) → J12j → (J12k ∥ J12l) → J12m → (J12n ∥ J12o)**, 158 tâches (spec §7). **J12k** (ce plan, **9
tâches**, table du §7) part de **J12j fusionné**, **en parallèle de J12l** (émulateurs), un agent lourd chacun ; J12m
part ensuite de J12k et J12l fusionnés. J12k n'a pas de capacité propre : il ajoute ses plateformes à
`ComputerCapabilities` (champs 20–29) et étend `computer.v1` (J12j) à Windows et Linux.

Dépendances (spec §7 : J12j ; par J12j : J12a, J12b, J6a, J7d, J8a à J8e, J10a). Branche de départ : `main` **après
la fusion de J12j**. **À la date de ce plan (2026-12-28), rien de cela n'est fusionné** : `main` porte J0 à J5 ; J6a
est poussé sur `origin/j6a` sans être fusionné ; J6b à J11 n'existent qu'en plans du 2026-12-24 ; les plans J12 du
2026-12-28 sont écrits mais aucun n'est construit (J12a, J12b et J12j relus pour leurs noms). Chaque nom repris est cité avec son plan ; **la tâche 1 relève les noms réels** (Step 0) et corrige ce plan
avant tout le reste si l'un a changé.

**Portées (réconciliation du 2026-12-28, spec §11.1).** Chaque tâche de ce plan qui ajoute une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J12K`) : lecture → `Read`, carte ou geste
humain → `HumanGesture`, reste → `LocalOnly` (J12m ouvre ensuite `Control` et `ControlHuman`) ; test : la ligne de
`scope_rule_exhaustive` (J11a2). Pas d'option `(nyris.scope)`.

**Goal :** le même `nyris computer …` marche sous Windows (UI Automation en arrière-plan, `SendInput` au premier plan
accordé, captures par `windows-capture`) et sous Linux (AT-SPI ; X11 : XTest et `XGetImage` ; Wayland : arbre, actions
AT-SPI et captures KDE, Hyprland et Sway, **sans entrée de synthèse** jusqu'à J14, R30), avec les mêmes refus
permanents, la même vérification avant chaque événement, la même garde du collage et un coupe-circuit tenu par l'aide ;
SnapShot suit sur les deux OS (spec §7, « Livré par plan » : « computer use sous Windows et Linux, captures Wayland,
SnapShot »).

**Architecture :**
- **Protocole** : section `// J12k (plateformes)` de `proto/nyris/v1/computer.proto` (J12j) : champs 20–29 de
  `ComputerCapabilities` ; **aucune requête, réponse ni événement neuf** ; `ComputerAct.verb` 50–59 réservés, aucun
  pris. Les champs `exe`, `publisher` (`ComputerApp`, `ComputerGrantRow`) et `reason` (`ComputerActionResult`) existent
  depuis J12j T1 (règle de la table : seul le plan créateur ajoute des champs à ses messages) ; J12k les remplit.
- **Aide** : `crates/nyris-computer/src/windows/{mod.rs,pipe.rs,uia.rs,patterns.rs,capture.rs,input.rs,identity.rs,
  keyboard.rs,clipboard.rs,hotkey.rs,border.rs}` et `crates/nyris-computer/src/linux/{mod.rs,atspi.rs,bus.rs,
  identity.rs,x11.rs,xtest.rs,clipboard.rs,wayland.rs,capture.rs,hotkey.rs,border.rs}` ; `src/{main.rs,channel.rs,
  dispatch.rs}` (J12j) gagnent le tube hérité (Windows) et stdio (Linux).
- **Runtime** (pur) : `crates/nyris-runtime/src/computer/{refused.rs,shortcuts.rs,paste.rs}` (J12j) : identité réelle
  sous Windows et Linux, tests des listes de ces OS.
- **Démon** : `crates/nyris-daemon/src/computer/{helper.rs,peer.rs,killswitch.rs}` (J12j) : lancement direct par
  `daemon::spawn::isolated` (J12a), tube nommé à ACL de l'utilisateur seul sous Windows, stdio sous Linux, arrêt par
  `TerminateProcess` ou `SIGKILL` ; `server.rs` : `CAP_COMPUTER` sur les trois OS.
- **App** : `setup_guide.rs` (J12b : lignes Windows et Linux), `settings_window/computer.rs` (J12j : libellés par
  OS), `snapshot.rs` (J12j : sans changement d'interface ; condition d'OS retirée de la palette).
- **CI** : `.github/workflows/ci.yml` : Windows (Bloc-notes) et Linux (Xvfb, bus AT-SPI, app GTK de test).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6. **Déjà au lock** (spec §3, « Code lu ») : crate `windows`
**0.62.2** (celui de gpui) pris en dépendance directe de l'aide avec les features `Win32_UI_Accessibility`,
`Win32_UI_Input_KeyboardAndMouse`, `Win32_System_Com`, `Win32_System_Variant`, `Win32_System_Ole`,
`Win32_System_DataExchange`, `Win32_System_Threading`, `Win32_System_Pipes`, `Win32_Security`,
`Win32_Security_Cryptography`, `Win32_UI_WindowsAndMessaging`, `Win32_Graphics_Gdi`, `Foundation` ; `windows-sys`
0.61 (déjà au workspace) avec `Win32_Security_WinTrust` et `Win32_Storage_FileSystem` (même crate, même version :
écart 1) ; `windows-capture` 1.5.0 ; `atspi` 0.29.0 et la version de `zbus` qu'il tire (5.19.0 ou 6.6.0, relevée au
Step 0) ; `x11rb` 0.13.2 avec les features `xtest`, `xfixes`, `screensaver` (écart 2) ; `ashpd` (0.13.13 ou 0.14.3,
celle que tire gpui, relevée au Step 0 ; portails GlobalShortcuts et Screenshot) ; `image` 0.25.10. Commandes système
facultatives : `grim`, `hyprctl`, `swaymsg` (Linux). **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-28-j12-navigateur-emulateur-computer-use-design.md`. Sections utilisées :
§2 objectif 10, non-objectif « entrées de synthèse du computer use sous Wayland → J14 (R30) » ; §3 (features de
`windows`, `atspi`, `zbus`, `x11rb`, `ashpd`, déjà au lock ; outils `hyprctl`, `swaymsg`, `grim`) ; §5.2
(`daemon::spawn::isolated` : environnement par liste blanche par OS, poignées héritées) ; **§5.17 en entier** (pour
Windows et Linux : UIPI, `EVENT_SYSTEM_FOREGROUND`, numéro de séquence, raccourcis, coupe-circuit) ; **§5.19 en
entier** (R30) ; §5.21 (bus d'accessibilité, `grim`, `hyprctl`, `swaymsg`) ; §5.23 (l. 727) ; §5.24 ; §5.28
(coupe-circuit Ctrl+Alt+Maj+K, règle AltGr de J8) ; §5.31 ; §6 (computer use : app de test par OS en CI, UIA et AT-SPI ;
vérification manuelle des captures KDE et Hyprland) ; §7 (J12k) ; §8 (report J14 [J12k]). Rulings : R7, R30, R40,
R42, R43, R44, R45, R55. Plans amont cités : `2026-12-28-j12j-computer-use-macos.md` (tout le contrat, `HelperFrame`,
`HelperGate`, `TreeNode`, `RawState`, `Helper`, `verify_helper`, `abort::check`, `refusal`, `AppIdentity`,
`paste_allowed`, `is_paste_combo`, `is_paste_element`, `blocked`, `parse`, `tree_text`, `diff`, `killswitch::stop`,
`HelperConfig`, fausse aide `nyris-fake-computer`, `snapcap.rs`, `snapshot.rs`) ;
`2026-12-28-j12a-moteur-profils.md` (`daemon::spawn::isolated`, `IsolatedSpec`, `Inherit::Handle`, `StdioMode`,
`base_env`, job `KILL_ON_JOB_CLOSE`, test ACL du tube) ; `2026-12-28-j12b-onglet-navigateur.md` (`setup_guide.rs` : `SetupLine`, `SetupSource`, `register`) ; `2026-12-24-j8a-socle-cli.md` (règle AltGr).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone en lecture à
`/tmp/claude-0/-home-user-nyris/a3ca6a01-e9ac-5074-9852-d2480c117466/scratchpad/orca` (le dispatch donne le chemin à
l'implémenteur), **listes de fichiers et en-têtes seulement, jamais recopiés** (PowerShell et Python chez Orca, Rust
ici) : `native/computer-use-windows/runtime.ps1` (forme des sessions et des motifs UIA),
`native/computer-use-linux/{runtime.py,runtime_accessibility_bus_test.py,runtime_keyboard_test.py,
runtime_render_test.py}` (bus d'accessibilité, clavier, rendu), `src/main/computer/desktop-script/` (règles de
capture GNOME, KDE, Hyprland, Sway ; politique d'exécution de PowerShell, non reprise),
`src/main/computer/action-contracts/computer-blocked-key-combos.ts` (listes Windows et Linux ; déjà créditées par
J12j avec vercel-labs/agent-desktop, Apache-2.0). Aucun code GPL lu.

**Écarts du plan avec la spec** (justifiés ; à reprendre par le coordinateur dans la spec s'il les accepte) :
1. **Éditeur Authenticode** : §5.17 dit « chemin et éditeur Authenticode (Windows) », mais la liste des features de
   `windows` du §3 n'a pas `Win32_Security_WinTrust` (`WinVerifyTrust`). Ce plan prend `WinVerifyTrust` et
   `GetFinalPathNameByHandleW` dans `windows-sys` 0.61, déjà dépendance du workspace (features
   `Win32_Security_WinTrust`, `Win32_Storage_FileSystem` : même crate, même version), et `CryptQueryObject` dans
   `windows` 0.62.2 (`Win32_Security_Cryptography`, dans la liste). Aucun crate neuf.
2. **Features de `x11rb`** : le §3 nomme la feature `xtest` ; la garde du collage sous X11 demande `xfixes`
   (`SelectionNotify` sur `CLIPBOARD`) et `user_active` demande `screensaver` (`QueryInfo`, temps d'inactivité). Même
   crate, même version : précision, pas un crate neuf.
3. **Bordure** : §5.17 la demande « pendant qu'un agent agit » ; sous Wayland un client ne place pas ses fenêtres :
   **aucune bordure sous Wayland**, l'élément de barre d'état de Nyris reste seul (dit dans le guide).
4. **Canal Windows** : « canal par tube nommé à ACL de l'utilisateur seul » (§5.19) ; le démon crée le tube et passe à
   l'aide la poignée cliente **héritée** comme entrée et sortie standard (`Inherit::Handle` de J12a, seule poignée de la
   liste avec la sortie d'erreur) ; le nom n'apparaît ni dans `argv` ni dans l'environnement ; le démon vérifie le pair
   par `GetNamedPipeClientProcessId` = pid lancé. Sous Linux, stdio du fils (aucun socket, aucun fichier).
5. **Processus lancés par l'aide** (`hyprctl`, `swaymsg`, `grim`) : l'aide n'a pas `daemon::spawn::isolated` ; elle
   applique la même règle par `std::process::Command` (`env_clear`, liste blanche : `PATH`, `HOME`, `XDG_RUNTIME_DIR`,
   `WAYLAND_DISPLAY`, `HYPRLAND_INSTANCE_SIGNATURE`, `SWAYSOCK` ; entrée nulle, sortie en tube ; ses propres stdio — le
   canal du démon — jamais hérités). La règle est dans `crates/nyris-computer/src/linux/capture.rs`, testée.

## Numéros de J12k

Ligne de J12k dans la table des plans (spec §7, recopiée telle quelle) :

| Plan | Sujet | Tâches | Dépend de | Capacité |
|---|---|---|---|---|
| J12k | Computer use sous Windows et Linux, SnapShot KDE et Hyprland | 9 | J12j | (plateformes dans `ComputerCapabilities`) |

**Numéros de tout J12 (table fixe, reprise telle quelle par chaque plan)** :

| Ressource | J12a | J12b | J12c | J12d | J12e | J12f | J12g | J12h | J12i | J12j | J12k | J12l | J12m |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `Request` | 320–329, 334 | 330–333 | 335 (et verbes de 334) | 336–337 | 338 | 340–341 | 342 | 343 | 344–345 | 346–350 | — | 351–353 | 354 |
| `Response` | 155–159, 161 | 160 | (variantes de 161) | 162 | 163 | 164 | 165 | 166 | 167 | 168 | — | 169 | — |
| `Event` | 55–56 | 57 | — | — | — | — | — | 58 | — | 59 | — | 60 | — |
| `AppCommand` | — | 35 | — | — | — | — | — | — | — | — | — | 36 | — |
| `ProjectSettings` / `Set` | 42 / 31 | 43 / 32 | — | — | — | — | — | — | — | — | — | — | — |
| `Status` | 32 | — | — | — | — | — | — | — | — | 33 | — | — | — |
| `Error` | 26 | — | — | — | — | — | — | — | — | — | — | — | — |
| Migration | `0017_browser.sql` (toutes les tables) | — | — | — | — | — | — | — | — | — | — | — | — |

Réserve du jalon, prise seulement par un amendement de cette table : `Request` 339 et 355–359, `AppCommand` 37,
`ProjectSettings` 44–51, `ProjectSettingsSet` 33–40, `Status` 34–41, `Error` 27–35. J12n et J12o ne touchent pas au
protocole du démon.

**Variantes imbriquées** (numéros des `oneof` et des énumérations dans les fichiers de J12) :

| `oneof` ou énumération | Plages par plan |
|---|---|
| `BrowserChanged.kind` | J12a 1–19, J12b 20–29, J12c 30–39, J12d 40–49, J12e 50–59, J12m 60–69 |
| `BrowserPageEvent.kind` | J12b 1–29, J12d 30–39, J12e 40–49 |
| `BrowserPage.op` | J12b 1–39, J12d 40–49, J12e 50–59 |
| `BrowserAct.verb` | J12a 1–9, J12c 10–119, J12d 120–129, J12m 140–149 |
| `BrowserActResult.result` | J12a 1–9, J12c 10–29, J12d 30–39 |
| `BrowserData.op` | J12e 1–29 (import), 30–59 (coffre) |
| `ConsentKind` (valeurs) | J12a 1–9, J12c 10–19 (dont `workspace_access`), J12g 20–29, J12j 30–39, J12l 40–49, J12m 50–59 |
| `ComputerAct.verb` | J12j 1–49, J12k 50–59 |
| `ComputerCapabilities` (champs) | J12j 1–19, J12k 20–29 |

Règles de la table : une case vide n'ajoute rien ; un plan qui manque de place s'arrête et le signale, sans déborder ;
si un plan amont a pris un numéro à sa fusion, la tâche 1 du plan qui le découvre renumérote dans son bloc et met à
jour cette table avant tout le reste, dans la spec et dans son plan.

**En clair pour J12k** : aucune requête, réponse, événement, `AppCommand`, champ partagé ni migration ;
`ComputerCapabilities` champs 20–25 pris, 26–29 réserve ; `ComputerAct.verb` 50–59 réservés, aucun pris (les seize
verbes de J12j couvrent les trois OS). Codes d'erreur : aucun neuf ; ceux de J12j servent tels quels
(`foreground_required` porte `ComputerActionResult.reason` « fenêtre élevée » ou « Wayland : entrées en J14 »).

## Lignes de docs/features.md

La tâche qui coche est la **tâche 9** (dernière du plan). Une note déjà posée par J12j est **complétée**, jamais
effacée.

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 720 computer use : arbre, actions sans voler le focus | T1, T2 (Windows), T3, T4 (Linux), T5 (Wayland sans entrées) | T9 `[x]` « macOS (J12j), Windows (UIA, `SendInput` gardé), Linux (AT-SPI, XTest sous X11) (J12k) ; entrées sous Wayland : J14 » |
| 721 fournisseurs natifs | T1, T3 | T9 `[~]` « macOS, Windows, Linux en Rust (`nyris-computer`, J12j, J12k) ; entrées sous Wayland : J14 » (report écrit) |
| 727 fournisseurs de computer use | T1, T3 | T9 `[~]` « Rust sur les trois OS (J12j, J12k) ; saisie sous Wayland par le portail RemoteDesktop et `libei` : J14 » (report écrit) |
| 529 SnapShot (aides KDE et Hyprland) | T7 | T9 `[x]` « macOS (J12j), Windows, X11, KDE, Hyprland, Sway (J12k) ; GNOME Wayland : texte seul » |
| 485 `computer …` | T1–T6 (mêmes verbes sur Windows et Linux) | T9 complète la note de J12j : « Windows et Linux (J12k) » ; reste `[x]` |
| 723 guide de mise en place | T7 (lignes Windows et Linux) | T9 complète la note (« computer use Windows et Linux : J12k ») ; `[x]` si J12l a fusionné ses lignes d'émulateurs, sinon reste `[~]` |

**Ligne de report que J12k écrit** (§8, [J12k]) — dans `docs/features.md`, section **J14**, sous `### Reporté de J12
(spec J12 §8)` (créée par J12a) :
- `- [ ] Entrées de synthèse du computer use sous Wayland (portail RemoteDesktop, libei) et bordure de la fenêtre
  pilotée sous Wayland (R30, l. 721, l. 727)`.

## Carte du parallélisme

Ordre : **1 → (voie W : 2 ∥ voie L : 3 → 4 → 5) → 6 → 7 → 8 → 9.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/computer.proto` (section J12k), `crates/nyris-computer/{Cargo.toml,src/main.rs,src/channel.rs,src/dispatch.rs,src/windows/{mod.rs,pipe.rs,uia.rs,patterns.rs}}`, `crates/nyris-daemon/src/{computer/helper.rs,computer/peer.rs,server.rs}`, `crates/nyris-daemon/tests/computer.rs` |
| 2 | **W** (Windows) | 2 | `crates/nyris-computer/src/windows/{capture.rs,input.rs,identity.rs,keyboard.rs,clipboard.rs}`, `crates/nyris-computer/tests/windows_live.rs` |
| 2 | **L** (Linux) | 3, 4, 5 | `crates/nyris-computer/src/linux/**`, `crates/nyris-computer/tests/linux_live.rs`, `crates/nyris-daemon/src/computer/mod.rs` |
| 3 | seule | 6 | `crates/nyris-runtime/src/computer/{refused.rs,shortcuts.rs}`, `crates/nyris-computer/src/{windows,linux}/{hotkey.rs,border.rs}`, `crates/nyris-daemon/src/computer/{helper.rs,killswitch.rs}` |
| 4 | seule | 7 | `crates/nyris-daemon/src/computer/snapcap.rs`, `crates/nyris-app/src/{snapshot.rs,commands.rs,setup_guide.rs,settings_window/computer.rs}`, `crates/nyris-runtime/skills/nyris-computer-use/SKILL.md` |
| 5 | seule | 8, 9 | `.github/workflows/ci.yml`, `crates/nyris-daemon/tests/computer.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- **Deux agents lourds au plus dans le plan** (voies W et L) ; mais J12l tourne en parallèle de J12k avec son propre
  agent lourd : **en pratique, J12k avance en série (un seul agent lourd)** tant que J12l construit ; les voies W et L
  ne tournent ensemble que si J12l est en pause.
- **Fichiers partagés entre W et L** : `crates/nyris-computer/src/{dispatch.rs,channel.rs}` (chaque voie n'ajoute que
  sa branche `#[cfg(windows)]` ou `#[cfg(target_os = "linux")]`) ; `crates/nyris-computer/Cargo.toml` (sections
  `[target.'cfg(windows)'.dependencies]` et `[target.'cfg(target_os = "linux")'.dependencies]`). Règle de J6 : le
  second fusionné garde les lignes des deux.
- **Plan parallèle J12l** : fichiers communs `proto/nyris/v1/daemon.proto` (J12k n'y touche pas), `server.rs`
  (J12k : `CAPABILITIES` de `computer.v1` sur trois OS ; J12l : bras 351–353, `CAP_EMULATOR`), `setup_guide.rs`
  (lignes disjointes), `commands.rs`, `Cargo.toml`, `Cargo.lock`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`,
  `.github/workflows/ci.yml` (jobs disjoints). Le second fusionné des deux garde les lignes des deux.

**Fichiers que J12k crée :**
- aide : `crates/nyris-computer/src/windows/{mod.rs,pipe.rs,uia.rs,patterns.rs,capture.rs,input.rs,identity.rs,
  keyboard.rs,clipboard.rs,hotkey.rs,border.rs}`, `crates/nyris-computer/src/linux/{mod.rs,atspi.rs,bus.rs,
  identity.rs,x11.rs,xtest.rs,clipboard.rs,wayland.rs,capture.rs,hotkey.rs,border.rs}` ;
- tests : `crates/nyris-computer/tests/{windows_live.rs,linux_live.rs}`,
  `crates/nyris-computer/tests/fixtures/{hyprctl-clients.json,swaymsg-tree.json,proc/}`.

## Global Constraints

Celles de J12a et de J12j valent toutes ; voici, **mot pour mot entre guillemets**, ce que la spec dit de ce qui
touche J12k.

**Windows** (§5.19, §5.17)
- « `nyris-computer.exe` lancé par le démon par `daemon::spawn::isolated`, canal par tube nommé à ACL de
  l'utilisateur seul. UI Automation (`IUIAutomation`, cache de propriétés) : arbre, motifs `Invoke`, `Value`,
  `Toggle`, `SelectionItem`, `ExpandCollapse`, `RangeValue`, `Scroll`, `ScrollItem` en arrière-plan ; clavier,
  coordonnées, clic droit et glisser par `SendInput` au premier plan accordé ; captures par `windows-capture`. »
- « Sous Windows, UIPI bloque `SendInput` vers une fenêtre élevée : échec sûr, raison « fenêtre élevée ». »
- « Apps accordées : identifiant de paquet (macOS), chemin et éditeur Authenticode (Windows), chemin de l'exécutable
  (Linux). »
- R43 : « l'action s'arrête sur `NSWorkspaceDidActivateApplication` ou `EVENT_SYSTEM_FOREGROUND` (`focus_changed`) ».
- R44 : « ⌘V, Maj+Inser et l'action « Coller » sont refusés (`paste_refused`) sauf si le compteur du presse-papiers
  (`changeCount`, numéro de séquence sous Windows) est celui de la dernière écriture de l'aide ».
- `daemon::spawn::isolated` (§5.2) : « Windows : `PATH`, `SystemRoot`, `SystemDrive`, `USERPROFILE`, `LOCALAPPDATA`,
  `APPDATA`, `TEMP`, `TMP`, `ComSpec` » ; « lancement par `CreateProcessW` avec `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` ».

**Linux** (§5.19)
- « `nyris-computer`, canal stdio ; AT-SPI par `atspi` et `zbus` (`Action`, `EditableText`, `Value`, `Text`,
  `Component`) ; bus d'accessibilité vérifié (`org.a11y.Status.IsEnabled`, le guide dit comment l'activer) ; X11 :
  clavier et coordonnées par XTest (`x11rb`) au premier plan accordé. »
- R30 : « **sous Wayland, aucune entrée de synthèse en J12 (`foreground_required`, raison « Wayland : entrées en
  J14 ») ; arbre AT-SPI, actions et captures marchent ; la saisie par le portail RemoteDesktop et `libei` part en J14
  (report écrit)** ».
- « **Captures sous Linux** : X11 par `XGetImage` ; Wayland : KDE Plasma (géométrie par KWin, capture par
  `xdg-desktop-portal` puis découpe ; le fichier écrit par le portail est relu puis supprimé), Hyprland (`hyprctl
  clients -j` puis `grim -g`), Sway (`swaymsg -t get_tree` puis `grim -g`) ; GNOME : arbre sans image. Ce sont les
  « aides KDE et Hyprland » de SnapShot (l. 529). SnapShot sous Windows et Linux : même commande humaine. »
- `daemon::spawn::isolated` (§5.2) : « Linux : les mêmes [`PATH`, `HOME`, `LANG`, `TMPDIR`] plus `XDG_RUNTIME_DIR`,
  `DBUS_SESSION_BUS_ADDRESS`, et `DISPLAY`/`WAYLAND_DISPLAY` » — l'aide reçoit `DISPLAY` ou `WAYLAND_DISPLAY` (elle
  en a besoin comme la fenêtre détachée), `AT_SPI_BUS_ADDRESS` s'il est posé, et rien d'autre.

**Coupe-circuit** (R45, §5.28) : « `RegisterHotKey` sous Windows ; `XGrabKey` sous X11 ; portail GlobalShortcuts sous
Wayland), sur sa boucle principale, à part du fil des actions ; l'arrêt est un `SIGKILL` (ou `TerminateProcess`) par
le démon […] ; touche […] Ctrl+Alt+Maj+K (Windows, Linux), liée par code de touche, réglable ; si l'enregistrement
échoue, l'aide refuse toute action (`killswitch_unavailable`) » ; « sous Windows et Linux, règle AltGr de J8 (pas de
`ctrl-alt-` qui produirait un caractère) » ; « Coupe-circuit du computer use | `ctrl-alt-cmd-k` | `ctrl-alt-shift-k`
| tenu par l'aide, hors de `defaults.rs` | R45 ».

**Refus et consentement** : R42 et §5.24 comme J12j (« liste figée dans le code et testée » ; « Windows Terminal,
`conhost`, GNOME Terminal, Konsole » ; « Explorateur, Nautilus, Dolphin » « s'accordent, jamais « Toujours » ») ;
« **Arbre et texte des apps** rendus à un agent : encadrés « Contenu non fiable — app <nom> » ».

**Secrets** : « texte jamais journalisé ni gardé ; passé à l'aide par son canal, jamais par un fichier » ; valeurs
de test `factice-…`. **Atelier** (R40) : bordure Windows et X11 « couleur de l'agent », jamais l'ambre `#e0a458` ;
textes d'interface en français ; tailles par `zoom::scaled`.

**Dépendances et licences** : aucun crate neuf (écarts 1 et 2 : features de crates déjà au lock, même version) ;
licences contrôlées par `nice -n 10 cargo tree -p nyris-computer -e normal --prefix none --format '{p} {l}' --target
<triple> | sort -u` pour `x86_64-pc-windows-msvc` et `x86_64-unknown-linux-gnu` ; pas de GPL ; LGPL seulement en
liaison dynamique et signalée (aucune ici : AT-SPI et D-Bus par `zbus`, pur Rust). Aucun code GPL lu.

**Machine et tests**
- Au plus deux agents lourds (J12l compte) ; `uptime` avant une construction lourde ; `nice -n 10 cargo … -j 3` ;
  tests `-- --test-threads=3` ; tests des apps réelles derrière `live-engines`, `--test-threads=1`, en CI Windows et
  Linux (`crates/nyris-computer/tests/{windows_live,linux_live}.rs`) ; la fausse aide (`nyris-fake-computer`, J12j) en
  modes `windows`, `x11`, `wayland` pour les tests du démon sur toute machine.
- **Pas de `sleep` fixe** (attente par `until` à échéance, horloge simulée) ; **aucune commande réseau** ; aucun
  implémenteur ne lance une app de l'humain ni n'active un bus d'accessibilité sur sa machine.
- **Portes** : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-computer` ;
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p <crates> -- --test-threads=3 <filtres>` ;
  `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` ; `cargo fmt --all --check` ; sous macOS
  `cargo xtask check-tcc` (J12j) ; **porte Windows** du démon **et de l'aide** (faux compilateur C de J9a, puis
  `nice -n 10 cargo clippy -j 3 --target x86_64-pc-windows-msvc -p nyris-daemon -p nyris-computer --all-targets -- -D
  warnings` ; cible absente → noté au rapport, la CI Windows reste le filet).
- Commits : `git add <fichiers nommés>`, message en français, lignes d'attribution du dispatch ; jamais `git add -A`.

## Review Focus

1. **Une fenêtre élevée ou un bureau sécurisé** : `consent.exe` au premier plan pendant une frappe, le Gestionnaire des
   tâches lancé en administrateur, `SendInput` qui ne rend que la moitié des événements : aucune frappe n'atterrit
   ailleurs, `foreground_required` « fenêtre élevée » ou `focus_changed`, jamais un succès silencieux. → tâche 2
   (`uipi_elevated_refused`, `sendinput_partial_is_error`, `win_focus_change_stops`).
2. **Le focus qui bouge sous X11** : `_NET_ACTIVE_WINDOW` change entre deux événements XTest, une fenêtre
   `override-redirect` d'une autre app passe devant, aucun gestionnaire de fenêtres EWMH : `focus_changed`, ou refus
   d'agir au premier plan. → tâche 4 (`x11_focus_change_stops`, `x11_no_ewmh_refuses`).
3. **Une entrée qui passe quand même sous Wayland** : session Wayland avec `DISPLAY` posé (XWayland) : XTest n'est
   jamais utilisé, toute action qui demande une entrée → `foreground_required` « Wayland : entrées en J14 », la fausse
   aide ne journalise aucun événement. → tâche 5 (`wayland_no_synthetic_input`).
4. **Un coupe-circuit qui tape un caractère ou ne s'enregistre pas** : Ctrl+Alt+Maj+K vaut AltGr+Maj+K en AZERTY
   français et belge ; `XGrabKey` en `BadAccess` ; portail GlobalShortcuts absent (Sway) ou accord changé par le
   compositeur : aucun caractère produit, `killswitch_unavailable` et aucune action. → tâche 6
   (`altgr_shift_k_no_char`, `killswitch_kills_helper_win_linux`, `xgrabkey_badaccess_live`).
5. **Une app refusée sous un autre nom** : `chrome.exe` copié en `notes.exe` (éditeur Google LLC), `msedge.exe` par
   chemin court `MSEDGE~1.EXE`, `/usr/bin/x-terminal-emulator` lien vers `gnome-terminal`, `flatpak run
   org.mozilla.firefox`, `konsole` dans un snap : refusés par l'exécutable canonisé, l'éditeur signé ou l'identifiant
   Flatpak/Snap. → tâche 6 (`refused_windows_linux`).
6. **Le tube et les fichiers de capture** : un second client du tube nommé, le nom du tube cherché dans la ligne de
   commande ou l'environnement de l'aide, le fichier PNG du portail Screenshot laissé dans `~/Pictures` : refus,
   absence, fichier supprimé après lecture. → tâche 1 (`pipe_acl_user_only`, `pipe_name_not_in_argv_env`,
   `pipe_peer_pid_checked`), tâche 5 (`portal_file_deleted`).

---

### Task 1 : contrat J12k (`ComputerCapabilities` 20–29) ; aide Windows : tube hérité, UI Automation, arbre, motifs (seule)

**Files :** Create `crates/nyris-computer/src/windows/{mod.rs,pipe.rs,uia.rs,patterns.rs}`,
`crates/nyris-computer/tests/windows_live.rs` (`#![cfg(all(windows, feature = "live-engines"))]`) ; Modify
`proto/nyris/v1/computer.proto` (section `// J12k (plateformes)`), `crates/nyris-computer/{Cargo.toml,src/main.rs,
src/channel.rs,src/dispatch.rs}`, `crates/nyris-daemon/src/computer/{helper.rs,peer.rs}`,
`crates/nyris-daemon/src/server.rs`, `crates/nyris-daemon/tests/support/fake_computer.rs` (mode `windows`) ; Test :
`#[cfg(test)]` de `uia.rs`, `pipe.rs`, `crates/nyris-protocol/src/lib.rs`, `crates/nyris-daemon/tests/computer.rs`,
`windows_live.rs`.

**Interfaces :**
- Consumes : `HelperFrame`, `TreeNode`, `RawState`, `ComputerCapabilities` (J12j T1), `Helper`, `verify_helper`
  (J12j T2), `daemon::spawn::isolated`, `IsolatedSpec`, `Inherit::Handle`, `StdioMode` (J12a), `tree_text`, `diff`,
  `IndexMemo` (forme de J12j T6), `abort::check`.
- Produces :
  - `computer.proto`, section `// J12k (plateformes)` : `ComputerCapabilities { … string session_type = 20; string
    compositor = 21; bool a11y_bus = 22; bool input_available = 23; string input_unavailable_reason = 24; bool
    capture_available = 25; }` (`session_type` : `macos`, `windows`, `x11`, `wayland` ; `compositor` : `kwin`,
    `hyprland`, `sway`, `gnome`, `other`, vide hors Wayland ; 26–29 réserve).
  - démon `helper.rs` (Windows) : `CreateNamedPipeW("\\.\pipe\nyris-computer-<32 hexadécimaux aléatoires>")`,
    `PIPE_REJECT_REMOTE_CLIENTS`, une seule instance, `SECURITY_ATTRIBUTES` avec une DACL au SID de l'utilisateur
    seul ; poignée cliente ouverte par le démon, rendue héritable, posée en entrée et sortie standard de l'aide
    (`Inherit::Handle`) ; lancement par `spawn::isolated` (job `KILL_ON_JOB_CLOSE`, environnement de liste blanche) ;
    Linux : `spawn::isolated` avec `stdin: Pipe`, `stdout: Pipe`, environnement de liste blanche plus `DISPLAY` ou
    `WAYLAND_DISPLAY` et `AT_SPI_BUS_ADDRESS` ; `peer.rs` Windows : `GetNamedPipeClientProcessId` = pid lancé, sinon
    `PeerRefusal::NoPid` et fermeture ; Linux : stdio de l'enfant, aucun autre canal.
  - aide `pipe.rs` (Windows) et `channel.rs` : trames sur stdin et stdout (comme Linux), sans variable d'environnement
    ni argument ; boucle de messages Win32 sur le fil principal (raccourci, `SetWinEventHook`, bordure), actions sur un
    fil à part avec COM `COINIT_MULTITHREADED`.
  - `uia.rs` : `CUIAutomation8` ; `IUIAutomationCacheRequest` (Name, ControlType, Value, IsEnabled, HasKeyboardFocus,
    BoundingRectangle, IsPassword, RuntimeId, motifs disponibles) ; parcours `ControlViewWalker` borné (2 000,
    profondeur 64, 2 s) ; indices stables par `RuntimeId` ; `IsPassword` → `secure` (valeur jamais lue) ; apps par
    `EnumWindows` + `GetWindowThreadProcessId` (visibles, non outil), `window_id` = `HWND` ; rôles UIA → rôles du
    `tree_text` (`pub fn role_of(control_type: i32) -> &'static str`, pur).
  - `patterns.rs` : `click` → `Invoke`, sinon `Toggle`, `SelectionItem.Select`, `ExpandCollapse` ; `set_value` →
    `Value.SetValue` ou `RangeValue.SetValue` ; `scroll` → `Scroll.Scroll` ou `ScrollItem.ScrollIntoView` ;
    `secondary_action` → motif nommé (`Expand`, `Collapse`, `Toggle`, `Select`, `ScrollIntoView`) ; `type_text` sur un
    champ à `ValuePattern` sans `TextPattern2` d'insertion → `foreground_required` ; `delivery = "background"` ;
    `abort::check()` et pid admis vérifiés avant chaque appel.
  - `server.rs` : `CAP_COMPUTER` annoncée sous Windows et Linux aussi ; `capabilities` rend `session_type`,
    `input_available`, etc.
- [ ] **Step 0 : relevé** : noms de J12j et J12a (liste de « Spec ») par `grep -rn` ; `nice -n 10 cargo tree -i
  windows -e features` (version 0.62.2 tirée par gpui : l'aide prend **la même**, aucune seconde version) ; version
  de `zbus` tirée par `atspi` 0.29.0 et de `ashpd` tirée par gpui ; `grep -n "= 2[0-9];"` dans `ComputerCapabilities`
  → libres.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `j12k_capability_fields` (descripteur : champs 20–25 aux noms ci-dessus).
  - `uia.rs` : `uia_role_mapping` (pur : `UIA_ButtonControlTypeId` → `button`, `UIA_EditControlTypeId` → `text field`).
  - `tests/computer.rs` (fausse aide, mode `windows`) : `pipe_name_not_in_argv_env` (ligne de commande et
    environnement de l'enfant journalisés par la fausse aide : aucun `\\.\pipe\`, aucune variable `NYRIS_*`) ;
    `runtime_id_stable` (deux instantanés scriptés aux mêmes `RuntimeId` → mêmes indices) ;
    `uia_password_secure` (élément `IsPassword` → `••••`).
  - `windows_live.rs` (CI Windows) : `pipe_acl_user_only` (DACL du tube relue : une entrée, le SID courant) ;
    `pipe_peer_pid_checked` (un second client du tube → refusé) ; `uia_tree_notepad_live` (Bloc-notes : arbre avec la
    zone d'édition) ; `uia_set_value_live` (Bloc-notes : `set_value` puis relecture).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-computer` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-computer -p nyris-daemon --
  --test-threads=3 j12k_capability uia_role pipe_name runtime_id uia_password` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; série `live-engines` en CI Windows ; portes ; porte Windows du démon et de l'aide.
- [ ] **Step 5 : commit** « computer use : aide Windows, tube hérité, UI Automation ».

### Task 2 : Windows — captures, `SendInput` au premier plan, vérification avant chaque événement, UIPI, collage, disposition, identité (voie W)

**Files :** Create `crates/nyris-computer/src/windows/{capture.rs,input.rs,identity.rs,keyboard.rs,clipboard.rs}` ;
Modify `crates/nyris-computer/src/{dispatch.rs,windows/mod.rs}`, `crates/nyris-daemon/src/computer/gate.rs` (identité
Windows dans `AppIdentity`) ; Test : `#[cfg(test)]` de `input.rs`, `keyboard.rs`, `identity.rs`,
`crates/nyris-computer/tests/windows_live.rs`, `crates/nyris-daemon/tests/computer.rs`.

**Interfaces :**
- Consumes : `abort::check`, `paste_allowed`, `is_paste_combo`, `is_paste_element` (J12j T10), `blocked` (J12j T10),
  `AppIdentity`, `refusal` (J12j T4), `ShotOptions`, `image` 0.25.10, `windows-capture` 1.5.0.
- Produces :
  - `capture.rs` : `pub fn window(hwnd: isize, opts: &v1::ShotOptions) -> Result<(Vec<u8>, &'static str), String>`
    (Windows.Graphics.Capture par `windows-capture` sur le `HWND`, une image puis arrêt ; échelle, bord, PNG ou JPEG ;
    fenêtre réduite → `Err`, arbre sans image).
  - `input.rs` : `pub fn guard_before_event(gate: &v1::HelperGate) -> Result<(), v1::Error>` (`GetForegroundWindow` =
    `gate.window_id` et `GetWindowThreadProcessId` = pid admis, sinon `focus_changed`) ; `SetWinEventHook(
    EVENT_SYSTEM_FOREGROUND)` sur la boucle de messages → `FOCUS_LOST` ; premier plan : `SetForegroundWindow` après
    `AttachThreadInput` borné, vérifié, sinon `foreground_required` ; humain actif : `GetLastInputInfo` < 1 s avant la
    première frappe → `user_active`, puis crochets `WH_KEYBOARD_LL` et `WH_MOUSE_LL` (événements sans
    `LLKHF_INJECTED` / `LLMHF_INJECTED` = humain) → arrêt `user_active` ; `pub fn send(inputs: &[INPUT]) -> Result<(),
    v1::Error>` (`SendInput` qui rend moins d'événements que demandés → erreur, jamais un succès) ; cible élevée
    (`OpenProcessToken` + `TokenElevation`, ou niveau d'intégrité supérieur à celui de l'aide) →
    `foreground_required` avec `reason = "fenêtre élevée"` **avant** tout `SendInput` ; pointeur rendu à sa place ;
    appui et relâche des modificateurs dans le même appel (R45).
  - `keyboard.rs` : `pub fn strokes(hkl: isize, text: &str) -> Vec<INPUT>` (`VkKeyScanExW` avec `GetKeyboardLayout` du
    fil de la fenêtre visée, AZERTY compris ; caractère absent → `KEYEVENTF_UNICODE`) ; combinaisons par `VK_*`.
  - `clipboard.rs` : `pub fn sequence() -> u64` (`GetClipboardSequenceNumber`) ; `paste_text` : sauvegarde des formats
    texte, écriture `CF_UNICODETEXT`, numéro gardé comme « dernière écriture de l'aide », Ctrl+V au premier plan,
    relecture de l'arbre (échéance 1 s), restauration ; tout autre collage → `paste_allowed`, sinon `paste_refused`.
  - `identity.rs` : `pub fn identity(pid: u32) -> Identity { exe: PathBuf, publisher: Option<String> }`
    (`QueryFullProcessImageNameW`, canonisé par `GetFinalPathNameByHandleW` (noms courts `~1` résolus) ; éditeur par
    `WinVerifyTrust` + `CryptQueryObject` → nom du signataire) ; la clé d'accord Windows est le chemin canonisé ;
    l'éditeur est affiché et comparé : un exécutable dont l'éditeur change perd l'accord (`NotGranted`, nouvelle
    carte) ; `ComputerApp.exe` et `publisher` remplis.
- [ ] **Step 1 : tests rouges** : `sendinput_partial_is_error` (`SendInput` simulé qui rend 1 sur 2 → `Err`) ;
  `uipi_elevated_refused` (cible simulée élevée → `foreground_required`, raison « fenêtre élevée », aucun `SendInput`)
  ; `win_focus_change_stops` (fausse aide en mode `windows` : `EVENT_SYSTEM_FOREGROUND` scripté au 3e événement →
  `focus_changed`, 3 reçus) ; `win_paste_guard` (numéro de séquence égal → permis ; autre → `paste_refused`) ;
  `vk_azerty` (CI Windows : disposition 0x040C chargée par `LoadKeyboardLayoutW` dans le test : `a`, `q`, `@`, `é`,
  `€` → touches attendues) ; `identity_publisher_change_drops_grant` ; `short_path_canonical` (`MSEDGE~1.EXE` →
  `msedge.exe`) ; `capture_notepad_live`, `sendinput_notepad_live` (CI Windows, `live-engines`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-computer -p nyris-daemon --
  --test-threads=3 sendinput_partial uipi_elevated win_focus win_paste vk_azerty identity_publisher short_path` → FAIL
  (CI Windows pour les tests `#[cfg(windows)]`).
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon et de l'aide.
- [ ] **Step 5 : commit** « computer use : Windows — captures, SendInput gardé, UIPI, identité ».

### Task 3 : aide Linux — canal stdio, AT-SPI, arbre, actions, bus d'accessibilité (voie L)

**Files :** Create `crates/nyris-computer/src/linux/{mod.rs,atspi.rs,bus.rs,identity.rs}`,
`crates/nyris-computer/tests/linux_live.rs` (`#![cfg(all(target_os = "linux", feature = "live-engines"))]`),
`crates/nyris-computer/tests/fixtures/proc/` ; Modify `crates/nyris-computer/{Cargo.toml,src/main.rs,src/channel.rs,
src/dispatch.rs}`, `crates/nyris-daemon/src/computer/mod.rs`, `crates/nyris-daemon/tests/support/fake_computer.rs`
(modes `x11`, `wayland`) ; Test : `#[cfg(test)]` de `atspi.rs`, `identity.rs`, `bus.rs`, `tests/computer.rs`,
`linux_live.rs`.

**Interfaces :**
- Consumes : `atspi` 0.29.0, `zbus` (version de `atspi`), `TreeNode`, `RawState`, `IndexMemo`, `abort::check`.
- Produces :
  - `bus.rs` : `pub async fn enabled() -> bool` (`org.a11y.Status.IsEnabled` sur le bus de session) ; `pub async fn
    address() -> Option<String>` (`org.a11y.Bus.GetAddress`) ; jamais écrit par Nyris ; bus coupé → tout verbe d'arbre
    ou d'action en `computer_permission_missing` « Le bus d'accessibilité est coupé : voir Mise en place » ;
    `capabilities.a11y_bus`.
  - `atspi.rs` : apps du registre (`Accessible` racine) avec pid (`GetConnectionUnixProcessID`) ; arbre borné (2 000,
    64, 2 s) par lots ; indices stables par chemin d'objet D-Bus ; rôle `password text` ou état `SENSITIVE`… →
    `secure` ; actions : `Action.DoAction` (`click`, `press`, `activate`, actions nommées), `EditableText.
    SetTextContents` et `InsertText` au curseur (`Text.CaretOffset`), `Value.SetCurrentValue`, `Component.ScrollTo` ;
    `delivery = "background"` ; `pub fn role_of(role: atspi::Role) -> &'static str` (pur).
  - `identity.rs` (pur sur un `/proc` injecté) : `pub fn identity(proc_root: &Path, pid: u32) -> Identity { exe,
    flatpak_id, snap_name }` (`/proc/<pid>/exe` canonisé ; Flatpak : `/proc/<pid>/root/.flatpak-info` (`[Application]
    name`) ; Snap : chemin `/snap/<nom>/`) ; clé d'accord Linux = chemin canonisé de l'exécutable, ou identifiant
    Flatpak, ou nom de Snap.
  - `capabilities` : `session_type` lu de `XDG_SESSION_TYPE` (sinon `WAYLAND_DISPLAY`, puis `DISPLAY`) ; `compositor`
    (tâche 5).
- [ ] **Step 1 : tests rouges** : `atspi_role_mapping` ; `flatpak_identity` (`/proc` de test : `org.mozilla.firefox`) ;
  `snap_identity` ; `exe_canonical_through_symlink` (`/usr/bin/x-terminal-emulator` → `gnome-terminal-server`) ;
  `bus_off_permission_missing` (fausse aide en mode `x11`, bus coupé scripté → `computer_permission_missing`) ;
  `atspi_tree_live`, `atspi_set_text_live` (CI Linux : Xvfb, `at-spi2-core`, `zenity --entry`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-computer -p nyris-daemon --
  --test-threads=3 atspi_role flatpak_identity snap_identity exe_canonical bus_off` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « computer use : aide Linux, AT-SPI, bus d'accessibilité ».

### Task 4 : X11 — captures `XGetImage`, XTest au premier plan, vérification avant chaque événement, collage (voie L)

**Files :** Create `crates/nyris-computer/src/linux/{x11.rs,xtest.rs,clipboard.rs}` ; Modify
`crates/nyris-computer/{Cargo.toml,src/dispatch.rs,src/linux/mod.rs}` ; Test : `#[cfg(test)]` de `xtest.rs`,
`clipboard.rs`, `linux_live.rs`.

**Interfaces :**
- Consumes : `x11rb` 0.13.2 (`xtest`, `xfixes`, `screensaver`), `abort::check`, `paste_allowed`, `blocked`,
  `nyris_keyboard::keystrokes` (J12j T11, table pure) pour l'ordre des frappes.
- Produces :
  - `x11.rs` : fenêtre d'une app par `_NET_CLIENT_LIST` + `_NET_WM_PID` ; capture par `XGetImage` de la fenêtre → PNG ou
    JPEG ; fenêtre non affichée → arbre sans image.
  - `xtest.rs` : `pub fn guard_before_event(conn, gate) -> Result<(), v1::Error>` (`_NET_ACTIVE_WINDOW` = fenêtre visée
    et `_NET_WM_PID` = pid admis ; sans gestionnaire EWMH (`_NET_SUPPORTING_WM_CHECK` absent) → `foreground_required`
    « gestionnaire de fenêtres sans EWMH ») ; `PropertyNotify` sur la racine → `FOCUS_LOST` ; humain actif : extension
    `screensaver` `QueryInfo` (`ms_since_user_input` < 1 000 avant la première frappe → `user_active`), relu avant
    chaque événement (les événements XTest remettent ce compteur à zéro : l'aide relève l'horodatage de sa dernière
    injection et ne compte comme humain qu'une remise à zéro postérieure de plus de 50 ms) ; premier plan par
    `_NET_ACTIVE_WINDOW` (message client, source 2) puis vérifié ; frappes par `FakeInput` ; caractère sans touche
    dans `GetKeyboardMapping` → remappage d'un code libre le temps d'une frappe, rendu après ; pointeur rendu à sa
    place ; modificateurs appuyés et relâchés dans le même appel.
  - `clipboard.rs` : compteur tenu par XFixes `SelectionNotify` sur `CLIPBOARD` ; l'aide possède la sélection quand
    elle écrit (`paste_text`) et garde le compteur ; `paste_allowed(compteur, dernière écriture)` et propriétaire =
    aide ; restauration des cibles texte relues avant.
- [ ] **Step 1 : tests rouges** : `x11_user_active_ignores_own_injection` (pur : horodatages d'injection et remises à
  zéro scriptés) ; `x11_paste_guard` (pur) ; `x11_focus_change_stops` (`linux_live`, Xvfb + deux fenêtres :
  activation de l'autre après le 3e événement → `focus_changed`) ; `x11_no_ewmh_refuses` (Xvfb sans gestionnaire de
  fenêtres) ; `x11_capture_live` ; `xtest_azerty_live` (`setxkbmap fr` sous Xvfb : `a`, `q`, `@`, `é`, `€`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-computer -- --test-threads=3 x11_user_active x11_paste` →
  FAIL ; les tests `live` en CI Linux.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « computer use : X11, captures et XTest gardés ».

### Task 5 : Wayland — aucune entrée de synthèse (R30) ; captures KDE (portail + KWin), Hyprland et Sway (`grim`), GNOME sans image (voie L)

**Files :** Create `crates/nyris-computer/src/linux/{wayland.rs,capture.rs}`,
`crates/nyris-computer/tests/fixtures/{hyprctl-clients.json,swaymsg-tree.json}` ; Modify
`crates/nyris-computer/src/{dispatch.rs,linux/mod.rs}`, `crates/nyris-daemon/src/computer/mod.rs` ; Test :
`#[cfg(test)]` de `wayland.rs`, `capture.rs`, `tests/computer.rs`.

**Interfaces :**
- Consumes : `ashpd` (portail Screenshot), `zbus` (script KWin sur `org.kde.KWin /Scripting`), `std::process::Command`
  (écart 5), `image`.
- Produces :
  - `wayland.rs` (pur pour la détection et l'analyse) : `pub enum Compositor { Kwin, Hyprland, Sway, Gnome, Other }` ;
    `pub fn compositor(env: &dyn Fn(&str) -> Option<String>) -> Compositor` (`XDG_CURRENT_DESKTOP`,
    `HYPRLAND_INSTANCE_SIGNATURE`, `SWAYSOCK`) ; `pub fn hypr_geometry(json: &str, pid: u32) -> Option<Rect>` ;
    `pub fn sway_geometry(json: &str, pid: u32) -> Option<Rect>` ; `pub const NO_INPUT: &str = "Wayland : entrées en
    J14";`.
  - **aucune entrée sous Wayland** : `capabilities.input_available = false`, `input_unavailable_reason = NO_INPUT` ;
    toute voie qui demanderait un événement (coordonnées, touches, `drag`, `paste_text`, `hotkey`) →
    `foreground_required` avec `reason = NO_INPUT` ; **XTest jamais utilisé dans une session Wayland**, même avec
    `DISPLAY` posé (XWayland) ; arbre et actions AT-SPI (tâche 3) marchent.
  - `capture.rs` : `pub fn run_tool(program: &str, args: &[&str], env: &dyn Fn(&str) -> Option<String>) ->
    io::Result<Vec<u8>>` (règle de l'écart 5 : `env_clear`, liste blanche, entrée nulle, sortie en tube, borne 64 Mio,
    échéance 5 s) ; KDE : géométrie par un script KWin chargé sur D-Bus, capture du bureau par
    `org.freedesktop.portal.Screenshot` (`interactive: false`), fichier écrit par le portail **relu puis supprimé**,
    découpé à la géométrie ; Hyprland : `hyprctl clients -j` puis `grim -g "<x>,<y> <l>x<h>" -` (PNG sur stdout, aucun
    fichier) ; Sway : `swaymsg -t get_tree` puis `grim -g … -` ; GNOME et autres : arbre sans image,
    `screenshot_error` « Capture indisponible sous GNOME Wayland » ; outil absent → `screenshot_error` « <outil>
    introuvable : voir Mise en place » ; `capabilities.capture_available`.
- [ ] **Step 1 : tests rouges** : `compositor_detect` ; `hypr_geometry_parse`, `sway_geometry_parse` (sorties en
  fichiers de test) ; `run_tool_env_whitelist` (outil de test qui écrit son environnement et ses descripteurs ouverts :
  seules les clés de la liste, descripteurs {0, 1, 2}) ; `portal_file_deleted` (portail simulé sur un bus D-Bus de test
  (`dbus-daemon --session` lancé par le test, sans réseau) : fichier supprimé après lecture) ;
  `wayland_no_synthetic_input` (fausse aide en mode `wayland` avec `DISPLAY` : `type_text` → `foreground_required`,
  `reason == "Wayland : entrées en J14"`, aucun événement journalisé) ; `gnome_tree_without_image`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-computer -p nyris-daemon --
  --test-threads=3 compositor_detect hypr_geometry sway_geometry run_tool portal_file wayland_no gnome_tree` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « computer use : Wayland sans entrées, captures KDE, Hyprland, Sway ».

### Task 6 : refus permanents par identité réelle ; raccourcis Windows et Linux ; coupe-circuit ; bordure (seule)

**Files :** Create `crates/nyris-computer/src/windows/{hotkey.rs,border.rs}`, `crates/nyris-computer/src/linux/
{hotkey.rs,border.rs}` ; Modify `crates/nyris-runtime/src/computer/{refused.rs,shortcuts.rs}`,
`crates/nyris-computer/src/{main.rs,dispatch.rs,windows/mod.rs,linux/mod.rs}`, `crates/nyris-daemon/src/computer/
{helper.rs,killswitch.rs}` ; Test : `#[cfg(test)]` de `refused.rs`, `shortcuts.rs`, des deux `hotkey.rs`,
`tests/computer.rs`, `windows_live.rs`, `linux_live.rs`.

**Interfaces :**
- Consumes : `refusal`, `AppIdentity`, `blocked`, `parse` (J12j T4, T10), `parse_chord` (J12j T12), `Helper::kill`,
  `killswitch::stop` (J12j T12), `HelperConfig.border_rgb` (ton de l'agent, R40), identités des tâches 2 et 3.
- Produces :
  - `refused.rs` : `AppIdentity.exe` et `publisher` lus (tâches 2, 3) ; Windows (exécutable canonisé, insensible à la
    casse, **et** éditeur) : un exécutable signé par Google LLC, Mozilla Corporation, Brave Software, Opera Norway,
    Vivaldi Technologies, The Browser Company, ou par Microsoft Corporation avec le nom produit Edge, est refusé quel
    que soit son nom ; `CredentialUIBroker.exe`, `consent.exe`, `LogonUI.exe`, `Taskmgr.exe`, `SystemSettings.exe`,
    `mmc.exe` ; Linux (exécutable canonisé, identifiant Flatpak ou nom de Snap) : `org.mozilla.firefox`,
    `org.chromium.Chromium`, `com.google.Chrome`, `com.brave.Browser`, `org.keepassxc.KeePassXC`,
    `com.bitwarden.desktop`, agents polkit (`polkit-gnome-authentication-agent-1`, `polkit-kde-authentication-agent-1`,
    `polkit-mate-authentication-agent-1`, `lxpolkit`), terminaux (`gnome-terminal-server`, `konsole`, `kitty`,
    `alacritty`, `wezterm-gui`, `ghostty`, `xterm`, `tilix`, `foot`, `xfce4-terminal`, `terminator`, `ptyxis`) ;
    gestionnaires de fichiers (`explorer.exe`, `nautilus`, `dolphin`) : accord « une fois » seulement.
  - `shortcuts.rs` : listes Windows (Alt+F4, Win+L, Ctrl+Maj+Échap, Ctrl+Alt+Suppr, Win+Tab, Win+R) et Linux (keysyms
    d'arrêt et de veille, économiseur, `switch_vt_*`, `terminate_server`, Ctrl+Alt+Suppr, Ctrl+Alt+⌫, Ctrl+Alt+F1–F12,
    Ctrl+Alt+L, Super+L, Alt+F4) testées ligne à ligne.
  - `windows/hotkey.rs` : `RegisterHotKey(NULL, id, MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, VK_K)` sur le fil
    de la boucle de messages ; `WM_HOTKEY` → `ABORT` puis `HelperNotice::killswitch` ; échec →
    `killswitch_registered = false` ; arrêt par le démon : `TerminateProcess` (job).
  - `linux/hotkey.rs` : X11 : `XGrabKey` sur la racine, keycode de `K`, `Control|Mod1|Shift` et les variantes `Mod2`
    (Verr. Num.) et `Lock` ; `BadAccess` → non enregistré ; Wayland : portail `org.freedesktop.portal.GlobalShortcuts`
    (`CreateSession`, `BindShortcuts` avec l'accord préféré `CTRL+ALT+SHIFT+k`, signal `Activated`) ; portail absent,
    liaison refusée ou accord changé par le compositeur → non enregistré, l'accord retenu est montré dans Réglages ;
    arrêt par le démon : `SIGKILL`.
  - `windows/border.rs` : fenêtre `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE |
    WS_EX_TOPMOST`, cadre à `border_rgb` ; `linux/border.rs` : X11 : quatre fenêtres `override-redirect` minces, sans
    entrée (région d'entrée vide par XFixes) ; Wayland : aucune (écart 3).
- [ ] **Step 1 : tests rouges** : `refused_windows_linux` (chaque entrée ; `chrome.exe` copié en `notes.exe` avec
  éditeur Google LLC → refusé ; lien `x-terminal-emulator` → refusé après canonisation ; Flatpak `org.mozilla.firefox`
  → refusé ; `notepad.exe`, `gedit` → permis ; `explorer.exe` `always` → refusé) ; `blocked_combos_windows_linux`
  (chaque ligne d'Orca) ; `altgr_shift_k_no_char` (CI Windows : `ToUnicodeEx` de `VK_K` avec Ctrl+Alt+Maj sur 0x040C et
  0x080C → aucun caractère) ; `killswitch_kills_helper_win_linux` (fausse aide en modes `windows` et `x11` : raccourci
  simulé → aide tuée, interrupteur coupé, accords `once` retirés ; enregistrement refusé → `killswitch_unavailable`) ;
  `border_uses_agent_tone_win_x11` (jamais `#e0a458`) ; `xgrabkey_badaccess_live` (Xvfb : un premier client saisit la
  touche → l'aide non enregistrée) ; `registerhotkey_live` (CI Windows).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-computer -p
  nyris-daemon -- --test-threads=3 refused_windows blocked_combos_windows altgr_shift killswitch_kills_helper_win
  border_uses_agent_tone_win` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon et de l'aide.
- [ ] **Step 5 : commit** « computer use : refus par identité réelle, coupe-circuit Windows et Linux, bordure ».

### Task 7 : SnapShot sous Windows et Linux ; lignes du guide ; skill (seule)

**Files :** Modify `crates/nyris-computer/src/{dispatch.rs,windows/mod.rs,linux/mod.rs}`,
`crates/nyris-daemon/src/computer/snapcap.rs`, `crates/nyris-app/src/{snapshot.rs,commands.rs,setup_guide.rs,
settings_window/computer.rs}`, `crates/nyris-runtime/skills/nyris-computer-use/SKILL.md` ; Test : `#[cfg(test)]` de
`setup_guide.rs`, `settings_window/computer.rs`, `tests/computer.rs`, `windows_live.rs`, `linux_live.rs`.

**Interfaces :**
- Consumes : `snapshot_capture` (J12j T15), captures des tâches 2, 4, 5, arbres des tâches 1, 3, `refusal` (tâche 6),
  `SetupLine`, `SetupState`, `SetupSource`, `register` (J12b), `ComputerCapabilities` 20–25.
- Produces :
  - `snapshot_capture` servi par l'aide Windows et Linux ; KDE, Hyprland, Sway : image et arbre ; GNOME Wayland : arbre
    seul, et le brouillon dit « Image indisponible sous GNOME Wayland » ; aucune app refusée capturable ; palette
    « Capturer une fenêtre… » sur les trois OS (condition d'OS de J12j retirée de `commands.rs`).
  - `setup_guide.rs` : Linux « Computer use : bus d'accessibilité » (commandes `gsettings set
    org.gnome.desktop.interface toolkit-accessibility true` ; KDE : Réglages système > Accessibilité ; apps Qt :
    `QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1`), « Session Wayland : entrées en J14 » (ligne d'avertissement au ton neutre,
    jamais ambre ; détail : arbre et captures marchent), « Outils de capture » (`grim`, `hyprctl`, `swaymsg` selon le
    compositeur, avec la commande d'installation et « Copier »), « Coupe-circuit » (rouge si non enregistré, avec
    l'accord retenu par le portail) ; Windows « Computer use : UI Automation » (verte), « Coupe-circuit ».
  - `settings_window/computer.rs` : libellés par OS (« Ctrl+Alt+Maj+K » ; « Premier plan permis » sous Wayland grisé
    avec « Wayland : entrées en J14 ») ; « Autorisations » macOS masquées hors macOS.
  - `SKILL.md` : paragraphes Windows (premier plan, fenêtres élevées) et Linux (bus, Wayland sans entrées).
- [ ] **Step 1 : tests rouges** : `snapshot_win_linux_refused` (fausse aide en modes `windows` et `x11` : `cmd.exe`,
  `konsole` → `app_denied`) ; `snapshot_gnome_tree_only` ; `setup_lines_linux` (X11, Wayland KDE, Wayland GNOME, bus
  coupé, `grim` absent) ; `setup_lines_windows` ; `settings_labels_by_os` ; `snapshot_notepad_live` (CI Windows) ;
  `snapshot_x11_live` (CI Linux).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 snapshot_win_linux snapshot_gnome setup_lines_linux setup_lines_windows settings_labels` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « SnapShot : Windows, X11, KDE, Hyprland, Sway ; guide Windows et Linux ».

### Task 8 : CI Windows et Linux sur une app de test par OS (seule)

**Files :** Modify `.github/workflows/ci.yml` ; Test : jobs de CI, `crates/nyris-computer/tests/{windows_live.rs,
linux_live.rs}`.

**Interfaces :**
- Consumes : tests `live-engines` des tâches 1 à 7.
- Produces :
  - job Windows (`windows-latest`) : construction de l'aide, Bloc-notes (`notepad.exe`), `nice`-équivalent absent :
    `cargo test -j 3 -p nyris-computer --features live-engines --test windows_live -- --test-threads=1` ;
  - job Linux (`ubuntu-latest`) : `apt-get install xvfb at-spi2-core zenity x11-xkb-utils dbus-x11` (paquets de
    l'image, aucun téléchargement par les tests eux-mêmes) ; `dbus-run-session -- xvfb-run -a` autour de `cargo test
    -j 3 -p nyris-computer --features live-engines --test linux_live -- --test-threads=1` ; bus d'accessibilité
    allumé dans la session de test (`gsettings` ou `AT_SPI_BUS_ADDRESS` de `at-spi-bus-launcher`) ;
  - ces jobs ne tournent que si les fichiers de `crates/nyris-computer/**` ou `crates/nyris-runtime/src/computer/**`
    changent, et une fois par jour sur `main` (spec §10 Q3).
- [ ] **Step 0 :** `notepad.exe` présent sur l'image `windows-latest` (un pas `where notepad` de vérification) ; sinon
  Bloc-notes remplacé par `charmap.exe` et le rapport le dit.
- [ ] **Step 1 :** les jobs ajoutés, poussés sur la branche du plan → la CI échoue tant que les tests `live` ne sont
  pas tous verts (rouge attendu au premier passage si un test `live` n'a jamais tourné).
- [ ] **Step 2 :** corriger la tâche en cause, jamais le test, jusqu'au vert.
- [ ] **Step 3 :** portes locales ; porte Windows du démon et de l'aide.
- [ ] **Step 4 : commit** « CI : computer use sous Windows (Bloc-notes) et Linux (Xvfb, AT-SPI) ».

### Task 9 : bout en bout, notices, `features.md`, report vers J14 (seule)

**Files :** Modify `crates/nyris-daemon/tests/computer.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - `computer_end_to_end_win_linux` (fausse aide, modes `windows`, `x11`, `wayland`) : humain allume → agent
    `get_app_state` → 3 et carte → `ONCE` → `get_app_state` → `set_value` → `type_text` (Windows et X11 : premier
    plan accordé, `delivery == "foreground"` ; Wayland : `foreground_required`, `reason == "Wayland : entrées en
    J14"`) → coupe-circuit → interrupteur coupé ;
  - notices : vérifier que `THIRD_PARTY_NOTICES.md` nomme `windows`, `windows-capture`, `atspi`, `zbus`, `x11rb`,
    `ashpd` (sinon les ajouter, licences relevées par `cargo tree`) ; crédits d'Orca de J12j complétés par
    `native/computer-use-windows` et `native/computer-use-linux` (formes) ;
  - `features.md` : table « Lignes de docs/features.md » de ce plan ; ligne de report J14.
- [ ] **Step 1 :** test rouge `computer_end_to_end_win_linux`.
- [ ] **Step 2 :** → PASS ; notices ; `features.md`.
- [ ] **Step 3 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p
  nyris-computer`, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, clippy du
  workspace, porte Windows du démon et de l'aide, `cargo fmt --all --check`, `cargo xtask check-tcc` (macOS) ; CI
  Windows et Linux vertes.
- [ ] **Step 4 : commit** « J12k : bout en bout, notices, features.md, report Wayland vers J14 ».

**Vérification manuelle (propriétaire, non faite par les agents) :** captures KDE Plasma et Hyprland (spec §6) sur une
session réelle ; Ctrl+Alt+Maj+K sous Windows en AZERTY sans caractère produit ; un `type-text` dans le Bloc-notes au
premier plan accordé, interrompu par un mouvement de souris.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Entrées de synthèse sous Wayland (portail RemoteDesktop, `libei`), bordure sous Wayland (report écrit) | J14 |
| `computer_*` hors du lien distant ; cartes `CONSENT_COMPUTER_*` répondables du téléphone avec preuve humaine | J12m |
| Signature de `nyris-computer.exe` (Authenticode de Nyris) et installateur | J14a |

## Self-review

- **Couverture de la spec** : §5.19 Windows : `spawn::isolated` et tube à ACL → 1 ; UIA et motifs → 1 ; `SendInput`
  au premier plan accordé, clic droit, glisser → 2 ; captures `windows-capture` → 2. Linux : stdio, AT-SPI (`Action`,
  `EditableText`, `Value`, `Text`, `Component`) → 3 ; bus vérifié et guide → 3, 7 ; X11 XTest → 4 ; R30 → 5 ; captures
  X11 → 4, Wayland KDE, Hyprland, Sway, GNOME → 5 ; SnapShot → 7. §5.17 pour Windows et Linux : identité (chemin,
  éditeur Authenticode, exécutable) → 2, 3, 6 ; UIPI → 2 ; R43 (`EVENT_SYSTEM_FOREGROUND`, `_NET_ACTIVE_WINDOW`) → 2,
  4 ; R44 (numéro de séquence, XFixes) → 2, 4 ; raccourcis → 6 ; R45 (`RegisterHotKey`, `XGrabKey`, GlobalShortcuts,
  `TerminateProcess`, `SIGKILL`) → 6 ; bordure → 6 ; `user_active` → 2, 4. §5.28 règle AltGr → 6. §6 app de test par OS
  en CI (UIA, AT-SPI) → 8 ; vérification manuelle des captures KDE et Hyprland → 9. §8 report J14 → 9. **Hors de ce
  plan** : contrat et macOS (J12j) ; distant (J12m) ; entrées Wayland (J14).
- **Types** : `ComputerCapabilities` 20–25 (T1) ; `exe`, `publisher`, `reason` de J12j remplis (T2, T3, T5) ;
  `Identity` (T2, T3) consommée par `AppIdentity` et `refusal` (T6) ; `Compositor`, `NO_INPUT` (T5) repris par T7 ;
  aucun type neuf hors de l'aide ; `daemon::spawn::isolated` et `Inherit::Handle` de J12a, `Helper`, `verify_helper`,
  `killswitch::stop` de J12j repris sans changement de signature.
- **Review Focus** : six lignes, chacune avec son test nommé (T1, T2, T4, T5, T6).
- **Proportion** : signatures, listes fermées, valeurs et assertions ; aucun corps de fonction. **Neuf tâches**, nombre
  de la table du §7.
