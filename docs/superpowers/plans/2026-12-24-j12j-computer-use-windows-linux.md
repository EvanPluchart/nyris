# J12j — Computer use sous Windows et Linux : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j12*.md` et la spec
> `2026-12-28-j12-navigateur-emulateur-computer-use-design.md` (lettres décalées à partir de J12e). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12j (9 tâches) part de **J12i fusionné** (et de J12g, fusionné à côté), **en parallèle de J12k** (un
agent lourd chacun) ; J12l part ensuite de J12j et J12k fusionnés. Table des numéros, règles du coordinateur et
portées : `2026-12-24-j12a-moteur-profils.md` ; contrat, garde, accords, journal et CLI : `2026-12-24-j12i-computer-use-
macos.md`, repris tels quels.

**Goal :** le même `nyris computer …` marche sous Windows (UI Automation, `SendInput` au premier plan accordé,
Windows.Graphics.Capture) et sous Linux (AT-SPI ; X11 : XTest et `XGetImage` ; Wayland : arbre, actions AT-SPI et
captures KDE, Hyprland et Sway, **sans entrée de synthèse** jusqu'à J14), avec les mêmes refus permanents, la même
garde avant chaque événement, la même garde du collage et un coupe-circuit tenu par l'aide ; SnapShot suit.

**Architecture :**
- **Protocole** : section `// J12j` de `computer.proto` ; champs 100–109 ajoutés aux messages de J12i ; aucune
  requête neuve.
- **Aide** : `crates/nyris-computer/src/windows/{mod.rs,uia.rs,patterns.rs,capture.rs,input.rs,identity.rs,
  keyboard.rs,hotkey.rs,border.rs,clipboard.rs}` et `crates/nyris-computer/src/linux/{mod.rs,atspi.rs,bus.rs,x11.rs,
  xtest.rs,capture.rs,wayland.rs,hotkey.rs,border.rs,clipboard.rs}` ; `src/channel.rs` (J12i) gagne le tube hérité
  (Windows) et stdio (Linux).
- **Runtime** (pur) : `crates/nyris-runtime/src/computer/{refused.rs,shortcuts.rs,paste.rs}` (J12i) : listes Windows
  et Linux complétées et testées.
- **Démon** : `crates/nyris-daemon/src/computer/{helper.rs,peer.rs}` (J12i) : lancement direct par `spawn_durable`,
  tube nommé à ACL de l'utilisateur seul sous Windows, stdio sous Linux ; `server.rs` : `CAP_COMPUTER` sur les trois
  OS.
- **App** : `setup_guide.rs` (lignes Linux et Windows), `settings_window/computer.rs` (libellés par OS),
  `snapshot.rs` (J12i : sans changement d'interface).
- **CI** : `.github/workflows/ci.yml` : Windows (Bloc-notes) et Linux (Xvfb, bus AT-SPI, app GTK de test).

**Tech Stack :** Rust 1.100.1 ; **déjà au lock** (spec §3) : crate `windows` (même version que gpui, relevée au Step 0
de la tâche 1 : 0.61.3 ou 0.62.2) avec les features `Win32_UI_Accessibility`, `Win32_UI_Input_KeyboardAndMouse`,
`Win32_System_Com`, `Win32_Security_WinTrust`, `Win32_Security_Cryptography`, `Win32_UI_WindowsAndMessaging`,
`Win32_System_DataExchange`, `Win32_Graphics_Gdi` ; `windows-capture` 1.5.0 ; `atspi` 0.29.0 et `zbus` (versions du
lock) ; `x11rb` 0.13.2 avec les features `xtest`, `xinput`, `xfixes`, `composite` ; `image` 0.25.10. Commandes
système facultatives : `grim`, `hyprctl`, `swaymsg` (Linux). Aucun crate neuf.

**Spec :** `docs/superpowers/specs/2026-12-24-j12-navigateur-emulateur-computer-use-design.md` §5.14 (tout ce qui
nomme Windows, Linux, Wayland, `SendInput`, XTest, UIPI, `EVENT_SYSTEM_FOREGROUND`, numéro de séquence) ; §5.16 en
entier ; §5.19 (l. 727) ; §5.20 (bus d'accessibilité, `grim`, `hyprctl`, `swaymsg`) ; §5.25 (Ctrl+Alt+Maj+K, règle
AltGr de J8) ; §6 (refus par OS, raccourcis par OS, garde du collage, `computer_focus_change_stops`,
`computer_killswitch`) ; §7 « J12j » ; §9 décision « Wayland : entrées en J14 ». Contrôle du constructeur :
`.superpowers/sdd/j12-spec-builder-check.md` (tâche 1 sous-dimensionnée : découpée en étapes de test). Plans amont :
`2026-12-24-j12i-computer-use-macos.md` (tout le computer use), `2026-12-24-j12a-moteur-profils.md` (`spawn_durable`,
`Inherit::Handle`, test `pipe_and_data_dir_acl`), `2026-12-24-j8a-*.md` (règle AltGr).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone
`/Users/e-pluchart/projects/perso/.refs/orca` : `native/computer-use-windows/`, `native/computer-use-linux/` (lus pour
la forme des sessions et des motifs, **jamais** recopiés : PowerShell et Python d'Orca, Rust ici), règles de capture
GNOME, KDE, Hyprland, Sway de `src/main/computer/`. Combinaisons bloquées : déjà créditées par J12i (Orca et
vercel-labs/agent-desktop, Apache-2.0).

**Écart avec la spec §7 :** aucun dans l'ordre (neuf tâches). Précisions :
- **Bordure** de la fenêtre pilotée : Windows (fenêtre superposée transparente) et X11 (quatre fenêtres
  `override-redirect`) en tâche 7, avec le coupe-circuit ; **aucune sous Wayland** (un client ne place pas ses fenêtres)
  : l'élément de barre d'état de Nyris reste seul.
- **Canal Windows** : le démon crée le tube nommé (nom aléatoire, DACL : le SID de l'utilisateur seul) et passe à l'aide
  la poignée cliente **héritée** comme entrée et sortie standard de l'aide (`Inherit::Handle`, J12a), comme stdio sous
  Linux ; le nom n'apparaît ni dans `argv` ni dans l'environnement, et aucune variable n'est passée.
  Le démon vérifie le pair par `GetNamedPipeClientProcessId` = pid lancé.
- **Livraison sous Wayland** : arbre et actions AT-SPI marchent ; toute voie qui demande une entrée de synthèse sort en
  `foreground_required` « Wayland : entrées en J14 ».

## Bloc de numéros (table de J12a)

`Request` 492–493, `Response` 237, `Event` 96 : **aucun utilisé** (réserve). Champs ajoutés aux messages créés par
J12i : 100–109. Champs ajoutés aux messages de J0 à J11 : 290–299 (aucun utilisé). Section `// J12j` de
`computer.proto` : aucun message neuf.

| Message (J12i) | Champs J12j |
|---|---|
| `ComputerCapabilities` | `string session_type = 100` (`x11`, `wayland`, `windows`, `macos`) ; `string compositor = 101` (`kwin`, `hyprland`, `sway`, `gnome`, `other`) ; `bool a11y_bus = 102` ; `bool input_available = 103` ; `string input_unavailable_reason = 104` |
| `ComputerApp` | `string exe = 100` ; `string publisher = 101` (Authenticode, Windows) |
| `ComputerGrant` | `string exe = 100` ; `string publisher = 101` |
| `ComputerActionResult` | `string reason = 100` (« fenêtre élevée », « Wayland : entrées en J14 ») |

## Global Constraints

Celles de J12a et de J12i valent toutes, plus :
- Windows : « UI Automation (`IUIAutomation`, cache de propriétés) : arbre, motifs `Invoke`, `Value`, `Toggle`,
  `SelectionItem`, `ExpandCollapse`, `RangeValue`, `Scroll`, `ScrollItem` en arrière-plan ; texte par `ValuePattern` ;
  clavier, coordonnées, clic droit et glisser par `SendInput` au premier plan seulement (accord) » ; « `SendInput` est
  bloqué par l'UIPI vers une fenêtre élevée : l'action échoue du côté sûr et sort en `foreground_required` avec la raison
  « fenêtre élevée » » ; « Identité d'app : chemin de l'exécutable et éditeur de sa signature Authenticode ».
- Linux : « AT-SPI par `atspi` et `zbus` » ; « le bus d'accessibilité doit être actif (`org.a11y.Status.IsEnabled`, le
  guide dit comment) » ; « X11 : clavier et coordonnées par XTest (`x11rb`, feature `xtest`) au premier plan accordé
  seulement » ; « **sous Wayland, J12 n'envoie aucune entrée de synthèse** ».
- Garde avant chaque événement : fenêtre et pid au premier plan relus juste avant chaque `SendInput` et chaque événement
  XTest ; arrêt sur `EVENT_SYSTEM_FOREGROUND` (Windows) et sur `_NET_ACTIVE_WINDOW` (X11) → `focus_changed`.
- Collage : numéro de séquence (`GetClipboardSequenceNumber`) sous Windows ; sous X11, compteur de l'aide tenu par
  XFixes (`SelectionNotify` sur `CLIPBOARD`) ; Wayland : aucun collage par raccourci (pas d'entrée).
- Coupe-circuit Ctrl+Alt+Maj+K (`VK_K`, keycode X11 de `K`), réglable, tenu par l'aide : `RegisterHotKey`, `XGrabKey`
  (`BadAccess` → `killswitch_unavailable`), portail GlobalShortcuts sous Wayland (absent ou refusé →
  `killswitch_unavailable`) ; arrêt par le démon : `TerminateProcess`, `SIGKILL`.
- « Sous Windows et Linux, [le texte] passe par le tube de l'aide, jamais par un fichier ».

## Review Focus

1. **Une fenêtre élevée ou un bureau sécurisé** : `consent.exe` au premier plan pendant une frappe, un Gestionnaire des
   tâches lancé en administrateur accordé par erreur : aucune frappe n'atterrit, `foreground_required` « fenêtre
   élevée » ou `focus_changed`, jamais un succès silencieux (`SendInput` qui rend moins d'événements que demandés). →
   tâche 2 (`uipi_elevated_refused`, `sendinput_partial_is_error`).
2. **Le focus qui bouge sous X11** : `_NET_ACTIVE_WINDOW` change entre deux événements XTest, une fenêtre
   `override-redirect` d'une autre app passe devant, le gestionnaire de fenêtres ne publie pas `_NET_ACTIVE_WINDOW` :
   `focus_changed`, ou refus d'agir au premier plan sans gestionnaire EWMH. → tâche 5 (`x11_focus_change_stops`,
   `x11_no_ewmh_refuses`).
3. **Une entrée qui passe quand même sous Wayland** : session Wayland avec `DISPLAY` posé (XWayland) : XTest ne vise que
   les fenêtres XWayland et l'aide ne s'en sert pas ; toute action qui demande une entrée → `foreground_required`
   « Wayland : entrées en J14 ». → tâche 6 (`wayland_no_synthetic_input`).
4. **Un coupe-circuit qui tape un caractère ou ne s'enregistre pas** : Ctrl+Alt+Maj+K vaut AltGr+Maj+K en AZERTY
   français et belge : aucun caractère ; `XGrabKey` en `BadAccess`, portail GlobalShortcuts absent (Sway) :
   `killswitch_unavailable` et aucune action. → tâche 7 (`altgr_shift_k_no_char`, `computer_killswitch_win_linux`).
5. **Une app refusée sous un autre nom** : `chrome.exe` copié en `notes.exe` (éditeur Google LLC), `msedge.exe` lancé
   par chemin court, `/usr/bin/x-terminal-emulator` (lien vers `gnome-terminal`), `flatpak run org.mozilla.firefox` :
   refusés par l'exécutable canonisé, l'éditeur signé ou l'identifiant Flatpak. → tâche 7 (`refused_windows_linux`).

---

### Task 1 : aide Windows — tube hérité, UI Automation, arbre, motifs

**Files :** Create `crates/nyris-computer/src/windows/{mod.rs,uia.rs,patterns.rs}` ; Modify
`crates/nyris-computer/{Cargo.toml,src/main.rs,src/channel.rs,src/dispatch.rs}`, `crates/nyris-daemon/src/computer/
{helper.rs,peer.rs}`, `crates/nyris-daemon/src/server.rs`, `proto/nyris/v1/computer.proto` (champs du bloc) ; Test :
`#[cfg(test)]` de `uia.rs`, `crates/nyris-daemon/tests/computer.rs`, `crates/nyris-computer/tests/windows_live.rs`
(neuf, feature `live-engines`).

**Interfaces :**
- Consumes : `HelperFrame`, `TreeNode`, `RawState` (J12i T1), `spawn_durable` et `Inherit::Handle` (J12a T4),
  `tree_text`, `diff` (J12i T5).
- Produces :
  - démon : `helper.rs` Windows : `CreateNamedPipeW("\\.\pipe\nyris-computer-<128 bits aléatoires>")` avec
    `SECURITY_ATTRIBUTES` (DACL : SID de l'utilisateur seul, `PIPE_REJECT_REMOTE_CLIENTS`, une seule instance) ;
    poignée cliente ouverte par le démon, rendue héritable, posée comme `hStdInput` et `hStdOutput` de l'aide
    (`Inherit::Handle`, seule poignée de la liste avec `hStdError`) ; l'aide lit et écrit ses trames sur stdin et stdout,
    comme sous Linux, sans variable d'environnement ;
    `peer.rs` Windows : `GetNamedPipeClientProcessId` = pid lancé ; Linux : stdio de l'enfant, aucun autre canal ;
  - `uia.rs` : COM `CoInitializeEx(COINIT_MULTITHREADED)` sur le fil des actions ; `CUIAutomation8` ;
    `IUIAutomationCacheRequest` (Name, ControlType, Value, IsEnabled, HasKeyboardFocus, BoundingRectangle,
    IsPassword, RuntimeId, motifs disponibles) ; parcours `ControlViewWalker` borné (2 000, profondeur 64, 2 s) ;
    indices stables par `RuntimeId` ; `IsPassword` → `secure` ; fenêtres par `EnumWindows` + `GetWindowThreadProcessId`
    (visibles, non outil), `window_id` = `HWND` ;
  - `patterns.rs` : `click` → `Invoke`, sinon `Toggle`, `SelectionItem.Select`, `ExpandCollapse` ; `set-value` →
    `Value.SetValue` ou `RangeValue.SetValue` ; `scroll` → `Scroll.Scroll` ou `ScrollItem.ScrollIntoView` ;
    `perform-secondary-action` → motif nommé ; `type-text` sur un champ avec `ValuePattern` → valeur + texte au point
    d'insertion si `TextPattern2` le donne, sinon `foreground_required` ; `delivery = "background"` ;
  - `server.rs` : `CAP_COMPUTER` sous Windows ; `ComputerCapabilities.session_type = "windows"`.
- [ ] **Step 0 :** `nice -n 10 cargo tree -i windows -e features` : version de `windows` tirée par gpui ; l'aide prend
  **la même** (aucune seconde version ajoutée).
- [ ] **Step 1 : tests rouges** (découpés, contrôle du constructeur) :
  - `pipe_acl_user_only` (Windows, CI : DACL du tube relue, une seule entrée, le SID courant) ;
  - `pipe_name_not_in_argv_env` (ligne de commande et environnement de l'aide relus : aucun `\\.\pipe\`) ;
  - `pipe_peer_pid_checked` (un second client du tube → refusé) ;
  - `uia_tree_notepad_live` (feature `live-engines` : Bloc-notes, arbre avec la zone d'édition, `secure` faux) ;
  - `uia_set_value_live` (Bloc-notes : `set-value` puis relecture) ;
  - `runtime_id_stable` (deux instantanés : mêmes indices).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-fake-computer -p
  nyris-computer` puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-computer --
  --test-threads=3 pipe_ runtime_id` → FAIL (Windows, CI).
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy du workspace ; clippy Windows du démon et de l'aide (`-p nyris-computer --target
  x86_64-pc-windows-msvc`).
- [ ] **Step 5 :** commit « computer use : aide Windows, UI Automation ».

### Task 2 : captures Windows ; `SendInput` au premier plan, vérification avant chaque événement, UIPI ; identité d'app

**Files :** Create `crates/nyris-computer/src/windows/{capture.rs,input.rs,identity.rs,keyboard.rs,clipboard.rs}` ;
Modify `crates/nyris-computer/src/{dispatch.rs,windows/mod.rs}`, `crates/nyris-daemon/src/computer/gate.rs` ; Test :
`#[cfg(test)]` de `input.rs`, `keyboard.rs`, `identity.rs`, `crates/nyris-computer/tests/windows_live.rs`,
`crates/nyris-daemon/tests/computer.rs`.

**Interfaces :**
- Consumes : `abort::check` (J12i T2), `paste_allowed`, `is_paste_combo`, `is_paste_element` (J12i T8), `blocked`
  (J12i T9), `AppIdentity` (J12i T4).
- Produces :
  - `capture.rs` : `windows-capture` (Windows.Graphics.Capture) sur le `HWND` visé, une image, puis arrêt ; échelle,
    bord, PNG ou JPEG ; fenêtre réduite → arbre sans image, `screenshot_error` ;
  - `input.rs` : `pub fn guard_before_event(gate) -> Result<(), Error>` (`GetForegroundWindow` = fenêtre visée et
    `GetWindowThreadProcessId` = pid admis ; sinon `focus_changed`) ; `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)` sur le
    fil de la boucle de messages de l'aide → `FOCUS_LOST` ; premier plan : `AllowSetForegroundWindow` impossible depuis
    l'aide → `SetForegroundWindow` après `AttachThreadInput` borné, vérifié, sinon `foreground_required` ; humain actif :
    crochets `WH_KEYBOARD_LL` et `WH_MOUSE_LL` de l'aide (événements sans `LLKHF_INJECTED`/`LLMHF_INJECTED` = humain)
    et `GetLastInputInfo` avant la première frappe (< 1 s → `user_active`) ; `SendInput` qui rend moins d'événements que
    demandés → erreur, jamais un succès ; cible élevée (`OpenProcessToken` + `TokenElevation`, ou intégrité supérieure)
    → `foreground_required` avec `reason = "fenêtre élevée"` **avant** tout `SendInput` ; pointeur rendu à sa place ;
  - `keyboard.rs` : `VkKeyScanExW` avec `GetKeyboardLayout` du fil de la fenêtre visée (AZERTY compris) ; caractère
    absent → `KEYEVENTF_UNICODE` ; combinaisons par `VK_*` ;
  - `clipboard.rs` : `GetClipboardSequenceNumber` ; `paste-text` : sauvegarde des formats texte, écriture
    (`CF_UNICODETEXT`), Ctrl+V au premier plan, 150 ms, restauration ; dernière écriture gardée ;
  - `identity.rs` : `pub fn identity(pid) -> AppIdentity` (`QueryFullProcessImageNameW`, canonisé par
    `GetFinalPathNameByHandleW` ; éditeur par `WinVerifyTrust` + `CryptQueryObject` → nom du signataire) ; la clé
    d'accord Windows est le chemin canonisé, l'éditeur affiché et comparé (un exécutable remplacé par un autre éditeur
    perd l'accord).
- [ ] **Step 1 : tests rouges** : `sendinput_partial_is_error` (`input.rs`, `SendInput` simulé qui rend 1 sur 2 → `Err`) ;
  `uipi_elevated_refused` (cible simulée élevée → `foreground_required`, raison « fenêtre élevée », aucun `SendInput`) ;
  `win_focus_change_stops` (fausse aide en mode Windows : `EVENT_SYSTEM_FOREGROUND` simulé → `focus_changed`) ;
  `win_paste_guard` (numéro de séquence) ; `vk_azerty` (disposition 0x040C chargée par `LoadKeyboardLayoutW` dans le
  test : `a`, `q`, `@`, `é`, `€`) ; `identity_publisher_change_drops_grant` ; `capture_notepad_live`,
  `sendinput_notepad_live` (feature `live-engines`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-computer -p nyris-daemon --
  --test-threads=3 sendinput_partial uipi_elevated win_focus win_paste vk_azerty identity_publisher` → FAIL (Windows).
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy ; clippy Windows du démon et de l'aide.
- [ ] **Step 5 :** commit « computer use : Windows — captures, SendInput gardé, UIPI, identité ».

### Task 3 : aide Linux — AT-SPI, arbre, actions, texte

**Files :** Create `crates/nyris-computer/src/linux/{mod.rs,atspi.rs}` ; Modify `crates/nyris-computer/{Cargo.toml,
src/main.rs,src/channel.rs,src/dispatch.rs}`, `crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de
`atspi.rs`, `crates/nyris-computer/tests/linux_live.rs` (neuf, feature `live-engines`).

**Interfaces :**
- Consumes : `atspi`, `zbus` (lock), `TreeNode`, `RawState`.
- Produces :
  - `channel.rs` Linux : stdin et stdout de l'enfant, rien d'autre (aucun socket, aucun fichier) ;
  - `atspi.rs` : connexion au bus d'accessibilité (`org.a11y.Bus.GetAddress`) ; apps du registre (`Accessible` racine)
    avec pid (`GetConnectionUnixProcessID`) et exécutable (`/proc/<pid>/exe` canonisé ; Flatpak : `/proc/<pid>/root`
    et `FLATPAK_ID` de `/proc/<pid>/environ` lu par l'aide seule) ; arbre borné (2 000, 64, 2 s) par lots ; indices
    stables par chemin d'objet D-Bus ; rôle `password text` ou état `SENSITIVE`… → `secure` ; actions : `Action.
    DoAction` (`click`, `press`, `activate`, actions nommées), `EditableText.SetTextContents` / `InsertText` au
    curseur (`Text.CaretOffset`), `Value.SetCurrentValue`, `Component.ScrollTo` ; `delivery = "background"` ;
  - `server.rs` : `CAP_COMPUTER` sous Linux ; `session_type` lu de `XDG_SESSION_TYPE` (et `WAYLAND_DISPLAY`).
- [ ] **Step 1 : tests rouges** : `atspi_role_mapping` (pur : rôles AT-SPI → rôles du `tree_text`) ;
  `flatpak_identity` (pur sur un `/proc` simulé : `org.mozilla.firefox`) ; `atspi_tree_live`, `atspi_set_text_live`
  (feature `live-engines`, Linux CI : Xvfb, `at-spi2-core`, app GTK de test `zenity --entry`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-computer -- --test-threads=3 atspi_role flatpak_identity` →
  FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : aide Linux, AT-SPI ».

### Task 4 : bus d'accessibilité et guide Linux

**Files :** Create `crates/nyris-computer/src/linux/bus.rs` ; Modify `crates/nyris-computer/src/dispatch.rs`,
`crates/nyris-daemon/src/computer/mod.rs`, `crates/nyris-app/src/{setup_guide.rs,settings_window/computer.rs}`,
`crates/nyris-runtime/skills/nyris-computer-use/SKILL.md` ; Test : `#[cfg(test)]` de `bus.rs`, `setup_guide.rs`,
`tests/computer.rs`.

**Interfaces :**
- Consumes : `ComputerCapabilities.a11y_bus` (champ 102), `SetupLine` (J12b).
- Produces :
  - `bus.rs` : `pub async fn enabled() -> bool` (`org.a11y.Status.IsEnabled` sur le bus de session) ; jamais écrit
    par Nyris ;
  - démon : bus inactif → toute commande d'arbre ou d'action en `computer_permission_missing` « Le bus
    d'accessibilité est coupé : voir Mise en place » ;
  - `setup_guide.rs` Linux : « Computer use : bus d'accessibilité » (commandes `gsettings set
    org.gnome.desktop.interface toolkit-accessibility true` ; KDE : Réglages système > Accessibilité ; apps Qt :
    `QT_LINUX_ACCESSIBILITY_ALWAYS_ON=1`) ; « Session Wayland : entrées en J14 » (ligne orange, détail : arbre et
    captures marchent) ; « Outils de capture » (`grim`, `hyprctl`, `swaymsg` selon le compositeur) ; Windows :
    « Computer use : UI Automation » (toujours verte) ;
  - skill : paragraphe Linux (bus, Wayland) et Windows (premier plan, fenêtres élevées).
- [ ] **Step 1 : tests rouges** : `bus_off_permission_missing` (fausse aide en mode Linux, bus coupé) ;
  `setup_lines_linux` (X11, Wayland KDE, Wayland GNOME) ; `setup_lines_windows`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 bus_off setup_lines_linux setup_lines_windows` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : bus d'accessibilité et guide Linux ».

### Task 5 : captures X11 et XTest au premier plan (`x11rb`)

**Files :** Create `crates/nyris-computer/src/linux/{x11.rs,xtest.rs,clipboard.rs}` ; Modify
`crates/nyris-computer/src/{dispatch.rs,linux/mod.rs}` ; Test : `#[cfg(test)]` de `xtest.rs`, `clipboard.rs`,
`crates/nyris-computer/tests/linux_live.rs`.

**Interfaces :**
- Consumes : `x11rb` (`xtest`, `xinput`, `xfixes`, `composite`), `abort::check`, `paste_allowed`, `blocked`.
- Produces :
  - `x11.rs` : fenêtre d'une app par `_NET_CLIENT_LIST` + `_NET_WM_PID` ; capture par `XGetImage` de la fenêtre
    (Composite : `NameWindowPixmap` si redirigée) → PNG ou JPEG ; fenêtre non affichée → arbre sans image ;
  - `xtest.rs` : `guard_before_event` (`_NET_ACTIVE_WINDOW` = fenêtre visée et `_NET_WM_PID` = pid admis ; sans
    gestionnaire EWMH (`_NET_SUPPORTING_WM_CHECK` absent) → `foreground_required` « gestionnaire de fenêtres sans
    EWMH ») ; `PropertyNotify` sur la racine → `FOCUS_LOST` ; humain actif : XInput2 `RawKeyPress`, `RawButtonPress`,
    `RawMotion` dont le périphérique source n'est pas un « XTEST » → humain ; < 1 s avant → `user_active` ; premier plan
    par `_NET_ACTIVE_WINDOW` (message client, source 2) puis vérifié ; frappes par `FakeInput` ; disposition :
    `GetKeyboardMapping`, caractère absent → remappage d'un code libre le temps d'une frappe, rendu après ;
    pointeur rendu à sa place ;
  - `clipboard.rs` : compteur tenu par XFixes `SelectionNotify` sur `CLIPBOARD` ; l'aide possède la sélection quand
    elle écrit (`paste-text`) et garde le compteur ; `paste_allowed(compteur, dernière écriture)` et propriétaire = aide ;
    restauration : l'ancien contenu (cibles texte) relu avant et rendu après.
- [ ] **Step 1 : tests rouges** : `x11_focus_change_stops` (`linux_live`, Xvfb + deux fenêtres : activation de l'autre
  après le 3e événement → `focus_changed`) ; `x11_no_ewmh_refuses` (Xvfb sans gestionnaire de fenêtres) ;
  `xtest_device_ignored_for_activity` (pur : sources « XTEST » filtrées) ; `x11_paste_guard` ; `x11_capture_live` ;
  `xtest_azerty_live` (`setxkbmap fr` sous Xvfb : `a`, `q`, `@`, `é`, `€`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-computer -- --test-threads=3 xtest_device x11_paste` → FAIL ;
  les tests `live` en CI Linux.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : X11, captures et XTest gardés ».

### Task 6 : captures Wayland — KDE (KWin et portail), Hyprland et Sway (`grim`) ; aucune entrée

**Files :** Create `crates/nyris-computer/src/linux/{capture.rs,wayland.rs}` ; Modify `crates/nyris-computer/src/
{dispatch.rs,linux/mod.rs}`, `crates/nyris-daemon/src/computer/mod.rs` ; Test : `#[cfg(test)]` de `wayland.rs`,
`capture.rs`, `tests/computer.rs`.

**Interfaces :**
- Consumes : `process::spawn` (J7a, environnement réduit) pour `hyprctl`, `swaymsg`, `grim` ; `zbus` (portail, KWin).
- Produces :
  - `wayland.rs` : `pub fn compositor(env) -> Compositor` (pur : `XDG_CURRENT_DESKTOP`, `HYPRLAND_INSTANCE_SIGNATURE`,
    `SWAYSOCK`) ; `pub fn hypr_geometry(json, pid) -> Option<Rect>` et `pub fn sway_geometry(json, pid) -> Option<Rect>`
    (purs, sur les sorties de `hyprctl clients -j` et `swaymsg -t get_tree`) ; KDE : géométrie par le script KWin
    chargé sur D-Bus (`org.kde.KWin /Scripting`), capture du bureau par `org.freedesktop.portal.Screenshot`
    (`interactive: false`), fichier écrit par le portail relu puis **supprimé**, découpé à la géométrie ; Hyprland et
    Sway : `grim -g "<x>,<y> <l>x<h>" -` (PNG sur stdout, aucun fichier) ; GNOME et autres : arbre sans image,
    `screenshot_error` « Capture indisponible sous GNOME Wayland » ;
  - **aucune entrée sous Wayland** : `input_available = false`, `input_unavailable_reason = "Wayland : entrées en
    J14"` ; toute voie qui demanderait un événement → `foreground_required` avec cette raison ; XTest jamais utilisé
    dans une session Wayland, même avec `DISPLAY` posé.
- [ ] **Step 1 : tests rouges** : `compositor_detect` ; `hypr_geometry_parse`, `sway_geometry_parse` (sorties réelles
  en fichiers de test) ; `portal_file_deleted` (portail simulé sur un bus de test : fichier supprimé après lecture) ;
  `wayland_no_synthetic_input` (fausse aide en mode Wayland avec `DISPLAY` : `type-text` → `foreground_required`
  « Wayland : entrées en J14 », aucun événement journalisé par la fausse aide) ; `gnome_tree_without_image`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-computer -p nyris-daemon --
  --test-threads=3 compositor_detect hypr_geometry sway_geometry portal_file wayland_no gnome_tree` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : captures Wayland KDE, Hyprland, Sway ; aucune entrée ».

### Task 7 : refus permanents par OS ; coupe-circuit sous Windows et Linux ; bordure

**Files :** Create `crates/nyris-computer/src/windows/{hotkey.rs,border.rs}`, `crates/nyris-computer/src/linux/
{hotkey.rs,border.rs}` ; Modify `crates/nyris-runtime/src/computer/{refused.rs,shortcuts.rs}`,
`crates/nyris-computer/src/{main.rs,dispatch.rs}`, `crates/nyris-daemon/src/computer/{helper.rs,killswitch.rs}` ;
Test : `#[cfg(test)]` de `refused.rs`, `shortcuts.rs`, `hotkey.rs` (les deux), `tests/computer.rs`.

**Interfaces :**
- Consumes : `refusal`, `blocked`, `parse_chord` (J12i), `Helper::kill` (J12i T2), `killswitch.rs` (J12i T11).
- Produces :
  - `refused.rs` Windows (exécutable canonisé, insensible à la casse, et éditeur) : `nyris*.exe` ; `chrome.exe`,
    `msedge.exe`, `firefox.exe`, `brave.exe`, `opera.exe`, `vivaldi.exe`, `arc.exe`, `iexplore.exe`, et tout
    exécutable signé par Google LLC, Microsoft Corporation **avec** le nom produit Edge, Mozilla Corporation, Brave
    Software, Opera Norway, Vivaldi Technologies, The Browser Company ; `1Password.exe`, `Bitwarden.exe`,
    `KeePassXC.exe`, `Dashlane*.exe`, `ProtonPass.exe`, `CredentialUIBroker.exe` ; `SystemSettings.exe`, `control.exe`,
    `mmc.exe` ; `consent.exe`, `LogonUI.exe` ; `WindowsTerminal.exe`, `OpenConsole.exe`, `conhost.exe`, `cmd.exe`,
    `powershell.exe`, `pwsh.exe`, `powershell_ise.exe`, `wezterm-gui.exe`, `alacritty.exe` ; Linux (exécutable canonisé,
    identifiant Flatpak ou Snap) : `nyris*` ; `firefox`, `chromium`, `chrome`, `google-chrome*`, `brave*`, `vivaldi*`,
    `opera*`, `epiphany`, `org.mozilla.firefox`, `org.chromium.Chromium`, `com.google.Chrome`, `com.brave.Browser` ;
    `seahorse`, `keepassxc`, `bitwarden`, `1password`, `org.keepassxc.KeePassXC`, `com.bitwarden.desktop` ;
    `gnome-control-center`, `systemsettings`, `systemsettings5` ; `polkit-gnome-authentication-agent-1`,
    `polkit-kde-authentication-agent-1`, `polkit-mate-authentication-agent-1`, `lxpolkit` ; `gnome-terminal-server`,
    `konsole`, `kitty`, `alacritty`, `wezterm-gui`, `ghostty`, `xterm`, `tilix`, `foot`, `xfce4-terminal`,
    `terminator`, `ptyxis` ;
  - `shortcuts.rs` : tests des listes Windows et Linux (posées par J12i) ;
  - `windows/hotkey.rs` : `RegisterHotKey(NULL, id, MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, VK_K)` sur le
    fil de la boucle de messages (le fil principal de l'aide) ; `WM_HOTKEY` → `ABORT` puis `HelperNotice::killswitch`
    ; échec → `killswitch_registered = false` ;
  - `linux/hotkey.rs` : X11 : `XGrabKey` sur la racine, keycode de `K`, `Control|Mod1|Shift` et les variantes
    `Mod2` (Verr. Num.) et `Lock` ; `BadAccess` → non enregistré ; Wayland : portail
    `org.freedesktop.portal.GlobalShortcuts` (`CreateSession`, `BindShortcuts` avec l'accord préféré `CTRL+ALT+SHIFT+k`,
    signal `Activated`) ; portail absent, liaison refusée ou accord changé par le compositeur vers un autre → non
    enregistré (l'humain voit l'accord retenu dans Réglages) ;
  - démon : arrêt par `TerminateProcess` (Windows) et `SIGKILL` (Linux) ;
  - `windows/border.rs` : fenêtre `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE |
    WS_EX_TOPMOST`, cadre à `HelperConfig.accent` ; `linux/border.rs` : X11 : quatre fenêtres `override-redirect`
    minces, sans entrée (région d'entrée vide, XFixes) ; Wayland : aucune.
- [ ] **Step 1 : tests rouges** : `refused_windows_linux` (chaque entrée ; `chrome.exe` copié en `notes.exe` avec
  éditeur Google LLC → refusé ; `/usr/bin/x-terminal-emulator` lien vers `gnome-terminal` → refusé après
  canonisation ; Flatpak `org.mozilla.firefox` → refusé ; `notepad.exe`, `gedit` → permis) ;
  `blocked_combos_windows_linux` (chaque ligne d'Orca) ; `altgr_shift_k_no_char` (Windows CI : `ToUnicodeEx` de
  `VK_K` avec Ctrl+Alt+Maj sur les dispositions 0x040C et 0x080C → aucun caractère ; et sur les dispositions de J1) ;
  `computer_killswitch_win_linux` (fausse aide en modes Windows et Linux : raccourci simulé → aide tuée, interrupteur
  coupé, accords « une fois » retirés ; enregistrement refusé → `killswitch_unavailable`) ; `xgrabkey_badaccess_live`
  (Xvfb : un premier client saisit la touche, l'aide → non enregistré) ; `registerhotkey_live` (Windows CI).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-computer -p
  nyris-daemon -- --test-threads=3 refused_windows blocked_combos_windows altgr_shift computer_killswitch_win` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy ; clippy Windows du démon et de l'aide.
- [ ] **Step 5 :** commit « computer use : refus par OS, coupe-circuit Windows et Linux ».

### Task 8 : SnapShot sous Windows et Linux

**Files :** Modify `crates/nyris-computer/src/{dispatch.rs,windows/mod.rs,linux/mod.rs}`,
`crates/nyris-daemon/src/computer/mod.rs` ; Test : `tests/computer.rs`, `crates/nyris-computer/tests/{windows_live.rs,
linux_live.rs}`.

**Interfaces :**
- Consumes : `computer_snapshot_windows`, `computer_snapshot_capture` (J12i T14), captures des tâches 2, 5, 6, arbres des
  tâches 1, 3, `refusal`.
- Produces : les deux requêtes servies par l'aide Windows et Linux ; KDE, Hyprland, Sway : image et arbre ; GNOME
  Wayland : arbre seul, l'app le dit dans le brouillon (« Image indisponible sous GNOME Wayland ») ; aucune app refusée
  capturable ; palette « Capturer une fenêtre… » disponible sur les trois OS (`commands.rs` de J12i, condition d'OS
  retirée).
- [ ] **Step 1 : tests rouges** : `snapshot_win_linux_refused` (fausse aide en modes Windows et Linux : `cmd.exe`,
  `konsole` → `app_denied`) ; `snapshot_gnome_tree_only` ; `snapshot_notepad_live` (Windows CI) ;
  `snapshot_x11_live` (Linux CI).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  snapshot_win_linux snapshot_gnome` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « SnapShot : Windows, X11, KDE, Hyprland, Sway ».

### Task 9 : CI Windows et Linux sur une app de test, bout en bout, `features.md`

**Files :** Modify `.github/workflows/ci.yml`, `crates/nyris-daemon/tests/computer.rs`, `THIRD_PARTY_NOTICES.md`,
`docs/features.md`.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - CI Windows : `windows-latest`, Bloc-notes (`notepad.exe`, présent sur l'image ; Step 0 le vérifie), tests
    `live-engines` de l'aide en `--test-threads=1` ;
  - CI Linux : `ubuntu-latest`, `apt-get install xvfb at-spi2-core zenity x11-xkb-utils` ; `dbus-run-session -- xvfb-run
    -a` autour des tests `live-engines` de l'aide, `--test-threads=1` ; bus d'accessibilité allumé dans la session de
    test ;
  - `computer_end_to_end_win_linux` (fausse aide, modes Windows, X11, Wayland) : allumer → carte → `ONCE` →
    `get-app-state` → `set-value` → `type-text` (X11 et Windows : premier plan accordé ; Wayland :
    `foreground_required`) → coupe-circuit ;
  - notices : rien de neuf (crates déjà au lock, crédits de J12i) ; vérifier que `THIRD_PARTY_NOTICES.md` nomme
    `windows-capture`, `atspi`, `zbus`, `x11rb` (sinon les ajouter) ;
  - `features.md` : table ci-dessous.
- [ ] **Step 0 :** `notepad.exe` sur l'image `windows-latest` (commande `where notepad` dans un pas de CI de
  vérification) ; sinon app de test GTK sous Windows écartée et Bloc-notes remplacé par `charmap.exe`.
- [ ] **Step 1 :** test rouge (`computer_end_to_end_win_linux`).
- [ ] **Step 2 :** CI, notices, `features.md`.
- [ ] **Step 3 :** suite complète une fois (macOS local) : `nice -n 10 cargo build -j 3 -p nyris-daemon -p
  nyris-pty-host -p nyris-fake-chrome -p nyris-fake-computer -p nyris-computer`, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10
  cargo test -j 3 --workspace -- --test-threads=3`, clippy du workspace, clippy Windows du démon et de l'aide,
  `cargo fmt --all --check` ; CI Windows et Linux vertes.
- [ ] **Step 4 :** commit « J12j : CI Windows et Linux, bout en bout, features.md ».

## `docs/features.md` : lignes de J12j

| Ligne | Après J12j | Tâche |
|---|---|---|
| 720 computer use | `[x]` « macOS, Windows (UIA, `SendInput` gardé), Linux (AT-SPI, XTest sous X11) ; entrées sous Wayland : J14 (J12i, J12j) » | 9 |
| 721 fournisseurs natifs | `[x]` « macOS, Windows, Linux en Rust (`nyris-computer`, J12i, J12j) » | 1, 3 |
| 727 fournisseurs par OS | `[x]` « Rust sur les trois OS ; saisie Wayland par le portail RemoteDesktop : J14 » | 9 |
| 529 SnapShot | `[x]` « macOS, Windows, X11, KDE, Hyprland, Sway ; GNOME Wayland : texte seul (J12i, J12j) » | 8 |
| 723 guide de mise en place | `[x]` si J12k est fusionné, sinon `[~]` « computer use sur les trois OS (J12i, J12j) ; émulateurs : J12k » | 4 |
| 485 `computer …` | note « Windows et Linux (J12j) » | 9 |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Saisie de synthèse sous Wayland (portail RemoteDesktop, `libei`), bordure sous Wayland | J14 |
| `computer_*` restent `SCOPE_LOCAL_ONLY` sur le lien | J12l T1 |

## Self-review

- **Couverture** : §5.16 Windows → 1 (UIA, motifs, tube), 2 (captures, `SendInput`, UIPI, identité) ; Linux → 3
  (AT-SPI), 4 (bus), 5 (X11, XTest), 6 (Wayland, captures KDE, Hyprland, Sway, GNOME) ; refus par OS et coupe-circuit
  → 7 ; SnapShot → 8 ; CI → 9. §5.14 pour Windows et Linux (garde avant chaque événement, collage, humain actif,
  UIPI) → 2, 5. §5.25 Ctrl+Alt+Maj+K et AltGr → 7. §7 J12j : neuf tâches, une pour une ; la tâche 1 est découpée en
  six tests (contrôle du constructeur).
- **Types** : champs 100–109 sur `ComputerCapabilities`, `ComputerApp`, `ComputerGrant`, `ComputerActionResult` ;
  aucune requête neuve ; `AppIdentity.exe`, `publisher` repris par `refusal`.
- **Numéros** : 492–493, 237, 96 laissés en réserve ; champs 100–104 au plus par message.
- **Review Focus** : cinq lignes, chacune avec son test dans la tâche propriétaire.
- **Proportion** : listes fermées, signatures, tests ; aucune API Win32 inventée hors de celles nommées par la spec
  et ses voisines directes.
