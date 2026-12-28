# J11f — Plusieurs machines dans l'app : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j11*.md` et la spec
> `2026-12-28-j11-relay-distant-mobile-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** septième plan de J11 (spec §7), **après la fusion de J11d et J11e, en parallèle de J11i** (un agent
lourd chacun). Il apprend au bureau les machines multiples : une session de l'app par hôte à travers le tunnel du démon
local, la barre de gauche par machine, « Exécuter sur », la pression des hôtes, la taille tenue par un appareil, les
commandes rapides dans le démon, les emplacements par hôte, le pilotage de l'interface accordé, les fenêtres par projet
et les liens d'invite. Ensuite : J11g ∥ J11h (après J11f **et** J11i).

**Goal :** à la fin de J11f, l'app de bureau montre, dans une seule barre de gauche, les projets et espaces de la
machine locale et de chaque machine appairée (teinte, état, instantané grisé hors ligne) ; un espace se crée « sur »
une machine choisie ou automatiquement sur la moins chargée ; chaque requête part vers l'hôte de son entité, jamais un
autre ; la puce « Taille tenue par … — Reprendre » rend la taille au bureau ; les commandes rapides vivent dans le
démon de chaque machine ; `nyris project setup --host` pose un emplacement sur une autre machine ; une machine accordée
pilote la fenêtre sous une bannière ; `nyris://prompt?…` ouvre un brouillon jamais envoyé seul.

**Architecture :**
- **Protocole** : section `// J11f` de `hosts.proto` ; capacité `hosts.v1` (`CAP_HOSTS`) ; `Request` 312–327,
  `Response` 152–157, `Event` 48–53, `AppCommand` 27–28, `Error.host_id` (8), `ProjectSettings` 22–23,
  `ProjectSettingsSet` 11–12, champs 140–149 de messages existants, 50–59 de `RemoteHost` (table de J11a1).
- **Démon** : module neuf `crates/nyris-daemon/src/hosts/{mod.rs,pressure.rs,quick.rs,setup.rs,app_control.rs,
  snapshot.rs}`, `crates/nyris-daemon/src/db/hosts.rs` ; `link/tunnel.rs` (J11a2) gagne `Tunnels::request` (une
  requête du démon local vers un hôte, sur un tunnel qu'il ouvre lui-même), repris par J11j et J11l.
- **App** : module neuf `crates/nyris-app/src/hosts/{mod.rs,session.rs,snapshot.rs,run_on.rs,banner.rs,
  prompt_link.rs}` ; `sidebar/machines.rs`, `settings_window/machines.rs`, `terminal/{pilot_chip.rs,echo.rs}`.
- **Runtime** : `crates/nyris-runtime/src/hosts.rs` (choix automatique, pur ; repris par J11j) et
  `crates/nyris-runtime/src/prompt_link.rs` (analyse de `nyris://prompt`, pure ; reprise par J11g, J11h par goldens).
- **CLI** : `crates/nyris-cli/src/{quick_command.rs,project_setup.rs}`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, gpui `=0.3.0`, `nyris-link` (J11a1, échos
de J11d T1), `libc` (Unix), `windows-sys` (feature neuve `Win32_System_SystemInformation`). **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j11-relay-distant-mobile-design.md` : §5.9 (portées, cas tranchés) ;
§5.15 en entier ; §5.16 ; §5.17 ; §5.18 ; §5.19 ; §5.27 (`remote_hosts`, `quick_commands`, `devices.app_control`,
`terminals.opened_by`) ; §5.28 ligne J11f ; §7 « J11f » ; §8 l. 111, 134, 136, 242, 356, 473, 563, 568, 577, 578,
580, 585, 589, 594–598, 603, 605, 606, 609, 623, 640, 677 et « Reportés vers J11 » (J3, J4). Plans amont :
`2026-12-24-j11a1-lien-portees.md` (numéros, portées, `PILOT_RETURN`, `meta.desktop_pilot`, migration `0016`),
`2026-12-24-j11a2-appairage-tunnels.md` (`Tunnels`, `connect_host`, `remote_hosts`, Réglages > Appareils),
`2026-12-24-j11b-serveur-relais-chemins.md` (`Resilient`, `ConnLog`, `versions::verdict`),
`2026-12-24-j11d-android-piloter.md` (`nyris_link::echo::Predictor`, goldens `crates/nyris-daemon/tests/goldens.rs`),
`2026-12-24-j4c-fenetres.md` (`windows/mod.rs`), `2026-12-24-j4d-navigation-statut.md` (`jump/`, `status_bar.rs`),
`2026-12-24-j5d-hebergeurs.md` (`review/{panel.rs,page.rs}`), `2026-12-24-j8a-socle-cli.md` (`AppRelay`,
`app_command.rs`, `confirm.rs`, `cli.proto`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local
`/Users/e-pluchart/projects/perso/.refs/orca` : `src/main/remote-layout-snapshot/*`,
`src/main/host-repo-catalog-snapshot/*`, `src/renderer/src/components/machine-identity/*`, `src/main/providers/
{execution-host-provider-dispatch.ts,ssh-host-not-served-error.ts}`, `src/renderer/src/components/terminal-pane`
(puce de taille tenue, écho), `src/main/window` (fenêtres par projet), `src/cli/hosts/execution-host-flag.ts`. Lus
pour le comportement ; aucun code copié tel quel.

**Écart avec la spec §7 :** aucun dans l'ordre (douze tâches). Précisions :
- **Clé des commandes rapides** : la spec dit `terminal.quickCommands` ; le code réel (J2,
  `crates/nyris-app/src/terminal/quick_commands.rs`) lit la clé racine `quick_commands` de `settings.json`, avec
  `"project": "<id>"` pour une entrée de projet. L'import lit cette clé-là, une seule fois (marque
  `quick_commands_imported_at` à la racine de `settings.json` et `quickCommands.importedAt` dans les réglages du
  démon) ; les commandes du fichier du dépôt (J3c, `verbatim`) restent dans le dépôt.
- **Sonde de pression** : la spec parle de « la sonde de J4d » ; le plan J4d n'en pose aucune. J11f écrit la sienne
  (`hosts/pressure.rs`) sans crate neuf.
- **Instantanés** : requêtes neuves `HostSnapshotSet` et `HostSnapshotGet` (locales, bloc de J11f) ; l'app compose
  l'instantané (format à elle, JSON versionné), le démon local le garde dans `remote_hosts.snapshot` (≤ 1 Mio). La spec
  dit « gardé par le démon local » sans nommer la requête.
- **Accord de pilotage** : il vit sur `devices.app_control` (l'identité qui se connecte) ; `remote_hosts.app_control`
  (posée par J11a1) n'est pas lue par J11f.
- **`AppCommandDone`** reste `SCOPE_LOCAL_ONLY` (seule l'app locale répond) ; seul `AppCommandSend` s'ouvre au lien.

## Numéros

Table de J11a1, ligne J11f (nombres réels) :
- `Request` **312…327** : 312 `host_pressure_subscribe`, 313 `machine_name_set`, 314 `project_setup_create`, 315
  `project_setup_list`, 316 `project_setup_update`, 317 `project_setup_delete`, 318 `quick_command_list`, 319
  `quick_command_set`, 320 `quick_command_delete`, 321 `quick_command_import`, 322 `terminal_take_back`, 323
  `app_control_set`, 324 `host_snapshot_set`, 325 `host_snapshot_get`, 326–327 réserve.
- `Response` **152…157** : 152 `host_pressure`, 153 `project_setups`, 154 `quick_commands`, 155 `host_snapshot`,
  156–157 réserve.
- `Event` **48…53** : 48 `host_pressure_changed`, 49 `quick_commands_changed`, 50 `terminal_pilot`, 51
  `app_control_banner`, 52–53 réserve.
- `AppCommand` (`cli.proto`) **27…28** : 27 `prompt_open`, 28 `machine_show`.
- `Error` (`worktree.proto`) **8** `host_id`.
- `ProjectSettings` **22** `new_workspaces_on`, 23 réserve ; `ProjectSettingsSet` **11** `new_workspaces_on`, 12
  réserve.
- Champs de messages existants (**140–149**) : `Status` 140 `machine_name` ; `Device.app_control` : **Amendement (pré-vol J11, C1)** champ 13 de J11a1, repris tel quel, rien déclaré ici ;
  `TerminalInfo` 140 `pilot_label`, 141 `pilot_kind`.
- `RemoteHost` (`link.proto`, créé par J11a1) : **50** `snapshot_at_ms`.
- Aucune migration (colonnes de `0016_link.sql`). Capacité `hosts.v1`.

**Portées** (option `(nyris.scope)` posée par la tâche 1 ; table de J11a1 T6 et spec §5.9) :

| Requête | Portée | Pourquoi |
|---|---|---|
| `HostPressureSubscribe`, `ProjectSetupList`, `QuickCommandList` | `SCOPE_READ` | lectures |
| `ProjectSetupCreate`, `ProjectSetupUpdate`, `TerminalTakeBack` | `SCOPE_CONTROL` | famille « projets (dossier, clonage, création sur l'hôte) », taille d'un terminal |
| `ProjectSetupDelete` | `SCOPE_CONTROL`, et `delete_files` passe `confirm::human_gesture` (sinon `confirm::refusal`) | destructif seulement avec les fichiers |
| `QuickCommandSet`, `QuickCommandDelete` | `SCOPE_CONTROL_HUMAN_KIND` (cas tranché de J11a1) ; en local, garde humaine de J8a | une commande rapide s'exécute plus tard d'un clic humain |
| `MachineNameSet`, `QuickCommandImport`, `AppControlSet`, `HostSnapshotSet`, `HostSnapshotGet` | `SCOPE_LOCAL_ONLY` | identité, réglages de l'app locale, pilotage de l'interface (§5.9) |
| `AppCommandSend` (J8a) | passe de `SCOPE_LOCAL_ONLY` à `SCOPE_CONTROL`, avec l'accord de pilotage vérifié dans le bras | §5.19 |

## Règles du coordinateur

0. **Jamais deux hôtes mêlés** : toute entité de l'app (projet, espace, terminal, chat) est indexée par
   `(host_id, id)` ; une requête part par la session de son hôte, jamais par une autre ; hôte hors ligne →
   `host_offline` avec `Error.host_id`, rien n'est rejoué ailleurs. Propriétaire : **tâche 4**.
1. **Pilotage de l'interface seulement accordé** : `AppCommandSend` reçu par le lien n'atteint l'app que si l'appareil
   **de la connexion** (`conn.link.device_id`) a `app_control`, sans délégation (aucun rebond) ; l'accord se pose par un
   geste humain local ; la bannière est montrée tant que dure le pilotage. Propriétaire : **tâche 10**.
2. **Une commande rapide n'est écrite que par un humain** : sur le lien, genres `Mobile` et `Desktop` (portée de
   J11a1) ; en local, un appelant dans un terminal marqué agent (`agent_marked`, J8a) est refusé. Propriétaire :
   **tâche 8**.
3. **Un lien d'invite n'envoie jamais rien** : `nyris://prompt?…` remplit un brouillon ; l'envoi reste un geste.
   Propriétaire : **tâche 11**.

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10 → 11 → 12**, une voie (un agent lourd ; J11i tourne à côté). Fichiers
partagés avec J11i : `proto/nyris/v1/{daemon.proto,hosts.proto,link.proto,cli.proto,worktree.proto}`,
`crates/nyris-protocol/src/lib.rs`, `crates/nyris-cli/src/main.rs`, `crates/nyris-app/src/{commands.rs,
settings_window/mod.rs}` : lignes ajoutées seulement, le second fusionné garde les deux (règle de J11a1).

| Tâche | Fichiers touchés |
|---|---|
| 1 | `proto/nyris/v1/{hosts.proto,daemon.proto,link.proto,cli.proto,worktree.proto,terminal.proto}`, `nyris-protocol/src/lib.rs`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{hosts/mod.rs,server.rs,lib.rs}` |
| 2 | `nyris-app/src/hosts/{mod.rs,session.rs}`, `nyris-app/src/{daemon_state.rs,main.rs}` |
| 3 | `nyris-ui/src/tokens.rs`, `nyris-app/src/{sidebar/machines.rs,sidebar/mod.rs,hosts/snapshot.rs}`, `nyris-daemon/src/{hosts/snapshot.rs,db/hosts.rs}` |
| 4 | `nyris-runtime/src/hosts.rs`, `nyris-app/src/hosts/run_on.rs`, dialogue de création de J3, `nyris-daemon/src/link/tunnel.rs` (`Error.host_id`) |
| 5 | `nyris-app/src/{jump/model.rs,jump/mod.rs,status_bar.rs}` |
| 6 | `nyris-daemon/src/hosts/pressure.rs`, `Cargo.toml` (`windows-sys`), `nyris-app/src/settings_window/{machines.rs,mod.rs}`, `sidebar/machines.rs` |
| 7 | `nyris-daemon/src/terminals/mod.rs`, `nyris-app/src/terminal/{pilot_chip.rs,echo.rs,mod.rs}` |
| 8 | `nyris-daemon/src/{hosts/quick.rs,db/hosts.rs}`, `nyris-app/src/terminal/quick_commands.rs`, `nyris-cli/src/quick_command.rs` |
| 9 | `nyris-daemon/src/{hosts/setup.rs,link/tunnel.rs,projects/{config.rs,trust.rs,clone.rs}}`, `nyris-cli/src/project_setup.rs`, `nyris-app/src/hosts/snapshot.rs` |
| 10 | `nyris-daemon/src/{hosts/app_control.rs,app_relay.rs,link/scope.rs}`, `nyris-app/src/{hosts/banner.rs,settings_window/{machines.rs,devices.rs}}` |
| 11 | `nyris-runtime/src/prompt_link.rs`, `nyris-app/src/{hosts/prompt_link.rs,app_command.rs,windows/mod.rs,review/panel.rs}`, `Info.plist` du paquet (J6c) |
| 12 | `nyris-daemon/tests/{hosts.rs,goldens.rs}`, `crates/nyris-link/goldens/*.json`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

## Global Constraints

- Celles de J11a1 valent sans changement : `nice -n 10` devant tout processus long, `cargo -j 3`,
  `--test-threads=3`, `nyris-pty-host` construit avant les tests du démon (`nice -n 10 cargo build -j 3 -p
  nyris-pty-host`), `NYRIS_REQUIRE_DAEMON_TESTS=1`, clippy Windows du démon quand il change (`nice -n 10 cargo clippy
  -j 3 -p nyris-daemon --target x86_64-pc-windows-msvc --all-targets -- -D warnings`) ; MPL-2.0 admise pour une
  dépendance non modifiée, GPL interdite ; aucun code de Zed, Kitty ou Ghostty lu.
- Les tests multi-machines lancent **deux ou trois démons** sur la boucle locale (`NYRIS_HOME` temporaires, appairés
  par l'aide de test de J11a2) ; aucun test ne joint le réseau.
- Valeurs de la spec, mot pour mot : pression « toutes les 5 s tant qu'un client est abonné » ; « chargée » au-delà de
  « 1,5 de charge par cœur ou 90 % de mémoire » ; instantané « ≤ 1 Mio par hôte » ; écho automatique « au-delà de
  30 ms d'aller-retour » ; retour de taille « 3 s » (J11a1) ; « 200 commandes par machine ».
- Huit teintes de machine désaturées (`NyrisTokens.machine_accents`), contraste AA contre le fond ; l'accent de
  l'interface reste l'ambre `#e0a458` (direction « Atelier », graphite `#0e0f11`), jamais une teinte de machine.
- Textes en français ; commits `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, messages en
  français.

## Review Focus

1. **Une requête qui part vers le mauvais hôte** : deux hôtes ont un espace de même identifiant ; un terminal créé dans
   l'espace de B n'atteint jamais A ; B hors ligne → `host_offline` avec `host_id = B`, aucune requête vers A. →
   tâche 4 (`route_never_mixes_hosts`, `offline_host_error_names_host`).
2. **Un pilotage sans accord ou par rebond** : `AppCommandSend` d'une machine sans `app_control` → `scope_denied` ;
   accordée mais arrivée par un rebond (délégation présente) → `scope_denied` ; accordée et directe → commande
   exécutée et `AppControlBanner { active: true }`. → tâche 10 (`app_control_required`, `app_control_no_bounce`,
   `app_control_banner_shown`).
3. **Une commande rapide plantée par un agent** : `QuickCommandSet` par une machine `Cli` du lien → `scope_denied` ;
   par la CLI locale lancée dans un terminal marqué agent → refus ; par l'app → accepté. → tâche 8
   (`quick_command_human_only`).
4. **Un lien d'invite qui envoie** : `nyris://prompt?text=…` ouvre le composer rempli, aucun `ChatSend` ni
   `AgentSend` ; paramètres inconnus ignorés ; texte > 16 Kio refusé. → tâche 11 (`prompt_link_never_sends`,
   `prompt_link_parse_limits`).
5. **Une taille rendue trop tôt ou jamais** : le téléphone pilote, puis « Reprendre » → la taille du bureau revient
   tout de suite et `TerminalPilot` vide est publié ; une connexion `READ` ne pilote jamais. → tâche 7
   (`take_back_restores_desktop_size`, `read_scope_never_pilot`).

---

### Task 1 : contrat `hosts.proto` (blocs J11f), capacité `hosts.v1`

**Files :** Create `crates/nyris-daemon/src/hosts/mod.rs` ; Modify `proto/nyris/v1/{hosts.proto,daemon.proto,
link.proto,cli.proto,worktree.proto,terminal.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,lib.rs}` ; Test : `nyris-protocol`
(`#[cfg(test)]` de `lib.rs`), `crates/nyris-daemon/tests/hosts.rs` (neuf).

**Interfaces :**
- Consumes : `hosts.proto` vide (J11a1 T1) ; option `(nyris.scope)`, `every_request_has_explicit_scope`,
  `sensitive_requests_classified` (J11a1 T6) ; `Checkout` (`project.proto`).
- Produces :
  - `hosts.proto`, section `// J11f` (`import "nyris/v1/project.proto";` en tête) :
    - `HostPressureSubscribe { bool on = 1; }` ; `HostPressure { double load1 = 1; uint32 cores = 2; uint64 mem_total
      = 3; uint64 mem_used = 4; uint64 swap_total = 5; uint64 swap_used = 6; bool loaded = 7; int64 at_ms = 8; }` ;
      `HostPressureChanged { HostPressure pressure = 1; }` ;
    - `MachineNameSet { string name = 1; }` ;
    - `ProjectSetupClone { string url = 1; string parent = 2; }` ; `ProjectSetupCreate { string project_id = 1;
      string host_id = 2; oneof method { string existing_path = 3; ProjectSetupClone clone = 4; string create_parent =
      5; } }` ; `ProjectSetupList { string project_id = 1; }` ; `ProjectSetups { repeated Checkout checkouts = 1; }` ;
      `ProjectSetupUpdate { string checkout_id = 1; optional string path = 2; optional string setup_state = 3; }` ;
      `ProjectSetupDelete { string checkout_id = 1; bool delete_files = 2; }` ;
    - `QuickCommand { string id = 1; string project_id = 2; string kind = 3; string title = 4; string body = 5; string
      agent = 6; bool submit = 7; int32 sort = 8; int64 updated_at_ms = 9; }` (`kind` : `terminal` ou `agent`) ;
      `QuickCommandList { string project_id = 1; }` ; `QuickCommands { repeated QuickCommand items = 1; bool imported =
      2; }` ; `QuickCommandSet { QuickCommand item = 1; }` ; `QuickCommandDelete { string id = 1; }` ;
      `QuickCommandImport { repeated QuickCommand items = 1; }` ; `QuickCommandsChanged {}` ;
    - `TerminalTakeBack { string terminal_id = 1; bool all = 2; }` ; `TerminalPilot { string terminal_id = 1; string
      label = 2; string client_kind = 3; string device_id = 4; }` (`label` vide : le bureau pilote) ;
    - `AppControlSet { string device_id = 1; bool allowed = 2; bool revoke_all = 3; }` ; `AppControlBanner { string
      device_id = 1; string label = 2; bool active = 3; }` ;
    - `HostSnapshotSet { string host_id = 1; bytes snapshot = 2; }` ; `HostSnapshotGet { string host_id = 1; }` ;
      `HostSnapshot { string host_id = 1; bytes snapshot = 2; int64 at_ms = 3; }`.
  - `daemon.proto` : variantes `Request` 312–325, `Response` 152–155, `Event` 48–51 (noms ci-dessus), chaque requête
    avec son option `(nyris.scope)` (table « Portées ») ; `AppCommandSend` passe à `SCOPE_CONTROL` ; `Status`
    `string machine_name = 140;` ; rien sur `Device` (**Amendement (pré-vol J11, C1)** : `bool app_control = 13` existe depuis J11a1).
  - `terminal.proto` : `TerminalInfo` `string pilot_label = 140; string pilot_kind = 141;`.
  - `worktree.proto` : `Error` `string host_id = 8;` ; `ProjectSettings` `string new_workspaces_on = 22;` ;
    `ProjectSettingsSet` `optional string new_workspaces_on = 11;` (`""` : locale ; `auto` ; ou un `host_id`).
  - `link.proto` : `RemoteHost` `int64 snapshot_at_ms = 50;`.
  - `cli.proto` : `AppCommand.kind` gagne `PromptOpen prompt_open = 27; MachineShow machine_show = 28;` avec
    `PromptOpen { string host_id = 1; string project_id = 2; string workspace_id = 3; string agent = 4; string text = 5;
    string pr = 6; }` et `MachineShow { string host_id = 1; }`.
  - `lib.rs` : `pub const CAP_HOSTS: &str = "hosts.v1";` annoncée par le démon ; le client : une méthode par requête,
    `require(CAP_HOSTS)` (« Ce démon ne gère pas hosts.v1 », message de J8a).
  - `hosts/mod.rs` : `pub(crate) struct Hosts` (dans `State`), bras vides qui rendent `unsupported` jusqu'à leur tâche.
  - test `sensitive_requests_classified` (code de J11a1) : la ligne `AppCommandSend` passe à `Control` ; les lignes
    J11f s'ajoutent (`QuickCommandSet`, `QuickCommandDelete` → `ControlHumanKind` ; `MachineNameSet`,
    `QuickCommandImport`, `AppControlSet`, `HostSnapshotSet`, `HostSnapshotGet` → `LocalOnly`). Le fichier du plan
    J11a1 n'est pas touché.
- [ ] **Step 0 : numéros libres** : `grep -n "= 31[2-9];\|= 32[0-7];" proto/nyris/v1/daemon.proto` (dans `oneof
  method`), `= 15[2-7];` (`Response`), `= 4[89];\|= 5[0-3];` (`Event`), `= 2[78];` (`AppCommand`), `= 8;` (`Error`),
  `= 2[23];` (`ProjectSettings`), `= 1[12];` (`ProjectSettingsSet`), `= 14[0-9];` dans `Status`, `Device`,
  `TerminalInfo`, `= 5[0-9];` dans `RemoteHost` → aucun pris. Un numéro pris : renuméroter dans le bloc et mettre à
  jour la table de J11a1 avant tout (règle de la table).
- [ ] **Step 1 : tests rouges** : `nyris-protocol` : `hosts_messages_roundtrip` (chaque message neuf, champs non
  vides) ; `every_request_has_explicit_scope` (vert seulement avec les options posées) ;
  `sensitive_requests_classified` (lignes ci-dessus) ; `tests/hosts.rs` : `hosts_capability_announced`
  (`HelloAck.capabilities` contient `hosts.v1`) ; `local_only_hosts_requests_refused_over_link` (appareil `control` :
  `MachineNameSet`, `QuickCommandImport`, `AppControlSet`, `HostSnapshotSet` → `local_only`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host && NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo
  test -j 3 -p nyris-protocol -p nyris-daemon -- --test-threads=3 hosts_ every_request sensitive_requests
  local_only_hosts` → FAIL.
- [ ] **Step 3 :** écrire le contrat, la capacité, les bras vides.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « protocole : hosts.proto (J11f), capacité hosts.v1 ».

### Task 2 : registre des hôtes et sessions de l'app par tunnel, reconnexion, versions

**Files :** Create `crates/nyris-app/src/hosts/{mod.rs,session.rs}` ; Modify `crates/nyris-app/src/{daemon_state.rs,
main.rs}` ; Test : `#[cfg(test)]` de `hosts/session.rs`, `crates/nyris-daemon/tests/hosts.rs`.

**Interfaces :**
- Consumes : `RemoteHostList`, `RemoteHostsChanged`, `RemoteHostStatus` (J11a1/J11a2) ; `client::connect_host(paths,
  host, ClientKind::Desktop)` (J11a2 T4 : le démon local prouve le genre par `proven_kind`) ; `Resilient`, `ConnLog`,
  `versions::verdict` (J11b T7, T8) ; `daemon_state.rs` (session locale).
- Produces :
  - `hosts/mod.rs` : `pub struct HostKey(pub String)` (`""` = local) ; `pub enum HostState { Local, Connected,
    Connecting, Offline, TooOld { remote: u32 } }` ; `pub struct HostEntry { pub host: v1::RemoteHost, pub state:
    HostState, pub caps: Vec<String>, pub session: Option<HostSession>, pub rtt_ms: Option<u32> }` ; `pub struct
    Hosts` (`Global` de gpui) : `entries(&self) -> &[HostEntry]` (local d'abord, puis par nom), `session(&self, host:
    &HostKey) -> Result<&HostSession, v1::Error>` (`host_offline` avec `Error.host_id` sinon), `reconnect(&mut self,
    host, cx)`.
  - `hosts/session.rs` : `pub struct HostSession` : connexion par `connect_host`, enveloppée de `Resilient` (une
    requête ambiguë n'est jamais renvoyée, sauf les requêtes à `client_op_id`) ; événements remis au `Hosts` sous la
    clé de l'hôte ; reprise à la reconnexion (abonnements rouverts : projets, terminaux, pression) ; un hôte trop ancien
    (`verdict` → `TooOld`) n'ouvre aucune session et montre « trop ancienne ».
  - Ouverture : au lancement, chaque `RemoteHost` avec `reconnect_on_launch` ; à `RemoteHostsChanged`, nouvelles
    entrées ouvertes, retirées fermées ; `RemoteHostStatus` met l'état à jour.
- [ ] **Step 1 : tests rouges** : `session.rs` (faux démon de test) : `opens_one_session_per_host` ;
  `too_old_never_opens` ; `reconnect_reopens_subscriptions` ; `ambiguous_request_not_resent` ; `tests/hosts.rs`
  (deux démons A, B appairés en `machine`) : `app_tunnel_is_desktop_on_b` (session ouverte par un faux exécutable de
  l'app → sur B, `HelloAck.link.client_kind = DESKTOP` ; processus de test ordinaire → `CLI`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon --
  --test-threads=3 opens_one_session too_old_never reconnect_reopens ambiguous_request app_tunnel_is_desktop` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « app : une session par machine à travers le tunnel du démon local ».

### Task 3 : barre de gauche par machine, couleurs, états, instantanés (projets, dispositions)

**Files :** Create `crates/nyris-app/src/{sidebar/machines.rs,hosts/snapshot.rs}`,
`crates/nyris-daemon/src/{hosts/snapshot.rs,db/hosts.rs}` ; Modify `crates/nyris-ui/src/tokens.rs`,
`crates/nyris-app/src/sidebar/mod.rs`, `crates/nyris-daemon/src/{db.rs,hosts/mod.rs}` ; Test : `#[cfg(test)]` de ces
fichiers, `crates/nyris-daemon/tests/hosts.rs`.

**Interfaces :**
- Consumes : `Hosts` (tâche 2) ; `remote_hosts.snapshot`, `remote_hosts.accent` (0–7) ; `NyrisTokens` (`from_theme`).
- Produces :
  - `tokens.rs` : `pub machine_accents: [Hsla; 8]` (teintes désaturées, AA contre `background` dans les thèmes clair
    et sombre ; l'ambre n'en fait pas partie).
  - `sidebar/machines.rs` : une section par machine, locale d'abord ; en-tête : pastille de teinte, nom, état
    (« connectée », « connexion… », « hors ligne — Reconnecter », « trop ancienne ») ; hors ligne, l'arbre vient de
    l'instantané, grisé, actions d'écriture désactivées (« Cette machine est hors ligne »).
  - `hosts/snapshot.rs` (app) : `pub struct Snapshot { version: u32, projects: Vec<SnapProject>, workspaces:
    Vec<SnapWorkspace>, tabs: Vec<SnapTab>, layouts: Vec<SnapLayout> }` (serde JSON, `version = 1`) ; écrit au plus une
    fois toutes les 5 s par hôte connecté (`HostSnapshotSet`) ; refusé côté app au-delà de 1 Mio (le plus ancien des
    onglets retiré d'abord) ; `forget_workspace(&mut self, id)` (tâche 9).
  - démon `hosts/snapshot.rs` + `db/hosts.rs` : `Db::host_snapshot_set(&self, host_id, bytes, at_ms)` (> 1 048 576
    octets → `invalid_argument` « instantané de plus de 1 Mio ») ; `Db::host_snapshot_get` ; bras `host_snapshot_set`,
    `host_snapshot_get` ; `RemoteHost.snapshot_at_ms` rempli par `RemoteHostList`.
- [ ] **Step 1 : tests rouges** : `tokens.rs` : `machine_accents_aa_both_themes` ; `sidebar/machines.rs` :
  `local_first_then_by_name` ; `offline_uses_snapshot_greyed` ; `state_labels` ; `hosts/snapshot.rs` :
  `snapshot_capped_1mib` ; `snapshot_roundtrip_v1` ; `tests/hosts.rs` : `host_snapshot_persisted` (écrit, démon
  relancé, relu) ; `host_snapshot_over_1mib_refused`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-ui -p nyris-app -p nyris-daemon
  -- --test-threads=3 machine_accents local_first offline_uses state_labels snapshot_ host_snapshot` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « barre de gauche par machine : teintes, états, instantanés hors ligne ».

### Task 4 : « Exécuter sur », automatique, routage par hôte, `host_offline`

**Files :** Create `crates/nyris-runtime/src/hosts.rs`, `crates/nyris-app/src/hosts/run_on.rs` ; Modify
`crates/nyris-runtime/src/lib.rs`, le dialogue de création d'espace de J3 (`crates/nyris-app/src/sidebar/create*.rs`,
nom relevé par `grep -ln WorkspaceCreate crates/nyris-app/src`), `crates/nyris-app/src/hosts/mod.rs`,
`crates/nyris-daemon/src/link/tunnel.rs` ; Test : `#[cfg(test)]` de `runtime/hosts.rs`, `run_on.rs`,
`crates/nyris-daemon/tests/hosts.rs`.

**Interfaces :**
- Consumes : `Hosts::session` (tâche 2) ; `ProjectSettings.new_workspaces_on` ; `HostPressure` (tâche 6 ; avant elle,
  `pick_auto` reçoit `None`) ; `checkouts` de chaque hôte (`ProjectSnapshot`).
- Produces :
  - `runtime/hosts.rs` (pur) : `pub struct Candidate { pub host_id: String, pub is_local: bool, pub connected: bool,
    pub has_checkout: bool, pub pressure: Option<Pressure> }` ; `pub struct Pressure { pub load1: f64, pub cores: u32,
    pub mem_used: u64, pub mem_total: u64 }` ; `pub fn score(p: &Pressure) -> f64` (le plus grand de `load1 / cores /
    1.5` et `mem_used / mem_total / 0.9`) ; `pub fn loaded(p: &Pressure) -> bool` (`score > 1.0`) ; `pub fn
    pick_auto(c: &[Candidate]) -> Option<&str>` (connectés avec emplacement ; plus petit score ; égalité ou pression
    inconnue → locale) ; repris par J11j (`--on auto`).
  - `run_on.rs` : sélecteur « Exécuter sur » du dialogue de création (défaut : réglage « Nouveaux espaces sur » du
    projet, sinon « Cette machine ») ; liste : machines où le projet a un emplacement, puis « Automatique », puis
    « Mettre en place sur… » (tâche 9) ; la création part par la session de l'hôte choisi.
  - Routage : chaque action de l'app porte `HostKey` ; `Hosts::session` refuse un hôte hors ligne avec `host_offline`
    (toast « <machine> est hors ligne — Reconnecter ») ; aucune requête ne se rejoue sur un autre hôte.
  - `tunnel.rs` : chaque erreur de tunnel (`host_offline`, `host_version`, `host_unknown`, `tunnel_refused`) remplit
    `Error.host_id`.
- [ ] **Step 1 : tests rouges** : `runtime/hosts.rs` : `pick_lowest_pressure` ; `tie_goes_local` ;
  `skips_without_checkout_or_offline` ; `loaded_threshold` (1,5 par cœur ; 90 % mémoire) ; `run_on.rs` :
  `default_from_project_setting` ; `only_hosts_with_checkout_listed` ; `tests/hosts.rs` (démons A, B, C) :
  `route_never_mixes_hosts` (espaces de même identifiant sur B et C, terminal créé dans celui de B → présent sur B,
  absent de C) ; `offline_host_error_names_host` (C arrêté → `host_offline`, `host_id = C`, rien envoyé à B).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-app -p
  nyris-daemon -- --test-threads=3 pick_lowest tie_goes skips_without loaded_threshold default_from only_hosts
  route_never offline_host_error` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « Exécuter sur : choix de machine, automatique, routage par hôte ».

### Task 5 : palette (`@machine:`), élément « Machines » de la barre d'état

**Files :** Modify `crates/nyris-app/src/{jump/model.rs,jump/mod.rs,status_bar.rs}` ; Test : `#[cfg(test)]` de ces
fichiers.

**Interfaces :**
- Consumes : `jump/model.rs` (J4d T4 : modèle de la palette ⌘J), `status_bar.rs` (J4d T5), `Hosts`.
- Produces :
  - palette : la recherche porte sur toutes les machines connectées ; chaque résultat d'une autre machine porte le
    suffixe « · <machine> » ; filtre `@machine:<nom>` (préfixe du nom ou du surnom, sans casse) ; les entrées d'une
    machine hors ligne viennent de son instantané, marquées « hors ligne ».
  - barre d'état : élément « Machines » (« 3 machines · 1 hors ligne » ; une seule machine : masqué) ; clic → menu des
    machines avec « Reconnecter » et « Réglages > Machines ».
- [ ] **Step 1 : tests rouges** : `jump/model.rs` : `results_suffixed_with_machine` ; `machine_filter_prefix` ;
  `offline_results_from_snapshot` ; `status_bar.rs` : `machines_item_text` (« 3 machines · 1 hors ligne ») ;
  `machines_item_hidden_alone`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 results_suffixed machine_filter
  offline_results machines_item` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « palette et barre d'état : toutes les machines ».

### Task 6 : nom de machine, pression (`HostPressure`), pastilles

**Files :** Create `crates/nyris-daemon/src/hosts/pressure.rs`, `crates/nyris-app/src/settings_window/machines.rs` ;
Modify `crates/nyris-daemon/{Cargo.toml,src/hosts/mod.rs,src/server.rs}`, `crates/nyris-app/src/{settings_window/
mod.rs,sidebar/machines.rs}` ; Test : `#[cfg(test)]` de `pressure.rs`, `machines.rs`,
`crates/nyris-daemon/tests/hosts.rs`.

**Interfaces :**
- Consumes : réglage du démon `machine.name` (J11a1 : `host_name` du `HelloAck.link`) ; `Status`.
- Produces :
  - `pressure.rs` : `pub(crate) fn sample() -> io::Result<HostPressure>` : Linux `/proc/loadavg`, `/proc/meminfo`
    (`MemTotal`, `MemAvailable`, `SwapTotal`, `SwapFree`) ; macOS `libc::getloadavg`, `sysctl hw.memsize`,
    `host_statistics64` (pages actives + câblées + compressées), `sysctl vm.swapusage` ; Windows
    `GlobalMemoryStatusEx` et la part occupée de `GetSystemTimes` sur 5 s multipliée par le nombre de cœurs (pas de
    charge moyenne sous Windows) ; `cores` = `std::thread::available_parallelism` ; `loaded` = `runtime::hosts::loaded`.
    `pub(crate) struct Pressure` : un échantillon toutes les 5 s **tant qu'au moins une connexion est abonnée**
    (`HostPressureSubscribe { on }`, désabonnée à la fermeture), `HostPressureChanged` à chaque échantillon ;
    `HostPressure` rendu tout de suite à l'abonnement.
  - `Cargo.toml` : `windows-sys` gagne `Win32_System_SystemInformation`.
  - `MachineNameSet` : 1 à 63 caractères, `sanitize_title`, sinon `invalid_argument` ; écrit `machine.name` ;
    `Status.machine_name` ; défaut : nom d'hôte du système.
  - `settings_window/machines.rs` : Réglages > Machines : champ « Nom de cette machine » (« Montré aux téléphones et
    aux autres machines »), liste des machines (teinte, surnom, « Reconnecter au lancement », « Retirer… ») ; la
    section « Peut piloter cette fenêtre » vient de la tâche 10 ; la sous-page SSH vient de J11i.
  - pastille « chargée » (ambre) dans l'en-tête de machine de la barre de gauche quand `loaded` ; infobulle « Charge
    2,1 par cœur · mémoire 93 % ».
- [ ] **Step 1 : tests rouges** : `pressure.rs` : `parse_proc_meminfo` (texte fixe) ; `parse_loadavg` ;
  `sample_has_cores_and_memory` (machine du test : `cores ≥ 1`, `mem_total > 0`) ; `tests/hosts.rs` :
  `pressure_every_5s_while_subscribed` (horloge simulée : deux événements en 10 s ; désabonné → plus rien) ;
  `pressure_stops_on_disconnect` ; `machine_name_set_and_status` ; `machine_name_invalid` ; `machines.rs` :
  `loaded_pill_shown`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 parse_proc parse_loadavg sample_has pressure_ machine_name loaded_pill` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « machines : nom, pression toutes les 5 s, pastille chargée ».

### Task 7 : taille tenue par un appareil : pilote distant, puce, « Reprendre », « Tout reprendre » ; écho prédictif

**Files :** Create `crates/nyris-app/src/terminal/{pilot_chip.rs,echo.rs}` ; Modify
`crates/nyris-daemon/src/terminals/mod.rs`, `crates/nyris-app/src/terminal/mod.rs`, `crates/nyris-app/src/settings.rs`
; Test : `#[cfg(test)]` de ces fichiers, `crates/nyris-daemon/tests/terminals.rs`.

**Interfaces :**
- Consumes : `take_pilot`, `meta.desktop_pilot`, `PILOT_RETURN` (J11a1 T7, `terminals/mod.rs`) ; `LinkSession`
  (`device_id`, nom d'appareil, genre) ; `nyris_link::echo::Predictor` (J11d T1) ; `HostEntry.rtt_ms` (tâche 2).
- Produces :
  - démon : à chaque changement de pilote, `TerminalPilot { terminal_id, label, client_kind, device_id }` publié
    (`label` = nom de l'appareil du lien ; vide quand le bureau reprend) et `TerminalInfo.pilot_label`,
    `pilot_kind` ; bras `terminal_take_back` : la dernière connexion `Desktop` locale (`desktop_pilot`) redevient
    pilote tout de suite, le PTY reprend sa taille ; `all = true` : tous les terminaux pilotés par le lien ; une
    connexion du lien de portée `READ` ne pilote jamais (J11a1, vérifié).
  - `pilot_chip.rs` : puce « Taille tenue par <appareil> — Reprendre » en tête du terminal ; « Reprendre » →
    `TerminalTakeBack` ; « Tout reprendre » dans le menu de l'élément « Machines » (tâche 5) → `TerminalTakeBack { all
    }` puis `AppControlSet { revoke_all: true }` (tâche 10).
  - `echo.rs` : réglage `terminal.predictiveEcho` de l'app (`"off"`, `"auto"` défaut, `"always"` ; Réglages >
    Terminal « Écho prédictif : Désactivé / Automatique / Toujours ») ; seulement pour un terminal d'une autre
    machine ; `auto` quand `rtt_ms > 30` ; jamais en écran alternatif, jamais quand l'écho est coupé, jamais après une
    touche de contrôle (règles de `Predictor`) ; caractères prédits soulignés en pointillé, effacés à la réponse.
- [ ] **Step 1 : tests rouges** : `tests/terminals.rs` : `remote_pilot_event_published` (téléphone de test pilote →
  `TerminalPilot.label` = son nom) ; `take_back_restores_desktop_size` (taille du téléphone, puis `TerminalTakeBack` →
  taille du bureau, `TerminalPilot` vide) ; `take_back_all` ; `read_scope_never_pilot` ; `pilot_chip.rs` :
  `chip_text` ; `echo.rs` : `auto_above_30ms_only` ; `never_local_terminal` ; `off_in_alt_screen` (délégué à
  `Predictor`, vérifié de bout en bout).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 remote_pilot take_back read_scope_never chip_text auto_above never_local off_in_alt` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « terminaux : puce de taille tenue, Reprendre, écho prédictif des machines distantes ».

### Task 8 : commandes rapides dans le démon, import de `settings.json`, `nyris quick-command`

**Files :** Create `crates/nyris-daemon/src/hosts/quick.rs`, `crates/nyris-cli/src/quick_command.rs`,
`crates/nyris-cli/tests/quick_command.rs` ; Modify `crates/nyris-daemon/src/{db/hosts.rs,hosts/mod.rs}`,
`crates/nyris-app/src/terminal/quick_commands.rs`, `crates/nyris-cli/src/main.rs` ; Test : `#[cfg(test)]` de
`quick.rs`, `quick_commands.rs`, `crates/nyris-daemon/tests/hosts.rs`, `crates/nyris-cli/tests/quick_command.rs`.

**Interfaces :**
- Consumes : table `quick_commands` (`0016`) ; `link_human(conn)` et la garde locale de J8a (`caller_human`,
  `agent_marked`) ; `confirm::refusal` ; `Settings::{root_value, set_root_value, save}` (app).
- Produces :
  - `db/hosts.rs` : `Db::quick_list(&self, project: Option<&str>) -> Vec<QuickCommandRow>` (globales + celles du
    projet, par `sort`) ; `Db::quick_upsert` ; `Db::quick_delete` ; `Db::quick_count`.
  - `quick.rs` : bras `quick_command_list`, `quick_command_set` (titre 1–80 après `sanitize_title`, corps 1–4 000
    caractères, `kind` connu, `agent` non vide pour `agent` ; 200 par machine → `invalid_argument` « 200 commandes
    au plus sur cette machine »), `quick_command_delete`, `quick_command_import` (une seule fois :
    `quickCommands.importedAt` posé, un second appel rend `QuickCommands { imported: true }` sans rien écrire ; projet
    inconnu → entrée globale) ; `QuickCommandsChanged` à chaque écriture ; garde : en local, appelant `Cli` dans un
    terminal marqué agent → `confirm::refusal`.
  - app `quick_commands.rs` : `menu_commands` lit la liste **de l'hôte du terminal courant** (`QuickCommandList` par sa
    session) ; à la première connexion locale avec `hosts.v1`, si `quick_commands_imported_at` manque, envoie
    `QuickCommandImport` (globales et de projet ; `append_enter` → `submit`) puis pose la marque ; la clé
    `quick_commands` n'est plus lue ensuite ; les commandes du fichier du dépôt (`verbatim`) restent lues comme avant.
    Éditeur : Réglages > Commandes rapides (ajouter, modifier, supprimer, portée globale ou projet).
  - CLI : `nyris quick-command list [--project <p>] [--json]`, `add --title <t> --body <b> [--kind terminal|agent]
    [--agent <a>] [--no-submit] [--project <p>]`, `edit <id> …`, `rm <id>`, `run <id|titre> [--terminal <id>]` (envoi
    par `TerminalInput` : garde de J8 comprise, `term_send_refused` vers un terminal bloqué) ; `--host` global de
    J11a2 vaut.
- [ ] **Step 1 : tests rouges** : `quick.rs` : `cap_200_per_machine` ; `title_and_body_bounds` ;
  `import_once_idempotent` ; `tests/hosts.rs` : `quick_command_human_only` (machine `Cli` du lien → `scope_denied` ;
  téléphone `Mobile` → accepté ; CLI locale dans un terminal `agent_marked` → refus ; app locale → accepté) ;
  `quick_commands_changed_event` ; `quick_commands.rs` (app) : `import_maps_settings_entries` (globale, de projet,
  `append_enter: false` → `submit: false`) ; `menu_uses_terminal_host` ; `cli/tests/quick_command.rs` :
  `add_list_rm_roundtrip` ; `run_respects_terminal_guard`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -p nyris-cli
  -- --test-threads=3 cap_200 title_and_body import_ quick_command menu_uses add_list_rm run_respects` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « commandes rapides dans le démon, import unique, nyris quick-command ».

### Task 9 : emplacements par hôte, `scripts.initialize`, « Oublier », `nyris project setup…`

**Files :** Create `crates/nyris-daemon/src/hosts/setup.rs`, `crates/nyris-cli/src/project_setup.rs` ; Modify
`crates/nyris-daemon/src/{link/tunnel.rs,projects/config.rs,projects/trust.rs,projects/clone.rs,hosts/mod.rs}`,
`crates/nyris-cli/src/main.rs`, `crates/nyris-app/src/{hosts/snapshot.rs,sidebar/machines.rs,hosts/run_on.rs}` ; Test :
`#[cfg(test)]` de `setup.rs`, `config.rs`, `crates/nyris-daemon/tests/hosts.rs`, `crates/nyris-cli/tests/project.rs`.

**Interfaces :**
- Consumes : `checkouts` (`UNIQUE(project_id, host_id)`, `setup_state`, `setup_method`) ; `ProjectAdd`,
  `ProjectClone`, `ProjectCreate` (J3) sur l'hôte ; `operations::start` (opérations longues de J3) ;
  `trust::{hash, is_trusted}`, `runner` (J3c) ; `Tunnels` (J11a2).
- Produces :
  - `tunnel.rs` : `pub(crate) async fn request(&self, state: &State, host_id: &str, delegation: v1::Delegation, req:
    v1::request::Method) -> Result<v1::Response, v1::Error>` (une session ouverte par le démon local vers l'hôte,
    délégation = genre et portée **de l'appelant**, jamais plus ; réutilisée tant qu'elle vit) ; repris par J11j, J11l.
  - `setup.rs` : bras `project_setup_create` (opération longue `project_setup`) : `existing_path` → `ProjectAdd` sur
    l'hôte ; `clone` → `ProjectClone` sur l'hôte (identifiants de git **de l'hôte** ; `url` vide : l'URL `origin` de
    l'emplacement local) ; `create_parent` → `ProjectCreate` ; puis ligne `checkouts (project_id, host_id, path,
    setup_method = existing|clone|create, setup_state)` ; un emplacement existe déjà pour `(projet, hôte)` →
    `already_exists` ; `project_setup_list`, `project_setup_update`, `project_setup_delete` (retire la ligne ;
    `delete_files` → `human_gesture` puis suppression du dossier sur l'hôte par sa requête de suppression de projet de
    J3 ; sinon les fichiers restent).
  - `config.rs` : `RepoConfig.initialize: Option<String>` (`scripts.initialize`, borné comme `setup`) ; `trust.rs` :
    genre `initialize` (`initialize_content`) ; `clone.rs` : après un clonage, si `initialize` est présent, il tourne
    sur l'hôte dans un terminal visible quand son empreinte est approuvée (`is_trusted`), sinon `setup_state =
    'needs_trust'` et l'invite de confiance de J3c le montre ; jamais lancé sans approbation.
  - app : « Mettre en place sur… » (dialogue : machine, « Dossier existant / Cloner / Créer ») ; « Oublier » sur un
    espace d'une machine injoignable : retire l'espace de l'instantané (`forget_workspace`) et du registre local de
    l'app, rien sur l'hôte.
  - CLI : `nyris project setup <projet> --host <h> (--existing <chemin> | --clone [<url>] | --create)`, `nyris project
    setups [<projet>] [--json]`, `setup-update <id> [--path …]`, `setup-delete <id> [--delete-files]` (sortie 3
    `confirmation_required` sans confirmation, J8a).
- [ ] **Step 1 : tests rouges** : `config.rs` : `parses_scripts_initialize` (fixture J3 qui le porte déjà) ;
  `tests/hosts.rs` (démons A, B) : `setup_existing_on_b` (dossier de B → ligne `checkouts` sur A avec `host_id = B`) ;
  `setup_clone_on_b_uses_b_credentials` (dépôt local de test ; le clonage tourne dans le `HOME` de B) ;
  `initialize_needs_trust` (`scripts.initialize` non approuvé → rien lancé, `needs_trust`) ; `initialize_runs_trusted`
  ; `setup_delete_keeps_files` ; `setup_delete_files_needs_gesture` ; `tunnel_request_never_widens` (appelant `READ` →
  délégation `READ`, l'hôte refuse `ProjectClone`) ; `cli/tests/project.rs` : `project_setup_cli_roundtrip` ;
  `setup_delete_exit_3`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 parses_scripts_initialize setup_ initialize_ tunnel_request project_setup_cli` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « emplacements par machine, scripts.initialize approuvé, nyris project setup ».

### Task 10 : pilotage de l'interface accordé, bannières

**Files :** Create `crates/nyris-daemon/src/hosts/app_control.rs`, `crates/nyris-app/src/hosts/banner.rs` ; Modify
`crates/nyris-daemon/src/{app_relay.rs,server.rs,db/link.rs}`, `crates/nyris-app/src/settings_window/{machines.rs,
devices.rs}` ; Test : `#[cfg(test)]` de `app_control.rs`, `banner.rs`, `crates/nyris-daemon/tests/hosts.rs`.

**Interfaces :**
- Consumes : `AppRelay::send` (J8a T7) ; `devices.app_control` (`0016`) ; `confirm::human_gesture` (local :
  `Confirmations`) ; `LinkSession.delegation`.
- Produces :
  - `app_control.rs` : `pub(crate) fn admit_app_command(conn: &ConnHandle, db: &Db) -> Result<(), v1::Error>` : local
    → `Ok` ; lien : délégation présente → `scope_denied` (« Pilotage par rebond refusé ») ; `devices.app_control` faux
    → `scope_denied` (« Pilotage de l'interface non accordé à <appareil> ») ; sinon `Ok` et `AppControlBanner { active:
    true }` publié à l'app locale, éteint 30 s après la dernière commande ; bras `app_control_set` : `allowed = true`
    passe par `human_gesture` local (sinon `confirmation_required`) ; `allowed = false` et `revoke_all` sans geste ;
    `Device.app_control` rempli par `DeviceList`.
  - Hors accord, rien ne change pour : le courrier d'orchestration qui revient au coordinateur local, les
    notifications (§5.19).
  - `banner.rs` : bannière « <machine> pilote cette fenêtre — Arrêter » (région vivante, annoncée par le lecteur
    d'écran) ; « Arrêter » → `AppControlSet { device_id, allowed: false }`.
  - Réglages > Machines (machines appairées vers ici) et Réglages > Appareils (téléphones, J11a2) : interrupteur « Peut
    piloter cette fenêtre » (confirmation locale à l'activation).
- [ ] **Step 1 : tests rouges** : `tests/hosts.rs` (A pilote la fenêtre de B) : `app_control_required` (sans accord →
  `scope_denied`, l'app de test de B ne reçoit rien) ; `app_control_no_bounce` (accordée à A, commande venue d'un
  téléphone par rebond sur A → `scope_denied`) ; `app_control_banner_shown` (accordée, directe → `AppCommand` remis,
  `AppControlBanner { active: true }`, puis `active: false` 30 s plus tard, horloge simulée) ;
  `app_control_set_needs_local_gesture` ; `revoke_all_clears` ; `banner.rs` : `banner_live_region`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 app_control revoke_all banner_live` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « pilotage de l'interface : accord local, bannière, aucun rebond ».

### Task 11 : fenêtres par projet, liens d'invite `nyris://prompt`, PR de toutes les machines

**Files :** Create `crates/nyris-runtime/src/prompt_link.rs`, `crates/nyris-app/src/hosts/prompt_link.rs` ; Modify
`crates/nyris-runtime/src/lib.rs`, `crates/nyris-app/src/{app_command.rs,windows/mod.rs,sidebar/menu.rs,
review/panel.rs,main.rs}`, le `Info.plist` du paquet `Nyris.app` (J6c, `CFBundleURLTypes` : schéma `nyris`) ; Test :
`#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : fenêtres de J4c (`windows/mod.rs`), `AppCommand` (J8a `app_command.rs`), page des PR de J5d
  (`review/panel.rs`), `Hosts`.
- Produces :
  - `prompt_link.rs` (runtime, pur) : `pub struct PromptLink { pub host: Option<String>, pub project: Option<String>,
    pub workspace: Option<String>, pub agent: Option<String>, pub model: Option<String>, pub pr: Option<String>, pub
    text: String }` ; `pub fn parse(url: &str) -> Result<PromptLink, PromptLinkError>` (`nyris://prompt?…` seulement ;
    texte ≤ 16 Kio, percent-décodé, contrôles retirés sauf `\n` ; paramètres inconnus ignorés) ; `pub fn
    parse_deep(url) -> Option<DeepLink>` (`nyris://machine/<h>`, `…/workspace/<id>`, `…/agent/<id>`, `…/pr/<url>`) ;
    vecteurs dans `crates/nyris-link/goldens/prompt_links.json` (tâche 12), rejoués par J11g, J11h.
  - app : l'URL reçue du système (macOS) ou `AppCommand.prompt_open` (`nyris open 'nyris://prompt?…'`) ouvre le
    composer de l'espace visé, **rempli, jamais envoyé** ; `machine_show` sélectionne la machine dans la barre de
    gauche ; Linux et Windows : schéma → J14.
  - fenêtres : « Ouvrir dans une nouvelle fenêtre » sur un projet (J4c) ; un espace créé ailleurs (CLI, autre machine)
    pour un projet ouvert dans une autre fenêtre y va, avec le toast « créé dans une autre fenêtre ».
  - PR : la page des PR de J5d regroupe les PR de toutes les machines connectées (même dépôt distant = une ligne,
    machines en puces) ; vues enregistrées **par appareil** (réglage local de l'app).
- [ ] **Step 1 : tests rouges** : `prompt_link.rs` : `prompt_link_parse_limits` (16 Kio + 1 → refusé ; contrôle retiré ;
  inconnu ignoré ; autre schéma refusé) ; `deep_links_parse` ; `hosts/prompt_link.rs` : `prompt_link_never_sends`
  (composer rempli, aucune requête d'envoi émise) ; `windows/mod.rs` : `created_elsewhere_routes_to_project_window` ;
  `review/panel.rs` : `prs_grouped_across_machines`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-app -- --test-threads=3 prompt_link
  deep_links created_elsewhere prs_grouped` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « fenêtres par projet, liens d'invite, PR de toutes les machines ».

### Task 12 : bout en bout, goldens de l'atelier, `features.md`, étiquette `link-v1.2`

**Files :** Modify `crates/nyris-daemon/tests/{hosts.rs,goldens.rs}`, `crates/nyris-link/goldens/*.json`,
`THIRD_PARTY_NOTICES.md`, `docs/features.md`.

- [ ] **Step 1 : `j11f_end_to_end`** (démons A, B, C ; app de test) : barre de gauche à trois machines ; B arrêté →
  instantané grisé, `host_offline` ; « Exécuter sur : automatique » choisit la moins chargée (pression simulée) ;
  téléphone pilote un terminal de A → puce, « Reprendre » ; commandes rapides importées une fois, menu par hôte ;
  `nyris project setup --host b --clone` ; pilotage accordé à C → bannière ; lien d'invite → brouillon.
- [ ] **Step 2 : goldens** (`record_goldens` de J11d T1, `NYRIS_REGEN_GOLDENS=1`) : scénarios `hosts.v1`
  (`HostPressure`, `QuickCommands`, `ProjectSetups`, `TerminalPilot`) et **les scénarios d'avant J11 que l'atelier des
  téléphones rejoue** : lectures et écritures de fichiers (J9), git (changements, indexer, commit), diff et PR (J5b,
  J5d), Tâches (J10e), sessions d'agents (J6e), comptes et usage (J6d), MCP (J8d) ; `prompt_links.json`. Les goldens
  de `ssh.v1` viennent de J11i T12.
- [ ] **Step 3 :** `THIRD_PARTY_NOTICES.md` (Orca : instantanés, nom de machine, routage, fenêtres) ;
  `docs/features.md` (table ci-dessous).
- [ ] **Step 4 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, `nice -n 10 cargo clippy
  -j 3 --workspace --all-targets -- -D warnings`, clippy Windows du démon, `cargo fmt --all --check`.
- [ ] **Step 5 :** commit « J11f : bout en bout, goldens de l'atelier, features.md ».
- [ ] **Step 6 : étiquette du cœur** (règle de J11b T10) — **Amendement (pré-vol J11, C2)** : J11i est toujours fusionné après J11f
  (ses tâches 10–12 attendent la fusion de J11f) : J11f ne pose aucune étiquette, J11i T12 pose `link-v1.2`. Texte
  d'origine : après la fusion de J11f, si J11i est **déjà** fusionné, poser
  l'étiquette annotée `link-v1.2` sur le commit de fusion et la pousser ; sinon J11i la pose. J11g et J11h partent de
  `link-v1.2`.

## `docs/features.md` : lignes de J11f

| Ligne | Après J11f | Tâche |
|---|---|---|
| 111 commandes rapides synchronisées | `[x]` « dans le démon de chaque machine (J11f) » | 8 |
| 134 emplacements par hôte | `[x]` (dossier, clone, création ; provisionné : J11l) | 9 |
| 136 dialogue de création | `[x]` « Exécuter sur » (J11f) | 4 |
| 242 PR entre environnements, vues par appareil | `[~]` « bureau (J11f) ; téléphones J11g, J11h » | 11 |
| 356 pression des hôtes | `[x]` | 6 |
| 473 `project list|setups|setup-*` | `[x]` | 9 |
| 563 commandes rapides vers le mobile | `[~]` « démon (J11f) ; lanceur J11g, J11h » | 8 |
| 568 modèle d'hôte, sélecteur | `[~]` « local et appairé (J11f) ; SSH J11i ; VM J11l ; WSL J14 » | 4 |
| 577 écho prédictif | `[x]` si J11d et J11e sont fusionnés, sinon `[~]` « bureau (J11f) » | 7 |
| 578 pilotage par un hôte | `[~]` « accord et bannière (J11f) ; onglets de navigateur J12 » | 10 |
| 580 fenêtres par projet | `[x]` | 11 |
| 585 serveurs distants | `[~]` « liste et état dans la barre de gauche (J11f) ; mise à jour J11i ; app distante J14 » | 3 |
| 589 accord de pilotage du bureau | `[x]` | 10 |
| 594 instantané de disposition | `[x]` | 3 |
| 595 catalogue hors ligne | `[x]` | 3 |
| 596 nom de la machine | `[x]` | 6 |
| 597 routage vers l'hôte | `[x]` | 4 |
| 598 hôte hors ligne dans la barre | `[~]` « J11f ; WSL arrêté J14 » | 3 |
| 603 plusieurs machines, couleurs | `[x]` | 3 |
| 605 répartition des nouveaux fils | `[x]` | 4 |
| 606 environnements liés | `[~]` « lire les fils (J11f, J11c) ; déléguer J11j ; poursuivre J14 » | 2 |
| 609 liens d'invite | `[~]` « app macOS (J11f) ; téléphones J11g, J11h ; Linux, Windows J14 » | 11 |
| 623 taille tenue par le téléphone | `[x]` si J11d et J11e sont fusionnés | 7 |
| 640 lanceur de commandes rapides | `[~]` « démon et bureau (J11f) ; téléphones J11g, J11h » | 8 |
| 677 pastille de pression | `[~]` « démon et bureau (J11f) ; téléphones J11g, J11h » | 6 |
| J3 (« Oublier » un espace distant, `scripts.initialize`) | note « J11f » | 9 |
| J4 (hôtes dans la palette, connexions dans la barre d'état) | note « J11f » | 5 |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Étiquette `link-v1.2` (hosts.v1 + ssh.v1 et leurs goldens), point de départ de l'atelier | J11f T12 ou J11i T12, le second fusionné |
| Sous-page Réglages > Machines > SSH, machines SSH dans la barre de gauche (`REMOTE_HOST_SSH`) | J11i |
| `Tunnels::request` (requête du démon local vers un hôte, délégation de l'appelant) | J11j (travailleurs distants, skills), J11l |
| `runtime::hosts::pick_auto` pour `worker-start --on auto` | J11j |
| Écrans de l'atelier : commandes rapides, pression, liens d'invite, PR, vues par appareil | J11g, J11h |
| `nyris host list|name|rm|test` (toutes les sortes d'hôtes) | J11j |
| Schéma `nyris://` sous Linux et Windows, poursuivre un fil sur une autre machine | J14 |

## Self-review

- **Couverture** : §5.15 → 2 (sessions, reconnexion, versions), 3 (barre, teintes, états, instantanés), 4
  (« Exécuter sur », automatique, routage), 5 (palette, barre d'état), 6 (nom, pression, pastille), 11 (PR de toutes
  les machines, vues par appareil, fenêtres, liens d'invite) ; §5.16 → 7 ; §5.17 → 8 ; §5.18 → 9 ; §5.19 → 10 ;
  §5.28 J11f → 1. §7 : douze tâches, une pour une, dans l'ordre.
- **Pas à pas** : chaque tâche a ses fichiers, ses interfaces, un test rouge nommé, la commande, un commit ; la tâche
  1 vérifie ses numéros avant tout.
- **Types** : `HostKey`, `Hosts::session` (2) repris par 3–11 ; `Candidate`, `pick_auto`, `loaded` (4) repris par 6 et
  J11j ; `Tunnels::request` (9) repris par J11j, J11l ; `PromptLink` (11) repris par J11g, J11h par goldens.
- **Review Focus** : chaque ligne a son test dans sa tâche (4, 10, 8, 11, 7).
- **Proportion** : aucun crate neuf ; la sonde de pression tient dans un fichier ; l'instantané reste un format de
  l'app que le démon garde sans le lire.
