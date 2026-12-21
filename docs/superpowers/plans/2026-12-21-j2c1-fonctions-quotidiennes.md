# J2c1 — Fonctions quotidiennes du terminal : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J2c compte 25 tâches ; il est coupé en deux plans. **J2c1** (ce plan, 14 tâches) porte ce que le
propriétaire touche chaque jour : reports de J2b sur le démon, la relance et la sélection, recherche, liens,
presse-papiers, sélection au clavier, confirmation de fermeture, titres de panneau, protocole clavier kitty,
commandes rapides. **J2c2** (`2026-12-21-j2c2-plateformes-et-imports.md`, 11 tâches) porte les plateformes et les
imports : bornes, arbre de processus, Windows, thèmes, imports, dispositions nommées, terminal flottant. J2c1 se fait
d'abord ; **J2 n'est fini qu'après J2c1 et J2c2**.

**Goal :** rendre le terminal de Nyris utilisable en remplacement d'Orca au quotidien : chercher, cliquer un lien,
copier depuis un programme (OSC 52), sélectionner au clavier, fermer sans tuer un programme par mégarde, nommer ses
panneaux, faire tourner les TUI qui demandent le protocole clavier kitty, et solder les reports de J2b.

**Architecture :** approche A inchangée (spec §4) : le démon reste le seul émulateur, l'app un rendu mince. La
recherche tourne dans le démon (l'app n'a que des pages d'historique) ; les liens OSC 8 et les écritures OSC 52
traversent le protocole (champs additifs) ; la détection d'URL, la sélection au clavier, les titres de panneau et
les dialogues vivent dans l'app. La disposition gagne une version (comparer-et-écrire) pour que l'app et la CLI ne
s'écrasent plus.

**Tech Stack :** Rust 1.100, gpui `=0.3.0`, gpui-kit `1.0.0` (`Input`, `AlertDialog`, `Popover`, `PopupMenu` /
`ContextMenuExt`, `Checkbox`, `Notification`), tokio 1.54, prost, rusqlite, `regex` (déjà au `Cargo.lock`, ajouté au
démon), `alacritty_terminal` 0.26.0 et `vte` vendus (démon seulement).

**Spec :** `docs/superpowers/specs/2026-12-18-j2-terminal-design.md` (§2 objectifs 7 et 10 ; §5.5 ; §5.7 ; §7
« J2c » ; §8). Reports : `docs/superpowers/specs/j2c-reports-de-j2b.md` (29 points, tableau en fin de plan),
`.superpowers/sdd/2026-12-18-j2a-socle-terminal/progress.md`, `.superpowers/sdd/2026-12-20-j2b-vue-terminal/progress.md`.
Plans voisins : `2026-12-20-j2b-vue-terminal.md`, `2026-12-18-j2a-socle-terminal.md`. Relevés :
`docs/design/j2-terminal-recon.md` (§5 réglages d'Orca du propriétaire), `docs/design/gpui-kit-notes.md`.
Backlog : `docs/features.md` lignes 81–118.

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. »)** : clone à
`/private/tmp/claude-502/s/059139923432/scratchpad/orca` (commit `aa011193`) ; s'il a disparu, `git clone
https://github.com/stablyai/orca.git` puis `git checkout aa011193`. Chaque valeur reprise cite son fichier.

## Global Constraints

- **Jamais de code des crates `terminal`, `terminal_view`, `settings` de Zed (GPL-3.0), ni ouvertes ni lues** ; le
  dire à chaque sous-agent. Code et valeurs d'Orca permis (MIT) avec mention dans `THIRD_PARTY_NOTICES.md`.
- `gpui`, `gpui_platform`, `gpui_util` `=0.3.0` ; `gpui-kit = "1.0.0"`, jamais la feature `gpui-fast`.
- **L'app n'a pas d'émulateur** : `cargo tree -p nyris-app -i alacritty_terminal` doit échouer. Recherche, liens
  OSC 8, OSC 52 et modes clavier viennent du démon par le protocole.
- Correctifs vendus d'`alacritty_terminal` et de `vte` : minimes, chaque ligne marquée `nyris-patch`, listée dans le
  `PATCHES.md` du dossier.
- Protocole additif seulement. Numéros réservés (ne pas en prendre d'autres, J2c2 réserve les suivants) :
  `Request` 19 `TerminalSearch`, 20 `TerminalProbe` ; `Response` 11 `SearchResult`, 12 `Probe` ;
  `StyleRun.link` 7 ; `Row.links` 3 ; `TerminalSnapshot` 17 `keyboard_modes`, 18 `inactive_keyboard_modes` ;
  `Frame.clipboard` 17 ; `TerminalKill.only_if_exited` 2 ; `LayoutSet.expected_version` 2 ; `Layout.version` 2 ;
  `LayoutChanged.version` 2. Migration SQLite `0004_layout_version.sql`. J2c2 prend `Spawn.inherit_cursor` 7,
  `Kill.tree` 3, `LayoutGet.name` 1, `name` = 3 de `LayoutSet` / `Layout` / `LayoutChanged`, migration `0005`.
- Le pty-host ne change pas en J2c1 (capacité `pty.inspect.v1` existante seulement).
- Aucun octet tapé perdu ni doublé : une file d'entrée par terminal, une requête en vol, `busy` → même morceau
  renvoyé avant tout octet plus récent. Une erreur sur une opération ne jette **que** cette opération, sauf
  « terminal disparu » (`not_found`).
- **Aucune frappe d'un champ de texte n'atteint le shell** : barre de recherche, renommage, dialogues vivent sous la
  racine `key_context("Terminal")` ; `TerminalView::key_down` n'agit que si son propre `focus_handle` est focalisé.
- **Dialogues gpui-kit** : leurs actions n'atteignent pas nos vues (`docs/design/gpui-kit-notes.md` l. 220–228) ;
  boutons câblés par fermetures qui tiennent un `WeakEntity<Workspace>` ou un `FocusHandle` capturé.
- **Liens** : seuls `http`, `https` et `file` s'ouvrent (navigateur système, `cx.open_url`) ; la cible d'un lien
  OSC 8 est montrée avant ouverture (survol, menu d'actions).
- Rendu par défaut et raccourcis de J2b inchangés (`global-constraints.md` de J2b) : `use_key_equivalents = false` ;
  macOS ⌘ pour l'app ; Linux et Windows Ctrl+Maj+lettre pour l'app, Ctrl+lettre au terminal ;
  `Keystroke::parse` / `KeyBinding::new` seulement sur des littéraux ; liaisons de contexte `Terminal` dans
  `default_bindings`.
- Chaque action `nyris::` ajoutée a une `CommandInfo` (libellé français, catégorie) : `every_command_has_label_and_category`
  compte les commandes « Terminal » (15 au départ ; chaque tâche donne le nouveau total) ; chaque raccourci ajouté a sa
  ligne dans `defaults_cover_spec_table`.
- Réglages : `settings.json`, sous-clé `terminal` sauf mention ; clés inconnues gardées ; fichier invalide au
  lancement (`AppSettings.path == None`) → aucune écriture ; écriture par `menus::save_settings`. Réglages nouveaux
  et défauts (valeurs d'Orca, `src/shared/settings/default-global-settings.ts`) : `copy_on_select` **false** (l. 139),
  `right_click_paste` **true sous Windows, false ailleurs** (l. 115–117), `allow_osc52` **true** (l. 143, lu par le
  démon), `focus_follows_mouse` **false** (l. 131), `confirm_close_running` **true** (l. 234, inverse de `skip…`),
  `quick_commands` (racine) **[]**.
- Couleurs de l'app par le thème (`cx.theme()`, `nyris_ui::tokens`), du terminal par sa palette ; interface en
  français, libellés accessibles sur nos éléments interactifs.
- Tests : GPUI qui appellent `nyris_ui::init` → `cx.executor().allow_parking()` d'abord ; tests de `nyris-app` dans
  le crate (`#[cfg(test)]`), jamais sous `tests/` ; tests avec démon via `crates/nyris-app/src/test_support.rs`,
  binaires construits avant (`nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`), sautés s'ils
  manquent **sauf** `NYRIS_REQUIRE_DAEMON_TESTS=1` (CI) ; contenu de shell vérifié sous `#[cfg(unix)]` ; un test
  avec démon attend un signal réel (événement, ligne lue, état), **jamais** un `sleep` ; sous `dash`, ce qui est
  tapé avant l'invite apparaît sur la ligne de l'invite (comparer par `contains`).
- Machine : `nice -n 10 cargo … -j 3`, tests `-- --test-threads=3`, `uptime` avant un build complet (rien si la
  charge dépasse `sysctl -n hw.ncpu`), aucun processus laissé derrière soi, une seule app lancée à la fois.
- Portes par tâche : `cargo fmt --all`, `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`,
  `nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`. CI verte sur macOS, Linux, Windows.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, message en français terminé par
  la ligne `Claude-Session:` fournie au dispatch.

## Review Focus

1. **Frappe ou ⌘V / Ctrl+Maj+V dans la barre de recherche ou le champ de renommage** : rien n'arrive au shell →
   `search_typing_never_reaches_shell` (Task 7), `rename_typing_never_reaches_shell` (Task 11).
2. **OSC 52 d'un programme** : borné, jamais rejoué à la restauration, remis au seul client pilote →
   `osc52_over_cap_dropped`, `osc52_not_replayed_on_restore`, `osc52_reaches_pilot_only` (Task 9).
3. **Clic sur un lien** : seuls `http` / `https` / `file` s'ouvrent, ⌘-clic sans menu, cible OSC 8 visible →
   `link_scheme_allowlist`, `cmd_click_opens_without_popover` (Task 8).
4. **`nyris term new` pendant un split dans l'app** : aucune écriture de disposition perdue →
   `layout_set_rejects_stale_version`, `layout_conflict_reloads_and_keeps_new_pane` (Task 2).
5. **Protocole clavier kitty** : CSI u seulement quand le programme l'a demandé, retour au codage classique après
   `pop`, modes gardés après relance du démon → `kitty_encode_table`, `kitty_off_keeps_legacy`,
   `kitty_flags_survive_restore` (Task 12).

---

### Task 1 : démon — relance immédiate, dernière sortie, tests stables

**Files :** Modify `crates/nyris-daemon/src/terminals/{mod.rs,session.rs}` ; Test
`crates/nyris-daemon/tests/{terminals.rs,persistence.rs,client.rs}`, tests unitaires de `session.rs`.

**Interfaces :**
- Consumes : `Terminals::relaunch`, `Terminals::reborn`, `Meta { pid, restored, reborning, exit }`,
  `Session::output`, `Session::save`, `MAX_OUTPUT` (1 Mio), `Emulator::scrollback_rows(Range<usize>)`.
- Produces :
  - `TerminalRelaunch` accepte aussi un terminal **non démarré** (`pid == 0`, `exit == None`, `!reborning`) :
    `reborn` tout de suite (au lieu d'attendre le prochain `List` du pty-host) ; `reborning` déjà vrai → `Ok`
    sans second essai. Erreur `not_exited` gardée pour un shell vivant (`pid != 0`).
  - `Session::save` : en cas d'échec de l'écriture, `marks.output_unsaved` et `marks.unsaved` sont remis à vrai
    (réessai au tick suivant).
  - `Session::output` lit l'historique par blocs de 256 lignes du plus récent au plus ancien et s'arrête dès que
    `MAX_OUTPUT` octets sont réunis (`truncated` vrai) ; `#[cfg(test)] rows_read: usize` dans `Meta` pour le test.

- [ ] **Step 1 : tests rouges**
  - `terminals.rs` : `relaunch_unstarted_spawns_now` (pty-host refuse le premier `Spawn` — `argv` vers un binaire
    absent puis réglage corrigé, comme les tests `reborn` existants — puis `TerminalRelaunch` → `TerminalInfo.pid != 0`
    sans `List` intermédiaire ; attente sur `terminal_list` jusqu'au pid, bornée à 10 s).
  - `session.rs` : `failed_save_keeps_output_unsaved` (base dont la table `terminals` est supprimée → après `save(true)`,
    `output_unsaved` vrai) ; `huge_output_reads_only_tail` (sortie de 3 Mio entre C et D → texte de `MAX_OUTPUT`
    octets, `truncated`, `rows_read` < lignes de l'historique) ; `panicked_then_killed_is_forgotten` (`Cmd::Panic`
    puis `TerminalKill` → terminal absent de `list`, dossier supprimé ; report mineur de J2a, rien à faire s'il passe).
  - `persistence.rs` : `restore_with_lower_scrollback_keeps_newest` (5000 lignes, réglage `scrollback` passé à 1000,
    redémarrage → historique de 1000 lignes, les plus récentes, `scrollback_limit == 1000`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3` → échecs attendus.
- [ ] **Step 3 : implémenter.** Puis les deux tests instables (report 28) : lire
  `ensure_starts_daemon_after_attempt_on_stopping_one` (`tests/client.rs:131`) et
  `simulated_reboot_restores_with_separator` (`tests/persistence.rs:388`), remplacer chaque attente à durée fixe ou
  échéance courte par l'attente du signal réel (socket fermé, fichier de verrou libéré, ligne de séparateur lue) ;
  échéance de garde 30 s.
- [ ] **Step 4 :** verts ; puis les deux tests 20 fois de suite sous charge
  (`for i in $(seq 20); do nice -n 10 cargo test -j 3 -p nyris-daemon --test client --test persistence -- --test-threads=3 || break; done`) ;
  clippy, fmt.
- [ ] **Step 5 :** commit « démon : relance d'un shell non démarré, dernière sortie bornée, tests stables ».

### Task 2 : disposition versionnée, fermeture qui épargne un shell relancé

**Files :** Create `crates/nyris-daemon/migrations/0004_layout_version.sql` ; Modify
`proto/nyris/v1/{daemon.proto,terminal.proto}`, `crates/nyris-daemon/src/{db.rs,server.rs,terminals/mod.rs}`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-cli/src/main.rs`, `crates/nyris-app/src/workspace.rs` ; Test
`crates/nyris-daemon/tests/terminals.rs`, `crates/nyris-cli/tests/term.rs`, tests de `db.rs` et `workspace.rs`.

**Interfaces :**
- Consumes : `Db::layout_get/layout_set` (`db.rs:208–216`), `server.rs:532–541`, `Connection::layout_get/layout_set`,
  `layout::{parse, to_json, add_pane, reconcile}`, `Workspace::{save, apply, on_event}`.
- Produces :
  - Migration : `ALTER TABLE layout ADD COLUMN version INTEGER NOT NULL DEFAULT 0;`.
  - Proto : `LayoutSet { string tree_json = 1; optional uint64 expected_version = 2; }`,
    `Layout { string tree_json = 1; uint64 version = 2; }`, `LayoutChanged { string tree_json = 1; uint64 version = 2; }`,
    `TerminalKill { string terminal_id = 1; bool only_if_exited = 2; }`.
  - `Db::layout_get(&self) -> rusqlite::Result<(String, u64)>` ; `Db::layout_set(&self, tree: &str, expected: Option<u64>)
    -> rusqlite::Result<Result<u64, u64>>` (`Err(courante)` si `expected` ne correspond pas ; sans `expected` : écrit,
    comme avant). Version +1 à chaque écriture.
  - Serveur : version périmée → erreur `conflict` (message « disposition modifiée entre-temps ») ; `TerminalKill` avec
    `only_if_exited` sur un terminal vivant → erreur `not_exited`, rien de tué.
  - `Connection::layout_get(&self) -> Result<v1::Layout, ClientError>` ; `Connection::layout_set(&self, tree_json: &str,
    expected: Option<u64>) -> Result<(), ClientError>` ; `Connection::terminal_kill_exited(&self, id: &str)
    -> Result<(), ClientError>` (envoie `only_if_exited = true`). Appels existants mis à jour.
  - CLI `term new` : `layout_get` → `add_pane` → `layout_set(Some(version))`, jusqu'à 3 essais sur `conflict`.
  - `Workspace` garde `version: u64` (chargement, `LayoutChanged`) et l'envoie à chaque `save` ; `conflict` →
    `layout_get`, `reconcile` avec `terminal_list` (le panneau neuf, vivant dans le démon, revient), puis nouvel essai.
  - `Workspace::on_event` sur `TerminalExited` code 0 : `terminal_kill_exited` ; `not_exited` (un autre client l'a
    relancé) → le panneau reste et se réattache.

- [ ] **Step 1 : tests rouges** : `db.rs` `layout_set_rejects_stale_version` (set v0 → 1 ; set attendu 0 → `Err(1)` ;
  arbre inchangé) ; `terminals.rs` `layout_conflict_error_code`, `kill_only_if_exited_spares_live_terminal` ;
  `term.rs` (CLI) `term_new_retries_on_conflict` (écriture concurrente simulée par un second client entre get et set :
  les deux panneaux finissent dans l'arbre) ; `workspace.rs` `#[gpui::test] layout_conflict_reloads_and_keeps_new_pane`
  (démon réel : la CLI ajoute un terminal pendant que l'app scinde → les trois panneaux présents),
  `#[gpui::test] exit_zero_close_spares_relaunched_shell` (`TerminalExited` code 0 reçu après une relance par un autre
  client → panneau gardé, terminal vivant).
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « disposition versionnée, fermeture sûre d'un terminal sorti ».

### Task 3 : app — reconnexion automatique, attente des shells, file d'entrée

**Files :** Modify `crates/nyris-app/src/{shell.rs,daemon_state.rs,workspace.rs}`,
`crates/nyris-app/src/terminal/{link.rs,input_queue.rs}`.

**Interfaces :**
- Consumes : `Shell::{retry, connect, run_connection}`, `DaemonState`, `ClosedReason`, `Workspace::{apply, wait_started}`,
  `unstarted(list, known)`, `link::started`, `InputQueue::{push, next_request, on_result}`, `SendResult`, `classify`.
- Produces :
  - Reconnexion : connexion fermée sur `Eof` ou `Error` → nouvel essai après 500 ms, délai doublé jusqu'à 10 s (valeurs `RECONNECT_EVERY` / `RECONNECT_MAX` du démon) ; `fn next_delay(prev: Option<Duration>)
    -> Duration` ; barre d'état « Démon injoignable — nouvel essai dans N s » ; « Réessayer » essaie tout de suite et
    remet le délai à 500 ms ; délai remis à zéro dès une connexion réussie. Fermeture sur `ClosedReason::ShuttingDown`
    (arrêt annoncé, par exemple `nyris daemon stop`) → état `Stopped` sans nouvel essai, « Réessayer » relance : l'app
    ne redémarre pas un démon qu'on vient d'arrêter.
  - `Workspace` : `waiting: HashSet<String>` ; `fn unstarted<'a>(list: &'a [v1::TerminalInfo], waiting: &HashSet<String>)
    -> Vec<&'a str>` attend **aussi** les panneaux connus à pid 0 (report 2), jamais deux fois le même.
  - `link::started` : connexion perdue pendant l'attente de 8 s → `Inbound::Reattaching` (bandeau « reconnexion »),
    jamais `RelaunchFailed` (report 3).
  - `SendResult { Ok, Busy, Exited, Gone, Failed }` : `Gone` (`not_found`) vide la file ; `Failed` (toute autre erreur,
    y compris de validation, et erreur d'effacement / réinitialisation autre que `busy`) ne retire que l'opération de
    tête ; les octets suivants partent (reports 12, 13).

- [ ] **Step 1 : tests rouges** : `shell.rs` `reconnect_delay_doubles_to_ten_seconds` (500, 1000, 2000 … 10 000,
  10 000) ; `#[gpui::test] closed_connection_reconnects_without_click` (démon réel tué puis relancé → état
  `Connected` sans action) ; `#[gpui::test] shutting_down_stays_stopped` ; `workspace.rs` `unstarted_includes_known_panes_once` ; `link.rs`
  `relaunch_wait_disconnect_is_not_failure` ; `input_queue.rs` `failed_validation_keeps_pending_input`,
  `clear_error_keeps_pending_input`, `gone_drops_everything`.
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « app : reconnexion automatique, shells attendus, file d'entrée sans perte ».

### Task 4 : rendu — couleurs, soulignements, italique, réglages hors bornes, lecteur d'écran

**Files :** Modify `crates/nyris-app/src/terminal/{theme.rs,element.rs,model.rs,link.rs,view.rs}`,
`crates/nyris-app/src/{settings.rs,main.rs}`.

**Interfaces :**
- Consumes : `unpack_color`, `resolve(...)`, `UnderlineKind`, `CellStyle`, `TerminalElement`, `LineInput`,
  `ScreenModel::{apply_fetch, row_rev}`, `Inbound::Rows`, `Settings::terminal() -> (TerminalSettings, Vec<String>)`,
  `menus::show_toast`.
- Produces :
  - `resolve` : index `Named` hors palette → couleur par défaut du plan (fg ou fond) ; jamais d'accès hors bornes
    (report 14).
  - Page d'historique en échec (report 15) : `Inbound::RowsFailed { ticket }` ; `ScreenModel::fetch_failed(ticket)
    -> Option<FetchRequest>` libère l'attente ; le lien réessaie après 500 ms, 3 fois au plus, puis le modèle marque
    l'historique incomplet sans bloquer.
  - Soulignements (report 16) : double = deux traits, pointillé et tirets = segments peints par `paint_quad`
    (épaisseur 1 px), ondulé = `UnderlineStyle { wavy: true }` ; couleur SGR 58 gardée.
  - Italique (report 17) : `fn italic_font(base: &Font, has_face: impl Fn(&Font) -> bool) -> Font` : graisse du
    réglage si la face existe, sinon 400 italique (pas de faux italique synthétisé à 500).
  - Réglages hors bornes (report 18) : chaque avertissement de `Settings::terminal()` devient un toast au lancement
    et au rechargement (« `terminal.font_size` = 200 hors bornes (6–72) : 72 utilisé »).
  - Lecteur d'écran (report 26) : texte accessible mis en cache par `row_rev` ; recalculé seulement pour les rangées
    changées.

- [ ] **Step 1 : tests rouges** : `theme.rs` `unknown_color_kind_falls_back` (`0x0300_0001` et `Named(65535)` → défaut) ;
  `model.rs` `failed_page_is_retried` ; `element.rs` `#[gpui::test] double_and_dotted_underlines_painted_distinctly`
  (`#[cfg(test)] painted_underlines: Vec<(UnderlineKind, u16, u16)>`) ; `italic_font_falls_back_to_regular_weight` ;
  `settings.rs` `out_of_bounds_settings_warn` + `#[gpui::test] clamped_settings_raise_toast` ;
  `#[gpui::test] a11y_text_cached_until_rows_change` (compteur `#[cfg(test)]` de rangées recalculées : 0 au
  deuxième frame sans changement).
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « terminal : couleurs bornées, soulignements, italique, avertissements de réglages ».

### Task 5 : souris et sélection — demi-cellule, défilement pendant le glisser, reports de J2b

**Files :** Modify `crates/nyris-app/src/terminal/{selection.rs,mouse.rs,view.rs,element.rs,model.rs}`.

**Interfaces :**
- Consumes : `GridPoint`, `Selection::{new, extend, after_frame, span, text}`, `FrameEffect { scrolled, history_reset }`,
  `mouse_down/mouse_move/mouse_up/scroll_wheel`, `click_focus`, `ScreenModel::{display_offset, scroll_lines}`,
  `copy_all`, `COPY_ALL_PAGES`.
- Produces :
  - `pub enum Side { Left, Right }` ; `GridPoint { line, col, side }` ; une sélection simple inclut une cellule si le
    glisser en passe la moitié ; clic sans glisser → aucune sélection (report 19).
  - Clic qui active la fenêtre (`MouseDownEvent.first_mouse`) : focus seulement, rien au programme (report 20).
  - Vue remontée (`display_offset > 0`) : la souris sélectionne localement, aucun rapport au programme (report 21).
  - `Selection::after_frame` suit les lignes poussées par `scrolled` même au-delà de la hauteur d'écran tant qu'elles
    restent dans l'historique ; effacée seulement sur `history_reset` (report 22).
  - Glisser : les mouvements appartiennent au panneau où le bouton a été pressé ; un autre panneau ne reçoit aucun
    rapport de mouvement (report 23).
  - Forme du pointeur recalculée dès qu'un frame change le mode souris ou qu'un modificateur change
    (`on_modifiers_changed` → `cx.notify()`) (report 24).
  - « Tout sélectionner » puis copier pendant une remise à zéro de l'historique : nouvel essai sur la nouvelle époque,
    sinon écran + lignes chargées avec un toast « Historique incomplet copié » (report 25).
  - Défilement automatique : glisser au-dessus ou au-dessous de la grille → `scroll_lines(±n)` toutes les 50 ms,
    `n` = 1 + distance en lignes / 2, au plus 10 ; arrêté au relâcher ou au retour dans la grille.

- [ ] **Step 1 : tests rouges** (`view.rs`, `selection.rs`) : `drag_past_half_cell_selects_it`,
  `click_without_drag_selects_nothing`, `first_mouse_click_not_reported`, `scrolled_back_mouse_selects_locally`,
  `selection_follows_burst_into_history` (rafale de 2 écrans → sélection décalée, même texte),
  `drag_motion_stays_with_origin_pane`, `pointer_follows_mouse_mode_change`, `select_all_copy_survives_history_reset`,
  `drag_above_top_autoscrolls` (`#[gpui::test]`, horloge du test avancée par `cx.executor().advance_clock`).
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « terminal : sélection à la demi-cellule, défilement pendant le glisser, souris corrigée ».

### Task 6 : sélection au clavier (mode marque)

**Files :** Modify `crates/nyris-app/src/terminal/{view.rs,selection.rs,element.rs}`, `crates/nyris-app/src/{commands.rs,keymap/defaults.rs}`.

**Interfaces :**
- Consumes : `Selection`, `SelectionKind`, `ScreenModel::{cursor, scroll_lines, row_at}`, `TerminalView::copy`.
- Produces :
  - Action `TerminalSelectMode` « Sélection au clavier » (catégorie Terminal, **16**) ; `cmd-shift-m` (macOS),
    `ctrl-shift-m` (Linux, Windows) en contexte `Terminal` (mode marque de Windows Terminal).
  - `TerminalView.marking: Option<GridPoint>` (curseur de marque, part du curseur du shell) : ←↑→↓ déplacent,
    Maj+flèches étendent, ⌥/Ctrl+←→ par mot (`WORD_SEPARATORS`), Début / Fin de ligne, PgPréc / PgSuiv par écran
    (la vue suit), Entrée ou ⌘C / Ctrl+Maj+C copie et sort, Échap sort. Aucune touche n'atteint le shell en mode
    marque ; un frame qui décale l'écran décale la marque comme la sélection.
  - Curseur de marque peint en bloc creux de la couleur du curseur ; libellé accessible « Sélection au clavier ».

- [ ] **Step 1 : tests rouges** : `#[gpui::test] mark_mode_extends_and_copies` (« bonjour monde », marque au début,
  Maj+→ ×7, Entrée → presse-papiers « bonjour », mode quitté) ; `mark_mode_keys_never_reach_shell` ;
  `mark_mode_word_jump` ; `every_command_has_label_and_category` (16) ; `defaults_cover_spec_table` (deux lignes).
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « terminal : sélection au clavier ».

### Task 7 : recherche dans le terminal

**Files :** Create `crates/nyris-app/src/terminal/search.rs`, `crates/nyris-daemon/src/terminals/search.rs` ; Modify
`proto/nyris/v1/{daemon.proto,terminal.proto}`, `crates/nyris-daemon/{Cargo.toml,src/server.rs,src/terminals/mod.rs,src/terminals/session.rs}`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-app/src/terminal/{mod.rs,view.rs,element.rs,model.rs,link.rs}`,
`crates/nyris-app/src/{commands.rs,keymap/defaults.rs}`.

**Interfaces :**
- Consumes : `Read` (session.rs, servi entre deux blocs comme `Scrollback`), `nyris_protocol::term::logical_lines`,
  `Emulator::{scrollback_rows, visible_rows, lines_pushed}`, `ScreenModel`, `Outbound`, `Inbound`.
- Produces :
  - Proto : `TerminalSearch { string terminal_id = 1; string query = 2; bool regex = 3; bool case_sensitive = 4; uint32 max = 5; }`
    (`Request` 19) ; `SearchResult { repeated SearchMatch matches = 1; bool truncated = 2; uint64 epoch = 3; }`
    (`Response` 11) ; `SearchMatch { uint64 start_line = 1; uint32 start_col = 2; uint64 end_line = 3; uint32 end_col = 4; }`
    — lignes absolues (ligne `L` = nombre de lignes entrées dans l'historique avant elle ; écran : `lines_pushed + i`),
    fin exclusive, rangées `wrapped` recollées (une correspondance peut couvrir deux rangées).
  - Démon : `Read::Search(Query, oneshot::Sender<Result<v1::SearchResult, String>>)` ; `regex::Regex` (motif échappé
    par `regex::escape` hors mode regex, `(?i)` sans casse) ; `max` borné à 1000 ; motif invalide → erreur
    `bad_request` avec le message de `regex`.
  - `Connection::terminal_search(&self, id: &str, query: &str, regex: bool, case_sensitive: bool)
    -> Result<v1::SearchResult, ClientError>` ; `Outbound::Search(SearchQuery)`, `Inbound::Search(Result<v1::SearchResult, String>)`.
  - `ScreenModel::lines_pushed(&self) -> u64`, `ScreenModel::epoch(&self) -> u64`, `ScreenModel::scroll_to_line(&mut self,
    abs: u64) -> Option<FetchRequest>` (ligne absolue amenée au centre de la vue).
  - `SearchBar` (entité) : `InputState` gpui-kit, bascules « Aa » (casse) et « .* » (regex) avec libellés
    accessibles, état « 3/17 », « Aucun résultat », « 1000+ » quand `truncated` (Orca `TerminalSearch.tsx`), en haut à
    droite du panneau, 340 px ; requête envoyée 100 ms après la dernière frappe ; relancée sur nouvelle époque ou
    300 ms après de la sortie neuve tant que la barre est ouverte ; correspondances d'une autre époque jetées.
  - Peinture (Orca `terminal-search-options.ts`) : fond `#5c4a00` ; active fond `#c4580e`, bord `#ffcf6b`.
  - Actions (catégorie Terminal, **19**) : `TerminalFind` « Rechercher dans le terminal » (`cmd-f` / `ctrl-shift-f`,
    contexte `Terminal` ; Orca `definitions-core-3.ts:286`), `TerminalFindNext` « Résultat suivant »,
    `TerminalFindPrevious` « Résultat précédent » (contexte `TerminalSearch` : `enter`, `shift-enter` ; macOS aussi
    `cmd-g`, `cmd-shift-g`). Échap ferme et rend le focus au terminal.

- [ ] **Step 1 : tests rouges** : démon `search.rs` `search_spans_wrapped_rows`, `search_caps_at_max`,
  `invalid_regex_is_bad_request` ; `terminals.rs` `search_finds_history_line` (`seq 1 3000`, recherche « 1234 » →
  ligne absolue cohérente avec `lines_pushed`) ; app `#[gpui::test] search_typing_never_reaches_shell` (taper « ls »
  dans la barre, puis coller par `secondary-v` → texte dans la barre, aucun `Outbound::Input`) ; `#[gpui::test] enter_moves_to_next_match_and_scrolls` ;
  `stale_epoch_matches_dropped` ; `every_command_has_label_and_category` (19) ; `defaults_cover_spec_table`.
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « terminal : recherche dans l'historique ».

### Task 8 : liens — URL détectées, liens OSC 8, menu d'actions

**Files :** Create `crates/nyris-app/src/terminal/hyperlink.rs` ; Modify `proto/nyris/v1/terminal.proto`,
`crates/nyris-protocol/src/term.rs`, `crates/nyris-term/src/snapshot.rs`, `crates/nyris-app/src/terminal/{mod.rs,view.rs,element.rs,mouse.rs}` ;
Test `crates/nyris-term/tests/roundtrip.rs`, `crates/nyris-daemon/tests/terminals.rs`.

**Interfaces :**
- Consumes : `encode_row` / `decode_row` (snapshot.rs, runs groupés par `(fg, bg, flags, underline)`), `Cell`,
  `cells(row)`, `cx.open_url`, `Popover` gpui-kit.
- Produces :
  - Proto : `Row { …; repeated string links = 3; }`, `StyleRun { …; optional uint32 link = 7; }` (index dans
    `Row.links`). `encode_row` groupe aussi par lien ; `decode_row` le rend ; instantané et restauration gardent les
    liens (cellules rejouées entre `ESC ] 8 ; ; uri ST` et `ESC ] 8 ; ; ST`). URI de plus de 2048 octets ignorée.
  - `nyris_protocol::term::Cell.link: Option<&str>`.
  - `hyperlink.rs` : `pub fn find_urls(line: &str) -> Vec<(Range<usize>, String)>` (règles d'Orca
    `src/shared/text/prose-url-boundary.ts` : schémas `http`, `https`, `file` ; exclus `\s"'*(){}|\\^<>\``, fin sans
    `"'*:,.!?{}|\\^~[]\`()<>`, parenthèses gardées seulement après `/`, `?` ou `#` et équilibrées ; longueur ≤ 2048,
    `src/shared/terminal/links/terminal-http-link-limits.ts`) ; `pub fn openable(uri: &str) -> bool` (http, https, file).
  - Vue (Orca `links/gestures/terminal-link-click-behavior.ts`, réglages du propriétaire : `linkClick` actions,
    `urlMiddleClick` open) : ⌘ (macOS) / Ctrl (ailleurs) + survol → soulignement et main ; ⌘/Ctrl-clic ouvre sans menu
    (même si le programme suit la souris) ; clic simple sans glisser et sans suivi de souris → menu « Ouvrir le lien »,
    « Copier le lien » avec la cible affichée ; clic milieu ouvre (prioritaire sur le collage de la sélection primaire
    de Linux, Task 9). Lien non ouvrable → seulement « Copier le lien ». Liens OSC 8 prioritaires sur les URL
    détectées.

- [ ] **Step 1 : tests rouges** : `hyperlink.rs` `find_urls_trims_trailing_punctuation` (« voir https://a.b/c. » →
  `https://a.b/c`), `find_urls_balances_parens` (`https://w.org/A_(b)` gardé, `(https://a.b)` sans la parenthèse),
  `url_longer_than_2048_ignored`, `link_scheme_allowlist` (`javascript:`, `ssh:`, `data:` refusés) ;
  `roundtrip.rs` `hyperlink_survives_roundtrip` ; `terminals.rs` `osc8_link_reaches_row` ;
  `view.rs` `#[gpui::test] cmd_click_opens_without_popover` (URL lue par `TestAppContext::opened_url`), `plain_click_shows_actions`,
  `middle_click_opens_link`.
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « terminal : liens cliquables et OSC 8 ».

### Task 9 : presse-papiers — OSC 52, copier à la sélection, clic droit, clic milieu, fichiers déposés

**Files :** Create `crates/nyris-app/src/terminal/context_menu.rs` ; Modify `proto/nyris/v1/terminal.proto`,
`crates/nyris-term/src/emulator.rs`, `crates/nyris-daemon/src/terminals/{session.rs,frames.rs,restore.rs,shell.rs}`,
`crates/nyris-app/src/terminal/{view.rs,clipboard.rs,link.rs}`, `crates/nyris-app/src/settings.rs`.

**Interfaces :**
- Consumes : `Events` d'`Emulator` (aujourd'hui `PtyWrite`, `ColorRequest`, `TextAreaSizeRequest`, `Bell`),
  `Emulator::take_bell` (modèle), `View`, `frames::push`, `Meta.pilot`, `shell::terminal_setting`,
  `paste_bytes`, `TerminalView::{copy, paste}`, `cx.{write_to_clipboard, read_from_primary, write_to_primary}`,
  `ExternalPaths`, `ClipboardEntry::Image`.
- Produces :
  - `pub struct EmulatorOptions { pub scrollback: usize, pub allow_osc52: bool }` (`Default` : 5000, vrai) ;
    `Emulator::new(cols: u16, rows: u16, opts: &EmulatorOptions)` et `Emulator::restore(snapshot: &Snapshot, opts:
    &EmulatorOptions)` remplacent le paramètre `scrollback` (appels du démon mis à jour ; J2c2 Task 5 y ajoute un
    champ). `Config.osc52` : `OnlyCopy` (lecture `?` jamais servie), `Disabled` si `allow_osc52` est faux. `Event::ClipboardStore(_, text)` capté ; `Emulator::take_clipboard(&mut self)
    -> Option<String>` (dernière écriture d'un bloc) ; texte de plus de 96 Kio (128 Kio de base64, Orca
    `src/shared/terminal/clipboard/osc52-clipboard.ts`) jeté et journalisé.
  - Restauration (journal rejoué, instantané) : `take_clipboard` vidé après le rejeu, comme la sonnerie.
  - Proto : `Frame { …; optional string clipboard = 17; }`. `View.clipboard: Option<(u64, Arc<str>)>` (numéro
    croissant) ; `frames.rs` ne le pose que dans le flux de la connexion pilote, à défaut dans chaque flux d'un client
    `Desktop` ; jamais dans un instantané.
  - App : `Frame.clipboard` → `cx.write_to_clipboard`. `TerminalSettings { …, copy_on_select: bool, right_click_paste: bool }`.
    Relâcher avec une sélection : sous Linux, `write_to_primary` toujours ; si `copy_on_select`, presse-papiers aussi.
  - Clic droit (programme sans suivi de souris, ou Maj tenue) : `right_click_paste` → coller ; sinon menu contextuel
    (Orca `context-menu/TerminalContextMenu.tsx`) : Copier, Coller, Tout sélectionner, Scinder à droite, Scinder vers
    le bas, Effacer, Réinitialiser (Task 11 et Task 13 y ajoutent leurs entrées).
  - Clic milieu sous Linux (hors lien) : colle `read_from_primary` par `paste_bytes`.
  - Dépôt de fichiers (`on_drop::<ExternalPaths>`) et image collée (presse-papiers sans texte, `ClipboardEntry::Image`
    écrite dans `std::env::temp_dir()/nyris-paste/<uuid>.<ext>`) : chemins cités (Unix : apostrophes, `'` → `'\''` ;
    Windows : guillemets doubles), séparés par une espace, envoyés comme un collage.

- [ ] **Step 1 : tests rouges** : `nyris-term` `osc52_store_captured`, `osc52_over_cap_dropped`,
  `osc52_query_ignored` ; démon `osc52_not_replayed_on_restore` (`persistence.rs`), `osc52_reaches_pilot_only`
  (deux clients attachés, pilote = celui qui a tapé), `osc52_disabled_by_setting` ; app
  `#[gpui::test] frame_clipboard_written`, `copy_on_select_off_by_default`, `right_click_menu_or_paste`
  (Windows : défaut colle ; macOS : menu), `dropped_paths_are_quoted`, `pasted_image_becomes_path`,
  `#[cfg(target_os = "linux")] middle_click_pastes_primary`.
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « terminal : OSC 52, copier à la sélection, menu contextuel, fichiers déposés ».

### Task 10 : confirmation de fermeture d'un terminal occupé

**Files :** Create `crates/nyris-app/src/terminal/close_guard.rs` ; Modify `proto/nyris/v1/{daemon.proto,terminal.proto}`,
`crates/nyris-daemon/src/{server.rs,terminals/mod.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-app/src/{workspace.rs,settings.rs}`.

**Interfaces :**
- Consumes : `Terminals::inspect_cwds` (Inspect du pty-host → pid du groupe au premier plan), `Meta { pid, last_phase }`,
  `Workspace::close_active`, `AlertDialog` / `Checkbox` gpui-kit, `menus::save_settings`.
- Produces :
  - Proto : `TerminalProbe { string terminal_id = 1; }` (`Request` 20) ; `Probe { ProbeState state = 1; }`
    (`Response` 12), `enum ProbeState { PROBE_STATE_UNKNOWN = 0; PROBE_STATE_IDLE = 1; PROBE_STATE_BUSY = 2; }`.
  - Démon : sorti → `IDLE` ; capacité `pty.inspect.v1` et groupe au premier plan ≠ pid du shell → `BUSY`, égal →
    `IDLE` ; sinon dernier repère OSC 133 : C → `BUSY`, A ou B → `IDLE` ; sinon `UNKNOWN`.
  - `Connection::terminal_probe(&self, id: &str) -> Result<v1::ProbeState, ClientError>`.
  - `close_guard.rs` : `ClosePane` sur un terminal → sonde (délai 4 s, Orca `terminal-close-ptys.ts`
    `RUNNING_CLOSE_PROBE_TIMEOUT_MS`) ; `BUSY`, `UNKNOWN` ou délai dépassé → dialogue « Un programme tourne dans ce
    terminal. Le fermer l'arrêtera. » [Fermer quand même] [Annuler] + case « Ne plus demander » (Orca
    `layout/close/RunningTerminalCloseDialogSurface.tsx`) ; `IDLE` → fermé sans dialogue. Réglage
    `terminal.confirm_close_running` (défaut vrai) ; faux → jamais de sonde. Case cochée → écrit faux.
  - Fermer la fenêtre ou quitter ne demande rien : les terminaux survivent (spec §2).

- [ ] **Step 1 : tests rouges** : démon `#[cfg(unix)] probe_reports_busy_foreground` (`sleep 30` → `BUSY` ; à
  l'invite → `IDLE`) ; app `#[gpui::test] close_busy_pane_asks`, `close_idle_pane_no_dialog`, `probe_timeout_asks`
  (sonde qui ne répond pas, horloge avancée de 4 s), `dont_ask_again_saves_setting` (`settings.json` temporaire,
  autres clés gardées).
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « terminal : confirmation avant de fermer un programme en cours ».

### Task 11 : titres de panneau, focus qui suit la souris, sonnerie visuelle

**Files :** Modify `crates/nyris-runtime/src/layout.rs`, `crates/nyris-app/src/{workspace.rs,commands.rs,settings.rs}`,
`crates/nyris-app/src/terminal/{view.rs,context_menu.rs}`.

**Interfaces :**
- Consumes : `Node::Pane { extra }`, `sanitize_title`, `Workspace::{active_title, render_node, on_event}`,
  `Kind::TerminalBell`, `TerminalSettings`.
- Produces :
  - `Node::pane_title(&self, terminal: &str) -> Option<&str>`, `Node::set_pane_title(&mut self, terminal: &str,
    title: Option<String>) -> bool` (clé `"title"` de `extra` ; vide ou inchangé après `trim` → retirée, Orca
    `titles/use-pane-title-rename-actions.ts` ; 128 caractères au plus, passé par `sanitize_title`).
  - En-tête de panneau (22 px) quand l'arbre a au moins deux panneaux : titre personnalisé, sinon titre du programme
    (OSC), sinon nom du dossier courant. Titre de la fenêtre : titre personnalisé d'abord.
  - Actions (catégorie Terminal, **21**) : `RenamePane` « Renommer le panneau… » et `ClearPaneTitle` « Effacer le titre
    du panneau », sans raccourci (Orca `definitions-core-4.ts:32`, `:99`) ; aussi au menu contextuel. Renommer : champ
    dans l'en-tête (affiché le temps du renommage s'il n'y a qu'un panneau), Entrée enregistre (disposition écrite),
    Échap annule.
  - `TerminalSettings.focus_follows_mouse` (défaut faux) : survol d'un autre panneau → focus, sauf bouton tenu,
    fenêtre inactive ou champ de texte focalisé.
  - Sonnerie : `TerminalBell` → bord du panneau à la couleur d'accent du thème 1,5 s (durée du flash de bord d'Orca,
    `input/focus/focused-pane-rim-flash.ts`), au plus une fois par seconde, sans son.

- [ ] **Step 1 : tests rouges** : `layout.rs` `pane_title_set_trim_and_clear` ; `workspace.rs`
  `#[gpui::test] rename_typing_never_reaches_shell` (frappe et `secondary-v` dans le champ → aucun `Outbound::Input`), `rename_saves_title_in_layout` (relu après rechargement),
  `window_title_prefers_custom_title`, `focus_follows_mouse_off_by_default`, `hover_focuses_when_enabled`,
  `bell_flashes_pane_rim`, `bell_throttled` ; `every_command_has_label_and_category` (21).
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « terminal : titres de panneau, focus qui suit la souris, sonnerie visuelle ».

### Task 12 : protocole clavier kitty

**Files :** Modify `third_party/alacritty_terminal/src/term/mod.rs`, `third_party/alacritty_terminal/PATCHES.md`,
`proto/nyris/v1/terminal.proto`, `crates/nyris-protocol/src/term.rs`, `crates/nyris-term/src/{emulator.rs,snapshot.rs}`,
`crates/nyris-app/src/terminal/{keys.rs,view.rs}` ; Test `crates/nyris-term/tests/{bits.rs,roundtrip.rs}`.

**Interfaces :**
- Consumes : `Term::push_keyboard_mode` (bogue amont : retire de `title_stack` au lieu de `keyboard_mode_stack`,
  `term/mod.rs:1308`), `keyboard_mode_stack` / `inactive_keyboard_mode_stack`, `Emulator::modes`, `snapshot::apply`,
  `KeyEncodeCtx`, `encode`, `KeyDownEvent.is_held`, `KeyUpEvent`.
- Produces :
  - Correctif vendu (`nyris-patch`) : `push_keyboard_mode` retire du bas de `keyboard_mode_stack` ;
    `Term::keyboard_mode_stacks(&self) -> (Vec<u8>, Vec<u8>)` et `Term::set_keyboard_mode_stacks(&mut self, active:
    &[u8], inactive: &[u8])` (mode courant recalculé).
  - `Emulator::new` pose `Config.kitty_keyboard = true`. Instantané : `TerminalSnapshot { …; repeated uint32
    keyboard_modes = 17; repeated uint32 inactive_keyboard_modes = 18; }`, rendus à la restauration.
  - `nyris_protocol::term::modes` : `DISAMBIGUATE_ESC_CODES` (1 << 18), `REPORT_EVENT_TYPES` (1 << 19),
    `REPORT_ALTERNATE_KEYS` (1 << 20), `REPORT_ALL_KEYS_AS_ESC` (1 << 21), `REPORT_ASSOCIATED_TEXT` (1 << 22).
  - `KeyEncodeCtx { …, kitty: u8 }` (drapeaux kitty 1, 2, 4, 8, 16 tirés de `modes`) ; `encode` produit `CSI code ;
    mods [: type] u` selon https://sw.kovidgoyal.net/kitty/keyboard-protocol/ (codes des touches de fonction et du pavé
    numérique : Orca `src/renderer/src/components/terminal-pane/input/keyboard/terminal-kitty-csi-u-encoding.ts`) ;
    `kitty == 0` → codage J2b inchangé. `is_held` → type 2 (répétition) si `REPORT_EVENT_TYPES` ; `on_key_up` → type 3
    seulement avec ce drapeau. Avec `REPORT_ALL_KEYS_AS_ESC`, les touches imprimables passent par `encode` et plus par
    le texte validé ; la composition IME reste sur le gestionnaire d'entrée.
  - Report 27 : `held_key_repeats` remplacé par `held_key_reaches_shell_each_time` (deux `KeyDownEvent { is_held: true }`
    → deux envois).

- [ ] **Step 1 : tests rouges** : `bits.rs` `mode_bits_match_alacritty` (cinq bits ajoutés) ; `roundtrip.rs`
  `kitty_flags_survive_restore` (`\e[>1u` → instantané → restauré → `\e[?u` répond `\e[?1u`),
  `push_keyboard_mode_overflow_keeps_titles` ; `keys.rs` `kitty_encode_table` (Échap, Ctrl+a, Alt+Maj+a, Entrée,
  F5, flèches, pavé numérique, avec et sans `REPORT_ALL_KEYS_AS_ESC`), `kitty_off_keeps_legacy`,
  `kitty_release_only_with_event_types` ; `view.rs` `#[gpui::test] held_key_reaches_shell_each_time`.
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « terminal : protocole clavier kitty ».

### Task 13 : commandes rapides (liste globale)

**Files :** Create `crates/nyris-app/src/terminal/quick_commands.rs` ; Modify `crates/nyris-app/src/{settings.rs,commands.rs,workspace.rs}`,
`crates/nyris-app/src/terminal/{mod.rs,context_menu.rs}`.

**Interfaces :**
- Consumes : `Settings { rest }`, `PopupMenu` gpui-kit, `TerminalView::send`, `OpenSettings`.
- Produces :
  - Réglage racine `quick_commands: [{ "label": String, "command": String, "append_enter": bool }]`, défaut `[]`
    (Orca `src/shared/terminal/quick-commands/terminal-quick-commands.ts:17`) ; libellé ≤ 80, commande ≤ 4000
    caractères (l. 11–14) ; entrée invalide ou trop longue ignorée avec un toast.
  - `pub struct QuickCommand { pub label: String, pub command: String, pub append_enter: bool }` ;
    `pub fn quick_commands(settings: &Settings) -> (Vec<QuickCommand>, Vec<String>)` ; `pub fn input_bytes(cmd:
    &QuickCommand) -> Vec<u8>` : lignes multiples coupées, vides retirées, jointes par `"; "` (l. 238–252), puis `\r` si
    `append_enter` (l. 230).
  - Action `OpenQuickCommands` « Commandes rapides… » (catégorie Terminal, **22**, sans raccourci) : menu ancré en haut
    du panneau actif ; liste vide → entrée « Aucune commande rapide — modifier les réglages » (ouvre `settings.json`).
    Aussi en sous-menu du menu contextuel (Orca `quick-commands/TerminalQuickCommandsSubmenu.tsx`). Envoi brut par la
    file d'entrée du panneau, puis focus au terminal.

- [ ] **Step 1 : tests rouges** : `quick_command_multiline_joined`, `quick_command_append_enter`,
  `quick_command_limits_enforced` ; `#[gpui::test] quick_command_sent_to_active_pane` ;
  `every_command_has_label_and_category` (22).
- [ ] **Step 2-4 :** rouge, implémenter, verts + clippy + fmt.
- [ ] **Step 5 :** commit « terminal : commandes rapides ».

### Task 14 : vérification, AZERTY, documentation de J2c1

**Files :** Modify `crates/nyris-app/src/keymap/defaults.rs` (si besoin), `docs/features.md`,
`docs/superpowers/specs/2026-12-18-j2-terminal-design.md` (§8), `THIRD_PARTY_NOTICES.md`.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces : documentation à jour ; liaisons AZERTY de repli si la vérification les demande.

- [ ] **Step 1 :** `cargo tree -p nyris-app -i alacritty_terminal` échoue ; suite complète `--workspace`, clippy, fmt.
- [ ] **Step 2 : vérification manuelle** (Mac AZERTY du propriétaire, `NYRIS_HOME` temporaire, une seule app arrêtée
  par PID ; résultats dans le rapport) : ⌘F puis Entrée / ⇧Entrée / Échap ; lien d'une sortie `gh pr view --web`
  (⌘-clic, clic, clic milieu) ; `printf '\e]8;;https://example.com\e\\lien\e]8;;\e\\\n'` ; OSC 52 depuis vim
  (`"+y` dans tmux avec `set-clipboard on`) ; ⌘⇧M puis sélection et Entrée ; fermer un panneau qui fait `sleep 60` ;
  renommer un panneau, quitter, rouvrir ; Claude Code et `nvim` avec le protocole kitty (Maj+Entrée, Ctrl+Entrée) ;
  dépôt d'un fichier du Finder ; capture d'écran collée dans Claude Code ; **⌘0 et ⌘+** (report 29).
- [ ] **Step 3 : conditionnel (report 29)** : si ⌘0 (⌘⇧à) ou ⌘+ ne répondent pas, ajouter dans `default_bindings`
  macOS `cmd-à` → `FontSizeReset` et `cmd-shift-=` → `FontSizeIncrease` (contrôlés par `no_dead_keys_in_defaults`,
  ligne ajoutée à `defaults_cover_spec_table`). S'ils répondent, rien.
- [ ] **Step 4 :** `docs/features.md` : cocher recherche, liens (navigateur système), OSC 52 / copier à la sélection /
  clic droit / clic milieu, fichiers déposés et images collées → chemins, protocole kitty, confirmation de fermeture,
  titres renommables, focus qui suit la souris, commandes rapides (liste globale) ; noter les déplacements des
  « Décisions du planificateur » (images inline, JIS ¥, aide presse-papiers Wayland, dialogue quitter-et-arrêter,
  commandes rapides de type invite d'agent) ; spec §8 complété avec les mêmes raisons ; notices Orca complètes.
- [ ] **Step 5 :** commit « terminal : vérification et documentation de J2c1 ».

---

## Reports : où ils vont

### `docs/superpowers/specs/j2c-reports-de-j2b.md`

| # | Report | Sort |
|---|---|---|
| 1 | « Le shell n'a pas démarré » : Entrée réattend 8 s, le démon ne réessaie qu'au `List` suivant | Task 1 (relance immédiate) |
| 2 | Panneaux connus à pid 0 non attendus après reconnexion | Task 3 |
| 3 | Connexion coupée pendant l'attente → « relance impossible » | Task 3 |
| 4 | Bouton Réessayer manuel | Task 3 (reconnexion automatique) |
| 5 | `output_unsaved` remis à faux avant l'écriture | Task 1 |
| 6 | Lecture de l'historique pour une grosse sortie | Task 1 |
| 7 | Restauration avec historique plus court non testée | Task 1 |
| 8 | Shell sans intégration : `exit` nu sort en 1, le bandeau reste | **Écarté** : comportement correct du shell (`exit` rend le dernier statut) ; le bandeau montre le code, Entrée relance |
| 9 | `term new` de la CLI peut écraser l'écriture de l'app | Task 2 |
| 10 | Fermer un terminal sorti en 0 peut tuer le shell qu'un autre client vient de relancer | Task 2 |
| 11 | Fermeture et chargement croisés : le panneau fermé peut revenir | **Écarté** : se répare seul par `Forgotten` ; la version de Task 2 réduit encore la fenêtre |
| 12 | `Failed` jette les octets en attente sur une erreur de validation | Task 3 |
| 13 | Erreur d'effacement / réinitialisation autre que `busy` jette les octets | Task 3 |
| 14 | `unpack_color` inconnu → `Named(65535)` | Task 4 |
| 15 | Page d'historique en échec attend l'instantané suivant | Task 4 |
| 16 | Soulignements double, pointillé, tirets peints simples | Task 4 |
| 17 | Pas de face italique 500 | Task 4 |
| 18 | Réglages hors bornes ramenés en silence | Task 4 |
| 19 | Pas de demi-cellule, glisser d'une cellule ne sélectionne rien | Task 5 |
| 20 | Clic d'activation de fenêtre transmis au programme | Task 5 |
| 21 | Vue remontée : rapports souris en rangées de vue | Task 5 |
| 22 | Rafale plus haute que l'écran efface la sélection | Task 5 |
| 23 | Mouvement au-dessus d'un autre panneau envoie le code 35 | Task 5 |
| 24 | Forme du pointeur changée au repaint suivant | Task 5 |
| 25 | Remise à zéro de l'historique pendant la copie de « Tout sélectionner » | Task 5 |
| 26 | VoiceOver : texte reconstruit à chaque frame | Task 4 |
| 27 | `held_key_repeats` vérifie une constante | Task 12 |
| 28 | Tests instables sous charge (`client.rs:131`, `persistence.rs:388`) | Task 1 |
| 29 | AZERTY : ⌘0 / ⌘+ | Task 14 (conditionnel) |

### J2a (`progress.md`), J2b (`progress.md`), spec §7 et marqueurs du code

| Report | Sort |
|---|---|
| Sélection au clavier (J2b F19, spec §7) | Task 6 |
| Couleur de soulignement SGR 58 (J2b F13) | Déjà fait (`element.rs`, `underline_color`) ; gardé par Task 4 |
| Liens OSC 8, titres renommables, focus qui suit la souris, sonnerie visuelle, défilement pendant le glisser (J2b, décision 13) | Tasks 8, 11, 5 |
| Bogue amont `push_keyboard_mode` qui touche `title_stack` (J2a l. 62) | Task 12 |
| Panique de l'émulateur puis kill : terminal non récolté (J2a, mineur) | Task 1 (test ; rien si déjà vert) |
| M5 `restore_all` bloquant, M7 arbre de processus, M9 boîte d'envoi du pty-host, tampon OSC de `vte`, `PSEUDOCONSOLE_INHERIT_CURSOR`, orphelins des tests Windows, PID réutilisé, sauts de ligne CRLF, `%ComSpec% /c` (`session.rs:494`), en-tête de `windows_conpty.rs`, pty-host sans journal | J2c2 (tableau du plan J2c2) |
| Plafond de terminaux, nettoyage des descendants, Windows, imports, palette externe, terminal flottant, fenêtre autonome, stationnement, plafonds Linux, ConPTY de repli, mode administrateur, OpenVSX (spec §7) | J2c2 (tâche ou déplacement motivé dans ses décisions) |

## Décisions du planificateur

1. **J2c coupé en J2c1 (14 tâches) et J2c2 (11 tâches)** : 25 tâches dépassent la taille d'un plan relu ; le quotidien
   d'abord, les plateformes et imports ensuite.
2. **Recherche dans le démon** (`TerminalSearch`, nommé par la spec §5.2) : l'app n'a que des pages d'historique.
3. **Correspondances en lignes absolues avec époque**, jetées à chaque nouvelle époque ; au plus 1000, puis « 1000+ »
   (affichage d'Orca).
4. **Sélection au clavier par un mode marque** (⌘⇧M / Ctrl+Maj+M, comme Windows Terminal) : Maj+flèches restent aux
   programmes (vim, Claude Code).
5. **Liens : URL seulement** (`http`, `https`, `file`) ; chemins de fichiers cliquables en J9 (éditeur) ; navigateur
   système (spec §8 : navigateur de Nyris en J12).
6. **Gestes des liens repris des réglages Orca du propriétaire** : ⌘/Ctrl-clic ouvre, clic simple montre les actions,
   clic milieu ouvre (prioritaire sur le collage primaire de Linux).
7. **OSC 8 porté par rangée** (`Row.links` + `StyleRun.link`) : une URI par lien, pas par cellule.
8. **OSC 52 : copie seulement**, bornée à 128 Kio de base64 (Orca), remise au seul flux pilote par `Frame.clipboard`,
   jamais à la restauration ; `allow_osc52` vrai (Orca, et réglage du propriétaire).
9. **Défauts du presse-papiers d'Orca** : copier à la sélection désactivé, collage au clic droit sous Windows seulement
   (menu contextuel ailleurs), collage primaire au clic milieu sous Linux seulement.
10. **Fichiers déposés et images collées deviennent des chemins cités** (images écrites dans `nyris-paste/` du dossier
    temporaire) : utile tout de suite à Claude Code, sans rendu d'image.
11. **Confirmation de fermeture activée par défaut** (spec §5.5, défaut d'Orca) bien que le propriétaire l'ait coupée
    dans Orca ; « Ne plus demander » la coupe en un clic.
12. **« Occupé » = groupe au premier plan ≠ shell**, à défaut repère OSC 133 C, sinon inconnu → on demande ; sonde de
    4 s (Orca).
13. **Quitter ou fermer la fenêtre ne demande rien** et le dialogue « quitter et arrêter toutes les sessions » d'Orca
    est écarté : les terminaux de Nyris survivent à l'app par conception ; `nyris daemon stop` reste là.
14. **Titres de panneau dans la disposition** (`extra.title`) : partagés avec la CLI, gardés au redémarrage, sans
    table nouvelle ; en-tête affiché seulement à partir de deux panneaux.
15. **Focus qui suit la souris désactivé par défaut** (Orca, réglage du propriétaire).
16. **Sonnerie visuelle seulement** (bord du panneau 1,5 s, une fois par seconde au plus), sans réglage ; les
    notifications système viennent avec l'attention des agents (J6).
17. **Protocole clavier kitty activé dans le démon**, piles des modes dans l'instantané (sinon une relance du démon
    perd le mode d'un `nvim` ouvert), bogue amont corrigé par correctif vendu.
18. **JIS ¥ → backslash déplacé au backlog après J2** : GPUI 0.3 ne donne pas la touche physique (`IntlYen`), qu'Orca
    exige pour ne pas réécrire un ¥ voulu ; défaut d'Orca désactivé, clavier du propriétaire AZERTY.
19. **Disposition versionnée (comparer-et-écrire)** plutôt qu'un verrou : la CLI réessaie 3 fois, l'app recharge et
    réconcilie.
20. **Fermeture d'un terminal sorti en 0 conditionnelle** (`only_if_exited`) : un autre client peut l'avoir relancé.
21. **Reconnexion automatique de l'app** de 500 ms à 10 s (valeurs du démon vers le pty-host).
22. **Vue remontée : la souris sélectionne localement**, aucun rapport au programme (comme iTerm2).
23. **Commandes rapides globales dans `settings.json`**, sans fenêtre d'édition (réglages par fichier jusqu'à J14,
    décision 9 de J2b) ; le type « invite d'agent » d'Orca va en J6 (agents).
24. **Images inline (sixel / iTerm / kitty) déplacées au backlog après J2** : ni `alacritty_terminal` 0.26 ni `vte`
    n'ont de modèle graphique ; il faudrait analyser DCS / APC, placer les images dans la grille et les transporter ;
    rien de l'usage du propriétaire n'en émet.
25. **Aide presse-papiers Wayland / X11 d'Orca écartée** : elle contourne un bogue d'Electron (#54645,
    `native/wayland-clipboard/README.md`) ; GPUI parle à Wayland et X11 directement. Vérifié à la main sous Linux en
    J2c2 Task 11.
26. **Réglages hors bornes signalés par un toast** (report 18), toujours ramenés dans les bornes.
