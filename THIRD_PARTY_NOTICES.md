# Mentions tierces

Nyris est publié sous licence MIT (voir `LICENSE`). Ce fichier liste le code tiers
repris tel quel dans ce dépôt, avec sa licence d'origine. Les dépendances Cargo
ne sont pas recopiées ici : elles se résolvent par `Cargo.lock`.

## Licences des dépendances

Seules des licences permissives sont acceptées : MIT, Apache-2.0, BSD, 0BSD, ISC,
Zlib, Unicode-3.0, BSL-1.0 (`xxhash-rust`, tirée par `notify`, texte dans
`LICENSES/BSL-1.0.txt`) et CC0-1.0 (`tiny-keccak`, `notify`). Le MPL-2.0 est
toléré pour des crates non modifiées (`option-ext`, `dwrote`, `cbindgen`, par
exemple). Aucune dépendance GPL, LGPL ou AGPL. `yaml-rust2` 0.13.2, lecteur de
`nyris.yaml`/`orca.yaml` du démon (J3c), est sous MIT ou Apache-2.0 au choix.
`objc2` 0.6.5, liaison au runtime Objective-C de l'app sous macOS (J4d), est sous MIT.
Coloration du diff (J5b) : les features `tree-sitter*` de `gpui-kit` tirent `tree-sitter` 0.27.2,
`tree-sitter-language` 0.1.9 et les grammaires `tree-sitter-bash` 0.23.3, `tree-sitter-css` 0.23.2,
`tree-sitter-go` 0.23.4, `tree-sitter-html` 0.23.2, `tree-sitter-javascript` 0.23.1, `tree-sitter-json`
0.24.8, `tree-sitter-md` 0.5.4, `tree-sitter-python` 0.23.6, `tree-sitter-rust` 0.24.2,
`tree-sitter-toml-ng` 0.7.0, `tree-sitter-typescript` 0.23.2 et `tree-sitter-yaml` 0.7.2, toutes sous MIT,
plus `streaming-iterator` 0.1.9 (MIT ou Apache-2.0).

## `alacritty_terminal` et `vte` (vendus et modifiés)

- Dossier : `third_party/alacritty_terminal/`, copie de la crate `alacritty_terminal` 0.26.0 publiée sur
  crates.io (dépôt <https://github.com/alacritty/alacritty>, commit
  `94e7c8874e526b1e67b349d9ba30ddf81669119e`), branchée par `[patch.crates-io]`
- Copyright Christian Duerr, Joe Wilm et les contributeurs d'Alacritty
- Licence : Apache-2.0, texte complet dans `third_party/alacritty_terminal/LICENSE-APACHE` et
  `LICENSES/Apache-2.0.txt`
- Modifications : accesseurs publics (`src/term/mod.rs`), bornes de la pile et de la taille des titres,
  invariant `occ` rétabli dans `Row::grow`, compteur d'historique (`src/grid/mod.rs`), pile des modes du
  clavier kitty (bogue amont corrigé, accesseurs) ; chaque ligne est marquée `nyris-patch` et listée dans
  `third_party/alacritty_terminal/PATCHES.md`, qui fait foi. Dossier `tests/` retiré.
- `vte` 0.15.0 (analyseur de séquences, dépendance d'`alacritty_terminal`), vendu et modifié :
  dossier `third_party/vte/`, copie de la crate publiée (dépôt <https://github.com/alacritty/vte>,
  commit `3b3da71c34cc1256c7e20981cf03f8eb95e08ffc`), branchée par `[patch.crates-io]`. Copyright Joe
  Wilm, Christian Duerr et les contributeurs. Licence : MIT ou Apache-2.0 au choix, textes dans
  `third_party/vte/LICENSE-MIT` et `third_party/vte/LICENSE-APACHE`. Modifications : accesseurs de
  l'état sûr de l'analyseur (`is_ground`), OSC borné à 160 Kio avec `std`, chaque ligne marquée `nyris-patch` et
  listée dans `third_party/vte/PATCHES.md`, qui fait foi ; dossiers `tests/`, `doc/` et `.builds/` retirés.
- Valeur seulement, sans code copié : séparateurs de mots par défaut d'Alacritty
  (`selection.semantic_escape_chars`), dans `WORD_SEPARATORS` de
  `crates/nyris-app/src/terminal/selection.rs`.

## `gpui_tokio` (Zed Industries)

- Fichier : `crates/nyris-app/src/gpui_tokio.rs`
- Origine : `crates/gpui_tokio/src/gpui_tokio.rs` du dépôt
  <https://github.com/zed-industries/zed>, commit
  `d544470d1d3770f0024651dbf121525564a2657c`
- Copyright 2022 - 2025 Zed Industries, Inc.
- Licence : Apache-2.0, texte complet dans `LICENSES/Apache-2.0.txt`
- Modifications : en-tête de licence et `#![allow(dead_code)]` ajoutés ; code inchangé.

## gpui (Zed Industries)

- Valeurs reprises dans un test : entrées de la disposition `com.apple.keylayout.French` (crochets,
  accolades, chiffres) de la table d'équivalents de touches de `gpui_platform_macos` 0.3.0 (crates.io),
  `src/keyboard.rs:551-588`, et la règle de son `map_key_equivalent`, reproduites dans le test
  `FrenchMapper` de `crates/nyris-app/src/keymap/mod.rs` (`french_keystrokes_replay`). J4b y rejoue aussi
  ⌘⌥[ ⌘⌥] (touches ^ et $), sur les mêmes entrées de la table.
- Copyright 2022 - 2025 Zed Industries, Inc.
- Licence : Apache-2.0, texte complet dans `LICENSES/Apache-2.0.txt`

## gpui-base (gpui-kit)

- Valeurs reprises : seuils de `split_placement_at` (35 % et 65 % de la largeur, puis de la hauteur), de
  `gpui-base` 1.0.0 (crates.io), `src/dock/drag.rs:269`, réécrits dans `drop_zone` de
  `crates/nyris-app/src/tab_drag.rs` (gpui-base ne les exporte pas) ; valeurs seulement.
- Origine : <https://github.com/longbridge/gpui-kit> ; la crate publiée ne porte ni auteurs ni ligne de copyright.
- Licence : Apache-2.0, texte complet dans `LICENSES/Apache-2.0.txt`

## Orca (`orca-terminal-host`, Lovecast Inc.)

- Fichiers repris, depuis le dépôt Orca, commit `aa011193` :
  - `crates/nyris-pty-host/src/unix_pty.rs`, depuis `native/orca-terminal-host/src/unix_pty.rs` ;
  - `crates/nyris-pty-host/src/windows_conpty.rs`, depuis
    `native/orca-terminal-host/src/windows_conpty.rs`.
- Copyright (c) 2026 Lovecast Inc.
- Licence : MIT, texte complet dans `LICENSES/Orca-MIT.txt`
- Modifications de `unix_pty.rs` : commentaires traduits, inspection des processus, tube de
  réveil et nom de terminal explicite retirés, `UnixPtyChild::try_wait` ajouté, blocs `unsafe`
  explicites dans les `unsafe fn` (édition 2024).
- Modifications de `windows_conpty.rs` : partie de base en J2a (création, E/S, redimensionnement,
  sortie) ; job objects, détection msys / cygwin et lancement des `.cmd`/`.bat` repris en J2c2 (voir
  plus bas) ; `conpty.dll` embarquée et repli retirés (déplacés en J14) ; résolution de l'exécutable durcie (jamais le
  dossier courant ni une entrée relative de `PATH`, chemin absolu en `lpApplicationName`) ; `windows-sys` et
  `OwnedHandle` de std au lieu de déclarations FFI à la main ; commentaires traduits.
- Idées seulement, sans code copié : `native/orca-terminal-host/src/pty_session.rs` (écritures
  bornées à 16 MiB sur un thread dédié, lecture suspendue sous contre-pression), dans
  `crates/nyris-pty-host/src/session.rs`.
- `crates/nyris-pty-host/src/process_inspect.rs`, depuis `native/orca-terminal-host/src/process_inspect.rs` :
  `foreground_pgrp` gardé ; noms de processus, enfants, identité de démarrage et job objects Windows
  retirés de ce fichier (identité de démarrage et job Windows repris ailleurs en J2c2, voir plus bas) ; `process_cwd`
  ajouté (`proc_pidinfo(PROC_PIDVNODEPATHINFO)` sous macOS, `/proc/<pid>/cwd` sous Linux, d'après
  `src/main/providers/working-directory/process-cwd.ts`).
- Scripts d'intégration au shell, sous `crates/nyris-daemon/shell-integration/`, d'après
  `src/main/pty/shell-startup/` et `src/main/providers/local-pty/` d'Orca (même commit) :
  - `zsh/.zshenv`, `zsh/.zprofile`, `zsh/.zshrc` : `ZDOTDIR` chaîné et repères OSC 133, d'après
    `zsh-startup-wrapper-builder.ts` et `shell-templates.ts` ; rapport OSC 7 (encodage du chemin)
    repris de `shell-cwd-report.ts`. Les fichiers de l'utilisateur sont chargés depuis chacun des
    nôtres au lieu d'un `precmd` différé ;
  - `bash/rcfile.bash` : `--rcfile` qui rejoue les fichiers de connexion, d'après
    `local-pty-shell-ready-bash-rcfile.ts` ; rapport OSC 7 repris de `shell-cwd-report.ts`. Retirés :
    garde des `exec`, composition du piège DEBUG de l'utilisateur, commande de démarrage, WSL ;
  - `fish/nyris.fish` : snippet `vendor_conf.d` qui rend `XDG_DATA_DIRS`, repris de
    `fish-xdg-data-dirs-handoff.ts` et `fish-cwd-report.ts`, avec les repères OSC 133 ajoutés.
  - `pwsh/nyris.ps1` est écrit pour Nyris (sans code d'Orca).
  - Fonction `codex` en fin de `zsh/.zshrc`, `bash/rcfile.bash` et `fish/nyris.fish` : voir « Agents (J6b) »
    plus bas.
- Palettes du terminal, dans `crates/nyris-app/src/terminal/theme.rs` : valeurs « One Dark » de
  `src/shared/terminal-themes/popular-dark-core.ts` et « Builtin Tango Light » de
  `src/shared/terminal-themes/defaults.ts` (même commit), recopiées à l'octet près ; seuils de
  contraste minimal automatique (3 sur fond sombre, 4,5 sur fond clair) d'après
  `terminal-contrast-correction.ts`.
- Valeurs de touches, dans `crates/nyris-app/src/terminal/keys.rs` : sous macOS, Option-Gauche /
  Option-Droite → `\eb` / `\ef` et ⌘-Gauche / ⌘-Droite → `\x01` / `\x05`, d'après
  `terminal-shortcut-policy.ts` et `terminal-command-arrow.ts` de
  `src/renderer/src/components/terminal-pane/input/keyboard/` (même commit) ; Maj-Entrée → `\e\r`, d'après
  `encodeTerminalShiftEnter` de `src/shared/terminal/protocol/input-modes/terminal-modified-enter-encoding.ts`
  (même commit, cas sans protocole clavier kitty) ; valeurs seulement, code écrit pour Nyris.
- Protocole clavier kitty, dans `crates/nyris-app/src/terminal/keys.rs` : forme `CSI code ; mods [: type]
  [; texte] u` (`;1:type` sans modificateur, champ de modificateurs vide devant un texte associé, texte
  associé sans caractères de contrôle ni pour Ctrl ou un relâchement) d'après `encodeTerminalKittyCsiU` de
  `src/renderer/src/components/terminal-pane/input/keyboard/terminal-kitty-csi-u-encoding.ts`, Maj-Entrée
  `\e[13;2u` d'après `TERMINAL_KITTY_SHIFT_ENTER_INPUT` de `terminal-modified-enter-encoding.ts` (même
  commit) ; codes des touches de fonction d'après la spécification du protocole
  (https://sw.kovidgoyal.net/kitty/keyboard-protocol/) ; code écrit pour Nyris.
- Sensibilités de la molette, dans `crates/nyris-app/src/terminal/view.rs` : 1,15 ligne par cran, 5
  avec Alt, 1 quand le programme reçoit la molette, d'après `terminalScrollSensitivity`,
  `terminalFastScrollSensitivity` et `terminalTuiScrollSensitivity` de
  `src/shared/settings/default-global-settings.ts` (même commit) ; valeurs seulement.
- Opacité 0,9 du panneau de terminal inactif, dans `crates/nyris-app/src/tab_area.rs` (`INACTIVE_OPACITY`) :
  valeur de `src/shared/terminal/appearance/terminal-pane-opacity.ts`, ligne 1 (même commit ; Copyright (c)
  2026 Lovecast Inc., MIT) ; transition de 140 ms (`FADE`, J4b), valeur de `terminalPaneOpacityTransitionMs`
  dans `src/shared/settings/default-global-settings.ts:114` ; valeurs seulement.
- Recherche dans le terminal, dans `crates/nyris-app/src/terminal/search.rs` : couleurs des
  correspondances (fond `#5c4a00`, active fond `#c4580e` et bord `#ffcf6b`) d'après
  `terminal-search-options.ts` ; état « 3/17 », « Aucun résultat », « 1000+ », bascules « Aa » et
  « .* » d'après `TerminalSearch.tsx` ; raccourci ⌘F / Ctrl+Maj+F d'après `definitions-core-3.ts`
  (même commit) ; valeurs et libellés seulement, code écrit pour Nyris.
- Liens du terminal, dans `crates/nyris-app/src/terminal/hyperlink.rs` et `view.rs` : bornes des URL
  détectées (schémas `http`, `https`, `file`, caractères exclus, ponctuation de fin coupée,
  parenthèses gardées après `/`, `?` ou `#` si équilibrées) d'après `src/shared/text/prose-url-boundary.ts`,
  longueur de 2048 octets au plus d'après `src/shared/terminal/links/terminal-http-link-limits.ts`, gestes
  (⌘/Ctrl-clic ouvre, clic simple montre les actions, clic milieu ouvre) d'après
  `links/gestures/terminal-link-click-behavior.ts` (même commit) ; règles et valeurs seulement, code écrit
  pour Nyris.
- Presse-papiers OSC 52, dans `crates/nyris-term/src/emulator.rs` (`OSC52_MAX`) : écriture de 96 Kio de
  texte au plus (128 Kio de base64), d'après `src/shared/terminal/clipboard/osc52-clipboard.ts` ;
  réglage `terminal.allow_osc52` vrai par défaut, d'après `src/shared/settings/default-global-settings.ts`
  (même commit) ; valeurs seulement, code écrit pour Nyris.
- Menu du terminal, dans `crates/nyris-app/src/terminal/context_menu.rs` : entrées et libellés (Copier,
  Coller, Tout sélectionner, Scinder à droite, Scinder vers le bas, Effacer, Réinitialiser) d'après
  `context-menu/TerminalContextMenu.tsx` ; réglages `terminal.copy_on_select` (faux) et
  `terminal.right_click_paste` (vrai sous Windows seulement), d'après
  `src/shared/settings/default-global-settings.ts` (même commit) ; valeurs et libellés seulement, code
  écrit pour Nyris.
- Chemins collés (fichiers déposés, image collée), dans `crates/nyris-app/src/terminal/clipboard.rs`
  (`quote_paths`) : mot de `A-Za-z0-9_./@:-` laissé nu (plus `\` sous Windows), sinon apostrophes
  avec `'` → `'\''`, ou guillemets doubles sous Windows, d'après
  `src/shared/shell/launch/shell-path-quoting.ts` et `shell-argument-quoting.ts` (même commit) ; règles
  seulement, code écrit pour Nyris. Nyris ignore en plus les chemins qu'aucune citation ne protège
  dans tous les shells (`\` sous Unix ; `$`, `` ` ``, `%`, `!`, `^`, `"` et guillemets typographiques
  sous Windows). Fichiers copiés dans le Finder / l'Explorateur collés comme un dépôt, d'après le genre
  `file-paths` de `src/renderer/src/components/terminal-pane/clipboard/terminal-clipboard-paste.ts`
  (même commit) ; comportement seulement.
- Collage primaire au clic milieu, dans `crates/nyris-app/src/terminal/view.rs` : sous Linux seulement,
  sélection relâchée écrite dans la sélection primaire et collée au clic milieu hors d'un lien, d'après
  `src/renderer/src/lib/clipboard/primary-selection/primary-selection.ts` et
  `src/renderer/src/components/terminal-pane/input/selection/use-terminal-primary-selection-actions.ts`
  (même commit) ; comportement seulement, code écrit pour Nyris.
- Confirmation avant de fermer un terminal occupé, dans `crates/nyris-app/src/terminal/close_guard.rs` :
  sonde attendue 4 s au plus, puis confirmation (`RUNNING_CLOSE_PROBE_TIMEOUT_MS` de
  `src/renderer/src/components/terminal/tab-lifecycle/terminal-close-ptys.ts`), dialogue avec case
  « Ne plus demander » d'après `terminal-pane/layout/close/RunningTerminalCloseDialogSurface.tsx`,
  réglage `terminal.confirm_close_running` vrai par défaut (inverse de
  `skipCloseTerminalWithRunningProcessConfirm`, `src/shared/settings/default-global-settings.ts`
  l. 234) (même commit) ; valeurs et comportement seulement, code écrit pour Nyris.
- Titres de panneau, focus qui suit la souris et sonnerie visuelle, dans
  `crates/nyris-app/src/terminal/header.rs` et `crates/nyris-runtime/src/layout.rs` : renommage (titre
  vide, ou titre affiché proposé validé tel quel → titre retiré ; champ prérempli du titre choisi, sinon
  du titre affiché) d'après `terminal-pane/titles/use-pane-title-rename-actions.ts` et
  `use-terminal-pane-title-state.ts` ; commandes « Renommer le panneau… » et « Effacer le titre du
  panneau » sans raccourci d'après `definitions-core-4.ts` et `context-menu/TerminalContextMenu.tsx` ;
  flash du bord de 1,5 s d'après `input/focus/focused-pane-rim-flash.ts` ; conditions du focus au
  survol (bouton tenu, fenêtre inactive) d'après
  `src/renderer/src/lib/pane-manager/pane-focus/focus-follows-mouse.ts` ; réglage `terminal.focus_follows_mouse`
  faux par défaut d'après `src/shared/settings/default-global-settings.ts` l. 131 (même commit) ; valeurs et règles seulement, code écrit pour Nyris.
- Commandes rapides, dans `crates/nyris-app/src/terminal/quick_commands.rs` et `context_menu.rs` :
  libellé de 80 et commande de 4000 caractères au plus (l. 11–14), liste vide par défaut (l. 17),
  `append_enter` vrai s'il manque, lignes coupées, vides retirées et jointes par `"; "` (l. 238–252),
  Entrée `\r` finale (l. 230) d'après `src/shared/terminal/quick-commands/terminal-quick-commands.ts` ;
  section du menu du terminal et entrée de liste vide d'après
  `src/renderer/src/components/terminal-pane/quick-commands/TerminalQuickCommandsSubmenu.tsx` (même
  commit) ; valeurs et règles seulement, code écrit pour Nyris.
- Plafond de terminaux du démon, dans `crates/nyris-daemon/src/terminals/shell.rs` (`terminal_limit`) :
  valeurs et règle d'Orca, `src/main/daemon/admission/host-terminal-policy.ts` (moitié de la limite de PTY du
  système, 4096 au plus), `system-pty-limit.ts` (`sysctl -n kern.tty.ptmx_max` sous macOS,
  `/proc/sys/kernel/pty/max` sous Linux) et `host-terminal-ledger.ts` (256 par défaut) (même commit) ; valeurs
  et règle seulement.
- Arbre de processus, dans `crates/nyris-pty-host/src/process_tree.rs` (J2c2, tâche 2) : identité de
  démarrage d'un processus d'après `process_start_identity` de `native/orca-terminal-host/src/process_inspect.rs`
  (`proc_pidinfo(PROC_PIDTBSDINFO)`, `pbi_start_tvsec * 1e6 + pbi_start_tvusec` sous macOS, champ 22 de
  `/proc/<pid>/stat` sous Linux) ; 2 s de grâce avant le SIGKILL des descendants (`DESCENDANT_KILL_GRACE_MS`,
  `src/main/pty/process-retirement/pty-descendant-termination.ts`) ; tâches d'arrière-plan du shell épargnées
  (`pty-shell-job-preservation.ts`) (même commit).
- pty-host, `crates/nyris-pty-host/src/windows_conpty.rs` (J2c2, tâche 3) : job object de chaque enfant
  ConPTY, créé suspendu puis repris une fois dans son job, et détection des shells msys / cygwin
  (`is_msys_or_cygwin_shell`), repris de `native/orca-terminal-host/src/windows_conpty.rs` et
  `native/orca-terminal-host/src/process_inspect.rs` (`OwnedWinJobHandle`) (même commit), relâché à la sortie
  normale du shell et à la fermeture du terminal comme chez Orca. Adapté : `KILL_ON_JOB_CLOSE` sur le job de
  chaque PTY tant que l'enfant vit (Orca le pose sur un job de tout l'hôte), job obligatoire, `windows-sys`.
- Scripts `.cmd` / `.bat` (J2c2, tâche 4) : `resolve_comspec`, `quote_cmd_batch_arg` et
  `build_windows_batch_command_line` de `native/orca-terminal-host/src/windows_conpty.rs`, repris dans
  `crates/nyris-pty-host/src/windows_conpty.rs` (`comspec`, `quote_batch_arg`, `batch_command_line`) :
  lancement par `ComSpec /d /s /v:off /c`, `"` et `%` refusés. Adapté : `ComSpec` gardé seulement s'il est
  absolu sur un lecteur, script passé par son chemin résolu. Ordre PowerShell 7 puis Windows PowerShell
  d'après `src/main/providers/shell-launch/windows/powershell-executable.ts`, dans
  `crates/nyris-daemon/src/terminals/shell.rs` (`windows_shell`) (même commit).
- Curseur hérité de ConPTY (J2c2, tâche 5) : Orca crée toujours la pseudo-console avec `dwFlags = 0`
  (`native/orca-terminal-host/src/windows_conpty.rs`, même commit) pour ne jamais attendre `ESC[6n`. Nyris
  passe `PSEUDOCONSOLE_INHERIT_CURSOR` au shell relancé sur un écran restauré (capacité
  `pty.conpty_inherit_cursor.v1`), l'émulateur du démon répondant à la requête de position.
- Palette externe suivie, dans `crates/nyris-app/src/terminal/external_palette.rs` : clés, synonymes et règles
  de refus de `parseExternalPaletteToml` (`src/shared/terminal-themes/external-palette-toml.ts`), mode déduit
  du fond (`inferTerminalThemeMode`) et couleurs utilisables (`hasUsableTerminalThemeColors`) de
  `src/shared/terminal-themes/terminal-custom-themes.ts` (l. 168-181), sources, dossiers surveillés et
  anti-rebond de 150 ms (`src/main/theme/external-palette-watcher.ts`), exemple Omarchy des tests
  (`src/shared/terminal-themes/external-palette-toml.test.ts`) (même commit).
- Import des réglages d'autres terminaux, `crates/nyris-app/src/terminal/import/` (même commit) :
  emplacements des configurations (`src/main/ghostty/discovery.ts`, `src/main/kitty/discovery.ts`,
  `src/main/warp-themes/discovery.ts`), lecture des lignes et des inclusions (`src/main/ghostty/parser.ts`,
  `src/main/kitty/parser.ts`), clés reprises et leurs valeurs (`src/main/ghostty/mapper.ts`,
  `numeric-config-values.ts`, `src/main/kitty/mapper.ts`), fusion des fichiers de Ghostty
  (`src/main/ghostty/index.ts`), dossiers et clés des thèmes de Ghostty (`theme-resolution.ts`), clés des
  thèmes Warp et budget d'analyse (`src/main/warp-themes/parser.ts`), bornes de lecture
  (`config-file-reader.ts`). Réécrit en Rust ; inclusions limitées au dossier de la configuration, lecteur
  YAML minimal sans ancres à la place de la bibliothèque `yaml`. Aperçu et application
  (`crates/nyris-app/src/terminal/import/preview.rs`) : seules les valeurs qui changent sont proposées
  (`src/main/terminal-config-import/settings-changes.ts`), découverte puis aperçu, ou fichier choisi sans
  filtre d'extension (`src/main/terminal-config-import/preview.ts`, `choose-config-file.ts`). Réécrit en
  Rust ; comparaison sur les réglages effectifs, nom de thème rendu libre au lieu d'écraser un fichier.
- Terminal flottant, dans `crates/nyris-app/src/floating.rs` : valeurs de géométrie (920 × 560 par défaut,
  minimum 420 × 280, 36 px au-dessus du bas, marge de 12 px une fois agrandi) d'après
  `src/renderer/src/components/floating-terminal/geometry/floating-terminal-panel-bounds.ts`, et raccourci
  Mod+Alt+A (`src/shared/keybindings/definitions-core-1.ts`, `floatingTerminal.toggle`) (même commit) ; valeurs
  seulement, code écrit pour Nyris.
- Projets (J3a), sous `crates/nyris-daemon/src/projects/` (même commit) :
  - doublons d'ajout (un chemin déjà déclaré rend son projet), dans `add.rs`, d'après
    `src/main/ipc/repos/local-repo-registration.ts` ; valeurs et règles seulement, code écrit pour Nyris.
  - création d'un dépôt (dossier créé, `git init` et commit vide, retrait en cas d'échec), dans `add.rs`,
    d'après `src/main/ipc/repos/repo-creation-handlers.ts`, et identité git absente au commit
    (`git_identity_missing`) d'après `src/main/runtime/repositories/repository-git-init.ts:34` ; valeurs et
    règles seulement, code écrit pour Nyris.
  - checkout principal d'un sous-module ou d'un `--separate-git-dir` rendu à sa racine (git le liste à son
    dossier git), dans `git.rs` (`worktrees`), d'après
    `src/main/git/worktrees/catalog/worktree-list-reader.ts:159-190` (`normalizeMainWorktreePath`) ; valeurs
    et règles seulement, code écrit pour Nyris.
  - couleurs automatiques (violet d'abord, puis le tour de la roue, jamais le neutre), dans `add.rs`
    (`AUTO_COLORS`), d'après `src/shared/repository/appearance/repo-badge-color.ts:1-21` ; valeurs et
    règles seulement, code écrit pour Nyris.
  - comparaison de chemins (sous Windows, `/` et minuscules ; Linux exact), dans `mod.rs` (`path_key`),
    d'après `src/shared/file-access/cross-platform-path.ts` ; Nyris ignore aussi la casse sous macOS, sans
    la normalisation NFC d'Orca ; valeurs et règles seulement, code écrit pour Nyris.
  - icônes importées (image gardée seulement en `data:` PNG ou WebP, ou en `https:`, 400 Kio au plus),
    dans `mod.rs` (`icon_ok`), d'après `src/shared/repository/appearance/repo-icon.ts`
    (`MAX_REPO_ICON_DATA_URL_LENGTH`) ; valeurs et règles seulement, code écrit pour Nyris.
  - classement des worktrees et brouillons d'agents (métadonnées fortes d'Orca, `.claude/worktrees/` et
    `.gsd-workspaces/` à la racine), dans `mod.rs` (`classify`) et `orca_import.rs`, d'après
    `src/shared/worktree/visibility/ownership.ts:227-238` et `agent-scratch-worktrees.ts:9-12` ; valeurs et
    règles seulement, code écrit pour Nyris.
  - visibilité externe (champ du dépôt, puis `worktreeVisibilityDefaults.external`, puis le booléen
    hérité), dans `orca_import.rs`, d'après `src/shared/worktree/visibility/external-worktree-visibility.ts:59-85` ;
    valeurs et règles seulement, code écrit pour Nyris.
  - format du profil et recomposition des parties (tables de `profile-state.db`, texte d'un domaine
    recomposé et son SHA-256, parties retenues seulement si `legacy_revision` suit le document), dans
    `orca_import.rs` et `crates/nyris-daemon/tests/fixtures/` (`orca_schema.sql`, `orca_profile.rs`),
    d'après `src/main/persistence/profile-state/database/profile-state-database-schema.ts`,
    `document-parts/profile-state-document-parts.ts:98-146` et
    `document-parts/profile-state-document-parts-storage.ts:85-154` ; emplacement du profil : dossier
    `userData` d'Electron pour le paquet `orca` (macOS `~/Library/Application Support/orca`, Linux
    `$XDG_CONFIG_HOME/orca` ou `~/.config/orca`, Windows `%APPDATA%\orca`), dans `orca_import.rs`
    (`default_user_data`) ; valeurs et règles seulement, code écrit pour Nyris.
  - ordre des rangs (`projectGroupOrder` s'il est fini, sinon rang du dépôt × 1000), dans `orca_import.rs`,
    d'après `src/shared/project/groups/project-groups.ts:163-183`, et ordre des entrées racine d'après
    `src/shared/sidebar-list/sections/root-project-order.ts:15-40` ; valeurs et règles seulement, code
    écrit pour Nyris.
  - activité (frappe datée au plus toutes les 10 s par espace), dans `activity.rs`, d'après
    `src/shared/sidebar-list/sorting/sort-stamps.ts` ; valeurs et règles seulement, code écrit pour Nyris.
- Barre de projets (J3b), sous `crates/nyris-app/src/sidebar/` (même commit) :
  - ordre des libellés (clé pliée, casse et accents ignorés, ordre naturel, puis points de code), dans
    `text_order.rs`, d'après `src/shared/sidebar-list/sorting/text-order.ts` ; valeurs et règles seulement,
    code écrit pour Nyris.
  - ordre de la racine (rang des projets et des groupes), dans `plan.rs`, d'après
    `src/shared/sidebar-list/sections/root-project-order.ts:15-40` ; valeurs et règles seulement, code écrit
    pour Nyris.
  - tri des espaces et rang manuel (`manualOrder`, sinon `sortOrder`), dans `plan.rs`, d'après
    `src/shared/workspace-view/workspace-row-sort.ts` et `src/shared/sidebar-list/sorting/smart-sort.ts:105-106` ;
    valeurs et règles seulement, code écrit pour Nyris.
  - scénarios et format des goldens du planificateur, dans `plan.rs` et `goldens/`, d'après
    `src/renderer/src/components/sidebar/__goldens__/sidebar-list-stamp-order/` (jeu sans horloge, fixture
    écrite pour Nyris) ; valeurs et règles seulement, code écrit pour Nyris.
  - clavier de la liste (flèches, Début, Fin, pages, Entrée, ←/→ qui replient ou vont au parent), dans
    `nav.rs` et `crates/nyris-app/src/keymap/defaults.rs`, d'après
    `src/renderer/src/components/sidebar/worktree-list/navigation/use-keyboard.ts` ; valeurs et règles
    seulement, code écrit pour Nyris.
  - 8 couleurs de projet, remappées en tons sourds lisibles sur les fonds Atelier sombre et clair, dans
    `card.rs`, d'après `src/shared/repository/appearance/repo-badge-color.ts:1-10` ; valeurs seulement, code
    écrit pour Nyris.
  - statuts par défaut (identifiants et couleurs, libellés traduits), dans `state.rs`, d'après
    `src/shared/workspace-status/workspace-status-defaults.ts` ; valeurs et règles seulement, code écrit pour
    Nyris.
  - états vides (aucun espace, tous les projets masqués, « Effacer les filtres »), dans `empty.rs`, d'après
    `src/renderer/src/components/sidebar/worktree-list/listing/EmptyState.tsx` ; valeurs et règles seulement,
    code écrit pour Nyris.
  - projets masqués (section « Projets masqués (N) », « Afficher », masquer avec « Annuler »), dans `plan.rs`,
    `view.rs` et `menu.rs`, d'après
    `src/renderer/src/components/sidebar/hidden-projects/HiddenProjectsSectionSurface.tsx` et
    `src/renderer/src/components/sidebar/hidden-projects/set-project-hidden.ts` ; valeurs et règles seulement,
    code écrit pour Nyris.
- Worktrees (J3c), sous `crates/nyris-daemon/src/projects/` (même commit) :
  - listes de créatures marines (552 noms), dans `creatures.rs`, recopiées telles quelles de
    `src/shared/worktree/naming/marine-creature-names-primary.ts` et `marine-creature-names-secondary.ts`.
  - noms des espaces (nettoyage, plafond de 64 marques, tirage par paliers, ordre et forme du préfixe de
    branche, chemin `<racine>/<dépôt>/<nom>`), dans `naming.rs`, d'après
    `src/main/ipc/worktrees/paths/worktree-name-sanitization.ts`,
    `src/shared/worktree/naming/worktree-name-suggestion.ts`, `src/main/git/repositories/git-username.ts`,
    `src/shared/git/branches/branch-prefix.ts` et `src/main/ipc/worktrees/paths/worktree-logic.ts` ; valeurs
    et règles seulement, code écrit pour Nyris.
  - fichier du dépôt (clés, limites et normalisation de `orca.yaml`, réglages locaux des scripts et leurs
    défauts, suggestion de setup d'après le gestionnaire de paquets ou Conductor), dans `config.rs`, d'après
    `src/shared/workspace-setup/orca-yaml.ts`, `orca-yaml-project-fields.ts`, `orca-yaml-file-limit.ts`,
    `orca-yaml-hook-types.ts`, `repo-hook-settings-defaults.ts`, `setup-script-import-conductor.ts` et
    `setup-script-package-manager-suggestion.ts` ; valeurs et règles seulement, code écrit pour Nyris.
  - base des nouveaux espaces (ordre de détection), dans `bases.rs`, d'après
    `src/shared/git/refs/git-default-base-ref.ts` ; valeurs et règles seulement, code écrit pour Nyris.
  - confiance des scripts (contenu approuvé d'un setup, `defaultTabs` numérotés à partir de 1, empreinte,
    confiances enregistrées et leur import depuis le profil d'Orca), dans `trust.rs` et `orca_import.rs`,
    d'après `src/shared/workspace-setup/hooks/orca-hook-setup-config.ts`,
    `src/main/workspace-hooks/created-worktree-setup-trust.ts` et
    `src/shared/workspace-setup/hooks/orca-hook-trust-entries.ts` ; valeurs et règles seulement, code
    écrit pour Nyris.
  - lanceur des scripts sous Unix (options reprises du shebang, variables `ORCA_*`), dans `runner.rs`,
    d'après `src/main/workspace-hooks/setup-runner-script-text.ts`, `worktree-runner-script.ts`,
    `src/shared/workspace-setup/setup-script-shebang.ts` et `src/main/workspace-hooks/setup-hook-env-vars.ts` ;
    valeurs et règles seulement, code écrit pour Nyris.
  - lanceur `.cmd` sous Windows, dans `cmd_runner.rs`, porté de
    `src/main/workspace-hooks/setup-runner-script-text.ts` : `call` devant chaque commande et le contrôle
    `if errorlevel 1 (exit /b) else if not errorlevel 0 exit /b` repris tel quel après chacune ; cas de
    test de `setup-runner-script-text.test.ts`.
  - étapes de création (base récupérée, branche, `git worktree add`, setup), dans `create.rs`, d'après
    `src/main/runtime/workspaces/creation/runtime-local-worktree-create.ts` et
    `src/main/git/worktrees/creation/worktree-add.ts` ; valeurs et règles seulement, code écrit pour Nyris.
  - dossiers partagés et copie de `.worktreeinclude`, dans `shared_files.rs`, d'après
    `src/main/ipc/worktrees/linked-paths/worktree-symlinks.ts` et
    `src/main/git/worktrees/content-paths/worktree-include-file.ts` ; valeurs et règles seulement, code
    écrit pour Nyris.
  - étapes de suppression (archive, liens retirés, `git worktree remove`, branche), dans `delete.rs`, d'après
    `src/main/ipc/worktrees/removal/execute-worktree-removal.ts` et
    `src/renderer/src/components/sidebar/workspace-actions/deletion/delete-worktree-flow.ts` ; valeurs et
    règles seulement, code écrit pour Nyris.
  - clonage (étapes, noms de repli, phases, dossier cible), dans `clone.rs`, d'après
    `src/main/ipc/repos/repo-clone-lifecycle.ts`, `repo-clone-progress.ts` et
    `src/main/git/repositories/cloning/clone-target-check.ts` ; valeurs et règles seulement, code écrit
    pour Nyris.
- Worktrees (J3c), dans l'app (même commit) : enchaînement de la suppression (checkout principal et dossier
  à part, vérification, confirmation passée si le réglage le dit et que rien n'est perdu), dans
  `crates/nyris-app/src/sidebar/delete.rs`, d'après
  `src/renderer/src/components/sidebar/workspace-actions/deletion/delete-worktree-flow.ts` ; valeurs et
  règles seulement, code écrit pour Nyris.
- Organisation de la barre (J3d), même commit ; valeurs et règles seulement, code écrit pour Nyris :
  - `src/main/project-groups/nested-repo-scan-rules.ts` : dossiers écartés, dossiers cachés, profondeur,
    `.gitignore` seulement, enfant de la racine gardé même ignoré, dans `crates/nyris-daemon/src/projects/scan.rs` ;
  - `src/main/project-groups/nested-repo-discovery.ts` : dépôt relevé sans y descendre, limite de 100, dans
    `crates/nyris-daemon/src/projects/scan.rs` ;
  - `src/main/project-groups/folder-scan-group-reuse.ts` : groupe de la racine repris par sa clé de chemin quelle
    que soit son origine, dans `crates/nyris-daemon/src/projects/scan.rs` ;
  - `src/shared/worktree/lineage/resolved-worktree-lineage.ts` : lien valide seulement si les instances
    correspondent, espace pris dans une boucle laissé racine, dans `crates/nyris-app/src/sidebar/lineage.rs` ;
  - `src/renderer/src/components/sidebar/worktree-list/rows/indentation.ts` : retrait de 18 px par niveau
    (`SIDEBAR_TREE_INDENT`), `lineage::INDENT` dans `crates/nyris-app/src/sidebar/lineage.rs` ;
  - `src/shared/repository/appearance/repo-monogram.ts` : monogramme (mots, mots vides, ordre des candidates,
    écritures non latines sur une lettre), dans `crates/nyris-app/src/sidebar/icon.rs` ;
  - `src/shared/repository/appearance/repo-icon.ts` : formes d'`icon_json` et plafond de 256 Kio, dans
    `crates/nyris-app/src/sidebar/icon.rs` ;
  - `src/renderer/src/components/repo/repo-icon.tsx` : noms du jeu d'icônes, dans
    `crates/nyris-app/src/sidebar/icon.rs` ;
  - `src/main/repository-icons/repo-icon-file-detection.ts` : fichiers essayés par la détection locale, 256 Kio
    lus par page (`MAX_REPO_ICON_SOURCE_BYTES`), dans `crates/nyris-app/src/sidebar/icon.rs` ;
  - `src/main/repository-icons/repo-icon-source-href.ts` : `href` d'icône lu dans une page, dans
    `crates/nyris-app/src/sidebar/icon.rs` ;
  - `src/main/repository-icons/repo-icon-href-candidates.ts` : chemins candidats d'un `href`, dans
    `crates/nyris-app/src/sidebar/icon.rs` ;
  - `src/renderer/src/components/sidebar/worktree-list/drag/worktree-manual-order-ranks.ts` : rangs espacés de
    1000, milieu entre deux voisins rangés, sinon tous les frères réécrits, ordre visible fusionné dans l'ordre
    connu, dans `crates/nyris-app/src/sidebar/drag.rs` ;
  - `src/renderer/src/components/sidebar/worktree-list/listing/manual-sort-switch-toast.ts` : tri passé en
    manuel et « Revenir à » pendant 8 s, dans `crates/nyris-app/src/sidebar/drag.rs`.

  La règle des frères du glisser-déposer est propre à Nyris : tous ceux de l'instantané, lignes filtrées et
  repliées comprises, dans leur ordre connu, où seule la ligne glissée change de place.
- Onglets (J4a), même commit ; valeurs et règles seulement, code écrit pour Nyris :
  - `src/shared/workspace-layout/tab-groups/tab-order.ts` : onglet inséré en fin de sa partition
    (`insertTabIdIntoOrder` sans ancre), partition des épinglés (`partitionPinnedTabOrder`, `pinnedRunEnd`),
    dans `crates/nyris-runtime/src/tabs.rs` ;
  - `src/renderer/src/components/tab-bar/strip/tab-width-rules.ts` : largeur d'un onglet de 88 à 220 px,
    les plus larges rétrécissent d'abord, dans `crates/nyris-app/src/tab_bar.rs` ;
  - `src/shared/workspace-layout/tab-groups/tab-title-resolution.ts:104-121` : ordre des sources du titre
    automatique d'un onglet, dans `crates/nyris-app/src/tab_title.rs` ;
  - `src/renderer/src/components/tab-bar/strip/TabHoverCard.tsx` : carte au survol d'un onglet au titre
    coupé, qui le montre en entier, dans `crates/nyris-app/src/tab_bar.rs` ;
  - `src/renderer/src/components/tab-bar/strip/TabStripTooltipProvider.tsx:4` : 600 ms de survol avant la
    carte, à chaque onglet, dans `crates/nyris-app/src/tab_bar.rs` (`TAB_CARD_DELAY`) ;
  - `src/renderer/src/components/terminal-pane/parking/retention/terminal-hidden-view-parking.ts:11-17` :
    onglet caché stationné après 30 s, onglets chauds gardés 5 min (Orca en garde 6, Nyris 4), dans
    `crates/nyris-app/src/parking.rs` ;
  - `src/renderer/src/components/tab-bar/terminal-tabs/TabColorPickerRow.tsx` : couleurs d'onglet et leur
    ordre, dans `crates/nyris-runtime/src/tabs.rs` (`TAB_COLORS`) et `crates/nyris-app/src/tab_bar.rs` ;
  - `src/renderer/src/components/tab-bar/strip/middle-button-default-guard.ts` : bouton du milieu sur un
    onglet, action par défaut annulée à l'appui comme au relâchement (sous Linux, pas de collage de la
    sélection primaire dans le terminal suivant), dans `crates/nyris-app/src/tab_bar.rs`.
- Navigation et barre d'état (J4d), même commit ; valeurs et règles seulement, code écrit pour Nyris :
  - `src/renderer/src/components/cmd-j/palette-section-render-cap.ts` : 50 lignes par section, « Voir plus »
    par 20, dans `crates/nyris-app/src/jump/model.rs` ;
  - `src/renderer/src/components/worktree-jump/` : sections, onglets et espaces récents, ligne de création, liste
    figée à l'ouverture, dans `crates/nyris-app/src/jump/` ;
  - `src/renderer/src/components/status-bar/composition/StatusBarVisibilityMenu.tsx` : menu à cocher des
    éléments de la barre d'état, puis « Masquer la barre d'état », dans `crates/nyris-app/src/status_bar.rs` ;
  - `src/main/menu/app-menu-window.ts` et `src/main/menu/register-app-menu.ts` : ordre des menus « Fenêtre »
    et « Affichage », ⌘M sous macOS seulement, dans `crates/nyris-app/src/menus.rs`.
- Touche morte du menu macOS (J4d), même commit ; code adapté (Objective-C réécrit en Rust avec `objc2`) :
  - `native/macos-menu-dead-key/menu-dead-key.m` : remplacement de `-[NSMenu performKeyEquivalent:]` qui
    écarte une frappe du pavé numérique sans caractères, dans `crates/nyris-app/src/dead_key.rs` (sans
    condition de version) ;
  - `native/macos-menu-dead-key/probe-menu-dead-key.m` : sonde en sous-processus, ⌘C et ⌘1 du pavé, dans
    `crates/nyris-app/tests/menu_dead_key.rs`.
- Splits et Ctrl-Tab (J4b), même commit ; valeurs et règles seulement, code écrit pour Nyris :
  - `src/renderer/src/components/tab-bar/recent-switcher/` (`RecentTabSwitcher.tsx`,
    `RecentTabSwitcherOverlay.tsx`, `recent-tab-switching.ts`) : surcouche Ctrl-Tab des onglets récents,
    validée au relâché de Ctrl, annulée par Échap, dans `crates/nyris-app/src/tab_switcher.rs` ;
  - `src/renderer/src/lib/pane-manager/pane-layout/pane-close-focus-successor.ts:5-28` : panneau qui prend le
    focus quand l'actif se ferme (voisin du bord libéré), dans `crates/nyris-runtime/src/tabs.rs`
    (`Node::close_successor`) ;
  - `src/renderer/src/components/pane-resize/PaneSplitResizeHandle.tsx:24-25,377-430` : pas et bornes du
    séparateur au clavier, rôle et valeur annoncés, dans `crates/nyris-ui/src/split_handle.rs` ;
  - `src/renderer/src/components/terminal-pane/layout/expand/expanded-pane-layout.ts` : zoom d'un panneau
    (les autres cachés, la disposition gardée), dans `crates/nyris-runtime/src/tabs.rs` (`Doc::toggle_zoom`)
    et `crates/nyris-app/src/tab_area.rs` ;
  - `src/renderer/src/components/tab-group/drag/useTabDragSplit.ts:33` : glisser d'onglet lancé à 12 px,
    dans `crates/nyris-app/src/tab_drag.rs` ;
  - `src/renderer/src/store/slices/tabs/tabs-drop-actions.ts` : onglet déposé sur le bord d'un panneau,
    fusionné à côté de la feuille visée, dans `crates/nyris-runtime/src/tabs.rs` (`Doc::merge_tab`) ;
  - `src/renderer/src/lib/workspace/tabs/tab-type-cycle.ts:112` : onglet suivant de même sorte, en boucle,
    dans `crates/nyris-runtime/src/tabs.rs` (`Doc::next_same_kind`) ;
  - `src/renderer/src/components/tab-bar/terminal-tabs/TabColorPickerRow.tsx:25-79` : hexadécimaux des neuf
    couleurs, auxquels `nearest_color` ramène la couleur d'un onglet de `defaultTabs`, dans
    `crates/nyris-runtime/src/tabs.rs`.
- Fenêtres (J4c), même commit ; valeurs et règles seulement, code écrit pour Nyris :
  - `src/main/window/presentation/remembered-window-bounds.ts` : place des fenêtres écrite 500 ms après le
    dernier changement, bornes non agrandies gardées en plein écran, dans `crates/nyris-app/src/windows/mod.rs` ;
  - `src/main/window/window-list/window-list-restore-plan.ts` : ordre de reprise des fenêtres (la principale,
    puis les autres, parentes d'abord) et plein écran gardé seulement sur son écran, dans
    `crates/nyris-app/src/windows/mod.rs` (`launch`) et `crates/nyris-app/src/windows/place.rs` ;
  - `src/main/window/presentation/window-bounds-validation.ts:12-22` : fenêtre restaurée gardée si la moitié
    de sa taille minimale reste visible (Orca reprend sinon ses bornes par défaut ; Nyris la recentre), dans
    `crates/nyris-app/src/windows/place.rs` ;
  - `src/main/window/ownership/secondary-window-initial-bounds.ts:9-95` : fenêtre d'onglets de 1120 × 740,
    posée à `x − 560`, `y − 18` du point de lâcher, décalage de 28 px d'une fenêtre ouverte depuis une autre,
    dans `crates/nyris-app/src/windows/place.rs` et `crates/nyris-app/src/windows/mod.rs` ;
  - `src/renderer/src/lib/workspace/ownership/window-drop.ts:12-38` et
    `src/main/window/ownership/window-drop-target.ts:11-29` : onglet lâché à moins de 36 px de sa fenêtre
    non arraché, lâcher sur deux fenêtres qui se recouvrent annulé, dans `crates/nyris-app/src/windows/place.rs`
    (`tear_target`) ;
  - `src/renderer/src/components/tab-group/panel/TabWindowStripChips.tsx` : puces des fenêtres d'onglets dans
    la barre d'onglets de la fenêtre complète, dans `crates/nyris-app/src/tab_bar.rs` ;
  - `src/renderer/src/components/sidebar/workspace-actions/context-menu/WorktreeWindowMenuItems.tsx` :
    « Afficher la fenêtre » ou « Ouvrir dans une nouvelle fenêtre » au menu d'un espace, dans
    `crates/nyris-app/src/sidebar/menu.rs` ;
  - `src/main/window/window-title-status-coordinator.ts:15-40` : indicateur `● ` en tête du titre de la
    fenêtre, dans `crates/nyris-app/src/windows/title.rs`.
- Git (J5a), même commit ; valeurs et règles seulement, code écrit pour Nyris :
  - `src/main/git/command-runner/git-environment/git-process-env.ts` et
    `src/shared/git/commands/git-credential-prompt-env.ts` : environnement des git lancés par le démon (invites
    d'identifiants coupées, variables vides traitées comme absentes), dans `crates/nyris-daemon/src/scm/exec.rs` ;
  - `src/shared/git/admission/git-admission-state.ts` : 3 git réseau à la fois au plus, vieillissement de 15 s
    d'une demande en attente, dans `crates/nyris-daemon/src/scm/admission.rs` (ramené aux trois files de Nyris) ;
  - `src/main/git/source-control/diffs/git-cat-file-batch-pool.ts` : un `git cat-file --batch` par emplacement,
    fermé après inactivité, dans `crates/nyris-daemon/src/scm/catfile.rs` ;
  - `src/shared/git/status/git-status-limit.ts` (1 000 entrées gardées),
    `src/main/git/source-control/mutations/git-conflict-operation.ts:34-53` (opération en cours lue dans le
    dossier git) et `src/main/git/source-control/status/status-index-lock-wait.ts` (attente du verrou de
    l'index), dans `crates/nyris-daemon/src/scm/status.rs` ;
  - `src/main/git/source-control/mutations/staging.ts:130,189` et `src/shared/git/paths/git-stage-worktree-scope.ts` :
    chemins passés à `git add` et `git reset` par `--pathspec-from-file=- --pathspec-file-nul`, dans `crates/nyris-daemon/src/scm/stage.rs` ;
  - `src/shared/git/remotes/git-remote-error.ts:10-17, 219-237` : classement des refus d'un push, divergence d'un tirer, dans
    `crates/nyris-daemon/src/scm/remote.rs` ;
  - `src/renderer/src/components/right-sidebar/source-control/sync/use-worktree-git-status-observation.ts:42-51`
    et `src/renderer/src/lib/source-control/refresh/coalesced-poll-runner.ts:26` : cadence des relectures du
    statut, dans `crates/nyris-daemon/src/scm/watch.rs` ;
  - `src/renderer/src/components/right-sidebar/layout/right-sidebar-width.ts` : barre de droite de 220 px au
    moins, 320 px laissés à la zone entre les deux barres, bande de 40 px comptée avec la barre de gauche, dans
    `crates/nyris-app/src/right_bar.rs` ;
  - `src/renderer/src/components/source-control/DetachedHeadBadge.tsx` et `BaseRefPicker.tsx` : badge
    « Détachée à <sha> » avec « Créer une branche ici », « Base : <réf> ▾ », dans
    `crates/nyris-app/src/source_control/header.rs` ;
  - `src/main/pty/history/terminal-history.ts`, `worktree-history-file-path.ts`, `terminal-history-id.ts` et
    `fish-history-session.ts` (dossier de données de fish, préfixe de session, ménage des orphelins) :
    un historique du shell par espace (fichier de zsh et bash, session de fish), dans
    `crates/nyris-daemon/src/terminals/history.rs` et `crates/nyris-daemon/shell-integration/zsh/.zshrc`.
- Graphe des commits (J5c), même commit ; idées et règles seulement, code écrit pour Nyris :
  - `src/shared/git/history/git-history-graph.ts` : disposition en couloirs, une ligne par commit dans l'ordre
    du flux (enfants avant parents), un couloir par parent attendu, tons tournants, dans
    `crates/nyris-daemon/src/scm/graph/lanes.rs` (compaction d'un couloir par ligne et passage en liste plate
    au-delà de 512 couloirs ajoutés par Nyris) ;
  - `src/shared/git/objects/git-object-quarantine.ts` : `git merge-tree --write-tree` de l'aperçu de fusion
    écrit ses objets dans un dossier jetable (`GIT_OBJECT_DIRECTORY`), le vrai magasin lu en alternatif
    (`GIT_ALTERNATE_OBJECT_DIRECTORIES`), dans `crates/nyris-daemon/src/scm/graph/preview.rs`.
- Diff et revue (J5b), même commit ; valeurs et règles seulement, code écrit pour Nyris :
  - `src/shared/source-control/diff/large-diff-render-limit.ts` (120 000 lignes d'un côté, 6 M caractères au
    rendu) et `src/main/git/source-control/git-show-max-bytes.ts` (10 Mio par côté lu), dans
    `crates/nyris-daemon/src/scm/diff.rs` et `crates/nyris-daemon/src/scm/blob.rs` ;
  - `src/renderer/src/components/editor/combined-diff/load-sections/combined-diff-on-demand-load.ts` :
    chargement à la demande du diff combiné (premiers fichiers, surbalayage, requêtes en vol, délai, gros
    fichier sur un clic), dans `crates/nyris-app/src/diff/load.rs` ;
  - `src/renderer/src/components/editor/diff/large-files/ImageDiffViewer.tsx` : images « Avant » / « Après »
    côte à côte ou empilées, avec leur libellé, dans `crates/nyris-app/src/diff/image.rs` ;
  - `src/shared/file-review/diff-comments-format.ts:8-40` : format des notes de revue collées à un agent
    (`File:`, `Scope: file`, `Lines:` / `Line:`, `User comment:` et son échappement), dans
    `crates/nyris-runtime/src/review.rs`, et la convention « lignes 0 : fichier entier » reprise par la
    colonne `line_end` de `crates/nyris-daemon/migrations/0009_git.sql` ;
  - `src/shared/shell/launch/shell-path-quoting.ts` (déjà cité plus haut) : citation du chemin de « Copier la
    commande git diff », dans `crates/nyris-app/src/diff/model.rs`.
- Espace disque (J5e), même commit ; règles seulement, code écrit pour Nyris :
  `src/main/workspaces/space-analysis/workspace-reclaimable-bytes.ts` (blocs de 512 o, inode à plusieurs
  liens compté une fois et récupérable seulement si tous ses liens sont dans l'espace, `.pnpm` exclu sous un
  `node_modules/.modules.yaml`), dans `crates/nyris-daemon/src/upkeep/space.rs`.
- Ports (J5e), même commit ; règles et valeurs reprises, code écrit pour Nyris :
  - `src/main/ports/local-workspace-platform-port-scanner.ts` (`lsof -b -w`, `netstat -ano` sans `-p TCP`,
    écoute reconnue à l'adresse distante `0.0.0.0:0` ou `[::]:0` plutôt qu'à la colonne d'état traduite),
    `src/main/ports/darwin-process-metadata.ts`, `src/main/ports/linux-socket-owners.ts` et
    `src/shared/process-observation/lsof-nonblocking-args.ts` : relevé des ports à l'écoute et de leur
    processus, dans `crates/nyris-daemon/src/upkeep/ports/scan.rs` ;
  - `src/main/ports/local-workspace-port-attribution.ts` et `src/main/ports/workspace-port-path-index.ts` :
    attribution à un espace (dossier courant, ligne de commande, image ; frontière de chemin, espace le plus
    profond), dans `crates/nyris-daemon/src/upkeep/ports/attribute.rs` ;
  - `src/main/ports/workspace-port-scan-timeout-backoff.ts` : recul après un scan en échec, dans
    `crates/nyris-daemon/src/upkeep/ports/mod.rs` ;
  - `native/orca-terminal-host/src/process_inspect.rs` (`process_start_identity`) : identité d'un processus
    (PID et instant de départ) vérifiée avant `PortKill`, dans `crates/nyris-daemon/src/upkeep/ports/identity.rs`.
- Nettoyage (J5e), même commit ; règles, valeurs et listes reprises, code écrit pour Nyris :
  - `src/shared/workspace-cleanup/workspace-cleanup-policy.ts` : règles, valeurs par défaut, réparation
    champ par champ, bornes des jours, dans `crates/nyris-daemon/src/upkeep/cleanup/policy.rs` ;
  - `src/shared/workspace-cleanup/workspace-cleanup.ts` et
    `src/shared/workspace-cleanup/workspace-cleanup-evaluation.ts` : bloquants et ordre des protections,
    raisons, empreinte, grâce d'une heure (`evaluateWorkspaceCleanup`), dans
    `crates/nyris-daemon/src/upkeep/cleanup/rules.rs` ;
  - `src/main/ipc/workspace-cleanup/workspace-cleanup-git-evidence.ts`,
    `src/main/ipc/workspace-cleanup/workspace-cleanup-merge-evidence.ts`,
    `src/main/ipc/workspace-cleanup/workspace-cleanup-candidate.ts`,
    `src/renderer/src/store/slices/workspace-cleanup/workspace-cleanup-local-evidence.ts`,
    `src/shared/worktree/base-refs/base-ref.ts` et `src/shared/git/branches/git-branch-tree-proof.ts` :
    ordre des preuves, choix de la base, preuve de squash par `merge-tree`, commits non poussés, dans
    `crates/nyris-daemon/src/upkeep/cleanup/evidence.rs` ;
  - `src/main/git/worktrees/removal/worktree-at-risk-local-files.ts`,
    `src/main/git/worktrees/removal/regenerable-local-paths.ts` et
    `src/shared/worktree/removal/at-risk-local-files.ts` : fichiers ignorés à risque, liste du régénérable,
    plafonds, tri `.env*` d'abord, dans `crates/nyris-daemon/src/upkeep/cleanup/at_risk.rs`.
- Hébergeurs GitHub et GitLab (J5d), même commit ; valeurs, règles et ordres repris, code écrit pour Nyris :
  - détection : `src/shared/git/remotes/public-forge-host.ts` (hôtes publics),
    `src/main/source-control/forge-provider-detection.ts` (GitLab d'abord) et
    `src/main/gitlab/projects/gitlab-known-host-probe.ts` (hôte inconnu gardé 5 min, sonde qui recule de 15 s
    à 5 min), dans `crates/nyris-daemon/src/forge/detect.rs` ; PR liée prioritaire sur la recherche par
    branche (`src/main/github/client/lookup/get-pr-for-branch.ts`), dans `crates/nyris-daemon/src/forge/cadence.rs` ;
  - créneaux : `src/main/github/execution/github-operation-slots.ts` (4 appels à la fois, globaux), dans
    `crates/nyris-daemon/src/forge/exec.rs` ;
  - budget et disjoncteur : `src/main/github/api/rate-limit.ts` (planchers, niveaux),
    `src/main/git/command-runner/hosted-cli/gh-rate-limit-breaker.ts` (70 s pour `search`, 5 min sinon) et
    `src/main/git/command-runner/hosted-cli/gh-retry-policy.ts` (réessais), dans
    `crates/nyris-daemon/src/forge/budget.rs` et `exec.rs` ; seuils d'affichage
    (`src/renderer/src/components/github/github-rate-limit-display.tsx`), dans `crates/nyris-app/src/status_bar.rs` ;
  - cadence : `src/shared/source-control/hosted-review/review-refresh-policy.ts` (intervalles par priorité),
    `src/main/github/pull-requests/refresh/pr-refresh-pacing.ts` (répit, plafond) et
    `src/main/github/pull-requests/refresh/pr-refresh-coordinator.ts:50` (20 lectures par 5 min), dans
    `crates/nyris-daemon/src/forge/poll.rs` ;
  - modèles de PR : `src/main/source-control/pull-request-template.ts:5-20` (ordre des emplacements), dans
    `crates/nyris-daemon/src/forge/create.rs` ;
  - format des échecs : `src/shared/source-control/checks/pr-checks-fix-prompt.ts` (fin des journaux, échecs
    envoyés au terminal), dans `crates/nyris-runtime/src/review.rs` (`format_failures`) ;
  - nommage « Smart » : `src/renderer/src/components/new-workspace/name-field/smart-workspace-name-field-model.ts`
    (nom proposé depuis une PR, une MR ou une issue, modes Smart, GitHub, GitLab), dans
    `crates/nyris-app/src/sidebar/new_workspace.rs` et `crates/nyris-daemon/src/forge/items.rs` ;
  - indices de palette : `src/renderer/src/lib/workspace/search/worktrees/worktree-palette-evidence.ts:169-203`
    et `src/renderer/src/components/cmd-j/worktree-checks-review-index.ts` (`#123`, `!45`, état des
    vérifications), dans `crates/nyris-app/src/jump/model.rs` ;
  - mentions `@` : `src/renderer/src/components/pull-request-page/mentions/options.ts` et `mentions/query.ts`,
    dans `crates/nyris-app/src/review/mentions.rs`.
- Agents (J6a), même commit ; valeurs, listes et règles reprises, code écrit pour Nyris :
  - `src/shared/agent-launch/catalog/{tui-agent-config,tui-agent-config-types,tui-agent-display-names,
    tui-agent-selection}.ts`, `src/shared/agent-launch/startup/{agent-resume-argv,tui-agent-startup,
    flag-prompt-startup}.ts` et `src/shared/program-status/agent-status-projector.ts` : catalogue des agents
    (identifiants, noms, détection, lancement, reprise, processus attendu), dans
    `crates/nyris-runtime/src/agents.rs` ;
  - `src/shared/program-status/protocol.ts` et `query-responder.ts` : grammaire et bornes d'OSC 7501, réponse
    exacte à la sonde, placée avant celle à DA1 et jamais au rejeu, dans
    `crates/nyris-daemon/src/agents/status_osc.rs` et `crates/nyris-daemon/src/terminals/osc.rs` ;
    `src/shared/agent-status/contracts/agent-status-types.ts` : états et motifs de blocage, ramenés à cinq
    états, dans `proto/nyris/v1/agent.proto` ;
  - `src/main/agent-hooks/server/server-claude-status-rules.ts`,
    `src/main/agent-hooks/server/program-status/hook-precedence.ts` et
    `src/shared/agent-status/title/agent-title-status.ts` : événements de hooks → états, précédence des
    sources (2 min), états lus dans le titre, dans `crates/nyris-daemon/src/agents/state.rs` ;
  - `src/shared/agent-status/presentation/agent-list-status.ts` (`AGENT_LIST_STATUS_RANK`) : ordre d'urgence
    des états d'un onglet à plusieurs panneaux, dans `crates/nyris-app/src/agent_badge.rs` ;
  - `src/shared/settings/default-global-settings.ts` (clés d'agent) et
    `src/shared/notifications/notification-settings-defaults.ts` : clés d'agent importées du profil d'Orca
    (`defaultTuiAgent`, `disabledTuiAgents`, `agentCmdOverrides`, `agentDefaultArgs`, `agentStatusHooksEnabled`,
    notifications, éveil, renommage ; de `agentDefaultEnv`, les noms seulement), dans
    `crates/nyris-daemon/src/projects/orca_import.rs`.
- Agents (J6b), même commit ; valeurs, listes et règles reprises, code écrit pour Nyris :
  - `src/main/claude/hooks/claude-managed-hook-events.ts` et la table qu'il importe,
    `src/main/claude/cli-capabilities/claude-hook-event-versions.ts` : événements de Claude et première version
    qui connaît chacun (version inconnue : plancher du `statusLine`, aucun retrait) ;
    `src/main/claude/hooks/hook-settings.ts` : groupe ajouté en fin de tableau, tableau vide retiré ;
    `src/main/claude/hooks/statusline-install.ts` : une seule place pour le `statusLine`, enchaîné ; dans
    `crates/nyris-daemon/src/agents/claude.rs` et `crates/nyris-daemon/src/agents/json_file.rs` ;
  - `src/main/agent-hooks/installation/commands/managed-hook-command-ownership.ts` (propriété des commandes de
    hooks) : consulté seulement ; depuis la tâche 4, les entrées d'Orca sont des entrées tierces comme les
    autres et seules les commandes qui portent la marque de Nyris sont touchées, rien n'en est repris ;
  - `src/shared/shell/launch/agents/codex-shell-function.ts` : gabarit de la fonction `codex` (fonction de
    l'utilisateur gardée, `--no-daemon` ajouté si `codex --help` le montre, jamais avec `agents`, `queue`,
    `--remote` ou un `--no-daemon` déjà là, puis `command codex`), en fin de
    `crates/nyris-daemon/shell-integration/zsh/.zshrc`, `bash/rcfile.bash` et `fish/nyris.fish`. Écrits pour
    Nyris : `--help` lu une fois par shell, sous-commandes lues dans sa section `Commands:`, `NYRIS_HOOK` exigé ;
  - `src/main/codex/trust/hooks/codex-user-hook-trust-moves.ts` (approbations tierces décalées déplacées,
    ancienne clé → nouvelle, chemin écrit et chemin résolu) et
    `src/main/codex/hooks/reconciliation/codex-real-home-hook-install.ts` (déplacements écrits avant les
    approbations de Nyris), dans `crates/nyris-daemon/src/agents/codex.rs` ;
  - `src/shared/agent-launch/startup/agent-resume-argv.ts` (déjà cité pour le catalogue de J6a) : modèle et
    effort rejoués à la reprise, jamais le mode de permission rapporté par les hooks, dans
    `crates/nyris-daemon/src/agents/resume.rs` ;
  - `src/main/agent-hooks/server/server-pane-exit.ts` : fin choisie, la reprise n'est retirée que pour une sortie
    choisie par l'utilisateur, jamais pendant l'arrêt du système, dans `crates/nyris-daemon/src/agents/sessions.rs` ;
  - `setupAgentStartupPolicy` (`wait-for-setup`, défaut `start-immediately`), tel que la spec J6 §5.6 le
    rapporte, dans `crates/nyris-daemon/src/agents/launch.rs` ;
  - `src/shared/keybindings/definitions-core-2.ts` (`tab.newAgent`) : ⌘⌥T, macOS seulement, dans
    `crates/nyris-app/src/keymap/defaults.rs` ; `agentPermissionDefault` : valeur `full-access` de « Accès
    complet », dans `crates/nyris-app/src/agents/launch_dialog.rs` ;
  - `src/shared/terminal/quick-commands/terminal-quick-command-types.ts` (`action: 'agent-prompt'`) : forme des
    commandes rapides d'invite, dans `crates/nyris-app/src/terminal/quick_commands.rs`.
- Mention en tête de chaque fichier repris.

## Codex (OpenAI)

- Noms de méthodes, de champs et formats lus dans le code publié de Codex
  (<https://github.com/openai/codex>, commit `966b4b19`), sans code copié ; client écrit pour Nyris dans
  `crates/nyris-daemon/src/agents/codex.rs` et `crates/nyris-daemon/src/agents/codex_rpc.rs` (J6b) :
  - format de la clé d'approbation d'un hook, `<chemin de hooks.json>:<événement>:<groupe>:<handler>`
    (`hook_key`, `hook_event_key_label` de `codex-rs/hooks/src/lib.rs`) ;
  - protocole du serveur d'app : `codex-rs/app-server-protocol/src/protocol/v2/config.rs` (`config/read` et ses
    couches, `config/batchWrite`, `expectedVersion`, `MergeStrategy`), `v2/hook.rs` (événements, état
    d'approbation), `v2/plugin.rs` (`hooks/list`), `codex-rs/app-server/src/error_code.rs` et
    `request_processors/config_processor.rs` (conflit de version) ; `codex-rs/tui/src/hooks_rpc.rs`
    (`hooks.state` en `upsert`) ; `codex-rs/git-utils/src/trust.rs` (un worktree prend la confiance du checkout
    principal).
- Copyright 2025 OpenAI
- Licence : Apache-2.0, texte complet dans `LICENSES/Apache-2.0.txt`

## Icônes Lucide (`gpui-kit-assets`)

- Embarquées dans le binaire par la crate `gpui-kit-assets` 1.0.0 (dépendance de
  `gpui-kit`) ; non copiées dans ce dépôt.
- Origine : <https://lucide.dev>
- Copyright (c) 2026 Lucide Icons and Contributors
- Licence : ISC. Les icônes dérivées du projet Feather (Cole Bemis) sont sous MIT.
  Texte complet des deux dans `LICENSES/Lucide-ISC-MIT.txt`

## Polices Geist et JetBrains Mono

Fichiers TTF statiques copiés tels quels dans `crates/nyris-ui/fonts/` et embarqués dans le
binaire (`include_bytes!`). Licence : SIL Open Font License 1.1, texte complet et mentions de
copyright dans `LICENSES/OFL-1.1.txt`. Polices non modifiées et non renommées.

### Geist (Vercel)

- Origine : <https://github.com/vercel/geist-font>, release `v1.10.0`
  (`geist-font-v1.10.0.zip`, dossier `Geist/ttf/`)
- Copyright 2026 The Geist Project Authors (https://github.com/vercel/geist-font)
- Fichiers (SHA-256) :
  - `Geist-Regular.ttf` : `bcfc822b25d278866568521de92385dc99b40bd2c3e99db954683d54bf600e70`
  - `Geist-Medium.ttf` : `a611cc6c46d5d4276a0a48eaa74515770ef05370ed532110a3e555e1840fdc05`
  - `Geist-SemiBold.ttf` : `a79334bea16e53922ead1025dc56417df7a01870f07727189f85c57a7ecd8fd1`

### JetBrains Mono (JetBrains)

- Origine : <https://github.com/JetBrains/JetBrainsMono>, release `v2.304`
  (`JetBrainsMono-2.304.zip`, dossier `fonts/ttf/`)
- Copyright 2020 The JetBrains Mono Project Authors (https://github.com/JetBrains/JetBrainsMono)
- Fichiers (SHA-256) :
  - `JetBrainsMono-Regular.ttf` : `a0bf60ef0f83c5ed4d7a75d45838548b1f6873372dfac88f71804491898d138f`
  - `JetBrainsMono-Medium.ttf` : `31c92d01a8a08528b718a43addf0ad3df0af2ca4b7b3290a452f70f358e14d3d`
  - `JetBrainsMono-Bold.ttf` : `5590990c82e097397517f275f430af4546e1c45cff408bde4255dad142479dcb`
  - `JetBrainsMono-Italic.ttf` : `9d0a1f7a708e6af183f1193b7e81d40da294f5c67682c085d8401c60aac8ded4`
  - `JetBrainsMono-BoldItalic.ttf` : `4039d5ce0ed225bf9c8b2c8c6436290ae2f356b7e90d70fa666227238324aa3b`
