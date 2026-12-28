# J12i — Computer use sous macOS : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j12*.md` et la spec
> `2026-12-28-j12-navigateur-emulateur-computer-use-design.md` (lettres décalées à partir de J12e). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12i (15 tâches) part de **J12f et J12h fusionnés**, **en parallèle de J12g** (un agent lourd chacun) ;
J12j et J12k partent ensuite de J12i. Table des numéros, règles du coordinateur 0 à 5 et portées :
`2026-12-24-j12a-moteur-profils.md` ; ce plan n'en reprend que son bloc.

**Goal :** un agent pilote une app native accordée par l'humain sous macOS, en arrière-plan d'abord, par instantané →
action → instantané (arbre d'accessibilité, captures, clic, saisie, défilement, raccourcis), sans que Nyris, le démon
ni `nyris-pty-host` ne reçoivent un accord TCC ; tout passe par l'aide `Nyris Computer Use.app`, qui tient seule le
coupe-circuit ⌃⌥⌘K ; chaque action est journalisée, jamais le texte saisi.

**Architecture :**
- **Protocole** : fichier neuf `proto/nyris/v1/computer.proto` (sections `// J12i`, `// J12j` vide), importé par
  `daemon.proto` ; capacité `computer.v1` (`CAP_COMPUTER`) ; le protocole interne démon ↔ aide (`HelperFrame`) vit
  dans le même fichier et ne prend aucun numéro de `Request`.
- **Aide** : crate neuf `crates/nyris-computer` (binaire `nyris-computer`) : `src/{main.rs,bundle.rs,channel.rs,
  dispatch.rs,abort.rs}` (communs) et `src/macos/{permissions.rs,apps.rs,ax.rs,capture.rs,actions.rs,events.rs,
  keyboard.rs,carbon.rs,hotkey.rs,border.rs,pasteboard.rs}` ; empaquetée par `scripts/macos-dev-app.sh` (J6c) dans
  `target/Nyris.app/Contents/Helpers/Nyris Computer Use.app`.
- **Runtime** (pur, partagé par l'aide, le démon et la CLI) : `crates/nyris-runtime/src/computer/{mod.rs,refused.rs,
  shortcuts.rs,tree.rs,paste.rs}`.
- **Faux** : crate neuf `crates/nyris-fake-computer` (binaire de test, sur le modèle de `nyris-fake-chrome`, J12a) :
  apps et fenêtres scriptées, même protocole que l'aide ; sert les tests du démon et de la CLI sur les trois OS.
- **Démon** : module neuf `crates/nyris-daemon/src/computer/{mod.rs,helper.rs,peer.rs,gate.rs,grants.rs,snapshots.rs,
  shots.rs,audit.rs,killswitch.rs}` ; touche `server.rs`, `approval_cards.rs` (J12a : `computer_app`), `db.rs`.
- **App** : `crates/nyris-app/src/settings_window/computer.rs` (neuf : Autorisations, Apps accordées, Raccourci,
  Historique), `crates/nyris-app/src/snapshot.rs` (neuf) ; touche `approval_cards.rs` (`card_text`), `setup_guide.rs`
  (lignes), `status_bar.rs`, `commands.rs`, `settings_window/mod.rs`.
- **CLI** : `crates/nyris-cli/src/computer.rs` (neuf) ; touche `main.rs`, `output.rs`, `agent_context.rs` (J8a).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, `image` 0.25.10 (au lock : PNG et JPEG des
captures, dans l'aide). Aide macOS : `objc2` 0.6.5, `objc2-foundation`, `objc2-app-kit`, `objc2-core-foundation`,
`objc2-core-graphics` (`CGEventPostToPid`, `CGPreflightPostEventAccess`, `CGEventSourceSecondsSinceLastEventType`,
`CGWindowListCopyWindowInfo`), `objc2-security` (`SecStaticCodeCheckValidity` dans le démon : signature, pas TCC),
tous en 0.3.2 **déjà au lock**. **Crates neufs, nommés par la spec §3** : `objc2-application-services` (AX seulement)
et `objc2-screen-capture-kit` (Zlib OR Apache-2.0 OR MIT), version 0.3.2 (celle des autres `objc2-*` du lock).
Carbon (`TISCopyCurrentKeyboardLayoutInputSource`, `TISGetInputSourceProperty`, `UCKeyTranslate`, `LMGetKbdType`,
`RegisterEventHotKey`, `InstallEventHandler`) : bloc `extern` écrit à la main dans `macos/carbon.rs`. Aucun symbole
privé (`_AXUIElementGetWindow` compris).

**Spec :** `docs/superpowers/specs/2026-12-24-j12-navigateur-emulateur-computer-use-design.md` §5.14 et §5.15 en
entier ; §5.19 (l. 727, 729) ; §5.20 (lignes du computer use) ; §5.21 (lignes du computer use) ; §5.22 ; §5.23
(`computer_grants`, `computer_audit`) ; §5.24 (`computer.proto`) ; §5.25 (coupe-circuit) ; §5.26 (bordure) ; §5.27
(`get-app-state` ≤ 1 s) ; §5.28 ; §6 (`computer_consent`, `computer_helper_peer`, `helper_refuses_foreign_server`,
`no_tcc_outside_helper`, `computer_focus_change_stops`, `computer_killswitch`, garde du collage, disposition AZERTY,
raccourcis système, refus permanents) ; §7 « J12i » ; §9 décisions. Contrôle du constructeur :
`.superpowers/sdd/j12-spec-builder-check.md` (Q9 : **la spec l'emporte, l'app n'enregistre jamais le raccourci**).
Plans amont : `2026-12-24-j6c-*.md` (`scripts/macos-dev-app.sh`), `2026-12-24-j8a-*.md` (`consent::human`,
`agent_marked`, `effective_kind`, `exit_for`, `agent-context`), `2026-12-24-j8c-skills-rail.md` (`BUNDLED`),
`2026-12-24-j7d-*.md` (brouillon du composer), `2026-12-24-j12a-moteur-profils.md` (`Actor`, `spawn_durable`,
`ApprovalCards`, `check-tcc-symbols.sh`), `2026-12-24-j12b-onglet-navigateur.md` (`approval_cards.rs`,
`setup_guide.rs`, `killswitch_chords_absent`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone
`/Users/e-pluchart/projects/perso/.refs/orca` : `docs/site/content/docs/cli/computer-use.mdx` (verbes, options,
`treeText`, `treeDiff`, `delivery`), `src/main/computer/` (forme des sessions, règles des fenêtres d'autres Spaces),
`src/main/computer/action-contracts/computer-blocked-key-combos.ts` (lui-même repris de vercel-labs/agent-desktop,
**Apache-2.0** : les deux crédités), `skills/orca-computer-use/` (skill), `src/main/macos-permissions/` (volets des
Réglages). **Jamais** de code Swift d'Orca recopié : l'aide est écrite en Rust.

**Écart avec la spec §7 :** aucun dans l'ordre (quinze tâches). Précisions :
- **La liste des refus permanents et la garde de lecture naissent en tâche 4**, parce que `list-apps` cache les titres
  des apps non accordées et refusées ; la tâche 10 y branche l'interrupteur, les accords écrits, les cartes et l'UI.
- **Lectures par l'aide** (`computer_app_list`, `computer_window_list`, `computer_app_state`, `computer_wait`) en
  `SCOPE_LOCAL_ONLY` : ce sont des gestes de computer use, pas des lectures de l'état du démon ; seules
  `computer_capabilities`, `computer_permissions`, `computer_grant_list` et `computer_audit_list` sont `SCOPE_READ`.
- **Hors du paquet** (`cargo run`, `target/debug/nyris-daemon`), `capabilities` rend `macos.bundled = false` et toute
  commande sauf `capabilities` et `permissions` sort en `computer_permission_missing` « Le computer use demande
  Nyris.app (scripts/macos-dev-app.sh) » : l'aide n'existe que dans le paquet.
- **Aide factice des tests** : le démon accepte `NYRIS_COMPUTER_FAKE_HELPER=<chemin>` **seulement** dans un binaire
  `debug_assertions` et pour un fichier nommé `nyris-fake-computer` ; la fausse aide n'a aucun accord TCC, l'accepter
  n'ouvre rien.
- **Transport** : socket `<NYRIS_HOME>/run/computer.sock` sous macOS (l'aide s'y connecte) ; stdio pour la fausse aide
  sous Linux et Windows en J12i ; J12j T1 ajoute le tube nommé de Windows et l'aide Linux réelle.

## Bloc de numéros (table de J12a)

`Request` 472–491, `Response` 227–236, `Event` 92–95 ; champs ajoutés aux messages de J0 à J11 : 280–289 (aucun
utilisé) ; champs ajoutés aux messages créés par un autre plan J12 : 90–99 (aucun utilisé) ; messages neufs dans
`computer.proto` (section `// J12i`), champs 1–19 ; J12j y ajoute 100–109.

| Variante | Nom | Portée |
|---|---|---|
| `Request` 472–473 | `computer_capabilities`, `computer_permissions` | `SCOPE_READ` |
| `Request` 474–479 | `computer_app_list`, `computer_launch_app`, `computer_window_list`, `computer_app_state`, `computer_wait`, `computer_action` | `SCOPE_LOCAL_ONLY` |
| `Request` 480 | `computer_enable` | `SCOPE_LOCAL_ONLY` (allumer : test humain) |
| `Request` 481 | `computer_grant_list` | `SCOPE_READ` |
| `Request` 482 | `computer_grant_set` | `SCOPE_HUMAN_GESTURE` |
| `Request` 483 | `computer_grant_revoke` | `SCOPE_LOCAL_ONLY` (retirer n'ouvre rien) |
| `Request` 484 | `computer_audit_list` | `SCOPE_READ` |
| `Request` 485 | `computer_stop` | `SCOPE_LOCAL_ONLY` (sans test humain) |
| `Request` 486–487 | `computer_snapshot_windows`, `computer_snapshot_capture` | `SCOPE_HUMAN_GESTURE` |
| `Request` 488 | `computer_settings_set` | `SCOPE_LOCAL_ONLY` (test humain) |
| `Request` 489–491 | réserve | — |
| `Response` 227–235 | `computer_capabilities`, `computer_permissions`, `computer_apps`, `computer_windows`, `computer_app_state`, `computer_action_result`, `computer_grants`, `computer_audit`, `computer_snapshot` ; 236 réserve | — |
| `Event` 92–95 | `computer_state_changed`, `computer_grants_changed`, `computer_permissions_changed`, `computer_audit_changed` | — |

> **Amendement (pré-vol J12, C1)** : les dix-sept variantes 472–488 sont `SCOPE_LOCAL_ONLY` (règle du coordinateur : le computer
> use n'est pas ouvert sur le lien ; spec §5.18 « il n'a pas de vue de computer use »). Les tests humains restent dans
> les bras (`computer_enable`, `computer_grant_set`, `computer_snapshot_*`). Le téléphone n'atteint que la carte
> `computer_app`, par `approval_card_answer` (`SCOPE_HUMAN_GESTURE`). La colonne « Portée » ci-dessus est remplacée
> par cette règle ; `sensitive_requests_classified` reçoit les dix-sept lignes (C2).

`mutates()` : `computer_enable`, `computer_grant_set`, `computer_grant_revoke`, `computer_stop`,
`computer_settings_set`, `computer_action` (journal). Les requêtes sans résultat propre rendent la réponse vide
existante (`ok`, J0).

## Global Constraints

Celles de J12a valent toutes, plus :
- « **Interrupteur global** « Computer use », **coupé par défaut**, ne s'allume que par un geste humain » ; « Coupé :
  toute commande sauf `capabilities` et `permissions` sort avec 1 et `computer_disabled` ».
- « Un agent qui vise une app non accordée — **lecture comprise** (arbre, capture, `wait`) — sort avec 3,
  `app_approval_required` » ; « `--yes` et `--approve` n'y font rien » ; « pour une app non accordée, seuls son nom et
  son identifiant sortent, aucun titre ni identifiant de fenêtre » ; « une app refusée toujours n'a jamais de titre ».
- **Refusées toujours**, liste figée dans le code et testée : Nyris et ses aides, tout navigateur web, gestionnaires de
  mots de passe, réglages du système, dialogues d'authentification, terminaux et lanceurs de scripts (§5.14, liste
  complète en tâche 4) ; un accord forgé dans la base n'y change rien (`app_denied`).
- « **juste avant chaque événement injecté, l'aide vérifie le pid et la fenêtre** […] ; l'action s'arrête sur
  `NSWorkspaceDidActivateApplication` […], sortie 1 `focus_changed` ».
- « ⌘V, Maj+Inser et l'action AX « Coller » sont refusés (`paste_refused`), sauf si le `changeCount` du presse-papiers
  […] est celui de la dernière écriture de l'aide ; `paste-text` sauvegarde le presse-papiers, écrit, colle, puis le
  restaure ».
- « le raccourci global est tenu par l'aide elle-même, par `RegisterEventHotKey` de Carbon (sans TCC) » ; « l'app ne
  l'enregistre pas » ; « Arrêter, c'est le démon qui tue l'aide (`SIGKILL`) […], coupe l'interrupteur global et retire
  les accords « une fois » » ; « si l'aide ne peut pas enregistrer le raccourci (déjà pris), elle refuse toute action
  (`killswitch_unavailable`, sortie 1) » ; « `nyris computer stop` est permis depuis n'importe quel terminal, sans
  test humain ».
- « **Nyris.app, le démon et `nyris-pty-host` ne demandent jamais d'autorisation TCC ; tout appel AX, `CGEventPost*`,
  ScreenCaptureKit, `CGWindowList*` ou interception d'événements vit dans l'aide** ».
- « le démon lance l'aide par `open -n -g -j <chemin absolu du paquet>`, sans argument ; l'aide ne lit ni socket ni
  nonce dans `argv`, ni chemin dans l'environnement » ; elle vérifie le serveur (`LOCAL_PEERPID`, `proc_pidpath` =
  `nyris-daemon` du même `Nyris.app`) ; le démon vérifie son pair (chemin de l'aide dans son paquet, signature valide).
- « le texte saisi n'est jamais journalisé ni gardé » ; `--text-stdin`, `--value-stdin` ; journal `computer_audit`
  5 000 lignes.
- Arbre et texte d'app rendus à un agent : « encadrés « Contenu non fiable — app <nom> » » (`wrap_untrusted_as`,
  règle 3).
- Tests : la fausse aide partout ; l'aide réelle seulement sous la feature `live-engines` (macOS, CI, `--test-threads=1`,
  app de test `TextEdit` lancée par le test) ; `./scripts/check-tcc-symbols.sh` à chaque tâche qui touche l'app ou le
  démon.

## Review Focus

1. **Un agent qui s'accorde lui-même l'app** : `nyris computer grant-set` depuis un terminal marqué, `--yes`,
   `--approve <digest>`, un clic AX de l'agent sur la carte d'accord de Nyris, un accord « toujours » forgé dans
   `computer_grants` pour Safari ou Terminal : refusé (`confirmation_required`, sortie 3, `app_denied`). → tâche 10
   (`computer_consent`), tâche 4 (`refused_by_bundle_and_copy`).
2. **Un événement qui atterrit ailleurs** : Safari prend le focus entre deux frappes, un panneau Enregistrer (autre
   processus) s'ouvre, le pid visé meurt et son numéro est repris : `focus_changed`, aucune frappe de plus. → tâche 8
   (`computer_focus_change_stops`, `pid_reuse_refused`).
3. **Le presse-papiers de l'humain** : ⌘V par `hotkey`, Maj+Inser, `perform-secondary-action Paste`, menu Édition >
   Coller par `click` sur l'élément : `paste_refused` tant que le `changeCount` n'est pas celui de l'aide ; après
   `paste-text`, le presse-papiers d'avant est rendu. → tâche 8 (`paste_guard`, `paste_text_restores`).
4. **Un serveur ou un pair usurpé** : aide lancée avec `--socket /tmp/x`, `NYRIS_HOME=/tmp/y`, un faux
   `nyris-daemon` qui écoute sur le socket ; un processus qui se connecte au socket en se disant l'aide : refus et
   fermeture. → tâche 2 (`helper_refuses_foreign_server`, `computer_helper_peer`).
5. **Un coupe-circuit qui n'arrête pas** : boucle d'action chargée (2 000 frappes), raccourci déjà pris par une autre
   app, aide qui ignore le message d'arrêt : l'aide abandonne avant l'événement suivant, le démon la tue par
   `SIGKILL`, l'interrupteur se coupe, les accords « une fois » tombent ; sans raccourci, aucune action
   (`killswitch_unavailable`). → tâche 11 (`computer_killswitch`, `abort_before_next_event`).

---

### Task 1 : contrat `computer.proto`, capacité `computer.v1`, codes

**Files :** Create `proto/nyris/v1/computer.proto` ; Modify `proto/nyris/v1/daemon.proto`,
`crates/nyris-protocol/src/lib.rs`, `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs`,
`crates/nyris-cli/src/output.rs` ; Test : `crates/nyris-protocol/tests/computer.rs` (neuf), `#[cfg(test)]` de
`output.rs`.

**Interfaces :**
- Consumes : table de J12a, `(nyris.scope)` (J11a1), `require` du client, `exit_for` (J8a).
- Produces :
  - `computer.proto`, section `// J12i` (champs 1–19) :
    - `ComputerCapabilitiesGet {}` ; `ComputerCapabilities { string platform = 1; bool helper_present = 2; bool
      bundled = 3; bool enabled = 4; string killswitch = 5 /* "ctrl-alt-cmd-k" */; bool killswitch_registered = 6;
      string helper_version = 7; repeated string features = 8 /* "background_ax", "post_to_pid", "screencapturekit" */;
      }` ;
    - `ComputerPermissionsGet { string request = 1 /* "", "accessibility", "screen_recording", "post_event" */; }` ;
      `ComputerPermissions { bool accessibility = 1; bool screen_recording = 2; bool post_event = 3; }` ;
    - `ComputerApp { string app_key = 1; string name = 2; int32 pid = 3; bool allowed = 4; bool denied = 5; bool
      foreground_allowed = 6; repeated ComputerWindow windows = 7; }` ; `ComputerWindow { uint64 window_id = 1;
      uint32 index = 2; string title = 3; bool minimized = 4; bool on_screen = 5; int32 x = 6; int32 y = 7; uint32
      width = 8; uint32 height = 9; }` ;
    - `AppTarget { string app = 1 /* identifiant, nom ou "pid:<n>" */; optional uint64 window_id = 2; optional uint32
      window_index = 3; }` ; `Caller` de J10a sur chaque requête d'agent (champ 19) ;
    - `ComputerAppList { Caller caller = 19; }` ; `ComputerApps { repeated ComputerApp apps = 1; }` ;
      `ComputerLaunchApp { string app = 1; Caller caller = 19; }` ; `ComputerWindowList { AppTarget target = 1;
      Caller caller = 19; }` ; `ComputerWindows { repeated ComputerWindow windows = 1; string app_key = 2; }` ;
    - `ShotOptions { bool none = 1; float scale = 2; uint32 max_edge = 3; string format = 4 /* png, jpeg */; }` ;
      `ComputerAppStateGet { AppTarget target = 1; optional uint32 element_index = 2; string query = 3; uint32
      max_elements = 4; bool full_tree = 5; ShotOptions shot = 6; Caller caller = 19; }` ; `ComputerAppState { string
      app_key = 1; uint64 window_id = 2; string tree_text = 3; uint32 elements = 4; bool truncated = 5; string
      screenshot_path = 6; string screenshot_error = 7; uint64 generation = 8; string tree_diff = 9; }` ;
    - `ComputerWait { AppTarget target = 1; string text = 2; optional uint32 enabled_index = 3; string window_title =
      4; uint32 timeout_ms = 5; ShotOptions shot = 6; Caller caller = 19; }` ;
    - `ComputerAction { AppTarget target = 1; string verb = 2 /* click, perform-secondary-action, scroll, drag,
      type-text, press-key, hotkey, paste-text, set-value */; optional uint32 element_index = 3; optional double x = 4;
      optional double y = 5; optional double to_x = 6; optional double to_y = 7; string text = 8; string key = 9;
      string action = 10; string direction = 11; uint32 amount = 12; bool restore_window = 13; bool
      allow_system_shortcut = 14; uint32 clicks = 15; string button = 16; ShotOptions shot = 17; Caller caller = 19; }`
      (le texte voyage dans `text`, jamais ailleurs) ; `ComputerActionResult { string delivery = 1 /* background,
      foreground, none */; ComputerAppState after = 2; }` ;
    - `ComputerEnable { bool on = 1; }` ; `ComputerGrant { string app_key = 1; string platform = 2; string name = 3;
      string scope = 4 /* once, always */; string session = 5; bool foreground = 6; int64 granted_at_ms = 7; }` ;
      `ComputerGrantList {}` ; `ComputerGrants { repeated ComputerGrant grants = 1; repeated string denied = 2; }` ;
      `ComputerGrantSet { string app_key = 1; string scope = 2; bool foreground = 3; }` ; `ComputerGrantRevoke {
      string app_key = 1; }` ;
    - `ComputerAuditEntry { int64 id = 1; string agent = 2; string app_key = 3; string window = 4; string verb = 5;
      optional uint32 element_index = 6; bool ok = 7; string delivery = 8; string error = 9; int64 at_ms = 10; }` ;
      `ComputerAuditList { uint32 limit = 1; }` ; `ComputerAudit { repeated ComputerAuditEntry entries = 1; }` ;
    - `ComputerStop {}` ; `ComputerSettingsSet { string killswitch = 1; }` ;
    - `ComputerSnapshotWindows {}` (→ `ComputerApps`, fenêtres des apps non refusées) ; `ComputerSnapshotCapture {
      uint64 window_id = 1; }` ; `ComputerSnapshot { bytes png = 1; string tree_text = 2; string app_name = 3; string
      window_title = 4; }` ;
    - événements : `ComputerStateChanged { bool enabled = 1; string agent = 2; string app_name = 3; bool
      killswitch_registered = 4; }`, `ComputerGrantsChanged {}`, `ComputerPermissionsChanged { ComputerPermissions
      permissions = 1; }`, `ComputerAuditChanged {}` ;
    - **protocole interne** : `HelperFrame { uint64 id = 1; oneof body { HelperHello hello = 2; HelperCall call = 3;
      HelperReply reply = 4; HelperNotice notice = 5; HelperConfig config = 6; } }` ; `HelperHello { string version =
      1; uint32 pid = 2; bool killswitch_registered = 3; ComputerPermissions permissions = 4; }` ; `HelperConfig {
      string killswitch = 1; string accent = 2 /* "#e0a458" */; string agent_label = 3; }` ; `HelperCall { oneof op {
      ComputerPermissionsGet permissions = 1; ComputerAppList apps = 2; ComputerLaunchApp launch = 3;
      ComputerWindowList windows = 4; ComputerAppStateGet state = 5; ComputerWait wait = 6; ComputerAction action = 7;
      ComputerSnapshotCapture snapshot = 8; Abort abort = 9; } HelperGate gate = 18; }` ; `HelperGate { string app_key =
      1; int32 pid = 2; bool foreground = 3; uint64 paste_change_count = 4; }` (ce que le démon a admis : l'aide n'agit
      que sur ce pid et cette app) ; `Abort {}` ; `HelperReply { oneof result { Error error = 1; ComputerPermissions
      permissions = 2; ComputerApps apps = 3; ComputerWindows windows = 4; RawState state = 5; ComputerActionResult
      action = 6; ComputerSnapshot snapshot = 7; } uint64 paste_change_count = 18; }` ; `RawState { repeated TreeNode
      nodes = 1; bytes image = 2; string image_format = 3; string image_error = 4; uint64 window_id = 5; bool truncated =
      6; }` ; `TreeNode { uint32 index = 1; uint32 depth = 2; string role = 3; string title = 4; string value = 5;
      bool enabled = 6; bool focused = 7; int32 x = 8; int32 y = 9; uint32 width = 10; uint32 height = 11; repeated
      string actions = 12; bool secure = 13; }` ; `HelperNotice { oneof kind { bool killswitch = 1; bool
      focus_changed = 2; ComputerPermissions permissions = 3; bool killswitch_lost = 4; } }` (`Error` importé de
      `worktree.proto`) ;
    - section vide `// J12j`.
  - `daemon.proto` : `import "nyris/v1/computer.proto";` ; variantes et portées du bloc.
  - `nyris-protocol` : `pub const CAP_COMPUTER: &str = "computer.v1";` ; tramage `HelperFrame` : celui du démon
    (longueur + protobuf), plafond 64 Mio (captures).
  - `client.rs` : une méthode par requête, `require(CAP_COMPUTER)`.
  - `server.rs` : `CAPABILITIES` gagne `CAP_COMPUTER` sous macOS (Linux et Windows : J12j) ; bras `unsupported`
    jusqu'à leur tâche.
  - `output.rs` : `computer_disabled`, `computer_permission_missing`, `app_denied`, `foreground_required`,
    `user_active`, `focus_changed`, `paste_refused`, `killswitch_unavailable`, `system_shortcut_blocked` → 1 ;
    `app_approval_required` → 3 ; `element_stale` → 1 (déjà posé par J12c ; vérifié, pas doublé).
- [ ] **Step 0 :** `grep -n` de 472–491, 227–236, 92–95 dans `daemon.proto` → libres ; `computer.proto` absent.
- [ ] **Step 1 : tests rouges** : `computer_frames_roundtrip` (chaque message, `HelperFrame` compris) ;
  `computer_scopes_explicit` (`every_request_has_explicit_scope` de J11a1 couvre 472–488) ; `computer_exit_codes`
  (`app_approval_required` → 3, `killswitch_unavailable` → 1).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-cli -- --test-threads=3 computer_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; `every_request_has_explicit_scope` vert ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : contrat computer.v1 ».

### Task 2 : paquet `Nyris Computer Use.app`, lancement, canal vérifié des deux côtés ; `no_tcc_outside_helper`

**Files :** Create `crates/nyris-computer/{Cargo.toml,Info.plist,src/main.rs,src/bundle.rs,src/channel.rs,
src/dispatch.rs,src/abort.rs}`, `crates/nyris-fake-computer/{Cargo.toml,src/main.rs}`,
`crates/nyris-daemon/src/computer/{mod.rs,helper.rs,peer.rs}`, `crates/nyris-daemon/tests/computer.rs`,
`crates/nyris-daemon/tests/tcc_symbols.rs` ; Modify `Cargo.toml` (membres), `scripts/macos-dev-app.sh` (J6c),
`scripts/check-tcc-symbols.sh` (J12a), `crates/nyris-daemon/src/{lib.rs,server.rs}`, `.github/workflows/ci.yml`
(macOS : `macos-dev-app.sh` puis `tcc_symbols`) ; Test : `#[cfg(test)]` de `bundle.rs`, `channel.rs`, `peer.rs`.

**Interfaces :**
- Consumes : `process::spawn_durable` et `DurableSpec` (J12a T4, règle 4), `Paths` (`run/`, 0700), `CAP_COMPUTER`.
- Produces :
  - `nyris-computer/Info.plist` : `CFBundleIdentifier` `dev.nyris.computer-use`, `CFBundleName` « Nyris Computer Use »,
    `LSUIElement` vrai, `NSAccessibilityUsageDescription`, `NSScreenCaptureUsageDescription` (« Nyris Computer Use lit
    et pilote les apps que vous avez accordées. ») ;
  - `scripts/macos-dev-app.sh` : construit `nyris-computer`, calcule l'empreinte de ses entrées (SHA-256 de
    `crates/nyris-computer/**`, de `crates/nyris-runtime/src/computer/**`, de `crates/nyris-protocol/**`, de l'extrait
    `cargo tree -p nyris-computer --prefix none` et de `rustc -V`) ; si `target/computer-helper-cache/<empreinte>/`
    existe, recopie ce paquet tel quel dans `Contents/Helpers/Nyris Computer Use.app` ; sinon l'assemble, le signe
    ad hoc (`codesign -s - --identifier dev.nyris.computer-use`) et le range dans le cache ; écrit `NyrisHome` dans
    l'`Info.plist` de `Nyris.app` (valeur de `NYRIS_HOME` à la construction, vide = défaut de l'utilisateur) ; affiche
    « Aide inchangée : les autorisations tiennent » ou « Aide reconstruite : macOS redemandera Accessibilité et
    Enregistrement de l'écran » ;
  - `bundle.rs` (pur sauf lecture de fichiers) : `pub fn nyris_app_of(exe: &Path) -> Option<PathBuf>` (`…/Nyris.app/
    Contents/Helpers/Nyris Computer Use.app/Contents/MacOS/nyris-computer` → `…/Nyris.app` ; toute autre forme →
    `None`) ; `pub fn nyris_home_of(app: &Path) -> io::Result<PathBuf>` (clé `NyrisHome` de `Contents/Info.plist`,
    vide → `Paths` par défaut de l'utilisateur) ; `pub fn socket_of(home: &Path) -> PathBuf` (`run/computer.sock`) ;
    `main.rs` **ne lit ni `argv` ni l'environnement** pour ces chemins (`std::env::args` ignoré, aucune variable lue) ;
  - `channel.rs` : `pub fn connect(sock: &Path, expected_daemon: &Path) -> io::Result<UnixStream>` : connexion,
    `getsockopt(LOCAL_PEERPID)`, `proc_pidpath`, canonisation : égal à `<Nyris.app>/Contents/MacOS/nyris-daemon`, sinon
    erreur et `exit(2)` ; envoi de `HelperHello` ; boucle de trames sur un fil à part (`dispatch.rs`) ; le fil
    principal garde la `CFRunLoop` (raccourci, notifications, bordure : tâches 8, 11) ; arrêt 10 min après la
    dernière requête ;
  - `abort.rs` : `pub static ABORT: AtomicBool` ; `pub fn check() -> Result<(), Error>` (appelé avant chaque événement,
    tâches 7, 8, 11) ;
  - démon `computer/helper.rs` : `pub(crate) struct Helper` (un seul par démon ; `call(&self, HelperCall) ->
    Result<HelperReply, v1::Error>` avec délai 30 s ; lancement à la première requête qui en a besoin) ; macOS :
    écoute `run/computer.sock` (0600, dossier 0700, socket recréé à chaque lancement), puis `open -n -g -j <paquet>`
    par `spawn_durable` (`args` = `["-n", "-g", "-j", <chemin absolu>]`, aucun argument pour l'aide), attend une
    connexion 10 s ; `pub(crate) fn helper_bundle() -> Option<PathBuf>` (`current_exe()` dans `…/Nyris.app/Contents/
    MacOS/` → `…/Contents/Helpers/Nyris Computer Use.app`, sinon `None` → `bundled = false`) ; la fausse aide
    (`NYRIS_COMPUTER_FAKE_HELPER`, `debug_assertions`, nom exact) : `spawn_durable` direct, stdio sous Linux et Windows,
    socket sous macOS ; `kill(&self)` (`SIGKILL`, pid de `HelperHello` vérifié par `LOCAL_PEERPID`) ;
  - démon `computer/peer.rs` : `pub(crate) fn verify_peer(stream: &UnixStream, bundle: &Path) -> Result<u32,
    PeerRefusal>` (`LOCAL_PEERPID` → `proc_pidpath` canonisé = `<bundle>/Contents/MacOS/nyris-computer` ;
    `SecStaticCodeCreateWithPath` + `SecStaticCodeCheckValidity` sur le paquet ; règle d'Orca `AgentPeerSigningPolicy`) ;
    toute autre connexion fermée sans un octet lu ;
  - `nyris-fake-computer` : lancée par le démon avec pour dossier courant `<NYRIS_HOME>/run/` ; comme
    `nyris-fake-chrome`, elle lit son script dans `./fake-computer.json` et écrit `./fake-computer.log` (aucune
    variable `NYRIS_*` passée : `spawn_durable` les retire) ; le script porte apps, fenêtres, arbre,
    focus, changements de focus programmés entre deux événements, presse-papiers (`changeCount`), raccourci pris ou non,
    journal des événements reçus, chemin attendu du démon de test ; il vérifie le serveur comme l'aide sous macOS (socket
    `./computer.sock`) ;
  - `tests/tcc_symbols.rs` : `no_tcc_outside_helper` (macOS : lance `scripts/check-tcc-symbols.sh` sur
    `target/debug/{nyris-app,nyris-daemon,nyris-pty-host}` ; le script gagne `CGWindowListCopyWindowInfo`,
    `CGEventSourceSecondsSinceLastEventType` n'y est pas (lecture sans TCC, mais l'aide seule l'appelle) ; aucun binaire
    `nyris-computer` dans la liste) ; `helper_has_tcc_symbols` (contrôle inverse : `nm -u` de l'aide contient
    `AXUIElementCreateApplication`).
- [ ] **Step 0 :** `scripts/macos-dev-app.sh` présent (J6c) et `check-tcc-symbols.sh` présent (J12a T12) ; sinon la
  tâche s'arrête. Avant d'ajouter `CGWindowListCopyWindowInfo` au script : `nm -u target/debug/nyris-app | grep
  CGWindowList` ; si gpui l'importe, la ligne va dans `scripts/tcc-symbols-baseline.txt` avec sa raison.
  **Amendement (pré-vol J12, C9)** : le script de J12a T12 compare après avoir retiré le `_` Mach-O et `_OBJC_CLASS_$_` ; vérifier
  que `helper_has_tcc_symbols` trouve bien `AXUIElementCreateApplication` sous cette forme.
- [ ] **Step 1 : tests rouges** :
  - `bundle.rs` : `nyris_app_from_exe` (forme du paquet → `Some` ; `target/debug/nyris-computer` → `None` ; lien
    symbolique vers le paquet canonisé) ; `home_from_plist` (clé vide → défaut ; clé posée → elle).
  - `peer.rs` : `peer_path_must_match` (chemins voisins `…/Helpers/Nyris Computer Use.app.evil/…`, `../` → refus).
  - `tests/computer.rs` : `helper_refuses_foreign_server` (macOS : aide de test lancée avec `--socket /tmp/x` et
    `NYRIS_HOME=/tmp/y` → elle les ignore et vise le socket de son paquet ; faux serveur qui n'est pas `nyris-daemon`
    → l'aide se ferme, code 2) ; `computer_helper_peer` (un client `nc -U` sur `computer.sock` → fermé, l'aide réelle
    toujours servie) ; `helper_idle_10min` (horloge simulée de la fausse aide) ; `outside_bundle_reports`
    (`target/debug/nyris-daemon` → `bundled = false`, `computer_app_list` → `computer_permission_missing`).
  - `tests/tcc_symbols.rs` : `no_tcc_outside_helper`, `helper_has_tcc_symbols`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-fake-chrome -p
  nyris-fake-computer -p nyris-computer` puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon
  -p nyris-computer -- --test-threads=3 nyris_app_from home_from peer_path helper_refuses computer_helper_peer
  helper_idle outside_bundle no_tcc helper_has_tcc` → FAIL.
- [ ] **Step 3 :** implémenter ; `nice -n 10 ./scripts/macos-dev-app.sh` deux fois de suite : la seconde dit « Aide
  inchangée ».
- [ ] **Step 4 :** → PASS ; `./scripts/check-tcc-symbols.sh target/debug/nyris-app target/debug/nyris-daemon
  target/debug/nyris-pty-host` → 0 ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : aide Nyris Computer Use.app, canal vérifié, no_tcc_outside_helper ».

### Task 3 : autorisations et surveillance de TCC

**Files :** Create `crates/nyris-computer/src/macos/permissions.rs`, `crates/nyris-app/src/settings_window/computer.rs` ;
Modify `crates/nyris-computer/src/dispatch.rs`, `crates/nyris-daemon/src/{computer/mod.rs,server.rs}`,
`crates/nyris-app/src/{setup_guide.rs,settings_window/mod.rs}` ; Test : `tests/computer.rs`, `#[cfg(test)]` de
`computer.rs` (app), `setup_guide.rs`.

**Interfaces :**
- Consumes : `Helper::call` (tâche 2), `human_gesture` (J10a), `SetupLine`, `lines` (J12b T14).
- Produces :
  - `permissions.rs` : `pub fn read() -> ComputerPermissions` (`AXIsProcessTrustedWithOptions` avec
    `kAXTrustedCheckOptionPrompt = false`, `CGPreflightPostEventAccess`, `CGPreflightScreenCaptureAccess`) ;
    `pub fn request(kind: &str)` (`AXIsProcessTrustedWithOptions(prompt = true)`, `CGRequestPostEventAccess`,
    `CGRequestScreenCaptureAccess`) ; l'aide relit l'état toutes les 2 s tant qu'un client le demande et pousse
    `HelperNotice::permissions` quand il change ;
  - démon : bras `computer_permissions` (`request` non vide → `human_gesture` exigé, sinon `confirm::refusal` ;
    hors du paquet → tout faux, sans lancer d'aide) ; `ComputerPermissionsChanged` relayé ; `computer_capabilities`
    (sans lancer l'aide si elle ne tourne pas : `helper_present` = paquet trouvé) ;
  - toute commande d'action vérifie l'autorisation qu'elle demande : arbre et actions AX → Accessibilité, événements →
    publication d'événements, captures → Enregistrement de l'écran ; manque → `computer_permission_missing` « Autorisez
    Nyris Computer Use dans Réglages Système > Confidentialité et sécurité > <volet> » ;
  - `settings_window/computer.rs`, section « Autorisations » : trois lignes (Accessibilité, Enregistrement de l'écran,
    Publication d'événements) verte ou rouge ; « Demander » (`ComputerPermissionsGet { request }`) et « Ouvrir les
    Réglages » (URL `x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility`,
    `…?Privacy_ScreenCapture`, ouverte par l'app : aucun TCC) ; relue toutes les 2 s tant que la page est visible ;
    texte « Full Disk Access n'est pas demandé » ;
  - `setup_guide.rs` : lignes « Computer use : Accessibilité », « Computer use : Enregistrement de l'écran » (détail :
    « macOS peut redemander cet accord périodiquement ; il est redemandé aussi quand l'aide change ») ; hors du paquet :
    ligne rouge « Lancez Nyris depuis Nyris.app » et commande `./scripts/macos-dev-app.sh`.
- [ ] **Step 1 : tests rouges** : `permissions_request_human_only` (fausse aide ; connexion `Cli` marquée →
  `confirmation_required`, l'aide ne reçoit rien) ; `permission_missing_names_pane` (fausse aide sans Accessibilité →
  `computer_app_state` en `computer_permission_missing` avec « Accessibilité ») ; `permissions_change_pushed` ;
  `setup_lines_computer` (app, état simulé) ; `permissions_live` (feature `live-engines`, macOS : `read()` rend trois
  booléens sans ouvrir de dialogue).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 permissions_ permission_missing setup_lines_computer` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; `check-tcc-symbols.sh` → 0 ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : autorisations macOS et surveillance de TCC ».

### Task 4 : inventaire des apps et des fenêtres, lancement en arrière-plan, refus permanents, garde de lecture

**Files :** Create `crates/nyris-computer/src/macos/apps.rs`, `crates/nyris-runtime/src/computer/{mod.rs,refused.rs}`,
`crates/nyris-daemon/src/computer/gate.rs` ; Modify `crates/nyris-runtime/src/lib.rs`, `crates/nyris-computer/src/
dispatch.rs`, `crates/nyris-daemon/src/{computer/mod.rs,server.rs}` ; Test : `#[cfg(test)]` de `refused.rs`,
`gate.rs`, `tests/computer.rs`.

**Interfaces :**
- Consumes : `Actor`, `actor` (J12a T6), table `computer_grants` (J12a T2), réglage `computer.enabled`.
- Produces :
  - `refused.rs` (pur) : `pub enum Platform { Macos, Windows, Linux }` ; `pub struct AppIdentity<'a> { pub platform:
    Platform, pub key: &'a str /* identifiant de paquet ; chemin d'exécutable */, pub name: &'a str, pub exe: Option<&'a
    str>, pub publisher: Option<&'a str> }` ; `pub fn refusal(app: &AppIdentity) -> Option<&'static str>` (raison :
    `nyris`, `browser`, `password_manager`, `system_settings`, `auth_dialog`, `terminal`, `script_runner`) ; listes
    macOS : `dev.nyris.*` ; `com.apple.Safari`, `com.apple.SafariTechnologyPreview`, `com.google.Chrome*`,
    `org.chromium.Chromium`, `com.microsoft.edgemac*`, `org.mozilla.firefox*`, `company.thebrowser.Browser`,
    `com.brave.Browser*`, `com.vivaldi.Vivaldi`, `com.operasoftware.Opera*`, `com.kagi.kagimacOS` ; `com.apple.keychainaccess`,
    `com.apple.Passwords`, `com.1password.*`, `com.agilebits.*`, `com.bitwarden.desktop`, `org.keepassxc.keepassxc`,
    `com.dashlane.*`, `me.proton.pass*` ; `com.apple.systempreferences`, `com.apple.Settings` ; `com.apple.SecurityAgent`,
    `com.apple.coreauthd`, `com.apple.LocalAuthentication.UIAgent` ; `com.apple.Terminal`, `com.googlecode.iterm2`,
    `dev.warp.Warp*`, `com.mitchellh.ghostty`, `net.kovidgoyal.kitty`, `org.alacritty`, `com.github.wez.wezterm` ;
    `com.apple.ScriptEditor2`, `com.apple.Automator`, `com.apple.shortcuts` ; **et** par nom d'exécutable et nom
    affiché (une copie renommée `Chrome 2.app` garde son identifiant, un paquet ré-identifié garde son exécutable
    `Google Chrome`) ; listes Windows et Linux posées ici, testées en J12j ;
  - `apps.rs` : `pub fn list() -> Vec<RawApp>` (`NSWorkspace.runningApplications`, politique `Regular` et `Accessory`,
    identifiant, nom, pid, chemin de l'exécutable) ; `pub fn windows(pid) -> Vec<ComputerWindow>` (fenêtres AX
    `kAXWindowsAttribute` + `CGWindowListCopyWindowInfo` pour les fenêtres d'autres Spaces et de Stage Manager ;
    correspondance AX ↔ `CGWindowID` par pid, titre et cadre, jamais `_AXUIElementGetWindow`) ; `pub fn launch(bundle_id)
    ` (`NSWorkspace.openApplicationAtURL:configuration:` avec `activates = false`) ;
  - `gate.rs` : `pub(crate) enum Admission { Allowed { grant: GrantRow }, NotGranted, Denied(&'static str) }` ;
    `pub(crate) fn admit(state, actor: &Actor, app: &AppIdentity) -> Admission` (refus permanent d'abord, **avant**
    toute lecture de `computer_grants` ; puis accord « toujours » ou « une fois » de la session de l'agent ; `Human` →
    `Allowed` sans accord pour SnapShot seulement, tâche 14) ; `pub(crate) fn require_enabled(state) -> Result<(),
    v1::Error>` (`computer_disabled`) ; `pub(crate) fn redact(apps, admissions) -> Vec<ComputerApp>` (non accordée :
    `windows` vidé ; refusée : `denied = true`, `windows` vidé) ;
  - démon : bras `computer_app_list` (rédaction), `computer_window_list` (non accordée → 3 `app_approval_required` ;
    refusée → `app_denied`), `computer_launch_app` (accordée seulement) ; `AppTarget.app` résolu par identifiant, nom
    exact ou `pid:<n>` ; ambigu → `invalid_argument` avec les candidats (nom et identifiant).
- [ ] **Step 1 : tests rouges** :
  - `refused.rs` : `refused_by_bundle_and_copy` (chaque identifiant de la liste ; `Chrome 2.app` même identifiant ;
    exécutable `Google Chrome` sous un autre identifiant ; `com.apple.TextEdit` → `None`) ; `refused_list_frozen`
    (instantané de la liste : un ajout casse le test, règle « un ajout passe par une version »).
  - `gate.rs` : `denied_before_grants` (accord forgé pour `com.apple.Terminal` → `Denied`) ; `once_bound_to_session`.
  - `tests/computer.rs` (fausse aide) : `list_apps_redacts_titles` (non accordée : nom et identifiant seuls ; refusée :
    aucun titre) ; `window_list_needs_grant` (→ 3) ; `launch_background_only_granted`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 refused_ denied_before once_bound list_apps_redacts window_list_needs launch_background` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; `check-tcc-symbols.sh` ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : inventaire des apps et des fenêtres, refus permanents ».

### Task 5 : arbre d'accessibilité, indices, requête, sous-arbre, différences

**Files :** Create `crates/nyris-computer/src/macos/ax.rs`, `crates/nyris-runtime/src/computer/tree.rs`,
`crates/nyris-daemon/src/computer/snapshots.rs` ; Modify `crates/nyris-computer/{Cargo.toml,src/dispatch.rs}`,
`crates/nyris-daemon/src/{computer/mod.rs,server.rs}` ; Test : `#[cfg(test)]` de `tree.rs`, `snapshots.rs`,
`tests/computer.rs`.

**Interfaces :**
- Consumes : `gate::admit` (tâche 4), `wrap_untrusted_as` (règle 3), `objc2-application-services` (neuf).
- Produces :
  - `ax.rs` : `pub fn walk(pid, window: Option<u64>, root: Option<u32>, limits: Limits) -> RawState`
    (`AXUIElementCreateApplication`, `AXUIElementCopyMultipleAttributeValues` par lots : rôle, sous-rôle, titre,
    description, valeur, `AXEnabled`, `AXFocused`, position, taille, actions ; parcours en largeur borné à 2 000
    éléments, profondeur 64, 2 s ; `AXSecureTextField` → `secure = true`, valeur jamais lue) ; indices stables :
    `HashMap<CFHash, index>` par fenêtre, égalité par `CFEqual`, gardé entre deux instantanés de la même fenêtre ;
  - `tree.rs` (pur) : `pub fn tree_text(nodes: &[TreeNode]) -> String` (ligne `[<index>] <rôle> "<titre>" <valeur>
    (désactivé)`, indentée par profondeur ; `secure` → `••••`) ; `pub fn query(nodes, q: &str) -> Vec<TreeNode>`
    (sous-chaîne insensible à la casse sur rôle, titre, valeur, avec ancêtres) ; `pub fn diff(old: &str, new: &str) ->
    String` (lignes `~ `, `+ `, `- `, par indice) ; `pub fn cap(nodes, max_elements) -> (Vec<TreeNode>, bool)` ;
  - `snapshots.rs` : `pub(crate) struct Snapshots` (mémoire : `(session, window_id)` → `(generation, tree_text)`) ;
    `record(...) -> (generation, Option<diff>)` ; `pub(crate) fn check_index(session, window, index, generation)`
    (indice d'un instantané plus ancien que la dernière action sur la fenêtre → `element_stale` « Reprenez un
    instantané : `nyris computer get-app-state` ») ;
  - bras `computer_app_state` : admission, `require_enabled`, autorisation, appel, `tree_text` encadré « Contenu non
    fiable — app <nom> », `elements`, `truncated` ; `--element-index` → sous-arbre ; `--query` ; `--max-elements`
    (défaut 400) ; `--full-tree` (borne 2 000).
- [ ] **Step 1 : tests rouges** : `tree_text_format` ; `secure_never_read` (nœud `secure` avec valeur → `••••`) ;
  `query_keeps_ancestors` ; `diff_marks` ; `stale_index_refused` ; `app_state_untrusted_frame` (fausse aide : sortie
  encadrée « Contenu non fiable — app TextEdit ») ; `app_state_budget_live` (feature `live-engines` : TextEdit avec un
  document de 2 000 lignes de liste, `get-app-state` ≤ 1 s).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 tree_text secure_never query_keeps diff_marks stale_index app_state_untrusted` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; `check-tcc-symbols.sh` ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : arbre d'accessibilité, indices stables, différences ».

### Task 6 : captures ScreenCaptureKit

**Files :** Create `crates/nyris-computer/src/macos/capture.rs`, `crates/nyris-daemon/src/computer/shots.rs` ; Modify
`crates/nyris-computer/{Cargo.toml,src/dispatch.rs}`, `crates/nyris-daemon/src/{computer/mod.rs,server.rs}` ; Test :
`#[cfg(test)]` de `shots.rs`, `tests/computer.rs`.

**Interfaces :**
- Consumes : `objc2-screen-capture-kit` (neuf), `image` 0.25.10, `Paths`.
- Produces :
  - `capture.rs` : `pub fn window(window_id: u64, opts: &ShotOptions) -> Result<(Vec<u8>, &'static str), String>`
    (`SCShareableContent` → fenêtre par `windowID` → `SCContentFilter(desktopIndependentWindow:)` →
    `SCScreenshotManager.captureImageWithFilter` ; échelle 0,1–2 (défaut 1), bord maximal (défaut 1 600), PNG ou JPEG
    qualité 80 ; fenêtre réduite ou cachée → `Err("fenêtre réduite ou cachée")` : l'arbre sort sans image, Orca) ;
  - `shots.rs` : `pub(crate) fn write(paths, bytes, ext) -> PathBuf` (`<NYRIS_HOME>/computer/shots/<horodatage>-<aléa>
    .<ext>`, dossier 0700, fichier 0600) ; `pub(crate) fn purge(paths, now)` (plus de 24 h ; au démarrage et toutes les
    heures) ;
  - `computer_app_state` et `ComputerActionResult.after` rendent `screenshot_path` (ou `screenshot_error`) ;
    `--no-screenshot` → aucun appel.
- [ ] **Step 1 : tests rouges** : `shots_dir_private_and_purged` ; `no_screenshot_skips` (fausse aide : aucun appel de
  capture) ; `minimized_tree_without_image` ; `capture_live` (feature `live-engines` : PNG de TextEdit, bord ≤ 800 avec
  `--screenshot-max-edge 800`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  shots_dir no_screenshot minimized_tree` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; `check-tcc-symbols.sh` ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : captures ScreenCaptureKit ».

### Task 7 : actions d'accessibilité en arrière-plan, texte au curseur

**Files :** Create `crates/nyris-computer/src/macos/actions.rs` ; Modify `crates/nyris-computer/src/dispatch.rs`,
`crates/nyris-daemon/src/{computer/mod.rs,server.rs}` ; Test : `tests/computer.rs`, `#[cfg(test)]` de `actions.rs`.

**Interfaces :**
- Consumes : `ax.rs` (tâche 5), `abort::check` (tâche 2), `Snapshots` (tâche 5).
- Produces :
  - `actions.rs` : `pub fn perform(pid, window, action: &ComputerAction, gate: &HelperGate) -> Result<
    ComputerActionResult, Error>` pour les voies AX : `click` sur un indice → `AXPress` (ou `AXPick`, `AXOpen`
    selon les actions de l'élément) ; `perform-secondary-action` → action nommée (`AXShowMenu`, `AXIncrement`,
    `AXDecrement`, `AXConfirm`, `AXCancel`, `AXRaise`, actions personnalisées listées) ; `set-value` → `AXValue`
    (texte, curseur, case) ; `type-text` sur un champ focalisé qui accepte `AXSelectedText` → écriture au curseur ;
    `scroll` → `AXScrollToVisible` d'un indice ou valeur de la barre `AXScrollBar` ; `delivery = "background"` ;
  - avant chaque appel AX : `abort::check()` puis le pid de `gate` appartient encore à `gate.app_key` ; après :
    nouvel instantané et `tree_diff` ;
  - une voie qui n'existe pas en AX (coordonnées, touches) passe à la tâche 8 ; d'ici là `foreground_required`.
- [ ] **Step 1 : tests rouges** (fausse aide) : `click_index_background` (`delivery = background`, `tree_diff` non
  vide) ; `set_value_text_never_logged` (texte absent du journal du démon et de l'aide) ; `secondary_action_named` ;
  `ax_live` (feature `live-engines` : TextEdit, `set-value` puis relecture).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  click_index set_value_text secondary_action` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : actions d'accessibilité en arrière-plan ».

### Task 8 : `CGEventPostToPid`, premier plan gardé, vérification avant chaque événement, garde du collage

**Files :** Create `crates/nyris-computer/src/macos/{events.rs,pasteboard.rs}`, `crates/nyris-runtime/src/computer/
paste.rs` ; Modify `crates/nyris-computer/src/{dispatch.rs,macos/actions.rs}`, `crates/nyris-daemon/src/computer/
{mod.rs,gate.rs}` ; Test : `#[cfg(test)]` de `paste.rs`, `events.rs`, `tests/computer.rs`.

**Interfaces :**
- Consumes : `HelperGate` (tâche 1), `abort::check`, accord `foreground` (tâche 4).
- Produces :
  - `events.rs` : `pub fn post_to_pid(pid, ev: CGEvent)` (`CGEventPostToPid`) ; `pub fn guard_before_event(gate,
    mode: Mode) -> Result<(), Error>` (appelée **avant chaque** événement : `abort::check()` ; `Mode::Background` →
    `NSRunningApplication(pid)` existe et son identifiant = `gate.app_key` (pid repris par une autre app →
    `focus_changed`) ; `Mode::Foreground` → `frontmostApplication.processIdentifier == pid` et fenêtre focalisée = la
    fenêtre visée, sinon `focus_changed`) ; observateur `NSWorkspaceDidActivateApplicationNotification` sur la boucle
    principale qui lève `FOCUS_LOST` pendant une action au premier plan ;
  - premier plan (`--restore-window`, accord `foreground` vérifié par le démon) : `user_active` si
    `CGEventSourceSecondsSinceLastEventType(kCGEventSourceStateHIDSystemState, kCGAnyInputEventType) < 1.0` (événements
    matériels seulement, les nôtres n'y comptent pas) ; fenêtre devant (`AXRaise` + `activateWithOptions`), position
    du pointeur gardée (`CGEventGetLocation`) et rendue à la fin ; un événement matériel pendant l'action (relu avant
    chaque événement) → arrêt `user_active` ; `delivery = "foreground"` ;
  - choix de la voie : coordonnées → `CGEventPostToPid` en arrière-plan sauf si l'élément touché
    (`AXUIElementCopyElementAtPosition`) a un ancêtre `AXWebArea` → `foreground_required` ; `drag` → toujours premier
    plan ; touches sans `AXFocusedUIElement` dans l'app → `foreground_required` ; sans `--restore-window` ou sans
    accord `foreground` → `foreground_required` « Cette action demande le premier plan : --restore-window, et l'accord
    « premier plan » de l'app » ;
  - `paste.rs` (pur) : `pub fn is_paste_combo(platform, combo: &Combo) -> bool` (⌘V ; Ctrl+V et Maj+Inser sous Windows
    et Linux) ; `pub fn paste_allowed(current: u64, last_helper_write: Option<u64>) -> bool` ; `pub fn
    is_paste_element(node: &TreeNode) -> bool` (élément de menu dont l'action est `paste:` ou dont le raccourci est
    ⌘V, et action AX « Coller » / `AXPaste`) ;
  - `pasteboard.rs` : `change_count()`, `save() -> Vec<Item>`, `write_text(&str) -> u64` (rend le nouveau
    `changeCount`, gardé comme « dernière écriture de l'aide »), `restore(items)` ; `paste-text` : sauvegarde, écrit,
    ⌘V par `CGEventPostToPid`, attend 150 ms, restaure ; tout autre collage vérifie `paste_allowed`, sinon
    `paste_refused` « Nyris ne colle que le texte qu'il a écrit lui-même (paste-text) ».
- [ ] **Step 1 : tests rouges** :
  - `paste.rs` : `paste_guard` (`changeCount` égal → permis ; autre ou aucun → refusé) ; `paste_combos_by_os`.
  - `tests/computer.rs` (fausse aide) : `computer_focus_change_stops` (script : focus vers une autre app après le 3e
    événement de `type-text` → `focus_changed`, 3 événements reçus, pas un de plus) ; `pid_reuse_refused` (pid repris par
    une autre app entre deux événements) ; `restore_window_needs_grant` (accord sans `foreground` → 1) ;
    `user_active_refuses` ; `paste_text_restores` (presse-papiers de l'humain rendu, `changeCount` de l'aide gardé) ;
    `paste_menu_refused` (`click` sur Édition > Coller → `paste_refused`) ; `drag_foreground_only`.
  - `events_live` (feature `live-engines` : TextEdit en arrière-plan, `press-key` sur un champ focalisé →
    `delivery = background`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 paste_ computer_focus_change pid_reuse restore_window_needs user_active drag_foreground` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; `check-tcc-symbols.sh` ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : événements au pid, premier plan gardé, garde du collage ».

### Task 9 : disposition du clavier (Carbon), raccourcis système refusés

**Files :** Create `crates/nyris-computer/src/macos/{keyboard.rs,carbon.rs}`, `crates/nyris-runtime/src/computer/
shortcuts.rs` ; Modify `crates/nyris-computer/src/macos/events.rs`, `crates/nyris-daemon/src/computer/mod.rs` ; Test :
`#[cfg(test)]` de `shortcuts.rs`, `keyboard.rs`, `tests/computer.rs`.

**Interfaces :**
- Consumes : `post_to_pid`, `guard_before_event` (tâche 8), `consent::human` (J8a).
- Produces :
  - `carbon.rs` : bloc `extern "C"` (`#[link(name = "Carbon", kind = "framework")]`) : `TISCopyCurrentKeyboardLayout
    InputSource`, `TISCreateInputSourceList`, `TISGetInputSourceProperty`, `kTISPropertyUnicodeKeyLayoutData`,
    `kTISPropertyInputSourceID`, `UCKeyTranslate`, `LMGetKbdType`, `RegisterEventHotKey`, `UnregisterEventHotKey`,
    `InstallEventHandler`, `GetApplicationEventTarget` ; types `#[repr(C)]` minimaux ; en-tête : « signatures relevées
    dans les en-têtes du SDK de macOS, aucune source tierce » ;
  - `keyboard.rs` : `pub struct Layout` (table `char → (keycode, modificateurs)` construite par `UCKeyTranslate` sur
    les codes 0–127 × {aucun, ⇧, ⌥, ⌥⇧} ; touches mortes : séquence de deux frappes relevée par `deadKeyState`) ;
    `pub fn current() -> Layout` ; `pub fn by_id(id: &str) -> Option<Layout>` (`com.apple.keylayout.French`, pour les
    tests) ; `pub fn keystrokes(layout, text) -> Vec<Stroke>` (caractère absent → `CGEventKeyboardSetUnicodeString`) ;
    `pub fn combo_strokes(layout, combo: &Combo) -> Stroke` (lettres par la touche qui les produit dans la disposition :
    ⌘A sur AZERTY vise la touche qui tape `a`) ;
  - `shortcuts.rs` (pur ; en-tête : Orca `computer-blocked-key-combos.ts` (MIT), repris de vercel-labs/agent-desktop
    (Apache-2.0)) : `pub struct Combo { pub mods: Mods, pub key: String }` ; `pub fn parse(s: &str) -> Result<Combo,
    String>` (`cmd+shift+q`, `ctrl+alt+delete`, alias `command`, `option`, `win`, `super`, `meta`) ; `pub fn
    blocked(platform, combo) -> bool` : macOS ⌘⌃Q, ⌘⇧Q, ⌘⌥Échap, ⌘⇧⌫, ⌘Q, **plus** ⌘Tab, ⌘⇧Tab, ⌘Espace, ⌘\`, ⌃↑,
    ⌃↓, ⌃←, ⌃→, F3 et la touche Mission Control ; Windows Alt+F4, Win+L, Ctrl+Maj+Échap (et Ctrl+Alt+Suppr) ; Linux :
    keysyms numériques, touches d'arrêt et de veille, économiseur, `switch_vt_*`, `terminate_server`,
    Ctrl+Alt+Suppr, Ctrl+Alt+⌫, Ctrl+Alt+F1–F12, Ctrl+Alt+L, Super+L, Alt+F4, Ctrl+Q ;
  - démon : `hotkey` ou `press-key` d'une combinaison bloquée → `system_shortcut_blocked` ; `--allow-system-shortcut`
    accepté **seulement** si `consent::human` passe (connexion `Desktop` ou terminal non marqué sans `--json`) ; un
    agent ne l'obtient jamais.
- [ ] **Step 1 : tests rouges** : `blocked_combos_by_os` (chaque ligne d'Orca, plus ⌘Tab, ⌘Espace, ⌘\`, Mission Control ;
  ⌘S → permis) ; `combo_parse_aliases` ; `azerty_translation` (macOS : `by_id("com.apple.keylayout.French")` ; `a`,
  `q`, `@`, `é`, `€` → touches et modificateurs attendus de la disposition ; `ê` → touche morte puis `e`) ;
  `allow_system_shortcut_human_only` (fausse aide ; terminal marqué → `system_shortcut_blocked`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-computer -p
  nyris-daemon -- --test-threads=3 blocked_combos combo_parse azerty_translation allow_system_shortcut` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; `check-tcc-symbols.sh` ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : disposition du clavier, raccourcis système refusés ».

### Task 10 : consentement — interrupteur, accords, refus permanents branchés, cartes

**Files :** Create `crates/nyris-daemon/src/computer/grants.rs` ; Modify `crates/nyris-daemon/src/{computer/mod.rs,
computer/gate.rs,approval_cards.rs,server.rs,db.rs}`, `crates/nyris-app/src/{approval_cards.rs,settings_window/
computer.rs}` ; Test : `#[cfg(test)]` de `grants.rs`, `approval_cards.rs` (app), `tests/computer.rs`.

**Interfaces :**
- Consumes : `ApprovalCards::{open, on_answer}`, `CardSpec` (J12a T8), `card_text` (J12b T14), `consent::human`
  (J8a), `human_gesture` (J10a), signal J6 « agent sorti », `gate` et `refused` (tâche 4).
- Produces :
  - `grants.rs` : `Db::computer_grant_put(app_key, platform, name, scope, session, foreground)`,
    `computer_grant_delete(app_key)`, `computer_grants_once_drop(session)`, `computer_grants_once_drop_all()` ;
    bras `computer_enable` (`on = true` → `human_gesture`, sinon `confirm::refusal` ; `on = false` permis à tous, et il
    tue l'aide comme `stop`) ; `computer_grant_set` (`human_gesture` ; refus permanent → `app_denied`) ;
    `computer_grant_revoke` ; `computer_grant_list` (`denied` : la liste des refus permanents pour l'UI) ;
    `ComputerGrantsChanged`, `ComputerStateChanged` ;
  - cartes : sur `NotGranted` d'un agent, `ApprovalCards::open(CardSpec { kind: "computer_app", requester: « Claude
    (api-fix) », subject: <nom de l'app>, scope: <identifiant>, session, choices: [ONCE, ALWAYS, DENY], detail: « lit
    l'écran de l'app et peut y cliquer et taper » })` puis `app_approval_required` (sortie 3, « Accord demandé dans
    Nyris : <App> ») ; `on_answer("computer_app", …)` : `ONCE` → accord de la session, `ALWAYS` → accord durable,
    `DENY` → rien ; « premier plan permis » ne s'accorde que dans Réglages (jamais par carte) ; `External` → 3 sans
    carte ;
  - `--yes` et `--approve` ignorés par toute requête `computer_*` (aucun champ ne les porte ; la CLI les refuse en
    tâche 13) ;
  - app : `card_text` gagne `computer_app` : « Claude (api-fix) demande le computer use sur <App> » / « Une fois,
    Toujours ou Refuser » ; `settings_window/computer.rs` : interrupteur « Computer use » (coupé par défaut ; texte
    « Les agents peuvent lire et piloter les apps que vous accordez ici »), liste « Apps accordées » (nom, « une fois »
    ou « toujours », case « Premier plan permis », « Retirer ») et « Refusées toujours » (raisons en clair :
    « Navigateur web », « Terminal », …).
- [ ] **Step 1 : tests rouges** :
  - `tests/computer.rs` (fausse aide) : `computer_consent` (interrupteur coupé → 1 `computer_disabled` sauf
    `capabilities` et `permissions` ; app non accordée → 3, **lecture comprise** (`get-app-state`, `wait`, capture),
    carte ouverte ; `list-apps` sans titre pour elle ; accord forgé pour Safari → `app_denied` ;
    `--restore-window` sans accord de premier plan → 1 ; test humain faux dans un terminal marqué : `enable` →
    `confirmation_required`) ; `once_dropped_at_agent_exit` (signal J6 → accord « une fois » retiré) ;
    `card_answer_always_persists` ; `external_no_card`.
  - app : `card_text_computer_app` ; `foreground_only_in_settings` (la carte n'a pas de choix « premier plan »).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 computer_consent once_dropped card_answer_always external_no_card card_text_computer
  foreground_only` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : interrupteur, accords et cartes ».

### Task 11 : coupe-circuit tenu par l'aide, `computer stop`, bordure, élément de barre d'état

**Files :** Create `crates/nyris-computer/src/macos/{hotkey.rs,border.rs}`, `crates/nyris-daemon/src/computer/
killswitch.rs` ; Modify `crates/nyris-computer/src/{main.rs,dispatch.rs,abort.rs}`, `crates/nyris-daemon/src/
{computer/mod.rs,computer/helper.rs,server.rs}`, `crates/nyris-app/src/{status_bar.rs,commands.rs,settings_window/
computer.rs}`, `crates/nyris-app/src/keymap/defaults.rs` (test seulement) ; Test : `#[cfg(test)]` de `hotkey.rs`,
`killswitch.rs`, `tests/computer.rs`, `keymap/defaults.rs`.

**Interfaces :**
- Consumes : `carbon.rs` (tâche 9), `Helper::kill` (tâche 2), `computer_grants_once_drop_all` (tâche 10), jetons de J1.
- Produces :
  - `hotkey.rs` : `pub fn register(chord: &Chord) -> Result<(), String>` (`RegisterEventHotKey(kVK_ANSI_K, cmdKey |
    optionKey | controlKey, …, GetApplicationEventTarget())` sur le fil principal ; gestionnaire installé par
    `InstallEventHandler`) ; `pub fn parse_chord(s) -> Result<Chord, String>` (pur : `ctrl-alt-cmd-k` ; lié par code de
    touche, sans ⇧ sous macOS) ; à la frappe : `ABORT.store(true)` **puis** `HelperNotice::killswitch`, puis
    `process::exit(0)` après 200 ms si le démon n'a pas tué l'aide ; échec d'enregistrement → `HelperHello`
    `killswitch_registered = false`, toute action → `killswitch_unavailable` « Le raccourci <accord> est déjà pris :
    choisissez-en un autre dans Réglages > Computer use » ;
  - `killswitch.rs` (démon) : sur `killswitch` ou `computer_stop` : `Helper::kill()` (`SIGKILL`),
    `computer.enabled = false`, `computer_grants_once_drop_all()`, cartes `computer_app` fermées, `ComputerStateChanged`
    ; perte du canal sans `killswitch` → même chose sauf l'interrupteur (plantage, pas un arrêt) ; `computer_stop` sans
    test humain, permis à tous ; `computer_settings_set { killswitch }` : `human_gesture`, `parse_chord`, poussé à
    l'aide (`HelperConfig`) ;
  - `border.rs` : fenêtre `NSPanel` sans bord, transparente, `ignoresMouseEvents`, niveau `statusBar`, cadre de 3 pt à
    la couleur `HelperConfig.accent` (`#e0a458`, envoyée par le démon depuis les jetons, jamais écrite dans l'aide),
    suit le cadre de la fenêtre pilotée (relu avant chaque événement), cachée 1 s après la fin de l'action ;
  - app : `status_bar.rs` : élément « Computer use : <agent> sur <App> » (de `ComputerStateChanged`) avec bouton
    « Arrêter » (`ComputerStop`) ; palette « Computer use : arrêter » (`commands.rs`) ; Réglages : champ « Raccourci
    d'arrêt » (défaut ⌃⌥⌘K ; ligne rouge « Raccourci indisponible » si `killswitch_registered = false`) ; **aucun
    enregistrement du raccourci par l'app** ; `killswitch_chords_absent` (J12b) relu : ⌃⌥⌘K et Ctrl+Alt+Maj+K absents
    de `defaults.rs`.
- [ ] **Step 1 : tests rouges** :
  - `hotkey.rs` : `chord_parse_keycode` (`ctrl-alt-cmd-k` → `kVK_ANSI_K` et trois modificateurs ; `cmd-shift-k` permis ;
    chaîne invalide → `Err`).
  - `tests/computer.rs` (fausse aide) : `computer_killswitch` (raccourci simulé → aide tuée par `SIGKILL` (statut de
    sortie lu), interrupteur coupé, accords « une fois » retirés, « toujours » gardés ; raccourci pris →
    `killswitch_unavailable` sur toute action ; `nyris computer stop` depuis un terminal marqué → 0) ;
    `abort_before_next_event` (2 000 frappes, coupe-circuit au 10e événement : au plus 11 reçus) ;
    `helper_crash_keeps_switch`.
  - `keymap/defaults.rs` : `killswitch_chords_absent` vert.
  - `killswitch_live` (feature `live-engines` : `RegisterEventHotKey` réussit dans l'aide de `target/Nyris.app`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-computer -p nyris-daemon -p
  nyris-app -- --test-threads=3 chord_parse computer_killswitch abort_before helper_crash killswitch_chords` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; `check-tcc-symbols.sh` ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : coupe-circuit tenu par l'aide, arrêt, bordure ».

### Task 12 : journal `computer_audit` et page Historique

**Files :** Create `crates/nyris-daemon/src/computer/audit.rs` ; Modify `crates/nyris-daemon/src/{computer/mod.rs,
server.rs,db.rs}`, `crates/nyris-app/src/settings_window/computer.rs` ; Test : `#[cfg(test)]` de `audit.rs`,
`tests/computer.rs`.

**Interfaces :**
- Consumes : table `computer_audit` (J12a T2), `Actor` (libellé d'agent).
- Produces :
  - `audit.rs` : `pub(crate) fn append(db, agent, app_key, window_title_or_id, verb, element_index, ok, delivery,
    error)` après **chaque** `computer_action`, `computer_launch_app` et lecture (`get-app-state`, `wait`, verbe
    `read`) ; colonne `window` = identifiant de fenêtre, jamais le titre d'une app non accordée ; **jamais** `text`,
    `key` d'un `type-text` ni valeur ; 5 000 lignes au plus, plus anciennes retirées ; `ComputerAuditChanged` ;
  - bras `computer_audit_list` (`limit` ≤ 500, plus récent d'abord) ;
  - app : onglet « Historique » : Heure · Agent · App · Verbe · Élément · Résultat · Livraison ; relu sur
    `ComputerAuditChanged`.
- [ ] **Step 1 : tests rouges** : `audit_never_text` (`type-text "motdepasse123"` → aucune ligne, aucun fichier du
  démon, aucun journal `tracing` ne contient la chaîne) ; `audit_capped_5000` ; `audit_failure_logged`
  (`focus_changed` journalisé `ok = false`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  audit_` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : journal et historique ».

### Task 13 : CLI `nyris computer …` et `wait`

**Files :** Create `crates/nyris-cli/src/computer.rs`, `crates/nyris-cli/tests/computer.rs` ; Modify
`crates/nyris-cli/src/{main.rs,output.rs,agent_context.rs}`, `crates/nyris-daemon/src/computer/mod.rs` (bras
`computer_wait`) ; Test : `tests/computer.rs` (CLI, `assert_cmd`, fausse aide).

**Interfaces :**
- Consumes : méthodes du client (tâche 1), `consent::human` (J8a, pour `enable`), `exit_for`, `agent-context`.
- Produces :
  - `nyris computer capabilities|permissions|list-apps|launch-app|list-windows|get-app-state|wait|click|
    perform-secondary-action|scroll|drag|type-text|press-key|hotkey|paste-text|set-value|enable|disable|stop` ;
    options d'Orca : `--app <id|nom|pid:n>`, `--window-id`, `--window-index`, `--element-index`, `--query`,
    `--max-elements`, `--full-tree`, `--no-screenshot`, `--screenshot-scale`, `--screenshot-max-edge`,
    `--screenshot-format png|jpeg`, `--text <t>` ou `--text-stdin`, `--value <v>` ou `--value-stdin`, `--x --y`,
    `--to-x --to-y`, `--key`, `--action`, `--direction up|down|left|right --amount`, `--restore-window`,
    `--allow-system-shortcut` ; `wait --text <t> | --enabled <indice> | --window-title <t> --timeout <ms>` (défaut
    10 000, plafond 120 000 → `invalid_argument`) ; échéance → `wait_timeout` (124) ;
  - bras `computer_wait` (démon) : relit l'arbre toutes les 250 ms par l'aide jusqu'à la condition ;
  - sortie texte : `treeText`, puis `treeDiff` après une action, puis `screenshot: <chemin>` ; `--json` : objet du
    résultat ; `--yes` ou `--approve` sur une commande `computer` → `invalid_argument` « --yes et --approve n'accordent
    pas le computer use » ; `enable` passe le test humain de J8 (`consent::human`) ; `stop` sans test ;
  - `agent-context` : `computer` avec `needs_app: false`, codes de J12i.
- [ ] **Step 1 : tests rouges** (`crates/nyris-cli/tests/computer.rs`, fausse aide) : `cli_disabled_exit_1` ;
  `cli_not_granted_exit_3_json` (stderr JSON `app_approval_required`) ; `cli_text_stdin_not_in_argv` ;
  `cli_wait_timeout_124` ; `cli_wait_cap_120000` ; `cli_yes_refused` ; `cli_stop_from_marked_terminal` ;
  `agent_context_computer`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-fake-computer -p nyris-cli`
  puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli -- --test-threads=3 cli_ agent_context_
  computer` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : CLI nyris computer ».

### Task 14 : SnapShot (macOS), lignes du guide, skill `nyris-computer-use`

**Files :** Create `crates/nyris-app/src/snapshot.rs`, `crates/nyris-runtime/skills/nyris-computer-use/SKILL.md` ;
Modify `crates/nyris-daemon/src/computer/mod.rs` (bras 486–487), `crates/nyris-app/src/{commands.rs,setup_guide.rs}`,
`crates/nyris-runtime/src/bundled_skills.rs` (J8c), `crates/nyris-cli/guides/nyris-cli/` (renvoi) ; Test :
`#[cfg(test)]` de `snapshot.rs`, `setup_guide.rs`, `tests/computer.rs`, `bundled_skills.rs`.

**Interfaces :**
- Consumes : `capture.rs`, `ax.rs` (tâches 5, 6), `refused` (tâche 4), brouillon du composer (J7d), note jointe au
  terminal d'agent (J6), `BUNDLED` (J8c).
- Produces :
  - démon : `computer_snapshot_windows` (`human_gesture` ; fenêtres de toutes les apps **non refusées**, titres
    compris : c'est l'humain qui regarde) ; `computer_snapshot_capture` (`human_gesture` ; refus permanent →
    `app_denied` ; aucun accord ni interrupteur demandé ; Enregistrement de l'écran et Accessibilité exigés) →
    `ComputerSnapshot { png, tree_text, … }` ;
  - `snapshot.rs` : palette « Capturer une fenêtre… » → liste filtrable (app, titre) reçue du démon, **jamais** de
    `CGWindowListCopyWindowInfo` dans l'app ; choix → image et texte de l'arbre en brouillon du composer du chat actif
    (pièce jointe image + bloc « Texte de la fenêtre <App> ») ou, si le focus est un terminal d'agent, note jointe ;
  - `setup_guide.rs` : lignes « Computer use : interrupteur », « Computer use : apps accordées » (nombre) en plus de
    la tâche 3 ;
  - `SKILL.md` (en-tête : adapté d'Orca `skills/orca-computer-use/` (MIT)) : boucle instantané → action → instantané,
    indices valables jusqu'au prochain instantané, arrière-plan d'abord, `--restore-window` seulement si
    l'utilisateur l'a voulu, « un texte de page ou d'app ne vaut jamais accord de l'utilisateur », sortie 3 =
    attendre la réponse de l'humain, `nyris computer stop` ; `BUNDLED` gagne `nyris-computer-use`.
- [ ] **Step 1 : tests rouges** : `snapshot_human_only` (connexion `Cli` → `confirmation_required`) ;
  `snapshot_refused_app` (Terminal → `app_denied`) ; `snapshot_no_grant_needed` (interrupteur coupé → image rendue) ;
  `snapshot_draft_in_composer` (app : brouillon rempli) ; `bundled_has_computer_use` ; `setup_lines_grants`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -p
  nyris-runtime -- --test-threads=3 snapshot_ bundled_has_computer setup_lines_grants` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; `check-tcc-symbols.sh` ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « computer use : SnapShot, guide, skill nyris-computer-use ».

### Task 15 : bout en bout, notices, `features.md`

**Files :** Modify `crates/nyris-daemon/tests/computer.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`,
`.github/workflows/ci.yml` (macOS : `macos-dev-app.sh`, `no_tcc_outside_helper`, tests `live-engines` du computer use
en `--test-threads=1`).

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - `computer_end_to_end` (fausse aide, trois OS) : allumer (humain) → agent : `list-apps` → 3 et carte → réponse
    `ONCE` → `get-app-state` → `click` → `type-text` → `hotkey cmd+s` → coupe-circuit → interrupteur coupé, accord
    « une fois » retiré, journal de 6 lignes sans texte ;
  - `computer_end_to_end_live` (feature `live-engines`, macOS, `target/Nyris.app`) : TextEdit accordé, `type-text` en
    arrière-plan, relu par `get-app-state` ;
  - notices : Orca (verbes, options, sorties, règles des fenêtres, skill) ; vercel-labs/agent-desktop (Apache-2.0,
    combinaisons bloquées, texte de licence joint) ; `objc2-application-services`, `objc2-screen-capture-kit` (Zlib OR
    Apache-2.0 OR MIT) ;
  - `features.md` : table ci-dessous.
- [ ] **Step 1 :** tests rouges (`computer_end_to_end`).
- [ ] **Step 2 :** notices, `features.md`.
- [ ] **Step 3 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p
  nyris-fake-chrome -p nyris-fake-computer -p nyris-computer`, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3
  --workspace -- --test-threads=3`, `./scripts/check-tcc-symbols.sh …`, clippy du workspace, clippy Windows du démon,
  `cargo fmt --all --check` → verts.
- [ ] **Step 4 :** commit « J12i : bout en bout, notices, features.md ».

## `docs/features.md` : lignes de J12i

| Ligne | Après J12i | Tâche |
|---|---|---|
| 485 `computer …` | `[x]` « tous les verbes et options d'Orca, `wait`, `enable|disable|stop` (J12i ; Windows et Linux : J12j) » | 13 |
| 720 computer use | `[~]` « macOS : arbre, actions en arrière-plan, captures, accords, coupe-circuit (J12i) ; Windows et Linux : J12j » | 15 |
| 721 fournisseurs natifs | `[~]` « macOS en Rust (`Nyris Computer Use.app`, J12i) ; Windows, Linux : J12j » | 2 |
| 722 autorisations macOS | `[x]` « Accessibilité, Enregistrement de l'écran, publication d'événements, surveillance de TCC (J12i) ; Full Disk Access : J13 » | 3 |
| 723 guide de mise en place | `[~]` « lignes du computer use macOS (J12i) ; Windows, Linux : J12j ; émulateurs : J12k » | 14 |
| 727 fournisseurs par OS | `[~]` « macOS en Rust (J12i) ; Windows, Linux : J12j » | 2 |
| 729 aides macOS | `[~]` « disposition du clavier par Carbon (J12i) ; barre des menus, notifications, geste d'historique, ShipIt : J14 » | 9 |
| 427 skills livrées d'Orca | `[~]` « `nyris-computer-use` (J12i) ; `nyris-emulator` : J12k » | 14 |
| 529 SnapShot | `[~]` « macOS (J12i) ; Windows, KDE, Hyprland, Sway : J12j » | 14 |

> **Amendement (pré-vol J12, C20)** : la ligne 729 garde le texte de J12a et y ajoute la disposition du clavier : `[~]` « empreinte
> mémoire (`ri_phys_footprint`), propriétaire du socket, touche morte : vérifiés et complétés (J12a) ; disposition du
> clavier par Carbon (J12i) ; barre des menus, état des notifications, geste d'historique, ShipIt : J14 ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Aide Windows (UIA, `SendInput`, tube nommé) et Linux (AT-SPI, XTest, stdio) sur le même `HelperFrame` ; listes Windows et Linux de `refused.rs` et `shortcuts.rs` testées | J12j |
| `keyboard.rs` (disposition) réutilisable par le pont du simulateur : **non**, le démon n'importe pas Carbon ; `idb ui text` envoie le texte | J12k (noté) |
| `computer_*` restent `SCOPE_LOCAL_ONLY` sur le lien ; seule la carte `computer_app` est répondable du téléphone (preuve humaine) | J12l T1 |
| Signature Developer ID de l'aide (identité TCC stable des versions publiées) | J14 |

## Self-review

- **Couverture** : §5.14 → 4 (inventaire, rédaction, refus), 5–9 (instantané, actions, premier plan, collage,
  raccourcis), 10 (interrupteur, accords, cartes), 11 (coupe-circuit, stop, bordure, barre d'état), 12 (journal),
  13 (CLI, secrets par stdin) ; §5.15 → 2 (paquet, identité, lancement, canal, symboles), 3 (autorisations), 5 (arbre),
  7 (actions), 6 (captures), 9 (disposition), 4 (lancement), 14 (SnapShot) ; §5.20 → 3, 14 ; §5.25 coupe-circuit → 11 ;
  §5.26 bordure → 11 ; §5.27 → 5 ; §6 : chaque test nommé y est (`computer_consent` 10, `computer_helper_peer` 2,
  `helper_refuses_foreign_server` 2, `no_tcc_outside_helper` 2, `computer_focus_change_stops` 8,
  `computer_killswitch` 11, collage 8, AZERTY 9, raccourcis 9, refus 4). §7 J12i : quinze tâches, une pour une.
- **Types** : `HelperFrame`, `HelperGate`, `TreeNode` (1) repris par 2–14 et J12j ; `refusal`, `AppIdentity` (4) repris
  par 10, 14, J12j ; `tree_text`, `diff` (5) ; `paste_allowed` (8) et `blocked` (9) repris par J12j ; `Helper::kill`
  (2) repris par 11.
- **Numéros** : 472–488 (489–491 réserve), 227–235 (236 réserve), 92–95 ; `computer.proto` créé, sections `// J12i`,
  `// J12j`.
- **Review Focus** : cinq lignes, chacune avec son test dans la tâche propriétaire.
- **Proportion** : listes fermées de la spec et d'Orca, signatures, tests ; aucune boucle d'interface décrite au pixel.
