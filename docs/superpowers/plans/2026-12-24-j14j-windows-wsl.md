# J14j — Windows et WSL : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** voie de parité, après J14h, deux plans à la fois au plus : **(J14j ∥ J14k) → (J14l ∥ J14m) → (J14n ∥
J14o) → (J14p ∥ J14t) → …** (spec §7). J14j (12 tâches) part de `j3-projets` après la fusion de J14h et avance à côté de
J14k. Le second fusionné des deux garde les lignes des deux (liste de la table de J14a). Numéros, codes, portées et
**Global Constraints** de base : `2026-12-24-j14a-empaquetage-signature.md`.

**Goal :** Nyris est complet sous Windows, et une distribution WSL est un hôte comme un hôte SSH.
- **Windows** :
  - hooks d'agents ;
  - notifications toast et badge de la barre des tâches ;
  - service par tâche planifiée ;
  - hôte SSH Windows ;
  - terminal administrateur dans une fenêtre élevée séparée ;
  - ConPTY livré au choix.
- **WSL** :
  - distributions détectées, avec leur état dans le sélecteur et la barre de gauche ;
  - démon géré dans la distribution, rejoint par le pont `wsl.exe` ;
  - projets `\\wsl.localhost` et `/mnt/c` ;
  - CLI et hooks dans la distribution ;
  - agents, Codex et recherche dans la distribution.

**Architecture :**
- **Démon** :
  - `crates/nyris-daemon/src/wsl/{mod.rs,list.rs,transport.rs,paths.rs}` ;
  - `remote/transport.rs` : J11i gagne un transport `Wsl { distro }` à côté de `Ssh` ;
  - `windows/schtask.rs` (CLI) ; toasts, badge et lancement élevé vivent dans l'app.
- **Crate neuve** : `crates/nyris-elevate` (binaire `nyris-elevate.exe`, Windows seulement), emballé par le script NSIS de
  J14a T5.
- **pty-host** : chargement de `conpty\conpty.dll` (ConPTY livré).
- **App** : sélecteur d'hôte, état WSL dans la barre de gauche, commande « Nouveau terminal administrateur », réglage
  ConPTY.

**Tech Stack :** Rust 1.100.1, `windows` (WinRT `Windows.UI.Notifications`, `ITaskbarList3`, `ShellExecuteExW`,
`RtlGetVersion`, `LoadLibraryExW`), `windows-sys`, gpui 0.3 (fenêtre de `nyris-elevate`, selon le Step 0 de T6).
Outils du système : `wsl.exe`, `schtasks.exe`, OpenSSH pour Windows, PowerShell (`Expand-Archive`). **Aucun crate
tiers neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) :
- sections : §5.17 entière, §5.3 (lanceur et `PATH` Windows de J14a), §5.30 (hôtes `wsl`) ;
- §6 : `wsl_bridge` (CI Windows, faux `wsl.exe`) ;
- §7 J14j ; §8.1 l. 779, 780, 805 (WSL) ; §8.2 J6 l. 256, 270, hooks et notifications Windows ; J9 l. 513 ; J10 l. 478
  ; J11 l. 568, 579, 581–584, 598, service et hôte SSH Windows ; J12 l. 730 ;
- §9.

**Sources (MIT) :** Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca` :
- `src/main/wsl/` : détection, sortie UTF-16 de `wsl.exe -l -v` ;
- `src/renderer/src/components/wsl-move/` : migration `\\wsl.localhost` ;
- `src/renderer/src/components/wsl-drive-prompt/` : idées seulement ;
- `src/wsl-guest/`, `src/main/codex-cli/` : enveloppe de Codex sous WSL et Windows.
Microsoft Windows Terminal (MIT) pour `conpty.dll` et `OpenConsole.exe`, déjà livrés par J14a. Aucun code GPL n'est lu.

**Écart avec la spec §7 :**
- **Migration `0023`.** La réserve de J14a est prise. `remote_hosts.kind` a un `CHECK (kind IN
  ('paired','ssh','environment'))` (J11a1, `0016_link.sql`) : une ligne `wsl` exige de reconstruire la table. Ce n'est
  donc pas « des lignes seulement » comme le dit §5.30.
- **WSL en CI.** Les machines Windows de GitHub n'ont pas WSL 2 (pas de virtualisation imbriquée). Les tests passent
  par un faux `wsl.exe` (§6 `wsl_bridge`). L'essai réel est une **action du propriétaire**, notée dans
  `docs/ux-pass.md`.
- **`nyris-elevate.exe`.** Ou bien il reprend la vue de terminal de l'app, ou bien il ouvre une console du système.
  Le choix se fait au Step 0 de T6, voir la tâche.

## Numéros (bloc de J14j dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 686 `wsl_list` (READ), 687 `wsl_start` (CONTROL), 688 `wsl_install_server` (HUMAN_GESTURE), 689 `wsl_connect` (CONTROL), 691 `wsl_project_move` (CONTROL) | 690, 692…693 |
| `Response` | 327 `wsl_list`, 328 `wsl_server_status` | 329…330 |
| `Event` | 131 `wsl_changed` | 132 |
| `AppCommand` | aucun | — |
| Champs ajoutés (J0–J13) | aucun | 490…499 |
| Migration | `0023_wsl_hosts.sql` | — |

Capacité : `wsl.v1` (`CAP_WSL`). Codes (sortie 1) : `wsl_unavailable`, `wsl_distro_unknown`, `wsl_version_1`,
`wsl_stopped`, `toast_unavailable`. Ils s'ajoutent à la liste de J14a (amendement porté par ce
commit de plan).

## Global Constraints

Toutes celles de J14a, et en plus :
- **Un nom de distribution n'est jamais une option.** Le nom passé à `wsl.exe -d <nom>` doit figurer dans la liste lue
  par `wsl.exe -l -v`. Un nom qui commence par `-` est refusé. Les commandes passent par `--exec` (sans le shell de la
  distribution) avec des chemins absolus, et `$HOME` est lu une fois par `--exec printenv HOME`. Aucune donnée
  variable dans la commande, comme la règle 0 de J11i.
- **La fenêtre administrateur n'est jamais pilotée.**
  - Aucun tube, aucun agent, aucun relais vers le téléphone ni le client web.
  - Elle est lancée seulement par un geste humain dans l'app. Jamais par la CLI d'un agent, qui sort avec 3 ; jamais
    par le lien.
  - Bandeau rouge « Administrateur ».
  - La page et la fenêtre disent que **le mode administrateur n'est pas une frontière de sécurité** contre un code qui
    tourne déjà sous l'utilisateur. Au chemin B, elles ajoutent que le lanceur n'est pas signé.
- **Hooks sous Windows** : les entrées gardent la marque de J6b. Le chemin de `nyris.exe` est cité pour `cmd`. Jamais
  une entrée non marquée ni une entrée d'Orca.
- **Service** : une tâche planifiée « à l'ouverture de session » de l'utilisateur, jamais un service système.
- **Tests dans un `HOME` temporaire** pour les configurations d'agents. Aucun implémenteur ne lit
  `~/Library/Application Support/orca`, `~/.claude`, `~/.codex`, `~/.ssh`, un trousseau ou un identifiant.
- **Chaînes au catalogue** (J14g, lint bloquant), en français et en anglais ; accent unique `#e0a458`, direction
  « Atelier ».
- **Fin de plan** : grille UX et accessibilité de J14h sur les écrans neufs, puis une RC.

## Review Focus

1. **Un nom de distribution qui devient une option ou une commande.** Distribution nommée `--exec`, `-u root`, `x; rm
   -rf ~` ou absente de `-l -v` : refusée avant tout `wsl.exe`. → T8 (`wsl_name_from_list_only`), T9
   (`wsl_argv_fixed_tokens`).
2. **Une fenêtre élevée pilotable.** Le lancement vient de l'app seule, au clic : aucune requête du démon, donc aucun
   chemin par la CLI ni par le lien. Aucun handle ni tube partagé ; `ShellExecuteExW` avec `runas` et des arguments
   validés (shell parmi une liste, dossier existant). → T6 (`elevate_no_daemon_request`, `elevate_args_validated`,
   `elevate_no_inherited_handles`).
3. **Une installation WSL non vérifiée.** L'archive Linux est vérifiée contre le manifeste avant extraction. La bascule
   `current` ne se fait qu'après vérification, comme J11i. → T9 (`wsl_install_verified`).
4. **Une reconstruction de `remote_hosts` qui perd des lignes.** Les colonnes de J11 et de J14i (`key_hw`, `key_ref`)
   et les lignes existantes survivent. Les clés étrangères sont vérifiées après. → T1 (`migration_0023_keeps_rows`).
5. **Une notification qui ouvre n'importe quoi.** L'argument d'activation d'un toast est un lien `nyris://open?…`,
   routé par J14f, qui ne fait que naviguer. → T3 (`toast_activation_is_deep_link`).

---

### Task 1 : contrat `wsl.v1`, migration `0023_wsl_hosts.sql`

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14j T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14j' crates/nyris-cli/tests/app_only.txt` vaut 0.

**Files :** Create `proto/nyris/v1/wsl.proto`, `crates/nyris-daemon/migrations/0023_wsl_hosts.sql`,
`crates/nyris-daemon/src/wsl/mod.rs` ; Modify `proto/nyris/v1/daemon.proto`, `crates/nyris-daemon/src/{server.rs,
db.rs}`, `crates/nyris-cli/src/output.rs` ; Test : tests de `nyris-protocol`, `#[cfg(test)]` de `db.rs`.

**Interfaces :**
- Consumes : la table de J14a ; `remote_hosts` (J11a1, colonnes de J14i) ; `(nyris.scope)`.
- Produces :
  - `wsl.proto` (section `// J14j`) :
    - `WslDistro { string name = 1; string state = 2; uint32 version = 3; bool default = 4; string host_id = 5; string
      server_version = 6; }` ;
    - `WslList {}` → `WslListResult { bool available = 1; repeated WslDistro distros = 2; string reason = 3; }` ;
    - `WslStart { string name = 1; }`, `WslConnect { string name = 1; }` ;
    - `WslInstallServer { string name = 1; }` → `OperationStarted` (J5a), puis `WslServerStatus { string name = 1;
      string version = 2; bool running = 3; string error = 4; }` ;
    - `WslProjectMove { string project_id = 1; string distro = 2; }` → réponse de `ProjectAdd` (J3) ;
    - `WslChanged { repeated WslDistro distros = 1; }` ;
  - `0023_wsl_hosts.sql` : reconstruction de `remote_hosts` (`PRAGMA foreign_keys=OFF` ; `CREATE TABLE remote_hosts_new`
    avec **toutes** les colonnes relevées au Step 0 et `CHECK (kind IN ('paired','ssh','environment','wsl'))` ;
    `INSERT … SELECT` ; `DROP` ; `ALTER TABLE … RENAME` ; index recréés ; `PRAGMA foreign_key_check` vide) ; colonne
    `wsl_distro TEXT` ;
  - `server.rs` : `CAP_WSL = "wsl.v1"` (annoncée sous Windows seulement) ; 686…691 → `capability_missing` jusqu'à leur
    tâche ;
  - `output.rs` : les six codes → 1.
- [ ] **Step 0 :** numéros libres ; schéma réel de `remote_hosts` après `0022` (`PRAGMA table_info`) et ses index ;
  tables qui la référencent (`PRAGMA foreign_key_list` sur chaque table). **Le lanceur de migrations de `db.rs`
  enveloppe-t-il chaque migration dans une transaction ?** SQLite ignore `PRAGMA foreign_keys=OFF` dans une
  transaction, et `DROP TABLE remote_hosts` avec les clés étrangères actives fait un `DELETE` implicite qui cascade
  dans les tables filles. Si oui, `0023` passe par un point d'accroche du lanceur (`foreign_keys=OFF` posé avant la
  transaction, remis après, `foreign_key_check` vide exigé), ajouté dans cette tâche.
- [ ] **Step 1 : tests rouges** : `sensitive_requests_classified` ; `every_request_has_explicit_scope` ;
  `migration_0023_keeps_rows` (base semée de lignes `paired`, `ssh`, `environment` avec `key_ref`, **et de lignes dans
  chaque table qui référence `remote_hosts`** → toutes là après la migration, `wsl` admis, `kind = 'x'` refusé,
  `foreign_key_check` vide).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -- --test-threads=3 scope
  migration_0023` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon
  (`nice -n 10 cargo clippy -j 3 -p nyris-daemon --target x86_64-pc-windows-msvc --all-targets -- -D warnings`).
- [ ] **Step 5 :** commit « wsl : contrat wsl.v1, hôtes de genre wsl ».

### Task 2 : hooks sous Windows

**Files :** Modify les modules de J6b (`agents/integrations/` ou équivalent relevé au Step 0), `crates/nyris-cli/src/`
(`nyris hook` sous Windows), `.github/workflows/ci.yml` (tests de J6b sur Windows) ; Test : tests de J6b, sur Windows.

**Interfaces :**
- Consumes : `apply_hooks`, `hook_command`, `is_ours`, `chain_statusline` (J6b) ; `NYRIS_CLI` (J8a) ; `bin\nyris.exe`
  (J14a T5).
- Produces :
  - `hook_command(agent)` sous Windows : `"<chemin de nyris.exe>" hook <agent>` cité pour `cmd` (guillemets doubles,
    `^` jamais nécessaire puisque le chemin vient de l'installateur) ; si le `PATH` du shell de l'agent n'est pas à
    jour, le chemin absolu suffit ; `NYRIS_CLI` reste posé dans les terminaux ;
  - forme des hooks de Claude et de Codex sous Windows (commande, `timeout`), la ligne d'état chaînée en PowerShell ou
    `cmd` selon ce que Claude lance (relevé au Step 0) ;
  - le refus `UNSUPPORTED` (« Hooks sous Windows : J14 ») disparaît ;
  - `is_ours` reconnaît la marque dans la forme Windows.
- [ ] **Step 0 :** comment Claude Code et Codex lancent un hook sous Windows (shell, citation), d'après leur
  documentation publique ; fichiers de J6b qui portent le refus.
- [ ] **Step 1 : tests rouges** : `hook_command_windows_quoted` (chemin avec espaces) ; `apply_hooks_windows_marked`
  (`HOME` temporaire : entrée de Nyris posée et retirée ; entrée d'Orca et de l'utilisateur intactes) ;
  `integration_supported_on_windows` ; tests de J6b passés sous Windows en CI.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -- --test-threads=3 hook_command
  apply_hooks integration_supported` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS (et CI Windows) ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « windows : hooks d'agents ».

### Task 3 : notifications toast et badge de la barre des tâches

**Files :** Create `crates/nyris-app/src/windows/{toast.rs,taskbar.rs}` ; Modify `crates/nyris-app/src/notify.rs`
(J6c), `crates/nyris-app/Cargo.toml` (features `windows` : `UI_Notifications`, `Data_Xml_Dom`,
`Win32_UI_Shell`) ; Test : `#[cfg(test)]` (XML pur sur toutes les plateformes), CI Windows.

**Interfaces :**
- Consumes : `notify.rs` (J6c : `NotifyKind`, titre, corps, espace) ; AppUserModelID posé par l'installateur (J14a T5)
  ; liens `nyris://open` (J14f T5) ; nombre d'agents qui attendent (J6c).
- Produces :
  - `toast.rs` :
    - `pub fn toast_xml(title: &str, body: &str, link: &str) -> String` (pur : `<toast activationType="protocol"
      launch="nyris://open?…">`, textes échappés XML) ;
    - `pub fn show(…)` par `ToastNotificationManager::CreateToastNotifierWithId(AUMID)` ; échec → `toast_unavailable`
      journalisé, et la notification interne de J6c reste ;
  - le clic passe par le schéma `nyris://` (J14f) : aucun serveur COM d'activation à écrire ;
  - `taskbar.rs` : `ITaskbarList3::SetOverlayIcon` avec une icône de chiffre (1 à 9, puis « 9+ ») dessinée en mémoire,
    effacée à zéro ; texte d'accessibilité « 3 agents vous attendent ».
- [ ] **Step 0 :** J14a T5 pose-t-il l'AUMID sur un raccourci du menu Démarrer ? C'est exigé pour les toasts d'une app
  non empaquetée. Sinon, l'ajouter au script NSIS dans cette tâche (amendement de J14a T5).
- [ ] **Step 1 : tests rouges** : `toast_xml_escaped` ; `toast_activation_is_deep_link` (le lien produit passe
  `deep_link::parse` en `Open`) ; `taskbar_badge_text` ; CI Windows : `toast_show_smoke` (pas d'erreur COM).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 toast_ taskbar_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « windows : notifications toast et badge de la barre des tâches ».

### Task 4 : service par tâche planifiée

**Files :** Create `crates/nyris-cli/src/windows/schtask.rs` ; Modify `crates/nyris-cli/src/service.rs` (J11b) ;
Test : `#[cfg(test)]` (XML pur), `assert_cmd` sur Windows.

**Interfaces :**
- Consumes : `nyris serve service install|status|uninstall` (J11b ; sous Windows il répondait « Le service sous Windows
  vient avec J14 », sortie 2) ; tâche planifiée de J0, si elle existe (relevé au Step 0).
- Produces :
  - `schtask.rs` : `pub fn task_xml(exe: &Path, home: &Path, user_sid: &str) -> String` (pur : déclencheur
    `LogonTrigger` de l'utilisateur, `RunLevel` `LeastPrivilege`, action `<exe> serve --share`, `NYRIS_HOME` en argument
    s'il n'est pas le défaut, redémarrage en cas d'échec : 3 fois, 1 min) ;
  - `install` : `schtasks /Create /TN "Nyris\Démon" /XML <fichier temporaire> /F` (pas de ligne de commande à citer) ;
    `status` : `schtasks /Query /TN … /XML` analysé ; `uninstall` : `/Delete /F` ;
  - jamais de service Windows système.
- [ ] **Step 0 :** `grep -rn "schtasks\|ITaskService" crates/` (tâche de J0) ; la réutiliser si elle existe.
- [ ] **Step 1 : tests rouges** : `task_xml_shape` (golden) ; `service_windows_install_status_uninstall` (CI Windows).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-cli -- --test-threads=3 task_xml service_windows` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « windows : service par tâche planifiée à l'ouverture de session ».

### Task 5 : hôte SSH Windows

**Files :** Modify `crates/nyris-daemon/src/remote/` (J11i : installation, pont, bascule `current`) ; Test :
`#[cfg(test)]` (commandes pures), test avec un faux `ssh`.

**Interfaces :**
- Consumes : `install(op, target, version, source)` (J11i T5) ; pont `nyris bridge --stdin-delegation` (J11i T6) ;
  manifeste et sommes (J14a, J14b) ; détection de l'OS distant.
- Produces :
  - détection : `ssh <cible> -- cmd /c ver` réussit → Windows, sinon `uname -s` (règle 0 de J11i : jetons fixes) ;
  - pose : archive `.zip` Windows de la même publication, envoyée par stdin à `powershell -NoProfile -NonInteractive
    -Command -` qui lit un script **fixe** (écrit dans le dépôt, `packaging/remote/install-windows.ps1`) : écrire dans
    `%LOCALAPPDATA%\Nyris\server\<version>\` par `Expand-Archive`, vérifier la somme SHA-256 donnée sur la première
    ligne de stdin, puis écrire `current.txt` ;
  - pont : `powershell -NoProfile -NonInteractive -File %LOCALAPPDATA%\Nyris\server\bridge.ps1` (script fixe qui lit
    `current.txt` et lance `nyris.exe bridge --stdin-delegation`) ;
  - le reste de J11i (cycle de vie, oubli) suit le même transport.
- [ ] **Step 0 :** forme de la commande du pont de J11i et de sa bascule `current` ; présence d'OpenSSH et de
  PowerShell 5.1 sur Windows 10 et 11.
- [ ] **Step 1 : tests rouges** : `remote_os_detect` (faux `ssh` : `ver` répond → Windows) ;
  `windows_install_script_fixed` (aucune donnée variable dans l'argv distant) ; `windows_install_sum_checked` (somme
  fausse → rien posé, `current.txt` inchangé) ; `windows_bridge_command`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 remote_os
  windows_install windows_bridge` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « hôtes SSH : démon géré sous Windows ».

### Task 6 : fenêtre administrateur séparée (`nyris-elevate.exe`)

**Files :** Create `crates/nyris-elevate/{Cargo.toml,src/main.rs}`, `crates/nyris-app/src/windows/elevate.rs` ;
Modify `Cargo.toml` racine (`members`), `crates/nyris-app/src/{commands.rs,menus.rs,palette/}`,
`packaging/windows/` (NSIS de J14a T5 : `nyris-elevate.exe` emballé) ; Test : `#[cfg(test)]` de `elevate.rs`, CI
Windows.

**Interfaces :**
- Consumes : ConPTY (pty-host, J2c2) et la vue de terminal de l'app (J2b) ; identité de signature (J14a : chemin A ou
  B).
- Produces :
  - `elevate.rs` (**app**, au clic de l'utilisateur ; spec : la fenêtre n'est jamais pilotée par le démon) :
    `pub fn validate(shell: &str, cwd: &Path) -> Result<(), String>` (pur : `shell` parmi `pwsh`, `powershell`, `cmd`,
    ou un shell de la liste de J14c ; `cwd` dossier existant) ; `ShellExecuteExW` (`lpVerb = "runas"`, `hwnd` = la
    fenêtre de l'app, pour que l'invite UAC vienne au premier plan, `nyris-elevate.exe --shell <s> --cwd <d>`,
    `SEE_MASK_NOASYNC`, aucun handle hérité) ; l'app n'attend rien et ne garde aucun handle ; refus de l'UAC → message
    « Lancement annulé » ; le numéro 690 reste en réserve ;
  - `nyris-elevate.exe` : sa propre fenêtre ; un ConPTY local au processus ; le shell choisi ; bandeau rouge
    « Administrateur — ce mode n'est pas une frontière de sécurité contre un programme déjà lancé sous votre compte »
    (et « Lanceur non signé » au chemin B) ; aucune connexion au démon ;
  - app : « Nouveau terminal administrateur » (menu, palette ; Windows seulement).
- [ ] **Step 0 : choix de la forme**, à trancher et dire au rapport :
  - **(a)** la vue de terminal de J2b peut-elle être bâtie hors de `nyris-app` ? Par exemple une cible `[lib]` de
    `nyris-app`, ou un module partagé de `nyris-term` et `nyris-ui`. Si oui, `nyris-elevate` est une petite app gpui
    avec cette vue ;
  - **(b)** sinon, `nyris-elevate` crée une console du système (`CREATE_NEW_CONSOLE`). Le titre « Administrateur — Nyris
    » et le bandeau en tête sont écrits par le shell, et le rapport le signale au coordinateur ;
  - « Windows Terminal refuse de mêler onglets élevés et non élevés » (*à vérifier*, spec) : vérifier dans sa
    documentation et le citer en en-tête.
- [ ] **Step 1 : tests rouges** : `elevate_no_daemon_request` (aucune variante de `Request` ne lance `nyris-elevate`)
  ; `elevate_args_validated` (shell inconnu, `cwd` absent → refus) ; `elevate_no_inherited_handles` (CI Windows :
  `bInheritHandles` faux, aucun tube nommé ouvert vers le démon dans le processus élevé).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-elevate -- --test-threads=3 elevate_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows de `nyris-app` et de `nyris-elevate`.
- [ ] **Step 5 :** commit « windows : terminal administrateur dans une fenêtre élevée séparée ».

### Task 7 : ConPTY livré

**Files :** Modify `crates/nyris-pty-host/src/` (création du pseudo-terminal sous Windows, J2c2), la page Terminal
(J14c), `registry.rs` ; Test : `#[cfg(test)]` (choix pur), CI Windows.

**Interfaces :**
- Consumes : `conpty\conpty.dll` et `OpenConsole.exe` livrés par J14a T5 ; `nyris daemon restart --pty-host` (J14b T9).
- Produces :
  - réglage `terminal.conpty` : `system` (défaut) | `bundled` ; `pub fn default_conpty(build: u32) -> ConptyChoice`
    (pur : build < 19045, soit Windows 10 avant 22H2 → `bundled` proposé d'office) ; `RtlGetVersion` pour le build ;
  - `bundled` : `LoadLibraryExW(<dossier de l'app>\conpty\conpty.dll, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR)` et ses
    `CreatePseudoConsole`, `ResizePseudoConsole`, `ClosePseudoConsole` à la place de ceux de `kernel32` ; DLL absente
    → retour au système avec un avertissement ;
  - le changement s'applique au redémarrage du pty-host, et la page le propose.
- [ ] **Step 0 :** point de création du ConPTY dans le pty-host ; chemin d'installation des fichiers de J14a T5.
- [ ] **Step 1 : tests rouges** : `default_conpty_by_build` ; `bundled_conpty_loads` (CI Windows) ;
  `bundled_missing_falls_back`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-pty-host -- --test-threads=3 conpty` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du pty-host.
- [ ] **Step 5 :** commit « windows : ConPTY livré au choix ».

### Task 8 : détection WSL, sélecteur, état

**Files :** Create `crates/nyris-daemon/src/wsl/list.rs` ; Modify `crates/nyris-daemon/src/wsl/mod.rs`, le sélecteur
d'hôte (J11, l. 568) et la barre de gauche de l'app (J3b, J11f) ; Test : `#[cfg(test)]` de `list.rs`, faux `wsl.exe`.

**Interfaces :**
- Consumes : `remote_hosts` (`kind = 'wsl'`) ; sélecteur d'hôte et état des hôtes dans la barre (J11f).
- Produces :
  - `list.rs` : `pub fn parse_list(utf16: &[u8]) -> Vec<WslDistro>` (pur : UTF-16LE avec BOM ou non, colonnes `NAME
    STATE VERSION`, `*` = défaut, états localisés reconnus par position de colonne) ; `pub fn valid_name(name: &str,
    listed: &[WslDistro]) -> bool` ;
  - `WslList` (cache de 10 s ; `wsl.exe` absent → `available = false`, « WSL n'est pas installé ») ; `WslStart`
    (`wsl.exe -d <nom> --exec /bin/true`) ; version 1 → `wsl_version_1` (« Passez la distribution en WSL 2 : wsl
    --set-version <nom> 2 ») ;
  - `WslChanged` émis quand l'état change (relu toutes les 30 s quand l'app est au premier plan) ;
  - app : distributions dans le sélecteur d'hôte ; barre de gauche : « WSL arrêté » et « Démarrer ».
- [ ] **Step 0 :** forme exacte de `wsl.exe -l -v` (documentation de Microsoft et `src/main/wsl/` d'Orca) ; options
  `--exec` et `-d` à la version de WSL courante.
- [ ] **Step 1 : tests rouges** : `parse_list_cases` (BOM, sans BOM, défaut, arrêtée, version 1, nom avec espace) ;
  `wsl_name_from_list_only` ; `wsl_missing_unavailable` ; app : `host_picker_lists_wsl`, `sidebar_wsl_stopped_state`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3
  parse_list wsl_name wsl_missing host_picker sidebar_wsl` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « wsl : distributions détectées, sélecteur et état ».

### Task 9 : démon géré et pont `wsl.exe`

**Files :** Create `crates/nyris-daemon/src/wsl/transport.rs`, `crates/nyris-fake-wsl/{Cargo.toml,src/main.rs}` (faux
`wsl.exe` de test) ; Modify `crates/nyris-daemon/src/remote/` (J11i : transport), `Cargo.toml` racine ; Test :
`tests/wsl.rs` (CI Windows et Linux, faux `wsl.exe`).

**Interfaces :**
- Consumes : `install`, pont, bascule `current`, délégation (J11i) ; archive Linux de la publication (paquets de
  l'installateur Windows, J14a T5, ou téléchargement vérifié de J11i) ; `Tunnels` (J11a2).
- Produces :
  - `enum Transport { Ssh(SshTarget), Wsl { distro: String, home: PathBuf } }` ; toutes les commandes de J11i passent
    par `Transport::command(fixed_args) -> Command` ;
  - Wsl : `wsl.exe -d <nom> --exec <chemin absolu> <jetons fixes>` ; `home` lu une fois par `--exec printenv HOME`,
    absolu exigé ;
  - « Envoyer depuis cette machine » (`WslInstallServer`) : archive vérifiée par le manifeste **avant** l'envoi, puis
    `--exec tar -xzf - -C <home>/.nyris/server/<version>` par stdin, puis bascule `current` ;
  - pont : `wsl.exe -d <nom> --exec <home>/.nyris/server/current/nyris bridge --stdin-delegation` ; `WslConnect` ouvre
    l'hôte ;
  - hôtes WSL relayés vers le téléphone (l. 579) : ce sont des hôtes du démon Windows, listés et ouverts par le lien
    comme les autres (test).
- [ ] **Step 0 :** l'installateur Windows de J14a porte-t-il l'archive Linux ? Sinon, téléchargement vérifié de J11i
  (dit au rapport) ; `wsl.exe --exec` sans shell : aucun `~` développé (vérifié dans la documentation).
- [ ] **Step 1 : tests rouges** : `wsl_argv_fixed_tokens` ; `wsl_home_absolute_required` ; `wsl_install_verified`
  (somme fausse → rien d'extrait, `current` inchangé) ; `wsl_bridge` (§6 : faux `wsl.exe` qui lance le pont, session
  ouverte) ; `wsl_host_relayed_over_link`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon -p nyris-fake-wsl` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 wsl_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « wsl : démon géré, pont wsl.exe ».

### Task 10 : projets `\\wsl.localhost`, `/mnt/c`, aides invitées et CLI

**Files :** Create `crates/nyris-daemon/src/wsl/paths.rs` ; Modify `crates/nyris-daemon/src/projects/` (`ProjectAdd`,
import d'Orca de J14d), l'app (proposition « Ouvrir dans WSL »), `crates/nyris-daemon/src/remote/` (aides posées à
l'installation) ; Test : `#[cfg(test)]` de `paths.rs`, `tests/wsl.rs`.

**Interfaces :**
- Consumes : `ProjectAdd` (J3) ; import d'Orca par domaine (J14d) ; terminaux de l'hôte WSL ; `OpenTarget` (J14f).
- Produces :
  - `paths.rs` : `pub fn parse_unc(p: &str) -> Option<(String /*distro*/, String /*chemin linux*/)>`
    (`\\wsl.localhost\<d>\…` et `\\wsl$\<d>\…`) ; `pub fn mnt_to_windows(p: &str) -> Option<String>` (`/mnt/c/x` →
    `C:\x`) ;
  - `ProjectAdd` d'un chemin UNC WSL → proposition « Ouvrir dans WSL » (`WslProjectMove` : même dépôt sur l'hôte WSL) ;
    l'import d'Orca propose la même chose pour ses projets WSL (amendement de J14d) ;
  - terminal de l'hôte WSL qui ouvre `/mnt/c/…` (`nyris open`) → proposé comme projet Windows (hôte local) ;
  - aides invitées : à l'installation, `~/.local/bin/nyris` → `~/.nyris/server/current/nyris` (lien) ; `NYRIS_CLI` posé
    dans les terminaux de la distribution ; les hooks des agents de la distribution parlent au démon de la distribution
    ; la CLI s'enregistre (l. 805, « WSL CLI registration »).
- [ ] **Step 0 :** point d'entrée de l'import d'Orca de J14d pour les projets ; forme des terminaux de l'hôte distant.
- [ ] **Step 1 : tests rouges** : `parse_unc_cases` ; `mnt_to_windows_cases` ; `unc_project_proposes_wsl` ;
  `guest_cli_link_installed` ; `guest_hooks_target_guest_daemon`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 parse_unc
  mnt_to unc_project guest_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « wsl : projets UNC et /mnt/c, CLI et hooks dans la distribution ».

### Task 11 : agents sous WSL (détection, Codex, `prepare-codex`, recherche)

**Files :** Modify les modules d'agents de J6a, l'enveloppe de Codex (J6 l. 270), `agent hooks prepare-codex` (J10),
la recherche de J9c (routage par hôte) ; Test : `tests/wsl.rs`.

**Interfaces :**
- Consumes : détection de J6a ; verrou de `CODEX_HOME` (J6d) ; `prepare-codex` (J10) ; `TextSearch` (J9c).
- Produces :
  - la détection de J6a tourne dans le démon de la distribution ; l'app la montre sous l'hôte WSL ;
  - Codex : sous WSL, `CODEX_HOME` de la distribution et verrou de J6d ; CLI Codex « Windows seule » lancée par le
    démon Windows (enveloppe de J6 l. 270) ;
  - `agent hooks prepare-codex` sur un hôte WSL passe par le démon de la distribution ;
  - recherche de texte d'un projet WSL : faite par le démon de la distribution (rien à router, J9 l. 513).
- [ ] **Step 0 :** points d'appel de la détection, de `prepare-codex` et de la recherche selon l'hôte.
- [ ] **Step 1 : tests rouges** : `wsl_agents_detected_in_guest` ; `codex_home_per_guest` ; `prepare_codex_on_wsl` ;
  `search_runs_in_guest`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 wsl_agents codex_home
  prepare_codex_on search_runs` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « wsl : agents, Codex, prepare-codex et recherche dans la distribution ».

### Task 12 : bout en bout, `features.md`, grille, RC

**Files :** Modify `crates/nyris-daemon/tests/wsl.rs`, `docs/features.md`, `docs/ux-pass.md`, `THIRD_PARTY_NOTICES.md`
(crédits d'Orca : WSL, enveloppe de Codex) ; Test : la suite complète.

**Interfaces :**
- Consumes : tout le plan.
- Produces : tests de bout en bout ; lignes cochées ; lignes de grille ; RC.
- [ ] **Step 1 : tests** : `wsl_e2e` (faux `wsl.exe` : liste → installation → pont → terminal → projet UNC déplacé) ;
  `windows_e2e` (CI Windows : hooks posés, tâche planifiée, toast, ConPTY livré) ; `capability_gates_wsl` (sans
  `wsl.v1` : pas de distribution, CLI refusée avec la phrase de J8a).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (une fois) ; clippy
  du workspace ; clippy Windows du démon.
- [ ] **Step 3 :** grille de J14h sur les écrans neufs (sélecteur, état WSL, terminal administrateur, réglage ConPTY)
  dans `docs/ux-pass.md` ; essai réel de WSL et de la fenêtre élevée : « non vérifié, à faire par le propriétaire ».
- [ ] **Step 4 :** `docs/features.md` (tableau ci-dessous) ; commit « windows et wsl : bout en bout, features.md » ;
  RC par le flux de J14a (étiquette après le feu vert du coordinateur).

## `docs/features.md` : lignes de J14j

| Ligne | Contenu | Tâche | Après J14j |
|---|---|---|---|
| 256 | Détection des agents (local, WSL, distant) | T11 | `[x]` si J6a a coché le reste ; sinon note « WSL : J14j » |
| 270 | Enveloppe de Codex (WSL, CLI Windows seule, verrou) | T11 | `[x]` |
| 478 | `agent hooks … prepare-codex` | T11 | note « sous WSL : J14j » (le reste à J8 et J10) |
| 513 | Recherche avec routage WSL | T11 | `[x]` (« ripgrep non livré, recherche du démon de la distribution ») |
| 568 | Modèle d'hôte (local, SSH, WSL…) | T8 | note « WSL : J14j » ; `[x]` si les autres parts sont cochées |
| 579 | Hôtes WSL relayés | T9 | `[x]` |
| 581 | Hôtes WSL | T8, T9 | `[x]` |
| 582 | Déplacer les projets `\\wsl.localhost` | T10 | `[x]` |
| 583 | Aides invitées WSL | T10 | `[x]` |
| 584 | Dossiers Windows ouverts depuis WSL | T10 | `[x]` |
| 598 | État des hôtes dans la barre (WSL arrêté) | T8 | `[x]` |
| 779 | Mode administrateur Windows | T6 | `[x]` (« fenêtre séparée ; pas une frontière de sécurité ») |
| 780 | ConPTY de repli livré | T7 | `[x]` (fichiers par J14a) |
| 805 | `nyris` dans le `PATH` | T10 | `[x]` (macOS et Linux par J14f, Windows par J14a, WSL ici) |

Reports annotés (spec §8.2) : J6b « Hooks sous Windows » et J6c notifications Windows → « J14j T2, T3 » ; J11 service
sous Windows et hôte SSH Windows → « J14j T4, T5 » ; J12 l. 730 notifications Windows → « J14j T3 ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Agents ajoutés par J14k sous WSL (même chemin que T11) | J14k |
| AUMID sur le raccourci du menu Démarrer, seulement si le Step 0 de T3 le trouve absent (ajouté au script NSIS par T3) | J14a T5 |
| Forme de `nyris-elevate` (b) si la vue de terminal n'a pas pu être partagée | coordinateur |
| Essai réel de WSL 2 et de la fenêtre élevée | action du propriétaire |

## Self-review

- **Couverture de la spec** : §5.17 point par point. Windows : hooks (T2), notifications et badge (T3), lanceur de la
  CLI (J14a, `NYRIS_CLI` T2), service (T4), hôte SSH (T5), mode administrateur (T6), ConPTY (T7). WSL : détection et
  état (T8), démon et pont (T9), relais au téléphone (T9), projets UNC, `/mnt/c`, aides invitées et CLI (T10), agents,
  Codex, `prepare-codex` et recherche (T11).
- **Numéros** : dans le bloc de J14j ; `0023` pris.
- **Pas de place-holder** : chaque inconnue (AUMID, forme de `nyris-elevate`, `--exec`, archive Linux) est au Step 0
  avec son repli.
- **Cohérence des noms** : `Transport`, `parse_list`, `valid_name`, `parse_unc`, `toast_xml`, `task_xml` gardent le
  même nom d'une tâche à l'autre.
