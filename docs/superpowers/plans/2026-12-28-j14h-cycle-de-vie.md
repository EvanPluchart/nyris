# J14h — Cycle de vie : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** plan de la chaîne de sortie (spec §10.1, §14.1). Part de J14a fusionné ; J14b (installateurs, schéma,
`install.json`) et J14c (copie stable, `--boot`) **conseillés** avant les tâches 2, 3 et 5, qui le vérifient en Step 0.
Tourne en parallèle de J14c et J14f. J14i l'attend. Numéros : table de `2026-12-28-j14a-socle.md` (`Request` 401
`lifecycle_op`, `Response` 188 `machine_state` variantes **1–9**, `AppCommand` 40 `open_target`, capacité
`lifecycle.v1`).

**Portées (réconciliation du 2026-12-28, spec §15.1).** Chaque tâche de ce plan qui ajoute une requête (ou une variante
d'une requête existante) ajoute au même commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc
`// J14H`), selon la table du §15.1 de la spec, avec sa ligne de `scope_rule_exhaustive`.

**Goal :** « `nyris` dans le `PATH`, une instance par profil, ouvrir depuis l'OS et par `nyris://`, « Ouvrir dans »
réglable, une désinstallation qui ne laisse rien et ne touche rien d'autrui, un accueil sans surimpression, « À
propos », le proxy et les autorités, la politique appliquée, les profils d'activité et la veille, le service
utilisateur » (spec §5.14, §14 R1, R16, R30).

**Architecture :**
- **Protocole** : section `// J14h (lifecycle.v1)` de `settings.proto` ; `Request` 401, `Response` 188 (variantes 1–9 de
  `MachineState`) ; `AppCommand` 40 `OpenTarget` (`cli.proto`).
- **Runtime** : `crates/nyris-runtime/src/deep_link.rs` (grammaire fermée, pure).
- **Démon** : module neuf `crates/nyris-daemon/src/lifecycle/{mod.rs,cli_path.rs,service.rs,uninstall.rs,power.rs,
  wake.rs,proxy_system.rs,policy_apply.rs}` ; `net/proxy.rs` (J14a) branché sur les réglages `network.*`.
- **App** : `crates/nyris-app/src/lifecycle/{mod.rs,single_instance.rs,open_os.rs,onboarding.rs,tips.rs,whats_new.rs,
  about.rs,network_page.rs,uninstall_dialog.rs}` ; `main.rs` (`on_open_urls`, `on_reopen` de gpui 0.3) ; extension
  d'« Ouvrir dans » de J9a.
- **CLI** : `crates/nyris-cli/src/lifecycle.rs` : extension de `nyris open` (J8a), `nyris uninstall`, `nyris cli
  install`, `nyris service install|status|uninstall`.

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0` (`App::on_open_urls`, `on_reopen`), gpui-kit `1.0.0`, tokio 1.54 ;
`objc2-app-kit` 0.3 (Dock seulement), `objc2-core-foundation` 0.3, `system-configuration` 0.8 (au lock,
`SCDynamicStoreCopyProxies`), appels C écrits à la main pour CFNetwork (PAC) et IOKit (`IOPSCopyPowerSourcesInfo`) (R20),
`windows` 0.62 (`WinHttpGetIEProxyConfigForCurrentUser`, `WinHttpGetProxyForUrl`, `GetSystemPowerStatus`,
`SetThreadExecutionState`, Planificateur de tâches par COM), `zbus` 5.19 (logind). Aucun crate neuf.

**Spec :** §2 objectif 8 ; §3.3 (proxy et autorités) ; §5.2 (politique) ; §5.14 en entier ; §5.12 (pages `General`,
`Network`) ; §5.22 ligne J14h ; §5.24 lignes J14h ; §7 (plan de désinstallation) ; §8 (liens, agent local) ; §9
(`deep_link_parse_*`) ; §11.1 l. 795–797, 799–801, 805–807, 818–820, 825, 826 ; §11.3 (l. 795, 800, 801) ; §12 Rulings
32–34 ; §14 R1 (service utilisateur, `--boot`), R2, R16, R23 (proxy), R30, R38.

**Sources (MIT) :** Orca `aa011193` : `src/main/cli/` (`cli-install-constants.ts` : `/usr/local/bin/orca`, invite
d'administrateur par `osascript`), `src/main/uninstall/` (`orca-uninstall-cleanup.ts` : plan, étapes indépendantes,
rapport par étape), `src/main/startup/` (redirection d'un second lancement, routage des liens), `src/main/power/`
(assertion de veille, capot sous Linux), `src/main/network/` (proxy du système, PAC, autorités), `src/main/
external-editors/` (liste des apps), `src/renderer/src/components/onboarding/` (éléments de démarrage),
`src/renderer/src/components/window-ownership/` (instance unique). T3Code (`ManagedPolicy.ts`, `BackgroundPolicy.ts`) :
d'après `docs/features.md` l. 825–826 seulement. En-tête de chaque fichier repris.

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → (5 ∥ 6 ∥ 7) → 8 → 9 → 10 → 11 → 12**. 5 (proxy), 6 (énergie, veille), 7 (politique) sont
disjoints.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{settings,cli,daemon}.proto`, `nyris-protocol`, `client.rs`, `server.rs` |
| 2 | app | 2, 3 | `nyris-runtime/src/deep_link.rs`, `nyris-app/src/lifecycle/{single_instance,open_os}.rs`, `main.rs` |
| 3 | démon | 4 | `lifecycle/{cli_path,service}.rs` |
| 4 | démon | 5, 6, 7 | `lifecycle/{proxy_system,power,wake,policy_apply}.rs`, `net/proxy.rs` |
| 5 | démon puis app | 8 | `lifecycle/uninstall.rs`, `nyris-app/src/lifecycle/uninstall_dialog.rs` |
| 6 | app | 9, 10 | `nyris-app/src/lifecycle/{onboarding,tips,whats_new,about,network_page}.rs`, « Ouvrir dans » (J9a) |
| 7 | CLI | 11 | `nyris-cli/src/lifecycle.rs`, guides |
| 8 | seule | 12 | bout en bout, notices, `features.md` |

## Global Constraints

**Liens et instance (spec §5.14, R16, R30, mot pour mot)**
- « un lien ne fait que naviguer ou préremplir ; toute action reste un clic de l'humain dans l'app » ; « Paramètre
  inconnu ignoré ; chemin hors des projets connus refusé (« Ce lien vise un dossier inconnu ») ; 8 Kio au plus ».
- Formes : `nyris://open?project=…&workspace=…&file=…&line=…`, `nyris://settings?page=…&q=…`, `nyris://prompt?…`
  (brouillon jamais envoyé ; grammaire de J11e, réconciliation du 2026-12-28) ; les formes de J11 et J13 s'ajoutent par leur jalon ou J14k3.
- R16 : « J14h **étend** `nyris open` de J8a (argument positionnel facultatif) ; les fichiers passent par l'AppCommand 23
  `open_file` de J9 ; `OpenTarget` (40) ne sert qu'aux URL `nyris://` et aux dossiers. « Ouvrir dans » étend
  `external_editor_list` / `external_editor_open` de J9a ; la liste réglable est un réglage `open_in.apps` ».
- R30 : « Par `App::on_open_urls` et `on_reopen` de gpui 0.3, jamais un second délégué `NSApplication` ».
- Instance unique : verrou `<NYRIS_HOME>/app.lock` ; second lancement → arguments transmis puis sortie.

**`PATH` et service (R1, R2)** : lien `/usr/local/bin/nyris` → `/Applications/Nyris.app/Contents/MacOS/nyris` ; dossier
non inscriptible → invite d'administrateur du système (`osascript … with administrator privileges`), « jamais `sudo` par
Nyris » ; service utilisateur (agent launchd, unité systemd `--user`, tâche planifiée à l'ouverture de session) qui lance
**toujours** `bin/boot/nyris-daemon --boot` (J14c) ; « désactivable, désactivé par défaut tant que la `1.0.0` n'est pas
publiée, activé par défaut ensuite ».

**Désinstallation** : « hooks et entrées marqués « Nyris » …, jamais une entrée non marquée ni celles d'Orca » ; étapes
indépendantes, une étape en échec rapportée sans arrêter les autres ; « données gardées par défaut » ; suppression des
données confirmée en tapant le nom du dossier ; geste humain.

**Accueil** : « une liste « Pour commencer » au premier lancement, en bas de la barre de gauche, pas de visite en
surimpression » ; astuces : « une ligne dans les états vides et sous les champs concernés, jamais une bulle » ;
« Nouveautés » ouvertes une fois dans un onglet non focalisé.

**Réseau (§5.14, R23)** : `network.proxy` = `système` (défaut) | `aucun` | `manuel` | `pac` ; « PAC évalué par l'OS,
jamais par Nyris » (Linux : refus avec la raison) ; identifiants au coffre (`proxy/<hôte>`), passés à `curl` par stdin ;
autorités copiées dans `<NYRIS_HOME>/network/ca/` et données aux enfants sans identifiant.

**Énergie** : `power.profile` `performances` | `équilibré` (défaut) | `économie` ; « une tâche planifiée n'est jamais
sautée, seulement les scrutations » ; veille : Linux `systemd-inhibit --what=idle:sleep --mode=block` (+ capot si coché,
désactivé par défaut), Windows `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)`, macOS `caffeinate` de J6c
inchangé ; mêmes délais que J6c.

**Interface** : Atelier ; la liste « Pour commencer » et les astuces en texte atténué, jamais ambre ; tailles par
`zoom::scaled` ; textes français.

**Machine et tests** : portes de J14a ; porte Windows (tâches 1, 4–8) ; le service, le lien du `PATH` et la
désinstallation travaillent dans des racines **injectées** (dossier temporaire tenant lieu de `/usr/local/bin`,
`~/Library/LaunchAgents`, `~/.config/systemd/user`) ; aucun test n'installe un vrai service ni ne lance `launchctl`,
`systemctl` ou `schtasks` (exécuteur de commandes injecté qui les enregistre) ; aucun réseau.

## Review Focus

1. **Un lien `nyris://` ne déclenche jamais d'action**, ne vise jamais un dossier inconnu et refuse plus de 8 Kio. →
   tâche 2 (`deep_link_parse_*`, `link_never_sends_prompt`).
2. **La désinstallation ne retire aucune entrée qu'elle n'a pas écrite** (hooks d'Orca, entrées non marquées) et garde
   les données sans case cochée. → tâche 8 (`uninstall_keeps_foreign_hooks`, `uninstall_keeps_data_by_default`).
3. **Le service lance toujours `--boot`**, jamais `bin/current` directement. → tâche 4 (`service_points_to_boot`).
4. **Un PAC n'est jamais évalué par Nyris** ; les identifiants du proxy ne passent jamais par `argv` ni l'environnement.
   → tâche 5 (`pac_resolved_by_os_only`, `proxy_credentials_via_stdin`).
5. **Un second lancement ne crée pas de seconde app** et transmet ses arguments. → tâche 3
   (`second_launch_forwards_and_exits`).

---

### Task 1 : contrat `lifecycle.v1` et `OpenTarget`

**Files :** Modify `proto/nyris/v1/{settings.proto,cli.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]`.

**Interfaces :**
- Produces (`settings.proto`, section J14h) :
  - `LifecycleOp { oneof op { CliPathStatus cli_path_status = 1; CliPathInstall cli_path_install = 2; UninstallPlanReq
    uninstall_plan = 3; UninstallApply uninstall_apply = 4; PowerStatus power_status = 5; ServiceStatus service_status =
    6; ServiceSet service_set = 7; ProxyTest proxy_test = 8; } }` (R16 : ni `OpenInApps` ni `OpenInSet`) ;
    `CliPathInstall { bool use_admin_prompt = 1; }` ; `UninstallApply { repeated string steps = 1; bool delete_data = 2;
    string confirm_dir_name = 3; }` ; `ServiceSet { bool enabled = 1; }` ; `ProxyTest {}` ;
  - variantes de `MachineState` (bande 1–9) : 1 `CliPathState cli_path` (`{ installed, target, is_ours, needs_admin,
    message }`), 2 `UninstallPlan uninstall_plan` (`repeated UninstallStep steps` ; `UninstallStep { id, label, detail,
    reversible, default_on }`), 3 `UninstallResult uninstall_result` (`repeated StepOutcome` `{ id, ok, detail }`), 4
    `PowerState power` (`{ profile, on_battery, low_power, interval_factor, wake_held, lid_inhibit }`), 5 `ServiceState
    service` (`{ supported, installed, enabled, kind, path }`), 6 `ProxyTestResult proxy_test` (`{ ok, detail, via }`) ;
    7–9 libres pour J14h ; `reserved_none = 30` de J14a inchangé ;
  - `cli.proto` : `AppCommand` 40 `OpenTarget open_target` (`OpenTarget { repeated string dirs = 1; string url = 2; }`) ;
  - `daemon.proto` : `Request` 401 `lifecycle_op` ; `Response` 188 `machine_state` (posée ici si J14j ou J14k3 ne l'ont
    pas déjà fait : le premier fusionné l'ajoute) ; `CAP_LIFECYCLE = "lifecycle.v1"` ;
  - `server.rs` : `CliPathInstall`, `UninstallApply`, `ServiceSet` : geste humain (genre `Desktop` local).
- [ ] **Step 0 :** `grep -nE "= 401;|= 188;" proto/nyris/v1/daemon.proto` ; `grep -nE "= 40;" proto/nyris/v1/cli.proto`
  → libres ou, pour 188, déjà `machine_state` (alors ne rien rajouter).
- [ ] **Step 1 : tests rouges** : `lifecycle_messages_roundtrip`, `open_target_roundtrip`, `uninstall_apply_needs_human`,
  `lifecycle_needs_cap`. **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p
  nyris-runtime -p nyris-daemon -- --test-threads=3 lifecycle_ open_target uninstall_apply_needs` → FAIL.
- [ ] **Step 3–4 :** écrire ; → PASS ; portes ; porte Windows. **Step 5 :** commit « protocole : lifecycle.v1 et
  open_target ».

### Task 2 : liens `nyris://` (grammaire fermée)

**Files :** Create `crates/nyris-runtime/src/deep_link.rs` ; Modify `crates/nyris-runtime/src/lib.rs` ; Test :
`#[cfg(test)]`.

**Interfaces :** `pub enum DeepLink { Open { project: Option<String>, workspace: Option<String>, file: Option<String>,
line: Option<u32> }, Settings { page: Option<String>, query: Option<String> }, Prompt(PromptLink)
}` (*réconciliation du 2026-12-28 : la forme `prompt` est déléguée à `nyris_runtime::prompt_link::parse` de J11e, sa
seule grammaire ; `PromptLink` porte `workspace` ; ses limites (texte ≤ 16 Kio) priment sur `text ≤ 4 Kio` ci-dessous*) ; `pub fn parse(url: &str) -> Result<DeepLink, LinkError>` (schéma `nyris` exact, hôte = forme, décodage
pourcent strict, paramètres inconnus ignorés, ≤ 8 Kio, `line` 1–10⁷, `text` ≤ 4 Kio) ; `LinkError::{NotNyris,
UnknownForm, TooLong, BadParam(&'static str)}` ; la résolution d'un `file` en chemin d'un projet connu est faite par
l'app (tâche 3), jamais ici.
- [ ] **Step 1 : tests rouges** : `deep_link_parse_open`, `deep_link_parse_settings`, `deep_link_parse_prompt`,
  `deep_link_parse_unknown_form`, `deep_link_parse_too_long`, `deep_link_parse_ignores_unknown_params`,
  `deep_link_parse_bad_percent`, `deep_link_parse_line_bounds`.
- [ ] **Step 2–4 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -- --test-threads=3 deep_link_parse` → FAIL ;
  implémenter ; → PASS ; portes. **Step 5 :** commit « runtime : liens nyris:// ».

### Task 3 : instance unique, ouvrir depuis l'OS, routage des liens

**Files :** Create `crates/nyris-app/src/lifecycle/{mod.rs,single_instance.rs,open_os.rs}` ; Modify
`crates/nyris-app/src/{main.rs,daemon_link.rs}` ; Test : `#[cfg(test)]`.

**Interfaces :**
- Consumes : `deep_link::parse`, AppCommand 23 `open_file` (J9a), AppCommand 40 (tâche 1), AppCommand 41 (J14a),
  `App::on_open_urls`, `App::on_reopen` (gpui 0.3), ajout de projet de J3 (`ProjectAdd`), composer de J7 (brouillon).
- Produces :
  - `single_instance::acquire(home) -> Result<Guard, AlreadyRunning>` (verrou exclusif sur `<NYRIS_HOME>/app.lock` :
    `flock` / `LockFileEx`) ; `AlreadyRunning` → envoi des arguments par le démon (`OpenTarget` pour URL et dossiers,
    `open_file` pour fichiers) ; démon injoignable → `<NYRIS_HOME>/daemon/app.sock` (socket local de l'app, mêmes règles
    de dossier 0700 et de publication que l'architecture §5, protocole minimal : une ligne JSON `{ dirs, files, url }`)
    puis sortie ; l'app ouverte vient au premier plan ;
  - `open_os::route(args: OpenArgs, cx)` : dossier → espace qui le contient, sinon proposition « Ajouter comme projet »
    (confirmée ; non-git → dialogue de J3) ; fichier → éditeur de J9 dans l'espace qui le contient, sinon fichier libre ;
    URL → `deep_link::parse` puis navigation : `Open` (chemin résolu **contre les projets connus seulement**, sinon toast
    « Ce lien vise un dossier inconnu »), `Settings` (`open_settings`), `Prompt` (remis au gestionnaire
    `hosts/prompt_link.rs` de J11e : brouillon dans le composer de l'espace, jamais envoyé) ;
  - `main.rs` : `cx.on_open_urls(…)` (URL et fichiers déposés sur le Dock) et `cx.on_reopen(…)` ; `argv` sous Windows et
    Linux par le même `route`.
- [ ] **Step 1 : tests rouges** : `second_launch_forwards_and_exits` (deux `acquire` dans le même `NYRIS_HOME` → le
  second rend `AlreadyRunning`) ; `forward_via_app_socket_when_daemon_down` ; `folder_in_workspace_opens_it` ;
  `unknown_folder_asks_before_adding` ; `file_routes_to_open_file` ; `link_unknown_dir_refused` ;
  `link_never_sends_prompt` (le brouillon est posé, aucun envoi au chat) ; `link_settings_opens_page`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 second_launch forward_via folder_in
  unknown_folder file_routes link_` → FAIL.
- [ ] **Step 3–4 :** implémenter ; → PASS ; portes. **Step 5 :** commit « app : instance unique et ouverture depuis
  l'OS ».

### Task 4 : `nyris` dans le `PATH` et service utilisateur

**Files :** Create `crates/nyris-daemon/src/lifecycle/{mod.rs,cli_path.rs,service.rs}` ; Modify `server.rs` ; Test :
`#[cfg(test)]`, `crates/nyris-daemon/tests/lifecycle.rs` (neuf).

**Interfaces :**
- Consumes : `InstallInfo` (J14b), `Paths::bin_dir()` et `bin/boot/` (J14c ; Step 0 : absents → la tâche s'arrête au
  lien du `PATH` et laisse le service à un amendement, en le disant), exécuteur de commandes injectable.
- Produces :
  - `cli_path::status(info, roots) -> CliPathState` (macOS : `/usr/local/bin/nyris` lien vers la CLI du paquet ? ;
    Windows : `bin\` de l'installateur dans le `PATH` de l'utilisateur ; Linux : `.deb`/`.rpm` → `/usr/bin/nyris` ;
    AppImage → `~/.local/bin/nyris`) ; `cli_path::install(info, use_admin_prompt)` : macOS lien, dossier non
    inscriptible → `osascript -e 'do shell script "ln -sf <cible> /usr/local/bin/nyris" with administrator privileges'`
    (arguments cités par une fonction pure testée, jamais interpolés sans citation) ; AppImage : `~/.local/bin/nyris`
    (lien vers un petit lanceur qui suit l'AppImage déplacée : script `sh` de deux lignes qui lit
    `~/.local/share/nyris/appimage-path`) ; Windows et paquets Linux : `is_ours` seulement (posé par le paquet) ;
  - `service.rs` : `fn plan(kind, info, bin_dir) -> ServiceFiles` : macOS `~/Library/LaunchAgents/dev.nyris.daemon.plist`
    (`ProgramArguments` = `[<bin>/boot/nyris-daemon, --boot]`, `RunAtLoad`, `KeepAlive { SuccessfulExit: false }`,
    `ProcessType Interactive`) ; Linux `~/.config/systemd/user/nyris-daemon.service` (`ExecStart=<bin>/boot/nyris-daemon
    --boot`, `Restart=on-failure`, plafonds de J0 et J11 repris s'ils existent) ; Windows : tâche planifiée « à
    l'ouverture de session » par l'API COM du Planificateur (`ITaskService`), action `<bin>\boot\nyris-daemon.exe --boot` ;
    `install`, `uninstall`, `status` ; activation par défaut : réglage `service.enabled` au registre, défaut
    `false` tant que `InstallInfo.version < 1.0.0`, `true` ensuite (lu à la première exécution d'une version ≥ 1.0.0,
    une seule fois, sans réécrire un choix de l'humain) ; le démon installé en service « ne s'arrête plus seul »
    (architecture §5) : le retrait automatique de J0 est coupé quand `service.enabled`.
- [ ] **Step 1 : tests rouges** : `cli_path_status_macos_ours` ; `cli_path_install_uses_admin_prompt_when_readonly`
  (exécuteur injecté : commande `osascript` attendue, cible citée) ; `admin_prompt_quotes_path` (chemin avec `"` et
  espace) ; `appimage_launcher_follows_move` ; `service_points_to_boot` (les trois formes générées contiennent
  `--boot` et jamais `bin/current`) ; `service_default_off_before_1_0` ; `service_default_on_from_1_0_once` ;
  `service_uninstall_removes_files`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 cli_path_
  admin_prompt appimage_launcher service_` → FAIL.
- [ ] **Step 3–4 :** implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « démon : PATH et service
  utilisateur ».

### Task 5 : proxy du système, PAC, identifiants, autorités

**Files :** Create `crates/nyris-daemon/src/lifecycle/proxy_system.rs` ; Modify `crates/nyris-daemon/src/net/proxy.rs`
(J14a), environnement des enfants (`terminals/login_env.rs`, lancement des agents) ; Test : `#[cfg(test)]`,
`tests/lifecycle.rs`.

**Interfaces :**
- Consumes : réglages `network.proxy`, `network.proxy_url`, `network.no_proxy`, `network.pac_url`, `network.ca_files`
  (registre de J14a, ajoutés par cette tâche), `vault::resolve::auth` (J14d : `proxy/<hôte>` ; absent → proxy sans identifiant).
- Produces : `pub enum ProxyMode { System, None, Manual { url, no_proxy }, Pac { url } }` ; `fn system_proxy() ->
  Option<Manual>` (macOS `SCDynamicStoreCopyProxies` par `system-configuration` ; Windows
  `WinHttpGetIEProxyConfigForCurrentUser` ; Linux `HTTPS_PROXY`/`NO_PROXY` de l'environnement de connexion) ; `fn
  pac_for(url_to_fetch, pac_url) -> Result<Option<String>, ProxyError>` (macOS
  `CFNetworkCopyProxiesForAutoConfigurationScript` par appel C, Windows `WinHttpGetProxyForUrl`, Linux →
  `ProxyError::PacUnsupported` « utilisez un proxy manuel ») ; `net::proxy::curl_proxy_args` lit ce mode ; autorités :
  copie de fichiers PEM validés (en-tête `-----BEGIN CERTIFICATE-----`, ≤ 1 Mio) dans `network/ca/`, paquet réuni
  `network/ca-bundle.pem` (autorités du système + ajoutées) passé par `--cacert` ; enfants : `HTTPS_PROXY`, `NO_PROXY`,
  `SSL_CERT_FILE`, `NODE_EXTRA_CA_CERTS`, `GIT_SSL_CAINFO` **sans identifiant** ; `LifecycleOp.ProxyTest` → `HEAD` de
  l'usage `update`.
- [ ] **Step 1 : tests rouges** : `proxy_manual_args` ; `proxy_system_none_when_unset` ; `pac_resolved_by_os_only`
  (aucun moteur JavaScript : sous Linux, `PacUnsupported`) ; `proxy_credentials_via_stdin` (faux `curl` de J14a) ;
  `children_get_proxy_without_credentials` ; `ca_file_must_be_pem` ; `ca_bundle_joined` ; `proxy_test_heads_update`.
- [ ] **Step 2–4 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 proxy_
  pac_ children_get_proxy ca_` → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « réseau :
  proxy du système, PAC, autorités ».

### Task 6 : profils d'activité de fond et veille

**Files :** Create `crates/nyris-daemon/src/lifecycle/{power.rs,wake.rs}` ; Modify les scrutations du démon (statut git
de J5a, `forge/cadence.rs` de J5d, usages de J6d) pour lire `power::interval_factor()` ; le maintien éveillé de J6c
(`caffeinate`) pour Linux et Windows ; Test : `#[cfg(test)]`, `tests/lifecycle.rs`.

**Interfaces :**
- Produces : `power::state() -> PowerState` (macOS `NSProcessInfo.isLowPowerModeEnabled` + `IOPSCopyPowerSourcesInfo`
  par appel C ; Windows `GetSystemPowerStatus` ; Linux `/sys/class/power_supply/*/online` et `status`) relu toutes les
  60 s ; `power::interval_factor(profile, state) -> u32` (`performances` 1 ; `équilibré` 1 sur secteur, 2 sur batterie ;
  `économie` 4) ; les tâches planifiées (`schedule` de J14c, automatisations) n'en tiennent pas compte ;
  `wake::Inhibitor` : Linux `systemd-inhibit --what=idle:sleep[:handle-lid-switch] --mode=block --who=Nyris --why=…
  sleep infinity` tenu en enfant tant qu'un agent travaille (option capot = réglage `power.lid_inhibit`, défaut faux) ;
  Windows : fil dédié qui appelle `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)` puis `ES_CONTINUOUS` à
  la fin ; mêmes délais que J6c (relâche 60 s après le dernier agent, nouvel essai 30 s doublé jusqu'à 16 fois) ;
  élément « Éveillé » de J6c montré sur les trois OS, avec « capot inclus » si coché.
- [ ] **Step 1 : tests rouges** : `interval_factor_table` ; `battery_doubles_balanced` ; `scheduled_tasks_never_slowed`
  ; `linux_inhibitor_args` (exécuteur injecté) ; `lid_inhibit_off_by_default` ; `windows_wake_releases_after_60s`
  (horloge injectée, appels enregistrés) ; `power_status_reports_state`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « démon : profils
  d'activité et veille ».

### Task 7 : politique gérée appliquée (mises à jour, agents)

**Files :** Create `crates/nyris-daemon/src/lifecycle/policy_apply.rs` ; Modify le lancement d'agents (J6a), le
programme de mise à jour (J14c, si fusionné : `updates.mode`, `updates.channel`, `updates.allowed_channels`) ; Test :
`tests/lifecycle.rs`.

**Interfaces :** `fn agent_allowed(policy, agent_id) -> bool` (liste `agents.allowed` ; absente = tous) ; `fn
permission_mode(policy, wanted) -> String` (mode hors `agents.permission_modes` → le plus strict admis, dit dans le
bandeau de l'agent « Mode imposé par votre organisation ») ; un agent hors liste : lancement refusé
(`agent_not_allowed`), le catalogue de J6a le montre désactivé « Géré par votre organisation » ; `remote_access: false`
lu et exposé (`Policy`), appliqué par le jalon J11 s'il existe (J14k3 le rattache sinon) ; documentation des clés dans
`docs/site/…/configuration-geree.md` (fichier créé ici, repris par J14o).
- [ ] **Step 1 : tests rouges** : `policy_blocks_agent_launch` ; `policy_downgrades_permission_mode` ;
  `policy_update_channel_enforced` (si J14c fusionné, sinon `#[ignore]` avec la raison) ;
  `policy_absent_allows_all`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « politique gérée appliquée ».

### Task 8 : désinstallation (plan, application, dialogue)

**Files :** Create `crates/nyris-daemon/src/lifecycle/uninstall.rs`, `crates/nyris-app/src/lifecycle/
uninstall_dialog.rs` ; Modify `menus.rs` (« Désinstaller Nyris… ») ; Test : `#[cfg(test)]`, `tests/lifecycle.rs`.

**Interfaces :**
- Consumes : marqueurs « Nyris » des hooks de J6b (fonction de retrait propre existante de J6b), journal des transactions
  de J8c et J8d (skills, MCP), `cli_path`, `service`, coffre (J14d : `Vault::list` puis `delete` des entrées de Nyris ;
  absent → étape omise), schéma et associations (Windows : désinstallateur NSIS ; macOS : rien à retirer hors du
  paquet ; Linux : paquet), processus (arrêt de l'app, du démon, du pty-host).
- Produces : `uninstall::plan() -> UninstallPlan` (étapes `agent_hooks`, `skills_mcp`, `cli_path`, `service`, `vault`,
  `processes`, `bundle`, `data` (défaut décoché)) ; `uninstall::apply(steps, delete_data, confirm_dir_name) ->
  UninstallResult` : chaque étape isolée (`catch_unwind` non : `Result` par étape), ordre : hooks → skills/MCP →
  `PATH` → service → coffre → données (si cochée et `confirm_dir_name` = nom du dossier de `NYRIS_HOME`) → processus →
  paquet (macOS : `Nyris.app` à la corbeille par `NSFileManager.trashItemAtURL` ; Windows : lance le désinstallateur
  NSIS ; Linux : rend la commande du gestionnaire ou supprime l'AppImage) ; dialogue : plan en tableau navigable, cases
  nommées, champ de confirmation, rapport par étape ; les étapes des jalons J10 à J13 (hôtes distants, écoutes) :
  `register_step` ouvert, rempli par leur jalon ou J14k3.
- [ ] **Step 1 : tests rouges** : `uninstall_keeps_foreign_hooks` (configuration d'agent factice avec une entrée d'Orca
  et une non marquée → intactes) ; `uninstall_keeps_data_by_default` ; `uninstall_data_needs_dir_name` ;
  `uninstall_step_failure_continues` ; `uninstall_order` ; `uninstall_dialog_table_keyboard` ;
  `uninstall_from_agent_exit_3` (CLI, tâche 11).
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « désinstallation ».

### Task 9 : accueil, astuces, « Nouveautés », « À propos »

**Files :** Create `crates/nyris-app/src/lifecycle/{onboarding.rs,tips.rs,whats_new.rs,about.rs}` ; Modify
`crates/nyris-app/src/sidebar/{view.rs,empty.rs}`, la fenêtre « À propos » de J4 (`menus.rs`) ; Test : `#[cfg(test)]`.

**Interfaces :**
- Produces :
  - `onboarding::Checklist` en bas de la barre de gauche au premier lancement (clé `onboarding.dismissed`, `onboarding.
    done[]`) : « Importer depuis Orca » (si un profil Orca est détecté ; ouvre l'assistant de J14f), « Ajouter un
    projet », « Agents détectés » (J6a), « Autoriser les notifications » (J6c), « Installer la commande `nyris` »
    (tâche 4), « Choisir le thème » (page Apparence), « Mode des mises à jour » (page Mises à jour) ; chaque élément
    faisable ou ignorable ; la liste disparaît quand tout est fait ou fermé ;
  - `tips::tip_for(context) -> Option<&'static str>` : une ligne en texte atténué dans les états vides et sous les champs
    (table fermée de 12 astuces, ex. « ⌘J saute à n'importe quel espace », raccourcis lus dans le registre de J1 pour
    rester justes) ; réglage `general.tips` ;
  - `whats_new` : après une mise à jour devenue saine (`UpdateState.previous` non vide et nouvelle version vue pour la
    première fois), ouvre une fois les notes (`notes_url` ou texte de la publication) dans un onglet non focalisé, avec
    en bas la ligne de l'étoile (J14g) à la première mise à jour seulement ; réglage `general.whats_new` (« Ne plus
    ouvrir ») ;
  - `about` : versions de l'app, du démon, du pty-host, de la CLI, du protocole ; canal, date, signature
    (`InstallInfo`) ; « build locale » (J14c) ; « Copier les informations » (passées par `scrub`) ; licence MIT, notices,
    lien du dépôt ; ligne de l'étoile.
- [ ] **Step 1 : tests rouges** : `checklist_first_launch_only` ; `checklist_orca_item_only_if_profile` ;
  `checklist_disappears_when_done` ; `tips_use_current_bindings` ; `tips_never_bubble` ; `whats_new_once_unfocused` ;
  `about_copy_is_scrubbed` ; `about_lists_all_versions`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « app : accueil, astuces, nouveautés,
  à propos ».

### Task 10 : page Réseau, page Général, « Ouvrir dans » réglable

**Files :** Create `crates/nyris-app/src/lifecycle/network_page.rs` ; Modify les blocs `Page::Network`,
`Page::General` (`register_block` de J14a), « Ouvrir dans » de J9a (`external_editor_list` et le menu) ; Test :
`#[cfg(test)]`.

**Interfaces :** page Réseau : mode du proxy (système, aucun, manuel, PAC ; PAC désactivé sous Linux avec la raison),
adresse et exceptions, « Identifiants… » (saisie au coffre, J14d), autorités (ajouter un fichier PEM, retirer), « Tester »
(`ProxyTest`) ; page Général : langue (emplacement pour J14i), « Installer la commande `nyris` » et son état
(`CliPathStatus`), « Démarrer Nyris à l'ouverture de session » (`ServiceSet`), profil d'activité, veille et capot,
réafficher « Pour commencer », astuces, « Nouveautés » ; « Ouvrir dans » : réglage `open_in.apps` (liste ordonnée
d'identifiants des apps détectées par J9a, plus des apps ajoutées par chemin), app par défaut du bouton ; liste des
apps détectables étendue à celles d'Orca (`external-editors`, créditée) : VS Code, Cursor, Zed, JetBrains, Xcode,
Sublime, Finder ou Explorateur, Terminal, iTerm, Ghostty, Warp (détection par identifiant de paquet, registre ou
`.desktop` ; Nyris ne lit aucun code de ces apps).
- [ ] **Step 1 : tests rouges** : `network_page_pac_disabled_on_linux` ; `network_credentials_go_to_vault` ;
  `general_page_service_toggle` ; `open_in_order_and_default` ; `open_in_add_by_path`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Réglages : Réseau, Général, Ouvrir
  dans ».

### Task 11 : CLI `nyris open`, `uninstall`, `cli install`, `service`

**Files :** Create `crates/nyris-cli/src/lifecycle.rs`, guides `crates/nyris-cli/guides/nyris-cli/{open,uninstall,
service}.md` ; Modify `crates/nyris-cli/src/main.rs` (la commande `open` de J8a gagne un argument positionnel) ; Test :
`crates/nyris-cli/tests/lifecycle.rs`.

**Interfaces :** `nyris open [<chemin|URL>] [--focus]` (sans argument : comportement de J8a ; fichier → AppCommand 23 ;
dossier ou URL `nyris://` → AppCommand 40 ; URL d'un autre schéma → code 2) ; `nyris uninstall [--plan] [--yes]` (`--plan`
libre ; sinon geste humain : 3 depuis un agent ; sans `--yes`, plan puis confirmation dans l'app) ; `nyris cli install`
(humain) ; `nyris service install|status|uninstall` (`status` libre).
- [ ] **Step 1 : tests rouges** : `cli_open_file_uses_open_file`, `cli_open_dir_uses_open_target`,
  `cli_open_other_scheme_exit_2`, `cli_uninstall_plan_json`, `uninstall_from_agent_exit_3`, `cli_service_status`.
- [ ] **Step 2–4 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli --test lifecycle --
  --test-threads=3` → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « CLI : open, uninstall, service ».

### Task 12 : bout en bout, notices, `features.md` (seule)

**Files :** `crates/nyris-daemon/tests/lifecycle_e2e.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`.

- [ ] **Step 1 :** bout en bout : second lancement simulé (deux processus de test) → arguments reçus par le premier ;
  `nyris open nyris://settings?page=network` → `open_settings` ; plan de désinstallation complet sur racines injectées ;
  `doctor` (J14g, si fusionné) gagne les contrôles `service` et `path_cli` d'ici.
- [ ] **Step 2 :** notices (fichiers d'Orca repris). `docs/features.md` : l. 795 `[x]` « visites remplacées par la liste
  et les astuces » ; l. 796, 797, 799, 805 (sauf WSL → J14j), 806, 807, 818, 819, 820, 825, 826 `[x]` ; l. 800 `[x]`
  « remplacé (J14 §11.3) » ; l. 801 `[x]` « sans objet » ; J4 « À propos » et J8 « PATH » annotés « fait (J14h) ».
- [ ] **Step 3 :** portes complètes ; porte Windows. **Step 4 :** commit « J14h : bout en bout et features.md ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Libellés de la liste, des astuces, des pages au catalogue | J14i |
| CLI dans WSL (`RegisterCli`) | J14j |
| Formes de liens de J11 et J13, étapes de désinstallation des hôtes distants | leur jalon ou J14k3 |
| Notarisation du lien `/usr/local/bin/nyris` (rien : il vise une CLI signée du paquet) | — |
| Page « Configuration gérée » du site | J14o (reprend `configuration-geree.md`) |

## Self-review

- **Couverture** : §5.14 `PATH` → 4, 10, 11 ; instance unique → 3 ; ouvrir depuis l'OS → 3 (R30) ; liens → 2, 3 ;
  « Ouvrir dans » → 10 (R16) ; désinstallation → 8, 11 ; accueil, astuces, nouveautés → 9 ; « À propos » → 9 ; proxy et
  autorités → 5, 10 ; Node, Bun → 12 (placements) ; politique → 7 ; profils d'activité, veille → 6 ; protocole → 1 ;
  R1 service → 4 ; §11.1 lignes J14h → 12.
- **Types** : `MachineState` variantes 1–6 (T1) seules réponses du domaine ; `DeepLink` (T2) consommé par T3 et la CLI ;
  `ServiceFiles` (T4) seul générateur des fichiers de service ; `ProxyMode` (T5) lu par `net` de J14a.
- **Écarts tranchés** : `LifecycleOp` gagne `ServiceStatus`, `ServiceSet`, `ProxyTest` (variantes internes, aucun numéro
  du bloc) ; `Response` 188 posée par le premier de J14h, J14j, J14k3 qui fusionne ; socket de secours de l'app
  `daemon/app.sock` pour l'instance unique quand le démon est injoignable (la spec le prévoit sans forme).
- **Proportion** : signatures, valeurs, assertions ; aucun corps.
