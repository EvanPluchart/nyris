# J12h — Plugins qui s'exécutent : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12 compte quinze plans, dans l'ordre de R55 : **J12a → (J12b ∥ J12c) → (J12d ∥ J12e) → (J12f ∥
J12i) → (J12g ∥ J12h) → J12j → (J12k ∥ J12l) → J12m → (J12n ∥ J12o)**, 158 tâches (spec §7). **J12h** (ce plan,
**12 tâches**, capacité `plugin.process.v1`) tourne **en parallèle de J12g** (`2026-12-28-j12g-html-agents.md`), un agent
lourd chacun. Il part de `main` **après la fusion de J12f et J12i** (donc de J12a à J12e) et de ses amonts : J8a (genre
effectif, `peer.rs`, CLI, `exit_for`), J8c (skills livrées, guides), J8e (manifeste, installation, plan, `--approve`,
mode `dev`, page Plugins), J9a à J9d (garde de chemin, écriture sous contrôle de base, éditeur, associations de
plugin), J4d (barre d'état), J10a (`confirm::human_gesture`). La colonne « Dépend de » du §7 dit **J12f, J8e** ; J12i
est requis en plus pour la permission `net:<hôte>` (`net::fetch`, R11) et `jsonschema` (réglages), et il est fusionné
avant J12h par l'ordre de R55.

**État amont à la date du plan (2026-12-28)** : `main` est à `788e0d1` + la spec J12 ; **J0 à J5 sont fusionnés** ;
**J6a est poussé sur `origin/j6a` sans être fusionné** ; **J6b à J11 ne sont pas fusionnés** (seuls leurs plans du
2026-12-24 existent) ; **aucun plan J12 n'est fusionné** ; le plan J12a est en cours d'écriture (`daemon::spawn::
isolated`, `IsolatedSpec`, `StdioMode`, `base_env` y sont posés) ; J12f et J12i sont écrits ; J12b à J12e ne le sont
pas (noms de la spec). **La tâche 1 relève les noms réels** (Step 0) et corrige ce plan avant tout le reste.

**Portées (réconciliation du 2026-12-28, spec §11.1).** Chaque tâche de ce plan qui ajoute une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J12H`) : lecture → `Read`, carte ou geste
humain → `HumanGesture`, reste → `LocalOnly` (J12m ouvre ensuite `Control` et `ControlHuman`) ; test : la ligne de
`scope_rule_exhaustive` (J11a2). Pas d'option `(nyris.scope)`.

**Goal :** un plugin au profil `process` tourne dans un worker que le démon lance par `daemon::spawn::isolated` (aucune
variable `NYRIS_*`, aucun descripteur hérité), parle JSON-RPC sur stdio, n'agit sur Nyris que par une API d'hôte fermée
et revue à l'installation (« Ce plugin s'exécute avec vos droits, sans bac à sable. »), et contribue événements,
crochets, commandes, barre d'état, réglages, panneaux, éditeurs personnalisés et grammaires ; un processus lancé par un
worker n'est jamais humain (R38) ; les outils de développement sont complets (spec §7, « Livré par plan », J12h).

**Architecture :**
- **Protocole** : `proto/nyris/v1/worker.proto` (neuf, section `// J12h (plugin.process.v1)`), importé par
  `daemon.proto` ; `Request` 343 `plugin_worker`, `Response` 166 `plugin_reply`, `Event` 58 `plugin_event`. Capacité
  `plugin.process.v1` (`CAP_PLUGIN_PROCESS`). Aucun champ ajouté à `Plugin` de J8e : les contributions de J12h passent
  par `PluginContribution { kind, id, title, detail }` (J8e), sortes neuves.
- **Runtime** (pur) : `crates/nyris-runtime/src/plugin_manifest.rs` (J8e) gagne `Execution::Process` et les
  contributions de J12h ; `crates/nyris-runtime/src/plugin_api.rs` (neuf : liste fermée des méthodes d'hôte,
  événements, crochets, permissions ; partagée par le démon, la CLI et le générateur de types).
- **Démon** (`crates/nyris-daemon/src/`) : module neuf `plugins/worker/` : `mod.rs` (`Workers`), `rpc.rs` (JSON-RPC
  ligne à ligne), `logs.rs`, `api.rs` (API d'hôte), `events.rs`, `hooks.rs`, `panels.rs`, `settings.rs` ; touchés :
  `peer.rs` (J8a : genre `Plugin`, R38), `server.rs` (refus des pairs `Plugin`, bras 343, événement 58),
  `plugins/{install.rs,plan.rs,update.rs,dev.rs}` (J8e), le point d'enregistrement de `files/write.rs` (J9a, crochet
  `file.save`), la création d'espace (`projects/`, crochet `workspace.create`), `lib.rs`. Binaire de test
  `nyris-fake-plugin` (`[[bin]]` du paquet `nyris-daemon`, `test = false`, comme `nyris-fake-chrome` de J12a).
- **App** (`crates/nyris-app/src/plugins/`, J8e) : `process.rs` (état des workers, « En panne », « Redémarrer »),
  `status.rs` (éléments de barre d'état), `settings.rs` (page de réglages d'un plugin), `panels.rs` (feuille `plugin` et
  panneau de la barre de droite), `editors.rs` (éditeurs personnalisés), `syntaxes.rs` (grammaires par `syntect`) ;
  touchés : `plugins/{mod.rs,page.rs,dialog.rs}` (J8e), `status_bar.rs` (J4d), `settings_window/`, `view_slot.rs`,
  `open_file.rs` (J9a), `right_bar.rs`, le module de coloration de l'éditeur de J9b, `commands.rs`.
- **CLI** : `crates/nyris-cli/src/plugin.rs` (J8e) gagne `types`, `test`, `shot`, `dev watch|emit|hook|request`,
  `logs`, `restart` ; ressources `crates/nyris-cli/assets/{plugin-api.d.ts,plugin-api.schema.json}` ; guide
  `nyris-plugin` (J8e) gagne `process.md`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6 / protox, rusqlite 0.44, `serde_json` 1, `notify` 9.0.0 (déjà
dans le démon et l'app : `dev watch`), `jsonschema` (posé par J12i dans le démon, `default-features = false`), gpui
`=0.3.0`, gpui-kit `1.0.0`. **Crate neuf, nommé par la spec §3** : `syntect` (MIT) dans `nyris-app`,
`default-features = false`, features `parsing`, `regex-fancy`, `yaml-load`, `plist-load` (**pas d'oniguruma**) ;
version arrêtée au Step 0 de la tâche 9 (dernière publiée, épinglée par `=`), licences de l'arbre contrôlées par `nice
-n 10 cargo tree -p nyris-app -e normal --prefix none --format '{p} {l}' | sort -u` (MIT, Apache-2.0, BSD, ISC, Zlib,
Unicode, ou une alternative `OR` qui en contient une ; aucune GPL ; aucune LGPL ; `onig` et `onig_sys` absents).
« **gpui-component n'en a pas**, il n'a que tree-sitter » (§3).

**Spec :** `docs/superpowers/specs/2026-12-28-j12-navigateur-emulateur-computer-use-design.md`. Sections utilisées : §1 ;
§2 objectif 8, anti-objectif « un plugin qui exécute du code dans l'app ou le démon » ; §3 (`syntect`, « Les workers
de plugin sont des processus à part », secrets, Atelier) ; §4 « Plugins qui s'exécutent » (R12) ; §5.2 « Processus »
(`daemon::spawn::isolated` réutilisée par les workers) ; **§5.15 en entier** (R38, R39) ; §5.12 (panneaux dans la vue
d'aperçu, canal unique, « un panneau de plugin ne fait confiance qu'à son canal » sous Windows, outils de
développement « sauf `nyris plugin dev` ») ; §5.16 (`net:<hôte>` par `net::fetch`) ; §5.24 (« CLI lancée depuis un
worker de plugin », « plugin `process` : installer, mettre à jour ») ; §5.25 (`nyris plugin types|test|shot|dev
…|logs|restart`, codes `plugin_caller_refused`, `plugin_hook_refused`, skill `nyris-plugin`) ; §5.26
(`plugin_worker_state`, `plugin_settings`) ; §5.27 (`worker.proto`) ; §5.28 (Atelier) ; §6 (`plugin_worker_cli_not_human`)
; §7 ; §8 ; §5.23 l. 732 (règle de `provider-exec`). Rulings : R12, R38, R39, R40, R55 (cités, jamais rouverts).
Plans amont cités : `2026-12-24-j8a-socle-cli.md` (`peer.rs` : `classify`, `effective_kind`, `PeerIdentity`,
`identify` ; `ConnHandle { kind, peer }` ; CLI `consent::human`, `output.rs`), `2026-12-24-j8e-plugins.md`
(`Manifest`, `Execution`, `ManifestError`, `parse`, `check_tree`, `Plugin`, `PluginContribution`, plan, `--approve`,
`PluginDev`, `auto_update`, page Plugins, guide `nyris-plugin`), `2026-12-24-j8c-skills-rail.md` (skills livrées),
`2026-12-24-j9a-socle-fichiers.md` (garde, `FileWrite` à contrôle de base, `open_file`),
`2026-12-24-j9b-editeur.md` (coloration, `languages.rs`, associations), `2026-12-24-j9d-markdown-csv-plugins.md`
(associations de plugin, J9d T7), `2026-12-24-j4d-navigation-statut.md` (`status_bar.rs`),
`2026-12-24-j10a-socle-orchestration.md` (`Caller`, `confirm::human_gesture`), `2026-12-28-j12a-moteur-profils.md`
(`spawn::isolated`), `2026-12-28-j12f-apercu-visionneuses.md` (vue d'aperçu, `PreviewRoot.plugin_key`, canal, moteur
« Aperçu »), `2026-12-28-j12i-pile-reseau.md` (`net::fetch`, `Usage::Plugin`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone en lecture à
`/tmp/claude-0/-home-user-nyris/a3ca6a01-e9ac-5074-9852-d2480c117466/scratchpad/orca` (au moment de la rédaction) :
- `docs/reference/plugin-isolated-frames.md` (cadres de plugin sans réseau, une origine par plugin, refus des
  permissions, téléchargements et fenêtres) ;
- `docs/reference/plugin-host-api.md` (forme des méthodes, événements et crochets ; crochet de 2 s qui passe sur délai,
  plantage ou erreur ; codes d'erreur des appels) ;
- `docs/reference/plugin-syntax.md` (grammaire de 1 Mio au plus, 16 grammaires par plugin, noms de portée uniques) ;
- `src/cli/plugins/{plugin-dev-request.ts,plugin-dev-emit.ts,dev-watch/*,authoring/plugin-test-runner.ts,
  authoring/plugin-type-files.ts}` (noms et formes des sous-commandes de développement, délai de 30 s d'une requête de
  développement).
Formes et valeurs seulement, aucun code recopié ; le format TSX déclaratif d'Orca n'est pas lu (R12). Chaque fichier
qui reprend une forme le dit en tête ; notices en tâche 12. Aucun code GPL lu.

**Écarts du plan avec la spec** (justifiés ; à reprendre par le coordinateur dans la spec s'il les accepte) :
1. **§5.15 contre §3 sur `syntect`** : le §5.15 dit « par le moteur `syntect` de gpui-component », le §3 amendé dit
   « gpui-component n'en a pas ». Ce plan suit le §3 : `syntect` en dépendance directe de l'app (tâche 9).
2. **Grammaires `.tmLanguage`** : la feature `plist-load` de `syntect` lit les thèmes `.tmTheme` ; le chargement d'une
   grammaire TextMate (plist ou JSON) est relevé au Step 0 de la tâche 9 sur la version arrêtée. Si `syntect` ne charge
   que `.sublime-syntax`, la tâche convertit une grammaire TextMate en définition `syntect` (règles `match`,
   `begin`/`end`, `captures`, `repository`, `include` ; une règle `while` → grammaire refusée avec son message) ; la
   limite est écrite dans le guide.
3. **Variantes propres à `worker.proto`** (aucun numéro partagé) : `PluginWorker.op` gagne `settings`, `status`,
   `shot` à côté des six de la spec (`call`, `emit`, `hook`, `request`, `restart`, `logs`) ; `PluginEvent.kind` gagne
   `ui_open` et `notify` à côté des trois de la spec (`status_item`, `panel_message`, `worker_state`).
4. **Contributions de J12h sans champ neuf** : `Plugin` (J8e) n'est pas un des quatre messages partagés que J12 touche
   (§3) ; panneaux, éditeurs, grammaires, éléments de barre d'état, commandes de worker et réglages passent par
   `PluginContribution` (sortes neuves, `detail` en JSON).
5. **Valeurs du plan** que la spec ne fixe pas : `main` est un exécutable du dossier du plugin (Unix : bit exécutable,
   ligne `#!` permise, interpréteur cherché dans le `PATH` de l'environnement de connexion de J2 ; Windows : `.exe`
   seulement, jamais `.cmd`, `.bat` ni `.ps1`, aucun shell) ; délai d'un appel au worker 30 s (Orca) ; 256 événements
   en file par worker ; 16 grammaires et 1 Mio par grammaire (Orca) ; une ligne de texte colorée par une grammaire de
   plugin en 50 ms au plus (au-delà : ligne laissée en texte brut).
6. **Fuite par double `fork`** : R38 classe par l'ascendance du pair ; un descendant qui quitte la session par `setsid`
   puis double `fork` n'a plus le worker pour ancêtre. Le démon compare aussi l'identifiant de session du pair à celui
   du worker (lancé avec `new_session`) ; au-delà, limite écrite : un tel processus n'est ni un terminal hébergé, ni
   l'app, et le test humain de J8 le refuse déjà (pas de tty de confiance) ; il reste `Cli`, jamais `Desktop`.

## Numéros de J12h (table du §7, ligne de J12h recopiée telle quelle)

| Plan | Sujet | Tâches | Dépend de | Capacité |
|---|---|---|---|---|
| J12h | Plugins qui s'exécutent | 12 | J12f, J8e | `plugin.process.v1` |

| Ressource | J12h |
|---|---|
| `Request` | 343 |
| `Response` | 166 |
| `Event` | 58 |
| `AppCommand` | — |
| `ProjectSettings` / `Set` | — |
| `Status` | — |
| `Error` | — |
| Migration | — |

Noms : `Request` 343 `plugin_worker` ; `Response` 166 `plugin_reply` ; `Event` 58 `plugin_event`. `worker.proto`
(J12h) : « `PluginWorker { plugin_key, oneof op { call, emit, hook, request, restart, logs } }` → `PluginReply`,
`PluginEvent { oneof kind { status_item, panel_message, worker_state } }` ».

**Variantes imbriquées** : aucune plage de la table n'est à J12h. Tables lues (créées par `0017_browser.sql` de J12a,
aucune migration ici) : `plugin_worker_state`, `plugin_settings`.

Réserve du jalon, prise seulement par un amendement de la table : `Request` 339 et 355–359, `AppCommand` 37,
`ProjectSettings` 45–52, `ProjectSettingsSet` 34–41, `Status` 34–41, `Error` 27–35.

**Règles de la table** (spec §7) : une case vide n'ajoute rien ; un plan qui manque de place s'arrête et le signale,
sans déborder ; si un plan amont a pris un numéro à sa fusion, la tâche 1 du plan qui le découvre renumérote dans son
bloc et met à jour cette table avant tout le reste, dans la spec et dans son plan. S'y ajoutent (R1, §5.27) : section
commentée `// J12h (plugin.process.v1)` ; imports de `daemon.proto` par ordre alphabétique ; variantes d'un message
créé par un plan au plan seul ; règle de `link::scope::rule` (J11a2, bloc `// J12x` de `scope.rs`) : `plugin_worker` → `LocalOnly`.

**Codes d'erreur de J12h** (§5.25, sortie 1) : `plugin_caller_refused` (« Un plugin passe par son API d'hôte »),
`plugin_hook_refused` (« <plugin> : <message> »). Réutilisés : `plugin_invalid`, `plugin_profile_unsupported`
(J8e), `confirmation_required` (3, J8a), `invalid_argument`, `not_found`, `too_large`, `outside_workspace`,
`changed_on_disk` (J9a), `net_*` (J12i), `capability_missing`.

## Lignes de docs/features.md

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 173 barre d'onglets (sortes, dont onglets de plugin) | tâche 7 (feuille `plugin`) ; navigateur : J12b | T12 complète la note « onglets de plugin (J12h) » ; `[x]` si plus aucune sorte ne manque, sinon reste `[~]` en nommant la sorte manquante |
| 434 contributions de plugin | tâches 5–9 (panneaux HTML au lieu de TSX, R12) ; thèmes, polices, commandes, raccourcis : J8e | T12 `[x]` « + panneaux HTML (R12), commandes de worker, événements, crochets, barre d'état, réglages, éditeurs, grammaires (J12h) » ; une contribution que la note de J8e laisse sans jalon (paquets de langue, recettes de VM) la garde `[~]` en la nommant |
| 435 cadres isolés et API d'hôte | tâches 4, 7 | T12 `[x]` « vue d'aperçu sans réseau, canal unique, API d'hôte fermée par permissions, sans bac à sable (R39, J12h) » |
| 437 outils de développement de plugin | tâche 10 ; `create`, `validate`, `inspect`, `check` : J8e | T12 `[x]` « `types`, `test`, `shot`, `dev watch|emit|hook|request` (J12h) ; le reste : J8e » |
| 459 `plugin …` (commandes) | tâche 10 ; le reste : J8e | T12 `[x]` « + `logs`, `restart`, `types`, `test`, `shot`, `dev …` (J12h) » |
| 517 éditeurs personnalisés et grammaires de plugin | tâches 8, 9 | T12 `[x]` « éditeurs par panneau sous contrôle de base de J9, grammaires TextMate et Sublime par `syntect` (J12h) » |

J12h n'écrit **aucune ligne de report** (§8 n'en nomme aucune pour J12h). Bac à sable du système (R39) : non promis par
J12, aucune ligne.

## Carte du parallélisme

Ordre : **1 → 2 → (voie D : 3 → 4 → 5 → 6 ∥ voie U : 9) → (voie D : 10 ∥ voie U : 7 → 8 → 11) → 12.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2 | `proto/nyris/v1/{worker.proto,daemon.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/{client.rs,plugin_manifest.rs,plugin_api.rs,lib.rs}`, `crates/nyris-daemon/{Cargo.toml,src/plugins/worker/{mod.rs,rpc.rs,logs.rs},src/server.rs,src/lib.rs,tests/plugin_worker.rs,tests/support/fake_plugin.rs}`, `crates/nyris-cli/src/output.rs` |
| 2 | **D** (démon) | 3, 4, 5, 6 | `crates/nyris-daemon/src/{peer.rs,server.rs,plugins/worker/{api.rs,events.rs,hooks.rs,settings.rs},plugins/{install.rs,plan.rs,update.rs},files/write.rs,projects/<création>}`, `crates/nyris-app/src/{plugins/{dialog.rs,status.rs,settings.rs},status_bar.rs,settings_window/*,commands.rs}`, `crates/nyris-cli/src/plugin.rs` |
| 2 | **U** (app, grammaires) | 9 | `crates/nyris-app/{Cargo.toml,src/plugins/syntaxes.rs,<coloration de J9b>}`, `crates/nyris-daemon/src/plugins/install.rs` (contrôle des grammaires, une fonction) |
| 3 | **D** | 10 | `crates/nyris-cli/{src/plugin.rs,assets/*,tests/plugin_dev.rs}`, `crates/nyris-daemon/src/{plugins/dev.rs,server.rs}` |
| 3 | **U** | 7, 8, 11 | `crates/nyris-app/src/{plugins/{panels.rs,editors.rs,process.rs,page.rs},view_slot.rs,open_file.rs,right_bar.rs}`, `crates/nyris-daemon/src/plugins/worker/panels.rs`, guide `nyris-plugin` |
| 4 | seule | 12 | `crates/nyris-daemon/tests/plugin_worker.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- **Deux agents lourds au plus** (D et U). `crates/nyris-daemon/src/plugins/install.rs` est touché par D (tâche 4 :
  revue) et U (tâche 9 : contrôle des grammaires) : U n'y ajoute qu'une fonction appelée par la revue, après la fusion de
  4. `server.rs` : D seule. En série, l'ordre 1 à 12 vaut tel quel.
- **Plan parallèle J12g** : fichiers communs, le second fusionné garde les lignes des deux (règle de J6, §7) :
  `proto/nyris/v1/daemon.proto` (bras 342 et 343, événement 58, imports `preview.proto` et `worker.proto`),
  `crates/nyris-protocol/{src/lib.rs,build.rs}`, `crates/nyris-runtime/src/{client.rs,lib.rs}`,
  `crates/nyris-daemon/src/{server.rs,lib.rs}`, `crates/nyris-cli/src/{main.rs,output.rs}`, le registre des skills
  livrées de J8c, `THIRD_PARTY_NOTICES.md`, `docs/features.md`. J12h n'écrit pas dans `crates/nyris-app/src/preview/`
  (hôtes et canal : J12f) ni dans `chat/`.

**Fichiers que J12h crée :**
- protocole : `proto/nyris/v1/worker.proto` ;
- runtime : `crates/nyris-runtime/src/plugin_api.rs`, fixtures `crates/nyris-runtime/tests/fixtures/plugins/process-*/` ;
- démon : `crates/nyris-daemon/src/plugins/worker/{mod.rs,rpc.rs,logs.rs,api.rs,events.rs,hooks.rs,panels.rs,
  settings.rs}`, `crates/nyris-daemon/tests/{plugin_worker.rs,support/fake_plugin.rs}` (binaire `nyris-fake-plugin`) ;
- app : `crates/nyris-app/src/plugins/{process.rs,status.rs,settings.rs,panels.rs,editors.rs,syntaxes.rs}`, fixtures
  `crates/nyris-app/tests/fixtures/syntaxes/` ;
- CLI : `crates/nyris-cli/assets/{plugin-api.d.ts,plugin-api.schema.json}`, `crates/nyris-cli/tests/plugin_dev.rs` ;
- guide : `process.md` du guide `nyris-plugin` (emplacement de J8e).

## Global Constraints

Repris de la spec, mot pour mot entre guillemets pour ce qui touche J12h ; les contraintes de J12a valent toutes.

**Protocole** : numéros de la table ci-dessus ; « **Protocole additif**, derrière une capacité » ; sans
`plugin.process.v1`, le démon refuse un manifeste `process` comme J8e (`plugin_profile_unsupported`), l'app ne montre
ni panneau ni élément de barre de plugin, la CLI refuse les sous-commandes de J12h avec la phrase de J8a. `mutates()`
vrai pour `PluginWorker` en `call`, `emit`, `hook`, `request`, `restart`, `settings` (écriture). Messages du démon en
anglais ; textes d'interface et de CLI en français.

**Plugins `process` (§5.15)**
- « **Profil `process`** du manifeste de J8 (`execution: "process"`, `main` relatif). Installation, plan, empreinte,
  `--approve`, revue des permissions : ceux de J8 §5.12 ; **une mise à jour d'un plugin `process` n'est jamais
  automatique**. »
- « **Worker** (`daemon::plugins::worker`) : un processus par plugin activé, lancé à la première contribution utilisée,
  JSON-RPC 2.0 sur stdio (une ligne, 1 Mio au plus), dossier = dossier du plugin, `daemon::spawn::isolated` (aucune
  variable `NYRIS_*`, aucun descripteur hérité), arrêté après 5 min sans appel ; trois plantages en 60 s : désactivé,
  pastille « En panne » ; stderr dans `<NYRIS_HOME>/plugins/<clé>/logs/` (1 Mio tournant). »
- « **API d'hôte**, liste fermée, chaque méthode derrière une permission revue à l'installation : `state:read`,
  `files:read`, `files:write` (garde de J9), `notify`, `ui:open`, réglages du plugin, `net:<hôte>` (§5.16). Ni
  terminal, ni agent, ni commande du système, ni coffre. »
- R38 : « un pair du socket dont un ancêtre est un worker de plugin prend le genre `PeerKind::Plugin` (variante interne
  de `ConnHandle.kind` de J8a, sans valeur de `ClientKind`), jamais humain ; sa CLI est refusée hors de l'API d'hôte
  (`plugin_caller_refused`) ».
- R39 : « aucun bac à sable du système en J12 ; la revue d'installation le dit : « Ce plugin s'exécute avec vos droits,
  sans bac à sable. » ».
- « **Contributions** : `events` (liste fermée : espace créé, agent changé d'état, onglet ouvert, fichier enregistré,
  filtrés par permission) ; `hooks` avant ou après une liste fermée d'actions (enregistrement d'un fichier, création
  d'un espace) ; un crochet « avant » peut refuser avec un message (`plugin_hook_refused`), sans réponse en 2 s l'action
  passe ; `commands` exécutables (palette) ; `statusBarItems` ; `settings` (schéma JSON, table `plugin_settings`) ;
  `panels` (HTML dans une vue d'aperçu, canal vers le worker) ; `customEditors` (un panneau qui édite un type de
  fichier par `files:read|write`, sous le contrôle de base de J9) ; `syntaxes` neuves (`.sublime-syntax`,
  `.tmLanguage` […], jamais de grammaire tree-sitter compilée). »
- « **Outils de développement** (l. 437, 459) : `nyris plugin types|test|shot|dev watch|dev emit|dev hook|dev
  request|logs|restart`. »
- Vue d'aperçu (§5.12) : « outils de développement fermés sauf `nyris plugin dev` » ; « un seul canal vers Nyris et
  seulement pour les MCP Apps et les panneaux (messages JSON contre une liste fermée) » ; sous Windows « une seule
  origine pour toutes les vues, dit franchement : un panneau de plugin ne fait confiance qu'à son canal ».
- « Pas de JavaScript dans l'app ni dans le démon » ; « un plugin qui exécute du code dans l'app ou le démon » est un
  anti-objectif : le démon ne charge **aucun** code de plugin ; une grammaire est une donnée.

**Consentement** (§5.24) : « CLI lancée depuis un worker de plugin | genre `plugin`, refusée hors API d'hôte (R38) » ;
« plugin `process` : installer, mettre à jour | plan et `--approve` de J8 ; jamais automatique ». Un texte venu d'un
plugin (message de refus d'un crochet, titre d'un élément de barre, notification) est nettoyé (contrôles et caractères
de format Unicode retirés) et borné avant d'être montré ; il n'est jamais rendu à un agent sans l'encadré « Contenu non
fiable ».

**Secrets** : aucun paramètre d'appel, contenu de fichier, réglage de plugin, message de panneau ni sortie du worker
dans un journal (`tracing`) du démon : clé du plugin, méthode, taille, durée, code ; le journal du worker
(`<NYRIS_HOME>/plugins/<clé>/logs/`) est le stderr du plugin, tel quel, 0600 ; tests sur valeurs `factice-…`.

**Atelier** (R40) : graphite `#0e0f11`, barre latérale `#121316` ; l'ambre `#e0a458` réservé au focus, au non-lu, à un
setup en cours et à la ligne de dépôt (la pastille « En panne » est rouge du thème, jamais ambre ; un élément de barre de
plugin n'a pas de couleur à lui) ; icônes Lucide nommées ; rangées de 22 px avant zoom, **toute taille par
`zoom::scaled`** ; textes en français.

**Dépendances et licences** : `syntect` seul crate neuf (§3) ; « aucune bibliothèque LGPL » ; formes d'Orca créditées
dans `THIRD_PARTY_NOTICES.md`.

**Machine et tests** (de J12a) : au plus deux agents lourds ; `uptime` avant une construction lourde ; `nice -n 10
cargo … -j 3`, `--test-threads=3` ; avant tout test du démon `nice -n 10 cargo build -j 3 -p nyris-daemon -p
nyris-pty-host -p nyris-cli` (construit aussi `nyris-fake-plugin`) ; `NYRIS_REQUIRE_DAEMON_TESTS=1`, `HOME` et
`NYRIS_HOME` temporaires ; **pas de `sleep` fixe** (`until` à échéance, horloge simulée pour 2 s, 5 min, 60 s) ;
**aucune commande réseau** (`net.fetch` testé contre le faux `curl` de J10e/J12i) ; tests du moteur « Aperçu » réel
derrière `live-engines`, `--test-threads=1` ; aucun processus laissé derrière soi (`Drop` d'`IsolatedChild`) ; aucun
implémenteur ne lance `nyris-app`. **Portes** : build, `cargo test` des crates de la tâche, `cargo clippy --workspace
--all-targets -- -D warnings`, `cargo fmt --all --check`, **porte Windows du démon** (faux compilateur C, commande de
J9a et J12a ; `spawn::isolated` sous Windows : stdio seuls hérités). Commits par fichiers nommés, message en français,
lignes d'attribution du dispatch ; jamais `git add -A`. Aucun code GPL lu.

## Review Focus

1. **Le worker devient humain ou atteint le démon** : le faux worker lance `nyris tab list`, un petit-enfant le lance,
   un enfant passé par `setsid`, un enfant qui ouvre le socket lui-même en déclarant `ClientKind::Desktop` : genre
   `Plugin`, toute requête refusée en `plugin_caller_refused`, test humain faux, jamais `Desktop`. → tâche 3
   (`plugin_worker_cli_not_human`, `classify_plugin_ancestor`, `plugin_session_matched`).
2. **Un jeton, une variable ou un descripteur qui fuit** : `NYRIS_TOKEN`, `NYRIS_AGENT_TOKEN`, `NYRIS_HOME`,
   `NYRIS_CLI` dans l'environnement du démon ; socket du démon ouvert ; tube d'un moteur Chrome : rien de tout cela
   dans le worker (environnement et descripteurs relevés par le faux worker). → tâche 2 (`plugin_worker_env`).
3. **Une permission contournée** : `files.write` hors de l'espace ou à travers un lien qui sort, `files.write` sans
   base, `net.fetch` vers un hôte non déclaré ou une redirection vers un autre hôte, événement `file.saved` sans
   `files:read`, panneau qui appelle une méthode non accordée, méthode inventée : refus avec le code JSON-RPC de la
   méthode, rien d'écrit, aucun appel réseau. → tâche 4 (`api_permission_matrix`, `files_write_outside_refused`,
   `net_fetch_undeclared_host_refused`), tâche 5 (`events_filtered_by_permission`), tâche 7 (`panel_same_permissions`).
4. **Un crochet qui gèle ou qui ment** : crochet muet, réponse à 2,1 s, worker qui plante pendant le crochet, refus avec
   un message de 10 Mio, des séquences ANSI et `U+202E` : l'action passe à 2 s, le refus montre un message nettoyé et
   borné, journal du démon sans le message. → tâche 5 (`plugin_hook_refuses`, `hook_message_sanitized`).
5. **Une mise à jour silencieuse du code** : catalogue qui publie une version neuve d'un plugin `process` avec
   `auto_update` vrai : plan proposé, pastille « Mise à jour disponible », rien appliqué sans `--approve`. → tâche 4
   (`process_never_auto_updates`).
6. **Un plugin hostile par ses fichiers** : `main` lien symbolique vers `/bin/sh` hors du dossier, `main` en `.cmd` sous
   Windows, grammaire de 10 Mio, grammaire à retour arrière catastrophique, grammaire tree-sitter compilée (`.wasm`,
   `.so`) déclarée en syntaxe : installation refusée ou ligne laissée en texte brut dans le budget, éditeur jamais
   bloqué. → tâche 1 (`main_must_stay_inside`), tâche 9 (`grammar_size_refused`, `backtracking_bounded`,
   `binary_grammar_refused`).

---

### Task 1 : contrat `plugin.process.v1`, profil `process` du manifeste, liste fermée de l'API (seule)

**Files :** Create `proto/nyris/v1/worker.proto`, `crates/nyris-runtime/src/plugin_api.rs`, fixtures
`crates/nyris-runtime/tests/fixtures/plugins/process-{ok,main-out,cmd-windows,net-star,data-panels}/` ; Modify
`proto/nyris/v1/daemon.proto`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/{client.rs,
plugin_manifest.rs,lib.rs}`, `crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/output.rs` ; Test :
`#[cfg(test)]` des mêmes.

**Interfaces :**
- Consumes : `Manifest`, `Execution`, `ManifestError`, `parse`, `check_tree` (J8e) ; `Caller` (J10a) ; `require` du
  client ; `exit_for` (J8a).
- Produces :
  - `worker.proto` (`package nyris.v1; import "nyris/v1/orchestration.proto";` ; section `// J12h
    (plugin.process.v1)`) :
    - `enum WorkerState { WORKER_STATE_UNSPECIFIED = 0; WORKER_STOPPED = 1; WORKER_STARTING = 2; WORKER_RUNNING = 3;
      WORKER_CRASHED = 4; WORKER_DISABLED = 5; }` ;
    - `PluginCall { string method = 1; string params_json = 2; string workspace_id = 3; string panel_id = 4; }`
      (méthodes de l'hôte vers le worker, liste fermée `plugin_api::CALLS` : `command.run`, `panel.message`,
      `editor.open`, `settings.changed`) ;
    - `PluginEmit { string event = 1; string payload_json = 2; }` ; `PluginHookFire { string hook = 1; string
      payload_json = 2; }` ; `PluginDevRequest { string name = 1; string input_json = 2; string panel_id = 3; uint32
      timeout_ms = 4; }` ; `PluginLogsGet { uint32 tail = 1; }` ; `PluginSettingsOp { oneof op { bool get = 1; string
      set_json = 2; } }` ; `PluginShot { string panel_id = 1; uint32 width = 2; uint32 height = 3; bool dark = 4; }` ;
    - `PluginWorker { Caller caller = 1; string plugin_key = 2; oneof op { PluginCall call = 3; PluginEmit emit = 4;
      PluginHookFire hook = 5; PluginDevRequest request = 6; bool restart = 7; PluginLogsGet logs = 8;
      PluginSettingsOp settings = 9; bool status = 10; PluginShot shot = 11; } }` (`plugin_key` vide avec `status` :
      tous les plugins) ;
    - `PluginHookDecision { bool deny = 1; string reason = 2; string payload_json = 3; repeated string annotations = 4;
      }` ; `PluginLogLines { repeated string lines = 1; }` ; `PluginSettingsState { string schema_json = 1; string
      values_json = 2; }` ; `PluginStatusItem { string id = 1; string text = 2; string icon = 3; string tooltip = 4;
      string command = 5; }` ; `PluginStatusItems { string plugin_key = 1; repeated PluginStatusItem items = 2; }` ;
      `PluginWorkerState { string plugin_key = 1; WorkerState state = 2; string error = 3; uint32 crashes = 4; }` ;
      `PluginStatus { repeated PluginWorkerState workers = 1; repeated PluginStatusItems items = 2; }` ;
    - `PluginReply { oneof reply { string result_json = 1; PluginHookDecision hook = 2; PluginLogLines logs = 3;
      PluginSettingsState settings = 4; PluginStatus status = 5; uint64 shot_stream_id = 6; bool done = 7; } }` ;
    - `PluginPanelPost { string plugin_key = 1; string panel_id = 2; string json = 3; }` ; `PluginUiOpen { string
      plugin_key = 1; string panel_id = 2; string workspace_id = 3; }` ; `PluginNotify { string plugin_key = 1; string
      title = 2; string body = 3; }` ;
    - `PluginEvent { oneof kind { PluginStatusItems status_item = 1; PluginPanelPost panel_message = 2;
      PluginWorkerState worker_state = 3; PluginUiOpen ui_open = 4; PluginNotify notify = 5; } }`.
  - `daemon.proto` : `import "nyris/v1/worker.proto";` ; `Request` 343 `PluginWorker plugin_worker` ; `Response` 166
    `PluginReply plugin_reply` ; `Event` 58 `PluginEvent plugin_event`.
  - `nyris-protocol` : `pub const CAP_PLUGIN_PROCESS: &str = "plugin.process.v1";` ; `build.rs` compile
    `worker.proto` ; `skip_debug` de `.nyris.v1.PluginWorker`, `.nyris.v1.PluginReply`, `.nyris.v1.PluginEvent`
    (spec §3 : `PluginWorker` nommé) avec `Debug` écrit à la main (clé, variante, tailles ; jamais les JSON).
  - `plugin_api.rs` (pur ; en-tête : Orca `plugin-host-api.md`) : `pub enum Perm { StateRead, FilesRead, FilesWrite,
    Notify, UiOpen, Net(String), Always }` ; `pub const METHODS: &[(&str, PermKind)]` — `state.workspaces`,
    `state.tabs`, `state.agents` → `StateRead` ; `files.read`, `files.list` → `FilesRead` ; `files.write` →
    `FilesWrite` ; `notify.show` → `Notify` ; `ui.open` → `UiOpen` ; `net.fetch` → `Net` (hôte de l'URL) ;
    `settings.get`, `settings.set`, `status.set`, `panel.post` → `Always` ; `pub const EVENTS: &[(&str, PermKind)] =
    &[("workspace.created", StateRead), ("agent.stateChanged", StateRead), ("tab.opened", StateRead), ("file.saved",
    FilesRead)];` ; `pub const HOOKS: &[&str] = &["file.save.before", "file.save.after", "workspace.create.before",
    "workspace.create.after"];` ; `pub const CALLS: &[&str] = &["command.run", "panel.message", "editor.open",
    "settings.changed"];` ; `pub fn required(method: &str, params: &serde_json::Value) -> Option<Perm>` (méthode
    inconnue → `None`) ; `pub fn valid_permission(p: &str) -> bool` (`state:read`, `files:read`, `files:write`,
    `notify`, `ui:open`, `net:<hôte>` où `<hôte>` est un nom DNS valide en minuscules, sans joker ni port, ou un
    littéral refusé).
  - `plugin_manifest.rs` (J8e) : `Execution::Process` ; `Manifest` gagne `main: Option<String>`, `events:
    Vec<String>`, `hooks: Vec<String>`, `worker_commands: Vec<WorkerCommandDef { id, title }>`, `status_bar_items:
    Vec<StatusDef { id, text, icon, tooltip, command }>`, `settings_schema: Option<serde_json::Value>`, `panels:
    Vec<PanelDef { id, title, entry, location }>` (`location` : `right` ou `tab`), `custom_editors: Vec<EditorDef { id,
    title, entry, extensions }>`, `syntaxes: Vec<SyntaxDef { id, title, scope, path, extensions, filenames }>` ;
    règles : `process` exige `main` (relatif, composants normaux, fichier présent **dans** le dossier sans suivre de
    lien, exécutable sous Unix, `.exe` sous Windows) ; `events` ⊂ `EVENTS`, `hooks` ⊂ `HOOKS` ; `events`, `hooks`,
    `worker_commands`, `status_bar_items`, `settings`, `panels`, `custom_editors` exigent `process` ; `syntaxes`
    permises en `data` (`.sublime-syntax`, `.tmLanguage`, `.tmLanguage.json`, 16 au plus, portées uniques) ; permission
    hors `valid_permission` → `Invalid` ; `ProfileUnsupported("Plugins exécutables : J12")` retiré quand la capacité
    est présente ; `contributions()` rend les `PluginContribution` de J12h (sortes `workerCommand`, `statusBarItem`,
    `event`, `hook`, `settings`, `panel`, `customEditor`, `syntax`, `detail` en JSON de la définition).
  - `client.rs` : `plugin_worker(&self, req: v1::PluginWorker) -> Result<v1::PluginReply, ClientError>`
    (`require(CAP_PLUGIN_PROCESS)`).
  - `server.rs` : `CAPABILITIES` gagne `CAP_PLUGIN_PROCESS` ; bras 343 → `unsupported` jusqu'à sa tâche ; `forwards` :
    `PluginEvent` aux clients `Desktop`.
  - `output.rs` (CLI) : `exit_for` rend 1 pour `plugin_caller_refused` et `plugin_hook_refused`.
- [ ] **Step 0 : relevé des noms réels** (aucun code) : `grep -rn` de `Manifest`, `Execution`, `ManifestError`,
  `parse`, `check_tree`, `Plugin`, `PluginContribution`, `PluginDev`, mode `dev`, `auto_update`, revue d'installation
  (J8e) ; `classify`, `effective_kind`, `PeerIdentity`, `identify`, type de `ConnHandle.kind` (J8a) ; `consent::human`
  (CLI, J8a) ; garde et écriture à contrôle de base (J9a) ; associations de plugin (J9d T7) ; coloration de l'éditeur
  (J9b) ; barre d'état (J4d) ; registre des skills livrées et guide `nyris-plugin` (J8c, J8e) ; `spawn::{isolated,
  IsolatedSpec, StdioMode, base_env}` (J12a) ; `login_env` (J2/J10e) ; `PreviewRoot.plugin_key`,
  `PreviewViewer::PLUGIN_PANEL`, `ChannelSink`, `PreviewEngine::{render, capture_png}` (J12f) ; `net::fetch`,
  `Usage::Plugin` (J12i) ; colonnes de `plugin_worker_state` et `plugin_settings` dans `0017_browser.sql` (J12a). Un nom
  changé est corrigé dans ce plan (et signalé) ; un manque arrête la tâche. `grep -nE "= (343|166|58);"
  proto/nyris/v1/daemon.proto` → libres (sinon règle de la table).
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `worker_messages_roundtrip` ; `worker_debug_hides_json` (`PluginCall { params_json:
    "{\"t\":\"factice-secret\"}" }` → `Debug` sans `factice-secret`) ; `j12h_numbers` (`Request` 343, `Response` 166,
    `Event` 58 aux noms de la table).
  - `plugin_api.rs` : `api_lists_closed` (chaque méthode a une permission ; `terminal.send`, `agent.launch`,
    `shell.exec`, `vault.get` → `None`) ; `net_permission_host_only` (`net:api.exemple.test` permis ; `net:*.x`,
    `net:x:443`, `net:127.0.0.1`, `net:` refusés).
  - `plugin_manifest.rs` : `process_manifest_ok` ; `main_must_stay_inside` (`../x`, lien symbolique vers `/bin/sh`,
    absolu → `Invalid`) ; `main_windows_exe_only` (fixture `cmd-windows` : `.cmd` → `Invalid`) ;
    `unknown_permission_refused` ; `process_keys_need_process` (fixture `data-panels` → `Invalid`) ;
    `syntaxes_allowed_in_data` ; `contributions_carry_detail` (`panel` → `detail` JSON avec `entry` et `location`).
  - `client.rs` : `plugin_process_needs_cap` ; `output.rs` : `plugin_exit_codes`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -p nyris-cli --
  --test-threads=3 worker_ j12h_ api_lists net_permission process_manifest main_must main_windows unknown_permission
  process_keys syntaxes_allowed contributions_carry plugin_process_needs plugin_exit_codes` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; `scope_rule_exhaustive` (J11a2) ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « protocole : worker.proto (J12h), profil process du manifeste, API d'hôte fermée ».

### Task 2 : hôte des workers — lancement isolé, JSON-RPC sur stdio, arrêt, plantages, journal (seule)

**Files :** Create `crates/nyris-daemon/src/plugins/worker/{mod.rs,rpc.rs,logs.rs}`,
`crates/nyris-daemon/tests/{plugin_worker.rs,support/fake_plugin.rs}` ; Modify `crates/nyris-daemon/{Cargo.toml,
src/plugins/mod.rs,src/server.rs,src/lib.rs}` ; Test : `#[cfg(test)]` de `rpc.rs`, `logs.rs`, `mod.rs`,
`tests/plugin_worker.rs`.

**Interfaces :**
- Consumes : `spawn::{isolated, IsolatedSpec, StdioMode, base_env, IsolatedChild}` (J12a T3) ; `login_env` (PATH de
  connexion) ; dossier `current` d'un plugin installé (J8e `Plugin.root`) ; tables `plugin_worker_state` (J12a) ;
  `Manifest.main` (tâche 1).
- Produces :
  - `Cargo.toml` : `[[bin]] name = "nyris-fake-plugin", path = "tests/support/fake_plugin.rs", test = false, doc =
    false, bench = false`.
  - `rpc.rs` : `pub(crate) const MAX_LINE: usize = 1 << 20; pub(crate) const CALL_TIMEOUT: Duration =
    Duration::from_secs(30);` ; `pub(crate) struct LineReader<R>` (`next() -> io::Result<Option<Line>>` ; `Line::{Json(
    Value), Oversize, Invalid}` : au-delà de 1 Mio, octets jetés jusqu'au saut de ligne, puis `Oversize`) ; `pub(crate)
    struct Rpc` : `call(&self, method: &'static str, params: Value) -> Result<Value, RpcError>` (identifiants croissants,
    délai `CALL_TIMEOUT`), `notify(&self, method: &'static str, params: Value)`, requêtes entrantes du worker → un
    `Handler` (l'API d'hôte, tâche 4 ; d'ici là : `-32601`) ; `RpcError::{Timeout, Closed, Remote { code, message },
    Oversize}` ; une ligne `Oversize` ou `Invalid` du worker → réponse `-32600` si un `id` est lisible, journal (clé,
    taille).
  - `logs.rs` : stderr du worker en `StdioMode::Log { path: <NYRIS_HOME>/plugins/<clé>/logs/worker.log, max: 1 Mio }`
    (0600, tourné en `worker.log.1`) ; `pub(crate) fn tail(dir: &Path, n: u32) -> Vec<String>` (200 lignes au plus,
    8 Kio par ligne, séquences de contrôle retirées).
  - `mod.rs` : `pub(crate) const IDLE: Duration = Duration::from_secs(300); pub(crate) const CRASH_WINDOW: Duration =
    Duration::from_secs(60); pub(crate) const MAX_CRASHES: usize = 3;` ; `pub(crate) struct Workers` (dans `State`) :
    `pub(crate) async fn get(&self, key: &str) -> Result<Arc<Worker>, v1::Error>` (plugin installé, activé, `process`,
    approuvé ; lancé à la première demande, un lancement à la fois par clé : `isolated(IsolatedSpec { program:
    <root>/<main>, args: [], cwd: <root>, env: base_env(PATH de connexion), keep: [], stdin: Pipe, stdout: Pipe,
    stderr: Log, nice: true, new_session: true })` ; `plugin_worker_state` → `running`) ; arrêt après `IDLE` sans appel
    (`stopped`) ; mort inattendue → `crashed`, compteur ; `MAX_CRASHES` dans `CRASH_WINDOW` → `disabled`, `last_error`,
    `PluginEvent.worker_state` ; `pub(crate) async fn restart(&self, key)` (remet le compteur à zéro, relance) ;
    `pub(crate) fn pids(&self) -> HashMap<u32, (u64 /* départ */, String /* clé */, i32 /* sid */)>` (pour R38, tâche
    3) ; plugin désactivé ou désinstallé → worker arrêté.
  - bras 343 : variantes `restart`, `logs`, `status` ; les autres → `unsupported` jusqu'à leur tâche.
  - `fake_plugin.rs` (binaire de test, en-tête « faux worker de test, jamais livré ») : écrit son `argv`, son
    environnement et ses descripteurs ouverts (`/dev/fd` ou `/proc/self/fd` ; poignées par `GetProcessHandleCount`
    sous Windows) dans `<cwd>/fake-plugin.log` ; répond aux appels selon `<cwd>/fake-plugin.json` (`{"answers":
    {method: result}, "silent": [method], "die_on": method, "spawn_nyris": [args], "deny_hook": "message",
    "host_calls": [{method, params}]}`) ; peut lancer `nyris` (chemin donné **dans son fichier**, jamais par
    l'environnement).
- [ ] **Step 1 : tests rouges** :
  - `rpc.rs` : `line_codec_caps_1mib` (ligne de 1 Mio + 1 → `Oversize`, la suivante lue) ; `call_times_out_30s`
    (horloge simulée) ; `ids_match_out_of_order`.
  - `logs.rs` : `log_rotates_1mib` ; `tail_strips_controls`.
  - `tests/plugin_worker.rs` (démon réel, faux worker installé par plan et `--approve` de J8e) : `plugin_worker_env`
    (journal du faux worker : aucune clé `NYRIS_*` alors que le démon en a quatre posées par le test, aucun jeton ;
    descripteurs {0, 1, 2} seulement sous Unix, aucun socket du démon) ; `worker_lazy_start` (aucun processus avant le
    premier appel) ; `worker_idle_stop_5min` (horloge simulée : `advance(299 s)` vivant, `300 s` arrêté) ;
    `three_crashes_disable` (`die_on` à chaque appel → `disabled` au troisième en 60 s, `PluginEvent.worker_state`
    reçu, quatrième appel → erreur sans lancement ; `restart` → relancé) ; `worker_cwd_is_plugin_dir` ;
    `worker_killed_with_daemon` (Unix : démon tué par `SIGKILL` → le faux worker sort, constaté par `until`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-cli` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 line_codec call_times_out
  ids_match log_rotates tail_strips plugin_worker_env worker_` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « plugins : hôte des workers isolés, JSON-RPC sur stdio, plantages ».

### Task 3 : genre `Plugin` d'un pair (R38) (voie D)

**Files :** Modify `crates/nyris-daemon/src/{peer.rs,server.rs}`, `crates/nyris-cli/src/consent.rs` (J8a, si le test
humain de la CLI lit le genre) ; Test : `#[cfg(test)]` de `peer.rs`, `tests/plugin_worker.rs`.

**Interfaces :**
- Consumes : `classify`, `effective_kind`, `identify`, `PeerIdentity`, `ConnHandle { kind, peer }` (J8a T4) ;
  `Workers::pids` (tâche 2).
- Produces :
  - `peer.rs` : `pub(crate) enum PeerKind { Client(v1::ClientKind), Plugin { key: String } }` (variante interne, sans
    valeur de `ClientKind`) ; `ConnHandle.kind` devient `PeerKind` (ou `ConnHandle` gagne `plugin: Option<String>` si
    le relevé montre que le changement de type touche plus de dix sites : la règle reste la même) ;
    `PeerIdentity.plugin: Option<String>` ; `classify(chain, hosted, workers: &HashMap<u32, (u64, String, i32)>,
    is_agent)` : un maillon de la chaîne dont `(pid, départ)` est un worker → `plugin = Some(clé)` ; `pub(crate) fn
    same_session(peer_sid: Option<i32>, workers: …) -> Option<String>` (pur : sid du pair égal au sid d'un worker →
    sa clé ; Unix seulement, Écart 6) ; `effective_kind` → `PeerKind::Plugin` dès que `plugin` est posé, quel que soit
    le genre déclaré (`Desktop` compris) ;
  - `server.rs` : après `Hello`, toute requête d'une connexion `PeerKind::Plugin` → `plugin_caller_refused` (« Un
    plugin passe par son API d'hôte »), journal (clé du plugin, méthode) ; `GetStatus` compris ; `HelloAck` rendu
    (pour que la CLI dise l'erreur) avec `caller_human_possible` faux ; jamais de `ConsentAnswer`.
  - CLI : `consent::human` faux quand le démon a classé l'appelant `Plugin` (code `plugin_caller_refused` reçu, sortie
    1, message en français).
- [ ] **Step 1 : tests rouges** :
  - `peer.rs` (pur) : `classify_plugin_ancestor` (chaîne pair → enfant → worker → démon : `plugin = Some(clé)`) ;
    `plugin_beats_declared_desktop` ; `plugin_session_matched` (sid égal → clé ; sid différent → `None`).
  - `tests/plugin_worker.rs` : `plugin_worker_cli_not_human` (le faux worker lance `nyris tab list`, puis un
    petit-enfant lance `nyris browser tab list`, puis un enfant ouvre le socket en déclarant `ClientKind::Desktop` :
    chaque requête → `plugin_caller_refused`, sortie 1 de la CLI, test humain faux, aucun `ConsentAnswer` accepté) ;
    `normal_cli_unaffected` (un `nyris` lancé par le test hors worker : comportement de J8a inchangé).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-cli` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -- --test-threads=3
  classify_plugin plugin_beats plugin_session plugin_worker_cli normal_cli` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; tests de `peer.rs` de J8a verts sans changement d'attendu ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « plugins : un processus lancé par un worker n'est jamais humain (R38) ».

### Task 4 : API d'hôte, permissions, revue d'installation, mises à jour (voie D)

**Files :** Create `crates/nyris-daemon/src/plugins/worker/api.rs` ; Modify `crates/nyris-daemon/src/plugins/
{plan.rs,update.rs,install.rs,worker/mod.rs}`, `crates/nyris-app/src/plugins/dialog.rs` (J8e), `crates/nyris-cli/src/
plugin.rs` (texte de la revue) ; Test : `#[cfg(test)]` de `api.rs`, `update.rs`, `dialog.rs`, `tests/plugin_worker.rs`.

**Interfaces :**
- Consumes : `plugin_api::{required, METHODS}` (tâche 1) ; `Rpc` (tâche 2) ; `files::guard::{root_of, resolve,
  write_allowed}`, lecture et écriture à contrôle de base (J9a) ; `net::fetch`, `FetchReq`, `Usage::Plugin(key)`,
  `Redirects::None` (J12i) ; état des espaces, onglets et agents (J3, J4, J6) ; notifications de l'app (J6c) ;
  revue d'installation et plan de J8e.
- Produces :
  - `api.rs` : `pub(crate) async fn handle(state: &State, key: &str, granted: &[Perm], method: &str, params: Value) ->
    Result<Value, RpcError>` : méthode inconnue → `-32601` ; permission non accordée → `-32001` « permission <p> non
    accordée » ; `state.*` → résumés sans chemin hors des espaces ; `files.read` (`{workspace_id, path}`, garde de J9,
    10 Mio au plus → `{text, base}`) ; `files.list` (`DirList` de J9a, 5 000 au plus) ; `files.write` (`{workspace_id,
    path, text, base}` : **`base` obligatoire** sauf `create_only`, conflit → `-32010` `changed_on_disk`, garde de J9,
    lien qui sort → `-32002` `outside_workspace`) ; `notify.show` (titre 120 et corps 500 caractères, nettoyés →
    `PluginEvent.notify`) ; `ui.open` (`{panel_id, workspace_id}` d'un panneau **de ce plugin** → `PluginEvent.ui_open`)
    ; `net.fetch` (`{url}` ; hôte exactement égal à un `net:<hôte>` accordé, sinon `-32001` ; `FetchReq { usage:
    Usage::Plugin(key), redirects: Redirects::None, max_bytes: 4 Mio, accept: types textuels et images }` ; erreurs
    `net_*` de J12i → `-32020` avec le code) ; `settings.*`, `status.set`, `panel.post` → tâches 6, 7 ; chaque appel
    journalisé (clé, méthode, durée, code), jamais ses paramètres.
  - revue d'installation (J8e) d'un plugin `process` : ligne « Ce plugin s'exécute avec vos droits, sans bac à
    sable. » (R39) en tête ; permissions en clair (`state:read` « Lire l'état des espaces, onglets et agents »,
    `files:read` « Lire les fichiers des espaces », `files:write` « Écrire dans les fichiers des espaces »,
    `notify` « Montrer des notifications », `ui:open` « Ouvrir ses panneaux », `net:<hôte>` « Réseau vers <hôte> ») ;
    `main` nommé ; même texte dans `nyris plugin install` (CLI) avant `--approve`.
  - `update.rs` (J8e) : `auto_update` **ignoré** pour un plugin `process` : la version neuve donne un plan proposé et la
    pastille « Mise à jour disponible », jamais appliquée sans `--approve` ; passer du profil `data` à `process` est un
    changement qui demande l'approbation.
- [ ] **Step 1 : tests rouges** :
  - `api.rs` : `api_permission_matrix` (chaque méthode de `METHODS`, avec et sans sa permission → résultat ou
    `-32001`) ; `unknown_method_32601` ; `files_write_needs_base` ; `notify_sanitized_and_bounded`.
  - `tests/plugin_worker.rs` (faux worker `host_calls`) : `files_write_outside_refused` (`../x`, lien qui sort →
    `outside_workspace`, rien d'écrit) ; `files_write_conflict` (base périmée → `changed_on_disk`) ;
    `net_fetch_undeclared_host_refused` (faux `curl` de J12i jamais lancé ; hôte déclaré → lancé avec `--resolve`) ;
    `net_fetch_no_redirect` (302 vers un autre hôte → `net_redirect_refused`) ; `ui_open_own_panel_only`.
  - `update.rs` : `process_never_auto_updates`.
  - `dialog.rs` (app) et CLI : `install_review_says_no_sandbox` (la phrase exacte présente ; permissions en clair).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -p nyris-cli
  -- --test-threads=3 api_permission unknown_method files_write notify_sanitized net_fetch_ ui_open_own
  process_never install_review` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « plugins : API d'hôte fermée, revue sans bac à sable, aucune mise à jour seule ».

### Task 5 : `events` et `hooks` (voie D)

**Files :** Create `crates/nyris-daemon/src/plugins/worker/{events.rs,hooks.rs}` ; Modify
`crates/nyris-daemon/src/{server.rs,plugins/worker/mod.rs}`, le point d'enregistrement de `files/write.rs` (J9a), la
création d'espace (`projects/`, J3, nom relevé) ; Test : `#[cfg(test)]` de `events.rs`, `hooks.rs`,
`tests/plugin_worker.rs`.

**Interfaces :**
- Consumes : diffusion des événements du démon (création d'espace, état d'agent de J6, ouverture d'onglet de J4,
  écriture de fichier de J9a) ; `plugin_api::{EVENTS, HOOKS}` ; `Rpc::{call, notify}` ; `Workers::get`.
- Produces :
  - `events.rs` : `pub(crate) fn map(ev: &v1::Event) -> Option<(&'static str, Value)>` (pur : quatre événements, charges
    minimales : identifiants, chemin relatif, état ; jamais un contenu) ; abonnés = plugins qui déclarent l'événement
    **et** ont sa permission ; envoi `notify("event", {name, payload})` (worker lancé s'il dort) ; file de 256 par
    worker, plus anciens jetés (compte journalisé) ; variante `emit` de 343 (plugin en mode `dev` de J8e seulement,
    sinon `invalid_argument`).
  - `hooks.rs` : `pub(crate) const HOOK_TIMEOUT: Duration = Duration::from_secs(2);` ; `pub(crate) enum HookAction {
    FileSave, WorkspaceCreate }` ; `pub(crate) async fn before(state: &State, action: HookAction, payload: Value) ->
    Result<Vec<String> /* annotations */, v1::Error>` (plugins actifs qui déclarent le crochet, dans l'ordre
    d'installation ; chacun appelé avec `HOOK_TIMEOUT` **lancement compris** ; `{"deny": "<message>"}` →
    `plugin_hook_refused` « <nom du plugin> : <message> », l'action n'a pas lieu ; `{"annotate": "<texte>"}` → toast ;
    délai, plantage, erreur, réponse illisible → l'action passe, journal (clé, crochet, durée)) ; message nettoyé
    (contrôles, ANSI, caractères de format Unicode retirés) et borné à 500 caractères ; `pub(crate) fn after(state,
    action, payload)` (sans attente, jamais bloquant) ; branchés **avant** l'écriture de `FileWrite` (J9a) et la création
    d'un espace (J3) ; variante `hook` de 343 (mode `dev` seulement) → `PluginHookDecision`.
- [ ] **Step 1 : tests rouges** :
  - `events.rs` : `map_closed_list` (événements hors liste → `None`) ; `queue_drops_oldest` (257 → le premier jeté).
  - `tests/plugin_worker.rs` : `events_filtered_by_permission` (plugin sans `files:read` déclarant `file.saved` → rien
    reçu ; avec → reçu, charge sans contenu) ; `emit_dev_only` ; `plugin_hook_refuses` (`deny_hook` → `FileWrite`
    échoue en `plugin_hook_refused`, fichier inchangé ; crochet muet → l'écriture passe à 2 s, horloge simulée ;
    worker qui meurt pendant le crochet → passe) ; `hook_message_sanitized` (refus de 10 Mio avec `\x1b[31m` et `U+202E`
    → message de 500 caractères au plus, sans contrôle ; journal du démon sans le message) ; `after_hooks_never_block`
    (crochet « après » muet : `FileWrite` rend sans attendre) ; `workspace_create_hook` (refus → espace non créé) ;
    `hook_fire_dev_only`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  map_closed queue_drops events_filtered emit_dev plugin_hook hook_message after_hooks workspace_create_hook
  hook_fire` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; tests de J9a (`FileWrite`) et de J3 (création d'espace) verts sans plugin ; portes ; porte
  Windows du démon.
- [ ] **Step 5 : commit** « plugins : événements filtrés par permission, crochets avant et après ».

### Task 6 : `commands`, `statusBarItems`, `settings` (voie D)

**Files :** Create `crates/nyris-daemon/src/plugins/worker/settings.rs`, `crates/nyris-app/src/plugins/{status.rs,
settings.rs}` ; Modify `crates/nyris-daemon/src/{plugins/worker/api.rs,server.rs}`, `crates/nyris-app/src/{plugins/
mod.rs,status_bar.rs,settings_window/mod.rs,commands.rs}` ; Test : `#[cfg(test)]` des mêmes.

**Interfaces :**
- Consumes : `PluginContribution` de sortes `workerCommand`, `statusBarItem`, `settings` (tâche 1) ; commandes de
  plugin de la palette (J8e) ; barre d'état (J4d) ; `jsonschema` du démon (J12i, sans fonctionnalité par défaut) ;
  table `plugin_settings` (J12a) ; `confirm::human_gesture` (J10a).
- Produces :
  - démon : variante `call` de 343 (connexion `Desktop` seulement, méthode dans `CALLS`) → `Rpc::call` ;
    `command.run` (`{id, workspace_id}`) ; méthode d'hôte `status.set` (`{id, text, tooltip?}` d'un élément **déclaré**
    : texte 64 et info-bulle 200 caractères, nettoyés) → `PluginEvent.status_item` ; variante `status` →
    `PluginStatus` ; `settings.rs` : schéma du manifeste validé à l'installation (`jsonschema`, `$ref` internes seulement)
    ; `settings.get` (méthode d'hôte, toujours permise) et variante `settings { get }` → `PluginSettingsState` ;
    variante `settings { set_json }` : connexion `Desktop` avec `human_gesture`, sinon `confirmation_required` ;
    valeurs validées contre le schéma, 64 Kio au plus, écrites dans `plugin_settings` ; `settings.changed` notifié au
    worker s'il tourne ; méthode d'hôte `settings.set` (par le worker lui-même, mêmes règles de schéma).
  - app : entrées de palette des commandes de worker (« <plugin> : <titre> ») → `call command.run` ; `status.rs` :
    éléments de barre d'état (texte, icône Lucide nommée, info-bulle ; clic → commande déclarée), relus au
    `PluginEvent.status_item` et à la connexion (`status`), ce qui compte comme première utilisation ; `settings.rs` :
    page du plugin dans Réglages > Plugins, formulaire généré du schéma (types `string`, `number`, `integer`, `boolean`,
    `enum` ; autre type → éditeur JSON validé), enregistrement par `settings { set_json }`.
- [ ] **Step 1 : tests rouges** :
  - démon : `worker_command_called` (palette → `command.run` reçu par le faux worker avec l'espace) ;
    `call_desktop_only` (connexion `Cli` → `invalid_argument`) ; `status_set_declared_only` (élément non déclaré →
    `-32602`) ; `settings_validated` (valeur hors schéma → refus, base inchangée) ; `settings_set_human_only`
    (`Cli` → `confirmation_required`) ; `settings_changed_notified`.
  - app : `status_item_rendered` (texte et icône ; clic → commande) ; `settings_form_from_schema` (quatre types →
    quatre champs ; `enum` → liste) ; `palette_lists_worker_commands`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 worker_command call_desktop status_set settings_ status_item palette_lists` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « plugins : commandes de worker, barre d'état, réglages validés par schéma ».

### Task 7 : `panels` dans la vue d'aperçu, canal vers le worker (voie U)

**Files :** Create `crates/nyris-app/src/plugins/panels.rs`, `crates/nyris-daemon/src/plugins/worker/panels.rs` ;
Modify `crates/nyris-app/src/{view_slot.rs,right_bar.rs}`, `crates/nyris-daemon/src/{preview/engine.rs,server.rs}`
(racine `plugin_key` de J12f), `crates/nyris-daemon/src/plugins/worker/api.rs` (`panel.post`) ; Test : `#[cfg(test)]`
des mêmes, `tests/plugin_worker.rs`.

**Interfaces :**
- Consumes : `PreviewSpec { root: Root::Plugin, channel, devtools }`, `ChannelSink`, `HostPool`,
  `PreviewViewer::PLUGIN_PANEL` (J12f T3) ; `PreviewRoot.plugin_key` et `PreviewEngine` (J12f T5, Linux) ; barre de
  droite (J5) ; `PluginContribution` de sorte `panel` ; `api::handle` (tâche 4) ; mode `dev` de J8e.
- Produces :
  - feuille `{"view": "plugin", "id", "extra": {"key": <clé>, "panel": <id>}}` (`kind_label("plugin") = "Plugin"`
    existe ; titre = titre du panneau) ou panneau de la barre de droite selon `location` ; racine = dossier `current` du
    plugin, entrée `entry` (chemin relatif, garde du schéma de J12f : hors du dossier → 404) ; démon : variante
    `plugin_key` de `PreviewRoot` servie (Linux), plugin installé, activé et approuvé seulement.
  - canal (liste fermée, enveloppes JSON `{"kind": …}` de 1 Mio au plus) : `{"kind": "worker", "message": …}` →
    `call panel.message {panel_id, message}` → le worker répond ou pousse par la méthode d'hôte `panel.post {panel_id,
    message}` → `PluginEvent.panel_message` → vue ; `{"kind": "host", "method", "params"}` → `api::handle` du **même
    plugin** (mêmes permissions que le worker) ; tout autre `kind` ignoré et journalisé ; sous Windows, le panneau ne
    se fie qu'à ce canal (origine commune, §5.12).
  - aucun réseau (CSP et R36 de J12f) ; `ui.open` ouvre le panneau demandé ; `devtools` vrai seulement pour un plugin
    en mode `dev` (`nyris plugin dev`) ; plugin désactivé → feuille « Plugin désactivé ».
- [ ] **Step 1 : tests rouges** :
  - app : `panel_rooted_in_plugin_dir` (`entry: "../x.html"` → 404 ; `ui/index.html` servi) ; `panel_leaf_roundtrip` ;
    `panel_location_right_or_tab` ; `panel_devtools_dev_only` ; `unknown_kind_ignored`.
  - démon : `panel_message_roundtrip` (vue → `panel.message` reçu par le faux worker → `panel.post` → événement reçu
    par l'app de test) ; `panel_same_permissions` (méthode `files.write` demandée par le panneau d'un plugin sans
    `files:write` → `-32001`) ; `ui_open_panel` ; `plugin_root_linux` (racine `plugin_key` servie par le moteur
    « Aperçu », plugin désactivé → `not_found`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon --
  --test-threads=3 panel_ unknown_kind ui_open_panel plugin_root_linux` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « plugins : panneaux dans la vue d'aperçu, canal vers le worker ».

### Task 8 : `customEditors` (voie U)

**Files :** Create `crates/nyris-app/src/plugins/editors.rs` ; Modify `crates/nyris-app/src/{open_file.rs,
view_slot.rs}` ; Test : `#[cfg(test)]` de `editors.rs`, `open_file.rs`.

**Interfaces :**
- Consumes : panneaux et canal (tâche 7) ; `files.read`, `files.write` à base obligatoire (tâche 4) ; `open_file`,
  `OpenFileReq.force_editor` (J9a, J12f) ; bandeau « Modifié ailleurs » de J9b ; `PluginContribution` de sorte
  `customEditor`.
- Produces : `pub(crate) fn editor_for(path: &str, editors: &[EditorDef], chosen: &HashMap<String, String>) ->
  Option<&EditorDef>` (pur : extension déclarée par un plugin actif qui a `files:read` **et** choisie par l'humain pour
  cette extension) ; ouvrir un tel fichier → feuille `{"view": "plugin-editor", "id", "extra": {"key", "editor",
  "file": <FileRef>}}` ; « Ouvrir dans l'éditeur de texte » toujours proposé ; le panneau reçoit `editor.open
  {workspace_id, path}` puis lit et écrit par l'API d'hôte (base obligatoire ; conflit → bandeau de J9b « Modifié
  ailleurs », choix « Recharger » ou « Garder les miennes ») ; sans `files:write` → lecture seule, dite dans la barre ;
  un éditeur personnalisé ne s'impose jamais : un sélecteur « Ouvrir avec… » le propose, et le choix est gardé par
  extension (`settings.json`, `editor.customEditors`).
- [ ] **Step 1 : tests rouges** : `editor_chosen_by_extension` (extension déclarée et choisie → feuille
  `plugin-editor`) ; `editor_not_forced` (sans choix → sélecteur, rien d'imposé) ; `write_needs_base` ;
  `conflict_banner` (faux démon : base périmée → bandeau) ; `readonly_without_write`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 editor_chosen editor_not_forced
  write_needs_base conflict_banner readonly_without` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « plugins : éditeurs personnalisés sous le contrôle de base de J9 ».

### Task 9 : `syntaxes` par `syntect` (voie U)

**Files :** Create `crates/nyris-app/src/plugins/syntaxes.rs`, fixtures `crates/nyris-app/tests/fixtures/syntaxes/
{typst.sublime-syntax,toy.tmLanguage,toy.tmLanguage.json,catastrophe.sublime-syntax,grammar.wasm}` (écrites à la main,
aucune grammaire tierce) ; Modify `crates/nyris-app/Cargo.toml`, le module de coloration de l'éditeur de J9b,
`crates/nyris-daemon/src/plugins/install.rs` (contrôle des fichiers de grammaire, une fonction) ; Test : `#[cfg(test)]`
de `syntaxes.rs`, `install.rs`.

**Interfaces :**
- Consumes : `SyntaxDef { id, title, scope, path, extensions, filenames }` (tâche 1) ; `language_for` et associations de
  plugin (J9b, J9d T7) ; point d'injection de la coloration de l'éditeur de J9b (relevé au Step 0) ; thème de
  coloration de J1.
- Produces :
  - **Step 0** : `syntect` : version (Tech Stack) ; forme exacte des features ; chargement d'une grammaire TextMate par
    cette version (Écart 2) ; limite de retour arrière de `fancy-regex` exposée ; point par lequel l'éditeur de J9b
    (gpui-component, tree-sitter) accepte une coloration fournie hors tree-sitter (si aucun : la tâche s'arrête et le
    signale au coordinateur, sans contourner l'éditeur) ; licences de l'arbre (`onig` absent).
  - `Cargo.toml` : `syntect = { version = "=<arrêtée>", default-features = false, features = ["parsing",
    "regex-fancy", "yaml-load", "plist-load"] }`.
  - `install.rs` (démon, une fonction appelée par la revue de J8e) : `pub(crate) fn check_syntax_file(path: &Path) ->
    Result<(), String>` (fichier régulier du dossier, 1 Mio au plus, texte UTF-8 ; contenu binaire ou extension
    `.wasm`, `.so`, `.dylib`, `.dll`, `.node` → « Grammaire compilée refusée : seules les grammaires TextMate et
    Sublime sont acceptées ») ; aucune analyse de grammaire dans le démon.
  - `syntaxes.rs` (app) : `pub(crate) struct PluginSyntaxes` (`Global` : `SyntaxSet` construit hors du fil
    d'interface à l'activation d'un plugin, reconstruit à sa désactivation) ; `pub(crate) fn load(def: &SyntaxDef,
    bytes: &[u8]) -> Result<SyntaxDefinition, String>` (`.sublime-syntax` par `syntect` ; `.tmLanguage` et
    `.tmLanguage.json` par le chargeur relevé ou la conversion de l'Écart 2) ; échec → plugin marqué « Grammaire
    invalide : <message> », les autres grammaires gardées ; `pub(crate) fn highlight(text: &str, syntax:
    &SyntaxReference) -> Vec<Vec<(Range<usize>, HighlightName)>>` (portées TextMate traduites en noms de coloration du
    thème de J9b : `comment`, `string`, `keyword`, `constant`, `entity.name.function`, `variable`, `support`,
    `storage`, `punctuation` ; hors fil d'interface ; 50 ms au plus par ligne, au-delà la ligne reste en texte brut et
    le fichier est noté) ; ordre de choix : tree-sitter de J9 d'abord pour une extension qu'il connaît, sauf
    association explicite de l'humain ; grammaire de plugin pour les autres ; jamais de grammaire tree-sitter venue
    d'un plugin.
- [ ] **Step 1 : tests rouges** :
  - `install.rs` : `binary_grammar_refused` (`grammar.wasm` et un fichier à octets NUL → refus) ;
    `grammar_size_refused` (1 Mio + 1).
  - `syntaxes.rs` : `sublime_syntax_loaded` (`typst.sublime-syntax` : un mot-clé et une chaîne colorés) ;
    `tmlanguage_loaded` (plist et JSON) ; `tmlanguage_while_refused` (si conversion) ; `tree_sitter_wins_known_ext`
    (`.rs` reste à tree-sitter même si un plugin le déclare, sauf association explicite) ;
    `backtracking_bounded` (`catastrophe.sublime-syntax` sur une ligne de 10 000 `a` → ligne en texte brut, retour en
    moins d'une seconde, aucune panique) ; `rebuilt_on_disable`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon -- --test-threads=3 binary_grammar
  grammar_size sublime_syntax tmlanguage tree_sitter_wins backtracking_bounded rebuilt_on_disable` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; contrôle des licences (`syntect` MIT, `fancy-regex` MIT, `plist`, `yaml-rust` ou son
  successeur : MIT ou Apache-2.0 ; `onig` absent) ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « plugins : grammaires TextMate et Sublime par syntect ».

### Task 10 : outils de développement — `types`, `test`, `shot`, `dev watch|emit|hook|request`, `logs`, `restart` (voie D)

**Files :** Create `crates/nyris-cli/assets/{plugin-api.d.ts,plugin-api.schema.json}`,
`crates/nyris-cli/tests/plugin_dev.rs` ; Modify `crates/nyris-cli/src/plugin.rs` (J8e), `crates/nyris-daemon/src/
{plugins/dev.rs,plugins/worker/mod.rs,server.rs}` ; Test : `#[cfg(test)]` de `plugin.rs`, `tests/plugin_dev.rs`.

**Interfaces :**
- Consumes : `plugin_api::{METHODS, EVENTS, HOOKS, CALLS}` (tâche 1) ; variantes `emit`, `hook`, `request`, `logs`,
  `restart`, `shot` (tâches 2, 5) ; `PreviewEngine::{render, capture_png}` (J12f T5) ; mode `dev` et `PluginDev {
  reload }` de J8e ; `notify` 9.0.0 ; sortie JSON et codes de J8a.
- Produces (en-tête : Orca `src/cli/plugins/*`) :
  - `nyris plugin types [--out <dossier>]` : écrit `plugin-api.d.ts` et `plugin-api.schema.json` (embarqués par
    `include_str!` ; un test vérifie qu'ils listent **exactement** `METHODS`, `EVENTS`, `HOOKS`, `CALLS`) ;
  - `nyris plugin test <dossier> --scenarios <fichier.jsonl>` : démon de test (`NYRIS_HOME` temporaire, socket à lui,
    jamais celui de l'utilisateur), plugin installé en `dev`, chaque ligne (`{"call": …, "expect": …}`, `{"emit": …}`,
    `{"hook": …, "expect": {"deny": bool}}`) rejouée, rapport, sortie 1 au premier écart, démon arrêté à la fin ;
  - `nyris plugin shot <clé> --panel <id> [--width --height --dark --out]` → variante `shot` (panneau rendu dans le
    moteur « Aperçu », capture PNG par `StreamData`, la CLI écrit le fichier) ;
  - `nyris plugin dev watch <dossier>` (`notify` : à chaque changement, regroupé 300 ms, `PluginDev { reload }` de J8e
    puis relance du worker et rechargement des panneaux ; Ctrl-C arrête) ; `dev emit <clé> <événement> [--data json]` ;
    `dev hook <clé> <crochet> [--data json]` (rend la décision) ; `dev request <clé> <nom> [--data json] [--panel id]
    [--timeout-ms n]` (délai par défaut 30 s, plus 30 s de démarrage du worker, Orca) ; `logs <clé> [--tail n]` ;
    `restart <clé>` ;
  - démon : `emit`, `hook`, `request` refusés hors mode `dev` (`invalid_argument` « plugin hors mode dev ») ; `logs`,
    `restart`, `shot` permis à tout appelant non `Plugin`.
- [ ] **Step 1 : tests rouges** (`tests/plugin_dev.rs`, démon réel, faux worker) : `types_match_api` ;
  `test_replays_scenarios` (trois lignes vertes → 0 ; une fausse → 1 et l'écart nommé ; démon de test arrêté) ;
  `shot_writes_png` (faux Chrome) ; `dev_watch_restarts` (fichier du dossier modifié → worker relancé, constaté par
  `until`) ; `dev_request_roundtrip` ; `dev_ops_need_dev_mode` ; `logs_tail` ; `restart_resets_crashes`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-cli` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli -p nyris-daemon -- --test-threads=3
  types_match test_replays shot_writes dev_watch dev_request dev_ops logs_tail restart_resets` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « cli : outils de développement des plugins exécutables ».

### Task 11 : page Plugins (état des workers), guide `nyris-plugin` (voie U)

**Files :** Create `crates/nyris-app/src/plugins/process.rs`, `process.md` du guide `nyris-plugin` ; Modify
`crates/nyris-app/src/plugins/{page.rs,mod.rs}` (J8e), le registre des skills livrées et des guides (J8c, J8e) ; Test :
`#[cfg(test)]` de `process.rs`, `page.rs`, test du guide (forme de J8a `guide.rs`).

**Interfaces :**
- Consumes : `PluginEvent.worker_state`, variantes `status`, `restart`, `logs` (tâches 2, 10) ; page Plugins de J8e.
- Produces :
  - `process.rs` : par plugin `process` : état du worker (« Arrêté », « Démarre », « En marche », « En panne » en rouge
    du thème, « Désactivé après trois plantages »), dernière erreur (nettoyée, 300 caractères), « Redémarrer »,
    « Voir le journal » (200 dernières lignes, monospace) ; pastille « En panne » sur la carte du plugin et dans le
    rail (jamais ambre) ;
  - `process.md` : manifeste `process` (`main`, permissions, contributions), « Ce plugin s'exécute avec vos droits, sans
    bac à sable. », protocole JSON-RPC (une ligne, 1 Mio), méthodes d'hôte et permissions (`METHODS`), événements,
    crochets (refus, 2 s, lancement compris), panneaux et canal (enveloppes `worker` et `host`), éditeurs
    personnalisés (base obligatoire), grammaires (`syntect`, limites, aucune grammaire compilée), outils de
    développement, « aucune variable `NYRIS_*`, et la CLI `nyris` refuse un processus lancé par un worker (R38) » ;
    référencé par la skill `nyris-plugin`.
- [ ] **Step 1 : tests rouges** : `worker_state_rendered` (quatre états → quatre textes ; « En panne » sans
  `#e0a458`) ; `restart_button_calls_restart` ; `plugin_guide_lists_process` (le guide cite chaque méthode de
  `METHODS`, la phrase de R39 et R38).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-cli -p nyris-runtime -- --test-threads=3
  worker_state_rendered restart_button plugin_guide_lists` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 : commit** « plugins : état des workers dans la page Plugins, guide des plugins process ».

### Task 12 : bout en bout, notices, `features.md` (seule)

**Files :** Modify `crates/nyris-daemon/tests/plugin_worker.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test :
`plugin_process_end_to_end`, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - `plugin_process_end_to_end` (démon réel, faux worker, faux Chrome, faux `curl`) : plugin installé par plan, revue
    (phrase de R39) et `--approve` ; commande de palette → `command.run` → `status.set` → `PluginEvent.status_item` ;
    crochet « avant » qui refuse un `FileWrite` (`plugin_hook_refused`) ; panneau qui lit un fichier par l'API (canal
    `host`) ; `net.fetch` vers l'hôte déclaré (faux `curl` lancé une fois) ; le worker lance `nyris` →
    `plugin_caller_refused` ; `nyris plugin logs` rend son stderr ;
  - notices (`THIRD_PARTY_NOTICES.md`) : `syntect` (MIT) et ses dépendances relevées par `cargo tree` ; Orca (MIT,
    `aa011193`) : cadres isolés (`plugin-isolated-frames.md`), formes de l'API d'hôte, des événements et des crochets,
    2 s (`plugin-host-api.md`), limites des grammaires (`plugin-syntax.md`), sous-commandes de développement et 30 s
    (`src/cli/plugins/`) ;
  - `docs/features.md` : lignes de la table « Lignes de docs/features.md ».
- [ ] **Step 1 :** test rouge `plugin_process_end_to_end`.
- [ ] **Step 2 :** implémenter ce qui manque ; notices ; `features.md`.
- [ ] **Step 3 : suite complète une fois** : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p
  nyris-cli`, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, `nice -n 10
  cargo clippy -j 3 --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, porte Windows du démon,
  contrôle des licences de l'app → verts ; série `live-engines` en CI (`nyris plugin shot`).
- [ ] **Step 4 : commit** « J12h : bout en bout, notices, features.md ».

**Vérification manuelle (propriétaire, non faite par les agents) :** sur le Mac, un petit plugin `process` écrit à la
main (script Python avec `#!/usr/bin/env python3`) : revue d'installation (phrase de R39), panneau dans la barre de
droite, élément de barre d'état, crochet qui refuse l'enregistrement d'un fichier `.secret` ; `nyris plugin dev watch`
sur son dossier ; une grammaire `.sublime-syntax` qui colore un fichier `.typ`.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Plugins et panneaux d'un espace distant (worker sur l'hôte, panneau servi à travers le lien) | J12m |
| Bac à sable du système pour les workers (App Sandbox, AppContainer, namespaces) | aucun plan en J12 (R39) ; à décider par le propriétaire |
| Crochets sur d'autres actions (envoi à un terminal, lancement d'agent) : hors de la liste fermée du §5.15 | J14 si le propriétaire le demande |

## Self-review

- **Couverture de la spec** : §5.15 profil `process` (manifeste, plan, `--approve`, jamais de mise à jour seule) → 1,
  4 ; worker (un par plugin, première contribution, JSON-RPC 1 Mio, dossier, `spawn::isolated`, 5 min, trois plantages,
  stderr 1 Mio) → 2 ; API d'hôte fermée et permissions → 1, 4 ; R38 → 3 ; R39 → 4, 11 ; `events` → 5 ; `hooks` → 5 ;
  `commands`, `statusBarItems`, `settings` → 6 ; `panels` → 7 ; `customEditors` → 8 ; `syntaxes` → 9 ; outils de
  développement → 10 ; skill `nyris-plugin` (§5.25) → 11 ; §5.24 (CLI d'un worker, installation) → 3, 4 ; §5.26
  (`plugin_worker_state`, `plugin_settings`) → 2, 6 ; §5.27 → 1 ; §6 `plugin_worker_cli_not_human` → 3. Hors du plan,
  nommés : vue d'aperçu, canal, moteur « Aperçu » (J12f) ; `net::fetch` (J12i) ; manifeste de base, installation,
  catalogues, mode `dev` (J8e) ; distant (J12m) ; bac à sable (aucun plan, R39).
- **Types** : `PluginWorker`, `PluginReply`, `PluginEvent`, `WorkerState` et messages fils (T1) repris en T2–T12 ;
  `plugin_api::{Perm, METHODS, EVENTS, HOOKS, CALLS, required, valid_permission}` (T1) repris en T4, T5, T7, T10, T11 ;
  `Execution::Process`, `SyntaxDef`, `PanelDef`, `EditorDef`, `StatusDef`, `WorkerCommandDef` (T1) en T6–T9 ; `Workers`,
  `Rpc`, `LineReader`, `IDLE`, `MAX_CRASHES` (T2) en T3–T10 ; `PeerKind::Plugin` (T3) sur `ConnHandle` de J8a ;
  `api::handle` (T4) en T6, T7 ; `HookAction`, `before`, `after`, `HOOK_TIMEOUT` (T5) ; `PluginSyntaxes`, `highlight`
  (T9). Cohérence : `spawn::isolated` et `IsolatedSpec` de J12a ; `PreviewRoot.plugin_key`, `PreviewViewer::
  PLUGIN_PANEL`, `ChannelSink`, `PreviewEngine::{render, capture_png}` de J12f ; `Usage::Plugin` et `Redirects::None`
  de J12i repris sans changement de forme.
- **Review Focus** : six lignes, chacune avec ses tests dans la tâche propriétaire (1, 2, 3, 4, 5, 7, 9).
- **Proportion** : signatures, listes fermées, valeurs et assertions ; aucun corps de fonction ; **12 tâches**, nombre
  de la table du §7.
