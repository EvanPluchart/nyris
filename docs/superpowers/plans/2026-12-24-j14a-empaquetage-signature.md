# J14a — Empaquetage, signature, publication : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J14 compte vingt-six plans, 252 tâches (spec §7), en trois voies :
- **chaîne de sortie** : **J14a → J14b → (J14c ∥ J14e) → (J14d ∥ J14f) → J14g → J14h** ;
- **coffre** : **J14i**, après J14a, au second agent, sans jamais retarder la chaîne ;
- **parité**, après J14h, deux plans à la fois au plus : **(J14j ∥ J14k) → (J14l ∥ J14m) → (J14n ∥ J14o) → (J14p ∥ J14t)
  → (J14q ∥ J14s) → (J14r ∥ J14u) → (J14v ∥ J14x) → J14y → J14z** ;
- **fermeture** : **J14w** publie `v1.0.0`.

**J14a** (ce plan, 13 tâches) part de `j3-projets` **après la fusion de J4 à J13**. Il lui faut J6c
(`scripts/macos-dev-app.sh`), J11i (`ssh/manifest.rs`, `keys/release-p256.pub`, `server-release.yml`), J12h
(`net::fetch`, `net/curl.rs`), J12i et J13 (aides `.app` livrées dans le paquet) et J12k (décodeur `openh264`).

J14a pose :
- la table des numéros de **tout J14** (J14a n'y prend que la requête du codec OpenH264, T11) ;
- le contrat de publication dans `nyris-runtime` : manifeste, fraîcheur, rotation, usages de signature, quatre clés
  compilées, révocations, identité du système compilée au seul chemin A ;
- le mode téléchargement et les hôtes par usage de `net::fetch` ;
- les paquets des trois OS, signés selon les secrets présents (chemins A et B), les dépôts `apt` et `dnf`, le tap
  Homebrew, les notices et le flux de publication.

**Goal :** une étiquette `v*` (ou la cadence Nightly) produit des paquets pour macOS, Windows et Linux. Ils sont signés
selon le chemin que le propriétaire a retenu (A ou B), décrits par un manifeste signé par la clé de leur canal et
publiés sur GitHub, dans le tap Homebrew et dans les dépôts `apt` et `dnf`. J14b n'a plus qu'à les vérifier et à les
poser.

**Architecture :**
- **Runtime** : module neuf `crates/nyris-runtime/src/release/{mod.rs,version.rs,keys.rs,verify.rs}`. Il contient les
  types du manifeste, la vérification ECDSA P-256 par `ring` (déjà au lock), et les clés publiques dans
  `crates/nyris-runtime/keys/`. Les clés de test sont actives sous la seule feature `release-test-keys`.
- **Outil de publication** : crate neuf `crates/nyris-release-tool` (`publish = false`, binaire `nyris-release`). Il
  écrit et vérifie le manifeste, la fraîcheur, `keys.json`, `SHA256SUMS`, les notices et le cask. Il **ne signe
  rien** : la signature P-256 passe par `openssl` dans `packaging/release/sign.sh`, et la clé ne touche jamais le code
  Rust.
- **Démon** : `net/{curl.rs,mod.rs}` (J12h) gagnent le mode téléchargement et les règles d'hôtes ; `ssh/manifest.rs`
  (J11i) passe au manifeste signé.
- **Lanceurs Windows** : crate neuf `crates/nyris-launcher`, avec deux binaires. `nyris-launcher` devient `Nyris.exe`
  (lanceur stable et réglages d'installation) ; `nyris-shim` devient `bin\nyris.exe` (CLI dans le `PATH`).
- **Paquets** : `packaging/{macos,windows,linux,homebrew,release,notices,tests}/`, scripts POSIX `sh` (et PowerShell
  sous Windows). Chaque paquet a un script de contrôle dans `packaging/tests/`, que la CI lance.
- **CI** : `.github/workflows/release.yml` (neuf ; il absorbe `server-release.yml` de J11i) et
  `.github/workflows/ci.yml` (paquets non signés sur chaque pull request).
- **Protocole et app réduits au codec** : une requête (`codec_ensure`) et une carte d'accord pour OpenH264 (T11) ;
  rien d'autre.

**Tech Stack :** Rust 1.100.1, `ring` 0.17 (au lock, devient direct pour `nyris-runtime`), `serde`/`serde_json`,
`sha2`, `base64` 0.22 (au lock), `semver` 1 (au lock) pour la seule comparaison des versions, `windows-sys` 0.61.
Outils de CI : `codesign`, `spctl`, `ditto`, `hdiutil`, `lipo`, `plutil`, `xcrun notarytool`, `xcrun stapler`, NSIS
(`makensis`, zlib), `signtool`, `appimagetool`, `dpkg-deb`, `dpkg-shlibdeps`, `rpmbuild`, `rpmsign`, `apt-ftparchive`,
`createrepo_c`, `gpg`, `openssl`, `gh`. **Aucun crate neuf dans l'app ni dans le démon.**

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`). Sections
utilisées : §1, §2 (objectif 1, anti-objectifs) ; §3 (réseau, outils, licences) ; §4 « Signer ou non », « Certificat
auto-signé », « Mécanisme de mise à jour » ; §5.1 ; §5.2 ; §5.3 ; §5.4 ; §6 (CI, `update_signing_floor`) ; §7 J14a ;
§8.1 l. 780, 785, 797, 805, 819, 821 ; §8.2 (J1 §5.3, J5 « démon non signé », J12 l. 527, 730, `openh264`, identité
TCC) ; §8.4 (`homebrew/cask`) ; §8.5 (J11i) ; §9 décisions 1, 2, 11, 12, 30, 31, 38, 39, 41, 42, 44. Contrôle du
constructeur : `.superpowers/sdd/j14-spec-builder-check.md` (questions 1, 2, 9, 10, 11, 12, 13, 15). Plans amont :
`2026-12-24-j11i-hotes-ssh.md` (T5), `2026-12-24-j12h-pile-reseau.md` (T1), `2026-12-24-j6c-attention.md` (T6),
`2026-12-24-j6a-socle-agents.md` (`hook_binary`), `2026-12-24-j12k-emulateurs.md` (T7),
`2026-12-24-j11b-serveur-relais-chemins.md` (`service.rs`), `2026-12-24-j8a-socle-cli.md` (`output.rs`),
`2026-12-24-j13a-socle-automatisations.md` (table des numéros).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone
`/Users/e-pluchart/projects/perso/.refs/orca` : `Casks/orca.rb` (forme du cask),
`src/shared/updater/updater-windows-signature-check.ts` (délai de la vérification Authenticode), `src/main/cli/`
(inscription dans le `PATH`). Aucun code GPL lu. Rien lu dans `~/Library/Application Support/orca`, `~/.claude`,
`~/.codex`, `~/.ssh`, un trousseau ou un identifiant.

**Écart avec la spec §7 :** aucun dans l'ordre (treize tâches, une pour une). Précisions :
- **Champs du manifeste.** La forme du §5.4 est complétée par les champs que les §5.2, §5.5 et §5.6 exigent :
  `signing` par paquet, `min_safe_version`, `security`, `pty_protocol`, `min_pty_protocol`, `db_schema`,
  `reads_newer_schema` et `notes` (texte des notes, couvert par sa somme). J14b ne lit que ces champs.
- **Dates.** `published_at` et `expires_at` sont des secondes Unix UTC (entiers) : aucun analyseur de dates à
  ajouter.
- **Clés de test.** La spec dit « clés de test sous `cfg(test)` ». `cfg(test)` n'atteint ni les tests d'intégration
  des autres crates ni le binaire `nyris-daemon` lancé par `NYRIS_REQUIRE_DAEMON_TESTS`. Elles vivent donc derrière la
  feature `release-test-keys` de `nyris-runtime`, que seuls les tests activent. La publication refuse tout binaire qui
  les contient (T9).
- **Code ajouté : `update_manifest`** (manifeste illisible, schéma inconnu, champ hors bornes ; sortie 1), à côté des
  quatre codes du §5.4.
- **`openh264` sous Windows.** Le §5.3 dit que Windows garde « le décodeur du système », mais J12k n'en a aucun (il
  compile `openh264` sous Windows et Linux), et le §8.2 dit « `openh264` (brevets, **Windows compris**) ». T11 traite
  donc Windows comme Linux : binaire de Cisco téléchargé après accord. La décompression `.bz2` sous Windows reste un
  point ouvert (T11, Step 0).

## Numéros de tout J14 (table fixe, reprise telle quelle par J14b à J14z)

**Bases réelles** : colonne « Libre après J13 » de J13a (`2026-12-24-j13a-socle-automatisations.md`, table « en
nombres », commit `62ee4a0`), relue avant le commit de ce plan. Le nombre fait foi ; la tâche 1 de chaque plan vérifie
qu'aucun numéro de son bloc n'est pris (Step 0). Si un amendement de J13 déplace cette colonne, le pré-vol de J14
recale les bases ; les décalages ne changent pas.

| Base | Nombre | Ce que c'est | Source |
|---|---|---|---|
| `J14_REQ` | **632** | variante libre du `oneof method` de `Request` (`daemon.proto`) | J13a, « Libre après J13 » |
| `J14_RESP` | **298** | variante libre du `oneof result` de `Response` | idem |
| `J14_EVT` | **122** | variante libre du `oneof kind` d'`Event` | idem |
| `J14_APPCMD` | **30** | variante libre du `oneof kind` d'`AppCommand` (`cli.proto`) | idem |
| `J14_ERR` | **11** | champ libre du message `Error` (`worktree.proto`) | idem |
| `J14_PS`, `J14_PSS` | **33**, **22** | champ libre de `ProjectSettings`, `ProjectSettingsSet` | idem |
| `J14_MIG` | **0019** | migration suivant `0018_automations.sql` | idem |
| `J14_FLD` | **400** | dizaine libre des champs ajoutés aux messages de J0 à J13 | J13a, « libre après J13 : 400 » |

Les décalages partent de `+0`. Une case « aucun » n'ajoute rien à ce message. J14u et J14v (dépôts `nyris-android`,
`nyris-ios`) ne numérotent rien : ils lisent `proto/` à une étiquette du dépôt principal ; un manque découvert par une
app s'ajoute par un amendement au plan du dépôt principal qui possède la capacité, dans son bloc. Les plans sans
contrat prévu (J14g, J14h, J14w, J14y) gardent une petite réserve ; J14a garde 633, pour ne jamais déborder sur un voisin.

**La table en nombres** (fait foi) :

| Plan | `Request` | `Response` | `Event` | `AppCommand` | `ProjectSettings` / `…Set` | Migration | Champs ajoutés (J0–J13) |
|---|---|---|---|---|---|---|---|
| J14a | 632 `codec_ensure` ; 633 (réserve) | 298 `codec_path` | — | — | — | — | 400…409 |
| J14b | 634…645 | 299…304 | 122…124 | 30…31 | — | `0019_update.sql` | 410…419 |
| J14c | 646…651 | 305…307 | 125 | 32 | — | — | 420…429 |
| J14d | 652…655 | 308…310 | 126 | 33…34 | — | `0020` (réserve) | 430…439 |
| J14e | 656…665 | 311…316 | 127…128 | — | — | `0021_crash_reports.sql` | 440…449 |
| J14f | 666…673 | 317…320 | 129 | 35…38 | — | — | 450…459 |
| J14g | 674…675 (réserve) | 321 (réserve) | — | — | — | — | 460…469 |
| J14h | 676…677 (réserve) | 322 (réserve) | — | — | — | — | 470…479 |
| J14i | 678…685 | 323…326 | 130 | 39 | — | `0022_vault.sql` | 480…489 |
| J14j | 686…693 | 327…330 | 131…132 | — | — | `0023` (réserve, hôtes `wsl`) | 490…499 |
| J14k | 694…701 | 331…334 | 133…134 | — | — | — | 500…509 |
| J14l | 702…709 | 335…338 | 135 | — | — | — | 510…519 |
| J14m | 710…713 | 339…340 | 136 | — | — | — | 520…529 |
| J14n | 714…725 | 341…346 | 137…138 | — | 33 / 22 | `0024_forges.sql` | 530…539 |
| J14o | 726…737 | 347…352 | 139…140 | — | 34…39 / 23…28 | `0025_projects_multi.sql` | 540…549 |
| J14p | 738…757 | 353…362 | 141…142 | 40 | — | — | 550…559 |
| J14q | 758…771 | 363…368 | 143…144 | — | — | `0026_shares.sql` | 560…569 |
| J14r | 772…783 | 369…374 | 145…146 | — | — | — | 570…579 |
| J14s | 784…791 | 375…378 | 147…149 | 41 | — | — | 580…589 |
| J14t | 792…797 | 379…381 | 150…151 | — | — | — | 590…599 |
| J14u | aucun | aucun | aucun | aucun | aucun | aucune | aucun |
| J14v (queue libre, Amendement (pré-vol J14, C8)) | 832…833 | aucun | aucun | aucun | aucun | `0028_live_activities.sql` | 640 |
| J14w | 798…799 (réserve) | 382 (réserve) | — | — | — | — | 600…609 |
| J14x | 800…813 | 383…390 | 152…154 | — | — | — | 610…619 |
| J14y | 814…815 (réserve) | 391 (réserve) | — | — | — | — | 620…629 |
| J14z | 816…831 | 392…399 | 155…156 | — | — | `0027_mcp_oauth.sql` | 630…639 |
| **Libre après J14** (Amendement (pré-vol J14, C8)) | **834** | **400** | **157** | **42** | **40 / 29** | **`0029`** | **641** |

`Error` (champs) : aucun plan de J14 n'en ajoute ; libre après J14 : 11.

**Une migration par plan qui en a besoin** (spec §5.30), et non une seule comme J12 et J13. `db::open` vérifie chaque
version une à une (`schema_migrations`) : un numéro réservé et jamais pris, ou deux plans parallèles fusionnés dans le
désordre, ne cassent rien. Une réserve (`0020`, `0023`) ne sert qu'à son plan ; sans usage, elle reste un trou.

**Noms des cases** : arrêtés par la tâche 1 de chaque plan, dans son bloc. J14b, J14c et J14d les donnent dans leur
plan.

**Messages créés par un plan J14** (`update.proto`, `vault.proto`, `diagnostics.proto`, ou un message neuf dans un
fichier plus ancien, placé dans sa section `// J14x` à la fin du fichier) : le plan créateur prend 1–19. Un autre plan
de J14 qui y ajoute un champ prend `20 + 10 × rang` à `29 + 10 × rang`, où le rang vaut a = 0 … z = 25 (J14b 30–39,
J14c 40–49, J14d 50–59, …, J14z 270–279).

**Fichiers de contrat** : `update.proto` (créé par J14b ; sections `// J14b`, `// J14f`) ; `vault.proto` (J14i ;
`// J14i`, `// J14l`) ; `diagnostics.proto` (J14e ; `// J14e`). Les autres plans ajoutent une section `// J14x` à la
fin du fichier de leur jalon d'origine (spec §5.31).

**Capacités** (spec §3) : `update.v1` J14b (`CAP_UPDATE`), `settings.registry.v1` J14c (`CAP_SETTINGS_REGISTRY`),
`import.orca.v2` J14d (`CAP_IMPORT_ORCA_V2`), `diagnostics.v1` J14e, `lifecycle.v1` J14f, `vault.v1` J14i, `wsl.v1`
J14j, `agents.extra.v1` J14k, `forges.extra.v1` J14n, `projects.multi.v1` J14o, `profiles.v1` et `policy.v1` J14p,
`browser.import.v1` et `shares.v1` J14q, `connectors.extra.v1` J14r, `voice.v1` J14s, `power.v1` J14t, `lsp.v1` J14x,
`web.v1` et `mcp.http.v1` J14z. J14l et J14m n'en ont pas : leurs requêtes suivent `agents.extra.v1` et la capacité
des fichiers de J9.

**Codes d'erreur** (chaînes de `Error.code`). Chaque plan propriétaire les ajoute à `exit_for` de
`crates/nyris-cli/src/output.rs` (J8a) ; sortie 1 sauf mention :
- J14a : `net_host_refused`, `update_signature`, `update_checksum`, `update_os_signature`, `update_stale`,
  `update_manifest` ;
- J14b : `update_unavailable`, `update_offline`, `update_in_progress`, `update_protocol_hold`, `update_no_previous`,
  `update_schema_newer`, `update_os_too_old`, `update_local_refused`, `update_bundle_unwritable`, `update_blocked` ;
- J14c : `theme_refused`, `vsix_refused`, `accent_contrast` ;
- J14d : `import_partial`, `import_needs_app` ;
- J14e : `crash_not_found`, `trace_not_found`, `bundle_unwritable`, `network_test_failed` ;
- J14f : `deep_link_invalid`, `deep_link_unknown_path`, `open_target_refused`, `uninstall_partial`, `path_link_failed` ;
- J14g, J14h : aucun ;
- J14i : `vault_unavailable`, `vault_locked`, `vault_app_only`, `vault_not_found`, `vault_name_invalid`,
  `vault_value_too_large`, `vault_test_unsupported`, `hw_key_unavailable`, `acl_repair_failed`, `key_rotate_refused` ;
- J14j : `wsl_unavailable`, `wsl_distro_unknown`, `wsl_version_1`, `wsl_stopped`, `toast_unavailable` ;
- J14k : `usage_source_invalid`, `usage_source_refused`, `foreign_store_busy`, `handoff_target_missing`,
  `endpoint_shape_changed` ;
- J14l : `env_literal_secret`, `env_name_invalid`, `secret_request_expired`, `op_missing`, `claude_keychain_denied`,
  `agent_cli_update_unknown`, `state_rules_invalid` ;
- J14m : `replace_stale`, `charset_unsupported` ;
- J14n : `forge_token_missing`, `forge_unsupported`, `oauth_timeout`, `oauth_state_mismatch`, `rebase_in_progress`,
  `patch_not_applicable`, `attachment_too_large` ;
- J14o : `member_not_repo`, `task_folder_partial`, `sparse_unsupported`, `include_outside_repo`,
  `setup_import_unsafe` ;
- J14p : `profile_name_invalid`, `profile_exists`, `profile_mismatch`, `profile_in_use`, `snapshot_unknown`,
  `policy_locked`, `policy_file_unsafe`, `proxy_pac_unavailable`, `proxy_unreachable`, `ca_invalid`,
  `mcp_server_unknown` ;
- les autres plans arrêtent les leurs à leur tâche 1 et les ajoutent ici par amendement.

Réutilisés : `confirmation_required` (3, J8a), `human_required` (J11a1), `capability_missing` (J8a), `orca_not_found`,
`orca_busy`, `orca_unreadable` (J3), `net_too_large`, `net_failed`, `net_redirect_refused` (J12h).

**Portées** (`(nyris.scope)` de J11a1, posée par chaque plan sur chacune de ses variantes) :
- lectures → `SCOPE_READ` ;
- gestes qui posent, défont ou retirent quelque chose sur la machine (installer, revenir en arrière, importer, changer
  de canal) → `SCOPE_HUMAN_GESTURE` ;
- **désinstaller et écrire un secret** → `SCOPE_LOCAL_ONLY`, et le bras exige en plus le geste humain **local**
  (`confirm::human_gesture` sur une connexion locale ; `VaultSet` exige aussi l'app locale, par le genre effectif
  `Desktop` de J8a T4, jamais par le seul `Hello`).
  `human_gesture` de J11a1 est vrai pour une machine de bureau liée, qui ne doit ni désinstaller Nyris ni écrire dans
  le coffre d'une autre machine (amendement de J14f et J14i, 2026-12-25) ;
- réglages de sécurité et lecture des données d'un autre logiciel de la machine (Orca, Conductor, et pour J14k et
  J14l : jetons et bases des autres agents, élément de trousseau de Claude Code, magasins étrangers) →
  `SCOPE_LOCAL_ONLY`.

La tâche 1 de chaque plan ajoute une ligne par variante neuve au test `sensitive_requests_classified` (J11a1), et lance
`every_request_has_explicit_scope`.

**Règles de la table** (celles de J8a à J13a) :
- Un plan qui manque de place dans son bloc s'arrête et le signale ; il ne déborde jamais.
- Si un plan amont a pris l'un de ces numéros, la tâche 1 du plan renumérote dans son bloc et met à jour **cette**
  table avant tout le reste.
- **À la fusion de deux plans parallèles** (J14c ∥ J14e, J14d ∥ J14f, J14i avec chaque plan de la chaîne qui fusionne
  près de lui, puis les paires de parité), le second fusionné
  garde les lignes des deux dans les fichiers suivants :
  - `daemon.proto`, `cli.proto`, `crates/nyris-cli/src/main.rs`, `crates/nyris-cli/src/output.rs` (`exit_for`) ;
  - `server.rs` (`CAPABILITIES`, `dispatch`, `mutates`), `crates/nyris-daemon/src/db.rs` (`MIGRATIONS`) ;
  - `commands.rs` et `keymap/defaults.rs`, et les décomptes de `every_command_is_wired` ;
  - `settings_window/mod.rs` et `settings_registry.rs` (J14c) ;
  - `status_bar.rs`, les `members` du `Cargo.toml` racine, `.github/workflows/{ci.yml,release.yml}` ;
  - `THIRD_PARTY_NOTICES.md` (régénéré, T11), `docs/features.md`.

> **Amendement (pré-vol J14, C8)** : la table suit les plans. Ligne **J14v** : `Request` 832…833
> (`live_activity_register`, `apns_relay`), champ 640 (`NotifyRegister.apns`), migration `0028_live_activities.sql`,
> prises dans la queue libre. Ligne **« Libre après J14 »** : `Request` **834**, `Response` 400, `Event` 157,
> `AppCommand` 42, `ProjectSettings` / `…Set` 40 / 29, migration **`0029`**, champs **641**. La réserve `0023` de J14j
> est prise par `0023_wsl_hosts.sql`. Capacités : `notify.apns.v1` (J14v) s'ajoute. Codes : ceux de J14q à J14z sont
> ceux de la section « Numéros » de chaque plan ; `oauth_timeout` et `oauth_state_mismatch` appartiennent à J14n, J14r
> les reprend sans ligne de plus dans `exit_for`. Cette ligne fait foi sur les deux tableaux ci-dessus.
>
> **Amendement (pré-vol J14, C1)** : toute variante de `Request` ajoutée par un plan de J14 entre dans
> `crates/nyris-cli/src/coverage.rs` dans le commit qui l'ajoute (test `cli_covers_requests` de J13h T8) : `VERB_OF`
> si le verbe existe, sinon `APP_ONLY` avec la raison « verbe : J14x T<n> » recopiée dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne ; la dernière tâche de chaque
> plan vérifie qu'aucune raison « verbe : J14x » ne reste.
>
> **Amendement (pré-vol J14, C2)** : une seule table de portées : `sensitive_requests_classified`. Un test
> `j14x_requests_classified` d'un plan n'est que le filtre `cargo test` de ses lignes ; chaque tâche qui ajoute une
> variante lance aussi `every_request_has_explicit_scope`.
>
> **Amendement (pré-vol J14, C19)** : la tâche qui ajoute une clé de `settings.json` ou de `daemon_settings` l'ajoute
> à `known_keys()` ou à `DAEMON_SETTING_KEYS` et lui donne une entrée (`registry.rs` ou `DAEMON_ENTRIES` de J14c :
> page, mots-clés français et anglais) dans le même commit ; une clé qu'une organisation doit pouvoir verrouiller
> (sécurité, réseau, accès distant) entre aussi dans `docs/policy-schema.json` une fois J14p fusionné.
>
> **Amendement (pré-vol J14, C21)** : la règle « le second fusionné garde les lignes des deux » couvre aussi
> `crates/nyris-cli/src/coverage.rs`, `crates/nyris-cli/tests/app_only.txt`, la table `sensitive_requests_classified`,
> `known_keys()`, `DAEMON_SETTING_KEYS` et `registry.rs`, `docs/policy-schema.json`, `[workspace.dependencies]`,
> `docs/ux-pass.md` et la liste `skip_debug` de `build.rs`. `THIRD_PARTY_NOTICES.md` est régénéré par l'outil de T11
> après la fusion, jamais fusionné à la main.

## Amendements aux plans amont (portés par J14a)

- **J11i** (spec §8.5) : le manifeste signé fait foi.
  - `ssh/manifest.rs` ne vérifie plus `SHA256SUMS` seul : il lit `nyris-release.json` de la version demandée par
    `release::verify`, prend le paquet `server-tar` de la plateforme et compare sa somme.
  - `SHA256SUMS` reste publié pour les humains, signé sous l'usage `sums`.
  - `crates/nyris-daemon/keys/release-p256.pub` devient `crates/nyris-runtime/keys/release-stable-p256.pub`.
  - `server-release.yml` est absorbé par `release.yml` (T9).
- **J12h** : `CurlCall` gagne `out` (stdout ou fichier, reprise). `Usage` gagne `Update`, `OpenVsx` et `Openh264`, avec
  une liste d'hôtes par usage. Les usages de J12h ne changent pas, et leurs tests restent verts sans changement
  d'attendu (T2).
- **J6c** : `scripts/macos-dev-app.sh` gagne `--version <v>` et `--no-sign`, et prend son `Info.plist` dans
  `packaging/macos/Info.plist.in` : une seule source pour le paquet de développement et celui de publication (T3).
- **J6a** : sous Windows, `hook_binary()` rend `<racine>\bin\nyris.exe` (lanceur stable lu dans
  `HKCU\Software\Nyris\InstallDir`), jamais un chemin sous `app-<version>\` (T5 ; spec §5.3, question 9).
- **J12k** : `openh264` passe de la feature de compilation des sources à `libloading`. La bibliothèque est celle de
  Cisco, téléchargée après accord (T11 ; spec §5.3, décision 12).

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J14a. **Les plans J14b à J14z les reprennent toutes.**

**Sécurité de la sortie**
- « une mise à jour posée sans que sa signature, sa somme et la signature du système aient été vérifiées ; une version
  plus ancienne posée sans geste humain » : anti-objectifs.
- « une clé de signature dans le dépôt, un journal ou un poste de développement ; une clé privée de publication hors
  des secrets de la CI (la clé de secours, hors ligne, exceptée) » : anti-objectifs. Aucun implémenteur ne génère une
  clé de publication. Les clés réelles sont générées par le propriétaire, hors ligne, avec `packaging/release/new-key.sh`
  (T9) ; leurs fichiers `.pub` sont seuls commités.
- Quatre clés P-256 aux rôles séparés : « clé Stable : signe les manifestes Stable et RC ; privée seulement dans
  l'environnement protégé à validation manuelle » ; « clé Nightly : signe les Nightly, dans l'environnement automatique ;
  le client ne l'accepte que pour `channel == nightly` » ; « clé de fraîcheur […] la voler permet un gel, jamais une
  pose » ; « clé de secours : hors ligne chez le propriétaire, ne signe que les rotations ».
- « Les identités de signature du système (Developer ID, clé d'API de notarisation, accès Authenticode, certificat
  auto-signé) ne vivent que dans l'environnement protégé ; les Nightly sont signées ad hoc (plancher `signing` refusé
  par Stable et RC). Toutes les actions tierces des flux sont épinglées par SHA. »
- Séparation par usage : « la signature porte sur `nyris-release/v1\0<usage>\0` suivi des octets du fichier, où
  `<usage>` vaut `manifest`, `freshness`, `sums` ou `rotation` ».
- **Chemins A et B, décision du propriétaire en attente.** « Chaque étape de signature d'Apple ou de Windows s'active
  quand ses secrets existent, sinon la CI signe ad hoc et le manifeste le dit. » Le chemin est choisi par les
  **variables** d'environnement de GitHub (`NYRIS_SIGNING_MACOS`, `NYRIS_SIGNING_WINDOWS`, publiques) ; les **secrets**
  rendent la signature possible. Une variable qui annonce un chemin sans le secret qui le permet fait échouer la
  publication : jamais un binaire qui se dit `developer-id` sans l'être.
- « Une fois le chemin A en service, l'équipe Apple et le sujet Authenticode sont compilés dans les binaires et un
  paquet moins signé est refusé par le programme de mise à jour (jamais de retour de A vers B). »
- Le dépôt est public : « aucun identifiant d'équipe, nom de certificat, adresse ni compte » n'est écrit dans le dépôt.
  Ces valeurs arrivent à la compilation par les variables de la CI (`option_env!`).

**Réseau** : toute sortie du démon passe par `net::fetch` (J12h) ou l'appel `curl` gardé de J10. « J14 ajoute à
`net::fetch` un mode téléchargement (fichier écrit sur disque, `--max-filesize` et `--max-time` par usage, reprise par
`-C -`) et une liste d'hôtes par usage. Aucun crate HTTP. »

**Licences** : « la publication échoue si un crate porte une licence hors liste (MIT, Apache-2.0, BSD, ISC, Zlib,
0BSD, Unicode, MPL-2.0 non modifiée) » ; aucun crate ni paquet npm GPL, LGPL ou AGPL. Valeurs et formes d'Orca
créditées dans `THIRD_PARTY_NOTICES.md`. `conpty.dll` et `OpenConsole.exe` : dépôt Windows Terminal de Microsoft (MIT),
notice incluse.

**Textes** : interface et CLI en français ; messages du démon en anglais (convention) ; documentation d'installation en
français. Direction Atelier, un seul accent ambre `#e0a458` (jetons de J1, jamais une couleur écrite en dur ; J14a n'a
pas d'écran).

**Machine et tests**
- Tout processus long sous `nice -n 10` ; `cargo … -j 3` ; tests `-- --test-threads=3` ; au plus deux agents lourds.
  Aucun implémenteur ne lance `nyris-app` ni `Nyris.app`. Aucun processus laissé derrière soi. `uptime` avant une
  construction neuve.
- Avant tout test du démon : `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` (le pty-host d'abord).
  Tests au démon réel avec `NYRIS_REQUIRE_DAEMON_TESTS=1`, `HOME` et `NYRIS_HOME` temporaires ; faux `curl` de J12h.
- **Paquets Windows et Linux, notarisation, certificats et trousseaux : en CI seulement** (spec §3, « le Mac ne
  construit que le `.app` pour l'essai à la main »). Aucune étape locale ne crée, n'ouvre ni ne modifie un trousseau ou
  un magasin de certificats ; aucune ne lance `security`, `xcrun notarytool` ni `signtool`.
- Aucune commande réseau dans les tests, hors de la boucle locale.
- Portes par tâche : `cargo fmt --all` ; `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` ;
  démon touché : `nice -n 10 cargo clippy -j 3 -p nyris-daemon --target x86_64-pc-windows-msvc --all-targets -- -D
  warnings` ; scripts : `sh -n` et `shellcheck` s'il est installé.
- Commits : `git add <fichiers>` puis `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit --
  <fichiers>`, message en français ; jamais `git add -A`.
- Aucun code GPL lu ; Orca seulement dans son clone MIT ; jamais `~/Library/Application Support/orca`, `~/.claude`,
  `~/.codex`, `~/.ssh`, un trousseau ni un identifiant.

## Review Focus

1. **Une signature valide présentée pour un autre usage ou un autre canal.** Une signature d'un `SHA256SUMS` présentée
   comme celle d'un manifeste, un manifeste `channel: stable` signé par la clé Nightly, une rotation signée par la clé
   Stable, une clé révoquée compilée : refus dans tous les cas, `update_signature`. → T1 (`usage_is_bound`,
   `nightly_key_never_stable`, `rotation_needs_rescue`, `revoked_key_refused`).
2. **Un binaire publié qui porte les clés de test, une clé vide ou une identité qu'il n'a pas.** Feature
   `release-test-keys` oubliée, fichier `.pub` de 0 octet, variable `NYRIS_SIGNING_MACOS=developer-id` sans le secret
   Developer ID : la publication échoue avant `gh release`. → T9 (`check_binary_rejects_test_keys`,
   `check_binary_rejects_empty_key`, `signing_mismatch_fails`).
3. **Un téléchargement qui sort de sa route.** Redirection vers un hôte hors liste, chemin GitHub d'un autre dépôt,
   fichier plus gros que prévu, reprise d'un `.part` laissé par un autre fichier : refus ou fichier supprimé, jamais un
   octet hors du dossier visé. → T2 (`update_host_refused`, `update_path_prefix_enforced`, `download_size_capped`,
   `part_file_removed_on_error`).
4. **Le lanceur et la CLI Windows face à une entrée hostile.** Un fichier `current` réécrit en `..\..\x` ; des
   arguments avec espaces, guillemets, `%PATH%`, `&|<>^` ou une barre oblique inverse finale : le lanceur refuse le nom,
   la CLI reçoit chaque argument tel quel, sans `cmd`. → T5 (`current_name_validated`, `shim_args_roundtrip`).
5. **Un flux de CI qui laisse fuir un secret.** Un secret de l'environnement protégé lu par un travail Nightly ou de
   pull request, une action tierce non épinglée : le contrôle des flux échoue. → T9 (`check-workflows.sh` :
   `secrets_only_in_protected_jobs`, `actions_pinned_by_sha`).

---

### Task 1 : contrat de publication dans `nyris-runtime` (seule)

> **Amendement (pré-vol J14, C9)** : usage de signature `mobile-version` ajouté à `manifest`, `freshness`, `sums`,
> `rotation` (code écrit par J14u T1 dans `nyris-runtime`). Il n'est signé que par l'environnement protégé de ce dépôt
> : flux `.github/workflows/mobile-version.yml` (environnement `release-stable`, validation manuelle,
> `workflow_dispatch` avec `platform` et `tag`) posé par J14u T1, qui publie `mobile/<platform>.json` et sa signature
> sur les Pages du projet (T8). Aucune clé Stable dans un dépôt d'app.

**Files :**
- Create `crates/nyris-runtime/src/release/{mod.rs,version.rs,keys.rs,verify.rs}` ;
- Create `crates/nyris-runtime/keys/{release-stable-p256.pub,release-nightly-p256.pub,release-freshness-p256.pub,release-rescue-p256.pub}` ;
- Create `crates/nyris-runtime/keys/test/{stable,nightly,freshness,rescue}.{pub,pk8}` et
  `crates/nyris-runtime/keys/test/README.md` (« clés de test, jamais de confiance hors de la feature
  `release-test-keys` ») ;
- Modify `crates/nyris-runtime/{Cargo.toml,src/lib.rs}` ;
- Test : `#[cfg(test)]` de `version.rs` et `verify.rs`.

**Interfaces :**
- Consumes : `ring::signature::{UnparsedPublicKey, ECDSA_P256_SHA256_ASN1}`, `sha2`, `serde`, `semver`.
- Produces (tout `pub` sous `nyris_runtime::release`) :
  - `version.rs` :
    - `Version` enveloppe un `semver::Version`, avec `FromStr` et `Display`. Formes admises :
      `MAJEUR.MINEUR.CORRECTIF`, `…-rc.N`, `…-nightly.AAAAMMJJ` ; toute autre forme est refusée (`build` et autres
      pré-versions compris). L'ordre est celui de semver : `1.2.0-nightly.20270101 < 1.2.0-rc.1 < 1.2.0`.
    - `pub fn current() -> Version` lit `env!("CARGO_PKG_VERSION")` du workspace, que la CI règle depuis l'étiquette
      (T9).
  - `mod.rs` (types serde, `snake_case`, `#[serde(rename_all = "kebab-case")]` pour les énumérations) :
    - `pub const RELEASE_REPO: &str` : `<propriétaire>/<nom>` du dépôt GitHub, lu par l'implémenteur dans `git remote
      get-url origin`.
    - Énumérations :
      - `Channel { Stable, Rc, Nightly }` ;
      - `Platform { Macos, Windows, Linux }` ;
      - `Arch { X86_64, Aarch64, Universal }` ;
      - `Kind { Dmg, Zip, Exe, Appimage, Deb, Rpm, ServerTar }` ;
      - `Signing { DeveloperId, Selfsigned, Adhoc, Authenticode, None }` ;
      - `Usage { Manifest, Freshness, Sums, Rotation }`, avec `as_str()`.
    - `impl Signing { pub fn rank(self, p: Platform) -> Option<u8> }` : macOS `adhoc` 0 < `selfsigned` 1 <
      `developer-id` 2 ; Windows `none` 0 < `authenticode` 1 ; Linux `none` 0. Une valeur d'un autre OS rend `None`
      (refus).
    - `Artifact { name: String, platform: Platform, arch: Arch, kind: Kind, size: u64, sha256: String, signing:
      Signing }`.
    - `MinOs { macos: String, windows: String, linux_glibc: String }`.
    - `Notes { name: String, size: u64, sha256: String }`.
    - `Manifest { schema: u32, version: String, channel: Channel, published_at: i64, expires_at: i64, notes_url:
      String, notes: Notes, min_os: MinOs, min_safe_version: Option<String>, security: bool, pty_protocol: u32,
      min_pty_protocol: u32, db_schema: u32, reads_newer_schema: bool, artifacts: Vec<Artifact> }`.
    - `Freshness { schema: u32, channel: Channel, version: String, manifest_sha256: String, expires_at: i64 }`.
    - `KeysFile { schema: u32, seq: u64, stable: Vec<String>, nightly: Vec<String>, freshness: Vec<String>, revoked:
      Vec<String> }`. Les clés sont des points SEC1 non compressés de 65 octets en base64 standard ; `revoked` est la
      liste des empreintes SHA-256 hexadécimales des clés retirées.
    - Champs inconnus **tolérés** (aucun `deny_unknown_fields`). Règle écrite en tête du fichier : « un champ qui
      touche la sécurité fait monter `schema` ; un client refuse un `schema` qu'il ne connaît pas ».
    - Constantes : `MANIFEST_MAX: usize = 64 * 1024`, `ARTIFACT_MAX: u64 = 400 * 1024 * 1024`, `MANIFEST_TTL_S: i64 =
      120 * 86_400`, `FRESHNESS_TTL_S: i64 = 14 * 86_400`.
  - `keys.rs` :
    - `pub struct KeySet { pub stable: Vec<Vec<u8>>, pub nightly: Vec<Vec<u8>>, pub freshness: Vec<Vec<u8>>, pub
      rescue: Vec<Vec<u8>> }`.
    - `pub fn compiled() -> KeySet` :
      - sans la feature : `include_bytes!` des quatre `release-*-p256.pub` ; un fichier de 0 octet donne une liste
        vide (clé pas encore générée) ;
      - sous `#[cfg(feature = "release-test-keys")]` : les quatre `keys/test/*.pub`.
    - `pub fn key_id(key: &[u8]) -> String` (SHA-256 hexadécimal).
    - `pub const REVOKED: &[&str] = &[];` : empreintes compilées ; chaque publication y ajoute les clés révoquées.
    - `pub fn keys_for(c: Channel, k: &KeySet) -> &[Vec<u8>]` : Stable et RC → `stable` ; Nightly → `nightly`.
    - Identité du système et plancher, tous compilés depuis la CI :
      - `pub const APPLE_TEAM_ID: Option<&str> = option_env!("NYRIS_APPLE_TEAM_ID");` ;
      - `AUTHENTICODE_SUBJECT` (`NYRIS_AUTHENTICODE_SUBJECT`) ;
      - `SELFSIGNED_LEAF_SHA256` (`NYRIS_SELFSIGNED_LEAF_SHA256`) ;
      - `pub fn build_signing(p: Platform) -> Signing` : lit `NYRIS_SIGNING_MACOS` et `NYRIS_SIGNING_WINDOWS` par
        `option_env!` ; défaut `Adhoc` sous macOS, `None` ailleurs.
  - `verify.rs` :
    - `pub fn signed_message(u: Usage, bytes: &[u8]) -> Vec<u8>` : `b"nyris-release/v1\0" ++ u.as_str() ++ b"\0" ++
      bytes`.
    - `pub fn verify_signature(u: Usage, bytes: &[u8], sig_der: &[u8], keys: &[Vec<u8>], revoked: &[String]) ->
      Result<(), ReleaseError>`. Les clés dont l'empreinte est dans `REVOKED` ou `revoked` sont écartées avant
      l'essai ; aucune clé restante → `ReleaseError::Signature`.
    - `pub fn parse_manifest(bytes: &[u8]) -> Result<Manifest, ReleaseError>`. Elle vérifie :
      - taille ≤ `MANIFEST_MAX`, `schema == 1` et `version` analysable ;
      - chaque `sha256` fait 64 caractères hexadécimaux en minuscules ;
      - chaque `size` est entre 1 et `ARTIFACT_MAX` ;
      - chaque `name` vaut `[A-Za-z0-9._+-]{1,128}`, sans `..` ;
      - les paires `(platform, arch, kind)` sont uniques.
    - `pub fn parse_freshness(bytes)` et `pub fn parse_keys(bytes)` font les mêmes contrôles de forme.
    - `pub fn verify_rotation(bytes: &[u8], sig: &[u8], rescue: &[Vec<u8>]) -> Result<KeysFile, ReleaseError>` :
      usage `Rotation`, **clés de secours seules**.
    - `pub fn parse_sums(bytes: &[u8]) -> Result<Vec<(String, String)>, ReleaseError>` : lignes `<sha256>  <nom>`.
    - `pub enum ReleaseError { Signature(String), Checksum(String), OsSignature(String), Stale(String),
      Manifest(String) }` (`thiserror`), avec `pub fn code(&self) -> &'static str` : `update_signature`,
      `update_checksum`, `update_os_signature`, `update_stale`, `update_manifest`.
  - `Cargo.toml` : `ring = "0.17"`, `serde` (derive), `semver = "1"`, `base64 = "0.22"` ; `[features]
    release-test-keys = []`.
- [ ] **Step 0 : amont présent.**
  - `crates/nyris-daemon/src/net/curl.rs`, `crates/nyris-daemon/src/ssh/manifest.rs` et `scripts/macos-dev-app.sh`
    existent (sinon arrêt : J12h, J11i ou J6c manque).
  - `crates/nyris-daemon/keys/release-p256.pub` existe : il devient `release-stable-p256.pub` par `git mv`. Sinon le
    fichier Stable est créé vide.
  - Les trois autres fichiers réels sont créés vides : le propriétaire les remplit en T9.
  - Relire la colonne « Libre après J13 » de J13a. Un écart avec la table ci-dessus arrête la tâche (pré-vol à
    refaire).
- [ ] **Step 1 : clés de test.** Avec `openssl` : `openssl ecparam -name prime256v1 -genkey -noout | openssl pkcs8
  -topk8 -nocrypt -outform DER > keys/test/<rôle>.pk8`. Le `.pub` est le point non compressé de 65 octets
  (`openssl pkey -inform DER -in <rôle>.pk8 -pubout -outform DER | tail -c 65`). Ce sont des clés de test, commitées
  ouvertement ; aucune clé réelle n'est générée ici.
- [ ] **Step 2 : tests rouges.** Les signatures de test sont faites dans le test par `ring` (`EcdsaKeyPair::from_pkcs8`
  sur les `.pk8`) :
  - `version_order` : `1.2.0-nightly.20270101 < 1.2.0-rc.1 < 1.2.0-rc.2 < 1.2.0 < 1.2.1` ;
  - `version_forms` : `1.2` et `1.2.0-beta.1` refusés ;
  - `usage_is_bound` : un `SHA256SUMS` signé sous `Sums` et présenté comme `Manifest` → `Signature` ;
  - `nightly_key_never_stable` : `keys_for(Stable, …)` ne contient pas la clé Nightly ;
  - `rotation_needs_rescue` : un `keys.json` signé par la clé Stable → refus ; signé par la clé de secours → `Ok` ;
  - `revoked_key_refused` : la clé de test Stable mise dans `revoked` → `Signature` ;
  - `manifest_bounds` : 64 Kio + 1, `schema: 2`, une somme de 63 caractères, un nom `../x`, une taille 0 ou au-delà
    du plafond, un doublon `(platform, arch, kind)` → `Manifest` chacun ;
  - `signing_rank` : `developer-id` > `adhoc` sous macOS ; `authenticode` présenté pour macOS → `None` ;
  - `unknown_field_tolerated` : un champ `futur` ajouté au manifeste → `Ok` ;
  - `empty_key_file_means_no_key` : `compiled()` hors feature sur des fichiers vides → listes vides, et toute
    vérification rend `Signature`.
- [ ] **Step 3 :** `nice -n 10 cargo test -j 3 -p nyris-runtime --features release-test-keys -- --test-threads=3
  release::` → FAIL.
- [ ] **Step 4 :** implémenter les quatre fichiers.
- [ ] **Step 5 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 6 :** commit « publication : manifeste, fraîcheur, rotation, clés compilées ».

### Task 2 : `net::fetch` — mode téléchargement, reprise, hôtes par usage (seule)

**Files :** Modify `crates/nyris-daemon/src/net/{curl.rs,mod.rs}`, `crates/nyris-cli/src/output.rs` ; Test :
`#[cfg(test)]` de `curl.rs` et `net/mod.rs` (faux `curl` de J12h).

**Interfaces :**
- Consumes : `CurlCall`, `args`, `run`, `CurlOut` (J12h T1) ; `check_url`, `pick`, `Target` (`net/guard.rs`) ;
  `log::append` ; `release::RELEASE_REPO` (T1).
- Produces :
  - `net/curl.rs` :
    - `pub(crate) enum Out<'a> { Stdout, File { path: &'a Path, resume: bool } }` ; `CurlCall` gagne `pub out:
      Out<'a>`, et les appels existants passent `Out::Stdout`.
    - `args` : avec `File`, `-o <path>` remplace `-o -` ; `-C -` est ajouté si `resume` ; `-w "%{json}"` (seul sur
      stdout). L'ordre de J12h est gardé pour le reste.
    - `run` : avec `File`, stdout ne porte que la ligne `%{json}` ; `CurlOut.body` est vide.
  - `net/mod.rs` :
    - `Usage` gagne `Update`, `OpenVsx` et `Openh264` (noms de journal `update`, `openvsx`, `openh264`).
    - `pub(crate) fn host_allowed(usage: &Usage, host: &str, path: &str) -> Result<(), v1::Error>` ; refus →
      `net_host_refused` « host refused for usage <u>: <hôte> ». Règles, une liste fermée par usage :
      - `Update` : `github.com` avec un chemin qui commence par `/<RELEASE_REPO>/releases/download/`, plus les hôtes de
        stockage vers lesquels GitHub redirige (liste du Step 0), tout chemin ;
      - `OpenVsx` : `open-vsx.org` et son hôte de stockage (Step 0) ;
      - `Openh264` : `ciscobinary.openh264.org` ;
      - les usages de J12h n'ont pas de liste (comportement inchangé).
    - `fetch` appelle `host_allowed` sur l'URL de départ **et sur chaque redirection**, en plus de `Redirects`.
    - `pub(crate) struct DownloadReq { pub url: Url, pub usage: Usage, pub dest: PathBuf, pub max_bytes: u64, pub
      max_time_s: u32 }`.
    - `pub(crate) struct Downloaded { pub bytes: u64, pub final_host: String }`.
    - `pub(crate) async fn download(state: &State, req: DownloadReq) -> Result<Downloaded, v1::Error>`. Déroulé :
      1. même garde que `fetch` (`check_url`, résolution par le démon, `pick`, `--resolve` épinglé, `--noproxy '*'`,
         `Redirects::Follow` limité par `host_allowed`, 3 redirections au plus, chacune revérifiée) ;
      2. écriture dans `<dest>.part`, reprise par `-C -` si le `.part` existe ;
      3. si la taille finale dépasse `max_bytes`, `.part` est supprimé → `net_too_large` ;
      4. un statut 416 sur une reprise supprime le `.part` et repart de zéro, une seule fois ;
      5. statut ≥ 400, ou toute autre erreur : `.part` gardé pour la reprise, sauf dépassement de taille ;
      6. succès : `rename(.part → dest)`.
      Le dossier de `dest` doit exister ; l'appelant le crée en 0700. Une ligne de `net_log` par appel (hôte, usage,
      statut, taille), jamais l'URL.
  - `output.rs` : `net_host_refused` → 1.
- [ ] **Step 0 : hôtes de redirection.**
  - Relever, dans la documentation publique de GitHub, les hôtes de stockage des fichiers de publication.
    Candidats : `objects.githubusercontent.com`, `release-assets.githubusercontent.com`.
  - Relever de même l'hôte de stockage d'OpenVSX.
  - Écrire chaque hôte en commentaire avec sa source. Aucun `curl` réel.
- [ ] **Step 1 : tests rouges** (faux `curl` de J12h, qui écrit le fichier demandé par `-o`) :
  - `args_download_order` (golden : `-o`, `-C -`, `-w`) ;
  - `download_writes_file_and_resumes` : le premier appel s'arrête en cours de route, le second porte `-C -`, et le
    fichier final est entier ;
  - `download_size_capped` : `max_bytes + 1` → `net_too_large`, ni `.part` ni `dest` ;
  - `update_host_refused` : redirection vers `evil.example` → `net_host_refused`, aucun fichier ;
  - `update_path_prefix_enforced` : `github.com/autre/depot/releases/download/…` → refus ;
  - `part_file_removed_on_error` : 416 → `.part` supprimé, un seul nouvel essai ;
  - `older_usages_unchanged` : les tests de J12h, sans changement d'attendu ;
  - `net_log_no_url` : la ligne `update` n'a ni chemin ni requête.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 net::` → FAIL sur les
  neufs.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « réseau : téléchargement avec reprise, hôtes par usage ».

### Task 3 : paquet macOS complet (universel, `Info.plist`, icônes, schéma, documents, droits)

**Files :** Create `packaging/macos/{build-app.sh,Info.plist.in,entitlements.plist}`,
`packaging/tests/check-macos-app.sh` ; Modify `scripts/macos-dev-app.sh` (J6c).

**Interfaces :**
- Consumes : `scripts/macos-dev-app.sh [--release] [--bin-dir <dir>] [--out <dir>]` (J6c) ; ses aides
  (`Contents/Helpers/*.app`, J12i et J13) ; `assets/brand/nyris.icns`.
- Produces :
  - `Info.plist.in` (jetons `@VERSION@`, `@SHORT@`, `@BUILD@`) :
    - identité : `CFBundleIdentifier` `dev.nyris.app` ; `CFBundleName` et `CFBundleDisplayName` `Nyris` ;
      `CFBundleExecutable` `nyris-app` ; `CFBundlePackageType` `APPL` ; `CFBundleIconFile` `nyris` ;
    - versions : `CFBundleShortVersionString` `@SHORT@` (`MAJ.MIN.CORR`) ; `CFBundleVersion` `@BUILD@`
      (`MAJ.MIN.CORR.<numéro de passage de la CI>`, croissant) ; `NyrisVersion` `@VERSION@` (version complète, lue par
      J14b pour « paquet remplacé sur le disque ») ;
    - système : `LSMinimumSystemVersion` `14.0` (Step 0) ; `NSHighResolutionCapable` vrai ;
      `LSApplicationCategoryType` `public.app-category.developer-tools` ;
    - `CFBundleURLTypes` : le schéma `nyris`, plus les entrées `http` et `https` déjà posées par J6c ;
    - `CFBundleDocumentTypes`, rôle `Viewer`, rang `Alternate` (jamais l'application par défaut) : dossiers
      (`public.folder`), et texte (`public.plain-text`, `public.source-code`, `public.json`, `net.daringfireball.markdown`) ;
    - descriptions d'accès (français) :
      - `NSLocalNetworkUsageDescription` « Nyris joint vos autres machines et votre téléphone sur le réseau local. » ;
      - `NSMicrophoneUsageDescription` « Nyris n'utilise le micro que pour la dictée, quand vous l'allumez. » ;
      - `NSAppleEventsUsageDescription`, seulement si le Step 0 trouve un usage des Apple Events.
  - `entitlements.plist` : dictionnaire vide pour `nyris-app`, `nyris-daemon`, `nyris-pty-host` et `nyris` (*hardened
    runtime* sans exception). Il gagne `com.apple.security.automation.apple-events` si le Step 0 le trouve. Jamais
    `disable-library-validation` ni `allow-jit`. J14s ajoute `com.apple.security.device.audio-input` par son plan. Les
    aides gardent les droits que J12i et J13 leur donnent.
  - `scripts/macos-dev-app.sh` :
    - gagne `--version <v>` (défaut : version du workspace) et `--no-sign` (pas de `codesign`, pour T4) ;
    - écrit son `Info.plist` depuis `Info.plist.in` par `sed` (`@BUILD@` = `@SHORT@.0` en local) ;
    - copie `assets/brand/nyris.icns` dans `Contents/Resources/nyris.icns`.
  - `build-app.sh --version <v> --arm64 <dossier> --x64 <dossier> --out <dossier> [--build <n>]` :
    1. `lipo -create` des quatre binaires et des exécutables des aides dans un dossier temporaire ;
    2. puis `scripts/macos-dev-app.sh --release --bin-dir <universel> --out <out> --version <v> --no-sign` ;
    3. `--single-arch <dossier>` remplace `--arm64`/`--x64` pour l'essai local.
  - `check-macos-app.sh <Nyris.app> [--single-arch]` sort 1 à la première faute. Il contrôle :
    - `plutil -lint` ;
    - chaque clé ci-dessus par `plutil -extract` ;
    - le schéma `nyris` déclaré ;
    - `Contents/Resources/nyris.icns` présent ;
    - `lipo -archs` = `x86_64 arm64` pour chaque binaire (sauf `--single-arch`) ;
    - chaque aide présente si son crate existe.
- [ ] **Step 0 : usages réels.**
  - `grep -rn "SCScreenshotManager\|SCStream" crates/` (macOS 14) fixe `LSMinimumSystemVersion` au plus haut minimum
    relevé : `14.0` si J12i s'en sert, sinon le minimum de gpui.
  - `grep -rn "NSAppleScript\|AEDesc\|osascript\|kAEOpen" crates/` décide les Apple Events.
  - Écrire les deux relevés en tête d'`Info.plist.in`.
- [ ] **Step 1 : test rouge.** `nice -n 10 scripts/macos-dev-app.sh --release --no-sign --out target/pkg-check` puis
  `packaging/tests/check-macos-app.sh target/pkg-check/Nyris.app --single-arch` → FAIL (schéma `nyris`, documents,
  icône, `NyrisVersion` absents).
- [ ] **Step 2 :** écrire `Info.plist.in`, `entitlements.plist` et `build-app.sh`, et modifier le script de J6c.
- [ ] **Step 3 :** mêmes commandes → PASS. Supprimer `target/pkg-check`. Le paquet n'est **pas** lancé.
- [ ] **Step 4 :** commit « paquet macOS : Info.plist complet, icône, schéma nyris, documents ».

### Task 4 : signature macOS (*hardened runtime*), notarisation et agrafage au chemin A, `.dmg`, archive de mise à jour (CI macOS)

**Files :** Create `packaging/macos/{sign.sh,notarize.sh,dmg.sh}`, `packaging/tests/check-macos-signed.sh` ; Modify
`.github/workflows/ci.yml`.

**Interfaces :**
- Consumes : `build-app.sh`, `entitlements.plist` (T3).
- Produces :
  - `sign.sh <Nyris.app> <developer-id|selfsigned|adhoc>` :
    - ordre de l'intérieur vers l'extérieur : exécutables des aides, chaque aide `.app`, puis
      `Contents/MacOS/{nyris-daemon,nyris-pty-host,nyris}`, puis le paquet (dont `nyris-app`) ;
    - `codesign --force --options runtime --entitlements <ent> --sign <identité>` ;
    - `--timestamp` pour `developer-id` et `selfsigned` ; ad hoc : `--sign -`, sans horodatage ;
    - identité lue dans `NYRIS_MACOS_IDENTITY`, posée par l'étape de trousseau de la CI (T9) ; jamais un nom en dur ;
    - après signature : `codesign --verify --deep --strict` et `codesign -dv` (le drapeau `runtime` doit y être).
      `developer-id` : `TeamIdentifier` égal à `NYRIS_APPLE_TEAM_ID`. `selfsigned` : SHA-256 du certificat feuille
      (`codesign -d --extract-certificates`, fichier `codesign0`) égal à `NYRIS_SELFSIGNED_LEAF_SHA256`.
  - `notarize.sh <fichier>` (chemin A seulement) : `xcrun notarytool submit --wait --key <p8> --key-id <id> --issuer
    <iss>`, avec les valeurs lues dans l'environnement protégé ; puis `xcrun stapler staple <fichier>` et `spctl
    --assess --type execute` (`.app`) ou `--type open --context context:primary-signature` (`.dmg`).
  - `dmg.sh <Nyris.app> <sortie.dmg>` : `hdiutil create -volname Nyris -srcfolder` d'un dossier qui tient
    `Nyris.app` et le lien `Applications → /Applications`, format `UDZO`.
  - **Ordre de publication** (question 11), écrit en tête de `sign.sh` :
    1. signer le `.app` ;
    2. chemin A : notariser le `.app` (par un `.zip` temporaire) et l'agrafer ;
    3. **ensuite** l'archive de mise à jour, `ditto -c -k --keepParent Nyris.app Nyris-<v>-macos.zip` ;
    4. `.dmg` ;
    5. chemin A : signer, notariser et agrafer le `.dmg`.
  - `check-macos-signed.sh <Nyris.app> <mode>` : contrôles d'après signature (ci-dessus) ; `adhoc` : `codesign -dv`
    montre `Signature=adhoc` et `runtime`.
  - `ci.yml`, travail `package-macos` (pull requests) : construction universelle, `sign.sh adhoc`,
    `check-macos-signed.sh adhoc`, `dmg.sh`, puis `hdiutil verify`. Aucun secret.
- [ ] **Step 1 : test rouge.** En local : `packaging/tests/check-macos-signed.sh target/pkg-check/Nyris.app adhoc` sur
  le paquet non signé de T3 (`--no-sign`) → FAIL.
- [ ] **Step 2 :** écrire les trois scripts et le travail de CI.
- [ ] **Step 3 :** en local, chemin ad hoc seulement : `nice -n 10 scripts/macos-dev-app.sh --release --no-sign --out
  target/pkg-check && packaging/macos/sign.sh target/pkg-check/Nyris.app adhoc && packaging/tests/check-macos-signed.sh
  target/pkg-check/Nyris.app adhoc` → PASS. Puis `packaging/macos/dmg.sh target/pkg-check/Nyris.app
  target/pkg-check/Nyris.dmg && hdiutil verify target/pkg-check/Nyris.dmg` → PASS. Supprimer `target/pkg-check`.
  `developer-id`, `selfsigned` et `notarize.sh` ne tournent qu'en CI (T13, T12).
- [ ] **Step 4 :** pousser la branche ; le travail `package-macos` de la pull request est vert.
- [ ] **Step 5 :** commit « paquet macOS : signature hardened runtime, notarisation au chemin A, dmg, archive ».

### Task 5 : installateur NSIS par utilisateur, lanceur stable, CLI dans le `PATH`, registre, ConPTY

**Files :**
- Create `crates/nyris-launcher/{Cargo.toml,src/lib.rs,src/bin/nyris-launcher.rs,src/bin/nyris-shim.rs}` ;
- Create `packaging/windows/{nyris.nsi,conpty.lock,fetch-conpty.ps1}`, `packaging/tests/check-windows-install.ps1` ;
- Modify le fichier qui définit `hook_binary()` (J6a : `grep -rn "fn hook_binary" crates/`),
  `.github/workflows/ci.yml` ;
- Test : `#[cfg(test)]` de `lib.rs`, `crates/nyris-launcher/tests/shim.rs` (Windows en CI).

**Interfaces :**
- Consumes : `nyris_runtime::Paths` ; `windows-sys` 0.61 (`Win32_System_Registry`, `Win32_UI_WindowsAndMessaging`,
  `Win32_UI_Shell`, `Win32_System_Com`, `Win32_UI_Shell_PropertiesSystem`, `Win32_Storage_FileSystem`).
- Produces :
  - **Disposition** sous `%LOCALAPPDATA%\Programs\Nyris\` :
    - `app-<version>\{nyris-app.exe,nyris-daemon.exe,nyris-pty-host.exe,nyris.exe}` ;
    - `app-<version>\conpty\{conpty.dll,OpenConsole.exe}` ;
    - `app-<version>\nyris-elevate.exe` **s'il a été construit** (J14j) ;
    - `Nyris.exe` (lanceur stable) ;
    - `bin\nyris.exe` (CLI) ;
    - `current` (texte : `app-<version>`).
  - `lib.rs` (pur, testé sur les trois OS) :
    - `pub fn valid_app_dir(name: &str) -> bool` : `^app-[0-9A-Za-z.+-]{1,40}$`, sans `..` ;
    - `pub fn read_current(root: &Path) -> io::Result<String>` (refuse un nom invalide) ;
    - `pub fn write_current(root: &Path, name: &str) -> io::Result<()>` : fichier temporaire, puis `MoveFileExW`
      `MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH` sous Windows, `rename` ailleurs ;
    - `pub fn path_with(path: &str, dir: &str) -> String` et `pub fn path_without(path: &str, dir: &str) -> String`
      (entrées séparées par `;`, comparaison sans casse, sans doublon) ;
    - `pub fn install_root() -> Option<PathBuf>` : lit `HKCU\Software\Nyris\InstallDir` sous Windows.
  - `nyris-launcher` (`Nyris.exe`, sous-système `windows`) :
    - sans argument de réglage : `read_current`, puis lance `<racine>\<current>\nyris-app.exe` avec ses arguments,
      détaché ; J14b y ajoute la santé de l'app ;
    - `--setup install <racine>` :
      - ajoute `<racine>\bin` au `Path` de `HKCU\Environment` par `path_with`, en `REG_EXPAND_SZ`, sans limite de
        longueur (jamais par NSIS, qui tronque à 1 024 caractères) ;
      - diffuse `WM_SETTINGCHANGE` (`"Environment"`, délai 5 s) ;
      - crée le raccourci du menu Démarrer `Nyris.lnk` avec `System.AppUserModel.ID` = `dev.nyris.app` (`IShellLinkW`
        et `IPropertyStore`) ;
    - `--setup uninstall <racine>` défait ces deux points ;
    - `--setup set-current <app-dir>` appelle `write_current` ;
    - `--setup aumid` imprime l'AppUserModelID du raccourci (contrôle).
  - `nyris-shim` (`bin\nyris.exe`, console) :
    - racine = dossier parent de son propre dossier, puis `read_current` ;
    - `std::process::Command::new(<racine>\<current>\nyris.exe).args(args_os().skip(1))`, flux hérités ; attend,
      puis sort avec le code de l'enfant ;
    - jamais `cmd`, jamais de `.cmd` (BatBadBut, question 9).
  - `hook_binary()` : sous Windows, `install_root()?.join("bin\\nyris.exe")` s'il existe, sinon l'ancienne règle.
    `NYRIS_CLI` vise donc le lanceur stable, jamais `app-<version>\` que le nettoyage supprime.
  - `nyris.nsi` :
    - installation : `RequestExecutionLevel user` ; `InstallDir "$LOCALAPPDATA\Programs\Nyris"` ; silencieux par `/S` ;
      `app-<version>\` écrit à côté des versions présentes, `current` basculé en dernier (`Nyris.exe --setup
      set-current`), version précédente gardée ;
    - `nyris-elevate.exe` copié et signé seulement s'il existe (`!if /FileExists`). J14j ajoute le crate, sans
      toucher ce script ;
    - registre, sous `HKCU` seulement :
      - schéma : `Software\Classes\nyris` (`URL Protocol`, `shell\open\command` = `"<racine>\Nyris.exe" "%1"`) ;
      - associations sans prise du défaut : `Software\Classes\Directory\shell\Nyris` « Ouvrir dans Nyris », et
        `OpenWithProgids` vers `Nyris.Text` pour `.txt`, `.md`, `.json`, `.toml`, `.yaml`, `.rs`, `.ts`, `.js`,
        `.py` ;
      - inscription « navigateur » facultative de J12 l. 527 : `Software\RegisteredApplications\Nyris` →
        `Software\Clients\StartMenuInternet\Nyris\Capabilities` (`URLAssociations` `http`/`https`,
        `FileAssociations` `.html`/`.htm` → `NyrisHTML`). L'utilisateur choisit dans les paramètres de Windows ;
      - `Software\Nyris\InstallDir` ;
      - `Software\Microsoft\Windows\CurrentVersion\Uninstall\Nyris` : `DisplayName`, `DisplayVersion`, `Publisher`,
        `UninstallString`, `QuietUninstallString`, `InstallLocation`, `NoModify`, `NoRepair`, `EstimatedSize` ;
    - appelle `Nyris.exe --setup install` ;
    - désinstallation : `--setup uninstall`, puis retire les clés et les fichiers qu'il a écrits ; ne touche jamais
      `%LOCALAPPDATA%\Nyris` (données ; plan de désinstallation de J14f).
  - `conpty.lock` : `package=Microsoft.Windows.Console.ConPTY`, `version=<v>`, `sha256=<nupkg>`.
  - `fetch-conpty.ps1` (CI) :
    - télécharge le `.nupkg` de `https://www.nuget.org/api/v2/package/<package>/<version>` et vérifie la somme ;
    - extrait `conpty.dll` et `OpenConsole.exe` de l'architecture voulue dans `app-<version>\conpty\` ;
    - garde la signature de Microsoft (jamais resignés).
  - `check-windows-install.ps1 <installateur>` :
    - installe en silence dans un dossier temporaire (`/S /D=<dossier>`) ;
    - contrôle la disposition, `current`, les clés du registre, `Path` qui contient `<racine>\bin`, `bin\nyris.exe
      --version` égal à la version, et `Nyris.exe --setup aumid` = `dev.nyris.app` ;
    - désinstalle, puis vérifie que le registre et `Path` sont nettoyés.
  - `ci.yml`, travail `package-windows` : `cargo build --release` des binaires et du lanceur, `fetch-conpty.ps1`,
    `makensis`, `check-windows-install.ps1`, sans signature.
- [ ] **Step 0 :**
  - relever la dernière version publiée de `Microsoft.Windows.Console.ConPTY` sur nuget.org, sa licence MIT et sa
    somme, et les chemins internes de `conpty.dll` et `OpenConsole.exe`. Écrire `conpty.lock` avec la source en
    commentaire ;
  - confirmer que `windows-sys` 0.61 expose `IShellLinkW` et `IPropertyStore` sous les features ci-dessus. Sinon,
    prendre le crate `windows` (déjà au lock, spec §3) pour ces deux interfaces.
- [ ] **Step 1 : tests rouges** :
  - `lib.rs` : `current_name_validated` (`app-1.2.0` admis ; `..\..\x`, `app-`, `app-a/b` et 41 caractères refusés) ;
  - `lib.rs` : `path_with_is_idempotent` ; `path_without_keeps_others` ; `path_long_value_untruncated` (8 000
    caractères) ;
  - `tests/shim.rs` (`#[cfg(windows)]`) : `shim_args_roundtrip`. Un faux `app-x\nyris.exe` (binaire de test qui écrit
    ses `args` en JSON) reçoit, inchangés, `a b`, `"q"`, `%PATH%`, `&|<>^`, `fin\`, une chaîne vide, un argument
    UTF-16 non ASCII ; le code de sortie de l'enfant (7) est rendu.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-launcher -- --test-threads=3` → FAIL.
- [ ] **Step 3 :** implémenter le crate, le script NSIS, `fetch-conpty.ps1`, le contrôle et le travail de CI ; modifier
  `hook_binary()`.
- [ ] **Step 4 :**
  - même commande → PASS ;
  - `nice -n 10 cargo clippy -j 3 -p nyris-launcher --target x86_64-pc-windows-msvc --all-targets -- -D warnings` ;
  - clippy Windows du démon ;
  - le travail `package-windows` de la pull request est vert (`shim_args_roundtrip` compris).
- [ ] **Step 5 :** commit « Windows : installateur NSIS par utilisateur, lanceur stable, nyris.exe, ConPTY livré ».

### Task 6 : Authenticode au chemin A (étape qui ne tourne qu'avec ses secrets), « Premier lancement » du chemin B

**Files :** Create `packaging/windows/sign.ps1`, `docs/release/README.md`, `docs/install/premier-lancement.md`,
`packaging/tests/check-docs.sh` ; Modify `README.md`, `packaging/windows/nyris.nsi` (`!uninstfinalize`).

**Interfaces :**
- Consumes : la disposition et `makensis` de T5.
- Produces :
  - `docs/release/README.md`, section « Signature Windows : comparaison » (spec §4). Les voies sont comparées sur leurs
    conditions du moment, relevées au Step 0 :
    - SignPath Foundation (programme gratuit pour projets libres) ;
    - certificat OV avec stockage en nuage d'une autorité (au moins deux autorités).
    Critères : clé jamais exportable, appel depuis GitHub Actions, coût annuel, nom d'éditeur affiché. Chaque fait
    porte sa source et sa date. Artifact Signing est écarté, avec sa raison (§4). La recommandation est écrite pour le
    propriétaire ; il tranche.
  - `sign.ps1 -Files <liste> -Backend <signpath|signtool-dlib>` :
    - ne tourne que si `HAS_AUTHENTICODE == 'true'` ; sinon il sort 0 sans rien faire et le manifeste dit `none` ;
    - `signtool-dlib` : `signtool sign /fd SHA256 /tr <TSA RFC 3161> /td SHA256 /dlib <dll du fournisseur> /dmdf
      <métadonnées>` ;
    - `signpath` : l'action officielle épinglée par SHA, qui rend les fichiers signés ;
    - puis `signtool verify /pa /all`, et sujet du certificat égal à `NYRIS_AUTHENTICODE_SUBJECT` ;
    - ordre : `Nyris.exe`, `bin\nyris.exe`, `app-<v>\*.exe` (jamais `conpty\*`), `nyris-elevate.exe` s'il existe ;
      puis `makensis` ; puis l'installateur. Le désinstallateur est signé par `!uninstfinalize` (voie `signtool-dlib`) ;
      sa prise en charge par SignPath est *à vérifier au Step 0*.
  - `docs/install/premier-lancement.md` (français) : texte du §5.2, chemin B, mot pour mot dans les faits :
    - macOS 14 et plus ancien ; macOS 15 et plus récent (« Ouvrir quand même ») ;
    - `xattr -dr com.apple.quarantine /Applications/Nyris.app`, après vérification de la somme contre `SHA256SUMS` ;
    - Windows : SmartScreen, « Informations complémentaires » puis « Exécuter quand même », `Get-FileHash` d'abord ;
    - Smart App Control, **dit avant le téléchargement** : « bloque l'installateur non signé sans aucun contournement ;
      la seule voie est de le désactiver, ce qui est définitif » ;
    - Homebrew 5 (`--no-quarantine` n'existe plus) ; Linux : rien de différent ;
    - une section « Chemin A » : SmartScreen avertit tant que la réputation du certificat n'est pas acquise ;
    - une section « Après une mise à jour (chemin B) » : macOS redemande l'Accessibilité, l'Enregistrement de l'écran,
      l'Automatisation, l'Accès complet au disque de l'aide de J13, le Microphone et l'accès au trousseau. TCC garde
      l'ancienne entrée cochée : la retirer (−) puis la rajouter.
  - `README.md` : section « Installer » qui renvoie à cette page et donne le dépôt `apt` en premier pour Linux.
  - `check-docs.sh` : sort 1 si une de ces chaînes manque dans `premier-lancement.md` : « Ouvrir quand même »,
    « Informations complémentaires », « Exécuter quand même », « Smart App Control », « Get-FileHash », `xattr -dr
    com.apple.quarantine`, « Accès complet au disque », `SHA256SUMS`.
- [ ] **Step 0 :** relever les conditions de SignPath Foundation et de deux offres OV en nuage (pages publiques, date
  du relevé) ; vérifier si SignPath signe les fichiers internes d'un installateur NSIS.
- [ ] **Step 1 : test rouge.** `packaging/tests/check-docs.sh` → FAIL (page absente).
- [ ] **Step 2 :** écrire la page, le `README`, `docs/release/README.md` et `sign.ps1`.
- [ ] **Step 3 :** `check-docs.sh` → PASS ; `sh -n` des scripts ; analyse de `sign.ps1` sur la CI Windows
  (`Invoke-ScriptAnalyzer`, si disponible).
- [ ] **Step 4 :** commit « Windows : Authenticode au chemin A ; page Premier lancement du chemin B ».

### Task 7 : AppImage, `.deb`, `.rpm`, `.desktop`, icônes Linux

**Files :** Create `packaging/linux/{build.sh,nyris.desktop,AppRun,control.in,nyris.spec.in,tools.lock}`,
`packaging/tests/check-linux-packages.sh` ; Modify `.github/workflows/ci.yml`.

**Interfaces :**
- Consumes : binaires `nyris-app`, `nyris-daemon`, `nyris-pty-host`, `nyris` (`--release`) ;
  `assets/brand/png/`.
- Produces :
  - `nyris.desktop` : `Name=Nyris`, `Exec=nyris-app %U`, `Icon=nyris`, `Type=Application`,
    `Categories=Development;IDE;TerminalEmulator;`, `MimeType=x-scheme-handler/nyris;inode/directory;text/plain;`,
    `StartupWMClass=nyris-app`.
  - `build.sh --version <v> --arch <x86_64|aarch64> --bin-dir <d> --out <d>` produit trois paquets :
    - **arbre commun** : `/usr/lib/nyris/{nyris-app,nyris-daemon,nyris-pty-host,nyris}` ; liens
      `/usr/bin/nyris → /usr/lib/nyris/nyris` et `/usr/bin/nyris-app → /usr/lib/nyris/nyris-app` ; fichier `.desktop`
      dans `/usr/share/applications/` ; icônes PNG 16, 32, 48, 64, 128, 256 et 512 dans
      `/usr/share/icons/hicolor/<n>x<n>/apps/nyris.png` ;
    - **`.deb`** par `dpkg-deb --build --root-owner-group`. `Depends` est calculé par `dpkg-shlibdeps` sur les binaires,
      jamais écrit à la main ;
    - **`.rpm`** par `rpmbuild -bb` sur `nyris.spec.in`, `AutoReqProv: yes` ;
    - **AppImage** par `appimagetool` (version et somme épinglées dans `tools.lock`), avec `AppRun` qui lance
      `usr/lib/nyris/nyris-app`.
    - Le plancher glibc est mesuré comme J11i (`objdump -T … | grep -o 'GLIBC_[0-9.]*' | sort -V | tail -1`) et écrit
      dans `<out>/linux_glibc.txt` ; le manifeste le lit (T9).
  - `check-linux-packages.sh <out>` contrôle :
    - `desktop-file-validate` ;
    - `dpkg-deb -c` et `rpm -qpl` contiennent l'arbre ; `rpm -qp --requires` sans dépendance vers un chemin du dépôt ;
    - `./Nyris-*.AppImage --appimage-extract` puis la présence de `usr/lib/nyris/nyris-app`, du `.desktop` et de
      l'icône ;
    - `linux_glibc.txt` ≤ `GLIBC_2.35`.
  - `ci.yml`, travail `package-linux` (`ubuntu-22.04`, x86_64), sans signature.
- [ ] **Step 0 :** relever la dernière version publiée d'`appimagetool`, sa licence (MIT) et la somme de ses binaires
  x86_64 et aarch64 ; écrire `tools.lock` avec la source.
- [ ] **Step 1 : test rouge.** Le travail `package-linux` lance `check-linux-packages.sh` sur un dossier vide → FAIL.
- [ ] **Step 2 :** écrire les fichiers.
- [ ] **Step 3 :** le travail `package-linux` de la pull request est vert. Rien n'est construit sur le Mac.
- [ ] **Step 4 :** commit « Linux : AppImage, deb, rpm, desktop, icônes ».

### Task 8 : clé OpenPGP du projet, dépôts `apt` et `dnf` signés sur GitHub Pages

**Files :** Create `packaging/linux/{repo.sh,nyris.sources,nyris.repo}`, `packaging/tests/check-repos.sh` ; Modify
`docs/release/README.md` (section « Clé OpenPGP »), `.github/workflows/ci.yml`.

**Interfaces :**
- Consumes : `.deb` et `.rpm` de T7.
- Produces :
  - `docs/release/README.md`, section « Clé OpenPGP » (action du propriétaire, hors ligne) :
    - clé maîtresse RSA-4096 (`gpg --full-generate-key`) et sous-clé de signature RSA-4096 ;
    - sous-clé exportée seule (`gpg --export-secret-subkeys`) dans le secret `NYRIS_OPENPGP_SUBKEY` de
      l'environnement protégé, avec sa phrase dans `NYRIS_OPENPGP_PASSPHRASE` ;
    - clé publique commitée dans `packaging/linux/nyris-archive-keyring.asc`.
  - `repo.sh <pages> <canal stable|rc> <paquets…>` (environnement protégé) :
    - importe la sous-clé dans un `GNUPGHOME` temporaire en 0700, supprimé en sortie (`trap`) ;
    - `rpmsign --addsign` sur chaque `.rpm` ;
    - `apt` : `apt/pool/main/n/nyris/`, `apt/dists/<canal>/main/binary-{amd64,arm64}/Packages{,.gz}`
      (`apt-ftparchive packages`), `Release` (`apt-ftparchive release`), `InRelease` (`gpg --clearsign`) et
      `Release.gpg` ;
    - `dnf` : `rpm/<canal>/{x86_64,aarch64}/`, `createrepo_c`, `repodata/repomd.xml.asc` (`gpg --detach-sign
      --armor`) ;
    - garde les **deux dernières versions** par canal (les plus anciennes sont retirées du pool et des dépôts) ;
    - jamais de Nightly ;
    - échoue si le dossier `<pages>` dépasse 900 Mio.
  - `nyris.sources` (deb822) : `Types: deb`, `URIs: https://<propriétaire>.github.io/nyris/apt`, `Suites: stable`,
    `Components: main`, `Signed-By: /usr/share/keyrings/nyris-archive-keyring.gpg`.
  - `nyris.repo` : `baseurl=…/rpm/stable/$basearch`, `gpgcheck=1`, `repo_gpgcheck=1`, `gpgkey=…/nyris-archive-keyring.asc`.
  - `check-repos.sh` (CI, conteneurs `debian:bookworm` et `fedora:latest`) :
    - une clé de **test** générée dans le conteneur signe un dépôt construit par `repo.sh` ;
    - le dépôt est servi par `python3 -m http.server --bind 127.0.0.1` ;
    - `apt-get install nyris` et `dnf install nyris` réussissent ;
    - un `Packages` modifié après signature, ou un `repomd.xml` modifié → refus de `apt` et de `dnf`.
- [ ] **Step 1 : test rouge.** `check-repos.sh` dans la CI de la pull request → FAIL (`repo.sh` absent).
- [ ] **Step 2 :** écrire `repo.sh`, les deux fichiers de configuration et la section de documentation.
- [ ] **Step 3 :** le travail de CI est vert (dépôt bon installé, dépôt modifié refusé).
- [ ] **Step 4 :** commit « Linux : dépôts apt et dnf signés, deux dernières versions ».

### Task 9 : flux de publication (étiquettes, Nightly, canaux glissants, environnement protégé, fraîcheur), amendement de J11i

**Files :**
- Create `crates/nyris-release-tool/{Cargo.toml,src/main.rs}`, `.github/workflows/release.yml`,
  `packaging/release/{sign.sh,new-key.sh,coherence.sh}`, `packaging/tests/check-workflows.sh` ;
- Modify `crates/nyris-daemon/src/ssh/manifest.rs` (J11i), `crates/nyris-daemon/Cargo.toml` (feature `test-keys`),
  `docs/release/README.md` (sections « Environnements », « Clés de publication », « Rotation ») ;
- Delete `.github/workflows/server-release.yml` (absorbé) ;
- Test : `#[cfg(test)]` de `main.rs`, `crates/nyris-release-tool/tests/cli.rs` (`assert_cmd`), tests de `ssh/manifest.rs`.

**Interfaces :**
- Consumes : `release::*` (T1) ; tous les paquets (T3 à T8) ; `linux_glibc.txt` (T7) ; `PTY_HOST_MAJOR`
  (`nyris-protocol`) et le plus haut numéro de `MIGRATIONS` (`db.rs`).
- Produces :
  - `nyris-release` (sous-commandes ; sortie 0 ou 1 avec un message en français) :
    - `version-of <étiquette>` : `v1.2.0` → `1.2.0` et canal `stable` ; `v1.2.0-rc.1` → `rc` ; `nightly` → version
      `<prochaine mineure>-nightly.<AAAAMMJJ>`. Toute autre forme → 1 ;
    - `manifest --version <v> --channel <c> --dist <dossier> --notes <fichier.md> --notes-url <url> --min-os-macos <v>
      --min-os-windows <v> --linux-glibc <fichier> --pty-protocol <n> --min-pty-protocol <n> --db-schema <n>
      [--reads-newer-schema] [--min-safe-version <v>] [--security] --signing-macos <s> --signing-windows <s> --out
      <fichier>` :
      - les paquets sont reconnus par leur nom (`Nyris-<v>-macos.zip`, `Nyris-<v>.dmg`, `Nyris-Setup-<v>-x64.exe`,
        `Nyris-<v>-<arch>.AppImage`, `nyris_<v>_<arch>.deb`, `nyris-<v>.<arch>.rpm`,
        `nyris-server-<v>-<plateforme>.tar.gz`) ; un nom inconnu → 1 ;
      - `size` et `sha256` sont calculés ;
      - `published_at` = maintenant, `expires_at` = `published_at + MANIFEST_TTL_S` ;
      - la sortie est relue par `parse_manifest` avant d'être écrite ;
    - `sums --manifest <f> --out SHA256SUMS` : lignes `<sha256>  <nom>`, notes comprises ;
    - `freshness --channel <c> --manifest <f> --out <f>` : `expires_at` = maintenant + `FRESHNESS_TTL_S` ;
    - `keys --seq <n> --stable <pub,…> --nightly <…> --freshness <…> [--revoked <empreinte,…>] --out keys.json` ;
    - `verify --usage <u> --channel <c> <fichier> <fichier.sig>` : vérifie avec `compiled()` (rotation : clés de
      secours) ;
    - `check-binary <binaire>…` sort 1 si un binaire contient l'un des quatre points de test (65 octets) **ou** si une
      clé compilée est vide (relue par `compiled()` dans un binaire sans la feature) ;
    - `cask --template <in> --version <v> --dmg <f> --out <f>` (T10) et `notices …` (T11).
  - `sign.sh <usage> <fichier> <NOM_DE_VARIABLE>` :
    - `umask 077` ; clé PEM écrite depuis la variable dans `$RUNNER_TEMP` ;
    - message = `printf 'nyris-release/v1\0%s\0' <usage>` suivi du fichier ;
    - `openssl dgst -sha256 -sign <clé> -out <fichier>.sig` (DER, la forme que `ring` lit en `ASN1`) ;
    - clé effacée (`shred -u`, sinon `rm -P`) dans un `trap`.
  - `new-key.sh <stable|nightly|freshness|rescue>` (propriétaire, hors ligne, jamais en CI) :
    - imprime la clé privée PEM à coller dans le secret GitHub (la clé de secours : à garder hors ligne) ;
    - écrit `crates/nyris-runtime/keys/release-<rôle>-p256.pub` (65 octets) ;
    - efface la clé privée de son dossier temporaire.
  - `coherence.sh` : lit `NYRIS_SIGNING_MACOS`, `NYRIS_SIGNING_WINDOWS` et les drapeaux `HAS_*` ; sort 1 si une
    signature annoncée n'a pas son secret, ou si un canal Nightly annonce autre chose que `adhoc` et `none`.
  - `release.yml` :
    - **déclencheurs** : `push` d'étiquettes `v*` ; `schedule` quotidien (Nightly, sauté si `main` n'a pas changé
      depuis la commande de `channel-nightly`) ; `schedule` hebdomadaire (fraîcheur) ; `workflow_call` avec l'entrée
      `sandbox` (T12).
    - **travaux** :
      - `prepare` : `nyris-release version-of` ; règle `[workspace.package] version` du `Cargo.toml` (`sed`) ;
        imprime `pty_protocol` et `db_schema` par `cargo test -p nyris-daemon -- --ignored print_release_numbers`
        (test ignoré qui écrit `pty_protocol=<PTY_HOST_MAJOR> db_schema=<plus haut de MIGRATIONS>`) ;
        `min_pty_protocol` vient de la variable `vars.NYRIS_MIN_PTY_PROTOCOL` (défaut : `pty_protocol`) ;
      - `build-macos` (arm64 et x64), `build-windows` (x64) et `build-linux` (x86_64, aarch64 sur un exécuteur
        arm64). Ils compilent sans aucun secret. Les variables de signature (`vars.NYRIS_SIGNING_MACOS`,
        `vars.NYRIS_SIGNING_WINDOWS`, `vars.NYRIS_APPLE_TEAM_ID`, `vars.NYRIS_AUTHENTICODE_SUBJECT`,
        `vars.NYRIS_SELFSIGNED_LEAF_SHA256`) ne valent que pour Stable et RC ; Nightly : `adhoc` et `none` forcés,
        aucune identité compilée ;
      - `sign-and-publish`, **environnement `release-stable`** (validation manuelle requise) pour Stable et RC,
        `release-nightly` pour Nightly :
        - **les secrets ne sont lus que là**, chacun projeté dans une variable d'environnement du travail. Les étapes
          testent `env.HAS_APPLE_ID == 'true'` : GitHub refuse `secrets.*` dans un `if:` ;
        - `coherence.sh` d'abord ;
        - trousseau temporaire : `security create-keychain` dans `$RUNNER_TEMP`, import du `.p12`, retiré en fin de
          travail ;
        - T4, T6, T7 et T8 (signature) ;
        - `nyris-release manifest`, `sums` ; `sign.sh manifest` et `sign.sh sums` avec `NYRIS_RELEASE_KEY_STABLE` (ou
          `_NIGHTLY`) ;
        - `nyris-release verify` des deux signatures ; `nyris-release check-binary` sur chaque binaire ;
        - `gh release create v<version>` (`--prerelease` hors Stable) avec tous les fichiers, `nyris-release.json{,.sig}`,
          `SHA256SUMS{,.sig}` et les notes ;
        - déplacement de `channel-<canal>`. **Une Stable met aussi à jour `channel-rc`**, par un second manifeste
          `channel: rc` des mêmes paquets, signé de même : un client RC voit passer la Stable qui le dépasse ;
        - T8 (dépôts, Stable et RC) et T10 (tap) ;
      - `freshness`, **environnement `release-auto`** (sans validation) : après chaque publication et chaque semaine.
        Pour chaque canal, il lit le manifeste de `channel-<canal>`, `nyris-release freshness`, `sign.sh freshness`
        avec `NYRIS_RELEASE_KEY_FRESHNESS`, puis `gh release upload channel-<canal> freshness.json{,.sig}
        --clobber`.
    - **Toutes les actions tierces sont épinglées par SHA de commande.** Les PR n'ont aucun accès aux environnements.
  - `check-workflows.sh` sort 1 si :
    - une ligne `uses:` n'a pas `@<40 hex>` (`actions_pinned_by_sha`) ;
    - un `secrets.` apparaît dans un travail sans `environment:` protégé (`secrets_only_in_protected_jobs`) ;
    - un travail Nightly nomme `NYRIS_RELEASE_KEY_STABLE` ou une identité du système.
  - `ssh/manifest.rs` (J11i) :
    - `pub(crate) async fn release_for(state, version) -> Result<(Manifest, Artifact), v1::Error>` : `net::fetch`
      (`Usage::Update`) de `nyris-release.json` et de sa signature à `releases/download/v<version>/` ;
      `release::verify_signature(Usage::Manifest, …, keys_for(canal de la machine))` ; `parse_manifest` ; version
      égale à celle demandée ; paquet `server-tar` de la plateforme ;
    - la somme calculée sur l'hôte est comparée à `Artifact.sha256` ;
    - l'ancien `verify(SHA256SUMS)` disparaît, et `RELEASE_KEY` est remplacée par `compiled()`.
  - `crates/nyris-daemon/Cargo.toml` : feature `test-keys = ["nyris-runtime/release-test-keys"]`. Le démon teste
    `cfg(feature = "test-keys")`, jamais la feature de `nyris-runtime`. Les tests du démon qui signent avec les clés de
    test la demandent ; J14b et la suite la reprennent.
  - `docs/release/README.md` :
    - environnements `release-stable` (validation manuelle par le propriétaire), `release-nightly`, `release-auto`,
      et ce que chacun tient ;
    - variables et secrets par chemin (A, B, certificat auto-signé) ;
    - génération des clés par `new-key.sh` ;
    - rotation : `nyris-release keys`, signature par la clé de secours hors ligne (`sign.sh rotation`), puis `gh
      release upload channel-keys keys.json keys.json.sig --clobber` ; chaque publication suivante ajoute l'ancienne
      clé à `REVOKED`.
- [ ] **Step 1 : tests rouges** :
  - `tests/cli.rs` :
    - `version_of_forms` ;
    - `manifest_roundtrip` : dossier de faux paquets → manifeste relu par `parse_manifest`, sommes justes ;
    - `unknown_artifact_name_fails` ;
    - `sums_from_manifest` ;
    - `verify_with_test_keys` (feature `release-test-keys` : signature faite par `openssl` avec
      `keys/test/stable.pk8` → 0 ; même fichier en canal `nightly` → 1) ;
    - `check_binary_rejects_test_keys` (fichier qui contient un point de test → 1) ;
    - `check_binary_rejects_empty_key` ;
    - `signing_mismatch_fails` : `coherence.sh` avec `NYRIS_SIGNING_MACOS=developer-id` et `HAS_APPLE_ID=false` → 1 ;
      Nightly avec `selfsigned` → 1 ;
  - `ssh/manifest.rs` : `server_release_uses_manifest` (faux `curl` : le manifeste de test donne la somme) ;
    `server_release_wrong_version_refused` ; `sums_alone_not_trusted` (seul `SHA256SUMS` présent → refus).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-release-tool --features nyris-runtime/release-test-keys --
  --test-threads=3`, puis `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon --features
  nyris-daemon/test-keys` et `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon --features
  test-keys -- --test-threads=3 server_release sums_alone` → FAIL.
- [ ] **Step 3 :** implémenter l'outil, les scripts, le flux et l'amendement de J11i.
- [ ] **Step 4 :** mêmes commandes → PASS ; `packaging/tests/check-workflows.sh` → 0 ; clippy du workspace ; clippy
  Windows du démon.
- [ ] **Step 5 :** commit « publication : flux, environnement protégé, canaux glissants, fraîcheur ; J11i au
  manifeste ».

### Task 10 : tap Homebrew (`nyris`, `nyris@rc`)

**Files :** Create `packaging/homebrew/{nyris.rb.in,nyris@rc.rb.in}`, `packaging/tests/check-casks.sh` ; Modify
`crates/nyris-release-tool/src/main.rs` (sous-commande `cask`), `.github/workflows/release.yml`,
`docs/release/README.md` (section « Tap »).

**Interfaces :**
- Consumes : `.dmg` publié (T4), `nyris-release` (T9).
- Produces :
  - `nyris.rb.in`, sur la forme de `Casks/orca.rb` (créditée) :
    - `cask "nyris"` ; `version "@VERSION@"`, `sha256 "@SHA256@"` ;
    - `url "https://github.com/<propriétaire>/nyris/releases/download/v#{version}/Nyris-#{version}.dmg"` ;
    - `name "Nyris"`, `desc` en anglais (règle de Homebrew), `homepage` ;
    - `auto_updates true`, `depends_on macos: ">= :sonoma"` (le minimum de T3) ;
    - `app "Nyris.app"`, `binary "#{appdir}/Nyris.app/Contents/MacOS/nyris"` ;
    - `zap trash:` limité aux dossiers de Nyris (`~/Library/Application Support/Nyris`, `~/Library/Logs/Nyris`,
      `~/Library/Preferences/dev.nyris.app.plist`).
  - `nyris@rc.rb.in` : `cask "nyris@rc"`, la version RC (ou Stable si elle est plus haute) ;
    `conflicts_with cask: "nyris"`.
  - `nyris-release cask` remplace les jetons ; une version hors forme → 1.
  - `release.yml` : après une Stable, met à jour `nyris.rb` **et** `nyris@rc.rb` ; après une RC, `nyris@rc.rb`
    seulement ; jamais pour une Nightly. Le tap est poussé dans `<propriétaire>/homebrew-nyris` par le secret
    `NYRIS_TAP_TOKEN`, un jeton à grain fin limité à `contents: write` sur ce dépôt, dans l'environnement protégé.
  - `check-casks.sh` : `ruby -c` de chaque cask rendu et `brew style` (hors ligne) sur un tap local créé par `brew
    tap-new` dans un dossier temporaire de la CI.
  - `docs/release/README.md` : création du dépôt du tap (action du propriétaire) ; au chemin B, l'app installée par le
    tap reste en quarantaine (étapes du §5.2). L'entrée dans `homebrew/cask` reste après la v1 (§8.4 : notoriété, et
    Gatekeeper depuis Homebrew 5).
- [ ] **Step 1 : tests rouges** : `cask_render_golden`, `cask_bad_version_fails` dans `tests/cli.rs` → FAIL
  (sous-commande inconnue).
- [ ] **Step 2 :** écrire les modèles, la sous-commande et le travail.
- [ ] **Step 3 :** `nice -n 10 cargo test -j 3 -p nyris-release-tool -- --test-threads=3 cask_` → PASS ;
  `check-casks.sh` vert dans la CI macOS.
- [ ] **Step 4 :** commit « Homebrew : tap nyris et nyris@rc ».

### Task 11 : notices et licences vérifiées par la CI ; `openh264` de Cisco téléchargé (Linux et Windows)

> **Amendement (pré-vol J14, C23)** : la décompression `.bz2` d'OpenH264 sous Windows n'est pas une décision du
> propriétaire : le coordinateur tranche au Step 0, dans cet ordre : `tar.exe` (libarchive) sur le `.bz2` brut s'il
> l'extrait ; sinon un décodeur `bzip2` déjà au `Cargo.lock` ; sinon arrêt et rapport.

**Files :**
- Create `packaging/notices/manual.md` (sections écrites à la main, reprises du `THIRD_PARTY_NOTICES.md` actuel),
  `crates/nyris-daemon/src/codecs.rs`, `crates/nyris-app/src/codecs_consent.rs` ;
- Modify `crates/nyris-release-tool/src/main.rs` (sous-commande `notices`), `THIRD_PARTY_NOTICES.md` (désormais
  produit), `.github/workflows/ci.yml`, `proto/nyris/v1/daemon.proto` (section `// J14a`),
  `crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/output.rs` ;
- Modify le décodeur de J12k (`grep -rn "openh264::decoder" crates/`) et le `Cargo.toml` qui tire `openh264`
  (features : `libloading` au lieu des sources) ;
- Test : `#[cfg(test)]` de `main.rs`, `codecs.rs`.

**Interfaces :**
- Consumes : `cargo metadata --format-version 1 --locked` ; `net::download` (`Usage::Openh264`, T2) ; décodeur de J12k.
- Produces :
  - `nyris-release notices --metadata <json> --manual packaging/notices/manual.md --out THIRD_PARTY_NOTICES.md` :
    - pour chaque paquet du graphe normal (hors dépendances des seuls tests), dans l'ordre du nom : nom, version,
      expression de licence, dépôt, puis le texte des fichiers `LICENSE*`, `COPYING*` et `NOTICE*` du dossier du
      paquet ;
    - `--check` compare la sortie au fichier commité et sort 1 s'ils diffèrent ;
    - `pub(crate) fn license_ok(expr: &str) -> bool`. Admis : MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib,
      0BSD, Unicode-3.0, Unicode-DFS-2016, MPL-2.0, `WITH LLVM-exception`. `OR` : un membre admis suffit. `AND` : tous
      admis. GPL, LGPL et AGPL ne sont jamais admis, même en `OR`. Expression vide → refus.
  - `manual.md` : sections Orca (valeurs et formes reprises par J1 à J14, listées), T3Code, Windows Terminal (`conpty.dll`,
    `OpenConsole.exe`, MIT), et OpenH264 (« OpenH264 Video Codec provided by Cisco Systems, Inc. », texte de la licence
    de Cisco).
  - `codecs.rs` (démon) :
    - `pub(crate) const OPENH264: &[(&str /*plateforme*/, &str /*url*/, &str /*sha256 du .bz2*/, &str /*nom*/)]` :
      version de Cisco **épinglée dans le code**, une ligne par plateforme (linux64, linux-arm64, win64) ;
    - `pub(crate) async fn ensure_openh264(state: &State, consent: bool) -> Result<PathBuf, v1::Error>` :
      1. sans accord → `confirmation_required` ;
      2. sinon téléchargement par `net::download` (`Usage::Openh264`) dans `<NYRIS_HOME>/codecs/` (0700) et
         vérification de la somme ;
      3. décompression `.bz2` (Step 0) en `libopenh264-<v>.so` ou `.dll`, en 0600 ;
      4. une somme fausse supprime tout → `update_checksum`.
  - `codecs_consent.rs` (app), à la première diffusion d'un émulateur sous Linux ou Windows : une carte « Le décodage
    vidéo utilise OpenH264, fourni par Cisco. Le télécharger (1 Mio environ) ? », avec « Télécharger » et « Pas
    maintenant ». « Télécharger » envoie `CodecEnsure`. Le décodeur de J12k, **qui tourne dans l'app** (J12k T7),
    charge la bibliothèque rendue par `CodecPath` avec `OpenH264API::from_blob_path`. Au lancement suivant, l'app
    envoie `CodecEnsure { consent: false }` : chemin rendu si la bibliothèque est déjà là, sinon `confirmation_required`
    et la carte revient.
  - Protocole (`daemon.proto`, section `// J14a`) :
    - Request 632 `CodecEnsure { string codec = 1; bool consent = 2; }` (`codec` vaut `openh264`), portée
      `SCOPE_LOCAL_ONLY`. Seule une connexion de l'app l'admet avec `consent` : depuis la CLI ou un agent →
      `confirm::refusal` ;
    - Response 298 `CodecPath { string path = 1; string version = 2; }` ;
    - une ligne dans `sensitive_requests_classified` (J11a1).
  - `ci.yml`, travail `licenses` : `nyris-release notices --check` et contrôle des licences, sur chaque pull request.
- [ ] **Step 0 :**
  - `grep -rn "openh264" crates/` : confirmer que le décodeur de J12k tourne dans l'app (J12k T7), donc qu'elle a besoin
    du chemin rendu par `CodecPath`. S'il tourne dans le démon, `CodecPath` reste interne et seule la carte d'accord
    passe par le protocole. Le dire au rapport de la tâche ;
  - numéros 632 et 298 libres ;
  - version publiée de Cisco, URL et sommes des binaires ; licence du crate `openh264` (BSD-2-Clause) ; nom exact de
    la feature `libloading` et de l'API de chargement ;
  - **décompression `.bz2`**. Linux : la commande `bzip2 -dc` du système ; absente → message « Installez le paquet
    bzip2 pour la vidéo des émulateurs ». Windows : vérifier que `tar.exe` du système décompresse un `.bz2` brut. Si
    non, décision du coordinateur (2026-12-25) : le crate `bzip2` s'il est déjà au `Cargo.lock` (`grep -i
    '^name = ".*bz' Cargo.lock`) ; sinon **arrêter la partie Windows et la renvoyer au propriétaire** comme décision
    (crate pur Rust ajouté à la liste du §3, ou décodeur Media Foundation). Au 2026-12-25, aucun crate `bz*` n'est au
    lock. Linux est livré sans attendre.
- [ ] **Step 1 : tests rouges** :
  - `license_expressions` : `MIT OR Apache-2.0` admis ; `GPL-3.0 OR MIT` **refusé** ; `MIT AND Apache-2.0` admis ;
    `LGPL-2.1` refusé ; vide refusé ;
  - `notices_check_detects_drift` ;
  - `openh264_needs_consent` ; `codec_ensure_refused_from_agent` ; `openh264_checksum_mismatch_deletes` (faux
    `curl`) ; `openh264_pinned_rows` (chaque
    ligne a une somme de 64 caractères hexadécimaux et un hôte admis par `host_allowed`) ;
  - `no_openh264_source_in_tree` : `cargo tree -e features -i openh264` ne montre pas la feature de compilation des
    sources.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-release-tool -p nyris-daemon -p nyris-protocol --
  --test-threads=3 license_ notices_ openh264_ codec_ scope` → FAIL.
- [ ] **Step 3 :** implémenter ; produire `THIRD_PARTY_NOTICES.md` (`nice -n 10 cargo metadata --format-version 1
  --locked > target/metadata.json` puis `nyris-release notices`) ; relire la section Orca contre le fichier actuel :
  aucune ligne perdue.
- [ ] **Step 4 :** mêmes commandes → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « licences : notices produites et vérifiées ; OpenH264 de Cisco après accord ».

### Task 12 : bout en bout du chemin B réel (publication de test sur un dépôt bac à sable)

**Files :** Create `.github/workflows/release-sandbox.yml`, `packaging/tests/check-sandbox-release.sh` ; Modify
`crates/nyris-daemon/src/main.rs` (`--selftest-rename`, sous la feature `test-keys` du démon seulement, T9), `docs/release/README.md`
(section « Bac à sable »).

**Interfaces :**
- Consumes : `release.yml` (T9, appelé par `workflow_call` avec `sandbox: true`).
- Produces :
  - `release-sandbox.yml`, à la main (`workflow_dispatch`) :
    - construit comme T9 avec la feature `nyris-daemon/test-keys` (les clés de test signent) et le chemin B forcé (`adhoc`,
      `none`) ;
    - publie sur le dépôt `<propriétaire>/nyris-release-sandbox` (secret `NYRIS_SANDBOX_TOKEN`, environnement
      `release-sandbox`) : publication, `channel-rc` et fraîcheur ;
    - `check-binary` est **sauté** ici seulement, et le nom des fichiers porte `-sandbox` : ces binaires ne sortent
      jamais du bac à sable.
  - `nyris-daemon --selftest-rename <src> <dst>` (compilé seulement sous la feature `test-keys` du démon) : fait le `rename` de
    `<src>` sur `<dst>` et sort 0, ou 1 avec l'erreur du système.
  - `check-sandbox-release.sh` (exécuteurs macOS, Windows et Ubuntu) :
    - télécharge depuis le bac à sable ;
    - `nyris-release verify` du manifeste, de `SHA256SUMS` et de la fraîcheur, avec les clés de test ;
    - sommes de chaque paquet ;
    - macOS : `hdiutil attach` puis `codesign --verify --deep --strict` (ad hoc). **Vérification d'entrée de la spec
      §5.2** : copier `Nyris.app` dans `/Applications` de l'exécuteur, puis faire le `rename` d'un second paquet sur
      le premier par `nyris-daemon --selftest-rename`, lancé depuis le paquet ad hoc. Le résultat (permis ou bloqué par
      « Gestion des apps ») est écrit dans le résumé du travail et dans `docs/release/README.md` ; J14b T4 s'y règle ;
    - Windows : `check-windows-install.ps1` sur l'installateur publié ;
    - Ubuntu : AppImage extraite ; `.deb` installé par `dpkg -i` dans un conteneur.
- [ ] **Step 1 : test rouge.** `release-sandbox.yml` lancé avant les scripts → FAIL.
- [ ] **Step 2 :** écrire le flux, l'option du démon et le contrôle ; la section de documentation dit comment créer le
  dépôt bac à sable (action du propriétaire).
- [ ] **Step 3 :** lancer le flux une fois sur la branche (`gh workflow run release-sandbox.yml --ref <branche>`),
  attendre la fin (`gh run watch`) → vert sur les trois OS. Relever le résultat de « Gestion des apps ».
- [ ] **Step 4 :** commit « publication : bout en bout du chemin B sur le bac à sable ».

### Task 13 : chemin A à blanc, plancher `signing`, relecture adverse, `features.md`

**Files :** Create `.github/workflows/signing-dry-run.yml` ; Modify `crates/nyris-release-tool/src/main.rs`
(`verify --installed-signing`), `docs/release/README.md`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test :
`crates/nyris-release-tool/tests/cli.rs`.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - `nyris-release verify --installed-signing <s> --platform <p>` : refuse (1) un paquet du manifeste dont
    `signing.rank(p)` est plus bas que celui installé. C'est la règle que J14b reprend par `release::Signing::rank`.
  - `signing-dry-run.yml` (CI seulement, à la main et sur chaque pull request qui touche `packaging/`) :
    - macOS :
      - certificat de signature de code **de test**, généré dans le travail (`openssl req -x509` avec l'usage
        `codeSigning`), importé dans un trousseau temporaire de l'exécuteur ;
      - `sign.sh` en mode `selfsigned` (empreinte calculée dans le travail) ;
      - mode `developer-id` avec cette identité et `--timestamp=none` (variable `NYRIS_DRY_RUN=1`) : contrôle des
        drapeaux et de l'ordre seulement, l'équipe n'existe pas ;
      - `check-macos-signed.sh` ;
    - Windows : `New-SelfSignedCertificate -Type CodeSigningCert` dans le magasin de l'exécuteur, ajouté aux racines
      de l'exécuteur seulement ; sous `NYRIS_DRY_RUN=1`, `sign.ps1` appelle `signtool sign /fd SHA256 /sha1
      <empreinte>` au lieu du fournisseur ; `signtool verify /pa` ; contrôle du sujet ;
    - manifeste `developer-id` puis paquet `adhoc` : `verify --installed-signing developer-id` → 1 ;
      `adhoc → developer-id` → 0 ;
    - `notarytool`, `stapler` et Authenticode réel ne sont pas lancés : « en attente de la décision du
      propriétaire ».
  - Relecture adverse : skill `security-audit` sur le diff de J14a (spec §7 : J14a, J14b et J14i). Les constats graves
    sont corrigés dans cette tâche ; les autres vont au tableau « Reports ».
  - `THIRD_PARTY_NOTICES.md` régénéré ; `docs/features.md` : table ci-dessous.
- [ ] **Step 1 : tests rouges** : `update_signing_floor` (spec §6) dans `tests/cli.rs` : `developer-id` installé et
  paquet `adhoc` → 1 ; `adhoc` → `developer-id` → 0 ; `authenticode` présenté sous macOS → 1.
- [ ] **Step 2 :** implémenter `--installed-signing` et le flux.
- [ ] **Step 3 : suite complète, une fois** :
  - `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` ;
  - `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` ;
  - `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-release-tool --features nyris-runtime/release-test-keys --
    --test-threads=3` ;
  - clippy du workspace ; clippy Windows du démon et du lanceur ; `cargo fmt --all --check` ;
  - `packaging/tests/check-workflows.sh` ; `check-docs.sh` ;
  - travaux de pull request verts, `signing-dry-run.yml` compris.
- [ ] **Step 4 :** relecture adverse, corrections.
- [ ] **Step 5 :** commit « J14a : chemin A à blanc, plancher de signature, relecture, features.md ».

## `docs/features.md` : lignes de J14a

| Ligne | Après J14a | Tâche |
|---|---|---|
| 779 mode administrateur Windows | note « emplacement signé et livré de `nyris-elevate.exe` (J14a) ; lanceur et pty-host élevés : J14j » ; case ouverte | 5, 6 |
| 780 ConPTY de repli livré | note « fichiers livrés et notice (J14a) ; réglage et chargement : J14j » ; case ouverte | 5 |
| 785 installeurs signés | `[x]` « .dmg, .exe NSIS par utilisateur, AppImage, .deb, .rpm ; Linux signé (OpenPGP, dépôts apt et dnf) ; macOS et Windows selon la décision du propriétaire : chemin A (Developer ID, notarisation, Authenticode) ou chemin B (ad hoc, Premier lancement écrit) ; chemin en service : <A ou B, relevé à la tâche 13> (J14a) » | 3–13 |
| 797 ouvrir des fichiers depuis l'OS | note « associations déclarées dans les paquets (J14a) ; routage : J14f » ; case ouverte | 3, 5, 7 |
| 805 `nyris` dans le `PATH` | note « Windows : `bin\nyris.exe` dans le `PATH` de l'utilisateur (J14a) ; macOS et Linux : J14f ; WSL : J14j » ; case ouverte | 5 |
| 819 liens `nyris://` | note « schéma déclaré sur les trois OS (J14a) ; routage : J14f » ; case ouverte | 3, 5, 7 |
| 821 casks Homebrew | `[x]` « tap du projet `nyris` et `nyris@rc` (J14a) ; `homebrew/cask` : Reste après v1 (J14 §8.4) » | 10 |

Reports des jalons précédents tenus ici (sans case propre) : icône d'app dans les paquets (J1 §5.3) → T3, T5, T7 ;
« démon non signé qui redemande le trousseau » (J5 §4) → T4 (identité stable au chemin A ou au certificat auto-signé ;
au chemin B, la redemande reste, dite par la page de T6) ; navigateur par défaut sous Windows (J12 l. 527) et lanceur
de la CLI, registre (J12 l. 730) → T5 ; identité TCC stable de l'aide macOS (J12 §5.15) → T4 (mêmes trois
signatures) ; `openh264` (J12) → T11.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Vérification complète du manifeste (canal, `seq`, fraîcheur, plus haut `published_at`, délai, `min_os`, écartées) sur les types de T1 | J14b T2 |
| `Signing::rank` et `build_signing()` pour le plancher à la pose | J14b T2, T3 |
| Résultat de « Gestion des apps » au chemin B (T12) : `rename` permis ou mode `notify` avec ouverture du `.dmg` | J14b T4 |
| Lanceur stable `Nyris.exe` : santé de l'app et retour du paquet sous Windows | J14b T5, T6 |
| `hook_binary()` vers `<NYRIS_HOME>/bin/current/nyris` sous macOS et Linux (copie stable) | J14b T4 |
| Droit `com.apple.security.device.audio-input` ajouté à `entitlements.plist` | J14s |
| Crate `nyris-elevate` (le script NSIS l'emballe dès qu'il existe) | J14j |
| `nyris` dans le `PATH` sous macOS et Linux, routage des liens `nyris://` et des fichiers ouverts | J14f |
| Site et page de téléchargement qui reprennent `docs/install/premier-lancement.md` | J14w |
| Décompression `.bz2` d'OpenH264 sous Windows si `tar.exe` ne suffit pas et que `bzip2` n'est pas au lock | décision du propriétaire |

## Actions du propriétaire (hors plan, dites dans `docs/release/README.md`)

- Générer les clés Stable, Nightly, fraîcheur et secours par `new-key.sh` ; commiter les `.pub` ; garder la clé de
  secours hors ligne.
- Créer les environnements `release-stable` (validation manuelle), `release-nightly`, `release-auto` et
  `release-sandbox`, et les dépôts `homebrew-nyris` et `nyris-release-sandbox`.
- Générer la clé OpenPGP et sa sous-clé.
- **Décision en attente** : chemin A (comptes payants), chemin B, et certificat auto-signé du chemin B sous macOS.
  Poser les variables `NYRIS_SIGNING_*` et les secrets correspondants.

## Self-review

- **Couverture** :
  - §5.2 : clés → 1, 9 ; macOS → 3, 4 ; Windows → 5, 6 ; Linux → 7, 8 ; chemin B et Premier lancement → 6 ;
    rotation, urgence et séparation par usage → 1, 9 ;
  - §5.3 : macOS → 3, 4 ; Windows → 5 ; Linux → 7, 8 ; Homebrew → 10 ; `openh264` → 11 ; notices → 11 ; CI → 4, 5,
    7, 9 ;
  - §5.4 : forme → 1 ; hôtes par usage → 2 ; la vérification après téléchargement est dans J14b (§7) ;
  - §6 : CI sans signature sur chaque PR → 4, 5, 7 ; `codesign --verify` ad hoc → 4 ; notices et licences → 11 ;
    `update_signing_floor` → 13 ; `update_host_refused` → 2 ;
  - §7 J14a : treize tâches, une pour une ; questions 1, 2, 9, 10, 11, 12, 13 et 15 → 1, 4, 5, 6, 8, 9, 10, 12, 13.
- **Types** : `Manifest`, `Artifact`, `Signing::rank`, `Channel`, `Usage`, `KeySet`, `compiled`, `keys_for`,
  `verify_signature`, `parse_manifest`, `verify_rotation`, `ReleaseError::code` (1), repris par 9, 13 et J14b ;
  `Out`, `host_allowed`, `DownloadReq`, `download` (2), repris par 11 et J14b ; `valid_app_dir`, `read_current`,
  `write_current` (5), repris par J14b.
- **Numéros** : J14a prend 632 et 298 (T11) ; la table couvre les vingt-six plans.
- **Review Focus** : cinq lignes, chacune avec son test dans la tâche propriétaire.
- **Proportion** : signatures, listes fermées de la spec, commandes de contrôle ; aucun corps de fonction.
