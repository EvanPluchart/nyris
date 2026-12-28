# J11i — Charge, profils, docteur : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J11 compte seize plans (spec §10) : **J11a1 → J11a2 → J11b → (J11c ∥ J11d) → J11k1 → (J11k2 ∥ J11l) →
(J11e ∥ J11f) → (J11m ∥ J11n) → (J11g ∥ J11i) → (J11h ∥ J11j)**. **J11i** (ce plan, 7 tâches) ne dépend que de J11a2
(contrat `load.v1` dans `hosts.proto`, `link/scope.rs`, migration `0016`) : il part de `main` **après la fusion de
J11a2** au plus tôt ; dans l'ordre du §10, il tourne **en parallèle de J11g** (un agent lourd chacun ; table de fusion
ci-dessous) et J11c à J11f sont alors fusionnés. Les lignes de `nyris doctor` qui lisent un module d'un plan non encore
fusionné rendent `skip` (« module absent ») et leur branchement est reporté au plan qui pose ce module (Ruling 5). Il
pose :
- le contrat `load.v1` (section `// J11i (load.v1)` de `hosts.proto`), `TerminalInfo.parked` (39) et le champ
  `oom_score_adj` du message de lancement du pty-host (`Spawn`, §3 : « libre + 10 ») ;
- les plafonds des terminaux sous Linux par `systemd-run --user --scope`, la protection OOM (démon et pty-host à 0,
  shells à 300) ;
- le stationnement côté démon (émulateur rendu après 15 min sans client ni sortie) et l'hibernation des agents finis ;
- `nyris doctor` (`Doctor`, `DoctorReport`), les profils (`--profile`, `nyris profile list|create|export|rollback`,
  instantané de la base avant chaque migration).

**Goal :** « La charge et l'exploitation : plafonds des terminaux sous Linux, protection OOM, stationnement,
hibernation, `nyris doctor`, profils (racines de données séparées) (l. 564, 599, 615) » (spec §2, objectif 9) : à la fin
de J11i, sur un serveur Linux réglé, chaque shell part dans une portée `systemd-run --user` plafonnée (ou sans plafond,
dit par le journal et `nyris doctor`) ; le noyau tue un shell avant le démon ; un terminal sans client et muet depuis
15 min rend son émulateur et le retrouve en ≤ 150 ms ; un agent fini et oublié se met en veille et reprend sa session au
retour ; `nyris doctor [--json] [--host]` dit, ligne par ligne, ce qui manque ; `nyris --profile <nom>` fait tourner une
racine de données séparée, exportable sans secret et ramenable à l'instantané d'avant migration.

**Architecture :**
- **Protocole** : section `// J11i (load.v1)` de `proto/nyris/v1/hosts.proto` (fichier créé par J11e T1 ; créé ici avec
  ses en-têtes de sections s'il n'existe pas encore, voir T1) ; bras de `Request` 306–307 et de `Response` 147 dans
  `daemon.proto` ; `TerminalInfo.parked` (39, `terminal.proto`) ; `Spawn.oom_score_adj` (`pty_host.proto`, « libre +
  10 », 18 attendu) et la capacité du pty-host `pty.oom_score_adj.v1`. Capacité du démon `load.v1` (`CAP_LOAD`).
- **Démon** : module neuf `crates/nyris-daemon/src/load/{mod.rs,settings.rs,sys.rs,caps.rs,oom.rs,park.rs,hibernate.rs,
  doctor.rs}` ; `terminals/{mod.rs,session.rs,restore.rs}` (J2 : préfixe du shell, stationnement) ; `agents/` (J6 :
  veille) ; `db.rs` (instantané avant migration) ; `main.rs` (OOM au démarrage).
- **pty-host** : `crates/nyris-pty-host/src/{unix_pty.rs,session.rs,server.rs}` (écriture de `oom_score_adj` dans
  l'enfant, entre `fork` et `execve` ; capacité annoncée).
- **Runtime** : `crates/nyris-runtime/src/{paths.rs,doctor_text.rs}` (racine d'un profil ; textes français du docteur
  partagés par la CLI et l'app).
- **CLI** : `crates/nyris-cli/src/{doctor.rs,profile.rs}`, `main.rs` (option globale `--profile`, sous-commandes
  `doctor`, `profile`).
- **App** : `crates/nyris-app/src/{main.rs,doctor_view.rs,settings_window/resources.rs}` (option `--profile`, palette
  « Docteur », pane Réglages > Ressources : plafonds Linux, stationnement, veille des agents) ; pastille « en veille ».

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6, protox 0.10, rusqlite 0.44 (`VACUUM INTO`, sans fonction
neuve), gpui `=0.3.0`, gpui-kit `1.0.0`, `libc` (Unix : `statvfs`, `getppid`) ; `windows-sys` (fonction
`Win32_Storage_FileSystem` ajoutée pour `GetDiskFreeSpaceExW`) ; `rusqlite` en dépendance normale de la CLI (déjà
dépendance de test, même version). Commandes système : `systemd-run`, `systemctl --user` (Linux), lues par `doctor` :
`git`, `ssh`, `curl`, `wsl.exe`, `tailscale`. **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-28-j11-relay-distant-mobile-design.md`. Sections utilisées : §2 objectif 9 ;
§3 (numéros, « message de lancement de `pty_host.proto` | relevé par J11i T1 | libre + 10 à + 19 », outils
`systemd-run`) ; §5.2 (repli du magasin, texte du docteur) ; §5.23 « Hôte macOS » (TN3179, `nyris doctor --host`) ;
§5.26 en entier ; §5.29 (`doctor`, `profile`, `--profile`) ; §5.30 (`daemon_settings` : `terminal.linux.*`,
`agents.hibernateAfterHours`, `park.*`) ; §5.31 ligne J11i ; §5.32 (commande « Docteur ») ; §6 « Reconstruction d'un
émulateur stationné (5 000 lignes) ≤ 150 ms (test) » ; §9 (`linux_caps`, `oom_score`, `park_terminal`,
`hibernate_agent`, `doctor_report`, `profile_export_has_no_secret`) ; §10 ligne J11i ; §11 l. 564, 573, 599, 615 et
reports J2 (plafonds), J4 (stationnement), J6 (hibernation) ; §15 R5 (portées), R17, R26, **R39**. Plans amont : J2a
(`terminals/{session.rs,checkpoint.rs,restore.rs}`), J6a et J6b du 2026-12-24 (`AgentState`, `agent_sessions`,
`AgentResume`, chemin d'arrêt), J8a (`consent::human`, sortie 3, `output`), J10e (`net::curl::{locate,
parse_version}`), `2026-12-28-j11a2-*.md`, et pour les lignes du docteur `2026-12-28-j11c-*.md` (Tailscale, relais,
service), `2026-12-28-j11f-*.md` (`ssh`), `2026-12-28-j11g-wsl.md` (`wsl.exe`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone
`/tmp/claude-0/-home-user-nyris/3a01bde6-499f-510e-8503-14e130a67d4a/scratchpad/refs/orca` : `src/main/memory/`
(`agent-process-registry.ts` : idée de l'hibernation des agents finis ; `system-memory-pressure.ts`),
`src/main/orca-profiles/profile-storage-paths.ts` (racines de données séparées, « separate data roots,
export/rollback »), `src/main/environment-doctor/` (forme « une ligne par point »). T3Code (MIT, d'après
`docs/features.md` l. 615, non lu) : protection OOM du service et `doctor`. Forme `systemd-run --user --scope` reprise
d'Orca (spec §5.26). Chaque fichier qui reprend une valeur le dit dans son en-tête ; notices en tâche 7.

**Écarts du plan avec la spec :**
1. Ruling: **aucune requête de lecture des réglages de charge : l'app les lit dans `DoctorReport.settings` (cible
   `DOCTOR_TARGET_DAEMON`) ; `LoadSettingsSet` rend `Empty`** — pourquoi : le §10 ne donne à J11i que 306, 307 et 147,
   et la consigne interdit la réserve — coût si faux : ouvrir Réglages > Ressources coûte un docteur court (lignes du
   démon seulement, sans commande externe).
2. Ruling: **les lignes du docteur portent des faits et des raisons stables (`key`, `state`, `value`, `reason`), pas de
   phrase ; la CLI et l'app les rendent en français par `nyris_runtime::doctor_text`** — pourquoi : convention « messages
   du démon en anglais, texte français dans l'app » (J8a, J9a) ; un docteur distant d'une autre version rend quand même
   un texte lisible — coût si faux : une raison inconnue s'affiche par son code.
3. Ruling: **« en veille » ne prend aucun numéro : un agent hiberné garde sa session J6b ouverte (`ended_at` nul) avec
   `agent_sessions.end_reason = 'hibernated'`, et son `AgentState` (J6a) a `status = IDLE` et `line =
   "hibernated"` (constante `HIBERNATED_LINE`), que l'app traduit « en veille »** — pourquoi : aucun champ n'est réservé
   à J11i pour cela au §10 et la réserve est interdite ; `AgentResume` de J6b n'agit que sur une session ouverte — coût
   si faux : une ligne d'agent valant exactement `hibernated` serait prise pour une veille (négligeable) ; J14 peut
   poser un vrai champ.
4. Ruling: **`nyris profile export` écrit un dossier (`nyris.db` par `VACUUM INTO`, `settings.json`, `keybindings.json`,
   `manifest.json`), pas une archive** — pourquoi : aucun crate d'archive n'est au lock et la spec n'en nomme aucun ; un
   dossier se compresse par l'outil du système — coût si faux : l'utilisateur compresse lui-même.
5. Ruling: **une ligne du docteur dont la source vient d'un plan non fusionné rend `skip` avec la raison
   `module_absent` ; le plan qui pose la source branche la ligne (table des reports)** — pourquoi : J11i « ne dépend que
   de J11a2 » (§10) et peut partir avant J11c, J11f, J11g — coût si faux : un docteur incomplet jusqu'au branchement.
6. Ruling: **plafonds : un échec de la portée au lancement (sortie de `systemd-run` en moins de 1 s avec un code non
   nul et la ligne « Failed to start transient scope unit ») relance le shell une fois sans préfixe, marque les plafonds
   indisponibles et le journalise** — pourquoi : la vérification préalable (cgroup v2, gestionnaire de l'utilisateur)
   peut se tromper (session fermée, *lingering* retiré) ; « jamais un terminal qui ne s'ouvre pas » — coût si faux : une
   ligne d'erreur de `systemd-run` visible un instant dans le terminal.
7. Ruling: **les chemins `/proc` et `/sys/fs/cgroup` passent par une racine injectable (`load::Sys`) ; le démon ne lit la
   variable `NYRIS_TEST_SYS_ROOT` que sous `cfg(debug_assertions)`** — pourquoi : aucun test ne touche le cgroup ni
   l'OOM de la machine — coût si faux : aucun en production (constructions `--release`).
8. Ruling: **`nyris profile rollback` refuse tant que le démon du profil répond (« Arrêtez Nyris pour ce profil :
   `nyris shutdown` », sortie 1) ; il est destructif au sens de J8 (humain ou `--yes`, sinon sortie 3)** — pourquoi :
   remplacer la base d'un démon vivant la corromprait — coût si faux : un geste de plus.

## Numéros (table du §10 de la spec, colonnes voisines)

| Ressource | J11a2 | J11g | **J11i** | J11j | Réserve |
|---|---|---|---|---|---|
| `Request` | 260–262, 319 (champ) | 300–302 | **306–307** | 308–310 | 313–318 |
| `Response` | 130–131 | 145 | **147** | 148 | 150–154 |
| `Event` | 45 | — | **—** | — | 52–54 |
| `AppCommand` | — | — | **—** | — | 33–34 |
| Champs partagés | `Hello.delegation` 17, `HelloAck.link` 18, `Device` 17–26, `Status` 22–23, `Error` 16–17, `TerminalInfo.opened_by` 40, `ClientKind.PEER` 14, `RejectReason` 14–16, `TerminalAttach.observer` 15 | — | **`TerminalInfo.parked` 39, lancement du pty-host (§3)** | `Workspace` 64–65, `WorkspaceCreate` 33 | voir §3 |
| Migration | `0016_link_hosts.sql` (tout J11, §15 R26) | — | **—** | — | — |
| Capacité | `link.v1` | `wsl.v1` | **`load.v1`** | `environments.v1` | — |

**Ce plan, numéro par numéro** (§5.31) : `Request` 306 `load_settings_set`, 307 `doctor` ; `Response` 147
`doctor_report` ; aucun événement ; `TerminalInfo.parked` 39 ; `Spawn.oom_score_adj` = premier numéro libre de `Spawn`
après J6 à J9, + 10 (sur `main`, `Spawn` va de 1 à 7 et aucun plan J6 à J10 n'y ajoute de champ : **18**, relevé en
T1). Capacité du pty-host `pty.oom_score_adj.v1`. Réglages dans `daemon_settings` (J5a) : `terminal.linux.memoryMax`,
`terminal.linux.memorySwapMax`, `terminal.linux.tasksMax`, `agents.hibernateAfterHours`, `park.afterMinutes`. Aucune
table ni colonne neuve (si une s'imposait : `ensure_j11_columns()`, §15 R26).

**Règles de la table** (§10) : un plan qui manque de place prend dans la réserve par un amendement écrit dans ce
tableau, dans son propre plan **et** dans la spec, avant tout code ; il ne déborde jamais sur le bloc d'un autre ; si un
numéro a été pris par un plan amont à sa fusion, la tâche 1 du plan qui le découvre renumérote et met à jour les tables
avant tout le reste. J11i ne prend rien dans la réserve.

**Portées** (`link/scope.rs`, §15 R5) : `load_settings_set` → `LocalOnly` ; `doctor` → `Control`. `mutates()` :
`load_settings_set`.

## Lignes de `docs/features.md` (§11)

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 564 plafonds des terminaux sous Linux | T2 | T7 `[x]` |
| 615 protection OOM, `doctor` | T3, T6 | T7 `[x]` |
| 599 profils, export, retour | T6 ; identité du lien → J11c | T7 `[x]` |
| 263 (J6) hibernation des agents | T5 (report de J6 vers J11i) | T7 `[x]` |
| 573 démon sans fenêtre | J11c ; « profil servi » : T6 (`nyris --profile <nom> serve`) ; navigateur → J12 | T7 complète le renvoi (case laissée à J11c) |
| 492 (J8) `profile state exports|rollback` | T6 (hors §11) | T7 : relue ; `[x]` si elle renvoie à J11, sinon renvoi complété |
| Report J2 (plafonds) et J4 (stationnement côté démon) | T2, T4 | T7 : renvois de J2 et J4 complétés |

## Fusion avec J11g (fichiers partagés)

J11g et J11i tournent ensemble. Le second fusionné garde les lignes des deux (règle de J6) :

| Fichier | J11g ajoute | J11i ajoute |
|---|---|---|
| `proto/nyris/v1/hosts.proto` | section `// J11g (wsl.v1)` | section `// J11i (load.v1)` |
| `proto/nyris/v1/daemon.proto` | bras 300–302, 145 | bras 306–307, 147 |
| `proto/nyris/v1/terminal.proto` | — | `TerminalInfo.parked` 39 |
| `proto/nyris/v1/pty_host.proto` | — | `Spawn.oom_score_adj` |
| `crates/nyris-protocol/src/lib.rs` | `CAP_WSL` | `CAP_LOAD` |
| `crates/nyris-daemon/src/server.rs` | bras, `ClientCaps.wsl`, `mutates` | bras, `ClientCaps.load`, `mutates` |
| `crates/nyris-daemon/src/link/scope.rs` | règles de 300–302 | règles de 306–307 |
| `crates/nyris-runtime/src/client.rs` | `wsl_*` | `load_settings_set`, `doctor` |
| `crates/nyris-cli/src/main.rs` | `wsl` | `--profile`, `doctor`, `profile` |
| `crates/nyris-app/src/commands.rs` | « Ajouter une machine… » (WSL) | « Docteur » |
| `crates/nyris-app/src/settings_window/mod.rs` | Machines > WSL | pane Ressources |
| `crates/nyris-daemon/src/load/doctor.rs` | sonde `wsl` (`hosts::wsl::status`) si J11i est fusionné d'abord | ligne `wsl` (sonde locale si J11g n'est pas fusionné) |
| `THIRD_PARTY_NOTICES.md`, `docs/features.md` | WSL | charge, profils |

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7**, une voie, un seul agent lourd (J11g tourne à côté dans son worktree).

| Phase | Tâches | Fichiers touchés |
|---|---|---|
| 1 contrat | 1 | `proto/nyris/v1/{hosts.proto,daemon.proto,terminal.proto,pty_host.proto}`, `nyris-protocol/src/lib.rs`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{load/{mod.rs,settings.rs,sys.rs},server.rs,lib.rs,link/scope.rs}`, `nyris-daemon/tests/load.rs` |
| 2 charge | 2, 3 | `nyris-daemon/src/{load/{caps.rs,oom.rs},terminals/mod.rs,main.rs}`, `nyris-pty-host/src/{unix_pty.rs,session.rs,server.rs}`, `nyris-app/src/settings_window/{mod.rs,resources.rs}` |
| 3 mémoire | 4, 5 | `nyris-daemon/src/{load/{park.rs,hibernate.rs},terminals/{session.rs,restore.rs,mod.rs},agents/*}`, pastille d'agent de l'app (J6a) |
| 4 exploitation | 6 | `nyris-daemon/src/{load/doctor.rs,db.rs}`, `nyris-runtime/src/{paths.rs,doctor_text.rs}`, `nyris-cli/{Cargo.toml,src/{main.rs,doctor.rs,profile.rs}}`, `nyris-app/src/{main.rs,doctor_view.rs,commands.rs}`, `nyris-daemon/Cargo.toml` |
| 5 fin | 7 | `nyris-daemon/tests/load_e2e.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

**Fichiers que J11i crée :** `crates/nyris-daemon/src/load/{mod.rs,settings.rs,sys.rs,caps.rs,oom.rs,park.rs,
hibernate.rs,doctor.rs}`, `crates/nyris-daemon/tests/{load.rs,load_e2e.rs}`, `crates/nyris-runtime/src/doctor_text.rs`,
`crates/nyris-cli/src/{doctor.rs,profile.rs}`, `crates/nyris-cli/tests/profile.rs`,
`crates/nyris-app/src/{doctor_view.rs,settings_window/resources.rs}`.

## Global Constraints

Reprises de la spec, mot pour mot entre « », pour ce qui touche J11i.

**Plafonds et OOM**
- « **Plafonds des terminaux sous Linux** (l. 564, J2 §8). Ruling: **désactivés par défaut ; réglés, chaque shell part
  dans son scope systemd utilisateur : le démon préfixe la commande donnée au pty-host par `systemd-run --user --scope
  --quiet -p MemoryMax=… -p MemorySwapMax=… -p TasksMax=… --`** » ; « le pty-host ne change pas ; le noyau tue le plus
  gros processus du terminal, pas le démon » ; « sans cgroup v2 ni *lingering*, aucun plafond (le journal et `nyris
  doctor` le disent). Réglages `terminal.linux.memoryMax` (≥ 256 Mio), `memorySwapMax`, `tasksMax`. »
- « **OOM** (l. 615) : sous Linux, démon et pty-host à `oom_score_adj` 0, shells à 300 (écrit dans
  `/proc/<pid>/oom_score_adj`, permis sans privilège à la hausse). » R39 : « `oom_score_adj` posé dans le `pre_exec` du
  pty-host, par un champ du message de lancement de `pty_host.proto` (§3). »
- `systemd-run` cherché comme les CLI de J5d (`forge::exec::locate_named` : `PATH` de connexion, puis celui du démon),
  puis `/usr/bin/systemd-run` ; arguments en tableau, valeurs entières en octets ; jamais de shell.

**Stationnement et hibernation**
- « **Stationnement côté démon** (J4 §5.12). Ruling: **un terminal sans client attaché et sans sortie depuis 15 minutes
  rend son émulateur ; le démon garde le journal et le dernier point de reprise de J2 et reconstruit l'émulateur à
  l'attache ou à la première sortie ; `TerminalInfo.parked` (39)** » ; « Une requête du terminal (DA, DSR) réveille
  l'émulateur avant de répondre. » Budget (§6) : « Reconstruction d'un émulateur stationné (5 000 lignes) | ≤ 150 ms
  (test) ».
- « **Hibernation des agents** (J6 l. 263). Ruling: **désactivée par défaut (`agents.hibernateAfterHours`) ; un agent
  `done` au repos depuis ce délai, dans un terminal sans client, est arrêté par le chemin d'arrêt de J6, marqué « en
  veille » et repris sur sa session au premier focus, attache ou message ; jamais un agent `working` ou `blocked`** ».

**Docteur et profils**
- « **`nyris doctor`** (l. 615) : démon et pty-host (versions, verrou), `git`, `ssh`, `curl`, `wsl.exe`, CLI d'agents,
  partage et adresses, magasin de secrets (trousseau ou fichier), Tailscale, relais, service et *lingering*, cgroup v2 et
  `systemd-run`, espace disque ; une ligne par point, `--json`, `--host` ; requête `Doctor { target }` (démon, hôte,
  recette, environnement), réponse `DoctorReport`. » Texte du repli (§5.2) : « Trousseau indisponible : clés gardées
  dans un fichier protégé ». §5.23 : « depuis macOS 15, un processus lancé depuis SSH perd l'accès au réseau local à la
  fin de la session (TN3179, relevé par Orca) ; `nyris doctor --host` le diagnostique. »
- « **Profils** (l. 599). Ruling: **un profil est une racine de données séparée : `nyris --profile <nom>` (et l'app lancée
  avec `--profile`) pose `NYRIS_HOME=<racine>/profiles/<nom>` ; chaque profil a son démon, son socket, sa base, ses
  éléments de trousseau (empreinte du chemin, §5.2) ; `nyris profile list|create|export|rollback` : `export` écrit une
  archive (base, réglages, dispositions ; **jamais** de secret ni de jeton) ; avant chaque migration de la base, le démon
  garde un instantané que `rollback` remet** » (archive : Ruling 4 ; éléments du trousseau : espace de noms de §15 R15,
  aléatoire par base, donc distinct par profil). R17 : « `profile export` et les journaux ne les contiennent jamais
  (test `profile_export_has_no_secret`) ».
- Sortie de la CLI (J8) : objets nus en `--json`, codes 0, 1, 2, 3, 124 ; « Ce démon ne gère pas <capacité> : mettez-le à
  jour » sans `load.v1`.

**Sécurité** : aucun secret en base, journal, argument ou variable d'environnement ; secrets par le magasin de
`nyris_link::secrets` (trousseau du système, repli fichier dit) ; aucune ligne du docteur ne lit un secret ni le contenu
d'un fichier d'identifiants (versions des CLI seulement).

**Interface** : direction « Atelier » (graphite `#0e0f11`, barre de gauche `#121316`, un seul accent ambre `#e0a458`
réservé au focus, au non-lu, à un setup en cours et à la ligne de dépôt) ; « en veille » et l'état des lignes du docteur
en mot et en icône, jamais par la couleur seule, jamais en ambre ; textes en français ; **toute taille fixe par
`nyris_ui::zoom::scaled(px, cx)`**.

**Machine et tests**
- Au plus deux agents lourds sur la machine (celui-ci et celui de J11g) ; avant toute construction lourde `uptime`.
- Portes, à chaque tâche une fois au vert : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` ;
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p <crates> -- --test-threads=3 <filtres>` ; `nice -n 10
  cargo clippy -j 3 --workspace --all-targets -- -D warnings` ; `cargo fmt --all --check`.
- Porte Windows (toute tâche qui touche le démon ou le pty-host) : faux compilateur C, puis `nice -n 10 cargo clippy -j 3
  --target x86_64-pc-windows-msvc -p nyris-daemon --all-targets -- -D warnings` (script de J9a ; cible absente → noté
  dans le rapport). Les branches `#[cfg(target_os = "linux")]` compilent sans avertissement ailleurs.
- **Aucun test ne touche le cgroup ni l'OOM de la machine** : faux `systemd-run` (script du test qui note ses arguments
  puis exécute ce qui suit `--`), racine `Sys` injectable (Ruling 7) ; les tests qui lisent `/proc/<pid>/oom_score_adj`
  d'un shell de test ne tournent que sous Linux et n'écrivent que vers le haut.
- Aucun processus laissé ; attentes d'un état réel à échéance (`test_support::until`), jamais de `sleep` fixe ; horloge
  simulée (`tokio::time::pause`) pour 15 min et les heures d'hibernation, sur `Terminals::bare()` (J2) dans le crate.
- Aucun code GPL lu ; aucune commande réseau ; aucun implémenteur ne lance `nyris-app`.

## Review Focus

1. **Une injection par les réglages de plafonds** : valeurs hors bornes ou non numériques refusées avant tout lancement ;
   argv de `systemd-run` en tableau, valeurs entières en octets, aucune chaîne venue de l'utilisateur. → T1
   (`load_settings_validated`), T2 (`caps_args_golden`).
2. **Un plafond qui empêche d'ouvrir un terminal** : cgroup v2 absent, gestionnaire de l'utilisateur absent,
   `systemd-run` absent ou qui échoue → le shell part sans plafond, le journal et le docteur le disent. → T2
   (`caps_unavailable_starts_uncapped`, `caps_scope_failure_relaunches`).
3. **Un écran reconstruit différent** : terminal stationné puis réattaché → image identique ; DA ou DSR reçu pendant le
   stationnement → réponse juste, envoyée après la reconstruction. → T4 (`park_rebuild_identical`,
   `park_wakes_on_da_dsr`).
4. **Un agent endormi au travail** : `working` ou `blocked` au-delà du délai → jamais arrêté ; `done` avec un client
   attaché → jamais ; `done` sans client → arrêté, « en veille », repris à l'attache. → T5 (`hibernate_agent`,
   `hibernate_never_working_or_blocked`).
5. **Un export ou un docteur qui emporte un secret** : secrets du repli fichier, jeton local, fichiers `askpass`, points
   de notification, clés : absents de l'export et du rapport. → T6 (`profile_export_has_no_secret`,
   `doctor_no_secrets`).
6. **Un retour en arrière sous un démon vivant** : `rollback` refusé tant que le démon du profil répond. → T6
   (`profile_rollback_refuses_running_daemon`).

---

### Task 1 : contrat `load.v1`, `TerminalInfo.parked`, champ OOM du pty-host, réglages

**Files :** Create `crates/nyris-daemon/src/load/{mod.rs,settings.rs,sys.rs}`, `crates/nyris-daemon/tests/load.rs` ;
Modify `proto/nyris/v1/{hosts.proto,daemon.proto,terminal.proto,pty_host.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,lib.rs,link/scope.rs}` ; Test :
`#[cfg(test)]` de `nyris-protocol/src/lib.rs`, `settings.rs`, `link/scope.rs`, `tests/load.rs`.

**Interfaces :**
- Consumes : `hosts.proto` et sa règle des sections (J11e T1 ; absent → créé ici : `package nyris.v1`, en-tête
  « sections par sous-plan », sections vides `// J11e (hosts.v1)` à `// J11j (environments.v1)`, importé par
  `daemon.proto`) ; `link::scope::rule` et `Rule::{Control, LocalOnly}` (J11a2 T4, noms à relire) ; `daemon_settings`
  et ses aides de lecture et d'écriture (J5a) ; `ClientCaps`, `CAPABILITIES`, `dispatch`, `mutates` (`server.rs`) ;
  `require` du client (J5a).
- Produces :
  - `hosts.proto`, section `// J11i (load.v1)` :
    - `LoadSettings { uint64 memory_max = 1; uint64 memory_swap_max = 2; uint32 tasks_max = 3; uint32
      hibernate_after_hours = 4; uint32 park_after_minutes = 5; bool caps_available = 6; string caps_reason = 7; }` (0 =
      sans plafond ou désactivé ; `caps_reason` : raison stable de T2) ;
    - `LoadSettingsSet { optional uint64 memory_max = 1; optional uint64 memory_swap_max = 2; optional uint32 tasks_max =
      3; optional uint32 hibernate_after_hours = 4; optional uint32 park_after_minutes = 5; }` (réponse `Empty`) ;
    - `enum DoctorTarget { DOCTOR_TARGET_HOST = 0; DOCTOR_TARGET_DAEMON = 1; DOCTOR_TARGET_RECIPE = 2;
      DOCTOR_TARGET_ENVIRONMENT = 3; }` ; `Doctor { DoctorTarget target = 1; string name = 2; }` (`name` : recette ou
      environnement, J11j) ;
    - `enum DoctorState { DOCTOR_STATE_OK = 0; DOCTOR_STATE_WARN = 1; DOCTOR_STATE_FAIL = 2; DOCTOR_STATE_SKIP = 3; }` ;
      `DoctorLine { string key = 1; DoctorState state = 2; string value = 3; string reason = 4; }` ;
    - `DoctorReport { string host_id = 1; string machine_name = 2; string os = 3; DoctorTarget target = 4; repeated
      DoctorLine lines = 5; LoadSettings settings = 6; int64 at_ms = 7; }`.
  - `daemon.proto` : `Request` 306 `LoadSettingsSet load_settings_set`, 307 `Doctor doctor` ; `Response` 147
    `DoctorReport doctor_report` ; commentaires `// J11i (load.v1)`.
  - `terminal.proto` : `TerminalInfo { … bool parked = 39; }` (commentaire « J11i : émulateur rendu, journal gardé »).
  - `pty_host.proto` : `Spawn { … optional int32 oom_score_adj = 18; }` (numéro relevé au Step 0 ; commentaire
    « capacité pty.oom_score_adj.v1 : écrit dans /proc/self/oom_score_adj de l'enfant avant execve ; Linux seulement »).
  - `nyris-protocol` : `pub const CAP_LOAD: &str = "load.v1"; pub const PTY_CAP_OOM_SCORE_ADJ: &str =
    "pty.oom_score_adj.v1";`.
  - `client.rs` : `load_settings_set(&self, s: v1::LoadSettingsSet) -> Result<(), ClientError>` ; `doctor(&self,
    target: v1::DoctorTarget, name: &str) -> Result<v1::DoctorReport, _>` (chacune `require(CAP_LOAD)`).
    `ClientKind::Desktop` et `Cli` annoncent `load.v1`.
  - `settings.rs` :
    - `pub(crate) const MIN_MEMORY_MAX: u64 = 256 * 1024 * 1024; pub(crate) const MIN_TASKS_MAX: u32 = 32; pub(crate)
      const MAX_HIBERNATE_HOURS: u32 = 720; pub(crate) const DEFAULT_PARK_MINUTES: u32 = 15; pub(crate) const
      PARK_MINUTES_RANGE: RangeInclusive<u32> = 5..=1440;` ;
    - `pub(crate) struct Load { pub memory_max: u64, pub memory_swap_max: u64, pub tasks_max: u32, pub hibernate_after:
      Option<Duration>, pub park_after: Option<Duration> }` ; `pub(crate) fn read(db: &Db) -> Load` (clés de
      `daemon_settings` de la section « Numéros » ; absentes → plafonds 0, veille désactivée, stationnement 15 min) ;
    - `pub(crate) fn validate(cur: &Load, set: &v1::LoadSettingsSet, linux: bool) -> Result<Load, v1::Error>` (pur :
      `memory_max` 0 ou ≥ 256 Mio ; `memory_swap_max` sans `memory_max` → `invalid_argument` ; `tasks_max` 0 ou ≥ 32 ;
      `hibernate_after_hours` ≤ 720 ; `park_after_minutes` 0 (jamais) ou dans la plage ; un plafond non nul hors Linux →
      `unsupported`) ; `pub(crate) async fn set(state, s) -> Result<(), v1::Error>` (écrit les clés, avertit T2, T4, T5
      par un `watch`).
  - `sys.rs` : `pub(crate) struct Sys { pub root: PathBuf }` (`/` en production ; `NYRIS_TEST_SYS_ROOT` sous
    `cfg(debug_assertions)`, Ruling 7) ; `pub(crate) fn path(&self, abs: &str) -> PathBuf`.
  - `server.rs` : `CAPABILITIES` gagne `CAP_LOAD` ; `ClientCaps { …, load: bool }` ; bras 306 → `settings::set`, bras 307
    → `unsupported` (« not yet ») jusqu'à T6 ; `mutates()` gagne `LoadSettingsSet` ; `TerminalInfo.parked` rempli à
    faux jusqu'à T4.
  - `link/scope.rs` : `load_settings_set` → `LocalOnly`, `doctor` → `Control`.
- [ ] **Step 0 : numéros libres** : `grep -nE "= (30[67]);" proto/nyris/v1/daemon.proto`, `grep -nE "= 147;"
  proto/nyris/v1/daemon.proto` dans les oneofs ; `grep -n "= 39;" ` dans `TerminalInfo` de `terminal.proto` → aucun
  pris. **Champ du pty-host (§3, « relevé par J11i T1 »)** : `grep -n "message Spawn" -A15 proto/nyris/v1/pty_host.proto`
  → plus grand numéro `n` (7 sur `main` à `788e0d1`) ; relire dans les plans J6 à J9 fusionnés tout ajout à `Spawn` ;
  numéro retenu = (`n` + 1) + 10, soit 18 si rien n'a bougé ; l'écrire dans la table de ce plan et dans la ligne « message
  de lancement de `pty_host.proto` » du §3 de la spec (relevé, pas une prise dans la réserve). Si `hosts.proto` existe,
  relire sa règle des sections et s'y conformer.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `load_messages_roundtrip` (`LoadSettingsSet` avec deux champs posés et trois absents ;
    `DoctorReport` à deux lignes et `settings` → identiques) ; `terminal_info_without_parked_reads` (un `TerminalInfo`
    de J2 → `parked == false`) ; `spawn_without_oom_reads` (`Spawn` de J0 → `oom_score_adj` absent).
  - `settings.rs` : `load_settings_validated` (`memory_max` 100 Mio → `invalid_argument` ; 256 Mio → accepté ;
    `memory_swap_max` seul → refusé ; `tasks_max` 10 → refusé ; `hibernate_after_hours` 721 → refusé ;
    `park_after_minutes` 2 → refusé, 0 → « jamais » ; `memory_max` posé avec `linux = false` → `unsupported`).
  - `scope.rs` : `scope_rule_exhaustive` étendu (306 `LocalOnly`, 307 `Control`).
  - `tests/load.rs` (démon réel) : `load_settings_persist` (écrit, démon relancé, relu par `settings::read` à travers
    `Doctor { DAEMON }` après T6 ; avant T6, par la base) ; `load_settings_set_local_only` (téléphone appairé `control` →
    refusé par la règle `LocalOnly`) ; `hello_ack_announces_load`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3 load_
  terminal_info_without spawn_without scope_rule hello_ack_announces_load` → FAIL.
- [ ] **Step 3 :** écrire le contrat, les constantes, les méthodes, les bras, `settings.rs`, `sys.rs`.
- [ ] **Step 4 :** même commande → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « protocole : load.v1, terminal stationné, champ OOM du pty-host, réglages de charge ».

### Task 2 : plafonds des terminaux sous Linux par `systemd-run --user --scope`

**Files :** Create `crates/nyris-daemon/src/load/caps.rs`, `crates/nyris-app/src/settings_window/resources.rs` ; Modify
`crates/nyris-daemon/src/{terminals/mod.rs,load/mod.rs}`, `crates/nyris-app/src/settings_window/mod.rs` ; Test :
`#[cfg(test)]` de `caps.rs`, `resources.rs`, `tests/load.rs`.

**Interfaces :**
- Consumes : `Load` et son `watch` (T1) ; `Sys` (T1) ; `forge::exec::locate_named` (J5d, `PATH` de connexion puis du
  démon) ; `Terminals::create` et le `v1::Spawn` qu'il construit, `Terminals::relaunch` (J2) ; sortie d'un terminal
  (`TerminalExited`, J2) ; `Settings` de l'app, pane de Réglages (`settings_window/mod.rs`) ; `client.doctor` (T1, lu en
  T6).
- Produces (en-tête : forme d'Orca, spec §5.26) :
  - `caps.rs` :
    - `pub(crate) enum Availability { Ready { bin: PathBuf }, Unavailable(&'static str) }` (raisons : `not_linux`,
      `cgroup_v2_missing`, `user_manager_missing`, `systemd_run_missing`, `scope_failed`) ;
    - `pub(crate) fn availability(sys: &Sys, xdg_runtime_dir: Option<&Path>, bin: Option<PathBuf>) -> Availability`
      (pur hors lecture de fichiers : `<root>/sys/fs/cgroup/cgroup.controllers` présent, `<XDG_RUNTIME_DIR>/systemd/
      private` présent, binaire trouvé) ; relue au démarrage et à chaque `LoadSettingsSet` ;
    - `pub(crate) fn prefix(bin: &Path, load: &Load) -> Vec<String>` (pur : vide si aucun plafond ; sinon `[bin,
      "--user", "--scope", "--quiet", "-p", "MemoryMax=<octets>", "-p", "MemorySwapMax=<octets>", "-p",
      "TasksMax=<n>", "--"]` avec les seules propriétés posées, dans cet ordre) ;
    - `pub(crate) fn scope_failed(exit_code: i32, elapsed: Duration, first_output: &[u8]) -> bool` (pur : code non
      nul, moins de 1 s, `Failed to start transient scope unit` dans les premiers octets).
  - `terminals/mod.rs` (J2) : `create` préfixe `Spawn.argv` par `prefix` quand `Availability::Ready` et des plafonds
    sont posés ; un shell dont la sortie vérifie `scope_failed` est relancé une fois sans préfixe (`relaunch`), les
    plafonds passent `Unavailable("scope_failed")` jusqu'au prochain `LoadSettingsSet`, une ligne `warn` au journal ;
    plafonds posés mais indisponibles → shell sans préfixe, une ligne `warn` par démarrage (pas par terminal).
  - `settings_window/resources.rs` (app) : pane « Ressources » (hôte local ; Linux seulement pour la section des
    plafonds) : « Mémoire max. par terminal » (Désactivé, 512 Mio, 1 Gio, 2 Gio, 4 Gio, 8 Gio), « Swap max. » (mêmes
    choix), « Processus max. » (Désactivé, 256, 512, 1024, 4096) ; état lu dans `DoctorReport.settings` (Ruling 1) :
    « Plafonds indisponibles : <raison en français> » sous la section quand `caps_available` est faux ; écriture par
    `load_settings_set` ; lignes de 28 px par `zoom::scaled`.
- [ ] **Step 1 : tests rouges** :
  - `caps.rs` : `caps_args_golden` (mémoire 1 Gio, swap 0, tâches 512 → `[bin, "--user", "--scope", "--quiet", "-p",
    "MemoryMax=1073741824", "-p", "TasksMax=512", "--"]` ; aucun plafond → vide) ; `caps_availability_reasons` (racine
    de test sans `cgroup.controllers` → `cgroup_v2_missing` ; sans `systemd/private` → `user_manager_missing` ; sans
    binaire → `systemd_run_missing`) ; `scope_failed_rules`.
  - `tests/load.rs` (Linux seulement ; faux `systemd-run` en tête du `PATH` de connexion simulé, racine `Sys` de test
    avec `cgroup.controllers`, `XDG_RUNTIME_DIR` de test avec `systemd/private`) : `linux_caps` (§9 : plafonds posés →
    nouveau terminal : argv relevé par le faux égal au golden suivi du shell ; le shell répond à `echo ok` ; plafonds
    retirés → argv sans préfixe) ; `caps_unavailable_starts_uncapped` (racine sans cgroup v2 → shell sans préfixe,
    journal « caps unavailable: cgroup_v2_missing » une fois pour deux terminaux) ; `caps_scope_failure_relaunches`
    (faux qui imprime « Failed to start transient scope unit » et sort 1 → le terminal vit, relancé sans préfixe, une
    seule relance).
  - `resources.rs` : `caps_section_linux_only` (faux démon `os = "macos"` → section absente) ; `caps_choice_sends_set`
    (« 1 Gio » → `LoadSettingsSet { memory_max: 1073741824 }`) ; `caps_unavailable_reason_shown`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 caps_ scope_failed linux_caps` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; les tests de terminaux de J2 restent verts ; portes ; porte Windows.
- [ ] **Step 5 :** commit « charge : plafonds des terminaux sous Linux par systemd-run ».

### Task 3 : protection OOM (démon et pty-host à 0, shells à 300)

**Files :** Create `crates/nyris-daemon/src/load/oom.rs` ; Modify `crates/nyris-daemon/src/{main.rs,terminals/mod.rs}`,
`crates/nyris-pty-host/src/{main.rs,unix_pty.rs,session.rs,server.rs}` ; Test : `#[cfg(test)]` de `oom.rs`,
`unix_pty.rs`, `crates/nyris-pty-host/src/server.rs`, `tests/load.rs`.

**Interfaces :**
- Consumes : `Spawn.oom_score_adj`, `PTY_CAP_OOM_SCORE_ADJ` (T1) ; `UnixPtySpawnConfig` et le chemin `fork`/`execve`
  de `spawn_unix_pty` (pty-host, appels async-signal-safe seulement après `fork`) ; `HostHello.capabilities` du
  pty-host ; `PtyHostClient::supports` (`pty_host.rs`) ; `Sys` (T1).
- Produces :
  - `oom.rs` :
    - `pub(crate) const SHELL_OOM_SCORE_ADJ: i32 = 300; pub(crate) const SELF_OOM_SCORE_ADJ: i32 = 0;` ;
    - `pub(crate) fn read(sys: &Sys, pid: Option<u32>) -> Option<i32>` (`/proc/self/oom_score_adj` ou
      `/proc/<pid>/oom_score_adj`) ; `pub(crate) fn lower_self(sys: &Sys) -> Result<(), io::Error>` (n'écrit que si la
      valeur lue diffère de 0 ; `EACCES` → erreur rendue) ;
    - au démarrage du démon (Linux) : `lower_self` ; échec → une ligne `warn` au journal et l'état gardé pour le
      docteur (`oom_not_zero`).
  - pty-host (Linux) : `main.rs` abaisse son propre `oom_score_adj` à 0 comme le démon (même règle, sans dépendance au
    démon) ; `HostHello.capabilities` gagne `pty.oom_score_adj.v1` ; `UnixPtySpawnConfig { …, oom_score_adj:
    Option<i32> }` ; dans l'enfant, après `fork` et avant `execve` : ouverture de `/proc/self/oom_score_adj` (chemin et
    octets de la valeur préparés **avant** `fork`), écriture, fermeture ; un échec est ignoré dans l'enfant (aucun
    appel non sûr) ; hors Linux, le champ est ignoré.
  - `terminals/mod.rs` (J2) : `Spawn.oom_score_adj = Some(300)` si le pty-host annonce la capacité ; après `SpawnOk`,
    le démon relit `/proc/<pid>/oom_score_adj` et journalise un écart (une fois par démarrage).
- [ ] **Step 1 : tests rouges** :
  - `oom.rs` : `oom_read_and_lower` (racine `Sys` de test : fichier `proc/self/oom_score_adj` à `200` → `lower_self`
    écrit `0` ; à `0` → rien d'écrit ; fichier en lecture seule → erreur rendue).
  - pty-host `server.rs` : `host_hello_announces_oom_cap` (Linux : capacité présente ; ailleurs : absente).
  - pty-host `unix_pty.rs` (Linux) : `child_oom_score_adj_written` (`spawn_unix_pty` avec `Some(300)` de `sh -c 'cat
    /proc/self/oom_score_adj'` → sortie `300`).
  - `tests/load.rs` (Linux) : `oom_score` (§9 : nouveau terminal → `/proc/<pid du shell>/oom_score_adj == 300` ; le
    démon et le pty-host de test lisent `0` quand le test les lance à `0` ; avec le préfixe `systemd-run` de T2 (faux),
    la valeur suit l'`execve` : `300`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-pty-host -- --test-threads=3 oom_ host_hello_announces_oom
  child_oom` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows (le chemin Windows de ConPTY ne lit pas le champ).
- [ ] **Step 5 :** commit « charge : le noyau tue un shell avant le démon (oom_score_adj) ».

### Task 4 : stationnement des terminaux côté démon

**Files :** Create `crates/nyris-daemon/src/load/park.rs` ; Modify `crates/nyris-daemon/src/terminals/{session.rs,
restore.rs,mod.rs}`, `crates/nyris-app/src/settings_window/resources.rs` ; Test : `#[cfg(test)]` de `park.rs`,
`terminals/mod.rs`, `resources.rs`, `tests/load.rs`.

**Interfaces :**
- Consumes : `Load.park_after` et son `watch` (T1) ; la tâche de session de J2 (`session.rs` : `Cmd`, `View`, son
  `Emulator`, `Store`, `checkpoint::write`, le journal) ; la reconstruction de J2 au redémarrage du démon (`restore.rs`,
  point de reprise puis rejeu du journal ; nom de la fonction à relire) ; `Terminals::attach`, `detach`,
  `disconnected`, compte des clients attachés (pilote et observateurs, J2 et J11a2 `TerminalAttach.observer`) ;
  `Terminals::bare()` (tests J2) ; `TerminalInfo.parked` (T1).
- Produces :
  - `park.rs` :
    - `pub(crate) const SCAN_EVERY: Duration = 60 s;` ;
    - `pub(crate) fn due(attached: usize, last_output: Instant, now: Instant, after: Duration, parked: bool) -> bool`
      (pur : aucun client, pas déjà stationné, `now - last_output ≥ after`) ;
    - tâche du démon : toutes les 60 s, chaque terminal vivant qui vérifie `due` reçoit `Cmd::Park` ; aucune action
      quand `park_after` est `None`.
  - `session.rs` (J2) : `Cmd::Park` : point de reprise écrit (`checkpoint::write`) puis émulateur et vues lâchés ;
    l'état garde le journal et le décalage ; `Cmd` d'attache, de défilement, de recherche, d'inspection et toute sortie
    du PTY sur un terminal stationné → `unpark()` d'abord (point de reprise + rejeu du journal depuis son décalage,
    code de `restore.rs` partagé), puis la commande ; une sortie qui porte une requête DA ou DSR est donc lue par
    l'émulateur reconstruit, qui répond ; `pub(crate) fn parked(&self) -> bool`.
  - `terminals/mod.rs` : `TerminalInfo.parked` rempli ; `pub(crate) fn park_now(&self, id: &str)` (sert J11j :
    « Mettre en veille stationne d'abord les terminaux »).
  - `resources.rs` (app) : « Stationner un terminal inactif après » (Jamais, 15 min, 30 min, 1 h).
- [ ] **Step 1 : tests rouges** :
  - `park.rs` : `park_due_rules` (client attaché → faux ; 14 min 59 s → faux ; 15 min → vrai ; déjà stationné → faux).
  - `terminals/mod.rs` (`Terminals::bare()`, `tokio::time::pause`) : `park_terminal` (§9 : terminal sans client, 15 min
    sans sortie → `parked`, émulateur lâché ; attache → `parked == false`, instantané rendu) ;
    `park_rebuild_identical` (5 000 lignes écrites, instantané pris ; stationné puis réattaché → instantané égal octet
    pour octet) ; `park_wakes_on_da_dsr` (stationné ; le programme écrit `ESC [ c` puis `ESC [ 6 n` → réponses DA et
    position du curseur justes écrites dans l'entrée du PTY, après reconstruction) ; `park_output_unparks` (une sortie
    → `parked == false`, texte présent dans l'écran) ; `park_disabled` (`park_after = None` → jamais).
  - `tests/load.rs` : `park_rebuild_5000_lines_150ms` (§6 : démon réel, 5 000 lignes, `park_now`, puis `TerminalAttach`
    → premier instantané reçu en ≤ 150 ms, mesure écrite dans le rapport) ; `terminal_list_shows_parked`.
  - `resources.rs` : `park_choice_sends_set`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 park_ terminal_list_shows_parked` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; les tests de reprise de J2 (redémarrage du démon) restent verts ; portes ; porte Windows.
- [ ] **Step 5 :** commit « charge : stationnement des terminaux inactifs dans le démon ».

### Task 5 : hibernation des agents finis

**Files :** Create `crates/nyris-daemon/src/load/hibernate.rs` ; Modify `crates/nyris-daemon/src/{agents/*,
terminals/mod.rs}` (points de reprise), la pastille d'agent de l'app (J6a : `agent_badge` ou titre d'onglet, chemin à
relire), `crates/nyris-app/src/settings_window/resources.rs` ; Test : `#[cfg(test)]` de `hibernate.rs`, de la pastille,
`tests/load.rs`.

**Interfaces :**
- Consumes : `Load.hibernate_after` (T1) ; `AgentState { status, session_id, since_ms, line }` et `AgentChanged` (J6a) ;
  table `agent_sessions` (`ended_at`, `end_reason`, `resumed_at`, `resume_count`) et `Db::session_*` (J6b) ;
  `AgentResume { terminal_id }` (J6b, bras et garde-fou) ; chemin d'arrêt d'un agent de J6 (à relire au plan : arrêt de
  l'agent seul s'il existe, sinon `TerminalKill { tree: true }` puis relance du terminal par `AgentResume`) ; compte des
  clients attachés (T4) ; `AgentSeen` (J6c, « focus »), `TerminalAttach`, `TerminalInput`, `ChatSend` (J7a).
- Produces (en-tête : Orca `src/main/memory/agent-process-registry.ts`, idée) :
  - `hibernate.rs` :
    - `pub(crate) const HIBERNATED_LINE: &str = "hibernated"; pub(crate) const SCAN_EVERY: Duration = 5 min;` ;
    - `pub(crate) fn eligible(state: &v1::AgentState, attached: usize, now_ms: i64, after: Duration) -> bool` (pur :
      `status == DONE`, `session_id` non vide, aucun client, `now_ms - since_ms ≥ after` ; jamais `WORKING`, `BLOCKED`,
      `ERROR`, `IDLE`) ;
    - tâche : toutes les 5 min quand `hibernate_after` est posé ; pour chaque terminal éligible : chemin d'arrêt de J6 ;
      session J6b gardée ouverte (`ended_at` nul) avec `end_reason = 'hibernated'` (Ruling 3) ; `AgentState { status:
      IDLE, line: HIBERNATED_LINE, session_id }` ; `AgentChanged` publié ;
    - `pub(crate) async fn wake(state, terminal_id, why: Wake)` (`Wake::{Focus, Attach, Message}`) : terminal
      hiberné → `AgentResume { terminal_id }` (une fois ; `end_reason` effacé, `resumed_at`, `resume_count + 1` par J6b) ;
      sinon rien ; appelé par les bras `AgentSeen`, `TerminalAttach`, `TerminalInput` et `ChatSend` **avant** leur
      traitement ; une saisie reçue avant la fin de la reprise est gardée par le garde-fou de J6b, jamais perdue.
  - App : pastille d'agent et titre d'onglet : `line == "hibernated"` et `status == IDLE` → mot « en veille » et
    icône de lune (jamais ambre) ; libellé lu « <agent>, en veille » ; `resources.rs` : « Mettre en veille les agents
    finis après » (Désactivé, 4 h, 8 h, 24 h).
- [ ] **Step 1 : tests rouges** :
  - `hibernate.rs` : `hibernate_eligibility` (table : `DONE` sans client depuis 8 h, délai 8 h → vrai ; avec un client →
    faux ; `WORKING`, `BLOCKED`, `ERROR`, `IDLE` → faux ; `session_id` vide → faux).
  - `tests/load.rs` (faux agents en script de J6a, `HOME` temporaire ; délai réglé à 1 h et horloge du démon de test
    avancée par l'aide de J6a qui fixe `since_ms` dans le passé) : `hibernate_agent` (§9 : agent `done` sans client →
    arrêté, `AgentState.line == "hibernated"`, ligne `agent_sessions` ouverte avec `end_reason = 'hibernated'` ;
    `TerminalAttach` → `AgentResume` joué, `resume_count == 1`, `line` effacée) ;
    `hibernate_never_working_or_blocked` (deux agents `WORKING` et `BLOCKED` au-delà du délai → toujours vivants) ;
    `hibernate_wakes_on_message` (`TerminalInput` vers un agent en veille → reprise, l'entrée arrive après le
    garde-fou) ; `hibernate_disabled_by_default`.
  - pastille : `hibernated_badge_word` (état `IDLE` + `hibernated` → « en veille », aucun ambre).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 hibernate hibernated_badge` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; les tests de J6b (`AgentResume`, garde-fou) restent verts ; portes ; porte Windows.
- [ ] **Step 5 :** commit « charge : veille des agents finis, reprise de leur session au retour ».

### Task 6 : `nyris doctor`, profils (`--profile`, `profile list|create|export|rollback`), instantané avant migration

**Files :** Create `crates/nyris-daemon/src/load/doctor.rs`, `crates/nyris-runtime/src/doctor_text.rs`,
`crates/nyris-cli/src/{doctor.rs,profile.rs}`, `crates/nyris-cli/tests/profile.rs`, `crates/nyris-app/src/doctor_view.rs`
; Modify `crates/nyris-daemon/{Cargo.toml,src/{db.rs,server.rs,load/mod.rs}}`, `crates/nyris-runtime/src/{paths.rs,
lib.rs}`, `crates/nyris-cli/{Cargo.toml,src/main.rs}`, `crates/nyris-app/src/{main.rs,commands.rs}` ; Test :
`#[cfg(test)]` de `doctor.rs`, `doctor_text.rs`, `paths.rs`, `db.rs`, `doctor_view.rs`, `tests/load.rs`,
`crates/nyris-cli/tests/profile.rs`.

**Interfaces :**
- Consumes : `Paths` (`data_dir`, `db_path`, `lock_path`, `token_path`, `settings_path`, `keybindings_path`,
  `endpoint`) ; `MIGRATIONS` et l'ouverture de la base (`db.rs`) ; `ensure_j11_columns` (§15 R26, J11a2) ; `HostHello`
  du pty-host (`version`, J8a) ; `GitCmd` (J5a) ; `net::curl::{locate, parse_version}` (J10e) ; catalogue des
  agents (`AgentCatalog`, J6a) ; état du partage, du magasin, du service, du relais et de Tailscale par le contenu de
  `ServeInfo` (J11c T3 : bras `serve_status` de `link/serve.rs` ; champs `sharing`, `bound`, `service: ServiceState {
  manager, installed, running, lingering }`, `relay: RelayState { configured, state, error }`, `tailscale`,
  `secret_store`) et `nyris_runtime::service::status(paths)` (J11c T2) ; `ssh` (J11f T2 :
  `hosts::ssh::exec::locate`) ; `wsl.exe` (J11g T2 : `hosts::wsl::exe::status`) ; `caps::Availability` (T2), `oom` (T3) ; `--host` et l'ouverture d'un tunnel par
  la CLI (J11b T8) ; `consent::human`, `output::{emit, classify}` (J8a) ; palette (`commands.rs`).
- Produces :
  - `doctor.rs` (démon ; en-tête : Orca `src/main/environment-doctor/`) :
    - `pub(crate) struct Facts { … }` (une valeur brute par point, remplie par des sondes injectables : `trait Probe
      { fn facts(&self, state) -> Facts }` ; production : commandes `--version` sous un délai de 5 s chacune, en
      parallèle à 4 au plus) ;
    - `pub(crate) fn lines(target: v1::DoctorTarget, f: &Facts) -> Vec<v1::DoctorLine>` (pur ; ordre fixe ; clés et
      raisons stables) : `daemon` (version) ; `pty_host` (version, vivant ; `fail`/`missing`) ; `lock` ; `git`
      (`missing` → `fail`) ; `ssh` (`missing` → `warn`) ; `curl` (`missing`, `too_old` → `warn`) ; `wsl` (Windows ;
      ailleurs `skip`/`not_windows` ; `wsl1_only` → `warn`) ; `agent.<id>` (un par agent activé du catalogue :
      `not_installed` → `warn`) ; `share` (éteint → `ok`, adresses en `value`) ; `secret_store` (`keychain` → `ok` ;
      `file_fallback` → `warn` ; `locked` → `fail`) ; `tailscale` (`not_detected`, `interface_down` → `warn`) ;
      `relay` (`unreachable` → `warn` ; non réglé → `skip`) ; `service` (installé, et sous Linux `no_linger` → `warn`) ;
      `cgroup` (Linux : `cgroup_v2_missing`, `user_manager_missing`, `systemd_run_missing` → `warn` si des plafonds
      sont posés, `ok` sinon ; ailleurs `skip`) ; `oom` (Linux : `oom_not_zero` → `warn`) ; `launchd` (macOS : parent
      du démon autre que `launchd` → `warn`/`not_launchd`, TN3179) ; `disk` (espace libre du volume de `NYRIS_HOME` :
      < 1 Gio → `warn`, < 200 Mio → `fail`, `low_disk`) ; une source absente (plan non fusionné) → `skip`/
      `module_absent` (Ruling 5). `DOCTOR_TARGET_DAEMON` : `daemon`, `pty_host`, `lock`, `secret_store`, `cgroup`, `oom`
      seulement, sans commande externe ; `RECIPE`, `ENVIRONMENT` → `unsupported` jusqu'à J11j ;
    - bras 307 : `DoctorReport { host_id, machine_name, os, target, lines, settings: LoadSettings (T1, avec
      `caps_available`, `caps_reason`), at_ms }` ; une valeur ne contient jamais de secret, de jeton, ni le contenu
      d'un fichier ; chemins sous le dossier personnel écrits `~/…`.
  - `doctor_text.rs` (runtime) : `pub fn label(key: &str) -> String` (« Démon », « pty-host », « git », « Magasin de
    secrets », « Espace disque »…) ; `pub fn text(line: &v1::DoctorLine) -> String` (français ; `secret_store` +
    `file_fallback` → « Trousseau indisponible : clés gardées dans un fichier protégé » ; `launchd` + `not_launchd` →
    « Démon lancé par une session SSH : il perdra le réseau local à la fin de la session (macOS 15) ») ; raison inconnue →
    son code ; `pub fn state_word(s: v1::DoctorState) -> &'static str` (« ok », « attention », « échec », « sauté »).
  - `paths.rs` (runtime) : `pub const PROFILES_DIR: &str = "profiles";` ; `pub fn valid_profile(name: &str) -> bool`
    (`^[a-z0-9][a-z0-9-]{0,31}$`, `default` réservé) ; `pub fn profile_root(home: &Path) -> PathBuf` (un `home` de
    forme `…/profiles/<nom>` → son grand-parent, sinon `home`) ; `pub fn profile_home(root: &Path, name: &str) ->
    Result<PathBuf, PathsError>` (`default` → `root`) ; le socket et le jeton suivent déjà la racine (`endpoint`,
    `hash12`).
  - `db.rs` : à l'ouverture d'une base existante dont la version est sous la dernière migration : `VACUUM INTO
    '<NYRIS_HOME>/backups/db/nyris-v<ancienne>-<ms>.db'` (dossier 0700, fichier 0600) **avant** la première migration ;
    3 instantanés gardés, les plus anciens effacés ; `ensure_j11_columns` n'en prend pas.
  - CLI :
    - `main.rs` : option globale `--profile <nom>` (avant toute résolution de `Paths` : pose `NYRIS_HOME` pour le
      processus et le démon qu'il lance ; nom invalide → sortie 2) ; sous-commandes `doctor [--host <h>] [--json]` et
      `profile (list | create <nom> | export [<nom>] <dossier> | rollback [<nom>] [--to <fichier>] [--yes])` ;
    - `doctor.rs` : texte, une ligne par point : `<état>  <libellé>  <texte>` ; `--json` → `DoctorReport` en objet nu ;
      code 1 si une ligne est `FAIL`, 0 sinon ; démon sans `load.v1` → phrase de J8a ;
    - `profile.rs` : `list` (`default` et chaque dossier de `<racine>/profiles/`, avec « (actif) ») ; `create` (dossier
      0700, `profile.json { name, created_at_ms }`) ; `export` (dossier de destination hors de toute racine de Nyris,
      vide ou absent ; `nyris.db` par `VACUUM INTO` sur une connexion en lecture seule, `settings.json`,
      `keybindings.json`, `manifest.json { profile, schema_version, exported_at_ms, nyris_version }` ; **rien
      d'autre** : ni `link/`, ni `daemon/`, ni `ssh/`, ni `notify/`, ni `backups/`, ni jeton) ; `rollback` (Ruling 8 :
      démon du profil joignable → sortie 1 ; destructif : `consent::human` ou `--yes`, sinon 3 ; base courante renommée
      `nyris.db.rolled-back-<ms>`, `-wal` et `-shm` retirés, instantané choisi (le plus récent par défaut) recopié ;
      sortie : la version remise).
  - App : `main.rs` lit `--profile <nom>` avant `Link::install` (même règle que la CLI ; titre des fenêtres suffixé
    « — <nom> » hors `default`) ; `doctor_view.rs` : commande de palette « Docteur » (`commands.rs`) → feuille modale :
    une ligne par point (icône et mot d'état, libellé, texte par `doctor_text`), « Actualiser », « Copier » (texte de la
    CLI) ; hôte de l'espace courant quand J11e est là (sinon l'hôte local) ; lignes de 28 px par `zoom::scaled`.
- [ ] **Step 0 :** relire sur `main` les modules fusionnés de J11c (Tailscale, relais, service), J11f (`ssh`) et J11g
  (`wsl.exe`) et leurs fonctions d'état ; brancher ceux qui existent, `module_absent` pour les autres, et le noter dans
  la table des reports.
- [ ] **Step 1 : tests rouges** :
  - `doctor.rs` : `doctor_lines_order_and_reasons` (faits de test : `git` absent → `FAIL`/`missing` ; `curl` 7.75 (sous
    `MIN_VERSION` de J10e) → `WARN`/`too_old` ; `curl` 7.76 → `OK` ; magasin fichier → `WARN`/`file_fallback` ; source de J11c absente → `SKIP`/`module_absent` ;
    ordre des clés fixe) ; `doctor_daemon_target_no_external` (cible `DAEMON` → six clés, aucune sonde de commande
    appelée).
  - `doctor_text.rs` : `doctor_text_fr` (texte exact du repli du §5.2 ; raison inconnue → son code).
  - `paths.rs` : `profile_paths` (`valid_profile` : `Work`, `-x`, `a/b`, `default` → refusés à la création ; `x-1` →
    accepté ; `profile_home(r, "x") == r/profiles/x` ; `profile_root(r/profiles/x) == r`) ; `profiles_distinct_endpoints`
    (deux profils → deux `endpoint` et deux `token_path` différents).
  - `db.rs` : `snapshot_before_migration` (base à la version `n - 1` → ouverte → un fichier
    `backups/db/nyris-v<n-1>-*.db` lisible à la version `n - 1` ; base à jour → aucun ; quatre migrations → trois
    instantanés gardés).
  - `tests/load.rs` : `doctor_report` (§9 : démon réel, faux `git` et faux `curl` 8.7 en tête du `PATH` de connexion →
    `DoctorReport` avec `git` `OK` et la version, `curl` `OK`, `secret_store` `WARN`/`file_fallback` sous
    `NYRIS_SECRET_STORE=file`, `settings` rempli) ; `doctor_no_secrets` (secrets connus posés dans le magasin fichier,
    jeton local lu par le test → aucune valeur de `DoctorReport` ne les contient) ; `doctor_over_link_control` (téléphone
    `control` → servi ; `read` → refusé).
  - `crates/nyris-cli/tests/profile.rs` (`assert_cmd`, `HOME` et racine temporaires) : `profile_create_list` ;
    `profile_flag_isolates` (`nyris --profile a status --json` et `--profile b` → deux démons, deux bases) ;
    `profile_export_has_no_secret` (§9, R17 : profil avec un secret de `link/host-secret` et `notify/<id>/auth` dans le
    magasin fichier, un fichier `ssh/askpass-x`, le jeton local → export ; aucune de ces valeurs (octets bruts et
    base64) dans aucun fichier exporté ; la liste des fichiers vaut exactement `nyris.db`, `settings.json`,
    `keybindings.json`, `manifest.json`) ; `profile_rollback_refuses_running_daemon` (démon vivant → sortie 1, base
    intacte) ; `profile_rollback_needs_human` (sans terminal ni `--yes` → sortie 3) ; `profile_rollback_restores`
    (démon arrêté, `--yes` → base égale à l'instantané) ; `doctor_cli_text_and_json` (texte : une ligne par point en
    français ; `--json` : objet nu ; une ligne `FAIL` → sortie 1).
  - `doctor_view.rs` : `doctor_view_words_not_color` (faux démon : chaque ligne a son mot d'état ; « Copier » rend le
    texte de la CLI).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-cli` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-runtime -p nyris-cli -p nyris-app
  -- --test-threads=3 doctor_ profile_ profiles_distinct snapshot_before` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; les tests de migration de J0 à J11a2 (`tests/db.rs`) restent verts ; portes ; porte Windows.
- [ ] **Step 5 :** commit « exploitation : nyris doctor, profils séparés, instantané avant migration ».

### Task 7 : bout en bout, notices, `features.md` (seule)

**Files :** Create `crates/nyris-daemon/tests/load_e2e.rs` ; Modify `THIRD_PARTY_NOTICES.md`, `docs/features.md` ;
Test : `tests/load_e2e.rs`, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces : un scénario qui suit le « Livré », démon réel dans un profil de test, faux `systemd-run`, racine `Sys` de
  test.
- [ ] **Step 1 : test** `j11i_end_to_end` :
  - `nyris --profile e2e` lance un démon dont `NYRIS_HOME` est `<racine>/profiles/e2e` ;
  - (Linux) `LoadSettingsSet { memory_max: 512 Mio, tasks_max: 256 }` → un terminal neuf part sous le faux
    `systemd-run` avec l'argv attendu, son `oom_score_adj` vaut 300 ;
  - un terminal sans client, `park_now` → `TerminalInfo.parked` ; attache → instantané identique en ≤ 150 ms ;
  - `Doctor { HOST }` → lignes `daemon`, `pty_host`, `git`, `secret_store`, `cgroup`, `disk` présentes, aucune valeur de
    secret ;
  - `nyris profile export e2e <dossier>` → quatre fichiers, aucun secret ; démon arrêté, `profile rollback --yes` après
    une migration simulée → version précédente.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-cli` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon --test load_e2e -- --test-threads=3` → PASS
  (sinon corriger la tâche en cause, pas le test).
- [ ] **Step 3 :** `THIRD_PARTY_NOTICES.md` : section Orca (MIT, `aa011193`) : forme `systemd-run --user --scope` des
  plafonds (spec §5.26), hibernation des agents finis (`src/main/memory/agent-process-registry.ts`), racines de données
  séparées (`src/main/orca-profiles/profile-storage-paths.ts`), une ligne par point du docteur
  (`src/main/environment-doctor/`) ; T3Code (MIT) cité pour la protection OOM et `doctor` (d'après `docs/features.md`,
  aucun code lu). `docs/features.md` : lignes de la table plus haut, chacune avec son renvoi (l. 564 `[x]` « `systemd-run
  --user --scope`, désactivés par défaut (J11i) » ; l. 615 `[x]` « démon et pty-host à 0, shells à 300 ; `nyris
  doctor` (J11i) » ; l. 599 `[x]` « `--profile`, export sans secret, retour à l'instantané d'avant migration (J11i) » ;
  l. 263 `[x]` « veille des agents finis, reprise de session (J11i) ») ; renvois de J2 (plafonds) et J4 (stationnement
  côté démon) complétés ; l. 573 et 492 relues.
- [ ] **Step 4 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`, puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, `nice -n 10 cargo clippy
  -j 3 --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, porte Windows → verts.
- [ ] **Step 5 :** commit « J11i : bout en bout, notices, features.md ».

**Vérification manuelle (propriétaire, non faite par les agents) :** sur une machine Linux avec *lingering* (VM ou
serveur) : régler « Mémoire max. par terminal » à 512 Mio, ouvrir un terminal, `systemctl --user status` montre une
portée `run-*.scope` avec `MemoryMax`, `cat /proc/$$/oom_score_adj` dit 300 ; `nyris doctor` sur le Mac et sur ce
serveur (par `--host`) : une ligne par point, rien de secret ; `nyris --profile essai` puis `nyris profile list` ;
laisser un terminal caché 15 minutes, y revenir : l'écran est intact.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Cibles `DOCTOR_TARGET_RECIPE` et `DOCTOR_TARGET_ENVIRONMENT` (`nyris vm recipe doctor`, `vm env doctor`, même forme) ; « Mettre en veille » d'un environnement par `Terminals::park_now` | J11j |
| Lignes du docteur restées `module_absent` (Tailscale, relais, service : J11c ; `ssh` : J11f ; `wsl.exe` : J11g) branchées par le plan qui pose la source s'il fusionne après J11i ; dans l'ordre du §10, seule la ligne `wsl` peut l'être (J11g en parallèle) | J11g (relu au Step 0 de T6) |
| Machine du téléphone : version du démon et docteur par `Doctor` (`Control`) | J11m T9, J11n T9 |
| Docteur d'un hôte distant dans l'app (hôte de l'espace courant) | J11e (déjà fusionné : branché ici ; sinon J11e) |
| Champ « en veille » propre dans `AgentState` (remplace `HIBERNATED_LINE`) | J14 |
| Profil servi sans fenêtre (`nyris --profile <nom> serve`) | J11c (renvoi de l. 573) |

## Self-review

- **Couverture de la spec** : §5.26 Plafonds → T2 ; OOM et R39 → T1 (champ), T3 ; Stationnement → T1 (`parked`), T4 ;
  Hibernation → T5 ; `nyris doctor` (tous les points listés, `--json`, `--host`, `Doctor { target }`) → T1, T6 ;
  Profils (`--profile`, `list|create|export|rollback`, instantané avant migration) → T6 ; §5.2 texte du repli → T6 ;
  §5.23 TN3179 → T6 (`launchd`) ; §5.29 `doctor`, `profile`, `--profile` → T6 ; §5.32 « Docteur » → T6 ; §6 150 ms →
  T4 ; §15 R5 → T1 ; R17 → T6 ; R26 → T6 (instantané hors `ensure_j11_columns`). §9 : `linux_caps` → T2 ; `oom_score`
  → T3 ; `park_terminal` → T4 ; `hibernate_agent` → T5 ; `doctor_report` → T6 ; `profile_export_has_no_secret` → T6.
- **Types** : `LoadSettings`, `LoadSettingsSet`, `Doctor`, `DoctorReport`, `DoctorLine` (T1) repris en T2, T6, T7 ;
  `Load`, `Sys` (T1) en T2 à T5 ; `Availability`, `prefix` (T2) en T6 ; `oom::read` (T3) en T6 ; `park_now` (T4) en
  T7 et J11j ; `HIBERNATED_LINE` (T5) dans l'app ; `doctor_text` (T6) dans la CLI et l'app.
- **Review Focus** : chaque ligne a son test dans la tâche qui la possède.
- **Proportion** : messages complets, signatures, valeurs, ordres et assertions ; aucun corps de fonction.
- **Noms amont** : relus sur les plans du 2026-12-28 : J11c (`ServeInfo`, `ServiceState`, `RelayState`,
  `nyris_runtime::service::status`, étiquette du service par racine de données, utile aux profils), J11f
  (`hosts::ssh::exec::locate`), J11g (`hosts::wsl::exe::status`), J11j (consomme `Doctor`, `DoctorTarget`,
  `DoctorLine { key, state, value, reason }`, `lines`, `trait Probe`, `doctor_text`, `Terminals::park_now` : alignés).
  Le plan J11a2 n'était pas écrit : `link::scope::Rule`, les aides de `daemon_settings` et `ensure_j11_columns` sont
  vérifiés au Step 0 de la tâche 1 et corrigés dans ce plan avant tout code.
