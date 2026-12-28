# J14p — Machines, profils, administration, réseau : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** voie de parité, deux plans à la fois au plus : **(J14j ∥ J14k) → (J14l ∥ J14m) → (J14n ∥ J14o) →
(J14p ∥ J14t) → …** (spec §7). J14p (12 tâches) **exige J14i** (coffre par profil, identifiants du proxy) et avance à
côté de **J14t** (écrit par un autre rédacteur). Le second fusionné des deux garde les lignes des deux. Numéros, codes,
portées et **Global Constraints** de base : `2026-12-24-j14a-empaquetage-signature.md`.

**Goal :**
- **Profils** :
  - un profil est un `NYRIS_HOME` nommé, avec son démon, son instance unique et son trousseau ;
  - un profil peut être servi ;
  - son état s'exporte, s'importe et revient à un instantané.
- **Politique gérée** :
  - une politique de la machine (macOS, Windows, Linux) verrouille des réglages ;
  - elle impose ou interdit des catalogues de plugins.
- **Réseau** :
  - proxy manuel, du système ou PAC, évalué par le système ;
  - identifiants du proxy au coffre ;
  - autorité de certification ajoutée.
- **MCP** :
  - `nyris mcp exec|env|connect` lance un serveur MCP avec ses secrets sans que l'agent les voie ;
  - `nyris mcp serve` fait de Nyris un serveur MCP pour Claude Code ou Codex.
- **Fils** : « Continuer sur <machine> » reprend un fil d'agent sur une autre machine.

**Architecture :**
- **Runtime** :
  - `crates/nyris-runtime/src/profiles.rs` : chemins par profil, nom validé ;
  - `policy/{mod.rs,macos.rs,windows.rs,linux.rs}` : lecture de la politique, commune au démon, à la CLI et à l'app.
- **Démon** :
  - `profiles/state.rs` : export, import, instantanés ;
  - `net/proxy/{mod.rs,system.rs,pac.rs,ca.rs}` : branché sur `net/curl.rs` et `net::fetch` de J12h ;
  - `mcp/relay.rs` : exec et connect ;
  - `threads/continue_on.rs`.
- **CLI** : `nyris profile …`, `nyris mcp exec|env|connect|serve`, `nyris serve --profile`.
- **App** :
  - `--profile` et le menu « Changer de profil » (AppCommand 40) ;
  - réglages verrouillés grisés ;
  - page Réseau.

**Tech Stack :** Rust 1.100.1, `rusqlite` (`VACUUM INTO`), `zip` (J14c, déjà au lock à ce stade), `core-foundation` et
`system-configuration` (déjà au lock), `windows` (`Win32_Networking_WinHttp`, `Win32_System_Registry`), `winreg` (déjà
au lock, si plus simple), `serde_json`. Commande externe sous Linux : `proxy` (libproxy-tools), lancée comme processus.
**Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) :
- sections : §5.23 entière, §5.14 (instance unique), §5.16 (coffre), §5.25 (garde réseau) ;
- §7 J14p ;
- §8.1 l. 799, 807, 818 (profils), 825 ;
- §8.2 : J8 l. 436, 492 ; J11 l. 458, 573, 599, 606, 610 (partie locale : `nyris mcp serve`) ;
- §9.

**Sources (MIT) :**
- Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca` :
  - `src/main/orca-profiles/`, `src/cli/profiles` ;
  - `src/cli/mcp` (`connect|env|exec`) ;
  - `configured-proxy-child-env` ;
  - `docs/site/content/docs/plugins/catalogs.mdx`, politique gérée.
- T3Code (MIT) : notes d'architecture des environnements liés, pour poursuivre un fil.
- Documentation d'Apple (CFPreferences, CFNetwork), de Microsoft (WinHTTP, stratégies de groupe), de libproxy (usage de
  la commande `proxy`) et du protocole MCP.
Aucun code GPL ni LGPL n'est lu ni lié.

**Écart avec la spec §5.23, à signaler au coordinateur :**
- **Identifiants du proxy par la config `-K -` plutôt que `--variable`.** C'est la règle de J14i, acceptée par le
  coordinateur. Les identifiants ne vont **jamais** dans `HTTPS_PROXY` des terminaux ni des agents : l'environnement
  se lit, et le flux du terminal part vers le téléphone. L'option « Proxy dans les terminaux » pose le proxy sans
  identifiants, et la page le dit.
- **Politique macOS lue par `CFPreferencesCopyAppValue`.** La spec nomme le plist. La lecture par CFPreferences
  (domaine `dev.nyris.app`, `CFPreferencesAppValueIsForced`) prend le plist géré par MDM tel que le système
  l'applique, sans lire le fichier soi-même.
- **`--cacert` selon le moteur TLS.** Vérifié au Step 0 de T7 par `curl -V` sur chaque OS de la CI. Avec Schannel
  (curl de Windows), si `--cacert` n'accepte pas le paquet fusionné, la page dit d'ajouter l'autorité au magasin de
  Windows. C'est un **écart à trancher par le propriétaire**.

> **Amendement (pré-vol J14, C14)** : J14p ∥ J14t, règle symétrique : si J14p fusionne second, il ajoute les clés
> verrouillables de J14t (noms de J14t T1 : activité de fond, capot fermé, réduire dans la barre des menus, sons,
> compagnon) à `Policy` et à `docs/policy-schema.json`, fait répondre `PowerOp` par `policy_locked`, lit les chemins
> de J14t par `profiles::home_for` et retire `#[ignore]` de `power_setting_locked`.

## Numéros (bloc de J14p dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 738 `profiles_get` (READ), 739 `profile_create` (LOCAL_ONLY), 740 `profile_delete` (LOCAL_ONLY + geste humain local), 741 `profile_state_export` (LOCAL_ONLY), 742 `profile_state_import_preview` (LOCAL_ONLY), 743 `profile_state_import_apply` (LOCAL_ONLY + geste humain local), 744 `profile_snapshots_get` (READ), 745 `profile_rollback` (LOCAL_ONLY + geste humain local), 746 `policy_get` (READ), 747 `proxy_get` (READ), 748 `proxy_set` (LOCAL_ONLY), 749 `proxy_resolve` (READ), 750 `proxy_credentials_set` (LOCAL_ONLY + geste humain local), 751 `ca_bundle_set` (LOCAL_ONLY + geste humain local), 752 `mcp_exec` (CONTROL), 753 `mcp_connect` (CONTROL, portée de la délégation de J11), 754 `mcp_env` (READ), 755 `thread_continue_on` (HUMAN_GESTURE) | 756…757 |
| `Response` | 353 `profiles`, 354 `profile_state_export`, 355 `profile_import_preview`, 356 `profile_snapshots`, 357 `policy`, 358 `proxy`, 359 `proxy_resolve`, 360 `mcp_session`, 361 `mcp_env`, 362 `thread_continue_on` | — |
| `Event` | 141 `policy_changed`, 142 `proxy_changed` | — |
| `AppCommand` | 40 `app_switch_profile` | — |
| Champs ajoutés (J0–J13) | 550 `Hello.profile` (J0 ; vérifié contre le profil du démon), 551 `SettingValue.locked` (message des réglages, relevé au Step 0 de T4) | 552…559 |
| Migration | aucune | — |

Capacités : `profiles.v1` (`CAP_PROFILES`), `policy.v1` (`CAP_POLICY`). Codes (sortie 1) : `profile_name_invalid`,
`profile_exists`, `profile_mismatch`, `profile_in_use`, `snapshot_unknown`, `policy_locked`, `policy_file_unsafe`,
`proxy_pac_unavailable`, `proxy_unreachable`, `ca_invalid`, `mcp_server_unknown`. Ils s'ajoutent à la liste de J14a.

## Global Constraints

Toutes celles de J14a, et en plus :
- **Un profil est isolé.** Chaque profil a :
  - son `NYRIS_HOME` (`<dossier de données>/profiles/<nom>`, nom `[a-z0-9-]{1,32}`) ;
  - sa socket et son démon ;
  - son verrou d'instance unique (J14f) ;
  - son service de trousseau `dev.nyris.app.<profil>` (amendement de J14i). Deux profils ne partagent jamais une
    entrée du coffre.
- **Mises à jour au niveau de la machine.** `update/`, `pending.json`, `trust.json` et `bin/` restent ceux du profil
  par défaut, partagés par tous (amendement de J14b). La base, ses instantanés et `update_state` restent par profil.
- **Un client parle au démon de son profil.** `Hello.profile` différent de celui du démon → `profile_mismatch`, refus.
- **Export d'un profil** : ni secrets, ni journaux, ni clés de machine (`link/*.key`), ni appareils appairés. Un
  import passe toujours par un aperçu, puis par un geste humain local.
- **La politique l'emporte sur les réglages.**
  - Un réglage verrouillé ne s'écrit pas (`policy_locked`), ni par l'app, ni par la CLI, ni par le lien.
  - Fichier de politique Linux refusé s'il n'appartient pas à `root` ou s'il est modifiable par le groupe ou par les
    autres (`policy_file_unsafe`, politique ignorée et signalée).
  - Windows : clé sous `HKLM` seulement, jamais `HKCU`.
- **Aucun JavaScript dans Nyris** : le PAC est évalué par le système (CFNetwork, WinHTTP) ou par la commande `proxy`
  sous Linux, lancée comme processus séparé. Aucune bibliothèque LGPL n'est liée.
- **Identifiants du proxy** :
  - au coffre (`proxy/<hôte>`) ;
  - vers `curl` par la config `-K -` de J14i (`proxy-user`) ;
  - jamais dans l'argv, l'environnement d'un enfant ou un journal ;
  - ajoutés au `Filter` de J13a.
- **`nyris mcp serve` est un agent.** Aucun geste humain ne passe : une action qui en demande un sort avec 3 (erreur
  JSON-RPC portant le code), comme la CLI de J8a.
- **`mcp exec`** : le serveur MCP est lancé par le démon, pas par l'agent. Ses variables viennent du coffre. La CLI ne
  relaie que stdio. `mcp env` ne montre que des noms.
- **Chaînes au catalogue** (J14g) ; accent unique `#e0a458`, direction « Atelier » ; « Géré par votre organisation »
  sur chaque réglage verrouillé.
- **Fin de plan** : grille de J14h sur les écrans neufs, puis une RC.

## Review Focus

1. **Deux profils qui se mélangent.** Même nom de secret dans A et B : supprimer dans A laisse B. Un client de A sur la
   socket de B → `profile_mismatch`. → T2 (`profiles_vault_isolated`, `hello_profile_mismatch`).
2. **Un export qui emporte un secret.** L'archive ne contient ni valeur du coffre, ni `link/`, ni journal, ni base
   brute. → T3 (`export_has_no_secrets`).
3. **Une politique contournée.** Réglage verrouillé écrit par la CLI, par le lien ou par `daemon_settings` → refusé ;
   fichier Linux modifiable par tous → ignoré et signalé. → T4 (`locked_setting_refused_everywhere`,
   `policy_file_unsafe`).
4. **Des identifiants de proxy qui fuient.** Absents de l'argv de `curl`, de `HTTPS_PROXY` des terminaux, des journaux
   et de `net_log`. → T7 (`proxy_creds_never_in_env`, `proxy_creds_not_in_argv`).
5. **`mcp serve` qui passe un geste humain.** Un outil qui demande un geste humain renvoie le code 3. Un outil d'une
   machine appairée reste dans la portée de la délégation. → T10 (`mcp_serve_human_gesture_is_3`,
   `mcp_serve_delegation_scope`).

---

### Task 1 : contrats `profiles.v1` et `policy.v1`

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14p T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14p' crates/nyris-cli/tests/app_only.txt` vaut 0.

**Files :** Create `proto/nyris/v1/{profiles.proto,policy.proto}` ; Modify `proto/nyris/v1/{daemon.proto,app.proto}`,
`crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/output.rs` ; Test : tests de `nyris-protocol`.

**Interfaces :**
- Consumes : la table de J14a ; `Hello` (J0) ; message des réglages (J14c, relevé).
- Produces :
  - `profiles.proto` :
    - `Profile { string name = 1; string home = 2; bool running = 3; bool current = 4; }` ;
    - messages de 738 à 745 et 353 à 356 ;
    - `ProfileStateExport { string path = 1; }` ; `ProfileImportPreview { repeated string sections = 1; repeated
      string conflicts = 2; }` ; `ProfileSnapshot { string id = 1; int64 taken_at = 2; string reason = 3 /* daily |
      update */; }` ;
  - `policy.proto` :
    - `Policy { string source = 1; map<string, string> locked = 2 /* clé de réglage → valeur JSON */; repeated
      string allowed_agents = 3; repeated string allowed_providers = 4; bool remote_access_off = 5; repeated string
      catalogs_required = 6; repeated string catalogs_forbidden = 7; string proxy = 8; string error = 9; }` ;
    - `Proxy { string mode = 1 /* off | manual | system | pac */; string http = 2; string https = 3; repeated string
      no_proxy = 4; string pac_url = 5; bool in_terminals = 6; bool has_credentials = 7; string ca_path = 8; }` ;
    - messages de 746 à 755 et 357 à 362 ; `PolicyChanged`, `ProxyChanged` ;
  - AppCommand 40 `AppSwitchProfile { string name = 1; }` ; champs 550, 551 ;
  - `CAP_PROFILES`, `CAP_POLICY` ; codes → 1.
- [ ] **Step 0 :** numéros libres ; nom du message de valeur de réglage de J14c.
- [ ] **Step 1 : tests rouges** : `sensitive_requests_classified` ; `every_request_has_explicit_scope`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -- --test-threads=3 scope` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « profils et politique : contrats profiles.v1 et policy.v1 ».

### Task 2 : profils nommés et profil servi

> **Amendement (pré-vol J14, C7)** : cette tâche étend l'étape 6 du retour de J14b (`update/rollback.rs`) à chaque
> profil : la copie de chaque `profiles::home_for(p)` dans la fenêtre est restaurée, verrou de journal de ce profil
> pris avant le `rename`. Test : `rollback_restores_named_profiles`.

**Files :** Create `crates/nyris-runtime/src/profiles.rs` ; Modify `crates/nyris-runtime/src/{paths.rs,endpoint.rs}`,
`crates/nyris-daemon/src/vault/` (J14i : service par profil), `crates/nyris-app/src/{main.rs,menus.rs}`,
`crates/nyris-cli/src/{main.rs,serve.rs}`, `single_instance.rs` (J14f) ; Test : `#[cfg(test)]`, `tests/profiles.rs`.

**Interfaces :**
- Consumes : `paths.rs`, `endpoint.rs` (socket versionnée, règle 4 de l'architecture §5) ; verrou de J14f ; magasin de
  J14i.
- Produces :
  - `profiles.rs` : `pub fn home_for(profile: Option<&str>) -> Result<PathBuf, Error>` (défaut : `NYRIS_HOME` actuel ;
    nommé : `<données>/profiles/<nom>`) ; `pub fn valid_name(s: &str) -> bool` ; `pub fn vault_service(profile:
    Option<&str>) -> String` ;
  - `nyris-app --profile <nom>`, `nyris --profile <nom> …`, `nyris serve --profile <nom>` (l. 573) ; menu « Changer de
    profil » (AppCommand 40 : relance l'app sur le profil choisi) ;
  - `Hello.profile` (550) vérifié par le démon ;
  - instance unique par profil (l. 818) : verrou sous le `NYRIS_HOME` du profil ;
  - 739, 740 : créer et supprimer un profil (refus si son démon tourne : `profile_in_use`).
- [ ] **Step 0 :** l'endroit où `paths.rs` résout `NYRIS_HOME` ; où J14i construit le nom du service.
- [ ] **Step 1 : tests rouges** : `profile_name_rules` ; `home_for_profiles` ; `profiles_vault_isolated` (magasin
  d'essai : même nom, deux services) ; `hello_profile_mismatch` ; `single_instance_per_profile` ;
  `serve_profile_flag` ; `profile_delete_in_use_refused` ; `named_profile_daemon_not_counted` (un démon de profil
  nommé ne touche pas `pending.json`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p nyris-cli --
  --test-threads=3 profile hello_profile single_instance_per serve_profile` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « profils : profils nommés, profil servi, coffre par profil ».

### Task 3 : état d'un profil (export, import, retour)

> **Amendement (pré-vol J14, C13)** : l'export écrit par `zip` (écriture, même crate que J14c ; aucune feature de
> plus).
>
> **Amendement (pré-vol J14, C20)** : 745 refuse un instantané dont `schema_migrations` contient une version inconnue
> du binaire (`update_schema_newer`, règle d'ensemble de J14b T7) et remplace la base sous le verrou de journal du
> profil, démon arrêté. Test : `rollback_refuses_newer_snapshot`.

**Files :** Create `crates/nyris-daemon/src/profiles/state.rs`, `crates/nyris-cli/src/profile.rs` ; Modify
`crates/nyris-daemon/src/db.rs` (instantané quotidien) ; Test : `#[cfg(test)]`, `assert_cmd`.

**Interfaces :**
- Consumes : instantanés de migration de J14b (`open_with_snapshot`, `VACUUM INTO`) ; `zip` (J14c).
- Produces :
  - instantané quotidien `VACUUM INTO <home>/snapshots/daily-<date>.db`, gardé 7 jours, plus ceux des mises à jour
    (J14b) ;
  - `nyris profile state export <fichier>` (741) : archive `zip` avec `manifest.json` (version, sections) et une section
    par domaine (réglages sauf les clés marquées secrètes, raccourcis, thèmes, commandes rapides, liste des projets,
    statuts) ; aucune valeur du coffre, ni `link/`, ni journal, ni base brute ;
  - `nyris profile state import <fichier>` (742 puis 743) : aperçu des sections et des conflits, puis application par
    un geste humain local ;
  - `nyris profile state rollback --to <id>` (745) : la base de l'instantané remplace la base du profil, démon arrêté
    puis relancé, l'ancienne gardée comme instantané `pre-rollback` (l. 492, l. 599) ;
  - `nyris profile state exports` liste les instantanés (744).
- [ ] **Step 0 :** fonctions d'instantané de J14b (noms) ; liste des clés de réglages marquées secrètes.
- [ ] **Step 1 : tests rouges** : `daily_snapshot_kept_7_days` ; `export_has_no_secrets` ; `import_preview_conflicts` ;
  `import_apply_needs_gesture` ; `rollback_keeps_pre_rollback` ; `rollback_unknown_snapshot`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -- --test-threads=3
  daily_snapshot export_has import_ rollback_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « profils : export, import et retour à un instantané ».

### Task 4 : politique gérée sur trois OS et verrous

> **Amendement (pré-vol J14, C14)** : si J14t est déjà fusionné : ses clés entrent dans `Policy` et le schéma ici, et
> `power_setting_locked` perd son `#[ignore]` (voir l'amendement C14 en tête).

**Files :** Create `crates/nyris-runtime/src/policy/{mod.rs,macos.rs,windows.rs,linux.rs}`,
`docs/policy-schema.json` ; Modify l'écriture des réglages (démon : `daemon_settings` ; app : registre de J14c ; CLI),
la page Mises à jour de J14b (`update.mode` forcé) ; Test : `#[cfg(test)]`, fichiers de politique en fixture.

**Interfaces :**
- Consumes : registre des réglages de J14c ; réglages de mise à jour de J14b ; niveaux de permission de J6 et J8a ;
  partage, appairage, relais et webhooks de J11 et J13.
- Produces :
  - `pub fn load() -> Policy` : macOS par `CFPreferencesCopyAppValue` et `CFPreferencesAppValueIsForced` sur le domaine
    `dev.nyris.app` ; Windows : `HKLM\Software\Policies\Nyris` (valeurs `REG_SZ` JSON ou `REG_DWORD`) ; Linux :
    `/etc/nyris/policy.json`, refusé si le propriétaire n'est pas `root` (uid 0) ou si le mode a `g+w` ou `o+w` ;
  - clés (schéma publié dans `docs/policy-schema.json`) : `update.mode`, `update.channel`, `update.delayDays`,
    `update.pinnedVersion` ; `permissions.forbidFullAccess` ; `agents.allowed`, `providers.allowed` ;
    `remote.share|pairing|relay|webhooks` ; `plugins.catalogsRequired|catalogsForbidden` ; `network.proxy` ;
  - le démon relit la politique au démarrage et à la modification (surveillance du fichier, ou relecture toutes les
    10 min sous macOS et Windows) ; `PolicyChanged` ;
  - toute écriture d'un réglage verrouillé → `policy_locked` ; l'app grise le réglage, avec « Géré par votre
    organisation » (551) ; la CLI imprime la même phrase.
- [ ] **Step 0 :** clés exactes de J14b, J14c, J6, J11 et J13 à verrouiller (relevées dans leurs plans) ; message de
  valeur de réglage de J14c.
- [ ] **Step 1 : tests rouges** : `policy_linux_fixture` ; `policy_file_unsafe` (mode 0666, propriétaire non root) ;
  `policy_windows_hklm_only` (CI Windows) ; `policy_macos_forced` (CI macOS, domaine d'essai) ;
  `locked_setting_refused_everywhere` (app, CLI, lien) ; `update_mode_forced` ; `forbid_full_access`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p nyris-app --
  --test-threads=3 policy_ locked_setting update_mode_forced forbid_full` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « politique gérée : macOS, Windows, Linux, réglages verrouillés ».

### Task 5 : catalogues d'entreprise

**Files :** Modify les catalogues de plugins (J8, relevés au Step 0), la page Plugins ; Test : `#[cfg(test)]`.

**Interfaces :**
- Consumes : catalogues de plugins de J8 (personnalisés et privés) ; `Policy.catalogs_required|forbidden` (T4).
- Produces :
  - catalogues imposés ajoutés et non retirables (« Géré par votre organisation ») ; catalogues interdits masqués et
    refusés à l'ajout ; un plugin déjà installé depuis un catalogue interdit est désactivé, avec la raison ;
  - catalogues privés et personnalisés de l'utilisateur gardés si la politique ne les interdit pas (l. 436).
- [ ] **Step 0 :** module et réglage des catalogues de J8 (`grep -rn "catalog" docs/superpowers/plans/2026-12-24-j8*`).
- [ ] **Step 1 : tests rouges** : `required_catalog_not_removable` ; `forbidden_catalog_refused` ;
  `installed_from_forbidden_disabled`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 required_catalog
  forbidden_catalog installed_from_forbidden` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « plugins : catalogues d'entreprise ».

### Task 6 : proxy manuel, du système et PAC (trois OS)

**Files :** Create `crates/nyris-daemon/src/net/proxy/{mod.rs,system.rs,pac.rs}` ; Modify `net/curl.rs` et `net::fetch`
(J12h), la page Réseau (J12), le lancement des terminaux et des agents ; Test : `#[cfg(test)]`, CI des trois OS.

**Interfaces :**
- Consumes : `Call` et la config `-K -` (J12h, J14i) ; page Réseau de J12 ; `Policy.proxy` (T4).
- Produces :
  - `pub(crate) async fn proxy_for(url: &Url) -> ProxyChoice { Direct | Via(String) }` :
    - manuel : HTTP, HTTPS, exceptions `NO_PROXY` ;
    - système : macOS `SCDynamicStoreCopyProxies` (`system-configuration`) ; Windows
      `WinHttpGetIEProxyConfigForCurrentUser` ;
    - PAC : macOS `CFNetworkCopyProxiesForAutoConfigurationScript` (script téléchargé par `net::fetch`) ; Windows
      `WinHttpGetProxyForUrl` ; Linux : commande `proxy <url>` (stdin et stdout), réponse gardée 5 min par hôte ;
      commande absente → `proxy_pac_unavailable` et la page dit « Installez libproxy-tools » ;
  - le choix passe à `curl` par `proxy = "…"` dans la config `-K -` ; `net::fetch` et l'appel gardé le suivent ;
  - option « Proxy dans les terminaux et les agents » (`in_terminals`) : `HTTPS_PROXY`, `HTTP_PROXY`, `NO_PROXY`
    posés **sans identifiants** (forme d'Orca `configured-proxy-child-env`) ;
  - `proxy_resolve` (749) : « Tester » dans la page, pour une URL donnée.
- [ ] **Step 0 :** usage de la commande `proxy` (documentation de libproxy) ; signatures CFNetwork et WinHTTP dans les
  crates du lock (features à activer).
- [ ] **Step 1 : tests rouges** : `manual_proxy_no_proxy` ; `proxy_in_curl_config` ; `linux_pac_via_command` (faux
  `proxy`) ; `linux_pac_missing_message` ; `system_proxy_macos` (CI macOS) ; `system_proxy_windows` (CI Windows) ;
  `terminals_proxy_without_creds`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 proxy_ pac_
  system_proxy terminals_proxy` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « réseau : proxy manuel, du système et PAC ».

### Task 7 : identifiants du proxy et autorité ajoutée

> **Amendement (pré-vol J14, C4)** : `ProxyCredentialsSet` (750) porte une valeur de secret : il suit les règles de
> `VaultSet` — garde du bras `vault::require_local_app(conn)` (connexion locale, genre effectif `Desktop` de J8a T4,
> geste humain local ; sinon `vault_app_only`), message ajouté à `skip_debug` dans `crates/nyris-protocol/build.rs`
> avec un `Debug` écrit à la main qui imprime `<secret>`, tampon `zeroize`. Ni le téléphone ni la CLI n'envoient de
> valeur (la CLI ouvre `VaultPrompt`). Tests : `<requête>_value_app_only`, `<requête>_debug_redacted`.

**Files :** Create `crates/nyris-daemon/src/net/proxy/ca.rs` ; Modify `net/proxy/mod.rs`, la page Réseau ; Test :
`#[cfg(test)]`, CI des trois OS.

**Interfaces :**
- Consumes : coffre (J14i) ; `config_quote` et `stdin_config` de J14i (`curl_stdin.rs` : échappement de `\\`, `"`,
  `\n`, `\r`) ; `Filter` (J13a) ; magasin de certificats du système.
- Produces :
  - 750 : identifiants au coffre (`proxy/<hôte>`) ; `proxy-user = <config_quote("<u>:<p>")>` ajouté à la config `-K -`
    de chaque appel (un saut de ligne dans le mot de passe ne crée jamais une option) ; jamais dans l'environnement ;
  - `ca.rs` (751) : fichier PEM choisi, vérifié (au moins un certificat valide, sinon `ca_invalid`), fusionné avec le
    magasin du système dans `<NYRIS_HOME>/cache/ca-bundle.pem` (régénéré au démarrage) ; passé par `--cacert`, ou par
    `cacert = "…"` dans la config ;
  - moteur TLS de `curl` sans prise en charge du paquet (relevé au Step 0) : la page dit d'ajouter l'autorité au magasin
    du système, et le rapport le signale.
- [ ] **Step 0 :** `curl -V` sur chaque OS de la CI (moteur TLS) ; `--cacert` avec Schannel (documentation de curl) ;
  export du magasin du système (macOS `security find-certificate -a -p` sur les trousseaux système, Windows
  `CertEnumCertificatesInStore`, Linux le paquet de la distribution).
- [ ] **Step 1 : tests rouges** : `proxy_creds_not_in_argv` ; `proxy_creds_never_in_env` ; `proxy_creds_not_logged`
  (`net_log` compris) ; `proxy_password_newline_not_option` (mot de passe `a\noutput = ~/.zshrc` : aucun fichier écrit,
  la valeur reste une seule option) ; `ca_merge_bundle` ; `ca_invalid_refused` ; `ca_needs_gesture`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 proxy_creds ca_` →
  FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « réseau : identifiants du proxy au coffre, autorité ajoutée ».

### Task 8 : `mcp exec|env`

> **Amendement (pré-vol J14, C3)** : les variables `vault:` d'un serveur lancé par `mcp exec` passent par
> `refs::resolve` de J14i : un nom interne répond `vault_not_found`. Test : `mcp_exec_internal_vault_refused`.

**Files :** Create `crates/nyris-daemon/src/mcp/relay.rs`, `crates/nyris-cli/src/mcp_relay.rs` ; Modify
`crates/nyris-cli/src/mcp.rs` (J8d), l'écriture des fichiers MCP des agents (J8d) ; Test : `#[cfg(test)]`,
`tests/mcp_relay.rs`.

**Interfaces :**
- Consumes : serveurs enregistrés de J8d (références `${NOM}`, `env_vars`) ; coffre (J14i, `resolve` de J14l) ;
  `Filter`.
- Produces :
  - `nyris mcp exec <serveur>` (752) : la CLI ouvre une session de relais vers le démon ; le démon lance le serveur avec
    ses variables résolues depuis le coffre (enfant du démon, pas de la CLI) ; stdio relayé dans les deux sens ; fin
    du serveur → fin de la CLI avec son code ;
  - option de J8d « Lancer par Nyris (secrets au coffre) » : le fichier MCP de l'agent écrit `nyris mcp exec <serveur>`
    à la place de la commande du serveur ; les `${NOM}` disparaissent du fichier ;
  - `nyris mcp env <serveur>` (754) : noms des variables et leur origine (`vault`, littéral, hérité), jamais les
    valeurs ;
  - la page dit : « Un programme qui tourne sous votre compte peut lire l'environnement d'un autre ; le coffre protège
    la clé de l'agent, pas d'un code déjà lancé sous votre compte ».
- [ ] **Step 0 :** forme de l'enregistrement d'un serveur dans J8d ; trame de relais stdio réutilisable (celle de la
  délégation de J11a2, relevée).
- [ ] **Step 1 : tests rouges** : `mcp_exec_spawned_by_daemon` (le parent du serveur est le démon) ;
  `mcp_exec_env_from_vault` ; `mcp_exec_stdio_roundtrip` ; `mcp_env_names_only` ; `mcp_file_uses_exec` (`HOME`
  temporaire) ; `mcp_server_unknown`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon -p nyris-cli` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -- --test-threads=3 mcp_exec
  mcp_env mcp_file_uses mcp_server_unknown` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « MCP : mcp exec et mcp env, secrets tenus par le démon ».

### Task 9 : `mcp connect` par tunnel

**Files :** Modify `crates/nyris-daemon/src/mcp/relay.rs`, `crates/nyris-cli/src/mcp_relay.rs` ; Test :
`tests/mcp_relay.rs` (deux démons de test reliés, comme J11a2).

**Interfaces :**
- Consumes : T8 ; tunnels et délégation de J11a2 ; `--host` de la CLI (J11a2).
- Produces :
  - `nyris mcp connect <hôte> <serveur>` (753) : la session de relais de T8 passe par le tunnel vers le démon de
    l'hôte, qui lance le serveur avec son propre coffre ; portée de la délégation de J11 (un appareil sans
    `CONTROL` → refus) ;
  - le fichier MCP d'un agent sur la machine A peut écrire `nyris mcp connect <B> <serveur>` (option de J8d).
- [ ] **Step 1 : tests rouges** : `mcp_connect_through_tunnel` ; `mcp_connect_delegation_scope` ;
  `mcp_connect_host_offline`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon -p nyris-cli` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -- --test-threads=3
  mcp_connect` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « MCP : mcp connect par le tunnel ».

### Task 10 : `mcp serve`

> **Amendement (pré-vol J14, C12)** : les outils vivent dès cette tâche dans `crates/nyris-runtime/src/mcp_tools.rs`
> (`tools()`, `call(name, args, &dyn ToolClient)`, trait tel que J14z T12 le définit) ;
> `crates/nyris-cli/src/mcp_serve/mod.rs` implémente `ToolClient`. `mcp_serve/tools.rs` n'est pas créé ; J14z T12 ne
> déplace rien.

**Files :** Create `crates/nyris-cli/src/mcp_serve/{mod.rs,tools.rs}` ; Test : `#[cfg(test)]`, `tests/mcp_serve.rs`
(client MCP de test en JSON-RPC sur stdio).

**Interfaces :**
- Consumes : commandes de J8 (lister les espaces et les fils, lancer un agent, envoyer, lire, attendre) ; pair
  JSON-lines de J7a (dialecte `JsonRpc`) ; classement de J8a.
- Produces :
  - `nyris mcp serve` : serveur MCP par stdio (`initialize`, `tools/list`, `tools/call`, version du protocole relevée au
    Step 0) ; la CLI se présente au démon comme agent (champ d'agent de J8a), quel que soit le terminal ;
  - outils : `workspaces_list`, `threads_list`, `agent_launch`, `thread_send`, `thread_read`, `events_wait` ; chacun
    appelle la requête de J8 correspondante ; une erreur de portée devient une erreur JSON-RPC avec `data.exit = 3` ;
  - `--host <machine>` : portée de la délégation de J11 ;
  - documentation : `claude mcp add nyris -- nyris mcp serve`, `codex mcp add …`.
- [ ] **Step 0 :** version courante du protocole MCP et forme de `tools/call` (spécification publique) ; noms des
  requêtes de J8.
- [ ] **Step 1 : tests rouges** : `mcp_serve_initialize` ; `mcp_serve_tools_list` ; `mcp_serve_human_gesture_is_3` ;
  `mcp_serve_classified_agent` ; `mcp_serve_delegation_scope`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon -p nyris-cli` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli -- --test-threads=3 mcp_serve` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « MCP : nyris mcp serve ».

### Task 11 : poursuivre un fil ailleurs

**Files :** Create `crates/nyris-daemon/src/threads/continue_on.rs` ; Modify le chat (J7) et les sessions de J6e et
J14k, le menu du fil dans l'app ; Test : `tests/continue_on.rs` (deux démons de test).

**Interfaces :**
- Consumes : fin de tour de J7 ; transcriptions de Claude et de Codex (J6e) et des autres agents (J14k) ; copie de
  fichiers entre hôtes de J11i ; emplacement d'un projet sur un hôte (J3, J11).
- Produces :
  - « Continuer sur <machine> » (755, geste humain) : attend la fin du tour, arrête la session, copie la transcription
    vers le dossier équivalent sur l'autre machine (chemin du projet traduit par l'emplacement connu sur cet hôte ;
    inconnu → l'humain le choisit), puis la reprend là-bas par la reprise de l'agent (J6a) ; le fil d'origine est marqué
    « continué sur <machine> » ;
  - Claude et Codex d'abord ; les agents de J14k qui ont une transcription et une reprise suivent le même chemin.
- [ ] **Step 0 :** fonction de copie de J11i (nom) ; table des emplacements d'un projet par hôte.
- [ ] **Step 1 : tests rouges** : `continue_on_waits_turn_end` ; `continue_on_copies_and_resumes` ;
  `continue_on_unknown_path_asks` ; `continue_on_needs_gesture`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 continue_on` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « fils : continuer sur une autre machine ».

### Task 12 : bout en bout, `features.md`, grille, RC

**Files :** Modify `crates/nyris-daemon/tests/` (`profiles.rs`, `mcp_relay.rs`), `docs/features.md`,
`docs/ux-pass.md`, `THIRD_PARTY_NOTICES.md` ; Test : la suite complète.

**Interfaces :**
- Consumes : tout le plan.
- Produces : tests de bout en bout ; lignes cochées ; grille ; RC.
- [ ] **Step 1 : tests** : `profiles_e2e` (deux profils, deux démons, export de A importé dans B, retour) ;
  `policy_e2e` (fichier Linux : réglage grisé, CLI refusée) ; `capability_gates_profiles_policy`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (une fois) ; clippy
  du workspace ; clippy Windows du démon.
- [ ] **Step 3 :** grille de J14h (sélecteur de profil, réglages verrouillés, page Réseau, Continuer sur) dans
  `docs/ux-pass.md` ; essais réels MDM, GPO et PAC : « non vérifié en réel, à faire par le propriétaire ».
- [ ] **Step 4 :** `docs/features.md` ; commit « machines, profils, réseau : bout en bout, features.md » ; RC par le
  flux de J14a.

## `docs/features.md` : lignes de J14p

| Ligne | Contenu | Tâche | Après J14p |
|---|---|---|---|
| 436 | Catalogues privés et d'entreprise | T5 | `[x]` |
| 458 | `mcp list` (+ `connect|env|exec`) | T8, T9 | `[x]` (`list` par J8d) |
| 492 | `profile state exports|rollback` | T3 | `[x]` |
| 573 | Démon sans interface (… profil servi) | T2 | note « profil servi : J14p » ; `[x]` si le reste est coché |
| 599 | Profils, export et retour | T2, T3 | `[x]` |
| 606 | Poursuivre un fil sur une autre machine | T11 | **partiel** : poursuivre ici ; lire les fils et déléguer selon J11 |
| 610 | Agents extérieurs par MCP | T10 | **partiel** : `nyris mcp serve` (stdio) ici, point HTTP avec OAuth par J14z |
| 799 | Proxy, PAC, système, identifiants, autorité | T6, T7 | `[x]` |
| 807 | Configuration gérée | T4 | `[x]` |
| 818 | Instance unique par profil | T2 | `[x]` (instance unique par J14f) |
| 825 | Politique gérée | T4 | `[x]` |

## Reports et règles pour les plans suivants

Noms livrés ici, que d'autres plans consomment :

| Nom | Forme | Consommé par |
|---|---|---|
| `nyris mcp exec <serveur>` | CLI ; requête 752 `mcp_exec` → 360 `mcp_session` ; `mcp/relay.rs` : `pub(crate) async fn spawn_relayed(server: &str, env: Resolved) -> Result<RelaySession, v1::Error>` | J14r (connecteurs à la Composio) |
| `nyris mcp connect <hôte> <serveur>` | CLI ; requête 753 | J14r |
| `nyris mcp env <serveur>` | CLI ; requête 754 → 361 | J14r |
| `nyris mcp serve` | CLI, stdio JSON-RPC ; `mcp_serve/tools.rs` : `pub fn tools() -> Vec<ToolDef>`, `pub async fn call(name, args, client) -> Result<Value, McpError>` | J14z (point HTTP avec OAuth : même `tools()` et `call`) |
| `profiles::home_for`, `profiles::vault_service` | runtime | tout plan qui ouvre un chemin de données ou le trousseau |
| `policy::load()`, `Policy` | runtime | J14t, J14z et tout réglage neuf qui doit pouvoir être verrouillé |
| `net::proxy::proxy_for` | démon | tout appel réseau neuf (déjà par `net/curl.rs`) |

| Sujet | Plan |
|---|---|
| Fusion avec J14t (second fusionné garde les lignes des deux) | J14t |
| Point HTTP MCP avec OAuth, auto-hébergé | J14z |
| `--cacert` sous Schannel, si refusé | propriétaire |
| Essais MDM, GPO, PAC réels | action du propriétaire |

## Self-review

- **Couverture** : §5.23, point par point. Profils et profil servi (T2), état (T3), politique (T4), catalogues (T5),
  proxy et PAC (T6), identifiants et autorité (T7), `mcp exec|env` (T8), `connect` (T9), `serve` (T10), continuer
  ailleurs (T11).
- **Numéros** : dans le bloc de J14p ; AppCommand 40 ; 756 et 757 en réserve.
- **Pas de place-holder** : moteur TLS de `curl`, commande `proxy`, protocole MCP et clés à verrouiller sont au Step 0,
  avec un repli écrit.
- **Cohérence** : `home_for`, `vault_service`, `load`, `proxy_for`, `spawn_relayed`, `tools`, `call` gardent le même
  nom partout et dans le tableau des reports.
