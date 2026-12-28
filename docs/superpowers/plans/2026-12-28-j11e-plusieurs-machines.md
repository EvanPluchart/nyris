# J11e — Plusieurs machines dans l'app : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J11 compte seize plans (spec §10, ordre **J11a1 → J11a2 → J11b → (J11c ∥ J11d) → J11k1 → (J11k2 ∥
J11l) → (J11e ∥ J11f) → (J11m ∥ J11n) → (J11g ∥ J11i) → (J11h ∥ J11j)**). **J11e** (ce plan, 13 tâches) dépend de
**J11b** (registre des hôtes, tunnels, `Connection::over`) et de **J11c** (chemins, bascule, versions décalées, journal de
connexion) ; il part de `main` **après la fusion de J11b, J11c, J11d et J11k1** (J11d : présence sur chaque `Link` ;
J11k1 : vecteurs de l'écho prédictif). J11k2 et J11l vivent dans `nyris-android` et `nyris-ios` et ne bloquent pas son
départ. Il tourne **en parallèle de J11f** (hôtes SSH), un agent lourd chacun ; table de fusion ci-dessous. En aval :
J11m et J11n (atelier mobile) consomment son contrat `hosts.v1` ; J11g (WSL) et J11h (fédération) consomment `Hosts`,
`pick_auto`, `hosts::remote` et les emplacements par hôte.

**Goal (Livré) :** « plusieurs machines dans une fenêtre » (spec §1, §5.18) : la barre de gauche montre les projets de
la machine locale et de chaque machine connectée (teinte, état, instantané grisé hors ligne, jamais de gel) ; toute vue
parle au démon **de l'hôte de son espace**, jamais à un autre ; un espace se crée « sur » une machine choisie ou
automatiquement sur la moins chargée ; ⌘J et la barre d'état voient toutes les machines ; la puce « Taille tenue par
<appareil> — Reprendre » rend la taille au bureau ; l'écho prédictif masque la latence d'un terminal distant ; les
commandes rapides vivent dans le démon de chaque machine ; `nyris project setup --host` pose un emplacement sur une
autre machine ; un hôte ou un appareil accordé pilote la fenêtre sous une bannière ; `nyris://prompt?…` ouvre un
brouillon jamais envoyé seul ; les PR et les fils de toutes les machines s'affichent ensemble.

**Architecture :**
- **Protocole** : section `// J11e (hosts.v1)` de `proto/nyris/v1/hosts.proto` ; `PilotInfo` et `TerminalPilot` dans
  `terminal.proto` (sous `// J11e`) ; `Checkout` 23–24 (`project.proto`) ; `AppCommand` 31–32 (`cli.proto`, J8a) ;
  capacité `hosts.v1` (`CAP_HOSTS`).
- **Démon** : module neuf `crates/nyris-daemon/src/hosts/{mod.rs,pressure.rs,quick.rs,setup.rs,app_control.rs,
  remote.rs}` ; `crates/nyris-daemon/src/db/hosts.rs` (posé par J11b T6 ; J11e y ajoute les commandes rapides) ;
  `terminals/mod.rs` (événement de pilote, reprise) ; `projects/{config.rs,trust.rs,clone.rs}` (`scripts.initialize`).
- **Runtime** : `crates/nyris-runtime/src/{hosts.rs,prompt_link.rs}` (purs, repris par la CLI, J11g, J11h).
- **Terminal** : `nyris_term::predict` et `predict_vectors.json`, posés par J11k1 T6 (son Ruling 7) ; J11e les branche.
- **UI** : `crates/nyris-ui/src/tokens.rs` (`HOST_TONES`), test de `contrast.rs`, `mobile_export.rs` (J11k1 : les
  teintes exportées aux apps).
- **App** : module neuf `crates/nyris-app/src/hosts/{mod.rs,space_ref.rs,registry.rs,snapshot.rs,run_on.rs,
  app_control.rs,banner.rs,prompt_link.rs}` ; `sidebar/machines.rs`, `settings_window/machines.rs`,
  `terminal/{pilot_chip.rs,echo.rs}` ; `daemon_link.rs` (`Link` d'un hôte distant) ; les ≈ 100 appels au `Link` global
  passés à l'hôte de l'espace (tâche 3).
- **CLI** : `crates/nyris-cli/src/{quick_command.rs,project_setup.rs,prompt_link.rs}`, option
  `--grant-desktop-control` de `nyris serve` (J11c).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6, protox 0.10, rusqlite 0.44, gpui `=0.3.0`, gpui-kit `1.0.0`,
`libc` (Unix, déjà dans le démon), `windows-sys` 0.61 (déjà dans le démon ; feature `Win32_System_SystemInformation`
ajoutée si absente). **Aucun crate neuf** (l'analyse de `nyris://prompt` décode les `%XX` à la main).

**Spec :** `docs/superpowers/specs/2026-12-28-j11-relay-distant-mobile-design.md`. Sections utilisées : §1 « Plusieurs
machines dans une fenêtre » ; §2 objectif 5 ; §3 (numéros, `hosts.v1`, interface) ; §5.10 (règles des requêtes de
J11e) ; §5.11 (commandes rapides `ControlHuman`) ; §5.15 « Versions décalées » (affichage) ; §5.18 à §5.22 en entier ;
§5.29 (`project`, `quick-command`, `prompt-link`, `serve --grant-desktop-control`) ; §5.30 (`remote_hosts`,
`quick_commands`, `checkouts`) ; §5.31 ligne J11e, codes, capacités ; §5.32 ; §5.33 ; §6 (barre de gauche 4 × 50,
écho ≤ 16 ms) ; §7 bureau ; §9 (tests nommés de J11e) ; §10 J11e ; §11 (l. 563, 568, 577, 578, 580, 589, 594–598,
603, 605, 606, 609, 623, 677 ; reports J2, J3, J4, J5) ; §15 **R5**, **R10**, **R11**, **R24**, **R25**, **R28**.
Plans amont (`2026-12-28-j11*.md`, noms marqués « à relire » tant qu'ils ne sont pas relus sur le plan fusionné) :
J11a1 (`nyris-link`, goldens), J11a2 (contrat `link.v1`, `0016`, `link/scope.rs`, `local_checkouts`, retour de la
taille à 5 s, `LinkSettings.machine_name`), J11b (relu : `RemoteHost`, `RemoteHostList { with_snapshot }`,
`RemoteHostUpdate { oneof change }`, `RemoteHostsChanged`, `db/hosts.rs`, `link::outbound::open_session`,
`link::tunnel::Tunnels`, `client::connect_host`, `Connection::over`, `host_opt`), J11c (chemins, versions, `nyris
serve`), J11d (relu : `Presence::subscribe_link`, `AttentionSet`), J11k1 (relu : `nyris_term::predict`,
`predict_vectors.json`, `mobile_export.rs`), J11f (relu : table de fusion, `HostTransfer`). Plans J4c (`windows/`),
J4d (`jump/`, `status_bar.rs`), J5d (`review/`), J8a (`cli.proto`, `AppCommand`, `app_command.rs`, `AppRelay`), J10c
(activité, version du 2026-12-24).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone
`/tmp/claude-0/-home-user-nyris/3a01bde6-499f-510e-8503-14e130a67d4a/scratchpad/refs/orca` :
`src/main/remote-layout-snapshot/` et `src/main/host-repo-catalog-snapshot/` (instantanés, l. 594, 595),
`src/renderer/src/components/machine-identity/` (nom de machine), `src/main/providers/` (routage, « host not
served »), `src/main/runtime/terminal/layout/terminal-desktop-reclaim.ts` (`MOBILE_AUTO_RESTORE_FIT_MIN_MS =
5_000`, « Tout reprendre »), `src/main/remote-policies/` et `src/main/ssh/` (« Allow this
host's orca CLI to control Orca », bannière), `src/main/window/` (fenêtres par projet). T3Code non lu : barre à
plusieurs machines, teintes, répartition, liens d'invite conçus d'après `docs/features.md`. Valeurs reprises dites dans
l'en-tête du fichier qui les porte ; notices en tâche 13.

**Écarts du plan avec la spec :**
1. Ruling: **un espace distant se nomme `<host_id>:<workspace_id>` dans tout ce qui est local à l'app (`ui.windows`,
   `ui.sidebar`, historique, palette) ; un espace local garde son identifiant nu** — pourquoi : R25 demande des
   références `host_id:workspace_id` ; garder les clés locales évite de migrer les documents de J4 — coût si faux : un
   identifiant d'espace qui contiendrait `:` serait mal lu (les identifiants de J3 n'en ont pas ; test
   `space_key_roundtrip`).
2. Ruling: **les commandes de `settings.json` qui portent `"project"` (J2c1) ne sont pas importées : elles restent lues
   dans `settings.json` par la seule app locale ; seules les globales passent au démon** — pourquoi : §5.20 ne migre
   que « la liste globale » et `quick_commands` (§5.30) n'a pas de colonne de projet — coût si faux : une commande de
   projet écrite dans `settings.json` n'atteint pas le téléphone ; « Déplacer vers le projet » la recopie dans le
   fichier du dépôt (J3c).
3. Ruling: **l'accord de pilotage d'un hôte vit dans `remote_hosts.app_control` ; celui d'un appareil dans
   `daemon_settings` (`app_control.devices`, liste JSON d'identifiants)** — pourquoi : `devices` (§5.30) n'a pas de
   colonne d'accord et R26 réserve `ensure_j11_columns` aux vrais besoins de schéma ; une liste courte en réglage
   suffit — coût si faux : un réglage de plus à purger quand un appareil est révoqué (fait par `app_control.rs`).
4. Ruling: **un `AppCommand` qui arrive à l'app par le `Link` d'un hôte distant (un agent de cet hôte, relayé par son
   `AppRelay` de J8a vers l'app connectée par tunnel) est filtré par l'app elle-même contre `remote_hosts.app_control`
   ; un `AppCommand` reçu par le démon local d'un appareil distant est filtré par ce démon** — pourquoi : l'hôte
   distant ne connaît pas l'accord, qui est local (§5.22) ; le démon local ne voit pas les trames du tunnel (R1 : tuyau
   d'octets) — coût si faux : deux points de contrôle, chacun testé (`app_control_requires_grant`).
5. Ruling: **l'instantané est un message protobuf `HostSnapshot` (section J11e) encodé dans le champ `bytes snapshot`
   de `RemoteHostUpdate` et de `RemoteHost` (J11b T1)** — pourquoi : §5.30 dit « `snapshot` (protobuf, 1 Mio) » sans
   nommer le message, et J11b le garde en octets (plafond de 1 Mio vérifié par J11b T6, `snapshot_cap_1mib`) — coût si
   faux : aucun, le démon local ne lit jamais ces octets.
6. Ruling: **le démon local appelle un hôte distant par `hosts::remote` : une session de lien ouverte par
   `link::outbound::open_session` (J11b T6), délégation = genre et portée de l'appelant (jamais plus), puis
   `Connection::over`** pour `ProjectSetupCreate` ; J11g et J11h le reprennent (J11h avec le genre `peer`) — pourquoi :
   §5.21 ajoute le projet sur B « par les requêtes de J3 à travers le tunnel » depuis le démon local, et J11b n'expose
   que l'ouverture de session — coût si faux : aucun, `remote.rs` n'est qu'une enveloppe de quelques lignes.

## Numéros (recopiés du §10 de la spec, table fixe)

| Ressource | J11a2 | J11b | J11c | J11d | **J11e** | J11f | J11g | J11h | Réserve |
|---|---|---|---|---|---|---|---|---|---|
| `Request` | 260–262, 319 (champ) | 263–272 (269 non utilisé) | 273–275 | 276–282, 312 | **283–289** | 290–299 | 300–302 | 303–305, 311 | 313–318 |
| `Response` | 130–131 | 132–136 (135 non utilisé) | 137 | 138–139, 149 | **140–141** | 142–144 | 145 | 146 | 150–154 |
| `Event` | 45 | 46–47 | — | — | **48–50** | 51 | — | — | 52–54 |
| `AppCommand` | — | 30 | — | — | **31–32** | — | — | — | 33–34 |
| Champs partagés | `Hello.delegation` 17, `HelloAck.link` 18, `Device` 17–26, `Status` 22–23, `Error` 16–17, `TerminalInfo.opened_by` 40, `ClientKind.PEER` 14, `RejectReason` 14–16, `TerminalAttach.observer` 15 | `Hello.tunnel` 18 | — | activité de J10 1010–1011 | **`TerminalInfo.pilot` 38, `Checkout` 23–24** | `Hello.bridge` 19, `HelloAck.bridge_nonce` 19 | — | travailleur de J10 1010–1011 | voir §3 |
| Migration | `0016_link_hosts.sql` (tout J11) | — | — | — | — (colonnes déjà dans `0016`) | — | — | — | — |
| Capacité | `link.v1` | `link.v1` | `link.relay.v1` | `notify.v1` | **`hosts.v1`** | `ssh.v1` | `wsl.v1` | `federation.v1` | — |

**Numéros de J11e (§5.31) :** `Request` 283 `host_pressure_watch`, 284 `project_setup_create`, 285
`project_setup_delete`, 286 `quick_command_list`, 287 `quick_command_edit` (`upsert`, `delete`, `import`, `reorder`),
288 `terminal_take_back`, 289 `app_control_set` ; `Response` 140 `host_pressure`, 141 `quick_commands` ; `Event` 48
`host_pressure_changed`, 49 `host_state_changed` (`kinds` : `quick_commands`, `app_control`, `forwards`, `wsl`,
`environments`), 50 `terminal_pilot` ; `TerminalInfo.pilot` 38 ; `Checkout.remote_project_id` 23, `setup_error` 24 ;
`AppCommand` 31 `prompt_draft`, 32 `show_host`. Réponses communes : `Empty` (3), `OperationStarted` (J3) pour 284.

**Règles :** un plan qui manque de place prend dans la réserve par un amendement écrit dans la table du §10, dans son
propre plan **et** dans la spec, avant tout code ; il ne déborde jamais sur le bloc d'un autre ; si un numéro a été pris
par un plan amont à sa fusion, la tâche 1 renumérote et met à jour les tables avant tout le reste. Rien n'est pris dans
la réserve par J11e.

## Lignes de `docs/features.md` (numéros de `main` à `788e0d1`)

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 563 commandes rapides vers le mobile | T9 (démon) ; mobile J11m, J11n | T13 `[~]` « démon et bureau (J11e) ; téléphones J11m, J11n » |
| 568 modèle d'hôte, sélecteur | T5 (hôtes appairés) ; SSH J11f, WSL J11g, VM J11j | T13 `[~]` « appairés (J11e) ; SSH J11f ; WSL J11g ; recettes J11j » |
| 577 écho prédictif | T8 (app) ; mobile J11k2, J11l | T13 `[~]` « bureau (J11e) ; téléphones J11k2, J11l » |
| 578 pilotage par un hôte | T11 ; onglets de navigateur → J12 | T13 `[~]` « accord, bannière (J11e) ; navigateur → J12 » |
| 580 fenêtres par projet | T12 | T13 `[x]` |
| 589 `--grant-desktop-control` | T11 | T13 `[x]` |
| 594, 595 instantanés | T4 | T13 `[x]` |
| 596 nom de machine | J11a2 (réglage), T7 (affichage) | T13 `[x]` |
| 597 routage | T3, T5 | T13 `[x]` |
| 598 hôte hors ligne, WSL arrêté | T4 ; WSL arrêté J11g | T13 `[~]` « hors ligne (J11e) ; WSL arrêté J11g » |
| 603 plusieurs machines dans une fenêtre | T2, T3, T4 | T13 `[x]` |
| 605 répartition | T5 | T13 `[x]` |
| 606 lire, poursuivre, déléguer | T12 (lire) ; poursuivre, déléguer J11h | T13 `[~]` « lire (J11e) ; poursuivre, déléguer J11h » |
| 609 liens d'invite | T12 ; mobile J11m, J11n | T13 `[~]` « bureau et CLI (J11e) ; téléphones J11m, J11n » |
| 623 taille tenue par le téléphone | J11a2 (retour), T8 (puce) ; mobile J11k2, J11l | T13 `[~]` « retour J11a2, puce J11e ; téléphones J11k2, J11l » |
| 677 pression | T7 (démon et bureau) ; mobile J11m, J11n | T13 `[~]` « démon et bureau (J11e) ; téléphones J11m, J11n » |
| 242 (report J5) PR entre environnements, vues par appareil | T12 ; mobile J11m, J11n | T13 `[~]` « bureau (J11e) ; téléphones J11m, J11n » |

Reports des specs précédentes servis ici (§11) : J2 commandes rapides → T9 ; J3 emplacements par hôte, « Exécuter
sur », « Oublier », `scripts.initialize` → T5, T10 ; J4 machines dans la palette et la barre d'état → T6 ; J5 PR entre
machines → T12 ; J6 pression → T7 ; J10 activité entre appareils (lecture) → T12. `nyris project setups` (J8) → T10.

## Fusion avec J11f (plans parallèles ; le second fusionné garde les lignes des deux, règle de J6)

| Fichier | J11e ajoute | J11f ajoute |
|---|---|---|
| `proto/nyris/v1/hosts.proto` | section `// J11e (hosts.v1)` | section `// J11f (ssh.v1)` |
| `proto/nyris/v1/daemon.proto` | bras 283–289, 140–141, 48–50 | bras 290–299, 142–144, 51 ; `Hello.bridge`, `HelloAck.bridge_nonce` |
| `proto/nyris/v1/terminal.proto` | `PilotInfo`, `TerminalPilot`, `TerminalInfo.pilot` 38 | aucun |
| `crates/nyris-daemon/src/server.rs` | `ClientCaps.hosts`, `forwards` 48–50, `mutates`, bras | `ClientCaps.ssh`, `forwards` 51, bras |
| `crates/nyris-daemon/src/link/scope.rs` | règles 283–289 (R5) | règles 290–299 |
| `crates/nyris-daemon/src/hosts/mod.rs` | `mod pressure, quick, setup, app_control, remote` | `mod ssh` |
| `crates/nyris-protocol/src/lib.rs` | `CAP_HOSTS` | `CAP_SSH` |
| `crates/nyris-runtime/src/client.rs` | méthodes de J11e | méthodes de J11f |
| `crates/nyris-cli/src/main.rs` | `project setup*`, `quick-command`, `prompt-link` | `host …`, `environment …`, `bridge`, `askpass` |
| `crates/nyris-app/src/commands.rs` | commandes de palette de J11e | « Nouveau terminal SSH… » |
| `crates/nyris-app/src/settings_window/mod.rs` | page « Machines » | sous-page « SSH » **dans** « Machines » (le second fusionné la range sous la page de J11e) |
| `crates/nyris-app/src/ports_panel.rs` | connexion de l'hôte de l'espace (T3 B) | « Ouvrir ici » |
| `crates/nyris-app/src/sidebar/machines.rs` | créé (T4) | états « connexion… » des hôtes SSH le lisent ; rien d'écrit si J11e fusionne avant |
| `crates/nyris-app/src/sidebar/menu.rs` | menu d'une machine (Reconnecter, Renommer, Couleur, Oublier…), « Mettre en place sur… » | « Mettre à jour », « Oublier… » d'un hôte SSH ; « Ouvrir dans VS Code en SSH », « Télécharger… » |
| `HostStateChanged` (49) | événement et genres déclarés | genre `forwards` émis par `hosts/ssh/forward.rs` (son écart 6 : le second fusionné le branche) |
| `THIRD_PARTY_NOTICES.md`, `docs/features.md` | lignes de J11e | lignes de J11f |

Si `hosts.proto` n'existe pas encore à la tâche 1 (J11a2 ne l'a pas posé), le premier fusionné de J11e et J11f le
crée (règle écrite aussi par J11f), avec l'en-tête et les six sections dans le même ordre (`// J11e (hosts.v1)`, `// J11f (ssh.v1)`, `// J11g (wsl.v1)`, `//
J11h (federation.v1)`, `// J11i (load.v1)`, `// J11j (environments.v1)`), pour que la fusion n'ajoute que des lignes dans
les sections.

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → (5, 6, 7 en série) → 8 → 9 → 10 → 11 → 12 → 13**. Un seul agent lourd (implémenteur ou
relecteur qui compile) ; aucune voie interne parallèle.

| Phase | Tâches | Fichiers touchés |
|---|---|---|
| 1 contrat | 1 | `proto/nyris/v1/{hosts,daemon,terminal,project,cli}.proto`, `nyris-protocol/src/lib.rs`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{server.rs,link/scope.rs,hosts/mod.rs,lib.rs}` |
| 2 socle de l'app | 2, 3 | `nyris-app/src/{daemon_link.rs,hosts/*,main.rs}` et les fichiers des trois familles (tâche 3) |
| 3 machines | 4–7 | `nyris-app/src/{sidebar/*,jump/*,status_bar.rs,settings_window/*,hosts/*}`, `nyris-ui/src/tokens.rs`, `nyris-runtime/src/hosts.rs`, `nyris-daemon/src/hosts/pressure.rs` |
| 4 terminaux et état partagé | 8–11 | `nyris-daemon/src/{terminals/mod.rs,hosts/*,db/hosts.rs,projects/*}`, `nyris-term/src/predict.rs`, `nyris-app/src/{terminal/*,hosts/*}`, `nyris-cli/src/*` |
| 5 fin | 12, 13 | `nyris-runtime/src/prompt_link.rs`, `nyris-app/src/{hosts/prompt_link.rs,windows/mod.rs,review/*}`, `scripts/macos-dev-app.sh`, notices, `features.md` |

Les tests du démon lancent des démons réels (`HOME`, `NYRIS_HOME`, `NYRIS_SECRET_STORE=file` temporaires ; deux ou trois
démons appairés en `machine` comme dans `tests/pairing.rs` et `tests/tunnels.rs` de J11b) ; ceux de l'app tournent sur faux démons
(`daemon_link::tests::Fake`, un par hôte) et fenêtres sans écran de gpui-kit.

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J11e.

**Protocole et portées**
- « Une capacité par sous-plan qui sert des requêtes : […] `hosts.v1` (J11e) […]. Sans elles, l'app masque les pages, la
  CLI refuse avec la phrase de J8a (« Ce démon ne gère pas <capacité> : mettez-le à jour »), les apps mobiles masquent
  l'écran pour cet hôte. »
- « Écritures par la `WriteGate` de J3 (`mutates()` : toute requête qui écrit en base). Toute requête de J11 a sa règle
  de portée au §5.10, posée par le plan qui l'ajoute dans `link/scope.rs`. » Règles (R5) : `quick_command_list`,
  `host_pressure_watch` → `Read` ; `app_control_set` → `LocalOnly` ; `quick_command_edit` → `ControlHuman` ;
  `terminal_take_back`, `project_setup_create`, `project_setup_delete` (destructif confirmé) → `Control`.
- « `forwards()` ne pousse les événements 45 à 51 qu'aux clients qui annoncent la capacité. »
- Codes : `host_unknown`, `host_offline`, `host_not_served`, `host_version`, `scope_denied`, `local_only`,
  `human_required` ; réutilisés `confirmation_required`, `term_send_refused` (J8).

**Plusieurs machines**
- « l'entité globale `Link` de `daemon_link.rs` reste celle du démon local ; un registre `Hosts`
  (`crates/nyris-app/src/hosts/`) tient une entité `Link` par hôte distant connecté, construite sur un tunnel ; toute
  vue reçoit l'hôte de son espace et parle à son `Link` ».
- « une machine hors ligne montre ses projets depuis son dernier instantané, grisés, sans bloquer l'app ; l'instantané
  (projets, espaces, titres d'onglets, dispositions) est écrit par l'app (`RemoteHostUpdate { snapshot }`, 5 s après le
  dernier changement) et gardé par le démon local, 1 Mio au plus par hôte ».
- « une requête part par la session de l'hôte de l'espace ; hôte hors ligne → `host_offline` (avec `Error.host_id`, 16)
  et le bouton « Reconnecter » ; un hôte qui ne sert pas une capacité → `host_not_served` avec le nom de la capacité ;
  l'app ne mélange jamais deux hôtes dans une requête ».
- R25 : « `ws:<id>` vit chez l'hôte de l'espace (partagé par les bureaux qui s'y connectent) ; `ui.windows` et
  `ui.sidebar` restent locales, avec des références `host_id:workspace_id` ».
- R10 : « seules les lignes `checkouts.host_id = meta.host_id` sont actives localement ».
- R11 : « une bascule ouvre une nouvelle session du protocole ; le client se rattache à chaque terminal par
  `TerminalAttach` et reçoit un instantané (pas de reprise par numéro de séquence) ; chat par `after_seq` de J7 ».
- Anti-objectif : « une app qui gèle parce qu'une machine est injoignable ».

**Sécurité**
- « un `AppCommand` venu d'un autre hôte […] ou d'un appareil distant n'est exécuté que si le pilotage a été accordé à
  cet hôte ou cet appareil (`AppControlSet`, local, humain ; `nyris serve --grant-desktop-control <appareil>`) ».
- « Liens d'invite […] ouvre le composer prérempli, **jamais envoyé seul** ».
- Aucun secret en base, journal, argument ou variable d'environnement ; secrets par le magasin de `link/secrets.rs`
  (`nyris_link::secrets`, trousseau du système, repli fichier dit) — J11e n'en manipule aucun.

**Interface**
- Direction « Atelier » : graphite `#0e0f11`, barre de gauche `#121316`, **un seul accent ambre `#e0a458`**, réservé au
  focus, au non-lu, à un setup en cours (mise en place sur un hôte) et à la ligne de dépôt ; « Rien d'autre n'est
  ambre : ni le QR, ni une machine connectée, ni le relais. » La pastille « chargée » n'est **pas** ambre (texte et
  icône secondaires).
- « une pastille de couleur de 8 px (`zoom::scaled(8., cx)`) devant le nom, huit teintes désaturées calculées par
  `NyrisTokens` (`HOST_TONES`, contraste AA sur `#121316`), jamais une teinte de toute l'interface ; état en icône et en
  mot » ; « lignes de 24 px dans la barre de gauche, 28 px dans les listes de Réglages, toutes par `zoom::scaled` ».
- « Bannières (« pilote cette fenêtre », « Taille tenue par… ») : fond `#121316`, texte secondaire, bouton d'action ;
  l'ambre seulement quand la bannière a le focus. » Textes en français ; **toute taille fixe par
  `nyris_ui::zoom::scaled`** ; « aucun raccourci global par défaut ».

**Machine et tests**
- Avant toute construction lourde : `uptime` ; charge au-delà du nombre de cœurs → attendre et prévenir.
- **Portes** (chaque tâche, une fois au vert) : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` ;
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p <crates> -- --test-threads=3 <filtres>` ; `nice -n 10
  cargo clippy -j 3 --workspace --all-targets -- -D warnings` ; `cargo fmt --all --check`.
- **Porte Windows** (toute tâche qui touche le démon) : faux compilateur C (script de J9a), puis `CC_x86_64_pc_windows_msvc=
  "$stub" AR_x86_64_pc_windows_msvc="$stub" nice -n 10 cargo clippy -j 3 --target x86_64-pc-windows-msvc -p
  nyris-daemon --all-targets -- -D warnings` (cible absente → noté dans le rapport).
- Aucun implémenteur ne lance `nyris-app` ni `Nyris.app` ; aucun processus laissé derrière soi ; attente d'un état réel
  avec échéance (`test_support::until`), **jamais de `sleep` fixe** (horloge simulée de tokio pour les délais de 5 s et
  30 s). Aucun code GPL lu ; aucune commande réseau.

## Review Focus

1. **Une vue qui parle au mauvais hôte** : deux espaces de même identifiant sur le local et sur B ; un terminal, un
   commit et une note de revue créés dans l'espace de B partent à B seulement, jamais au local. → tâche 3
   (`family_sidebar_routes_to_space_host`, `family_tabs_routes_to_space_host`, `family_git_routes_to_space_host`),
   tâche 5 (`route_never_mixes_hosts`).
2. **Une machine injoignable qui fige l'app** (tunnel qui ne répond plus, pas de RST) : la barre de gauche montre
   l'instantané grisé dans l'image suivante, les requêtes vers B rendent `host_offline` sans attendre, le reste de l'app
   répond. → tâche 2 (`offline_host_never_blocks`), tâche 4 (`hosts_snapshot_offline`).
3. **Un agent d'un hôte SSH qui déplace le focus ici** : `AppCommand` relayé par le `Link` de B sans accord → rien
   exécuté, refus rendu à l'agent ; accordé → exécuté sous bannière ; « Tout reprendre » retire tout. → tâche 11
   (`app_control_requires_grant`, `app_control_revoke_all`).
4. **Des commandes rapides importées deux fois ou écrasées** : deux apps qui se connectent ensemble ; `settings.json`
   modifié après l'import ; écriture depuis le téléphone. → tâche 9 (`quick_commands_import_once`,
   `quick_command_edit_human_only`).
5. **Un emplacement distant traité comme local** : ligne `checkouts` d'hôte B (chemin de B) jamais scannée, jamais
   marquée `missing`, jamais supprimée par l'entretien local ; le clonage tourne sur B avec ses identifiants. → tâche 10
   (`project_setup_clone_on_host`, `setup_row_ignored_locally`).
6. **Un lien d'invite piégé** : texte de 16 Kio + 1, caractères de contrôle, `agent=` inconnu, schéma voisin
   (`nyris://pair`) : rien envoyé, brouillon seulement. → tâche 12 (`prompt_link_parse_limits`,
   `prompt_link_never_sends`).

---

### Task 1 : contrat `hosts.v1` (section J11e), capacité, champs partagés, règles de portée

**Files :** Create `crates/nyris-daemon/src/hosts/mod.rs`, `crates/nyris-daemon/tests/hosts.rs` ; Modify
`proto/nyris/v1/{hosts.proto,daemon.proto,terminal.proto,project.proto,cli.proto}`,
`crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/{server.rs,lib.rs,link/scope.rs}` ; Test : `#[cfg(test)]` de `nyris-protocol/src/lib.rs`,
`client.rs`, `server.rs`, `link/scope.rs`, `tests/hosts.rs`.

**Interfaces :**
- Consumes : `hosts.proto` (J11a2 T1, s'il l'a posé), `Error.host_id` 16 (J11a2), `link::scope::{rule, Rule}` et le test
  `scope_rule_exhaustive` (J11a2 T4), `ClientCaps`, `forwards`, `mutates`, `dispatch` (`server.rs`), `Project`,
  `Workspace`, `Checkout` (`project.proto`), `AppCommand` (`cli.proto`, J8a), `OperationStarted` (J3).
- Produces :
  - `hosts.proto`, section `// J11e (hosts.v1)` (`import "nyris/v1/project.proto";` en tête, ordre alphabétique) :
    - `HostPressureWatch { bool on = 1; }` ; `HostPressure { double load1 = 1; uint32 cores = 2; double load_per_core
      = 3; uint64 mem_total = 4; uint64 mem_used = 5; uint64 swap_total = 6; uint64 swap_used = 7; bool loaded = 8;
      int64 at_ms = 9; }` ; `HostPressureChanged { HostPressure pressure = 1; }` ;
    - `ProjectSetupCreate { string project_id = 1; string host_id = 2; string method = 3; string path = 4; string url
      = 5; }` (`method` : `existing`, `clone`, `create`) ; `ProjectSetupDelete { string checkout_id = 1; bool
      delete_files = 2; }` ;
    - `QuickCommand { string id = 1; string kind = 2; string title = 3; string body = 4; string agent = 5; bool submit =
      6; int32 sort = 7; int64 updated_at_ms = 8; }` (`kind` : `terminal`, `agent`) ; `QuickCommandList {}` ;
      `QuickCommandImport { repeated QuickCommand items = 1; }` ; `QuickCommandReorder { repeated string ids = 1; }` ;
      `QuickCommandEdit { oneof op { QuickCommand upsert = 1; string delete = 2; QuickCommandImport import = 3;
      QuickCommandReorder reorder = 4; } }` ; `QuickCommands { repeated QuickCommand items = 1; bool imported = 2; }` ;
    - `TerminalTakeBack { oneof target { string terminal_id = 1; bool all = 2; } }` ;
    - `AppControlSet { oneof target { string device_id = 1; string host_id = 2; bool revoke_all = 3; } bool granted =
      4; }` ;
    - `HostStateChanged { repeated string kinds = 1; }` ;
    - `SnapshotTab { string workspace_id = 1; string title = 2; string kind = 3; }` ; `SnapshotLayout { string name = 1;
      string json = 2; }` ; `HostSnapshot { uint32 version = 1; repeated Project projects = 2; repeated Workspace
      workspaces = 3; repeated SnapshotTab tabs = 4; repeated SnapshotLayout layouts = 5; int64 at_ms = 6; }`.
  - `terminal.proto` (`// J11e`) : `PilotInfo { string label = 1; string client_kind = 2; int64 since_ms = 3; string
    device_id = 4; }` (`client_kind` : `mobile`, `desktop`, `cli`, `peer` ; absent = un bureau local) ;
    `TerminalPilot { string terminal_id = 1; PilotInfo pilot = 2; }` ; `TerminalInfo { … PilotInfo pilot = 38; }`.
  - `project.proto` : `Checkout { … string remote_project_id = 23; string setup_error = 24; }`.
  - `cli.proto` : `AppCommand.kind` gagne `PromptDraft prompt_draft = 31; ShowHost show_host = 32;` (commentaire `//
    J11e`) ; `PromptDraft { string text = 1; string repo = 2; string agent = 3; string model = 4; string pr = 5; string
    host_id = 6; string workspace_id = 7; }` ; `ShowHost { string host_id = 1; }`.
  - `daemon.proto` : `Request` 283 `HostPressureWatch host_pressure_watch`, 284 `ProjectSetupCreate
    project_setup_create`, 285 `ProjectSetupDelete project_setup_delete`, 286 `QuickCommandList quick_command_list`, 287
    `QuickCommandEdit quick_command_edit`, 288 `TerminalTakeBack terminal_take_back`, 289 `AppControlSet
    app_control_set` ; `Response` 140 `HostPressure host_pressure`, 141 `QuickCommands quick_commands` ; `Event` 48
    `HostPressureChanged host_pressure_changed`, 49 `HostStateChanged host_state_changed`, 50 `TerminalPilot
    terminal_pilot`.
  - `nyris-protocol` : `pub const CAP_HOSTS: &str = "hosts.v1";`.
  - `client.rs` (chacune `require(CAP_HOSTS)`, `unsupported` local sinon) : `host_pressure_watch(&self, on: bool) ->
    Result<v1::HostPressure, ClientError>` ; `project_setup_create(&self, req: v1::ProjectSetupCreate) ->
    Result<v1::OperationStarted, _>` ; `project_setup_delete(&self, checkout_id: &str, delete_files: bool) ->
    Result<(), _>` ; `quick_command_list(&self) -> Result<v1::QuickCommands, _>` ; `quick_command_edit(&self, op:
    v1::quick_command_edit::Op) -> Result<v1::QuickCommands, _>` ; `terminal_take_back(&self, target:
    v1::terminal_take_back::Target) -> Result<(), _>` ; `app_control_set(&self, req: v1::AppControlSet) -> Result<(),
    _>`. `handshake` : `Desktop` et `Cli` annoncent `CAP_HOSTS`.
  - `server.rs` : `CAPABILITIES` gagne `CAP_HOSTS` ; `ClientCaps { …, hosts: bool }` ; `forwards` : 48, 49, 50 aux seuls
    clients `hosts` ; `mutates()` gagne 284, 285, 287, 289 ; bras 283–289 → `hosts::dispatch`, qui rend `unsupported`
    (« not yet ») jusqu'à leur tâche.
  - `link/scope.rs` : bras de `rule` pour 283–289 selon R5 (ci-dessus) ; aucun `_`.
  - `hosts/mod.rs` : `pub(crate) async fn dispatch(state: &Arc<State>, conn: &ConnHandle, method: Method) ->
    response::Result` ; `pub(crate) fn publish_state(state: &State, kinds: &[&str])` (`HostStateChanged`).
- [ ] **Step 0 : numéros libres.** `grep -nE "= (28[3-9]);" proto/nyris/v1/daemon.proto` (oneof `method`) ; `grep -nE
  "= 14[01];|= (4[89]|50);" proto/nyris/v1/daemon.proto` dans `Response` et `Event` ; `= 3[12];` dans `AppCommand`
  (`cli.proto`) ; `= 38;` dans `TerminalInfo` ; `= 2[34];` dans `Checkout` → aucun pris. Sinon renuméroter dans le bloc,
  mettre à jour les deux tables de ce plan, puis continuer.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `hosts_messages_roundtrip` (`QuickCommandEdit { import: 2 items }`, `TerminalTakeBack { all }`,
    `AppControlSet { host_id, granted }`, `HostSnapshot` à deux projets → décodés à l'identique) ;
    `checkout_without_j11e_fields_reads` (un `Checkout` de J3 → `remote_project_id == ""`) ; `app_command_j11e_roundtrip`.
  - `client.rs` : `hosts_methods_need_cap` (faux démon sans `hosts.v1` → les sept méthodes rendent `unsupported`, aucune
    trame reçue).
  - `server.rs` : `hello_ack_announces_hosts` ; `hosts_events_only_to_hosts_clients` (`TerminalPilot` publié → reçu par
    un client `hosts`, pas par un autre).
  - `link/scope.rs` : `scope_rule_exhaustive` (J11a2) vert avec les sept bras ; `j11e_rules` (table R5 ligne à ligne).
  - `tests/hosts.rs` : `local_only_app_control_over_link` (appareil `control` sur un lien → `AppControlSet` →
    `local_only`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3 hosts_
  checkout_without app_command_j11e hello_ack_announces_hosts scope_rule j11e_rules local_only_app` → FAIL.
- [ ] **Step 3 :** écrire le contrat, la capacité, les méthodes, les règles, les bras.
- [ ] **Step 4 :** même commande → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « protocole : hosts.v1 (J11e), pilote du terminal, emplacements distants ».

### Task 2 : `Hosts` dans l'app — registre, un `Link` par hôte sur un tunnel, états, reconnexion

**Files :** Create `crates/nyris-app/src/hosts/{mod.rs,space_ref.rs,registry.rs}` ; Modify
`crates/nyris-app/src/{daemon_link.rs,main.rs}` ; Test : `#[cfg(test)]` de `space_ref.rs`, `registry.rs`,
`daemon_link.rs`, `crates/nyris-daemon/tests/hosts.rs`.

**Interfaces :**
- Consumes : `Link`, `LinkHandle`, `Link::install`, `next_delay`, `RECONNECT_STABLE`, `LinkEvent` (`daemon_link.rs`) ;
  `RemoteHostList { with_snapshot }`, `RemoteHosts`, `RemoteHostsChanged { host_ids }` (47), `v1::RemoteHost` (J11b
  T1 : `state` = `pairing`, `connected`, `connecting`, `offline`, `too_old`, `revoked`) ; tunnel `Hello.tunnel` et
  `nyris_runtime::client::connect_host(paths, host_id, kind) -> Result<Connection, ClientError>` (J11b T7, construit sur
  `Connection::over(stream, ack)`, R1 ; échec d'ouverture → `ClientError::Daemon` portant `host_unknown`,
  `host_offline`, `host_version`, son Écart 1) ; `HelloRejected { UNSUPPORTED_VERSION }` et texte « Démon trop ancien
  sur <machine> » (J11c T9) ; `Presence::subscribe_link(link, cx)` (J11d T5) ; R11.
- Produces :
  - `space_ref.rs` (pur) : `pub(crate) struct SpaceRef<'a> { pub host: Option<&'a str>, pub workspace: &'a str }` ;
    `pub(crate) fn parse(key: &str) -> SpaceRef<'_>` (premier `:` → hôte ; sans `:` → local) ; `pub(crate) fn key(host:
    Option<&str>, workspace: &str) -> String`.
  - `daemon_link.rs` : `Link` gagne `host: Option<SharedString>` (`None` = local) ; `pub(crate) fn remote(paths: Paths,
    host_id: &str, cx: &mut App) -> Entity<Link>` (même boucle de connexion et de reconnexion, `connect_host` au lieu
    de `client::connect`, aucune fenêtre ni stationnement ni `_quit` à lui : ces champs restent ceux du `Link` local) ;
    `pub(crate) fn host_id(&self) -> Option<&str>` ; à la reconnexion d'un `Link` distant, chaque terminal ouvert se
    rattache par `TerminalAttach` (instantané, R11), chaque chat par `after_seq`.
  - `registry.rs` : `pub(crate) enum HostState { Connected, Connecting, Offline, TooOld, Stopped }` ; `pub(crate)
    struct HostEntry { pub host: v1::RemoteHost, pub state: HostState, pub link: Option<Entity<Link>>, pub pressure:
    Option<v1::HostPressure>, pub rtt_ms: Option<u32> }` ; `pub(crate) struct Hosts { local: Entity<Link>, entries:
    BTreeMap<String, HostEntry> }` ; `pub(crate) struct HostsHandle(Entity<Hosts>)` (`Global`) ; `Hosts::install(local:
    &Entity<Link>, cx: &mut App) -> Entity<Hosts>` ; `Hosts::global(cx: &App) -> Option<Entity<Hosts>>` ;
    `fn entries(&self) -> impl Iterator<Item = &HostEntry>` (par nom ou surnom, sans casse) ; `fn reconnect(&mut self,
    host_id: &str, cx: &mut Context<Self>)` ; `fn local_host_id(&self, cx: &App) -> Option<String>` (`HelloAck.host_id`
    du `Link` local).
  - `hosts/mod.rs` (aides de routage, utilisées par toutes les vues) : `pub(crate) fn link_of(space: &str, cx: &App) ->
    Result<Entity<Link>, v1::Error>` (local → `Link::global` ; distant connecté → son `Link` ; inconnu → `host_unknown`
    ; `Offline`/`Connecting` → `host_offline` avec `host_id` ; `TooOld` → `host_version`) ; `pub(crate) fn conn_of(space:
    &str, cx: &App) -> Result<Arc<Connection>, v1::Error>` ; `pub(crate) fn require(link: &Link, cap: &str) ->
    Result<(), v1::Error>` (`host_not_served`, message = la capacité) ; `pub(crate) fn error_toast(err: &v1::Error, cx:
    &mut App)` (« <machine> est hors ligne — Reconnecter », « <machine> ne gère pas <capacité> », « Démon trop ancien
    sur <machine> ») ; `pub(crate) fn model_of(space: &str, cx: &App) -> Option<Entity<ProjectsModel>>`.
  - Ouverture : au lancement, chaque `RemoteHost` avec `reconnect_on_launch` ; `RemoteHostsChanged` → entrées neuves
    ouvertes, retirées fermées ; chaque `Link` distant est inscrit par `Presence::subscribe_link` (J11d T5, R24 ;
    un `Link` sans `notify.v1` est sauté par J11d) ; `RemoteHost.state` affiné ici : l'état d'un hôte vient de son
    `Link` (`HostState`), pas de la liste.
  - **Jamais de gel** : chaque requête vers un hôte part dans une tâche ; `Offline` est posé à la première erreur de
    transport ou à 45 s sans réponse au ping du tunnel (§5.4) ; `link_of` ne bloque jamais.
- [ ] **Step 1 : tests rouges** :
  - `space_ref.rs` : `space_key_roundtrip` (`key(None, "w1") == "w1"` ; `key(Some("h"), "w1") == "h:w1"` ; `parse`
    rend les deux parts ; une clé de `ui.windows` de J4 se lit locale).
  - `registry.rs` (faux démons local et distant) : `opens_one_link_per_connected_host` (deux `RemoteHost` dont un
    `reconnect_on_launch = false` → un `Link` distant) ; `too_old_host_never_opens` (rejet `UNSUPPORTED_VERSION` →
    `TooOld`, aucun nouvel essai) ; `link_of_errors_name_host` (`host_unknown`, `host_offline` avec `host_id`,
    `host_version`) ; `require_names_capability` ; `offline_host_never_blocks` (faux distant qui n'écrit plus rien :
    `link_of` rend tout de suite ; le `Link` passe `Offline` à 45 s d'horloge simulée ; une requête en vol rend
    « résultat inconnu », jamais renvoyée).
  - `daemon_link.rs` : `remote_reconnect_reattaches_snapshot` (coupure du tunnel → reconnexion → `TerminalAttach` du
    terminal ouvert, rendu depuis l'instantané, aucun `after_seq` de terminal envoyé).
  - `tests/hosts.rs` (démons A, B appairés) : `app_tunnel_kind_desktop` (tunnel ouvert par `connect_host` depuis l'app
    (seam `app_exe` de J8a) → `HelloAck.link.client_kind == DESKTOP` sur B ; processus de test ordinaire → `CLI` ; R35,
    même forme que `tunnel_desktop_kind_by_peer_pid` de J11b T7) ; `remote_link_presence_subscribed` (un `Link`
    distant connecté reçoit `presence_report`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon --
  --test-threads=3 space_key opens_one_link too_old_host link_of_errors require_names offline_host_never
  remote_reconnect app_tunnel_kind remote_link_presence` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « app : registre Hosts, un Link par machine sur un tunnel ».

### Task 3 : vues passées à l'hôte de leur espace (par familles : barre de gauche, onglets et terminaux, git et revue)

R28 coupe ce passage en trois familles, chacune son étape rouge, son vert et son commit. **Recensement réel** (`grep -rn
"Link::global" crates/nyris-app/src` sur `main` à `4ab102e`, hors modules de test) : **100 appels de production**, plus
16 dans les tests ; plus l'autre entité globale posée par la liaison, `sidebar::model::Current` (modèle des projets du
`Link` local), lue par `project_settings_of` (`sidebar/model.rs:105`) et `sidebar/trust.rs:69`. La tâche relit le
recensement à son départ (`grep` ci-dessus) et met à jour la table s'il a bougé ; **aucun appel n'est laissé sans
famille**. Les lignes ci-dessous sont celles de `main`.

| Famille | Fichier : lignes de `Link::global` (production) | Nombre | Devient |
|---|---|---|---|
| **G — reste global** (app, fenêtres, local par R25) | `windows/mod.rs` 873, 896, 920, 957, 975, 989, 1005, 1019, 1032, 1050, 1099, 1152, 1224, 1266, 1276, 1394, 1449 ; `menus.rs` 148, 273 ; `floating.rs` 67 ; `daemon_link.rs` 129 ; `shell.rs` 237, 495 ; `status_bar.rs` 268, 431 ; `right_bar.rs` 321 ; `tab_bar.rs` 291 ; `jump/mod.rs` 440 ; `space/mod.rs` 228 ; `space/cleanup_dialog.rs` 1062 ; `sidebar/view.rs` 1647 ; `sidebar/sleep.rs` 40 ; `graph/menu.rs` 184 | 33 | inchangé ; `windows/mod.rs` lit et écrit des clés `SpaceRef` (Écart 1) |
| **A — barre de gauche et espaces** | `sidebar/view.rs` 516 ; `sidebar/new_workspace.rs` 450 ; `space/mod.rs` 210, 301, 535 ; `space/cleanup_dialog.rs` 391, 407, 784, 907 ; `jump/mod.rs` 60, 144 ; + `Current` (`sidebar/model.rs` 105, `sidebar/trust.rs` 69) | 11 (+2) | `hosts::link_of`, `hosts::model_of`, `hosts::conn_of` de l'espace |
| **B — onglets et terminaux** | `tab_area.rs` 1682, 1743, 1930 ; `ports_panel.rs` 137, 172, 426 ; `right_bar.rs` 84 ; `jump/mod.rs` 451 | 8 | `TabArea::set_connection` reçoit la connexion de l'hôte de son espace ; `ports_panel::conn` → `hosts::conn_of` |
| **C — git et revue** | `source_control/mod.rs` 189, 193, 530, 1188, 1206, 1468 ; `source_control/header.rs` 57 ; `review/page.rs` 130, 143, 153, 244, 325, 501 ; `review/panel.rs` 160, 243, 286, 333, 370, 865 ; `review/mod.rs` 30, 37, 147, 159 ; `review/hosts.rs` 70, 239 ; `review/command.rs` 94, 123 ; `review/create.rs` 46 ; `review/conversation.rs` 308 ; `graph/mod.rs` 81, 318, 485, 513, 1077 ; `graph/menu.rs` 30, 216, 242 ; `diff/mod.rs` 271, 330, 2328 ; `diff/notes.rs` 63, 93, 120 ; `diff/send.rs` 63, 277, 351 ; `conflict/mod.rs` 220 ; `status_bar.rs` 363 | 48 | `hosts::link_of` / `conn_of` de l'espace ; `Link.scm`, `git_watched`, `git_too_old` restent par `Link` (donc par hôte) |

Appels des tests (inchangés, ou passés au faux `Hosts`) : `tab_area.rs` 7064 ; `shell.rs` 3997, 4404, 7270 ;
`review/create.rs` 529 ; `ports_panel.rs` 819 ; `source_control/model.rs` 651, 703 ; `jump/tests.rs` 393 ;
`windows/mod.rs` 2498, 2785, 3141 ; `space/cleanup_dialog.rs` 1711 ; `daemon_link.rs` 1057, 1156, 1445.
Aides intermédiaires repassées avec leur famille : `space::conn` (A, appelée par `space/mod.rs`, `cleanup_dialog.rs`),
`ports_panel::conn` (B), `source_control::conn` (C, appelée par `source_control/{mod.rs,header.rs,trust_dialog.rs}`).

**Files :** Modify les fichiers de la table (familles A, B, C), `crates/nyris-app/src/{sidebar/model.rs,
sidebar/trust.rs,hosts/mod.rs}` ; Test : `#[cfg(test)]` de `hosts/mod.rs` (scénarios par famille),
`sidebar/view.rs`, `tab_area.rs`, `source_control/mod.rs`, `review/panel.rs`.

**Interfaces :**
- Consumes : `hosts::{link_of, conn_of, model_of, require, error_toast}`, `SpaceRef` (tâche 2) ; `ProjectsModel`
  (`sidebar/model.rs`), `TabArea::set_connection` (`tab_area.rs`), `ScModel` (`source_control/model.rs`), `SpaceDoc`
  (`space_doc.rs`), R25 (`ws:<id>` chargé par le `Link` de l'hôte).
- Produces :
  - **Famille A** : chaque espace de la barre et de ⌘J porte sa clé `SpaceRef` ; `project_settings_of(space, cx)` lit le
    `ProjectsModel` de l'hôte de l'espace (`model_of`) ; `Current` reste le modèle du `Link` local (menus sans espace) ;
    `new_workspace::finish`, le dialogue d'entretien (`cleanup_dialog.rs` : plan de **l'hôte** de l'espace) et
    `space/mod.rs` passent par `link_of`.
  - **Famille B** : `TabArea` d'un espace distant reçoit la connexion de son `Link` (`set_connection`) ; ses terminaux
    (`terminal/link.rs::spawn_link`) et ses documents `ws:<id>` (R25) viennent de cet hôte ; `ports_panel` liste les
    ports de l'hôte de l'espace ; `jump::activate_tab` cherche le document dans le `Link` de l'hôte.
  - **Famille C** : `model_of` de `source_control`, la page et le panneau des PR, le graphe, le diff, les notes de
    revue, l'envoi des notes à un agent, les conflits et l'élément « Branche » de la barre d'état parlent au `Link` de
    l'hôte de l'espace ; `git_too_old` et `NO_GIT` disent la machine (« Démon trop ancien sur <machine> : git
    indisponible »).
  - Toute erreur `host_*` passe par `error_toast` ; aucune vue ne relance seule une requête sur un autre hôte.
- [ ] **Step 1 (A) : tests rouges** : `family_sidebar_routes_to_space_host` (faux démons local et B avec un espace
  `w1` chacun ; ouvrir le menu de `B:w1`, lire ses réglages de projet, ouvrir le dialogue d'entretien → seules des
  trames vers B ; puis `w1` local → seules vers le local) ; `project_settings_of_remote_space`.
- [ ] **Step 2 (A) :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 family_sidebar project_settings_of`
  → FAIL ; implémenter ; → PASS ; portes ; commit « app : barre de gauche et espaces par hôte ».
- [ ] **Step 3 (B) : tests rouges** : `family_tabs_routes_to_space_host` (onglet terminal ouvert dans `B:w1` →
  `TerminalCreate` reçu par B seul ; document `ws:w1` lu sur B ; deux bureaux sur B voient la même disposition) ;
  `ports_panel_lists_space_host` ; `jump_activates_remote_tab`.
- [ ] **Step 4 (B) :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 family_tabs ports_panel_lists
  jump_activates_remote` → FAIL ; implémenter ; → PASS ; portes ; commit « app : onglets et terminaux par hôte ».
- [ ] **Step 5 (C) : tests rouges** : `family_git_routes_to_space_host` (commit, note de revue, `GitWatch`, page des PR
  d'un espace de B → B seul ; `GitWatch` du local inchangé) ; `git_too_old_names_machine` (B sans git → texte « Démon
  trop ancien sur b : git indisponible ») ; `branch_item_reads_space_host`.
- [ ] **Step 6 (C) :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 family_git git_too_old
  branch_item` → FAIL ; implémenter ; → PASS ; tous les tests de l'app restent verts (`cargo test -p nyris-app`) ;
  portes ; commit « app : git et revue par hôte ».

### Task 4 : barre de gauche par machine, teintes, états, instantanés hors ligne

**Files :** Create `crates/nyris-app/src/{sidebar/machines.rs,hosts/snapshot.rs}` ; Modify
`crates/nyris-ui/src/{tokens.rs,contrast.rs}`, `crates/nyris-app/src/{sidebar/view.rs,sidebar/mod.rs,hosts/registry.rs}`
; Test : `#[cfg(test)]` de ces fichiers, `crates/nyris-daemon/tests/hosts.rs`.

**Interfaces :**
- Consumes : `Hosts`, `HostState` (tâche 2) ; `RemoteHostUpdate { host_id, change: snapshot | accent | nickname |
  forget }` (réponse `RemoteHosts`) et `RemoteHostList { with_snapshot: true }` (J11b T1, T6 : plafond de 1 Mio tenu par
  J11b) ; `HostSnapshot` (tâche 1) ; `NyrisTokens`, `TAB_TONES` (`tokens.rs`) ; `mobile_export.rs` (J11k1 T6) ;
  `zoom::scaled`.
- Produces :
  - `tokens.rs` : `pub const HOST_TONES: [(&str, &str, &str, &str); 8]` (nom, teinte, sombre, clair ; désaturées, sans
    l'ambre ; `RemoteHost.accent` porte le nom de la teinte, défaut : rang du `host_id` haché modulo 8) ;
    `mobile_export.rs` exporte `HOST_TONES` aux thèmes Compose et SwiftUI (report de J11k1) ; `NyrisTokens.host_tones: [Hsla; 8]` ; `contrast.rs` : chaque teinte AA (4,5:1) sur `#121316` et sur le
    fond clair de la barre.
  - `sidebar/machines.rs` : une section par machine, **la locale en tête** puis par nom ; en-tête : pastille de 8 px
    (`zoom::scaled(8., cx)`), nom (ou surnom), état en icône et en mot : « connectée », « connexion… », « hors ligne —
    Reconnecter », « trop ancienne », « arrêtée » (WSL, J11g) ; lignes de 24 px ; une seule machine (pas d'hôte
    distant) → aucun en-tête, barre de J3 inchangée ; menu clic droit (`sidebar/menu.rs` : Reconnecter, Renommer,
    Couleur, Oublier…) ; `RemoteHostUpdate { nickname | accent | forget }`.
  - hors ligne : l'arbre vient de l'instantané, grisé, actions d'écriture désactivées (« Cette machine est hors
    ligne ») ; « Oublier » sur un espace d'une machine injoignable le retire de l'instantané local seulement (J3 §8).
  - `hosts/snapshot.rs` : `pub(crate) const SNAPSHOT_MAX: usize = 1_048_576; pub(crate) const SNAPSHOT_DELAY: Duration
    = Duration::from_secs(5);` ; `pub(crate) fn compose(model: &ProjectsModel, docs: …) -> v1::HostSnapshot` (projets,
    espaces, titres d'onglets, dispositions `ws:<id>`) ; `pub(crate) fn fit(snap: &mut v1::HostSnapshot) -> usize`
    (au-delà de 1 Mio, retire d'abord les dispositions, puis les onglets des espaces les plus anciens : l'app n'envoie
    jamais ce que J11b refuserait) ;
    `pub(crate) fn forget_workspace(snap: &mut v1::HostSnapshot, id: &str)` ; écriture 5 s après le dernier changement
    du `Link` de l'hôte (minuterie annulée à chaque changement).
  - accessibilité : section lue « <machine>, <état>, <n> agents dont <k> a besoin de vous ».
- [ ] **Step 1 : tests rouges** :
  - `tokens.rs` / `contrast.rs` : `host_tones_aa_both_themes` ; `host_tones_never_amber` (aucune teinte à moins de 30°
    de `#e0a458`).
  - `sidebar/machines.rs` : `local_first_then_by_name` ; `state_labels` (cinq mots) ; `single_machine_no_header` ;
    `sidebar_four_hosts_layout_budget` (4 machines × 50 espaces : une mise en page ≤ 4 ms, §6) ;
    `machine_section_a11y_label`.
  - `hosts/snapshot.rs` : `snapshot_debounced_5s` (horloge simulée : trois changements en 4 s → une écriture à 5 s
    après le dernier) ; `snapshot_fits_1mib` ; `forget_removes_only_locally` (aucune trame vers l'hôte).
  - `tests/hosts.rs` : `hosts_snapshot_offline` (§9 : A et B ; l'app de test écrit l'instantané de B ; B arrêté → la
    liste lue sur A rend l'instantané ; la barre de faux démon montre les projets de B grisés depuis cet instantané).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-ui -p nyris-app -p nyris-daemon
  -- --test-threads=3 host_tones local_first state_labels single_machine sidebar_four machine_section snapshot_
  forget_removes hosts_snapshot_offline` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « barre de gauche par machine : teintes, états, instantanés hors ligne ».

### Task 5 : « Exécuter sur », « Automatique », routage

**Files :** Create `crates/nyris-runtime/src/hosts.rs`, `crates/nyris-app/src/hosts/run_on.rs` ; Modify
`crates/nyris-runtime/src/lib.rs`, `crates/nyris-app/src/{sidebar/new_workspace.rs,sidebar/add.rs,settings.rs,
hosts/mod.rs}` ; Test : `#[cfg(test)]` de `runtime/hosts.rs`, `run_on.rs`, `new_workspace.rs`,
`crates/nyris-daemon/tests/hosts.rs`.

**Interfaces :**
- Consumes : `Hosts`, `link_of` (tâche 2) ; `Checkout.host_id` de chaque projet (J3) ; `HostPressure` (tâche 7 ; avant
  elle `None`) ; `WorkspaceCreate` (J3, sur le `Link` de l'hôte choisi).
- Produces :
  - `runtime/hosts.rs` (pur ; repris par la CLI et J11h `--on auto`) : `pub const LOAD_PER_CORE: f64 = 1.5; pub const
    MEM_RATIO: f64 = 0.9;` ; `pub struct Candidate { pub host_id: String, pub local: bool, pub connected: bool, pub
    has_checkout: bool, pub pressure: Option<v1::HostPressure> }` ; `pub fn loaded(p: &v1::HostPressure) -> bool`
    (`load_per_core > 1.5 || mem_used / mem_total > 0.9`) ; `pub fn score(p: &v1::HostPressure) -> f64` (le plus grand
    de `load_per_core / 1.5` et `mem_used / mem_total / 0.9`) ; `pub fn pick_auto(c: &[Candidate]) -> Option<&str>`
    (connectés avec emplacement ; plus petit score ; égalité ou pression inconnue → la locale).
  - `run_on.rs` : sélecteur « Exécuter sur » du dialogue de nouvel espace et de « Nouveau projet… » : machine locale par
    défaut, ou réglage « Nouveaux espaces sur » (`workspaces.newOn` de `settings.json` : `local`, `auto`, ou un
    `host_id`) ; liste : hôtes où le projet a un emplacement, puis « Mettre en place sur… » (tâche 10), puis
    « Automatique » ; la création part par le `Link` de l'hôte choisi ; l'espace créé s'ouvre sous sa clé `SpaceRef`.
  - routage : `require(link, CAP_*)` avant chaque requête qui exige une capacité ; aucun repli sur un autre hôte.
- [ ] **Step 1 : tests rouges** :
  - `runtime/hosts.rs` : `pick_lowest_pressure` ; `tie_goes_local` ; `skips_offline_or_without_checkout` ;
    `loaded_threshold` (1,5 par cœur ; 90 % de mémoire ; 1,49 et 89 % → non).
  - `run_on.rs` : `default_from_setting` ; `only_hosts_with_checkout_listed` ; `auto_creates_on_picked`.
  - `new_workspace.rs` : `run_on_creates_on_chosen_host` (« Exécuter sur : b » → `WorkspaceCreate` reçu par B seul ;
    l'onglet ouvert porte `b:<id>`).
  - `tests/hosts.rs` (A, B, C) : `route_never_mixes_hosts` (espaces de même identifiant sur B et C ; terminal créé dans
    celui de B → présent sur B, absent de C) ; `offline_host_error_names_host` (C arrêté → `host_offline`, `host_id =
    C`, rien d'envoyé à B).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-app -p
  nyris-daemon -- --test-threads=3 pick_lowest tie_goes skips_offline loaded_threshold default_from only_hosts
  auto_creates run_on_creates route_never offline_host_error` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « Exécuter sur : choix de machine, automatique, routage ».

### Task 6 : palette (⌘J, `@machine:`) et élément « Machines » de la barre d'état

**Files :** Modify `crates/nyris-app/src/{jump/model.rs,jump/mod.rs,status_bar.rs,commands.rs}` ; Test : `#[cfg(test)]`
de ces fichiers, `jump/tests.rs`.

**Interfaces :**
- Consumes : `jump::model::{candidates, filters, SpaceItem}` (J4d), `status_bar::Item` (J4d, J5d, J5e), `Hosts`,
  instantanés (tâche 4).
- Produces :
  - ⌘J : candidats de toutes les machines connectées ; un résultat d'une autre machine porte le suffixe « · <machine> » ;
    filtre `@machine:<nom>` (préfixe du nom ou du surnom, sans casse) ; une machine hors ligne donne ses entrées depuis
    l'instantané, marquées « hors ligne » ; `SpaceItem.host: Option<String>`.
  - barre d'état : `Item::Machines` ajouté à `Item::ALL` (après `Disk`) ; texte « 3 machines · 1 hors ligne » ; masqué
    sans hôte distant ; clic → liste des machines, « Reconnecter », « Tout reprendre (terminaux et pilotage) » (tâches
    8, 11), « Réglages > Machines ».
  - `commands.rs` : « Machines », « Reconnecter <machine> » (une par hôte hors ligne), « Ajouter une machine… » (renvoie
    au dialogue de code d'appairage de J11b), « Ouvrir dans une nouvelle fenêtre » (tâche 12), « Mettre en place sur… »
    (tâche 10), « Tout reprendre (terminaux et pilotage) » ; aucun raccourci.
- [ ] **Step 1 : tests rouges** : `jump` : `results_suffixed_with_machine` ; `machine_filter_prefix` ;
  `offline_results_from_snapshot` ; `status_bar.rs` : `machines_item_text` (« 3 machines · 1 hors ligne » ; « 2
  machines » sans hors ligne) ; `machines_item_hidden_alone` ; `commands.rs` : `j11e_commands_listed` (décompte des
  catégories à jour).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 results_suffixed machine_filter
  offline_results machines_item j11e_commands` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « palette et barre d'état : toutes les machines ».

### Task 7 : pression des hôtes, nom de machine, Réglages > Machines

**Files :** Create `crates/nyris-daemon/src/hosts/pressure.rs`, `crates/nyris-app/src/settings_window/machines.rs` ;
Modify `crates/nyris-daemon/{Cargo.toml,src/hosts/mod.rs,src/server.rs}`,
`crates/nyris-app/src/{settings_window/mod.rs,sidebar/machines.rs,hosts/registry.rs}` ; Test : `#[cfg(test)]` de
`pressure.rs`, `machines.rs`, `crates/nyris-daemon/tests/hosts.rs`.

**Interfaces :**
- Consumes : `LinkSettings.machine_name`, `LinkSettingsSet` (J11a2 T8, `LocalOnly`), `Status.machine_name` (23) ;
  `runtime::hosts::loaded` (tâche 5) ; `ConnHandle.id`, fermeture des connexions (`server.rs`).
- Produces :
  - `pressure.rs` : `pub(crate) const PERIOD: Duration = Duration::from_secs(5);` ; `pub(crate) fn parse_loadavg(text:
    &str) -> Option<f64>` ; `pub(crate) fn parse_meminfo(text: &str) -> Option<(u64, u64, u64, u64)>` (`MemTotal`,
    `MemAvailable`, `SwapTotal`, `SwapFree`, octets) ; `pub(crate) fn sample() -> io::Result<v1::HostPressure>` (Linux
    `/proc/loadavg`, `/proc/meminfo` ; macOS `libc::getloadavg`, `sysctl hw.memsize`, `host_statistics64`,
    `vm.swapusage` ; Windows `GlobalMemoryStatusEx` et la part occupée de `GetSystemTimes` sur la période × nombre de
    cœurs ; `cores` = `available_parallelism`) ; `pub(crate) struct Pressure` (abonnés par connexion ; un échantillon
    toutes les 5 s **tant qu'au moins une connexion est abonnée**, `HostPressureChanged` à chacun, rendu tout de suite à
    l'abonnement ; désabonné à la fermeture).
  - `settings_window/machines.rs` : page « Machines » : champ « Nom de cette machine » (« Montré aux téléphones et aux
    autres machines », `LinkSettingsSet`) ; liste des machines (pastille, nom, surnom, couleur, « Reconnecter au
    lancement », « Oublier… ») en lignes de 28 px ; place réservée à « Peut piloter cette fenêtre » (tâche 11) et à la
    sous-page « SSH » (J11f).
  - pastille « chargée » dans l'en-tête de machine quand `loaded` (icône et mot, **pas d'ambre**) ; infobulle « Charge
    2,1 par cœur · mémoire 93 % » ; `HostEntry.pressure` tenu par `HostPressureWatch { on: true }` sur chaque `Link`
    connecté dont la section est visible.
- [ ] **Step 1 : tests rouges** : `pressure.rs` : `parse_proc_meminfo` (texte fixe) ; `parse_loadavg_line` ;
  `sample_has_cores_and_memory` ; `tests/hosts.rs` : `pressure_every_5s_while_watched` (horloge simulée : deux
  événements en 10 s ; désabonné → plus rien) ; `pressure_stops_on_disconnect` ; `machine_name_in_status` (réglé par
  `LinkSettingsSet` → `Status.machine_name`, et sur B via le tunnel) ; `machines.rs` : `loaded_pill_not_amber` ;
  `machine_name_field_saves`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 parse_proc parse_loadavg sample_has pressure_ machine_name loaded_pill` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « machines : pression toutes les 5 s, nom de machine, Réglages > Machines ».

### Task 8 : taille tenue par un appareil (puce, « Reprendre », « Tout reprendre ») et écho prédictif

**Files :** Create `crates/nyris-app/src/terminal/{pilot_chip.rs,echo.rs}` ; Modify
`crates/nyris-daemon/src/terminals/mod.rs`, `crates/nyris-app/src/{terminal/view.rs,terminal/mod.rs,settings.rs,
status_bar.rs}` ; Test : `#[cfg(test)]` de ces
fichiers, `crates/nyris-daemon/tests/hosts.rs`.

**Interfaces :**
- Consumes : `take_pilot`, `meta.pilot` (`terminals/mod.rs`, J2) ; retour automatique à 5 s et pilote de bureau
  retenu (J11a2 T5, `pilot_auto_restore_5s`, noms à relire) ; identité de lien de la connexion (`ConnHandle`, J11a2 :
  nom d'appareil, genre, portée) ; `PilotInfo`, `TerminalPilot`, `TerminalTakeBack` (tâche 1) ; `nyris_term::predict::{Predictor, EchoMode, Screen, Overlay, OverlayState, AUTO_RTT_MS}` et
  `crates/nyris-term/predict_vectors.json` (J11k1 T6, Ruling 7 : posés là, branchés ici) ; `HostEntry.rtt_ms` (tâche 2).
- Produces :
  - démon : à chaque changement de pilote, `TerminalPilot { terminal_id, pilot }` publié et `TerminalInfo.pilot` tenu
    (`label` = nom de l'appareil du lien ; absent quand un bureau local pilote) ; bras 288 : `terminal_id` → le
    dernier pilote de bureau redevient pilote tout de suite (taille rendue) ; `all` → tous les terminaux tenus par un
    appareil distant ; un appareil `read` n'est jamais pilote (règle de J11a2, vérifiée).
  - `pilot_chip.rs` : puce « Taille tenue par <appareil> — Reprendre » en tête du terminal (région vivante, §7), fond
    `#121316`, ambre seulement au focus ; « Reprendre » → `TerminalTakeBack { terminal_id }` sur le `Link` de l'hôte du
    terminal ; « Tout reprendre » (palette, barre d'état) → `TerminalTakeBack { all }` sur chaque `Link` connecté, puis
    `AppControlSet { revoke_all }` (tâche 11).
  - `echo.rs` : réglage `terminal.predictiveEcho` (`off`, `auto` par défaut, `always` ; Réglages > Terminal « Écho
    prédictif : Désactivé / Automatique / Toujours ») ; seulement pour un terminal d'un hôte distant ; un `Predictor::new(mode)` par
    terminal, `set_rtt(rtt_ms)` à chaque mesure (`active()` : `auto` au-delà de `AUTO_RTT_MS` = 30) ; `typed` à chaque
    frappe, `frame` à chaque image du démon ; `Overlay` `Pending` soulignés et atténués, `Erased` retirés ; affichés dans
    l'image de la frappe (≤ 16 ms, §6).
- [ ] **Step 1 : tests rouges** :
  - `tests/hosts.rs` : `remote_pilot_event_published` (téléphone de test, faux appareil `mobile` sur un lien, tape →
    `TerminalPilot.pilot.label` = son nom, `TerminalInfo.pilot` posé) ; `take_back_restores_desktop_size` (taille du
    téléphone, puis `TerminalTakeBack` → taille du bureau, `pilot` absent) ; `take_back_all` ; `read_never_pilot`.
  - `nyris-term` : `predict_vectors` (§9, test de J11k1) reste vert, inchangé.
  - `echo.rs` : `auto_above_30ms_only` ; `never_local_terminal` ; `echo_frame_budget` (frappe → prédiction dans la même
    image, ≤ 16 ms).
  - `pilot_chip.rs` : `chip_text_and_take_back` (faux démon : puce « Taille tenue par Pixel — Reprendre » ; clic →
    `TerminalTakeBack` envoyé au `Link` de l'hôte du terminal seulement) ; `take_back_all_every_host`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-term -p nyris-app
  -- --test-threads=3 remote_pilot take_back read_never_pilot predict_vectors auto_above never_local echo_frame
  chip_text` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « terminaux : puce de taille tenue, Reprendre, écho prédictif des machines distantes ».

### Task 9 : commandes rapides dans le démon, import unique, `nyris quick-command`

**Files :** Create `crates/nyris-daemon/src/hosts/quick.rs`, `crates/nyris-cli/src/quick_command.rs`,
`crates/nyris-cli/tests/quick_command.rs` ; Modify `crates/nyris-daemon/src/{db/hosts.rs,hosts/mod.rs}` (J11b T6 a créé
`db/hosts.rs`),
`crates/nyris-app/src/{terminal/quick_commands.rs,settings_window/mod.rs}`, `crates/nyris-cli/src/main.rs` ; Test :
`#[cfg(test)]` de `quick.rs`, `db/hosts.rs`, `quick_commands.rs`, `tests/hosts.rs`, `cli/tests/quick_command.rs`.

**Interfaces :**
- Consumes : table `quick_commands (id, kind, title, body, agent, submit, sort, updated_at_ms)` (`0016`, J11a2) ;
  `daemon_settings` (J5a) ; `QuickCommand`, `QuickCommandEdit`, `QuickCommands` (tâche 1) ; règle `ControlHuman`
  (`link/scope.rs`) ; test « un humain répond » de J8a ; `quick_commands`, `menu_commands`, `QuickCommand`
  (`terminal/quick_commands.rs`, J2c1, `Settings::root_value`) ; `--host` global (J11b T8, `host_opt::connect`).
- Produces :
  - `db/hosts.rs` (à côté de `RemoteHostRow` de J11b) : `pub(crate) struct QuickCommandRow { … }` ; `Db::quick_list(&self) -> rusqlite::Result<Vec<…>>`
    (par `sort`) ; `Db::quick_upsert(&self, row)` ; `Db::quick_delete(&self, id)` ; `Db::quick_reorder(&self, ids:
    &[String])` ; `Db::quick_count(&self) -> usize`.
  - `quick.rs` : `pub(crate) const MAX: usize = 200;` ; bras 286 (liste, `imported` = réglage `quickCommands.imported`)
    et 287 : `upsert` (titre 1–80 caractères nettoyés, corps 1–4 000, `kind` connu, `agent` non vide pour `agent` ;
    201ᵉ → `invalid_argument` « 200 commandes au plus sur cette machine ») ; `delete` ; `reorder` ; `import` (une seule
    fois : `quickCommands.imported` posé dans la même transaction ; un second appel rend la liste avec `imported: true`
    sans rien écrire) ; `HostStateChanged { kinds: ["quick_commands"] }` à chaque écriture.
  - app `quick_commands.rs` : `menu_commands(workspace, cx)` lit la liste **de l'hôte du terminal courant**
    (`QuickCommandList` sur son `Link`, tenue à jour par `HostStateChanged`) ; à la première connexion du `Link` local
    avec `hosts.v1`, si `quick_commands_imported` manque dans `settings.json`, envoie `import` des entrées globales
    (`append_enter` → `submit`), puis pose la marque ; la clé `quick_commands` n'est plus lue ensuite, sauf les entrées à
    `"project"` (Écart 2) ; si `settings.json` change après l'import, toast « Commandes rapides gérées par Nyris :
    modifiez-les dans Réglages > Commandes rapides » ; éditeur Réglages > Commandes rapides (ajouter, modifier,
    supprimer, réordonner ; portée globale ; machine choisie).
  - CLI : `nyris quick-command list [--json]`, `add --title <t> --body <b> [--kind terminal|agent] [--agent <a>]
    [--no-submit]`, `edit <id> …`, `rm <id>`, `run <id|titre> [--terminal <id>]` (envoi par la saisie de J2 : garde de J8
    comprise, `term_send_refused` vers un terminal bloqué) ; `--host` vaut. Sur un lien ou un tunnel, `cli` → `human_required`,
    sortie 3 (§5.11 : « commandes rapides […] non » pour `cli`).
- [ ] **Step 1 : tests rouges** :
  - `quick.rs` : `cap_200_per_machine` ; `title_and_body_bounds` ; `reorder_keeps_all`.
  - `tests/hosts.rs` : `quick_commands_import_once` (§9 : deux apps de test importent en même temps → une seule liste,
    `imported: true` pour la seconde, aucun doublon) ; `quick_command_edit_human_only` (sur un lien : `mobile` → accepté ;
    `cli` distante → `human_required` ; `peer` → refusé) ; `host_state_changed_quick_commands`.
  - `quick_commands.rs` (app) : `import_maps_global_entries_only` (globale `append_enter: false` → `submit: false` ;
    entrée à `project` non importée et toujours lue) ; `menu_uses_terminal_host` ; `settings_edit_after_import_toasts`.
  - `cli/tests/quick_command.rs` : `add_list_rm_roundtrip` (texte et `--json`) ; `run_respects_terminal_guard`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -p nyris-cli
  -- --test-threads=3 cap_200 title_and_body reorder_keeps quick_command host_state_changed import_maps menu_uses
  settings_edit_after add_list_rm run_respects` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « commandes rapides dans le démon, import unique, nyris quick-command ».

### Task 10 : emplacements par hôte, `scripts.initialize`, « Mettre en place sur… », `nyris project setup`

**Files :** Create `crates/nyris-daemon/src/hosts/{setup.rs,remote.rs}`, `crates/nyris-cli/src/project_setup.rs`,
`crates/nyris-cli/tests/project_setup.rs` ; Modify `crates/nyris-daemon/src/{db/projects.rs,db/hosts.rs,
hosts/mod.rs,projects/config.rs,projects/trust.rs,projects/clone.rs}`, `crates/nyris-cli/src/main.rs`,
`crates/nyris-app/src/{hosts/run_on.rs,sidebar/machines.rs,sidebar/menu.rs}` ; Test : `#[cfg(test)]` de `setup.rs`,
`remote.rs`, `config.rs`, `tests/hosts.rs`, `cli/tests/project_setup.rs`.

**Interfaces :**
- Consumes : `checkouts (project_id, host_id, path, setup_state, setup_method, …)`, `UNIQUE (project_id, host_id)`,
  `+ remote_project_id, setup_error` (`0016`) ; `Db::checkout_upsert`, `Db::checkouts` ; `Db::local_checkouts()` et
  `remote_checkout_ignored_locally` (J11a2 T6, R10) ; `ProjectAdd`, `ProjectClone`, `ProjectCreate` (J3) ;
  `operations::start` et `OperationStarted/Progress/Done` (J3) ; `trust::{hash, is_trusted}`, `runner` (J3c) ; ouverture
  d'une session de lien par le démon : `link::outbound::open_session(state, host: &RemoteHostRow, hello: v1::Hello) ->
  Result<(LinkStream, HelloReply), v1::Error>` (J11b T6) et `Db::remote_host` (J11b T6) ; `Connection::over` (J11b T7) ;
  `Delegation { client_kind, scope, origin_label, human_key, depth }` (J11a2, J11b) ; `delegation::effective` sur l'hôte
  (J11b T7 : la portée ne fait que baisser).
- Produces :
  - `remote.rs` (Écart 6) : `pub(crate) async fn session(state: &Arc<State>, host_id: &str, delegation: v1::Delegation)
    -> Result<Arc<Connection>, v1::Error>` (`Db::remote_host`, `Hello { client_kind, delegation, capabilities }`,
    `open_session`, puis `Connection::over` ; gardée tant qu'elle vit, une par couple hôte–délégation ; fermée par
    `Tunnels::close_host` à l'oubli de l'hôte) ; `pub(crate) async
    fn call(state: &Arc<State>, host_id: &str, delegation: v1::Delegation, method: Method) -> Result<response::Result,
    v1::Error>` (`host_offline`, `host_unknown`, `host_not_served` remplissent `Error.host_id`) ; `pub(crate) fn
    delegation_of(conn: &ConnHandle) -> v1::Delegation` (genre et portée **de l'appelant**, jamais plus).
  - `setup.rs` : bras 284 (opération longue `project_setup`) : un emplacement existe pour `(projet, hôte)` →
    `already_exists` ; `existing` → `ProjectAdd { path }` sur l'hôte ; `clone` → `ProjectClone` sur l'hôte (URL vide :
    `origin` de l'emplacement local ; identifiants **de l'hôte**) ; `create` → `ProjectCreate` ; puis ligne `checkouts
    (project_id, host_id, path, setup_method, setup_state, remote_project_id)` ; échec → `setup_error` posé, `setup_state
    = 'failed'` ; ambre « mise en place en cours » dans la barre tant que l'opération tourne. Bras 285 : retire la ligne
    (destructif confirmé, J8 : `--yes` exigé en CLI) ; `delete_files` → la requête de suppression de projet de J3 sur
    l'hôte avec suppression des fichiers, sinon les fichiers restent.
  - `config.rs` : `RepoConfig.initialize: Option<String>` (`scripts.initialize` d'`orca.yaml`, borné comme `setup`) ;
    `trust.rs` : `pub(crate) fn initialize_content(script: &str) -> String` ; `clone.rs` : après un clonage, si
    `initialize` existe, il tourne **sur l'hôte** dans un terminal visible quand son empreinte est approuvée
    (`is_trusted`), sinon `setup_state = 'needs_trust'` et l'invite de confiance de J3c le montre ; jamais lancé sans
    approbation.
  - app : « Mettre en place sur… » (dialogue : machine, « Dossier existant / Cloner / Créer », chemin sur la machine) ;
    `run_on` liste l'hôte dès que sa ligne existe.
  - CLI : `nyris project setup <projet> --host <h> (--existing <chemin> | --clone [<url>] | --create)`, `nyris project
    setups [<projet>] [--json]`, `nyris project setup-delete <id> [--delete-files] [--yes]` (sans `--yes` hors humain :
    sortie 3, `confirmation_required`).
- [ ] **Step 1 : tests rouges** :
  - `config.rs` : `parses_scripts_initialize` (fixture de J3 qui le porte : `initialize: echo init`).
  - `remote.rs` : `delegation_never_widens` (appelant `read` → délégation `read` ; `cli` → `cli`).
  - `tests/hosts.rs` (A, B) : `project_setup_clone_on_host` (§9 : dépôt de test servi par un chemin de B ; le clonage
    tourne dans le `HOME` de B ; ligne `checkouts` sur A avec `host_id = B`, `remote_project_id` posé) ;
    `setup_existing_on_host` ; `setup_twice_already_exists` ; `setup_row_ignored_locally` (R10 : découverte, `missing`,
    entretien et suppression de A ne touchent pas la ligne de B ni son chemin) ; `initialize_needs_trust` ;
    `initialize_runs_trusted` ; `setup_delete_keeps_files` ; `setup_read_device_refused` (appareil `read` → `scope_denied`).
  - `cli/tests/project_setup.rs` : `project_setup_cli_roundtrip` (texte et `--json`) ; `setup_delete_exit_3`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 parses_scripts delegation_never project_setup setup_ initialize_` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; tests de J3 verts ; portes ; porte Windows.
- [ ] **Step 5 :** commit « emplacements par machine, scripts.initialize approuvé, nyris project setup ».

### Task 11 : pilotage de l'interface par un autre hôte ou appareil (accord, bannière, « Tout reprendre »)

**Files :** Create `crates/nyris-daemon/src/hosts/app_control.rs`, `crates/nyris-app/src/hosts/{app_control.rs,
banner.rs}` ; Modify `crates/nyris-daemon/src/{app_relay.rs,hosts/mod.rs,db/hosts.rs}`, `crates/nyris-app/src/{app_command.rs,
settings_window/machines.rs,settings_window/devices.rs,shell.rs}`, le module de `nyris serve` (J11c, nom à relire)
; Test : `#[cfg(test)]` de ces fichiers, `crates/nyris-daemon/tests/hosts.rs`.

**Interfaces :**
- Consumes : `AppRelay` (J8a, `app_relay.rs`), `AppCommand`, `execute` (`app_command.rs`, J8a), `AppCommandDone` (J8a) ;
  `remote_hosts.app_control` (`0016`) et `RemoteHost.app_control` (16, J11b T1) ; `daemon_settings` ; identité de lien de la connexion (J11a2) ; révocation
  d'appareil (J11b T4) ; `AppControlSet` (tâche 1).
- Produces :
  - démon `app_control.rs` : `pub(crate) fn admit(conn: &ConnHandle, state: &State) -> Result<(), v1::Error>` : connexion
    locale → `Ok` ; connexion d'un lien ou d'un tunnel dont l'appareil n'est pas dans `app_control.devices` →
    `scope_denied` (« Pilotage de cette fenêtre non accordé à <appareil> ») ; bras 289 (`LocalOnly`, humain : test de
    J8a, sinon `human_required`) : `device_id` → liste du réglage ; `host_id` → `remote_hosts.app_control` ; `revoke_all`
    → les deux vidés ; `HostStateChanged { kinds: ["app_control"] }` ; un appareil révoqué sort de la liste.
  - `nyris serve --grant-desktop-control <appareil>` : `AppControlSet { device_id, granted: true }` au démarrage (local,
    humain).
  - app `hosts/app_control.rs` : `pub(crate) fn admit_remote(host_id: &str, cx: &App) -> bool` ; un `AppCommand` arrivé
    par le `Link` d'un hôte non accordé n'est pas exécuté et répond `AppCommandDone { refused, "scope_denied" }` (Écart
    4) ; accordé → `execute` de J8a et bannière.
  - `banner.rs` : bannière « <machine> pilote cette fenêtre — Arrêter » (région vivante), visible tant qu'une commande
    est venue de cet hôte ou appareil depuis moins de 30 s ; « Arrêter » → `AppControlSet { granted: false }` ;
    « Tout reprendre » (tâche 8) retire tous les accords.
  - Réglages > Machines et > Appareils : interrupteur « Peut piloter cette fenêtre » (confirmation à l'activation).
  - Restent permis sans accord : le courrier d'orchestration vers un coordinateur d'ici, les notifications.
- [ ] **Step 1 : tests rouges** :
  - `tests/hosts.rs` : `app_control_requires_grant` (§9 : appareil distant qui envoie un `AppCommand` au démon local
    sans accord → `scope_denied`, l'app de test ne reçoit rien ; accordé → remis) ; `app_control_set_local_human_only`
    (CLI locale sans humain → `human_required` ; sur un lien → `local_only`) ; `revoked_device_loses_grant`.
  - app `app_control.rs` : `remote_app_command_needs_host_grant` (faux démon B relaie un `AppCommand` → refusé sans
    `remote_hosts.app_control`, exécuté avec) ; `app_control_revoke_all`.
  - `banner.rs` : `banner_text_and_live_region` ; `banner_hides_after_30s` (horloge simulée) ; `banner_amber_only_on_focus`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -p nyris-cli
  -- --test-threads=3 app_control revoked_device_loses remote_app_command banner_` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « pilotage de l'interface : accord local, bannière, Tout reprendre ».

### Task 12 : fenêtres par projet, liens d'invite, PR et fils de toutes les machines

**Files :** Create `crates/nyris-runtime/src/prompt_link.rs`, `crates/nyris-app/src/hosts/prompt_link.rs`,
`crates/nyris-cli/src/prompt_link.rs` ; Modify `crates/nyris-runtime/src/lib.rs`, `crates/nyris-app/src/{app_command.rs,
windows/mod.rs,sidebar/menu.rs,review/page.rs,review/panel.rs,main.rs}`, la vue d'activité de J10c
(`crates/nyris-app/src/activity/`, nom à relire), `scripts/macos-dev-app.sh` (J6c : `CFBundleURLTypes`, schéma
`nyris`), le fichier `.desktop` de Linux et la clé du registre utilisateur de Windows (écrits par l'app au premier
lancement, à relire avec J11b qui déclare déjà `nyris://pair`) ; Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : fenêtres de J4c (`windows/mod.rs` : `open_beside`, `new_window`, `show_space`) ; `AppCommand` et `execute`
  (J8a) ; page et panneau des PR de J5d ; activité et chats de chaque `Link` (J10c, J7) ; `Hosts` ; `PromptDraft`,
  `ShowHost` (tâche 1).
- Produces :
  - `runtime/prompt_link.rs` (pur ; vecteurs `crates/nyris-runtime/tests/prompt_links.json` rejoués par J11m et J11n) :
    `pub const TEXT_MAX: usize = 16 * 1024;` ; `pub struct PromptLink { pub text: String, pub repo: Option<String>, pub
    agent: Option<String>, pub model: Option<String>, pub pr: Option<String>, pub host: Option<String>, pub workspace:
    Option<String> }` (`workspace` : nom ou identifiant d'espace, ajouté pour J14h ; réconciliation du 2026-12-28 : **seule
    grammaire de `nyris://prompt`**, J14h la réutilise) ; `pub fn
    parse(url: &str) -> Result<PromptLink, PromptLinkError>` (schéma `nyris` et chemin `prompt` seuls ; `%XX` décodés à
    la main ; texte ≤ 16 Kio après décodage ; caractères de contrôle retirés sauf `\n` et `\t` ; paramètres inconnus
    ignorés).
  - app `hosts/prompt_link.rs` : URL reçue du système, ou `AppCommand.prompt_draft` (`nyris prompt-link <url>`) → le
    composer de l'espace visé (dépôt et machine, sinon l'espace affiché) **rempli, jamais envoyé** ; `show_host` →
    machine sélectionnée dans la barre de gauche ; `agent` inconnu → brouillon sans agent et note « agent inconnu ».
  - fenêtres : « Ouvrir dans une nouvelle fenêtre » sur un projet ou une machine (fenêtre de J4c filtrée sur ce projet ou
    cette machine) ; un espace créé ailleurs pour ce projet s'ouvre dans sa fenêtre, toast « créé dans une autre
    fenêtre ».
  - PR : la page des PR de J5d regroupe les PR des projets de toutes les machines connectées (même dépôt distant sur deux
    machines = une ligne, machines en puces) ; vues enregistrées propres à l'appareil (réglage local de l'app).
  - fils : l'activité et les chats de toutes les machines connectées s'affichent ensemble, nom de la machine en suffixe ;
    l'état lu ou classé est écrit sur le démon de l'hôte de l'événement (`AttentionSet` de J11d sur son `Link`).
  - CLI : `nyris prompt-link <url>` → `AppCommand.prompt_draft` (sortie 0 ; app absente : message de J8a).
- [ ] **Step 1 : tests rouges** :
  - `prompt_link.rs` : `prompt_link_parse_limits` (16 Kio + 1 → refusé ; contrôle retiré ; inconnu ignoré ;
    `nyris://pair?c=…` et `https://` refusés) ; `prompt_link_vectors` (fichier de vecteurs).
  - `hosts/prompt_link.rs` : `prompt_link_never_sends` (composer rempli, aucune requête d'envoi de chat ou de saisie
    émise) ; `prompt_link_targets_repo_host`.
  - `windows/mod.rs` : `created_elsewhere_routes_to_project_window` ; `open_machine_in_new_window`.
  - `review/page.rs` : `prs_grouped_across_machines`.
  - activité : `threads_of_all_machines_listed` ; `mark_read_goes_to_event_host`.
  - `cli` : `prompt_link_cli_sends_app_command`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-app -p nyris-cli -- --test-threads=3
  prompt_link created_elsewhere open_machine prs_grouped threads_of_all mark_read_goes` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « fenêtres par projet, liens d'invite, PR et fils de toutes les machines ».

### Task 13 : bout en bout, accessibilité, notices, `features.md`

**Files :** Create `crates/nyris-daemon/tests/hosts_e2e.rs` ; Modify `crates/nyris-app/src/hosts/mod.rs` (test sans
tête), `THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test : `tests/hosts_e2e.rs`, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède ; `test_support::{a11y_tree, a11y_role}` ; enregistreur de goldens `nyris_link::test_host::Recorder` (`Recorder::new`, `into_golden(scenario, scrub)`,
  J11a1 T7) et dossier `proto/goldens/`.
- Produces : un scénario qui suit le « Livré » ; goldens `hosts.v1` (`HostPressure`, `QuickCommands`, `TerminalPilot`,
  `ProjectSetupCreate`) enregistrés pour J11m et J11n.
- [ ] **Step 1 : test `j11e_end_to_end`** (démons A local, B et C appairés en `machine`, téléphone de test) : barre à
  trois machines ; C arrêté → instantané grisé, `host_offline` avec `host_id = C` sans attente ; « Exécuter sur :
  Automatique » choisit la moins chargée (pression simulée) ; un terminal ouvert dans un espace de B vit sur B ; le
  téléphone tape dans ce terminal → puce, « Reprendre » → taille du bureau ; commandes rapides importées une fois, menu
  par hôte ; `nyris project setup --host b --clone` → ligne `checkouts` d'hôte B ; un `AppCommand` de B refusé, puis
  accordé → bannière ; `nyris prompt-link 'nyris://prompt?text=hi'` → brouillon, rien envoyé.
- [ ] **Step 2 : test app sans tête `j11e_app_accessibility`** : section de machine lue « b, connectée, 3 agents dont 1 a
  besoin de vous » ; puce et bannière en région vivante ; zoom 200 % sans débordement de la barre de gauche ni de la
  page Machines (§9 « zoom 200 % sans débordement ») ; tout au clavier (Tab, flèches dans Réglages > Machines).
- [ ] **Step 3 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --test hosts_e2e -- --test-threads=3 j11e_` → PASS (sinon
  corriger la tâche en cause, pas le test).
- [ ] **Step 4 :** `THIRD_PARTY_NOTICES.md`, section Orca (MIT, `aa011193`) : instantanés
  (`remote-layout-snapshot/`, `host-repo-catalog-snapshot/`), nom de machine (`machine-identity/`), routage et « host not
  served » (`providers/`), retour à 5 s et « Tout reprendre » (`terminal-desktop-reclaim.ts`), accord de pilotage et
  bannière (`remote-policies/`, `ssh/`), fenêtres par projet (`window/`). `docs/features.md` : table « Lignes » de ce
  plan (`[x]` et `[~]` avec leur renvoi).
- [ ] **Step 5 :** suite complète une fois : build du démon et du pty-host, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10
  cargo test -j 3 --workspace -- --test-threads=3`, clippy du workspace, porte Windows, `cargo fmt --all --check` → verts.
- [ ] **Step 6 :** commit « J11e : bout en bout, accessibilité, notices, features.md ».

**Vérification manuelle (propriétaire, non faite par les agents) :** Mac AZERTY, deux machines appairées (le Mac et un
Mac mini ou un serveur Linux) : la barre montre les deux, teintes distinctes, la locale en tête ; couper le réseau du
Mac mini : sa section passe « hors ligne — Reconnecter », grisée, l'app ne gèle pas ; ouvrir un Claude sur le Mac mini
depuis le téléphone : la puce « Taille tenue par <téléphone> » apparaît sur le Mac, « Reprendre » rend la taille ;
écho prédictif sur un terminal du Mac mini par Tailscale (frappe sans latence visible) ; ⌘J `@machine:mini` ;
`open 'nyris://prompt?text=bonjour'` ouvre un brouillon non envoyé ; VoiceOver lit la section de machine.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Hôtes SSH dans `Hosts` (états « connexion… », invites), sous-page « SSH » de Réglages > Machines, « Ouvrir ici » | J11f |
| WSL : état « arrêtée — Démarrer », `HostStateChanged { wsl }`, rebond | J11g |
| `worker-start --on <hôte>|auto` (reprend `pick_auto`, `hosts::remote`), délégation « sur <machine> », poursuivre un fil, `nyris host list|name|rm|test` pour tous les hôtes | J11h |
| `HostStateChanged { environments }`, « Exécuter sur : <recette> » dans le sélecteur de la tâche 5 | J11j |
| Écrans mobiles : pression, commandes rapides, emplacements, liens d'invite, PR entre machines (goldens de la tâche 13) | J11m, J11n |
| Navigateur piloté par un hôte (l. 578, part navigateur) | J12 |
| Mise à jour de l'app de bureau d'une autre machine | J14 |

## Self-review

- **Couverture de la spec** : §5.18 registre → 2 ; plusieurs `Link` → 2, 3 ; barre de gauche et instantanés → 4 ;
  « Exécuter sur » → 5 ; répartition → 5 ; routage → 2, 3, 5 ; palette et barre d'état → 6 ; nom de machine → 7 ;
  pression → 7 ; PR et vues → 12 ; fenêtres par projet → 12 ; liens d'invite → 12 ; lire les fils → 12 ; §5.19 puce,
  « Reprendre », « Tout reprendre », écho → 8 ; §5.20 → 9 ; §5.21 → 10 (CLI, « Oublier » en 4) ; §5.22 → 11 ; §5.29
  (`project`, `quick-command`, `prompt-link`, `--grant-desktop-control`) → 9, 10, 11, 12 ; §5.32 commandes → 6 ; §5.33
  → 4, 7, 8, 11 ; §6 (4 × 50, écho) → 4, 8 ; §7 → 4, 8, 11, 13 ; R5 → 1 ; R10 → 10 ; R11 → 2 ; R24 → 2 ; R25 → 2, 3 ;
  R28 → 3. Tests du §9 de J11e : `hosts_snapshot_offline` (4), `quick_commands_import_once` (9),
  `project_setup_clone_on_host` (10), `app_control_requires_grant` (11), `predict_vectors` (8) ; app : deux machines
  dont une hors ligne (4), « Exécuter sur » (5), puce et « Reprendre » (8), bannière (11), zoom 200 % (13) ; CLI : verbes
  en texte et JSON (9, 10, 12).
- **Types** : `SpaceRef`, `Hosts`, `HostEntry`, `link_of`, `conn_of`, `model_of`, `require`, `error_toast` (T2) repris
  en T3 à T12 ; `HostSnapshot` (T1) en T4 ; `pick_auto`, `loaded` (T5) en T7 et J11h ; `HostPressure` (T1) en T5, T7 ;
  `PilotInfo`, `TerminalTakeBack` (T1) en T8 ; `QuickCommand*` (T1) en T9 ; `hosts::remote::{session, call,
  delegation_of}` (T10) en J11g, J11h ; `AppControlSet` (T1) en T8, T11. Noms amont relus sur les plans du 2026-12-28 : J11b (`RemoteHost`,
  `RemoteHostUpdate`, `connect_host`, `Connection::over`, `link::outbound::open_session`, `db/hosts.rs`, `host_opt`),
  J11d (`Presence::subscribe_link`), J11k1 (`nyris_term::predict`), J11f (fusion). J11a1 (`test_host::Recorder`). Encore « à relire » (plans
  J11a2, J11c non écrits au moment de la relecture) : identité de lien de `ConnHandle`, `local_checkouts`, retour à 5 s,
  `LinkSettings`, module de `nyris serve`.
- **Review Focus** : six scénarios, chacun avec sa tâche et son test.
- **Proportion** : signatures, valeurs, ordres de contrôle et assertions ; aucun corps de fonction.
