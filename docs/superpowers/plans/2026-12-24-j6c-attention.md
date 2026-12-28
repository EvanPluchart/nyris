# J6c — Attention et notifications : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J6 compte cinq plans, **J6a → (J6b ∥ J6c) → (J6d ∥ J6e)** (spec §7). **J6c** (ce plan, 9 tâches) part de
`j3-projets` **après la fusion de J6a** et tourne **en parallèle de J6b** (intégrations, lancement, reprise). Il dit à
l'utilisateur quel agent a besoin de lui, partout dans l'interface et par le système : agent « vu », non-lu sur fin
d'agent, sourdine par espace, pastilles de carte, `◌` du titre, ⌘J, section Agents, notifications système depuis un
`Nyris.app` de développement, badge du Dock, machine gardée éveillée.

**Goal :** quand un agent finit ou attend l'utilisateur, celui-ci le voit sur la carte de l'espace, dans le titre de la
fenêtre, la section Agents et en tête de ⌘J, et reçoit une notification système muette s'il regarde ailleurs ; un
terminal regardé passe « vu » sur tous les clients ; un espace en sourdine garde ses pastilles sans notifier ; la
machine peut rester éveillée tant qu'un agent travaille.

**Architecture :** côté démon, `AgentSeen` et la transition « entré en `done` » dans `crates/nyris-daemon/src/agents/`
(J6a), le non-lu dans `projects/activity.rs`, `muted` dans la base et l'instantané, le bloquant `live-agent` dans
`upkeep/cleanup/evidence.rs` (J5e), `caffeinate` dans `agents/awake.rs`. Côté app, un module pur
`crates/nyris-app/src/attention/` (rangs, comptes, transitions, terminaux visibles, révélation) que lisent la carte,
le titre, ⌘J, la section Agents, `notify.rs` (notifications gpui) et `dock.rs` (badge). `scripts/macos-dev-app.sh`
assemble `target/Nyris.app`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, gpui `=0.3.0`
(`App::{set_app_identity, show_system_notification, on_system_notification_response}`, plateforme de test :
`TestAppContext::{shown_system_notifications, simulate_system_notification_response}`), gpui-kit `1.0.0`
(`LiveRegion`), `objc2` 0.6 / `objc2-app-kit` 0.3.2 / `objc2-foundation` 0.3.2 (macOS, déjà dans l'arbre par
`gpui_platform_macos`). **Aucun crate nouveau** (spec §3) : `nyris-app` déclare ces trois-là en dépendances macOS avec
la feature `NSDockTile` ; `Cargo.lock` ne gagne aucune version.

**Spec :** `docs/superpowers/specs/2026-12-24-j6-agents-design.md` (commit `ab642a6`) : §2 objectifs 6–7, §3
(numéros, notifications système, dépendances), §5.1 (« a besoin de vous », « relancé »), §5.4 « Vu », §5.7 « Suppression
d'un espace » (bloquant `live-agent`), §5.8 en entier, §5.17 (`workspaces.muted`, `daemon_settings`), §5.18 (ligne
J6c), §5.19 (réglages de notification et d'éveil importés), §5.20, §5.21, §5.23, §6 (ligne App « notification
supprimée… »), §7 « J6c », §8 (l. 249, 304, 337–342 ; reports J3, J4, J5 vers J6c), §9 décisions 12 et 13. Contrôle du
constructeur : `.superpowers/sdd/j6-spec-builder-check.md` (§5.8 : notifications muettes, paquet obligatoire,
autorisation à observer). Plans de base : `2026-12-24-j6a-socle-agents.md` (interfaces), `2026-12-24-j4c-fenetres.md`
(T6 titre), `2026-12-24-j4d-navigation-statut.md` (T1 ⌘J, T3 barre d'état), `2026-12-24-j5e-entretien.md` (T4
`evidence.rs`), `2026-12-22-j3d-organisation.md` (T7 veille).

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`)** : `src/shared/notifications/
notification-settings-defaults.ts` (défauts), `src/shared/agent-status/presentation/agent-list-status.ts`
(`AGENT_LIST_STATUS_RANK`), `src/main/power/macos-system-sleep-assertion.ts` (`caffeinate -i -s -w <pid>`, 30 s,
facteur 16). Chaque fichier qui reprend une valeur le dit dans son en-tête ; notices en tâche 9.

## Carte du parallélisme

Ordre : **1 → 2 → 8 → 3 → 4 → 5 → 6 → 7 → 9** (voie démon 1, 2, 8, puis voie app 3–7, puis 9 ; spec §7 : un seul
agent lourd, J6b tourne à côté).

| Phase | Tâches | Fichiers touchés |
|---|---|---|
| démon | 1, 2, 8 | `proto/nyris/v1/{agent.proto,daemon.proto,project.proto}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{agents/{mod.rs,state.rs,awake.rs},projects/{activity.rs,mod.rs,mutate.rs},db/projects.rs,upkeep/cleanup/evidence.rs,server.rs,main.rs}`, `nyris-daemon/tests/attention.rs` |
| app | 3–7 | `nyris-app/src/{attention/{mod.rs,model.rs},notify.rs,dock.rs,daemon_link.rs,shell.rs,windows/title.rs,jump/{model.rs,mod.rs},sidebar/{card.rs,view.rs,agents.rs,menu.rs,sleep.rs,state.rs},tab_bar.rs,status_bar.rs,commands.rs,menus.rs,main.rs,settings.rs}`, `nyris-app/Cargo.toml`, `nyris-runtime/src/agents.rs`, `scripts/macos-dev-app.sh` |
| fin | 9 | bout en bout, accessibilité, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

**Numéros** (blocs attribués au dispatch, disjoints de ceux de J6b ; ils **remplacent** les numéros indicatifs de la
spec §5.18 — `Request` 91, `Workspace` 41, `WorkspaceUpdate` 14 — que les fusions de J5 et le découpage J6b ∥ J6c ont
déplacés) :

| Message | Bloc J6c | Pris par J6c | Laissé libre |
|---|---|---|---|
| `Request` (oneof) | 100–107 | 100 `agent_seen`, 101 `attention_get`, 102 `awake_set` | 103–107 |
| `Response` (oneof) | 52–56 | 52 `attention` | 53–56 |
| `Event` (oneof) | 17–18 | 17 `awake_changed` | 18 |
| `Workspace` (`project.proto`) | 45–47 | 45 `muted` | 46–47 |
| `WorkspaceUpdate` | 17–19 | 17 `muted` | 18–19 |
| `WorkspaceCreate`, `TerminalCreate`, `TerminalInfo` | 16–18, 13–14, 16–18 | aucun | tous |
| Migration | — | aucune (`0011` de J6a a `workspaces.muted`) | — |
| Capacité | — | aucune nouvelle : tout passe sous `agent.v1` (J6a) | — |

Aucun champ n'est ajouté aux messages de J6a (`AgentState`, `AgentStates`, `TerminalAgent`) : ses numéros ne sont pas
dans nos blocs et J6b peut y toucher.

## Global Constraints

Repris de la spec (mot pour mot pour ce qui touche J6c) :

- **Vocabulaire** : « **A besoin de vous** : `blocked`, ou `done` non vu. **Relancé** : terminal dont l'agent a été
  repris par Nyris après un redémarrage, jusqu'à ce que l'utilisateur le regarde. »
- **Vu** : « un `done` devient `idle` quand un client montre le terminal à l'écran (onglet actif d'une fenêtre au
  premier plan) ; l'app l'annonce par `AgentSeen { terminal_ids }` pour que tous les clients s'accordent. »
- **Non-lu** : « un `done` dans un espace qui n'est l'espace actif d'aucun client lève `unread`, comme une sonnerie. »
- **Pastilles** (jetons de J1 : premier plan neutre `foreground` + icône d'activité = travaille, danger = besoin de vous, succès = fini, atténué = au repos) : carte
  = « un point par état présent, avec un compte (`◉2`) ; la carte n'est jamais en veille tant qu'un agent y vit ; «
  Mettre en veille » liste les agents vivants avant de confirmer » ; titre de fenêtre = « `◌ ` quand un agent de la
  fenêtre travaille, `● ` sur non-lu ou besoin de vous, la règle de J4c gardant `● ` prioritaire » ; section Agents =
  « un rang par terminal d'agent vivant, trié comme Orca (`AGENT_LIST_STATUS_RANK` : besoin de vous, en échec,
  travaille, fini, au repos), avec espace, titre, ligne d'état et durée ; clic = aller au terminal » ; ⌘J = « les
  terminaux qui ont besoin de vous en tête, sous « A besoin de vous » ».
- **Notifications système** : catégories « agent fini (activé), agent qui a besoin de vous (activé), vérifications en
  échec de la PR d'un espace (J5d, activé), sonnerie du terminal et OSC 9 / 777 (désactivé) » ; « supprimées quand la
  fenêtre de Nyris a le focus et que le terminal est visible (`suppressWhenFocused`) » ; « texte : « Claude a fini —
  <titre> » / « Claude attend votre permission — Bash » ; étiquette = identifiant du terminal (une nouvelle remplace
  l'ancienne) ; clic = fenêtre au premier plan, espace et onglet montrés » ; « sourdine par espace : aucune
  notification, pastille gardée » ; « son : aucun » ; « App fermée : aucune notification ».
- **Paquet** : « `scripts/macos-dev-app.sh`, qui assemble `target/Nyris.app` (Info.plist, identifiant `dev.nyris.app`,
  binaires de l'app, du démon, du pty-host et de la CLI, signature ad hoc) ; lancée hors d'un paquet, l'app montre une
  fois le toast « Notifications système : lancez Nyris.app » et garde les pastilles ». Linux : D-Bus par gpui, non
  vérifié ; Windows → J14.
- **Badge du Dock** (macOS) : « réglage désactivé par défaut ; le nombre de terminaux qui ont besoin de vous, par
  `NSApp.dockTile.setBadgeLabel` ».
- **Machine éveillée** : « réglage du démon, désactivé par défaut. Actif, le démon lance `/usr/bin/caffeinate -i -s -w
  <pid du démon>` dès qu'un agent est `working` et le tue 60 s après le dernier ; nouvel essai après 30 s en cas
  d'échec, doublé jusqu'à 16 fois (valeurs d'Orca). Élément de barre d'état « Éveillé » quand il tient. Linux et
  Windows → J14. »
- **Texte de notification** : « Tout texte qui va dans une notification (ces deux OSC, `msg` de 7501, message de hook)
  perd ses contrôles C0 et C1 et ses caractères de direction (bidi) », borné à 256 caractères.
- **Ancien démon** : « Une app J6 face à un démon plus ancien masque pastilles, section Agents et éléments d'usage ».
- **Accessibilité** : « Pastille d'onglet et de carte dans le libellé » ; « Section Agents : liste avec
  `aria_active_descendant` ; rang « Claude, espace login, a fini il y a 2 min » » ; « Changement d'état vers « besoin
  de vous » annoncé dans une région vivante, au plus une fois par terminal par minute » ; « la couleur ne porte jamais
  seule l'information ».
- **Réglages importés d'Orca** (J6a T11, `daemon_settings` clé `agents.orca`) : `notifications.{enabled,
  agentTaskComplete, agentNeedsInput, terminalBell, suppressWhenFocused, dockUnreadBadge}`,
  `keepComputerAwakeWhileAgentsRun`. Ordre : réglage Nyris > import d'Orca > défaut d'Orca.
- **Codes d'erreur** : `invalid_argument`, `unsupported` (J6a). Messages anglais, passés par `redact`.
- **Démon vérité** : l'app n'écrit que par `nyris_runtime::client::Connection` ; `AgentSeen` et `AwakeSet` passent par
  la `WriteGate` (`mutates()`).

Règles du dépôt et de la machine (identiques à J6a) :

- **Jamais ouverts ni lus** : les crates `terminal`, `terminal_view`, `settings`, `workspace`, `pane` et les crates
  d'agent de Zed (GPL), ni aucune autre crate GPL, ni Kitty, ni Ghostty, ni rien sous `~/Library/Application
  Support/orca`, `~/.claude`, `~/.codex`. Aucune commande réseau ; aucun vrai `claude`, `codex` ni `omp` lancé. Le dire
  à chaque sous-agent.
- `gpui`, `gpui_platform`, `gpui_util` `=0.3.0` ; `gpui-kit = "1.0.0"`, jamais la feature `gpui-fast`.
- **Tests** : `nyris-app` est un binaire, tests dans le crate ; tests au démon réel `#[cfg(all(test, unix))]`, binaires
  construits avant (`nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-cli`),
  `NYRIS_REQUIRE_DAEMON_TESTS=1`. **Aucun `sleep` dans un test** : attente d'un état réel avec échéance
  (`harness::wait`, `test_support::until`), `advance_clock` ou `tokio::time::pause` pour les délais. Un faux programme
  (script `sh`) peut dormir. Tout test qui lit `shown_system_notifications()` appelle d'abord
  `cx.set_app_identity("dev.nyris.app", "Nyris")` : sans identité, la plateforme de test de gpui jette la notification.
- **Anti-code-mort (C6)** : tout item `pub(crate)` ajouté a un appelant hors test à la porte de sa tâche.
- **Interface en français**, libellés exacts donnés par les tâches ; couleurs par `NyrisTokens` (`agent_working`,
  `agent_waiting`, `agent_done`, `agent_idle`, J6a).
- **Machine** : `uptime` avant un build complet ; `nice -n 10 cargo … -j 3`, tests `-- --test-threads=3` ; les
  implémenteurs ne lancent jamais `nyris-app` ni `Nyris.app` (tests sans tête) ; aucun processus laissé derrière soi.
- Portes par tâche : `cargo fmt --all`, `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`. CI verte sur macOS,
  Linux, Windows.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit -F <fichier>`, message en
  français dont la dernière ligne est la ligne `Claude-Session:` fournie au dispatch.

## Review Focus

1. **App relancée, ou reconnectée, alors que des agents ont déjà fini et qu'une PR a déjà ses vérifications en
   échec (servies du cache, `stale`)** : aucune rafale de notifications ; seules les transitions vues après la
   première lecture notifient → `no_notification_on_first_sync` (Task 6).
2. **Un agent finit dans le terminal que l'utilisateur regarde (fenêtre au premier plan)** : aucune notification, aucun
   non-lu, l'état passe `idle` sur tous les clients → `visible_done_is_seen_not_notified` (Task 6),
   `done_in_active_workspace_stays_read` (Task 1).
3. **Un agent qui oscille vite (`blocked` → `working` → `blocked`), ou un programme qui émet OSC 9 en boucle** : une
   notification par terminal au plus dans le centre (même étiquette, remplacée), jamais une pile →
   `same_terminal_replaces_notification` (Task 6).
4. **Espace en sourdine** : pastilles, section Agents et ⌘J inchangés, aucune notification, rien au badge du Dock →
   `muted_space_keeps_dots_without_notification` (Task 6), `badge_ignores_muted_spaces` (Task 7).
5. **Nyris lancé en binaire nu (`cargo run`)** : les pastilles marchent, un seul toast « Notifications système :
   lancez Nyris.app » par lancement, même avec dix agents qui finissent → `outside_bundle_toast_once` (Task 6).

---

### Task 1 : contrat J6c ; `AgentSeen`, `done` vu, non-lu sur fin d'agent (démon)

**Files :** Modify `proto/nyris/v1/{agent.proto,daemon.proto,project.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{agents/mod.rs,projects/activity.rs,server.rs,main.rs}` ; Create
`crates/nyris-daemon/tests/attention.rs` ; Test : `#[cfg(test)]` de `client.rs`, `agents/mod.rs`, `activity.rs`,
`server.rs`, `tests/attention.rs`.

**Interfaces :**
- Consumes : J6a `Agents`, `Tracker::{step, state}`, `Input::Seen`, `AgentChanged` regroupé (100 ms), `ClientCaps.agent`,
  `CAP_AGENT` ; J3 `activity::run`, `Projects.active`.
- Produces :
  - `agent.proto` (bloc J6c, en-tête « J6c : attention ») : `AgentSeen { repeated string terminal_ids = 1; /* 2 réservé à J7a : repeated string chat_ids */ }` ;
    `AttentionGet {}` ; `AwakeSet { bool enabled = 1; }` ; `NotificationDefaults { optional bool enabled = 1; optional
    bool agent_done = 2; optional bool agent_needs_you = 3; optional bool terminal_bell = 4; optional bool
    suppress_when_focused = 5; optional bool dock_badge = 6; }` (valeurs importées d'Orca, absent = non importé) ;
    `Attention { bool keep_awake = 1; bool awake_held = 2; NotificationDefaults imported = 3; }` ; `AwakeChanged {
    bool held = 1; }`.
  - `daemon.proto` : oneofs `Request` 100 `agent_seen`, 101 `attention_get`, 102 `awake_set` ; `Response` 52
    `attention` ; `Event` 17 `awake_changed`. `project.proto` : `Workspace.muted = 45` (`bool`),
    `WorkspaceUpdate.muted = 17` (`optional bool`).
  - `client.rs` : `agent_seen(&self, ids: Vec<String>) -> Result<(), ClientError>`, `attention(&self) ->
    Result<v1::Attention, _>`, `awake_set(&self, enabled: bool) -> Result<v1::Attention, _>` ; chacune exige
    `CAP_AGENT` (erreur locale `unsupported`, aucune requête envoyée).
  - `server.rs` : bras 100 → `Agents::seen` ; 101 et 102 → `unsupported` (« not implemented yet ») jusqu'à la tâche 8 ;
    `mutates()` gagne `AgentSeen` et `AwakeSet` ; `forwards` ne transmet `AwakeChanged` qu'aux clients `agent.v1`.
  - `agents/mod.rs` : `pub(crate) const SEEN_MAX: usize = 256;` ; `Agents::seen(&self, ids: &[String]) -> Result<(),
    v1::Error>` (plus de 256 → `invalid_argument` ; identifiant inconnu ou terminal sans état ignoré ; `Input::Seen` à
    chaque tracker, `AgentChanged` si l'un a changé). `Seen` passe `done` → `idle` et met `seen` ; il efface aussi
    `resumed_at` quand J6b le remplit (règle « relancé jusqu'à ce que l'utilisateur le regarde »).
  - `agents/mod.rs` : `pub(crate) fn entered_done(before: Option<&v1::AgentState>, after: Option<&v1::AgentState>) ->
    bool` (après = `DONE` et non vu, avant ≠ `DONE`) appelée au seul endroit où J6a applique `Tracker::step` ;
    `Agents::finished(&self) -> broadcast::Receiver<String>` (identifiant du terminal à chaque `entered_done`).
  - `activity.rs` : `pub(crate) fn mark_unread(projects: &Projects, ws: &str) -> bool` sortie de la branche
    `TerminalBell` (rien si l'espace est actif pour un client ; `changed()` publié si écrit) ; `run` reçoit en plus
    `finished: broadcast::Receiver<String>` et applique `mark_unread(workspace_of(id))` ; `main.rs` le branche.
- [ ] **Step 1 : tests rouges** :
  - `client.rs` : `attention_methods_need_agent_cap` (faux démon sans `agent.v1` → `agent_seen` en `unsupported`
    local, aucune requête ; avec → requête 100).
  - `nyris-protocol` : `attention_messages_roundtrip` (`Attention` avec `imported.dock_badge = Some(true)`, le reste
    absent → relu à l'identique ; `Workspace` d'avant J6c relu avec `muted == false`).
  - `agents/mod.rs` : `seen_turns_done_idle` (tracker `done` non vu → `seen` → `IDLE`, `seen == true`, un
    `AgentChanged`) ; `seen_ignores_unknown_and_working` (identifiant inconnu : `Ok` ; `working` reste `working`) ;
    `seen_bounds` (257 identifiants → `invalid_argument`) ; `entered_done_cases` (`working` → `done` non vu : vrai ;
    `done` → `done` : faux ; `done` vu : faux ; absent → `done` : vrai).
  - `activity.rs` : `agent_done_in_inactive_workspace_sets_unread` ; `done_in_active_workspace_stays_read` ;
    `bell_still_sets_unread` (test existant `bell_in_inactive_workspace_sets_unread` vert, rebranché sur
    `mark_unread`).
  - `server.rs` : `seen_and_awake_set_go_through_gate` (`mutates()` vrai pour 100 et 102, faux pour 101) ;
    `awake_changed_only_to_agent_clients`.
  - `tests/attention.rs` (démon réel ; aides du faux agent reprises de `tests/agents.rs` de J6a, déplacées dans
    `tests/common/agent.rs` si elles y sont privées) : `done_then_seen_end_to_end` (faux agent `claude` dans un
    terminal de l'espace `b`, client actif sur `a` ; hook `Stop` → `b.unread` vrai, état `DONE` ; `AgentSeen` → `IDLE`
    lu par `AgentStatesGet`, `AgentChanged` reçu par un second client).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « contrat J6c ; agent vu et non-lu sur fin d'agent ».

### Task 2 : sourdine par espace ; bloquant `live-agent` de J5e (démon)

**Files :** Modify `crates/nyris-daemon/src/{db/projects.rs,projects/mod.rs,projects/mutate.rs,agents/mod.rs,
upkeep/cleanup/evidence.rs}` ; Test : `#[cfg(test)]` de `db/projects.rs`, `mutate.rs`, `agents/mod.rs`, `evidence.rs`.

**Interfaces :**
- Consumes : colonne `workspaces.muted` (J6a, `0011`) ; J5e `evidence::collect`, `Blocker::LiveAgent` (déjà dans
  `PROTECTIONS`, jamais produit avant) ; J6a `Agents::states`.
- Produces :
  - `WorkspaceRow.muted: bool` lu et écrit par `workspace`, `workspace_upsert` et les listes ; `Workspace.muted` rempli
    à la construction de l'instantané (`projects/mod.rs`, à côté de `unread`) ; `mutate::workspace_update` applique
    `muted` comme `pinned` (`ProjectsChanged` publié).
  - `agents/mod.rs` : `Agents::live_agent(&self, terminal_ids: &[String]) -> bool` (un état `WORKING` ou `BLOCKED`
    parmi eux).
  - `evidence.rs` : `collect` pousse `Blocker::LiveAgent` quand `live_agent` est vrai pour les terminaux vivants de
    l'espace (même liste que pour `running-terminal`). Le démon n'agit pas autrement sur `muted` : seule l'app s'en sert.
- [ ] **Step 1 : tests rouges** :
  - `db/projects.rs` : `muted_roundtrip` (écrit vrai, relu vrai ; défaut faux).
  - `mutate.rs` : `workspace_update_fields` étendu (`muted: Some(true)` → ligne et instantané `muted`, autres champs
    inchangés ; `None` → inchangé).
  - `agents/mod.rs` : `live_agent_cases` (`working` ou `blocked` → vrai ; `done`, `idle`, `error`, aucun état → faux).
  - `evidence.rs` : `live_agent_blocks_cleanup` (terminal de l'espace avec un agent `working`, sonde `Busy` → espace
    non affiché → verdict `Keep` de cause `live-agent`, qui précède `running-terminal` dans `PROTECTIONS`) ; `idle_agent_does_not_block`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : sourdine par espace, un agent vivant bloque le nettoyage ».

### Task 8 : machine éveillée (`caffeinate`), `AttentionGet`, `AwakeSet`, élément « Éveillé » (démon puis barre d'état)

Faite juste après la tâche 2, avant la voie app (sa partie app ne dépend que de J4d).

**Files :** Create `crates/nyris-daemon/src/agents/awake.rs` ; Modify `crates/nyris-daemon/src/{agents/mod.rs,
server.rs,main.rs}`, `crates/nyris-app/src/{daemon_link.rs,status_bar.rs,commands.rs}` ; Test : `#[cfg(test)]` de
`awake.rs`, `agents/mod.rs`, `server.rs`, `status_bar.rs`, `daemon_link.rs`.

**Interfaces :**
- Consumes : J6a `scrub_nyris_env`, `Db::{setting_get, setting_put}`, `agents.orca` (J6a T11) ; J4d `status_bar::{Item,
  Prefs, render}`.
- Produces :
  - `awake.rs` (en-tête : Orca `macos-system-sleep-assertion.ts`) : `pub(crate) const CAFFEINATE: &str =
    "/usr/bin/caffeinate"; RELEASE_AFTER: Duration = 60 s; RETRY_BASE: Duration = 30 s; RETRY_MAX_FACTOR: u32 = 16;` ;
    `pub(crate) fn caffeinate_args(pid: u32) -> [String; 4]` (`-i`, `-s`, `-w`, pid) ; `pub(crate) fn
    retry_delay(base: Duration, failures: u32) -> Duration` (= base × min(2^(failures−1), 16)) ; `pub(crate) struct
    Timing { release_after: Duration, retry_base: Duration }` ; `pub(crate) fn start(program: PathBuf, timing: Timing,
    working: watch::Receiver<bool>, enabled: watch::Receiver<bool>) -> watch::Receiver<bool /* held */>` : lance le
    programme quand `enabled && working` et qu'aucune attente de nouvel essai ne court ; le tue `release_after` après le
    dernier `working` et aussitôt quand `enabled` passe faux ; une sortie qu'il n'a pas demandée compte un échec
    (`held` faux, nouvel essai à `retry_delay`) ; un lancement réussi remet les échecs à 0 ; enfant avec
    `kill_on_drop(true)` et `scrub_nyris_env`. Hors macOS : jamais de lancement, `held` toujours faux.
  - `agents/mod.rs` : `Agents::working(&self) -> watch::Receiver<bool>` (un état `WORKING` existe, recalculé à chaque
    publication) ; `pub(crate) fn keep_awake(db: &Db) -> bool` (`daemon_settings` `agents.keep_awake`, sinon
    `agents.orca` → `keepComputerAwakeWhileAgentsRun`, sinon faux ; valeur non booléenne ignorée) ; `pub(crate) fn
    imported_notifications(db: &Db) -> v1::NotificationDefaults` (`agents.orca` → `notifications` : `enabled`,
    `agentTaskComplete` → `agent_done`, `agentNeedsInput` → `agent_needs_you`, `terminalBell`, `suppressWhenFocused`,
    `dockUnreadBadge` → `dock_badge` ; non booléen → absent).
  - `server.rs` : bras 101 → `Attention { keep_awake, awake_held, imported }` ; bras 102 → `setting_put
    ("agents.keep_awake")`, `enabled` mis à jour, réponse 52 ; chaque changement de `held` → `AwakeChanged { held }`.
    `main.rs` démarre `awake::start(CAFFEINATE, Timing { RELEASE_AFTER, RETRY_BASE }, …)`.
  - `daemon_link.rs` : `pub(crate) struct AttentionInfo { keep_awake: bool, held: bool, imported:
    v1::NotificationDefaults }` (global, lu par `attention()` à chaque connexion `agent.v1`, `held` mis à jour par
    `AwakeChanged` ; défaut tout faux).
  - `status_bar.rs` : `Item::Awake` (`id()` `"awake"`, `label()` « Machine éveillée ») rendu seulement quand `held` :
    texte « Éveillé », infobulle et libellé a11y « Machine gardée éveillée tant que des agents travaillent ».
  - `commands.rs` (macOS seulement) : `ToggleKeepAwake` « Garder la machine éveillée pendant que les agents
    travaillent » (catégorie « Agents », mots-clés « caffeinate », « veille », « éveil ») → `awake_set(!keep_awake)`.
- [ ] **Step 1 : tests rouges** :
  - `awake.rs` : `retry_delay_doubles_to_16x` (base 30 s, échecs 1 à 6 → 30, 60, 120, 240, 480, 480 s) ;
    `caffeinate_watches_daemon_pid` (`caffeinate_args(4242)` → `["-i", "-s", "-w", "4242"]`).
  - `awake.rs` (`#[cfg(all(test, unix))]`, faux programme `sh` qui écrit `"$@"` dans un fichier témoin puis `exec
    sleep 600` ; `Timing` de 200 ms ; attentes avec échéance) : `holds_while_working_then_releases` (working vrai →
    témoin `-i -s -w <pid>`, `held` vrai ; working faux → enfant vivant, puis tué, `held` faux) ;
    `failure_retries_with_backoff` (programme `exit 1`, base 100 ms → deuxième lancement ≥ 100 ms après le premier,
    troisième ≥ 200 ms après le deuxième ; `held` faux) ; `disabled_never_spawns` ; `disable_kills_now`.
  - `agents/mod.rs` : `keep_awake_precedence` (import vrai + réglage faux → faux ; import seul → vrai ; rien → faux ;
    `"oui"` → faux) ; `imported_notifications_maps_orca_keys`.
  - `server.rs` : `attention_get_and_awake_set` (`AwakeSet{true}` → `keep_awake` relu vrai ; `AwakeChanged` reçu quand
    `held` change).
  - `status_bar.rs` : `awake_item_only_when_held` (faux démon : `held` faux → absent ; `AwakeChanged{true}` → « Éveillé »
    et son libellé ; masqué par `status_bar.hidden: ["awake"]` → absent).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « machine éveillée pendant le travail des agents (d'après Orca), élément Éveillé ».

### Task 3 : app — modèle d'attention, « vu », pastilles de carte, veille

**Files :** Create `crates/nyris-app/src/attention/{mod.rs,model.rs}` ; Modify `crates/nyris-app/src/{main.rs (mod),
daemon_link.rs,shell.rs,sidebar/card.rs,sidebar/view.rs,sidebar/sleep.rs}` ; Test : `#[cfg(test)]` de `model.rs`,
`attention/mod.rs`, `card.rs`, `view.rs`, `sleep.rs`.

**Interfaces :**
- Consumes : J6a `AgentStates` (`daemon_link.rs`), `agent_badge::badge`, `agents::find` (nom du catalogue) ; tâche 1
  `Connection::agent_seen` ; J4a `SpaceDoc::doc`, `Doc::{active_tab, tab_of}` ; J4d « affichés » de `status_bar.rs` ;
  J3d `sleep.rs` (confirmation).
- Produces :
  - `daemon_link.rs` : `AgentStates::space_of(&self, terminal: &str) -> Option<&str>` (table terminal → espace remplie
    par `terminal_list()` à la connexion et quand une relecture rend un terminal absent de la table) ;
    `AgentStates::synced(&self) -> bool` (première relecture faite depuis la connexion ; remis à faux à la
    déconnexion).
  - `model.rs` (pur ; en-tête : Orca `agent-list-status.ts`) :
    - `pub(crate) fn rank(s: &v1::AgentState) -> u8` : `BLOCKED` 0, `ERROR` 1, `WORKING` 2, `DONE` non vu 3, le reste
      (`IDLE`, `DONE` vu) 4 ; `pub(crate) fn needs_you(s: &v1::AgentState) -> bool` (`BLOCKED`, ou `DONE` non vu) ;
      `pub(crate) fn is_agent(s: &v1::AgentState) -> bool` (`agent` non vide : un état qui ne porte qu'un `notice`
      n'est pas un agent).
    - `pub(crate) struct Counts(pub [u32; 5]);` (par rang) ; `pub(crate) fn counts<'a>(it: impl Iterator<Item = &'a
      v1::AgentState>) -> Counts` ; `pub(crate) fn counts_label(c: &Counts) -> Option<String>` : par rang, «
      1 agent a besoin de vous », « 2 agents ont besoin de vous », « 1 agent en échec », « N agents en échec », « 1
      agent travaille », « N agents travaillent », « 1 agent a fini », « N agents ont fini », « 1 agent au repos », «
      N agents au repos », joints par « , » ; `None` sans agent.
  - `attention/mod.rs` : `pub(crate) fn visible_now(cx: &App) -> HashSet<String>` (terminaux de l'onglet actif, et du
    flottant s'il est montré, de la `Shell` de `cx.active_window()` ; vide sans fenêtre active : même règle que «
    affichés » de J4d — si J4d l'a écrite en ligne, l'extraire en `Shell::shown_terminals(&self, cx) -> Vec<String>`
    et l'appeler des deux côtés) ; `pub(crate) fn sync_seen(cx: &mut App)` : envoie `agent_seen` pour les terminaux
    de `visible_now` dont l'état est `DONE` non vu ou porte `resumed_at`, sauf les couples `(terminal, since_ms)` déjà
    envoyés (effacés quand l'état du terminal change ; une erreur, démon J6a sans la requête 100 compris, est tue et
    le couple reste marqué : jamais un envoi par image) ; appelée par
    `Shell::render` à côté du titre (J4c) et après chaque relecture d'`AgentStates`.
  - `card.rs` : `pub fn agent_dots(c: &Counts) -> Vec<(u8 /* rang */, u32)>` (rangs présents, dans l'ordre) ; glyphe
    `◉`, compte affiché à partir de 2 (`◉2`) ; couleur par rang : 0 `agent_waiting`, 1 `agent_idle` avec l'icône
    d'avertissement, 2 `agent_working`, 3 `agent_done`, 4 `agent_idle`. `dot()` (J3) inchangée : un agent vit dans un
    terminal vivant, la carte n'est donc jamais « en veille » tant qu'il vit.
  - `view.rs` : points d'agent rendus après la pastille de J3 ; libellé a11y de la carte complété par «,
    <counts_label> » ; rien sans `agent.v1`.
  - `sleep.rs` : la confirmation ajoute la ligne « Agents vivants : Claude — <titre>, Codex — <titre> » (états
    `is_agent` des terminaux de l'espace, titre = `AgentState.title`, sinon rien après le nom) ; `pub(crate) fn
    live_agents_line(states: &[&v1::AgentState]) -> Option<String>`.
- [ ] **Step 1 : tests rouges** :
  - `model.rs` : `rank_follows_orca_order` ; `needs_you_cases` ; `counts_label_forms` (un `working` → « 1 agent
    travaille » ; deux `blocked` et un `done` non vu → « 2 agents ont besoin de vous, 1 agent a fini » ; rien → `None`) ;
    `notice_only_state_is_not_an_agent`.
  - `attention/mod.rs` (harnais de `shell.rs`, faux démon `agent.v1`) : `visible_done_sends_seen_once` (onglet actif
    à deux panneaux, l'un `DONE` non vu → une requête 100 avec ce seul terminal ; deux rendus de plus → aucune autre) ;
    `hidden_tab_not_seen` (onglet caché `DONE` → aucune requête) ; `inactive_window_not_seen` ;
    `resumed_visible_sends_seen`.
  - `card.rs` : `agent_dots_order_and_counts` (`working` ×2, `blocked` ×1 → `[(0, 1), (2, 2)]`, rendu `◉` puis `◉2`).
  - `view.rs` : `card_label_lists_agents` (« api, …, 1 agent travaille ») ; `no_agent_dots_without_capability`.
  - `sleep.rs` : `confirm_lists_live_agents` (« Agents vivants : Claude — Corriger le login »).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : pastilles d'agent sur les cartes, terminal vu ».

### Task 4 : app — titre de fenêtre `◌`, ⌘J « A besoin de vous »

**Files :** Modify `crates/nyris-app/src/{windows/title.rs,shell.rs,jump/model.rs,jump/mod.rs}` ; Test : `#[cfg(test)]`
de `title.rs`, `shell.rs`, `jump/model.rs`, `jump/mod.rs`.

**Interfaces :**
- Consumes : tâche 3 `model::{needs_you, rank}`, `AgentStates::space_of` ; J6a `agent_badge::badge` ; J4c
  `window_title`, `ATTENTION` ; J4d `jump::model::{Candidates, Kind, Target, sections}`.
- Produces :
  - `title.rs` : `pub(crate) const WORKING: &str = "◌ ";` ; `pub(crate) enum Marker { None, Working, Attention }` ;
    `window_title(kind, space, tab, marker: Marker) -> String` remplace le `attention: bool` de J4c (`Attention` →
    `● `, `Working` → `◌ `) ; `pub(crate) fn marker(unread: bool, states: &[&v1::AgentState]) -> Marker` : `Attention`
    si la règle de J4c (`unread`) ou un `needs_you`, sinon `Working` si un `WORKING`, sinon `None`. Les états sont ceux
    des terminaux des onglets que montre la fenêtre (sa portée, J4c).
  - `jump/model.rs` : `pub(crate) struct NeedItem { space: String, space_label: String, tab: String, terminal: String,
    label: String /* libellé de badge */, title: String, rank: u8, since_ms: i64 }` ; `Candidates.needs:
    Vec<NeedItem>` (triés par rang puis `since_ms` décroissant) ; `Kind::NeedsYou`, `heading()` « A besoin de vous »,
    toujours la première section : vide = tous ; saisie = ceux dont le libellé, l'espace ou le titre correspond
    (`fuzzy`, comme `Tabs`) ; ligne = libellé, détail « <espace> · <titre> », `Target::Tab { space, tab }` ;
    coupée à `SECTION_CAP` comme les autres. L'onglet courant n'est pas omis.
  - `jump/mod.rs` : remplit `needs` depuis `AgentStates` (`needs_you`, `space_of`, `Doc::tab_of` du document de
    l'espace ; terminal sans onglet connu omis).
- [ ] **Step 1 : tests rouges** :
  - `title.rs` : `title_forms` étendu (`◌ api — Serveur`, `● api — Serveur`) ; `marker_precedence` (`unread` + `WORKING`
    → `Attention` ; `WORKING` seul → `Working` ; `DONE` vu → `None`).
  - `shell.rs` : `working_agent_marks_title` (faux démon : agent `WORKING` dans l'onglet caché de l'espace affiché →
    « ◌ api — Serveur » ; passé `BLOCKED` → « ● » ; agent d'un autre espace non montré → titre sans marque).
  - `jump/model.rs` : `needs_you_section_first` (vide → « A besoin de vous » avant « Onglets récents » ; deux
    `blocked` et un `done` non vu triés par rang puis récence) ; `needs_you_filtered_by_query` ;
    `no_section_without_needs`.
  - `jump/mod.rs` : `enter_on_need_row_reveals_tab` (Entrée sur la ligne → espace `b` actif, onglet du terminal actif).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : agents dans le titre de fenêtre et en tête de ⌘J ».

### Task 5 : app — section Agents, aller au terminal, commandes et menu de l'onglet

**Files :** Create `crates/nyris-app/src/sidebar/agents.rs` ; Modify `crates/nyris-app/src/{attention/mod.rs,
sidebar/view.rs,sidebar/state.rs,tab_bar.rs,commands.rs,menus.rs}` ; Test : `#[cfg(test)]` de `agents.rs`,
`attention/mod.rs`, `state.rs`, `tab_bar.rs`, `commands.rs`.

**Interfaces :**
- Consumes : tâche 3 (`rank`, `needs_you`, `is_agent`, `space_of`) ; J6a `agent_badge::badge`, `agents::find` ; J3b
  `sidebar::plan::label` ; J4c `Link::window_showing` ; J4a `Shell::activate_workspace`, `SpaceDoc::activate`,
  menu de l'onglet (`BarState.menu`).
- Produces :
  - `attention/mod.rs` : `pub(crate) fn reveal_terminal(terminal: &str, cx: &mut App) -> bool` (espace par
    `space_of` ; fenêtre complète qui le montre (`window_showing`), sinon la fenêtre active ; `activate_window`,
    `activate_workspace(space, true)`, onglet `tab_of` activé, focus sur son panneau ; faux si le terminal est inconnu)
    ; `pub(crate) fn reveal_space(ws: &str, cx: &mut App)`.
  - `agents.rs` : `pub(crate) struct AgentRow { terminal: String, space_label: String, name: String, title: String,
    status: String /* libellé de badge */, line: String, rank: u8, since_ms: i64 }` ; `pub(crate) fn rows(states:
    &AgentStates, spaces: &v1::ProjectSnapshot) -> Vec<AgentRow>` (états `is_agent`, rang puis `since_ms`
    décroissant) ; `pub(crate) fn ago(now_ms: i64, since_ms: i64) -> String` (« à l'instant » sous 60 s, « 3 min »,
    « 2 h », « 3 j ») ; `pub(crate) fn row_label(r: &AgentRow, now_ms: i64) -> String` (« Claude, espace login, a
    fini il y a 2 min » ; « Claude, espace api, travaille depuis 3 min »).
  - Vue : la section « AGENTS » de `view.rs` devient `agents::render` : en-tête « AGENTS » + nombre de rangs ; rang =
    point de badge (icône de motif), nom et titre, deuxième ligne « <statut> · <ago> » puis `line` atténuée, espace à
    droite ; clic ou Entrée = `reveal_terminal` ; liste focalisable (↑/↓, `aria_active_descendant` sur le rang
    choisi) ; vide : « Aucun agent en cours » ; masquée sans `agent.v1`. Repli gardé dans l'état de la barre
    (`ui.sidebar`, clé `agentsOpen`, défaut vrai : `sidebar/state.rs`).
  - Commandes (`commands.rs`, catégorie « Agents » sauf mention) : `GoToNextAgentNeedingYou` « Aller au prochain agent
    qui a besoin de vous » (parcourt les `needs_you` par rang puis récence, en boucle à partir du terminal affiché ;
    aucun : toast « Aucun agent n'a besoin de vous ») ; `ToggleAgentsSection` « Section Agents » (catégorie «
    Affichage », coché selon `agentsOpen`, ajouté au menu Affichage de `menus.rs`) ; `MarkAgentSeen` « Marquer comme vu
    » et `CopyAgentSessionId` « Copier l'identifiant de session » dans le menu de l'onglet d'un terminal d'agent
    (hors palette, comme `OpenTabMenu`) : le premier envoie `agent_seen` pour les terminaux de l'onglet, le second copie
    `AgentState.session_id` (élément absent quand il est vide).
- [ ] **Step 1 : tests rouges** :
  - `agents.rs` : `rows_sorted_like_orca` (`idle`, `working`, `blocked`, `error`, `done` non vu → ordre blocked,
    error, working, done, idle ; même rang : plus récent d'abord) ; `ago_forms` ; `row_label_forms` ;
    `rows_by_keyboard` (harnais : focus dans la section, ↓ puis Entrée → l'espace du deuxième rang affiché) ;
    `section_hidden_without_capability`.
  - `attention/mod.rs` : `reveal_switches_space_and_tab` ; `reveal_uses_window_showing_space` (deux fenêtres : celle
    qui montre `b` passe au premier plan, l'autre ne change pas) ; `reveal_unknown_is_false`.
  - `state.rs` : `agents_open_roundtrip` (défaut vrai ; écrit faux, relu faux ; clés inconnues gardées).
  - `tab_bar.rs` : `agent_tab_menu_items` (onglet d'agent avec session → « Marquer comme vu », « Copier
    l'identifiant de session » ; sans session → seul le premier ; onglet sans agent → aucun).
  - `commands.rs` : comptes de catégories mis à jour ; `every_command_is_wired` ; `next_agent_cycles`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : section Agents, aller au prochain agent qui a besoin de vous ».

### Task 6 : `scripts/macos-dev-app.sh` et notifications système (catégories, suppression, clic, sourdine)

**Files :** Create `scripts/macos-dev-app.sh`, `crates/nyris-app/src/notify.rs` ; Modify
`crates/nyris-app/src/{main.rs,settings.rs,attention/mod.rs,sidebar/menu.rs,tab_bar.rs,commands.rs,daemon_link.rs}`,
`crates/nyris-runtime/src/agents.rs`, `crates/nyris-daemon/src/terminals/osc.rs` ; Test : `#[cfg(test)]` de
`notify.rs`, `agents.rs` (runtime), `sidebar/menu.rs`, `tab_bar.rs`.

**Interfaces :**
- Consumes : tâche 3 (`AgentStates::{synced, space_of}`, `model::*`, `visible_now`), tâche 5 (`reveal_terminal`,
  `reveal_space`), tâche 8 (`AttentionInfo.imported`), tâche 2 (`Workspace.muted`) ; J6a `agent_badge::badge` ; J5d
  `Workspace.review: ReviewSummary { number, title, checks, stale }` ; `TerminalBell` (J3) ; `Settings::root_value`,
  `settings::show_warnings` ; toasts de l'app.
- Produces :
  - `scripts/macos-dev-app.sh [--release] [--bin-dir <dir>] [--out <dir>]` (POSIX `sh`, `set -eu`, macOS seulement,
    sinon sort 2 avec « macOS seulement ») : sans `--bin-dir`, `nice -n 10 cargo build -j 3 -p nyris-app -p
    nyris-daemon -p nyris-pty-host -p nyris-cli` puis binaires pris dans `target/<profil>/` (exécutables `nyris-app`,
    `nyris-daemon`, `nyris-pty-host`, `nyris` : noms vérifiés dans les `Cargo.toml`) ; avec `--bin-dir`, ces quatre
    fichiers pris là, sans cargo ; assemble `<out>/Nyris.app` (défaut `target/Nyris.app`,
    remplacé entier) : `Contents/MacOS/{nyris-app,nyris-daemon,nyris-pty-host,nyris}` (les quatre côte à côte :
    `daemon_binary()` et `hook_binary()` les cherchent à côté de l'exécutable courant) ; `Contents/Info.plist` avec
    `CFBundleIdentifier` `dev.nyris.app`, `CFBundleName` `Nyris`, `CFBundleExecutable` `nyris-app`,
    `CFBundlePackageType` `APPL`, `CFBundleShortVersionString` = version du workspace, `NSHighResolutionCapable`
    vrai ; `codesign --force --sign - ` sur chaque binaire puis sur le paquet. Affiche le chemin du paquet.
  - `nyris-runtime/src/agents.rs` : `pub fn clean_notice(s: &str, max: usize) -> String` déplacée depuis
    `terminals/osc.rs` (J6a) ; le démon l'appelle désormais ici.
  - `notify.rs` :
    - `pub(crate) struct Prefs { enabled: bool, agent_done: bool, agent_needs_you: bool, checks_failed: bool,
      terminal_bell: bool, suppress_when_focused: bool, dock_badge: bool }` ; `Prefs::read(root: &serde_json::Value,
      imported: &v1::NotificationDefaults) -> (Prefs, Vec<String>)` : clés `notifications.{enabled, agent_done,
      agent_needs_you, checks_failed, terminal_bell, suppress_when_focused, dock_badge}` de `settings.json`, sinon
      l'import, sinon les défauts d'Orca (vrai, vrai, vrai, vrai, faux, vrai, faux) ; non booléen → avertissement «
      notifications.<clé> : booléen attendu » ; ajouté à `settings::show_warnings`.
    - `pub(crate) enum Change { Done, Failed, Needs(v1::BlockKind), Notice(String) }` ; `pub(crate) fn changes(prev:
      &HashMap<String, v1::AgentState>, next: &HashMap<String, v1::AgentState>) -> Vec<(String, Change)>` : `Done` à
      l'entrée en `DONE` non vu ; `Failed` à l'entrée en `ERROR` ; `Needs(kind)` à l'entrée en `BLOCKED` ou au
      changement de motif ; `Notice` quand `notice` change et n'est pas vide ; terminal absent de `prev` = venu d'`IDLE`.
    - `pub(crate) fn agent_text(name: &str, change: &Change, title: &str, space: &str, line: &str) -> (String,
      String)` : titre « <Nom> a fini — <titre> », « <Nom> : tour en échec — <titre> », « <Nom> attend votre
      permission — <titre> », « … attend votre réponse — … », « … attend une connexion — … » ; corps = `line` non vide,
      sinon `space` ; `Notice` : titre « <titre> », corps = le texte ; `<titre>` = `AgentState.title`, sinon l'espace.
      `pub(crate) fn bell_text(title: &str, space: &str) -> (String, String)` (« Sonnerie — <titre> ») ;
      `pub(crate) fn checks_text(space: &str, number: u32, pr_title: &str) -> (String, String)` (« Vérifications en
      échec — <espace> », « PR #<n> <titre> »). Tout passe par `clean_notice(…, 256)`.
    - `pub(crate) fn allowed(p: &Prefs, category: Category, muted: bool, watched: bool) -> bool` (`Category {
      AgentDone, AgentNeeds, Checks, Bell }` ; `Failed` compte comme `AgentDone`, `Notice` comme `Bell` ; `watched` = app
      active et terminal dans `visible_now`, ignoré si `suppress_when_focused` est faux).
    - `pub(crate) fn in_app_bundle(exe: &Path) -> bool` (parent `Contents/MacOS`, ancêtre d'extension `.app`).
    - `pub(crate) struct Notifier` (global) : garde le dernier `HashMap` d'états et les dernières `checks` par espace ;
      à chaque relecture d'`AgentStates` **après** `synced` (la première relecture ne fait que poser la base), à chaque
      `TerminalBell` et à chaque instantané (`checks` passé à `failure`, `stale` faux, base posée au premier
      instantané) : `cx.show_system_notification(SystemNotification { tag, title, body, actions: vec![] })` si
      `allowed` ; étiquette = identifiant du terminal, `checks:<espace>` pour les vérifications. Sous macOS hors
      paquet (`!in_app_bundle(current_exe)`) : rien n'est envoyé, et le premier envoi évité du lancement montre le
      toast « Notifications système : lancez Nyris.app ».
    - Clic : `cx.on_system_notification_response` (posé au démarrage) → `checks:<id>` → `reveal_space`, sinon
      `reveal_terminal` ; puis `cx.activate(true)`.
  - `main.rs` : `cx.set_app_identity("dev.nyris.app", "Nyris")` avant la première fenêtre ; `Notifier` installé.
  - Sourdine : `ToggleWorkspaceMute` « Couper les notifications de cet espace » / « Réactiver les notifications de cet
    espace » (selon `Workspace.muted`, catégorie « Agents ») dans la palette, le menu de la carte (`sidebar/menu.rs`) et
    le menu de l'onglet (`tab_bar.rs`) → `workspace_update { muted: Some(!muted) }` ; libellé a11y de la carte : «,
    notifications coupées » quand `muted`.
- [ ] **Step 1 : tests rouges** :
  - `agents.rs` (runtime) : `clean_notice_strips_c1_and_bidi` (déplacé de J6a, vert).
  - `notify.rs` (purs) : `prefs_precedence` (`settings.json` faux + import vrai → faux ; import seul → import ; rien →
    défauts ; `"oui"` → avertissement, défaut) ; `changes_cases` (`working` → `done` : `Done` ; `done` → `done` : rien ;
    `blocked{permission}` → `blocked{question}` : `Needs(Question)` ; nouveau `notice` : `Notice`) ; `texts_exact`
    (« Claude a fini — Corriger le login », corps = espace ; « Claude attend votre permission — api » avec `line`
    « Claude needs your permission to use Bash » en corps ; `\u{202e}` et `\u{9b}` retirés, 300 caractères → 256) ;
    `allowed_matrix` ; `bundle_detection` (`/x/Nyris.app/Contents/MacOS/nyris-app` vrai ; `target/debug/nyris-app`
    faux).
  - `notify.rs` (harnais, faux démon `agent.v1`, `set_app_identity` posé, chemin de paquet simulé par un réglage de
    test du `Notifier`) : `no_notification_on_first_sync` (démon avec un agent `DONE` et une PR `checks: failure`
    `stale` → zéro notification) ; `done_in_background_notifies` (fenêtre inactive : `working` → `done` → une
    notification, étiquette = terminal) ; `visible_done_is_seen_not_notified` (fenêtre active, terminal affiché →
    aucune, requête 100 envoyée) ; `same_terminal_replaces_notification` (`blocked` → `working` → `blocked` →
    `delivered_system_notifications().len() == 1`) ; `muted_space_keeps_dots_without_notification` (point de carte
    présent, aucune notification) ; `checks_failure_notifies_once` ; `bell_off_by_default` ; `click_reveals_terminal`
    (`simulate_system_notification_response` → espace et onglet du terminal affichés) ; `outside_bundle_toast_once`
    (hors paquet : dix fins → aucune notification, un seul toast).
  - `sidebar/menu.rs` : `mute_item_toggles` (libellé selon `muted`, requête `WorkspaceUpdate{muted: Some(true)}`).
  - Script (`#[cfg(all(test, target_os = "macos"))]` dans `notify.rs`) : `dev_app_bundle_layout` (quatre faux exécutables
    `#!/bin/sh` dans un dossier temporaire ; `sh scripts/macos-dev-app.sh --bin-dir <tmp> --out <tmp2>`, sans cargo →
    `plutil -extract CFBundleIdentifier raw` = `dev.nyris.app`, quatre exécutables présents, `codesign --verify`
    réussit).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « notifications système des agents, sourdine par espace, Nyris.app de développement ».

### Task 7 : badge du Dock (macOS)

**Files :** Create `crates/nyris-app/src/dock.rs` ; Modify `crates/nyris-app/{Cargo.toml,src/main.rs,src/notify.rs}` ;
Test : `#[cfg(test)]` de `dock.rs`.

**Interfaces :**
- Consumes : tâche 3 `model::needs_you`, `AgentStates::space_of` ; tâche 6 `Prefs.dock_badge` ; `Workspace.muted`.
- Produces :
  - `Cargo.toml` : `[target.'cfg(target_os = "macos")'.dependencies]` `objc2 = "0.6"`, `objc2-app-kit = { version =
    "0.3.2", default-features = false, features = ["std", "NSApplication", "NSResponder", "NSDockTile"] }`,
    `objc2-foundation = { version = "0.3.2", default-features = false, features = ["std", "NSString"] }` (versions déjà
    dans `Cargo.lock`, jamais la 0.2.2) ; une ligne de commentaire le dit.
  - `dock.rs` : `pub(crate) fn badge_count(states: &AgentStates, muted: &HashSet<String>) -> usize` (terminaux
    `needs_you` hors espaces en sourdine) ; `pub(crate) fn badge_label(n: usize) -> Option<String>` (0 → `None`) ;
    `pub(crate) fn set_badge(label: Option<&str>)` : macOS `NSApplication::sharedApplication(MainThreadMarker)
    .dockTile().setBadgeLabel(…)`, ailleurs rien. Appelée par le `Notifier` après chaque relecture et chaque instantané,
    seulement quand le libellé change ; `dock_badge` faux → `None` posé une fois.
- [ ] **Step 1 : tests rouges** : `badge_counts_needs_you` (`blocked`, `done` non vu, `working`, `done` vu → 2) ;
  `badge_ignores_muted_spaces` ; `badge_label_forms` (0 → `None`, 3 → `"3"`) ; `badge_cleared_when_pref_off` (harnais :
  le `Notifier` appelle `set_badge(None)` une fois, compté par un compteur de test).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes ; `Cargo.lock` sans nouvelle entrée
  (`git diff --stat Cargo.lock` : seulement les dépendances de `nyris-app`).
- [ ] **Step 5 :** commit « app : badge du Dock des agents qui ont besoin de vous ».

### Task 9 : accessibilité, thèmes, bout en bout, notices, `features.md`

**Files :** Modify `crates/nyris-app/src/{attention/mod.rs,shell.rs}`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` ;
Test : `#[cfg(test)]` de `attention/mod.rs`, `card.rs`, `agents.rs`, `crates/nyris-daemon/tests/attention.rs`.

**Interfaces :**
- Consumes : tout ce qui précède ; gpui-kit `LiveRegion` (comme `settings_window/keybindings.rs`).
- Produces :
  - `attention/mod.rs` : `pub(crate) struct Announcer { last: HashMap<String, Instant> }` ; `Announcer::due(&mut self,
    terminal: &str, now: Instant) -> bool` (au plus une fois par minute et par terminal) ; à l'entrée d'un terminal en
    « a besoin de vous » (transitions `Needs` et `Done` de `notify::changes`, annoncées même dans un espace en
    sourdine : c'est de l'accessibilité, pas une notification), la `Shell` de la fenêtre active pose dans sa
    `LiveRegion` « <libellé de badge>, espace <espace> » (« Claude attend votre permission, espace api »).
- [ ] **Step 1 : tests rouges** :
  - `attention/mod.rs` : `announce_once_per_minute` (deux `blocked` en 30 s → une annonce ; `advance_clock(61 s)` puis
    `blocked` → une seconde).
  - `card.rs`, `agents.rs` : `agent_colors_follow_theme` (thèmes clair et sombre : chaque point de rang a la couleur
    du jeton `agent_*` du thème, et une icône ou un texte qui dit l'état sans la couleur).
  - `tests/attention.rs` (démon réel, app sans tête, `set_app_identity` posé, chemin de paquet simulé) :
    `attention_end_to_end` (espace `a` affiché, faux agent `claude` dans un terminal de `b` : hook `UserPromptSubmit` →
    carte de `b` `◉` neutre (`foreground`, icône d'activité), section Agents « Claude, espace b, travaille… » ; hook `Stop`, fenêtre inactive → carte
    succès, `b` non lu, une notification « Claude a fini — b » ; `simulate_system_notification_response` → `b`
    affiché, `AgentSeen` envoyé, état `IDLE`, point atténué).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter.
- [ ] **Step 4 :** `THIRD_PARTY_NOTICES.md` (section Orca : défauts de notification, rangs de la liste des agents,
  arguments et délais de `caffeinate`) ; `docs/features.md` (lignes retrouvées par leur texte, numéros de la spec §8) :
  l. 249 cochée « J6c » ; l. 304 `[~]` « J6c, macOS ; Linux et Windows → J14 » ; l. 337 `[~]` « agent et vérifications
  J6c, muettes ; mise à jour et sons → J14 » ; l. 338 `[~]` « focus J6c ; présence → J11 » ; l. 339 `[~]` « sourdine
  par espace, sonnerie persistante = non-lu de la sonnerie gardé en base jusqu'à l'activation (J3), non-lu des agents, marquer non lu / vu J6c ; filtres par machine → J11 » ; l. 340
  `[~]` « Dock J6c ; lanceur Linux → J14 » ; l. 342 cochée « J6c ». Portes complètes.
- [ ] **Step 5 :** commit « J6c : accessibilité, bout en bout, notices, features.md ».

## Merge notes

J6c commence après la fusion de J6a, en parallèle de J6b ; chaque implémenteur relit le fichier avant d'y toucher et ne
vise que des fonctions nommées.

- **`agent.proto`, `daemon.proto`** : J6b ajoute ses blocs (numéros disjoints, attribués au dispatch) ; le second
  fusionné garde les deux blocs. `project.proto` : J6b peut y ajouter des champs dans ses propres blocs (disjoints de 45–47 et 17–19) ; le second
  fusionné garde les deux.
- **`server.rs`** : bras et entrées de `mutates()` / `forwards` des deux plans ; le second additionne.
- **`agents/mod.rs`, `state.rs`** (J6a) : J6b y range sessions et `resumed_at` ; J6c y ajoute `seen`, `entered_done`,
  `finished`, `live_agent`, `working`. **`Input::Seen` efface `resumed_at`** : si J6b fusionne après J6c, il garde cette
  règle ; si avant, J6c l'ajoute à l'effacement que J6b a écrit.
- **`commands.rs`** : J6b et J6c créent tous deux la catégorie « Agents » ; le second garde une seule catégorie et
  additionne les comptes des tests. **`keymap/defaults.rs`** : J6c n'ajoute aucun raccourci (spec §5.20 : « aucun »
  pour ses commandes).
- **Menu de l'onglet (`tab_bar.rs`)** : J6c ajoute « Marquer comme vu », « Copier l'identifiant de session », « Couper
  les notifications de cet espace » ; si J6b a ajouté « Copier l'identifiant de session », en garder un seul.
- **`daemon_link.rs`** : J6c ajoute `space_of`, `synced`, `AttentionInfo` ; J6b y touche pour le lancement.
- **`settings_window`** : aucune page en J6c ; les interrupteurs de notification vivent dans `settings.json` seul
  (J6b ajoute la page Agents).
- **`terminals/osc.rs`** : `clean_notice` part dans `nyris-runtime` (tâche 6) ; J6b n'y touche pas.
- **`status_bar.rs`** : J6c ajoute `Item::Awake` ; J6d ajoutera « Limites ».
- **`windows/title.rs`** (J4c) : la signature de `window_title` change (`Marker`) ; ses appelants sont dans `shell.rs`.
- **`upkeep/cleanup/evidence.rs`** (J5e) : une condition de plus dans `collect`.
- **`docs/features.md`, `THIRD_PARTY_NOTICES.md`** : le second fusionné garde les lignes des deux.

## Reports : où ils vont

| Report | Sort |
|---|---|
| Sons des notifications (gpui 0.3.0 n'a pas de son) | J14 |
| Notifications sans app (ntfy), présence (absent), filtres par machine | J11 |
| Notifications sous Windows, badge du lanceur Linux, éveil sous Linux et Windows | J14 |
| Page de réglages des notifications (interrupteurs dans `settings.json` en J6c) | J14 avec les réglages |
| Élément « Limites » de la barre d'état | J6d |

## Décisions du planificateur

1. **Blocs du dispatch, pas les numéros de la spec §5.18** : `AgentSeen` est la requête 100 (la spec la disait 91 ; 100
   y était `AttributionGet` de J6e, renuméroté par son propre plan).
2. **Les réglages d'Orca rangés par J6a arrivent à l'app par `AttentionGet`** (requête 101, réponse 52 typée
   `NotificationDefaults`) : sans elle, l'import de notifications et d'éveil serait une donnée morte, et l'app ne lit
   pas `daemon_settings`.
3. **Réglage d'éveil en `daemon_settings` (`agents.keep_awake`), basculé par une commande de palette (macOS)** : la
   spec en fait un réglage du démon (§5.17) ; l'état tenu arrive par l'événement 17 `AwakeChanged` (la spec interdit
   de toucher `Status` en J6).
4. **Notifications pilotées par l'app, sur les transitions vues après la première relecture** : l'app a déjà les états
   (`AgentStates`) ; seule la première lecture pose la base, d'où ni rafale au lancement ni à la reconnexion.
5. **Titre d'une notification = `AgentState.title`, sinon l'espace** : « — Bash » de la spec suppose le nom de l'outil,
   qu'`AgentState` (J6a) ne porte pas ; le message de hook de Claude (« … permission to use Bash ») va en corps.
6. **Le texte est nettoyé une seule fois, à la construction de la notification**, par `clean_notice` déplacée dans
   `nyris-runtime` : le message de hook n'est que tronqué par J6a.
7. **Hors paquet détecté par le chemin de l'exécutable** (`*.app/Contents/MacOS/`) : `cx.app_path()` réussit aussi pour
   un binaire nu (`NSBundle mainBundle` n'est jamais nul).
8. **Table terminal → espace dans `AgentStates`, remplie par `TerminalList`** (qui porte `workspace_id`) : aucun champ
   ajouté aux messages de J6a ; relue seulement quand un terminal inconnu apparaît.
9. **Le badge du Dock ignore les espaces en sourdine** : c'est une surface du système, comme la notification ; les
   pastilles internes restent.
10. **« Relancé » s'efface par le même `AgentSeen`** : l'app l'envoie aussi pour un terminal visible qui porte
    `resumed_at`.
11. **`caffeinate` testé avec un faux programme et des délais courts injectés (`Timing`)** : une horloge simulée
    sauterait avant que la sortie réelle d'un enfant soit vue.
12. **`Change::Notice` ne vise que les terminaux sans agent** : J6a range OSC 9 / 777 dans `line` pour un terminal
    d'agent et dans `notice` sinon ; pour un agent, ce texte arrive en corps de sa notification d'état. Catégorie coupée
    par défaut.
13. **« La carte n'est jamais en veille tant qu'un agent y vit » tient sans code** : un agent vit dans un terminal
    vivant, que `dot()` de J3 compte déjà ; J6c ajoute seulement la liste des agents à la confirmation de veille.

## Vérification manuelle : non vérifiée, à faire par le propriétaire

À ajouter à la note du coffre « Nyris - J6 vérifications manuelles (à faire) ». Mac AZERTY, `NYRIS_HOME`,
`CLAUDE_CONFIG_DIR` et `CODEX_HOME` temporaires ; Nyris lancé depuis `target/Nyris.app` (`scripts/macos-dev-app.sh`).

- Première notification : macOS demande l'autorisation ; reconstruire le paquet et relancer : noter si macOS la
  redemande (spec : à observer).
- `claude` dans un espace non affiché, une commande à permission, fenêtre au second plan → notification muette « Claude
  attend votre permission — … » ; clic → fenêtre, espace et onglet montrés ; fin → « ● » puis titre propre une fois vu.
- Sourdine de l'espace : pastilles gardées, aucune notification. Badge du Dock activé : nombre juste.
- Avant d'ouvrir `Nyris.app`, arrêter tout démon de développement (`nyris daemon stop`) : le démon du paquet démarre
  alors, et `NYRIS_HOOK` vise la CLI du paquet.
- `cargo run -p nyris-app` (binaire nu) : un seul toast « Notifications système : lancez Nyris.app ».
- Éveil activé, un agent qui travaille : `pmset -g assertions` montre `caffeinate` ; 60 s après la fin, plus rien.
- VoiceOver : section Agents (« Claude, espace login, a fini il y a 2 min »), carte, annonce « attend votre
  permission ».
