# J14t — Barre des menus, attention, énergie : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** voie de parité, paire **(J14p ∥ J14t)**, après **(J14n ∥ J14o)**. J14t (8 tâches) part de `j3-projets`
**après la fusion de J14h** et de J4 (historique, stationnement des onglets, élément « Ressources »), J5e (espace des
worktrees), J6c (attention, notifications, `caffeinate`, élément « Éveillé »). Il tourne en parallèle de J14p ; le
second fusionné garde les lignes des deux. Numéros, codes, portées et **Global Constraints** de base :
`2026-12-24-j14a-empaquetage-signature.md`.

**Goal :**
- Une icône dans la barre des menus (macOS), la zone de notification (Windows) ou la barre d'état (Linux) montre le
  nombre d'agents qui ont besoin de vous et ouvre un menu ; Nyris peut s'y réduire.
- La page Notifications dit si le système autorise les notifications de Nyris et ouvre ses réglages.
- Chaque catégorie d'avis a son son, livré ou choisi par l'utilisateur.
- Linux reçoit le badge du lanceur ; macOS le balayage à deux doigts dans l'historique des espaces.
- La machine reste éveillée pendant que les agents travaillent sous Linux et Windows aussi, capot fermé sous Linux sur
  option.
- Trois profils d'activité de fond règlent la scrutation du démon selon la batterie.
- Des avis de performance et un gestionnaire de ressources montrent processeur et mémoire par espace, terminal et
  agent, avec « Arrêter ».
- Un petit animal, désactivé par défaut, réagit à l'état des agents.

**Architecture :**
- **Runtime** : `crates/nyris-runtime/src/procs.rs` : table des processus (PID, parent, instant de départ, temps
  processeur, mémoire résidente), extraite de `crates/nyris-pty-host/src/process_tree.rs` qui la réimporte. Le
  protocole du pty-host ne change pas (aucune retenue de J14b).
- **Démon** : `crates/nyris-daemon/src/power/{mod.rs,source.rs,profile.rs,sleep.rs}`, `crates/nyris-daemon/src/
  agents/awake.rs` (J6c, Linux et Windows ajoutés), `crates/nyris-daemon/src/resources.rs`,
  `crates/nyris-daemon/src/perf_notices.rs`.
- **App** : `crates/nyris-app/src/tray/{mod.rs,macos.rs,windows.rs,linux.rs}`, `crates/nyris-app/src/
  notify_state.rs`, `crates/nyris-app/src/sounds/{mod.rs,wav.rs}`, `crates/nyris-app/src/launcher_badge.rs`,
  `crates/nyris-app/src/swipe.rs`, `crates/nyris-app/src/resources_page.rs`, `crates/nyris-app/src/pet/{mod.rs,
  sheet.rs}`, sons livrés dans `crates/nyris-app/assets/sounds/`, feuilles dans `crates/nyris-app/assets/pet/`.
- **Contrat** : section `// J14t` à la fin de `proto/nyris/v1/agent.proto` (J6c).

**Tech Stack :** Rust 1.100.1. **Aucun crate neuf.** Déjà au lock : `objc2`, `objc2-app-kit` (`NSStatusItem`,
`NSSound`, `NSEvent`), `windows` (`Shell_NotifyIconW`, `PlaySoundW`, `SetThreadExecutionState`,
`GetSystemPowerStatus`, `PowerRegisterSuspendResumeNotification`, notifications WinRT), `zbus` (StatusNotifierItem,
`dbusmenu`, `LauncherEntry`, `logind`), `libc`, `png` (relevé au Step 0 de T8 ; sinon le décodeur d'images de gpui).
Outils du système : `systemd-inhibit`, `pmset`, `canberra-gtk-play` s'il existe.

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) : §5.27 en
entier, §5.32, §5.33 (animal ignoré par les lecteurs d'écran), §7 J14t, §8.1 l. 820, 826, §8.2 J4 (l. 187, geste),
J6 (l. 304, 337, 340, 341, 346–348), J12 (l. 729, 731). Plans amont : J6c (`attention/`, `notify.rs`, `dock.rs`,
`agents/awake.rs`, sourdine), J4d (`history.rs`, `status_bar.rs`), J4a (`memory.rs`, stationnement), J5e
(`upkeep/`), J14b (`daemon restart`), J14i (rapport : effacement du cache du coffre à la mise en veille), J14p en parallèle
(`policy::load()`, `Policy`, `profiles::home_for`).

**Sources (MIT) :** Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca` : `src/main/tray/`,
`native/menu-bar-macos/` (balayage, état des notifications), `native/linux-launcher-badge/`,
`src/main/notifications/` (sons par catégorie), `src/main/power/` (`linux-lid-sleep-assertion.ts`,
`windows-power-request.ts`, `system-power-lifecycle.ts`), `src/main/perf-notices/`, `src/main/memory/`,
`src/renderer/src/components/pet/`. T3Code (MIT, d'après `docs/features.md`) : profils d'activité de fond. Aucun code
GPL lu.

**Écart avec la spec §7 :** aucun dans l'ordre (huit tâches). Précisions :
- **Table des processus dans `nyris-runtime`.** Le gestionnaire de ressources a besoin de la même table que la
  fermeture d'arbre du pty-host. Elle passe dans le runtime ; le démon la lit lui-même (même utilisateur, même
  machine). Aucune requête neuve vers le pty-host.
- **Crochet de mise en veille** (report de J14i) : `power/sleep.rs` (T5) l'apporte et efface le cache du coffre.
- **Sons livrés** : tonalités générées par `scripts/gen-sounds.py` (sinus, enveloppes), sous la licence du dépôt ;
  aucun son tiers.

## Numéros (bloc de J14t dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 792 `power_state` (READ), 793 `power_op` (LOCAL_ONLY), 794 `resources_list` (READ), 795 `process_stop` (HUMAN_GESTURE), 796 `perf_notices` (READ), 797 `perf_notice_act` (HUMAN_GESTURE) | — |
| `Response` | 379 `power_state`, 380 `resources`, 381 `perf_notices` | — |
| `Event` | 150 `power_changed`, 151 `perf_notices_changed` | — |
| Champs ajoutés (J0–J13) | aucun | 590…599 |
| Migration | aucune (`daemon_settings`) | — |

Capacité : `power.v1` (`CAP_POWER`). Codes (sortie 1) : `process_gone`, `process_not_ours`, `inhibit_unavailable`,
`perf_notice_stale`. Ils s'ajoutent à `exit_for`.

## Global Constraints

Toutes celles de J14a, et en plus :
- **Réglages verrouillables** : « Activité de fond », « Capot fermé », « Réduire dans la barre des menus », sons et
  compagnon sont des clés de `policy::load()` (J14p) ; verrouillée, la page la montre grisée avec sa source et
  `PowerOp` la refuse (`policy_locked`). `<NYRIS_HOME>` se lit `profiles::home_for(profil servi)`.
  J14p tourne en parallèle : le **second fusionné** des deux branche ces clés sur `policy::load()` et les chemins sur
  `profiles::home_for`, et active `power_setting_locked` (marqué `#[ignore]` tant que `policy` manque).
- **Gestes humains** : arrêter un processus, agir sur un avis (libérer, nettoyer). Confirmés par `ConfirmHuman` en
  local, `HumanProof` à distance ; terminal marqué → 3.
- **« Arrêter » ne vise qu'un processus de Nyris** : descendant d'un shell du pty-host, enfant du démon, ou agent ; un
  PID réattribué n'est jamais tué (identité PID + instant de départ, comme `process_tree.rs`).
- **Une automatisation planifiée n'est jamais sautée** par un profil d'activité : seules les scrutations s'espacent.
- **Rien ne tourne en boucle serrée** : état d'alimentation relu toutes les 60 s et au réveil ; table des processus
  relue toutes les 2 s seulement tant que la page Ressources est visible ; avis recalculés toutes les 10 min.
- **Animal et images décoratives ignorés des lecteurs d'écran** ; « réduire les animations » respecté partout
  (animal figé, niveau du son sans animation).
- Textes en français, direction Atelier, accent `#e0a458` ; l'icône de barre des menus est monochrome (gabarit macOS)
  avec la pastille d'attention à l'accent.

## Review Focus

1. **« Arrêter » qui tue le mauvais processus.** PID réutilisé entre l'affichage et le clic, processus d'un autre
   utilisateur, processus hors de Nyris : refus (`process_gone`, `process_not_ours`). → T7
   (`stop_pid_reused_refused`, `stop_foreign_refused`).
2. **Un inhibiteur de veille qui survit.** Démon tué, agents finis, réglage coupé : `systemd-inhibit` ne reste pas,
   `SetThreadExecutionState` est rendu. → T5 (`inhibitor_released_on_idle`, `inhibitor_child_dies_with_daemon`).
3. **Un profil qui fait sauter une automatisation.** Économie sur batterie, automatisation planifiée à 9 h : elle
   tourne à 9 h ; seules les scrutations sont espacées. → T6 (`schedule_never_skipped`).
4. **Un son d'utilisateur hostile.** Fichier de 50 Mio renommé `.wav`, AIFF de 10 s, en-tête menteur : refusé à
   l'import, jamais lu. → T3 (`user_sound_validated`).
5. **Le balayage qui vole un défilement horizontal.** Défilement dans un diff ou un éditeur large : aucune navigation
   ; balayage franc ailleurs : un pas d'historique, jamais deux. → T4 (`swipe_ignored_over_hscroll`,
   `swipe_one_step_per_gesture`).

---

### Task 1 : contrat `power.v1`

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14t T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14t' crates/nyris-cli/tests/app_only.txt` vaut 0.
>
> **Amendement (pré-vol J14, C2)** : les lignes de portée vont dans la table unique `sensitive_requests_classified`
> (J11a1, règle de J14a) ; le nom `j14x_requests_classified` du plan n'est que le filtre `cargo test` de ces lignes.
>
> **Amendement (pré-vol J14, C14)** : règle symétrique écrite aussi dans J14p : le second fusionné branche les clés
> sur `policy::load()`.

**Files :** Modify `proto/nyris/v1/{agent.proto,daemon.proto}`, `crates/nyris-daemon/src/server.rs`,
`crates/nyris-cli/src/output.rs` ; Test : tests de `nyris-protocol`.

**Interfaces :**
- Consumes : table de J14a ; `(nyris.scope)`.
- Produces (section `// J14t` d'`agent.proto`) :
  - `enum ActivityProfile { ACTIVITY_PROFILE_UNSPECIFIED = 0; PERFORMANCE = 1; BALANCED = 2; SAVER = 3; }` ;
  - `PowerStateResult { ActivityProfile profile = 1; bool on_battery = 2; bool low_power = 3; uint32 poll_factor = 4;
    bool awake_held = 5; string awake_reason = 6; bool lid_inhibit = 7; bool nightly_paused = 8; }` ; `PowerState {}`
    ;
  - `PowerOp { oneof op { PowerSettings settings = 1; bool sleeping = 2; } }` ; `PowerSettings { ActivityProfile
    profile = 1; bool awake_linux_windows = 2; bool lid_inhibit = 3; }` (`sleeping` : l'app annonce la mise en veille
    sous macOS) ;
  - `ResourceNode { string id = 1; string kind = 2; string label = 3; int32 pid = 4; uint64 start = 5; float cpu = 6;
    uint64 rss = 7; repeated ResourceNode children = 8; bool flagged = 9; string flag_reason = 10; }` (`kind` :
    `workspace`, `terminal`, `agent`, `process`, `daemon_child`) ; `ResourcesList {}` → `ResourcesResult { repeated
    ResourceNode roots = 1; int64 sampled_at_ms = 2; }` ;
  - `ProcessStop { int32 pid = 1; uint64 start = 2; }` ;
  - `PerfNotice { string id = 1; string kind = 2; string text = 3; string action = 4; uint64 bytes = 5; uint32 count =
    6; }` (`kind` : `idle_tabs`, `disk_low`, `orphan_chats`) ; `PerfNotices {}` → `PerfNoticesResult { repeated
    PerfNotice notices = 1; }` ; `PerfNoticeAct { string id = 1; bool dismiss = 2; }` ;
  - `daemon.proto` : variantes 792…797, 379…381, 150…151 ; `CAPABILITIES` gagne `power.v1` ;
  - `output.rs` : codes de la section Numéros.
- [ ] **Step 0 :** `grep -n` de 792…797, 379…381, 150…151 → libres.
- [ ] **Step 1 : tests rouges** : `j14t_requests_classified`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -- --test-threads=3 j14t_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; `every_request_has_explicit_scope` ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « énergie : contrat power.v1 ».

### Task 2 : icône de barre des menus (trois OS) et état des notifications

**Files :** Create `crates/nyris-app/src/tray/{mod.rs,macos.rs,windows.rs,linux.rs}`, `crates/nyris-app/src/
notify_state.rs`, `crates/nyris-app/assets/tray/` (gabarits) ; Modify `crates/nyris-app/src/{main.rs,settings.rs,
attention/mod.rs}`, `crates/nyris-app/src/settings_window/` (page Notifications : bloc « Autorisation du système »,
réglage « Réduire dans la barre des menus ») ; Test : `#[cfg(test)]`, fenêtres headless.

**Interfaces :**
- Consumes : modèle d'attention de J6c (`attention/model.rs` : espaces qui ont besoin de vous, sourdine) ; commandes de
  J1.
- Produces :
  - `tray/mod.rs` : `pub struct TrayModel { pub needs_you: u32, pub items: Vec<(String /* espace */, String /* raison
    */)>, pub muted: bool }` ; `pub fn menu(model: &TrayModel) -> Vec<TrayItem>` (pur : « Ouvrir Nyris », séparateur,
    jusqu'à 9 espaces en attente puis « … et N autres », séparateur, « Tout mettre en sourdine » / « Réactiver les
    sons », « Quitter Nyris ») ; un clic sur un espace ouvre la fenêtre et l'espace ;
  - `macos.rs` : `NSStatusItem` à image gabarit, nombre à côté quand `needs_you > 0` ; « Réduire dans la barre des
    menus » : fermer la dernière fenêtre garde l'app, politique d'activation `Accessory` (pas d'icône du Dock) jusqu'à la
    réouverture ;
  - `windows.rs` : `Shell_NotifyIconW` (icône avec pastille dessinée, infobulle « Nyris — 2 agents ont besoin de
    vous »), menu contextuel natif ;
  - `linux.rs` : `org.kde.StatusNotifierItem` et menu `com.canonical.dbusmenu` par `zbus` ; sans hôte de
    StatusNotifier sur le bus, l'option est grisée avec « Votre bureau n'affiche pas d'icônes d'état » ;
  - `notify_state.rs` : `pub enum NotifyPermission { Allowed, Denied, NotDetermined, Unknown }` ; macOS
    `UNUserNotificationCenter.getNotificationSettingsWithCompletionHandler` par `msg_send!` ; Windows
    `ToastNotifier.Setting` ; Linux : présence d'`org.freedesktop.Notifications` → `Allowed` sinon `Unknown` ; bouton
    « Ouvrir les réglages du système » (`x-apple.systempreferences:com.apple.Notifications-Settings.extension`,
    `ms-settings:notifications`).
- [ ] **Step 1 : tests rouges** : `tray_menu_items` (0, 1, 12 espaces ; sourdine) ; `tray_tooltip_text` ;
  `minimize_to_tray_keeps_app` (fenêtre headless : fermeture → app vivante, `Accessory`) ; `notify_state_page`
  (quatre états affichés avec leur texte) ; `linux_tray_no_host_grayed` (faux bus).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 tray_ minimize_to_tray notify_state
  linux_tray` → FAIL.
- [ ] **Step 3 :** implémenter ; chaînes en `fr.yml` et `en.yml`.
- [ ] **Step 4 :** même commande → PASS ; clippy ; essais natifs `#[ignore]` en CI des trois OS.
- [ ] **Step 5 :** commit « attention : icône de barre des menus et état des notifications ».

### Task 3 : sons par catégorie

**Files :** Create `crates/nyris-app/src/sounds/{mod.rs,wav.rs}`, `crates/nyris-app/assets/sounds/{fini,besoin,
echec}.wav`, `scripts/gen-sounds.py` ; Modify `crates/nyris-app/src/notify.rs` (J6c : notification muette quand un
son est joué), page Notifications ; Test : `#[cfg(test)]`, fenêtre headless.

**Interfaces :**
- Consumes : catégories d'avis de J6c (`NotifyKind` : agent fini, besoin de vous, vérification échouée).
- Produces :
  - `wav.rs` (pur) : `pub fn validate(bytes: &[u8]) -> Result<Duration, SoundError>` : en-têtes RIFF/WAVE (PCM 8, 16,
    24 bits ; 1 ou 2 canaux) et FORM/AIFF lus, durée calculée, 2 s au plus, 1 Mio au plus, en-tête incohérent → refus ;
  - `mod.rs` : `pub fn play(kind: NotifyKind, settings: &Settings)` : son choisi (livré, de l'utilisateur, ou aucun) ;
    macOS `NSSound` ; Windows `PlaySoundW` (`SND_ASYNC | SND_FILENAME`) ; Linux `canberra-gtk-play -f <fichier>` s'il
    existe, sinon aucun son et la page le dit ; la notification système est alors posée sans son ; sourdine de J6c →
    aucun son ;
  - import d'un son : fichier choisi, validé, copié dans `<NYRIS_HOME>/sounds/` ; page Notifications : un sélecteur par
    catégorie (« Aucun », sons livrés, « Choisir un fichier… »), « Écouter ».
- [ ] **Step 1 : tests rouges** : `wav_header_cases` (PCM 16 bits 1 s ; 3 s → trop long ; en-tête menteur ; AIFF) ;
  `user_sound_validated` (50 Mio renommé `.wav` → refus) ; `muted_plays_nothing` ; `notification_silent_when_sound`
  ; `shipped_sounds_valid` (les trois sons livrés passent `validate`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 wav_ user_sound muted_plays
  notification_silent shipped_sounds` → FAIL.
- [ ] **Step 3 :** implémenter ; `scripts/gen-sounds.py` produit les trois fichiers (commités).
- [ ] **Step 4 :** même commande → PASS ; clippy.
- [ ] **Step 5 :** commit « attention : sons par catégorie ».

### Task 4 : badge du lanceur Linux, balayage à deux doigts

**Files :** Create `crates/nyris-app/src/{launcher_badge.rs,swipe.rs}` ; Modify `crates/nyris-app/src/{dock.rs,
history.rs,shell.rs}` ; Test : `#[cfg(test)]`, fenêtre headless.

**Interfaces :**
- Consumes : compte du badge de J6c (`dock.rs`) ; historique des espaces de J4d (`history.rs` : `back`, `forward`).
- Produces :
  - `launcher_badge.rs` : signal `com.canonical.Unity.LauncherEntry.Update("application://nyris.desktop", {"count":
    n, "count-visible": n > 0})` par `zbus`, émis à chaque changement du compte ; nom du fichier `.desktop` de J14a T7 ;
  - `swipe.rs` : `pub struct SwipeTracker` (pur) : `on_scroll(phase, dx, dy, precise: bool) -> Option<Nav>` ; un
    geste = de `Began` à `Ended` ; seuil 120 points horizontaux, `|dx| > 2|dy|`, un seul pas par geste ; macOS : moniteur
    local `NSEvent` (`addLocalMonitorForEventsMatchingMask` sur `ScrollWheel`) **seulement si** les évènements de
    défilement de gpui ne portent pas la phase (Step 0) ; ignoré quand la vue sous le pointeur défile horizontalement
    (`fn can_scroll_horizontally(&self) -> bool` ajoutée aux vues ; vrai pour l'éditeur, le diff et les tableaux qui
    débordent).
- [ ] **Step 0 :** la phase de défilement est-elle exposée par l'évènement de défilement de gpui ? Résultat noté.
- [ ] **Step 1 : tests rouges** : `badge_signal_payload` (faux bus) ; `swipe_threshold` ; `swipe_one_step_per_gesture`
  ; `swipe_vertical_ignored` ; `swipe_ignored_over_hscroll`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 badge_ swipe_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy.
- [ ] **Step 5 :** commit « attention : badge du lanceur Linux, balayage dans l'historique ».

### Task 5 : machine éveillée sous Linux et Windows, capot, crochet de mise en veille

**Files :** Create `crates/nyris-daemon/src/power/{mod.rs,sleep.rs}` ; Modify `crates/nyris-daemon/src/agents/
awake.rs` (J6c), `crates/nyris-daemon/src/{lib.rs,server.rs}`, `crates/nyris-daemon/src/vault/store.rs` (J14i :
`wipe_cache` à la mise en veille), `crates/nyris-app/src/main.rs` (macOS : `NSWorkspaceWillSleepNotification` →
`PowerOp { sleeping }`), élément « Éveillé » de la barre d'état (J6c) ; Test : `#[cfg(test)]`,
`crates/nyris-daemon/tests/attention.rs`.

**Interfaces :**
- Consumes : décision d'éveil de J6c (`Timing`, `RELEASE_AFTER` 60 s, reprises) ; `Vault::wipe_cache` (J14i).
- Produces :
  - `awake.rs` : `pub(crate) fn inhibit_args(lid: bool) -> Vec<String>` (pur : `systemd-inhibit`, `--what=idle:sleep`
    plus `:handle-lid-switch` si `lid`, `--who=Nyris`, `--why=Des agents travaillent`, `--mode=block`, puis la commande
    tenue `sleep infinity`) ; enfant tenu par le démon, tué à la relâche ; `prctl(PR_SET_PDEATHSIG, SIGTERM)` dans
    l'enfant pour qu'il meure avec le démon ; `systemd-inhibit` absent → `inhibit_unavailable` dit dans l'élément ;
    Windows : fil dédié qui appelle `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)` et le rend
    (`ES_CONTINUOUS`) à la relâche ; macOS garde `caffeinate` de J6c ;
  - option « Capot fermé » (Linux) : désactivée par défaut ; texte de l'élément « Éveillé » : « Nyris garde la machine
    éveillée pendant que des agents travaillent, capot fermé compris » ;
  - `sleep.rs` : `pub(crate) fn on_sleep(state)` : `Vault::wipe_cache`, puis relâche et reprise de l'inhibiteur au
    réveil ; sources : Linux `org.freedesktop.login1.Manager.PrepareForSleep` (zbus, bus système) ; Windows
    `PowerRegisterSuspendResumeNotification` ; macOS `PowerOp { sleeping: true }` venu de l'app (sans app, le cache
    expire seul en 60 s, et la page Secrets le dit déjà).
- [ ] **Step 1 : tests rouges** : `inhibit_args_lid` ; `inhibitor_released_on_idle` (faux `systemd-inhibit`, délais
  courts) ; `inhibitor_child_dies_with_daemon` (Linux) ; `inhibit_unavailable_said` ; `windows_execution_state_rendered`
  (Windows, CI) ; `sleep_wipes_vault_cache` ; `power_op_sleeping_local_only`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 inhibit_ inhibitor_ sleep_wipes power_op` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « énergie : éveil sous Linux et Windows, capot, crochet de veille ».

### Task 6 : profils d'activité de fond

**Files :** Create `crates/nyris-daemon/src/power/{source.rs,profile.rs}` ; Modify `crates/nyris-daemon/src/power/
mod.rs`, les scrutations du démon relevées au Step 0 (statut git de J5, forges de J5d, usages de J6d, sources des
déclencheurs de J13c, vérification Nightly de J14b ; J14r et J14x, plus tardifs, s'y branchent eux-mêmes), `crates/nyris-app/src/settings_window/` (page
Général : « Activité de fond ») ; Test : `#[cfg(test)]`, `crates/nyris-daemon/tests/power.rs` (neuf).

**Interfaces :**
- Consumes : planificateur des automatisations de J13a (jamais touché).
- Produces :
  - `source.rs` : `pub(crate) struct PowerSource { pub on_battery: bool, pub low_power: bool }` ; macOS : `pmset -g
    batt` et `pmset -g` analysés (`pub(crate) fn parse_pmset(batt: &str, g: &str) -> PowerSource`, pur ; « Battery
    Power », `lowpowermode 1`) ; Windows `GetSystemPowerStatus` (`ACLineStatus`, `SystemStatusFlag` d'économie
    d'énergie) ; Linux `/sys/class/power_supply/*/{type,online}` (`Mains` hors ligne → batterie) et
    `/sys/firmware/acpi/platform_profile` (`low-power`) ; relu toutes les 60 s et au réveil ; `PowerChanged` ;
  - `profile.rs` : `pub(crate) fn poll_factor(profile, src) -> u32` (pur : Performances → 1 ; Équilibré → 1 sur
    secteur, 2 sur batterie ou économie ; Économie → 4 sur batterie ou économie, 2 sur secteur) ; `pub(crate) fn
    nightly_paused(profile, src) -> bool` (Économie sur batterie) ; `pub(crate) fn interval(base: Duration) -> Duration`
    lu par chaque scrutation ;
  - réglage « Activité de fond » (Performances, Équilibré par défaut, Économie) avec le texte « Sur batterie, Nyris
    espace ses vérifications de fond. Les automatisations planifiées partent toujours à l'heure. ».
- [ ] **Step 0 :** liste des scrutations du démon (`grep -rn "interval\|sleep(" crates/nyris-daemon/src`), écrite au
  rapport ; chacune passe par `power::interval`.
- [ ] **Step 1 : tests rouges** : `power_setting_locked` (clé verrouillée par une politique d'essai → `policy_locked`) ;
  `pmset_parse_cases` ; `linux_power_supply_fixture` ; `poll_factor_table` ;
  `nightly_paused_saver_battery` ; `schedule_never_skipped` (Économie sur batterie, automatisation à heure fixe →
  lancée à l'heure, horloge de test) ; `pollers_use_factor` (une scrutation d'exemple voit son intervalle doublé).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  pmset_ linux_power poll_factor nightly_paused schedule_never pollers_use` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « énergie : profils d'activité de fond ».

### Task 7 : avis de performance et gestionnaire de ressources

**Files :** Create `crates/nyris-runtime/src/procs.rs`, `crates/nyris-daemon/src/{resources.rs,perf_notices.rs}`,
`crates/nyris-app/src/resources_page.rs` ; Modify `crates/nyris-pty-host/src/process_tree.rs` (réimporte `procs`),
`crates/nyris-runtime/src/lib.rs`, `crates/nyris-daemon/src/server.rs`, `crates/nyris-app/src/{status_bar.rs,
commands.rs}` (« Ressources » ouvre la page) ; Test : `#[cfg(test)]`, `crates/nyris-daemon/tests/resources.rs`,
fenêtre headless.

**Interfaces :**
- Consumes : terminaux et leurs shells (J2), agents (J6a), stationnement des onglets (J4a), espace des worktrees (J5e),
  chats des espaces supprimés (J7f), `daemon restart [--pty-host]` (J14b).
- Produces :
  - `procs.rs` : `pub struct ProcRow { pub pid: i32, pub ppid: i32, pub start: u64, pub cpu_ns: u64, pub rss: u64,
    pub name: String }` ; `pub fn snapshot() -> Vec<ProcRow>` (macOS `proc_listallpids` et `proc_pidinfo`, Linux
    `/proc/<pid>/{stat,statm}`, Windows instantané Toolhelp32 avec `GetProcessTimes` et `GetProcessMemoryInfo`) ;
    `pub fn descendants(rows, root) -> Vec<&ProcRow>` ; le pty-host garde ses fonctions publiques par réexport ;
  - `resources.rs` : arbre Espaces → terminaux et agents → processus, plus « Enfants du démon » (tout descendant du démon hors du
    pty-host : serveurs MCP aujourd'hui, noyaux de J14q et serveurs de langage de J14x quand ils fusionnent) ; processeur en pourcentage par différence de deux instantanés ; `flagged` pour
    un enfant du démon au-delà de 4 Gio résidents (« Serveur de langage : 4,3 Gio ») ; `ProcessStop` : geste humain,
    identité (PID, départ) revérifiée, processus dans l'arbre de Nyris sinon `process_not_ours`, `SIGTERM` puis
    `SIGKILL` après 2 s (Windows `TerminateProcess`) ;
  - `perf_notices.rs` : toutes les 10 min : onglets stationnables inactifs depuis 30 min et leur mémoire (avis dès 1 Gio
    : « 12 onglets inactifs gardent 2,1 Gio — Libérer ») ; espace libre du disque des worktrees sous 5 Gio (« Disque
    presque plein (3 Gio) — Voir l'espace des worktrees ») ; chats d'espaces supprimés (« Chats d'espaces supprimés —
    Nettoyer ») ; `PerfNoticeAct` : libérer (stationne), ouvrir la page de J5e, nettoyer (supprime ces chats) ;
    `dismiss` : avis masqué 24 h ; avis obsolète → `perf_notice_stale` ;
  - `resources_page.rs` : arbre triable (nom, processeur, mémoire), relu toutes les 2 s tant que visible ; « Arrêter »
    (`ConfirmHuman` : nom, PID, commande) ; « Redémarrer le démon », « Redémarrer les terminaux » (dit les terminaux qui
    se ferment) ; bandeaux d'avis en haut de la fenêtre principale, fermables.
- [ ] **Step 1 : tests rouges** : `procs_snapshot_self` (le processus du test y est, mémoire plausible) ;
  `descendants_tree` ; `cpu_percent_from_two_samples` ; `daemon_child_flag_4gib` ; `stop_pid_reused_refused` ;
  `stop_foreign_refused` ; `stop_needs_human` (terminal marqué → 3) ; `perf_idle_tabs_notice` ;
  `perf_disk_low_notice` ; `perf_orphan_chats_clean` ; `perf_dismiss_24h` ; `resources_page_sort_keyboard`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-pty-host -p nyris-daemon -p nyris-app -- --test-threads=3
  procs_ descendants_ cpu_percent daemon_child stop_ perf_ resources_page` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; tests existants du pty-host verts sans changement d'attendu ; clippy ;
  clippy Windows du démon.
- [ ] **Step 5 :** commit « énergie : avis de performance et gestionnaire de ressources ».

### Task 8 : animal, bout en bout, grille UX de J14h, `features.md`

**Files :** Create `crates/nyris-app/src/pet/{mod.rs,sheet.rs}`, `crates/nyris-app/assets/pet/renard.png` (feuille
dessinée pour le projet) ; Modify `crates/nyris-app/src/shell.rs`, page Apparence (« Compagnon »), `docs/ux-pass.md`,
`docs/features.md` ; Test : `#[cfg(test)]`, fenêtres headless, `crates/nyris-daemon/tests/power.rs`.

**Interfaces :**
- Consumes : état agrégé des agents (J6c : repos, travail, besoin de vous, fini) ; « réduire les animations ».
- Produces :
  - `sheet.rs` (pur) : `pub fn validate(png: &[u8]) -> Result<Sheet, SheetError>` : PNG de 512 Kio au plus, quatre
    rangées (repos, travail, besoin de vous, fini), cadres carrés de côté `hauteur / 4`, 1 à 12 cadres par rangée ;
  - `mod.rs` : personnage de 48 points dans le coin bas droit de la fenêtre, au-dessus de la barre d'état, sans capter
    la souris ; 8 images par seconde ; « réduire les animations » → premier cadre de la rangée, fixe ; ignoré par les
    lecteurs d'écran ; désactivé par défaut ; page Apparence : « Afficher le compagnon », « Importer une feuille »,
    retour au renard livré.
- [ ] **Step 1 : tests rouges** : `pet_sheet_validate` (bonne feuille, 600 Kio, rangées manquantes) ;
  `pet_state_row` ; `pet_reduced_motion_static` ; `pet_hidden_from_a11y` ; `pet_off_by_default` ; bout en bout
  `power_e2e` (profil Économie sur faux secteur puis fausse batterie → facteur 4, Nightly en pause, `PowerChanged`) ;
  `capability_gates_power`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 pet_` → FAIL.
- [ ] **Step 3 :** implémenter ; grille de J14h sur l'icône de barre des menus, la page Notifications, les sons, la
  page Ressources, les bandeaux d'avis, le compagnon ; une ligne par écran dans `docs/ux-pass.md`.
- [ ] **Step 4 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (suite complète, une fois) ; clippy du workspace
  ; clippy Windows du démon ; `docs/features.md` (tableau ci-dessous) ; publication RC.
- [ ] **Step 5 :** commit « attention et énergie : compagnon, bout en bout, features.md ».

## `docs/features.md` : lignes de J14t

| Ligne (texte) | Tâche | Après J14t |
|---|---|---|
| 304 service d'éveil (partie Linux et Windows) | T5 | `[x]` (macOS : J6c) |
| 337 notifications (partie sons par catégorie) | T3 | `[x]` si J6c a fait le reste |
| 340 badge du Dock / du lanceur Linux | T4 | `[x]` |
| 341 icône de barre des menus, réduire dans la barre | T2 | `[x]` |
| 346 animal animé, import de sprites | T8 | `[x]` |
| 347 avis de performance | T7 | `[x]` |
| 348 gestionnaire de ressources | T7 | `[x]` |
| 729 macOS : barre des menus, état des notifications, balayage d'historique | T2, T4 | `[x]` (ShipIt : J14b) |
| 731 Linux : badge du lanceur | T4 | partie cochée (presse-papiers : J14h) |
| 820 capot fermé sous Linux, assertion macOS | T5 | `[x]` |
| 826 profils d'activité de fond | T6 | `[x]` |
| Report J4 l. 187 (geste à deux doigts) | T4 | annoté « J14t T4 » |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Serveurs de langage comptés dans « Enfants du démon », signalés au-delà de 4 Gio | J14x |
| Scrutations Google (déclencheurs) passées par `power::interval` | J14r |
| `power::interval` pour toute scrutation neuve | tous les plans suivants |
| Chaînes de J14t dans les neuf autres langues | J14y |

## Self-review

- **Couverture** : §5.27 point par point → icône et menu (T2), état des notifications (T2), sons (T3), badge Linux et
  balayage (T4), éveil Linux, Windows, capot (T5), profils (T6), avis et gestionnaire (T7), animal (T8). Report de
  J14i (crochet de veille) : T5.
- **Gestes humains** : arrêter un processus, agir sur un avis : testés.
- **Types** : `procs::ProcRow` (T7, repris par le pty-host) ; `power::interval` (T6, repris par J14r et J14x) ;
  `TrayModel` (T2).
- **Numéros** : 6 requêtes, 3 réponses, 2 événements : bloc plein, sans dépassement.
