# J12g — Plugins qui s'exécutent : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j12*.md` et la spec
> `2026-12-28-j12-navigateur-emulateur-computer-use-design.md` (lettres décalées à partir de J12e). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12g (12 tâches) part de **J12e et J12h fusionnés** (J12h est fusionné avec J12f, avant J12g), en
parallèle de J12i. Table des numéros, règles du coordinateur et portées : `2026-12-24-j12a-moteur-profils.md`.

**Goal :** un plugin au profil `process` tourne dans un worker que le démon lance sans jeton ni variable `NYRIS_*`,
parle JSON-RPC sur stdio, n'agit sur Nyris que par une API d'hôte fermée et revue à l'installation, et contribue
événements, crochets, commandes, barre d'état, réglages, panneaux, éditeurs et grammaires ; ses outils de
développement sont complets.

**Architecture :**
- **Protocole** : capacité `plugin.process.v1` (`CAP_PLUGIN_PROCESS`) ; section `// J12g` d'`extend.proto` ; champs
  260–269 ajoutés à `Plugin` (J8e) ; `CLIENT_KIND_PLUGIN = 5` dans `ClientKind` (`daemon.proto`).
- **Runtime** : `crates/nyris-runtime/src/plugin_manifest.rs` (J8e) gagne `Execution::Process` et ses contributions.
- **Démon** : `crates/nyris-daemon/src/plugins/worker/{mod.rs,rpc.rs,api.rs,events.rs,hooks.rs,logs.rs}` ; touche
  `plugins/{mod.rs,install.rs,plan.rs,update.rs,dev.rs}` (J8e), `peer.rs` (J8a : genre `plugin`), `process.rs`
  (`spawn_durable`, J12a), `files/` (crochets d'enregistrement, J9a), `projects/` (création d'espace).
- **App** : `crates/nyris-app/src/plugins/{process.rs,panels.rs,editors.rs,status.rs,settings.rs}` ; touche
  `plugins/{mod.rs,page.rs,dialog.rs}` (J8e), `status_bar.rs`, `settings_window/`, `view_slot.rs`, l'éditeur de J9
  (coloration).
- **CLI** : `crates/nyris-cli/src/plugin.rs` (J8e) gagne `types`, `test`, `shot`, `dev watch|emit|hook|request`, `logs`,
  `restart` ; ressources `crates/nyris-cli/assets/plugin-api.d.ts`, `plugin-api.schema.json` ; guide
  `crates/nyris-cli/guides/nyris-plugin/`.

**Tech Stack :** Rust, `serde_json`, `notify` 9.0.0 (déjà au lock : `dev watch`), `gpui-component` 1.0.0 (déjà au lock,
devient direct pour l'app avec la feature `syntect` ; `syntect` et ses dépendances contrôlés par `cargo tree` : licences
MIT et compatibles, règle de J12a). Aucun autre crate.

**Spec :** §5.12 en entier ; §5.9 (panneaux dans la vue d'aperçu, canal) ; §5.13 (`net:<hôte>` par l'appel gardé) ;
§5.21 (genre `plugin`, installation) ; §5.22 (`nyris plugin …`) ; §6 (`plugin_worker_env`, `plugin_worker_cli_not_human`,
`plugin_hook_refuses`, manifeste `process`) ; §7 « J12g » ; §8 l. 434, 435, 437, 459, 517 ; écarts J8 §5.2 et J8a.

**Sources (MIT) :** Orca `aa011193` : `docs/reference/plugin-isolated-frames.md`, `src/cli/plugins/` (noms et formes des
sous-commandes de développement). En-têtes et notices en tâche 12.

**Écart avec la spec §7 :** aucun. Précisions :
- Codes ajoutés, absents du §5.22 : `plugin_caller_refused` (requête d'un pair de genre `plugin` hors de l'API
  d'hôte) et `plugin_hook_refused` (action bloquée par un crochet « avant », sortie 1).
- `test` lance un démon de test (dossier `NYRIS_HOME` temporaire) et rejoue les scénarios par les requêtes de
  développement : aucune requête neuve pour lui. `shot` rend `BrowserCaptured` (J12a) par le moteur « Aperçu » (J12e).
- Les valeurs des réglages d'un plugin vivent dans `plugin_settings` (table ajoutée par J12a).

## Bloc de numéros (table de J12a)

`Request` 448–463, `Response` 213–220, `Event` 87–90 ; champs ajoutés aux messages de J0 à J11 : 260–269 ; messages
neufs d'`extend.proto` : section `// J12g`, champs 1–19.

| Variante | Nom | Portée |
|---|---|---|
| `Request` 448–452 | `plugin_worker_call`, `plugin_event_emit`, `plugin_hook_fire`, `plugin_panel_message`, `plugin_command_run` | `SCOPE_LOCAL_ONLY` |
| `Request` 453–458 | `plugin_settings_get`, `plugin_settings_set`, `plugin_logs`, `plugin_restart`, `plugin_shot`, `plugin_status_items` ; 459–463 réserve | `settings_get`, `logs`, `status_items` `SCOPE_READ` ; autres `SCOPE_LOCAL_ONLY` |
| `Response` 213–216 | `plugin_worker_result`, `plugin_settings`, `plugin_log_lines`, `plugin_status_list` ; 217–220 réserve | — |
| `Event` 87–90 | `plugin_status_items_changed`, `plugin_worker_state_changed`, `plugin_ui_open`, `plugin_panel_post` | — |
| `Plugin` (J8e) | `main = 260`, `worker_state = 261`, `panels = 262`, `custom_editors = 263`, `settings_schema_json = 264`, `last_error = 265` | — |
| `ClientKind` | `CLIENT_KIND_PLUGIN = 5` | — |

Requêtes de développement (`worker_call`, `event_emit`, `hook_fire`) : plugin installé en mode `dev` (J8e) seulement.
`mutates()` : `plugin_settings_set`, `plugin_restart`.

## Global Constraints

Celles de J12a valent toutes, plus :
- Worker : « un processus par plugin activé, lancé par le démon à la première contribution utilisée, JSON-RPC 2.0 sur
  stdio (une ligne par message, 1 Mio au plus), dossier de travail = dossier du plugin, environnement réduit (`PATH`,
  `HOME`, langue ; **aucune variable `NYRIS_*`**, aucun jeton), aucun descripteur hérité ; arrêté après 5 min sans
  appel ; trois plantages en 60 s : désactivé, pastille « En panne ». Journal du worker (stderr) dans
  `<NYRIS_HOME>/plugins/<clé>/logs/`, 1 Mio tournant. » Lancement par `spawn_durable` (règle 4 du coordinateur), pas
  même `NYRIS_CLI`.
- API d'hôte, liste fermée : `state:read`, `files:read`, `files:write` (garde de J9), `notify`, `ui:open`, réglages du
  plugin (toujours), `net:<hôte>` (appel gardé de J12h). « Rien d'autre : ni terminal, ni agent, ni commande du
  système, ni accès complet. »
- Genre `plugin` : « un pair dont un ancêtre est un worker de plugin prend le genre `plugin`, jamais humain ; sa CLI est
  refusée hors de l'API d'hôte ».
- Revue d'installation : « Ce plugin s'exécute avec vos droits, sans bac à sable. » ; « une mise à jour d'un plugin
  `process` n'est jamais automatique ». Installation, plan, empreinte, `--approve` : ceux de J8.
- Crochets : « un crochet « avant » peut annoter ou refuser avec un message ; un refus bloque l'action et montre le
  message […] ; sans réponse en 2 s, l'action passe ».
- Grammaires : « par syntect, jamais de grammaire tree-sitter compilée venue d'un plugin » ; c'est une donnée (profil
  `data` permis).
- Panneaux : vue d'aperçu (J12e) sur le dossier du plugin, canal vers le worker et l'API d'hôte (mêmes permissions),
  aucun réseau direct ; sous Windows, le panneau ne fait confiance qu'au canal (spec §5.9).

## Review Focus

1. **Le worker devient humain ou atteint le démon** : `nyris` lancé par le worker (enfant, petit-enfant, `setsid`),
   connexion directe au socket : genre `plugin`, toute requête hors API refusée, test humain faux. → tâche 2
   (`plugin_worker_cli_not_human`).
2. **Jeton ou variable qui fuit** : `NYRIS_TOKEN`, `NYRIS_AGENT_TOKEN`, `NYRIS_CLI`, `NYRIS_HOME`, descripteur du socket
   dans le worker. → tâche 2 (`plugin_worker_env`).
3. **Permission contournée** : `files.write` hors de l'espace ou par un lien, `net.fetch` vers un hôte non déclaré ou
   une redirection, événement `file.saved` sans `files:read`, panneau qui appelle une méthode non accordée. → tâche 3
   (`api_permission_matrix`), tâche 4 (`events_filtered_by_permission`), tâche 7 (`panel_same_permissions`).
4. **Crochet qui gèle ou qui ment** : crochet muet, crochet qui répond après 2 s, refus avec un message de 10 Mio ou
   des séquences de contrôle : l'action passe à 2 s, message borné et nettoyé. → tâche 5 (`plugin_hook_refuses`,
   `hook_message_sanitized`).
5. **Mise à jour silencieuse du code** : `auto_update` vrai sur un plugin `process` : jamais appliquée seule. → tâche 3
   (`process_never_auto_updates`).

---

### Task 1 : contrat `plugin.process.v1`, profil `process` dans le manifeste (seule)

**Files :** Modify `proto/nyris/v1/{extend.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/{client.rs,plugin_manifest.rs}`, `crates/nyris-daemon/src/server.rs` ; Test :
`#[cfg(test)]` de `plugin_manifest.rs`, `client.rs`, `server.rs`, fixtures `crates/nyris-runtime/tests/fixtures/
plugins/process-*.json`.

**Interfaces :**
- Consumes : `Manifest`, `Execution`, `ManifestError`, `parse` (J8e), `Plugin` (J8e).
- Produces :
  - `extend.proto` `// J12g` : `PluginWorkerCall { string key = 1; string method = 2; string params_json = 3; }` ;
    `PluginWorkerResult { string result_json = 1; string error = 2; }` ; `PluginEventEmit { string key = 1; string event
    = 2; string payload_json = 3; }` ; `PluginHookFire { string key = 1; string hook = 2; string payload_json = 3; }` ;
    `PluginPanelMessage { string key = 1; string panel_id = 2; string message_json = 3; string workspace_id = 4; }` ;
    `PluginCommandRun { string key = 1; string command = 2; string workspace_id = 3; }` ; `PluginSettingsGet { string
    key = 1; }` ; `PluginSettingsSet { string key = 1; string values_json = 2; }` ; `PluginSettings { string
    schema_json = 1; string values_json = 2; }` ; `PluginLogs { string key = 1; uint32 tail = 2; }` ; `PluginLogLines {
    repeated string lines = 1; }` ; `PluginRestart { string key = 1; }` ; `PluginShot { string key = 1; string panel_id
    = 2; uint32 width = 3; uint32 height = 4; }` (→ `BrowserCaptured`) ; `PluginStatusItem { string key = 1; string id =
    2; string text = 3; string icon = 4; string tooltip = 5; string command = 6; }` ; `PluginStatusItems {}` ;
    `PluginStatusList { repeated PluginStatusItem items = 1; }` ; `PluginPanel { string id = 1; string title = 2;
    string entry = 3; string location = 4 /* right|tab */; }` ; `PluginCustomEditor { string id = 1; string title = 2;
    string entry = 3; repeated string extensions = 4; }` ; événements `PluginStatusItemsChanged { string key = 1; }`,
    `PluginWorkerStateChanged { string key = 1; string state = 2; string error = 3; }`, `PluginUiOpen { string key = 1;
    string panel_id = 2; string workspace_id = 3; }`, `PluginPanelPost { string key = 1; string panel_id = 2; string
    message_json = 3; }` ;
  - `Plugin` : `string main = 260; string worker_state = 261; repeated PluginPanel panels = 262; repeated
    PluginCustomEditor custom_editors = 263; string settings_schema_json = 264; string last_error = 265;` ;
  - `daemon.proto` : `CLIENT_KIND_PLUGIN = 5;` ; variantes et portées de la table ; `CAP_PLUGIN_PROCESS =
    "plugin.process.v1"` ;
  - **Amendement (pré-vol J12, C17)** : `crates/nyris-cli/src/output.rs` (Files) : `plugin_caller_refused`, `plugin_hook_refused` → 1
    dans `exit_for`, test `plugin_exit_codes`.
  - `plugin_manifest.rs` : `Execution::Process` ; `Manifest` gagne `main: Option<RelPath>`, `events: Vec<String>`,
    `hooks: Vec<HookDef { action: HookAction, when: When }>`, `worker_commands: Vec<WorkerCommandDef { id, title,
    method }>`, `status_bar_items: Vec<StatusDef { id, text, icon, tooltip, command }>`, `settings: Option<serde_json::
    Value /* schéma JSON */>`, `panels: Vec<PanelDef>`, `custom_editors: Vec<EditorDef>`, `syntaxes: Vec<SyntaxDef {
    path, scope, extensions }>` ; `pub const PERMISSIONS: &[&str] = &["state:read", "files:read", "files:write",
    "notify", "ui:open"];` plus `net:<hôte>` (hôte DNS valide, sans joker) ; règles : `process` exige `main` (relatif,
    dans le dossier, fichier présent) ; `events`, `hooks`, `worker_commands`, `status_bar_items`, `panels`,
    `custom_editors` exigent `process` ; `syntaxes` permis en `data` (`.sublime-syntax` ou `.tmLanguage`) ; permission
    inconnue → `Invalid` ; `ProfileUnsupported("Plugins exécutables : J12")` retiré ;
  - client et bras `unsupported` jusqu'à leur tâche.
- [ ] **Step 0 :** 448–463, 213–220, 87–90, `= 260`…`265` dans `Plugin`, valeur 5 de `ClientKind` libres.
- [ ] **Step 1 : tests rouges** : `process_manifest_ok` ; `main_must_be_relative_inside` ; `unknown_permission_refused` ;
  `net_host_validated` (`net:*.x` refusé) ; `process_keys_need_process` ; `syntaxes_allowed_in_data` ; `j12g_scopes` ;
  `plugin_process_needs_cap`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-protocol -p nyris-daemon -- --test-threads=3
  process_manifest main_must unknown_permission net_host process_keys syntaxes_allowed j12g_ plugin_process_needs` →
  FAIL.
- [ ] **Step 3 :** écrire. **Step 4 :** → PASS ; clippy, clippy Windows. **Step 5 :** commit « protocole :
  plugin.process.v1, profil process du manifeste ».

### Task 2 : hôte des workers ; genre `plugin`

**Files :** Create `crates/nyris-daemon/src/plugins/worker/{mod.rs,rpc.rs,logs.rs}`,
`crates/nyris-daemon/tests/plugin_worker.rs`, `crates/nyris-fake-plugin/{Cargo.toml,src/main.rs}` (worker de test,
sur le modèle de `nyris-fake-chrome`) ; Modify `crates/nyris-daemon/src/{peer.rs,
plugins/mod.rs,server.rs,lib.rs}` ; Test : `#[cfg(test)]` de `rpc.rs`, `logs.rs`, `peer.rs`, `tests/plugin_worker.rs`.

**Interfaces :**
- Consumes : `spawn_durable`, `DurableSpec` (J12a T4), `classify`, `effective_kind`, `PeerIdentity` (J8a),
  `plugin_worker_state` (migration J12a).
- Produces :
  - `rpc.rs` : `pub(crate) const MAX_LINE: usize = 1 << 20;` ; `pub(crate) struct LineCodec` (une ligne JSON par message ;
    au-delà de 1 Mio : ligne jetée jusqu'au saut de ligne, erreur JSON-RPC `-32600` au worker, journalisé) ;
    `pub(crate) struct Rpc` : `call(method, params) -> Result<Value, RpcError>` (identifiants croissants, délai 30 s),
    `notify(method, params)`, requêtes entrantes du worker → `api::handle` (tâche 3) ;
  - **Amendement (pré-vol J12, C5)** : « stdin/stdout en tubes, stderr vers `logs` » = `DurableSpec { stdin: Pipe, stdout: Pipe,
    stderr: Pipe }` (J12a T4 amendé), tubes pris par `Supervised::take_stdio` ; stderr lu par une tâche vers `logs`.
  - `mod.rs` : `pub(crate) struct Workers` : `get(key) -> Result<Arc<Worker>, v1::Error>` (lance à la première
    contribution utilisée : `spawn_durable { program: <dossier>/<main>, cwd: <dossier>, env: [PATH, HOME, LANG, LC_ALL]
    du démon, rien d'autre, stdin/stdout en tubes, stderr vers `logs` }`) ; arrêt après 5 min sans appel
    (`IDLE = 300 s`) ; trois morts en 60 s → `disabled`, `last_error`, `PluginWorkerStateChanged` ; relance manuelle
    par `plugin_restart` ; `plugin_worker_state` tenu à jour ;
  - `logs.rs` : `<NYRIS_HOME>/plugins/<clé>/logs/worker.log` tourné à 1 Mio (`worker.log.1`), lignes bornées à 8 Kio ;
    bras `plugin_logs` (200 dernières lignes au plus) ;
  - `peer.rs` : `classify` reçoit aussi `workers: &HashMap<u32, (u64, String)>` (pid, instant de démarrage → clé) ; un
    maillon de la chaîne qui est un worker → `PeerIdentity.plugin = Some(key)` ; `effective_kind` → `Plugin` quel que
    soit le genre déclaré ; serveur : toute requête d'une connexion `Plugin` → `plugin_caller_refused` (« Un plugin
    passe par son API d'hôte ») ; `consent::human` (CLI) faux pour ce genre ;
  - `crates/nyris-fake-plugin` : worker de test (licence MIT) qui écrit son environnement et ses descripteurs dans un
    fichier, répond aux méthodes, peut lancer `nyris`, mourir, se taire, refuser un crochet.
- [ ] **Step 1 : tests rouges** : `line_codec_caps_1mib` ; `call_times_out_30s` ; `log_rotates_1mib` ;
  `plugin_worker_env` (aucune variable `NYRIS_*`, aucun jeton, descripteurs 0, 1, 2 seulement ; arrêt à 5 min, horloge
  simulée ; trois plantages → `disabled`) ; `plugin_worker_cli_not_human` (le faux worker lance `nyris tab list` et se
  connecte au socket : genre `plugin`, `plugin_caller_refused`, test humain faux) ; `classify_plugin_ancestor` (pur).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-fake-plugin -p nyris-cli`
  puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 line_codec
  call_times_out log_rotates plugin_worker classify_plugin` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy Windows (`spawn_durable` sous Windows : stdio seuls
  hérités). **Step 5 :** commit « plugins : hôte des workers, genre plugin ».

### Task 3 : API d'hôte et permissions ; revue d'installation

**Files :** Create `crates/nyris-daemon/src/plugins/worker/api.rs` ; Modify `crates/nyris-daemon/src/plugins/
{plan.rs,update.rs,install.rs}`, `crates/nyris-app/src/plugins/dialog.rs` (J8e), `crates/nyris-cli/src/plugin.rs` ;
Test : `#[cfg(test)]` de `api.rs`, `update.rs`.

**Interfaces :**
- Consumes : `files::guard::{root_of, resolve, write_allowed}` et `FileWrite` avec contrôle de base (J9a),
  `net::fetch` (J12h), notifications (J4), `plugin_settings` (migration J12a).
- Produces :
  - `api.rs` : `pub(crate) fn required(method: &str) -> Option<Perm>` (pur, liste fermée : `state.workspaces`,
    `state.tabs`, `state.agents` → `state:read` ; `files.read` → `files:read` ; `files.write` → `files:write` ;
    `notify.show` → `notify` ; `ui.open` → `ui:open` ; `settings.get`, `settings.set` → aucune ; `net.fetch` →
    `net:<hôte de l'URL>` ; autre → `None` = méthode inconnue `-32601`) ; `pub(crate) async fn handle(state, key, method,
    params) -> Result<Value, RpcError>` (permission absente → `-32001` « permission <p> non accordée » ; fichiers :
    espace désigné par `workspace_id`, garde de J9, écriture avec `base` (conflit → erreur), 10 Mio au plus ; `net.fetch`
    : hôte de l'URL égal à un `net:<hôte>` accordé, redirections refusées par J12h ; `ui.open` → `PluginUiOpen` ;
    `notify.show` : titre 120 et corps 500 caractères, nettoyés) ;
  - revue d'installation (J8e) d'un plugin `process` : ligne « Ce plugin s'exécute avec vos droits, sans bac à
    sable. », liste des permissions en clair (`net:<hôte>` : « Réseau vers <hôte> ») ; `update.rs` : `auto_update`
    ignoré pour `process` (plan proposé, jamais appliqué seul ; pastille « Mise à jour disponible »).
- [ ] **Step 1 : tests rouges** : `api_permission_matrix` (chaque méthode avec et sans sa permission) ;
  `files_write_outside_refused` ; `net_fetch_undeclared_host_refused` ; `unknown_method_32601` ;
  `install_review_says_no_sandbox` ; `process_never_auto_updates`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3
  api_permission files_write_outside net_fetch_undeclared unknown_method install_review process_never` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « plugins : API d'hôte fermée, revue sans bac
  à sable ».

### Task 4 : `events`

**Files :** Create `crates/nyris-daemon/src/plugins/worker/events.rs` ; Modify `crates/nyris-daemon/src/{server.rs,
plugins/worker/mod.rs}` ; Test : `#[cfg(test)]` de `events.rs`.

**Interfaces :**
- Consumes : diffusion d'événements du démon (`Event`), `api::required`.
- Produces : `pub(crate) const EVENTS: &[(&str, Perm)] = &[("workspace.created", StateRead), ("agent.stateChanged",
  StateRead), ("tab.opened", StateRead), ("file.saved", FilesRead)];` ; `pub(crate) fn map(ev: &v1::Event) ->
  Option<(&'static str, Value)>` (pur) ; abonnés : plugins qui déclarent l'événement **et** ont la permission ; envoi par
  `notify("event", {name, payload})` (le worker est lancé s'il dort) ; file de 256 événements par worker, les plus
  anciens jetés ; bras `plugin_event_emit` (mode `dev`).
- [ ] **Step 1 : tests rouges** : `map_closed_list` ; `events_filtered_by_permission` ; `queue_drops_oldest` ;
  `emit_dev_only`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 map_closed events_filtered
  queue_drops emit_dev` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « plugins : événements ».

### Task 5 : `hooks` (refus bloquant, 2 s)

**Files :** Create `crates/nyris-daemon/src/plugins/worker/hooks.rs` ; Modify le point d'écriture de `FileWrite`
(`crates/nyris-daemon/src/files/`, J9a) et la création d'espace (`crates/nyris-daemon/src/projects/`), `server.rs` ;
Test : `#[cfg(test)]` de `hooks.rs`, `tests/plugin_worker.rs`.

**Interfaces :**
- Consumes : `Rpc::call` avec délai, `sanitize_label` (J11a1) pour les messages.
- Produces : `pub(crate) enum HookAction { FileSave, WorkspaceCreate }` ; `pub(crate) const HOOK_TIMEOUT: Duration = 2 s;`
  ; `pub(crate) async fn before(state, action, payload) -> Result<Vec<String> /* annotations */, v1::Error>` (crochets
  « avant » des plugins actifs dans l'ordre d'installation ; `{"refuse": "<message>"}` → `plugin_hook_refused`
  « <plugin> : <message> » et l'action n'a pas lieu ; `{"annotate": "<texte>"}` → annotation montrée en toast ; pas de
  réponse en 2 s, erreur, plantage → l'action passe, journalisé) ; message nettoyé (contrôles et caractères de format
  retirés) et borné à 500 caractères ; `after(state, action, payload)` sans attente ; bras `plugin_hook_fire` (dev).
- [ ] **Step 1 : tests rouges** : `plugin_hook_refuses` (refus → `FileWrite` échoue, fichier inchangé ; crochet muet →
  passe à 2 s, horloge simulée) ; `hook_message_sanitized` ; `after_hooks_never_block` ; `hook_fire_dev_only`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  plugin_hook hook_message after_hooks hook_fire` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « plugins : crochets avant et après ».

### Task 6 : `commands` exécutables, `statusBarItems`, `settings`

**Files :** Create `crates/nyris-app/src/plugins/{status.rs,settings.rs}` ; Modify
`crates/nyris-daemon/src/{plugins/worker/api.rs,server.rs}`, `crates/nyris-app/src/{plugins/mod.rs,status_bar.rs,
settings_window/mod.rs,commands.rs}` ; Test : `#[cfg(test)]` des mêmes.

**Interfaces :**
- Consumes : `RunPluginCommand` (J8e), barre d'état (J4d), `plugin_settings`.
- Produces :
  - démon : `plugin_command_run` → `call("command", {id, workspace_id})` ; méthode d'hôte `status.set` (toujours
    permise, éléments déclarés seulement : texte 64, info-bulle 200 caractères) → `PluginStatusItemsChanged` ;
    `plugin_status_items` ; `plugin_settings_get|set` (valeurs validées contre le schéma du manifeste par une
    validation minimale des types `string|number|boolean|enum` — `// ponytail:` types simples seulement, `jsonschema`
    de J12h si un plugin en demande plus ; 64 Kio) ; `settings.changed` notifié au worker ;
  - app : entrées de palette des commandes de worker (`RunPluginCommand` étendu) ; éléments de barre d'état (texte,
    icône Lucide nommée, info-bulle, clic → commande) ; page du plugin dans les réglages (formulaire généré depuis le
    schéma).
- [ ] **Step 1 : tests rouges** : `worker_command_called` ; `status_set_declared_only` ; `settings_validated` ;
  `status_item_rendered` ; `settings_form_from_schema`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 worker_command
  status_set settings_validated status_item settings_form` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « plugins : commandes, barre d'état,
  réglages ».

### Task 7 : `panels` (vue d'aperçu, canal)

**Files :** Create `crates/nyris-app/src/plugins/panels.rs` ; Modify `crates/nyris-app/src/{view_slot.rs,
preview/host*.rs}`, `crates/nyris-daemon/src/{plugins/worker/api.rs,server.rs}` ; Test : `#[cfg(test)]` des mêmes.

**Interfaces :**
- Consumes : `PreviewHost`, `PreviewSpec { channel: true }`, `Root::File` sur le dossier du plugin (J12e), barre de
  droite (J5).
- Produces : feuille `{"view": "plugin", "key": …, "panel": …}` ou panneau de la barre de droite selon `location` ;
  racine = dossier du plugin, entrée `entry` ; canal : message de la vue → `plugin_panel_message` → `call("panel.message",
  {panel_id, message})` ; le worker répond ou pousse par `panel.post` → `PluginPanelPost` → vue ; **mêmes permissions**
  : une méthode d'hôte demandée depuis le panneau passe par `api::handle` du plugin ; messages ≤ 1 Mio, JSON objet ;
  aucun réseau (CSP de J12e) ; `ui.open` ouvre le panneau demandé ; devtools de la vue en mode `dev` seulement.
- [ ] **Step 1 : tests rouges** : `panel_rooted_in_plugin_dir` ; `panel_message_roundtrip` ; `panel_same_permissions` ;
  `panel_devtools_dev_only` ; `ui_open_panel`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon -- --test-threads=3 panel_ ui_open_panel`
  → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « plugins : panneaux ».

### Task 8 : `customEditors`

**Files :** Create `crates/nyris-app/src/plugins/editors.rs` ; Modify `crates/nyris-app/src/{open_file.rs,view_slot.rs}` ;
Test : `#[cfg(test)]` de `editors.rs`.

**Interfaces :**
- Consumes : panneaux (tâche 7), `files.read|write` (tâche 3), contrôle de base et conflits de J9.
- Produces : ouvrir un fichier dont l'extension est déclarée par un éditeur personnalisé (plugin actif, permissions
  `files:read` et `files:write`) → feuille `{"view": "plugin-editor", "key", "editor", "path"}` ; « Ouvrir avec
  l'éditeur de texte » toujours proposé ; le panneau reçoit `{path, workspace_id}` à l'ouverture et lit et écrit par
  l'API d'hôte (`base` obligatoire, conflit → bandeau de J9 « Modifié ailleurs ») ; sans `files:write` : lecture seule.
- [ ] **Step 1 : tests rouges** : `editor_chosen_by_extension` ; `write_needs_base` ; `conflict_banner` ;
  `readonly_without_write`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 editor_chosen write_needs_base
  conflict_banner readonly_without` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « plugins : éditeurs personnalisés ».

### Task 9 : `syntaxes` par syntect

**Files :** Modify `crates/nyris-app/Cargo.toml` (`gpui-component = { version = "1.0.0", features = ["syntect"] }`), la
coloration de l'éditeur de J9, `crates/nyris-daemon/src/plugins/install.rs` (contrôle des fichiers) ; Test :
`#[cfg(test)]` de la coloration, fixtures `crates/nyris-app/tests/fixtures/syntaxes/`.

**Interfaces :**
- Consumes : `SyntaxDef { path, scope, extensions }` (tâche 1).
- Produces : à l'installation, chaque grammaire est lue et compilée par syntect (`SyntaxDefinition::load_from_str` ou
  `.tmLanguage` par le chargeur de syntect), échec → `plugin_invalid` ; 1 Mio par fichier ; jamais une grammaire
  tree-sitter ni un fichier binaire ; l'éditeur choisit tree-sitter (J9) d'abord, puis la grammaire de plugin pour une
  extension que J9 ne connaît pas.
- [ ] **Step 0 :** `cargo tree -p gpui-component -e features` : la feature `syntect` ne tire aucune licence refusée ;
  sinon arrêt et signalement.
- [ ] **Step 1 : tests rouges** : `sublime_syntax_loaded` ; `tmlanguage_loaded` ; `binary_grammar_refused` ;
  `tree_sitter_wins_known_ext`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon -- --test-threads=3 sublime_syntax
  tmlanguage binary_grammar tree_sitter_wins` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « plugins : grammaires par syntect ».

### Task 10 : outils — `types`, `test`, `shot`, `dev watch|emit|hook|request`, `logs`, `restart`

**Files :** Create `crates/nyris-cli/assets/{plugin-api.d.ts,plugin-api.schema.json}`,
`crates/nyris-cli/tests/plugin_dev.rs` ; Modify `crates/nyris-cli/src/plugin.rs`, `crates/nyris-daemon/src/{plugins/
dev.rs,server.rs}` ; Test : `#[cfg(test)]` de `plugin.rs`, `tests/plugin_dev.rs`.

**Interfaces :**
- Consumes : requêtes de la tâche 1, `PreviewEngine` (J12e) pour `shot`, `notify` 9.0.0, mode `dev` de J8e.
- Produces (en-tête : Orca `src/cli/plugins/`) :
  - `nyris plugin types [--out <dossier>]` : écrit `plugin-api.d.ts` et `plugin-api.schema.json` (méthodes d'hôte,
    événements, crochets, messages de panneau ; un test vérifie qu'ils listent exactement `api::required` et `EVENTS`) ;
  - `nyris plugin test <dossier> --scenarios <fichier.jsonl>` : démon de test (`NYRIS_HOME` temporaire, socket à lui),
    plugin installé en `dev`, chaque ligne (`{"request": …, "expect": …}` ou `{"emit": …}` ou `{"hook": …}`) rejouée,
    rapport, sortie 1 au premier écart ; démon arrêté à la fin ;
  - `nyris plugin shot <clé> --panel <id> [--width --height --out]` → `plugin_shot` (panneau rendu dans le moteur
    « Aperçu », capture PNG) ;
  - `nyris plugin dev watch <dossier>` (`notify` : relance du worker et rechargement des panneaux à chaque changement,
    300 ms de regroupement) ; `dev emit <clé> <événement> [json]` ; `dev hook <clé> <crochet> [json]` ; `dev request
    <clé> <méthode> [json]` ; `logs <clé> [--tail n]` ; `restart <clé>`.
- [ ] **Step 1 : tests rouges** : `types_match_api` ; `test_replays_scenarios` ; `shot_writes_png` (faux Chrome) ;
  `dev_watch_restarts` ; `dev_request_roundtrip` ; `logs_tail`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli -p nyris-daemon --
  --test-threads=3 types_match test_replays shot_writes dev_watch dev_request logs_tail` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « cli : outils de développement des
  plugins ».

### Task 11 : guide `nyris-plugin`

**Files :** Modify `crates/nyris-cli/guides/nyris-plugin/` (J8e : `SKILL.md` et références) ; Create
`crates/nyris-cli/guides/nyris-plugin/process.md` ; Test : `#[cfg(test)]` de `guide.rs` (J8a).

- Produces : `process.md` : manifeste `process` (`main`, permissions, contributions), protocole JSON-RPC (une ligne,
  1 Mio), méthodes d'hôte et permissions, événements, crochets (refus, 2 s), panneaux et canal, éditeurs, grammaires
  syntect, outils de développement, « sans bac à sable », aucune variable `NYRIS_*` ni CLI depuis le worker.
- [ ] **Step 1 :** test rouge `plugin_guide_lists_process` ; **Step 2 :** écrire ; **Step 3 :** → PASS ; **Step 4 :**
  commit « guide : nyris-plugin, plugins process ».

### Task 12 : bout en bout, notices, `features.md`

**Files :** Modify `crates/nyris-daemon/tests/plugin_worker.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`.

- Produces : `plugin_process_end_to_end` (plugin de test installé par plan et `--approve` : commande de palette →
  worker → `status.set` → élément de barre ; crochet « avant » qui refuse un enregistrement ; panneau qui lit un fichier
  par l'API) ; notices (Orca : cadres isolés, sous-commandes de développement) ; `features.md`.
- [ ] **Step 1 :** test rouge ; **Step 2 :** notices, `features.md` ; **Step 3 :** suite complète une fois (commandes de
  J12a T13, plus `nyris-fake-plugin` construit) ; **Step 4 :** commit « J12g : bout en bout, notices, features.md ».

## `docs/features.md` : lignes de J12g

| Ligne | Après J12g | Tâche |
|---|---|---|
| 434 contributions de plugin | `[x]` « + panneaux, commandes exécutables, événements, crochets, grammaires, éditeurs (J12g) » ; parts de J8 inchangées | 4–9 |
| 435 cadres isolés, API d'hôte | `[x]` | 3, 7 |
| 437 outils de développement | `[x]` « `types`, `test`, `shot`, `dev watch|emit|hook|request` (J12g) ; le reste : J8e » | 10 |
| 459 `nyris plugin …` | `[x]` « + `logs`, `restart` (J12g) » | 10 |
| 517 éditeurs personnalisés, grammaires | `[x]` | 8, 9 |

## Self-review

- **Couverture** : §5.12 → 1–10 ; §5.21 lignes plugin → 2, 3 ; §6 : `plugin_worker_env`, `plugin_worker_cli_not_human`,
  `plugin_hook_refuses`, manifeste `process` → 1, 2, 5. §7 J12g : douze tâches.
- **Types** : `Execution::Process`, `PERMISSIONS`, `Workers`, `Rpc`, `api::required`, `EVENTS`, `HookAction`,
  `before`, `PeerIdentity.plugin`, `CLIENT_KIND_PLUGIN`.
- **Numéros** : 448–458, 213–216, 87–90, champs 260–265 de `Plugin`, `ClientKind` 5.
- **Proportion** : listes fermées de la spec, signatures, tests.
