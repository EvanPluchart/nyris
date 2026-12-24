# J8 — Skills, MCP, plugins et CLI `nyris` : conception

Date : 2026-12-24. Spec parente : `2026-12-17-nyris-architecture-design.md` (§5 `nyris` « pour l'humain et pour les
agents », §6 protocole, §18 tri du backlog). Specs voisines : `2026-12-24-j7-chat-design.md` (pair JSON-lines, chats,
`ChatHistorySearch`, §2 et §8 reports vers J8), `2026-12-24-j6-agents-design.md` (`nyris hook`, `NYRIS_*`, écriture
sûre des réglages d'agent, `codex app-server` et `config/batchWrite`, comptes, `AgentSend` ; §2 et §8 reports vers J8),
`2026-12-24-j5-git-design.md` (notes de revue, ports, nettoyage, références ; §8 reports vers J8),
`2026-12-24-j4-onglets-splits-fenetres-design.md` (feuille `view`, `ui.windows`, rail d'icônes, §8 reports vers J8),
`2026-12-21-j3-projets-sidebar-design.md` (note d'espace, références, nettoyage ; §8 reports vers J8),
`2026-12-18-j1-design.md` (thèmes utilisateur, §8 « Demander à un agent de faire un thème »). Plans lus pour les noms
de requêtes existantes : `2026-12-24-j5b-diff-revue.md` (`ReviewNoteList`, `ReviewNoteSet`), `2026-12-24-j5d-hebergeurs.md`
(`Workspace.linked_review`, `linked_issue`), `2026-12-24-j5e-entretien.md` (`PortsList`, `CleanupPreview`,
`CleanupRun`, `cleanup.state`), `2026-12-24-j4c-fenetres.md` (`ui.windows`, `windows/doc.rs`),
`2026-12-24-j3c-worktrees-scripts.md`, `2026-12-24-j6{a,b,c,d}-*.md` (en-têtes). Les plans J7 ne sont pas écrits : les
numéros de J8 sont laissés aux plans (§3).

Code lu sur `j3-projets` : `crates/nyris-cli/{Cargo.toml,src/main.rs}` (sous-commandes `status`, `daemon stop`,
`term new|list|send|read|kill`, `project list|add|rm|import-orca`, `--json` par commande, erreurs en français sur stderr,
`ExitCode::FAILURE`), `proto/nyris/v1/daemon.proto` (`Request` 2–44, `Response` 2–21, `Event` 1–11, capacités),
`crates/nyris-protocol/src/lib.rs` (constantes `CAP_*`), `crates/nyris-runtime/src/{layout,client}.rs`
(`workspace_layout`, `daemon_binary`, `ensure_daemon`), `Cargo.toml` du workspace et ceux du démon (`yaml-rust2`,
`notify`), `crates/nyris-daemon/src/` (liste des modules). Orca lu au commit `aa011193` (MIT, « Copyright (c) 2026
Lovecast Inc. ») : `src/cli/specs/{skills,mcp,ports,reference,search,workspace-cleanup,file,chat,introspection,
worktree-set,agent-launch,agent-conversations,core,project,repo}.ts`, `src/cli/discovery/command-spec.ts`,
`src/cli/output/cli-exit-code.ts`, `src/cli/workspace-selection/workspace-selector.ts`, `skills/orca-cli/SKILL.md`,
`src/main/skills/` (liste ; `discovery/skill-discovery-sources.ts`, `discovery/claude-plugin-skill-sources.ts`,
`bundled-skill-install/bundled-skill-classification.ts`), `src/shared/skills/installation/skill-install-providers.ts`,
`src/main/mcp-servers/` (liste ; `mcp-host-list.ts`, `mcp-server-paste.ts`, `agent-configs/agent-mcp-config-locations.ts`,
`terminal/terminal-mcp-claude-adapters.ts`, `terminal/codex-terminal-mcp-args.ts`), `src/main/mcp-skills/` (en-têtes),
`src/main/plugins/` (liste), `docs/reference/{plugin-manifest,plugin-themes}.md`,
`docs/site/content/docs/plugins/catalogs.mdx`, `resources/plugins/launch/bundled-plugins.json`,
`src/renderer/src/components/skills/` (liste). CLI consultées par leur seul `--help` : `claude` 2.1.357 (`claude`,
`claude mcp`, `mcp add`, `mcp add-json`, `mcp list`, `mcp remove`, `mcp serve`, `claude plugin`, `plugin list`,
`plugin install`, `plugin marketplace`), `codex` 0.179.0 (`codex`, `codex mcp`, `mcp add`, `mcp list`, `mcp remove`,
`mcp login`, `codex plugin`) ; aucune commande réseau, aucune lecture d'identifiants ni de configuration d'agent.
Documentation publique : code.claude.com/docs (skills, mcp, mcp-quickstart, settings-reference, claude-directory,
plugins/components), github.com/openai/codex (`codex-rs/ext/skills/src/host_roots.rs`, `codex-rs/config/src/
mcp_types.rs`, `codex-rs/rmcp-client/src/utils.rs`, `codex-rs/config/src/loader/README.md`, `app-server/README.md`,
`app-server-protocol/src/protocol/{common.rs,v2/mcp.rs}`). Aucun code GPL lu (crates `terminal`, `terminal_view`,
`settings`, `workspace`, `pane`, `git`, `git_ui`, `agent`, `acp`, `extension` et `context_server` de Zed, Kitty,
Ghostty).

**Mode de décision.** Le propriétaire est absent et a délégué toutes les décisions de J8. Elles sont tranchées depuis
ses habitudes, en choisissant entre Orca, T3Code, Claude Code et Codex. Habitudes : Orca tous les jours, un worktree par
tâche, Claude Code et Codex tapés à la main dans des terminaux, beaucoup d'agents en parallèle, des skills, des plugins
et des serveurs MCP installés chez Claude Code, les skills d'Orca (`orca-cli`, `orchestration`) utilisées par ses
agents, Mac AZERTY. Chaque choix est écrit « Décision : … — pourquoi » et relevé au §9 avec son coût en cas d'erreur.
Le dépôt est public : aucun chemin, compte ni réglage du propriétaire n'apparaît ici.

## 1. Intention

- **Tout Nyris en ligne de commande, pour l'humain et pour ses agents.** Ce que l'interface fait sur un espace, un
  terminal, un agent, un diff ou une PR se fait aussi par `nyris`, avec une sortie JSON stable. Un agent qui tourne dans
  Nyris sait s'en servir grâce à une skill livrée, comme `orca-cli` dans Orca.
- **Les skills de tous ses agents au même endroit.** Une page liste les skills de Claude Code, de Codex et des autres
  agents, globales ou du dépôt ; on installe, met à jour et supprime pour plusieurs agents à la fois, sans casser ce
  que l'utilisateur ou Orca ont posé.
- **Les serveurs MCP ajoutés une fois.** Une page montre les serveurs de chaque agent et ceux des dépôts ; on en ajoute
  un pour Claude et Codex d'un seul geste, on coupe un serveur de dépôt pour un projet, on vérifie qu'il répond. Ça
  marche aussi pour un `claude` tapé à la main.
- **Des plugins sans code étranger dans l'app.** Thèmes, palettes de terminal, polices, raccourcis, commandes,
  serveurs MCP et skills arrivent en plugins, depuis un dossier, un dépôt git ou un catalogue git.
- **Un thème demandé à un agent** (report de J1) : une commande lance l'agent par défaut avec une skill qui lui apprend
  le format des thèmes de Nyris.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs.** À la fin de J8 :
1. un **socle de CLI** : sélecteurs d'espace d'Orca, `--json` global, erreurs et codes de sortie stables, confirmation
   des commandes destructives, relais des commandes d'interface vers l'app, `nyris open`, `nyris agent-context`,
   `nyris diagnostics memory` (l. 445, 449, 450, 495) ;
2. la **CLI complète** sur ce qui existe à la fin de J7 : espaces, projets, terminaux, onglets, fenêtres, diff, ports,
   nettoyage, références, notes de revue, agents, chats, comptes, recherche (l. 451–453, 473–478, 480–482, 493) ;
3. les **skills** : découverte, page, installation multi-agents transactionnelle, fraîcheur, exemples, skills livrées,
   `nyris skills …`, rail d'icônes (l. 425–427, 454, J4 §8) ;
4. les **serveurs MCP** : vue fusionnée par agent, ajout une fois, collage, choix des agents et des espaces, serveurs
   `.mcp.json` du dépôt et choix par projet, santé, connexion, `nyris mcp …` (l. 430, 432, 458) ;
5. les **plugins** aux profils `data` et `declarative` : manifeste, installation, permissions, catalogues git, mises à
   jour, retour arrière, thèmes, plugins livrés, outils de développement (l. 433, 434, 436–439, 459) ;
6. « **Demander à un agent de faire un thème** » (l. 421) ;
7. tout le reste des lignes 417 à 496 de `docs/features.md` et des reports vers J8, ou déplacé avec sa raison (§8).

**Non-objectifs** :
- plugins qui exécutent du code dans Nyris (workers, événements, hooks, éléments de barre d'état, panneaux) et cadres
  HTML isolés → J12 (§4) ;
- serveur, appairage, hôtes, environnements distants, envoi de skills vers un autre hôte, `--environment` → J11 ;
- orchestration, Linear, Jira, `claude-teams`, `worktree ps` → J10 ;
- navigateur, computer use, émulateur et leurs commandes → J12 ; bots, automatisations, Slack, Google → J13 ;
- `nyris file open` et l'ouverture en édition → J9 (l'éditeur) ;
- Nyris serveur MCP de lui-même (§4).

**Anti-objectifs** :
- une écriture directe de `~/.claude.json` (J6 décision 6 : réécrit en continu par chaque Claude vivant) ;
- un secret (valeur de variable, en-tête d'autorisation, jeton OAuth) gardé, copié ou journalisé par Nyris ;
- une skill, un serveur MCP ou un hook posé par l'utilisateur ou par Orca modifié ou retiré sans qu'il l'ait demandé ;
- un `nyris hook` qui sort autrement qu'avec 0 (J6 §5.5 : un hook qui sort avec 2 bloque Claude) ;
- un plugin qui exécute du code dans l'app ou le démon ;
- un serveur MCP lancé sans que l'utilisateur l'ait demandé (la vérification de santé démarre le serveur), ou un
  serveur de `.mcp.json` lancé avant que le dépôt soit approuvé ;
- une commande destructive exécutée par un agent sans `--yes` écrit ;
- un client HTTP, un crate nouveau, un Node.js ;
- du code GPL lu ou repris.

## 3. Contraintes

- **Numéros du protocole et migration.** Les plans J7 ne sont pas écrits : les numéros de `Request`, `Response`,
  `Event`, des champs ajoutés et de la migration de J8 **suivent ceux de J7f** et sont arrêtés par J8a à son contrat.
  Cette spec ne donne que des noms.
- **Protocole additif**, deux fichiers neufs importés par `daemon.proto` : `proto/nyris/v1/cli.proto` (relais
  d'interface, résolution des sélecteurs, réponses aux notes, recherche de références) et `proto/nyris/v1/extend.proto`
  (skills, MCP, plugins). Cinq capacités, une par plan :
  - `app.command.v1` (J8a) : relais des commandes d'interface, résolution des sélecteurs, diagnostics ;
  - `cli.v1` (J8b) : réponses aux notes, recherche de références, champs ajoutés au nettoyage ;
  - `skills.v1` (J8c) ; `mcp.v1` (J8d) ; `plugin.v1` (J8e).

  Un client sans ces capacités ne voit rien de nouveau. La CLI face à un démon plus ancien refuse la commande avec
  « Ce démon ne gère pas <capacité> : l'arrêter (nyris daemon stop) pour lancer la version installée », la phrase déjà
  écrite pour `layout.workspace.v1` dans `main.rs`. L'app masque le rail, les pages et les réglages concernés, avec le
  toast « Démon trop ancien » de J4 §5.3.
- **Pas de client HTTP, aucun crate nouveau** (J5 §3, J6 §3, J7 §3). Les catalogues et les sources git passent par la
  CLI `git` (déjà requise, architecture §3), les connexions OAuth des serveurs MCP par la CLI de l'agent, les santés
  HTTP par le code de Codex. Frontmatter des skills : `yaml-rust2`, déjà dans le démon (J3c) ; surveillance des
  dossiers : `notify`, déjà dans le démon ; empreintes : `sha2` ; schéma de la CLI : `clap`, déjà là.
- **Pas de JavaScript, pas de vue web avant J12** (J7 §5.7 : aucun Node ; J5 §5.15 : la pile réseau arrive avec le
  navigateur de J12).
- **Licences.** Valeurs et règles d'Orca créditées dans `THIRD_PARTY_NOTICES.md` : sélecteurs, notes des commandes
  reprises, racines de skills par agent, classification des copies livrées, dossier de sauvegarde, formes du collage
  MCP, profils et champs du manifeste de plugin, forme des catalogues. Les thèmes livrés (VS Code, GitHub) sont MIT
  (annexe de `features.md`) et crédités.
- **Machine du propriétaire.** macOS 27, AZERTY. La découverte des skills lit quelques centaines de petits fichiers ;
  aucune santé MCP ne part toute seule ; au plus deux agents lourds pendant la construction (règle de J5).

## 4. Approches considérées

**Comment un agent se sert de Nyris** :

| | Pour | Contre |
|---|---|---|
| **CLI `nyris` et une skill `nyris-cli`** (Orca : `orca` et `orca-cli`) (décision) | l'agent l'appelle par son shell, comme `git` ; rien à configurer par agent ; la skill ne coûte que son nom tant qu'elle ne sert pas | l'agent doit lire le guide |
| Nyris serveur MCP | outils typés | un serveur à déclarer dans chaque agent, ses outils dans chaque contexte, une seconde surface à maintenir |

Décision : **CLI et skill** — pourquoi : c'est le choix d'Orca, que les agents du propriétaire utilisent déjà ;
l'agent trouve le binaire par `NYRIS_CLI`, posé dans ses terminaux et ses chats (§5.2), même hors du `PATH`.

**Où vit la liste des serveurs MCP** :

| | Pour | Contre |
|---|---|---|
| Liste de Nyris injectée au lancement (Orca : `--mcp-config=<fichier 0600>` pour Claude, `-c mcp_servers.<nom>.*` pour Codex, relais HTTP pour les connexions) | une seule liste, une seule connexion OAuth | rien pour un `claude` tapé à la main ; un relais HTTP et un stockage de jetons ; `-c` est marqué « Deprecated » par `codex --help` 0.179.0 |
| **Configuration de chaque agent, écrite par le code de l'agent** (décision) | marche partout, même hors de Nyris ; aucun secret chez Nyris | une connexion OAuth par agent ; deux formats à lire |

Décision : **la configuration de l'agent est la source ; Nyris en est la vue et l'éditeur** — pourquoi : le
propriétaire tape `claude` et `codex` à la main (raison de J6 décision 3) ; Nyris n'a ni client HTTP pour un relais,
ni coffre pour des jetons (J14).

**Plugins** :

| | Pour | Contre |
|---|---|---|
| Plugins d'Orca tels quels (profils `sandboxed-ui` et `trusted-worker` : module Node, panneaux HTML ou en composants rendus par un module JS) | parité de format | un runtime JS et une vue web dans Nyris |
| Workers en processus (JSON-RPC sur stdio, n'importe quel langage), panneaux en arbre de composants | natif | un hôte d'API, une surface de sécurité et des panneaux à concevoir sans un seul plugin qui en ait besoin |
| **Profils `data` et `declarative` seulement en J8** (décision) | thèmes, palettes, polices, raccourcis, commandes, serveurs MCP, skills : tout ce qui ne s'exécute pas dans Nyris | pas de panneau de plugin avant J12 |

Décision : **J8 livre le format, l'installation et les contributions sans code ; les contributions qui s'exécutent
partent en J12** — pourquoi : les panneaux HTML exigent la vue web de J12, et un hôte de workers se conçoit mieux avec
elle (mêmes permissions, mêmes panneaux) ; les seuls plugins qu'Orca livre au propriétaire sont des thèmes
(`bundled-plugins.json`). Le profil `process` est réservé dans le manifeste dès J8 (refusé à l'installation avec
« Plugins exécutables : J12 ») pour qu'aucun champ ne change de sens.

**Commandes d'interface depuis la CLI** (ouvrir un onglet, donner le focus) :

| | Pour | Contre |
|---|---|---|
| Écrire la disposition `ws:<id>` (`LayoutSet`, comme `nyris term new`) | aucun relais | la CLI doit connaître le JSON de chaque vue ; pas de focus de fenêtre ; conflits avec les écritures différées de l'app (J4c) |
| **Relais par le démon vers l'app** (Orca : renvoi au renderer, `renderer_unavailable` sans fenêtre) (décision) | l'app ouvre les vues par son propre code ; un seul chemin | rien sans fenêtre ouverte |

Décision : **relais `AppCommand`** ; `nyris term new` garde son chemin de J2a (un terminal existe sans l'app).

## 5. Conception

### 5.1 Vocabulaire

- **Sélecteur** : une façon de nommer un espace en ligne de commande (§5.3). **Appelant** : le processus qui lance
  `nyris` (humain dans un terminal, agent dans un terminal ou un chat).
- **Commande d'interface** : une action que seule l'app sait faire (onglet, focus) ; relayée par le démon.
- **Racine de skills** : un dossier où un agent lit des skills (`~/.claude/skills`, `~/.agents/skills`…). **Copie
  canonique** : le dossier d'une skill installée par Nyris dans `~/.agents/skills` ; les racines des autres agents en
  reçoivent un lien.
- **Serveur MCP** : une entrée de configuration d'un agent ; **portée** : utilisateur, locale (un dossier) ou dépôt
  (`.mcp.json`). Un même nom chez plusieurs agents forme une **ligne** de la page MCP.
- **Plugin** : un dossier avec un manifeste `nyris-plugin.json` ; **profil** : ce qu'il a le droit de faire
  (`data`, `declarative`, `process` réservé) ; **catalogue** : un dépôt git qui liste des plugins.

### 5.2 Socle de la CLI (l. 445, 449, 450, 495)

- **Forme.** `nyris <objet> <verbe>` comme aujourd'hui (`term`, `project`). Noms de Nyris, alias d'Orca pour la
  mémoire des doigts et des agents : `workspace` (alias `worktree`), `term` (alias `terminal`). Décision : **un seul
  nom par objet, le nom de l'interface** — pourquoi : J3 parle de `nyris worktree set`, J5 de `nyris workspace
  cleanup`, J3c de `nyris worktree new` ; « espace » est le mot de l'interface, et l'alias garde les deux usages.
- **`--json` global** (`#[arg(global = true)]` de clap), accepté partout ; les sorties JSON actuelles
  (`{"terminal_id": …}`, `{"project_id": …, "already_known": …}`) ne changent pas. Décision : **pas d'enveloppe
  `result`** (Orca l'a) — pourquoi : les sorties de J2a à J5 sont déjà des objets nus, et des scripts les lisent. Les
  commandes en flux (`search`, `agent wait --follow`) écrivent une ligne JSON par élément.
- **Erreurs.** Texte français sur stderr (existant). Avec `--json`, stderr reçoit
  `{"error": {"code": "workspace_ambiguous", "message": "…", "candidates": […]}}` ; stdout reste vide. Les codes sont
  ceux du démon (stables, J3 à J7), plus ceux de la CLI (`app_unavailable`, `selector_not_found`,
  `selector_ambiguous`, `confirmation_required`, `capability_missing`).
- **Codes de sortie.** Décision : **0 réussi, 1 échec, 2 usage (clap), 3 confirmation humaine requise, 124 délai
  dépassé** — pourquoi : clap sort déjà avec 2 sur une erreur d'arguments ; Orca rend 3 quand il faut une approbation
  (`cli-exit-code.ts`) ; 124 est le code de `timeout(1)`, là où Orca rend 2 pour `agent wait` (pris par clap ici).
- **`nyris hook`** reste hors de ce socle : sous-commande cachée qui lit ses arguments elle-même et sort toujours avec
  0 (J6 §5.3). Le test `hook_never_fails` de J6a est une condition d'acceptation de J8a : aucune option globale ajoutée
  ne doit le faire échouer.
- **Trouver le binaire.** Décision : **J8a pose `NYRIS_CLI` (chemin absolu de `nyris`) dans l'environnement des
  terminaux et des chats ; c'est la seule variable `NYRIS_*` que le démon ne retire pas de ses enfants** — pourquoi :
  `nyris` n'est pas dans le `PATH` avant l'installateur (J14) ; Orca exporte de même `ORCA_CLI_COMMAND` ; la règle de J6
  §5.3 et J7 §5.2 vise les variables qui désignent un terminal (hooks), et `NYRIS_CLI` n'en désigne aucun. La commande
  « Installer `nyris` dans le PATH » → J14.
- **Commandes destructives ou qui lancent du code tiers** (`workspace rm`, `workspace cleanup run`, `project rm`,
  `skills rm`, `skills install --force`, `mcp rm`, `plugin install`, `plugin uninstall`, `ports kill`, `agent launch
  --full-access`). Décision : **sur un terminal interactif,
  une question ; sinon `--yes` est exigé et son absence sort avec 3** (`confirmation_required`) — pourquoi : un agent
  qui appelle `nyris` n'a pas de terminal interactif ; c'est le geste de `claude plugin install` (« -y … required when
  stdin or stdout is not a TTY », `--help`). `project rm`, déjà livré sans question, la gagne sur un terminal.
- **Sortie lisible.** Couleurs seulement sur un terminal, jamais avec `NO_COLOR` ; texte de l'appelant échappé
  (`printable`, déjà là) ; dates locales.
- **`nyris open`** : lance l'app (`NYRIS_APP_BIN`, sinon `nyris-app` à côté de `nyris`, comme `daemon_binary` ; sous
  macOS, le paquet `Nyris.app` qui contient le binaire s'il y en a un, J6c) et attend sa connexion au démon (10 s au
  plus). Rien si elle est déjà connectée, sauf `--focus` qui met sa fenêtre devant.
- **`nyris status`** gagne `app` (connectée ou non) et `pty_host` (pid, version) ; `--json` ajoute ces clés.
- **`nyris diagnostics memory`** : mémoire du démon, du pty-host, de l'app (si connectée) et de chaque terminal
  (processus et enfants), lue par la sonde de J4d (élément Ressources). Texte ou JSON.
- **`nyris agent-context`** (Orca : `agent-context`, « machine-readable command schema »). Décision : **schéma tiré de
  l'arbre clap à l'exécution** (`Command::get_subcommands`, arguments, aides, alias), sans registre écrit à la main —
  pourquoi : Orca tient un registre à part (`src/cli/specs`, 461 chemins) qu'il doit garder d'accord avec le code ; clap
  porte déjà tout. Ajouts au schéma : `destructive`, `json` (sortie JSON disponible), `needs_app`. Purement local, sans
  démon. Un test fige la sortie (goldens).

### 5.3 Sélecteurs d'espace (l. 495)

Formes d'Orca (`workspace-selector.ts`) : `id:<uuid>`, `name:<nom affiché>`, `branch:<branche>`, `path:<chemin>`,
`pr:<n>` et `issue:<n>` (au lieu de l'`issue:` seul d'Orca : J5d range `linked_review` et `linked_issue` à part),
`active` (alias `current`). Une valeur nue est essayée comme `id`, puis `name`, puis `branch`.

- **`active`** : l'espace de l'appelant. Décision : **`NYRIS_WORKSPACE_ID` d'abord, puis le dossier courant** —
  pourquoi : J6a pose la variable dans chaque terminal ; J7 la retire des chats (J7 §5.2), où le dossier courant est
  celui de l'espace. Hors de tout espace : `selector_not_found` avec « Pas dans un espace Nyris : passez --workspace ».
  Orca ne regarde que le dossier courant.
- **Résolution côté démon** (`WorkspaceResolve { selector, cwd, caller_workspace_id }`) : une seule règle pour la CLI
  et les plugins ; plusieurs résultats donnent `selector_ambiguous` avec les candidats (id, nom, branche, projet).
  `path:` est rendu absolu par la CLI, puis comparé au dossier de chaque espace (le plus profond gagne).
- Options d'objet : `--workspace <sélecteur>` (alias `--worktree`), défaut `active` quand la commande en a besoin.
  Terminaux : identifiant ou `active` (`NYRIS_TERMINAL_ID`). Agents : identifiant de terminal, de chat ou de session
  (J6), ou `active`.

### 5.4 Relais des commandes d'interface

- `AppCommandSend { command, timeout_ms }` (CLI → démon) ; le démon pousse `AppCommand { id, command }` aux seuls clients
  de bureau qui annoncent `app.command.v1`, au plus récemment actif s'il y en a plusieurs ; l'app répond
  `AppCommandDone { id, ok, error }` ; le démon rend le résultat. Sans client : `app_unavailable`, « L'app Nyris n'est
  pas ouverte (nyris open) ». Délai 5 s par défaut.
- Commandes : ouvrir et activer un espace (`WorkspaceActivate` existe déjà côté démon ; le relais donne le focus),
  mettre une fenêtre devant, ouvrir une vue (`diff`, `stats`, `chat`, pages Skills et Plugins), activer, renommer ou
  fermer un onglet, scinder un panneau.
- Décision : **sans `--focus`, l'app ouvre l'onglet sans changer la vue de l'utilisateur** — pourquoi : règle d'Orca
  (`file.ts` : « without changing what you are looking at … agents should pass --focus only when the user asked ») ;
  un agent qui ouvre un diff ne doit pas voler l'écran.
- **Lectures sans l'app** : la liste des onglets vient des dispositions `ws:<id>` (`LayoutGet`) et celle des fenêtres
  du document `ui.windows` ; `windows/doc.rs` passe de l'app à `nyris-runtime` (J4c, « ce jour-là »), comme
  `layout.rs`.

### 5.5 Commandes (l. 451–453, 473–478, 480–482, 493 ; reports J3, J4, J5, J6, J7)

Chaque commande passe par une requête qui existe déjà, sauf les trois marquées « neuf ».

| Commande | Verbes | Requêtes |
|---|---|---|
| `workspace` (`worktree`) | `list`, `show`, `current`, `activate [--focus]`, `create` (branche, base, agent et invite de J6, `--wait`), `set` (`--name`, `--comment`, `--status`, `--unread/--read`, `--parent/--no-parent`), `rm [--yes]` | `ProjectList`, `WorkspaceCreate` et ses opérations, `WorkspaceUpdate`, `WorkspaceDeleteCheck`, `WorkspaceDelete`, relais |
| `workspace cleanup` | `preview`, `run [--yes]`, `report` | `CleanupPreview`, `CleanupRun` ; `CleanupPlan` gagne `last_run_at` et `next_run_at` (neuf, lus de `cleanup.state`, J5e) |
| `project` | `list`, `add`, `rm`, `import-orca` (existent), `show`, `set`, `hide`, `unhide`, `set-base-ref`, `search-refs`, `clone`, `create` | `ProjectUpdate`, `ProjectSettingsSet`, `RefSearch`, `ProjectClone`, `ProjectCreate` |
| `term` (`terminal`) | `new`, `list`, `send`, `read`, `kill` (existent), `show`, `wait --for exit\|idle`, `rename`, `split`, `focus` ; `new` gagne `--command`, `--title`, `--focus` | `TerminalList`, `TerminalProbe`, événements, `LayoutSet`, relais |
| `tab` | `list`, `focus`, `rename`, `close [--yes]` | dispositions, relais |
| `window` | `list`, `focus` | `ui.windows`, relais |
| `file` | `diff <chemin> [--staged]`, `open-changed [--mode diff]` (confirmation au-delà de 20, J5b) | `GitStatusGet`, relais |
| `ports` | `[--all]`, `kill <port> [--yes]` | `PortsList`, `PortKill` |
| `reference` | `list`, `add`, `remove`, `find <url\|#n\|!n>` | `WorkspaceUpdate` (`linked_review`, `linked_issue`, liens de J3d), `ReferenceFind` (neuf) |
| `note` | `list [--open]`, `reply <id> <texte>`, `resolve <id>` | `ReviewNoteList`, `ReviewNoteSet`, `ReviewNoteReply` (neuf) |
| `agent` | `launch`, `installed`, `models`, `list`, `show`, `read`, `send`, `wait`, `hooks status\|on\|off` | `TerminalCreate.agent`, `ChatCreate`, `AgentCatalogGet`, `AgentDetect`, `AgentStatesGet`, `ChatList`, `AgentSend`, `ChatSend`, `AgentIntegrationGet/Set` |
| `chat` | `list`, `rename`, `archive`, `unarchive` | `ChatList`, `ChatUpdate`, `ChatArchive` |
| `search` | `<texte> [--workspace] [--agent] [--since] [--limit]` | `ChatHistorySearch` (opération longue de J7f) |
| `account` | `list`, `add`, `select`, `rm [--yes]` | `AccountList`, `AccountAction` |

Précisions :
- **`file diff`** remplace le `nyris diff` annoncé par J5 §2 : c'est la forme d'Orca. `--mode edit|both` et `file open`
  → J9 (il faut l'éditeur).
- **`term wait`** : `exit` (code rendu) ou `idle` (invite du shell revenue, sonde `IDLE` de J6 ; agent au repos) ;
  `--timeout <s>` (défaut 60, 600 au plus), 124 au-delà.
- **`agent launch`** : `--agent`, `--prompt`, `--model`, `--effort`, `--surface terminal|chat`, `--focus`, comme Orca ;
  permission et accès complet suivent J6 décision 10 (`--full-access` exige `--yes`).
- **`agent send`** passe par `AgentSend` de J6e (attente du repos, livraison suivie) ou `ChatSend` de J7a ; `--untrusted`
  pose l'en-tête « Contenu non fiable » de J5. **`agent wait`** attend la fin du tour qui a pris le message, sur les
  événements `AgentChanged` (abonnement avant la lecture d'état, comme `status`), et rend `done`, `blocked` ou délai.
  Décision : **J8 porte `agent send|read|wait` et `agent-context` ; J10 garde l'expéditeur (« principals ») et la
  messagerie entre agents** — pourquoi : J6 §2 envoie `nyris agent …` en J8 ; les lignes 547 et 549 de J10 se cochent
  alors par J8, la 548 reste en J10.
- **`note reply`** (ajout de Nyris : Orca n'a pas de commande pour répondre à une note de diff) tient la promesse de
  J5 §5.8 (« les réponses d'un agent passent par la CLI ») : la réponse s'affiche sous la note avec son auteur
  (« Claude · terminal 2 », tiré de `NYRIS_TERMINAL_ID` et de l'état d'agent de J6) ; `note list --json` utilise le
  format de J5 (`File:`, `Line:`), dont la fonction vit déjà dans `nyris-runtime`.
- **`reference find`** (Orca : « Reads stored references only ») cherche les espaces dont `linked_review`,
  `linked_issue` ou un lien de « Détails » pointe sur l'URL, le `#n` ou le `!n` donnés ; il ne lit que la base.
- **`search`** : balayage de J7f, résultats au fil de l'eau, une ligne JSON par résultat. `--index-status` d'Orca est
  écarté : il n'y a pas d'index (J7 décision 5).

### 5.6 Skills : où elles vivent (l. 425, 426)

- **Racines lues**, par agent (Orca : `skill-discovery-sources.ts`, `skill-install-providers.ts` ; Codex :
  `host_roots.rs` ; Claude : documentation « skills ») :

  | Racine | Lue par | Portée |
  |---|---|---|
  | `~/.claude/skills`, `$CLAUDE_CONFIG_DIR/skills` de chaque compte (J6d) | Claude | utilisateur |
  | `<dossier>/.claude/skills` et ceux des parents jusqu'à la racine du dépôt | Claude | dépôt |
  | skills des plugins de Claude (`~/.claude/plugins/installed_plugins.json`, `<plugin>/skills`) | Claude | plugin, lecture seule |
  | `~/.agents/skills` | Codex, Gemini, Droid et d'autres (Orca) | utilisateur |
  | `$CODEX_HOME/skills` (déprécié par Codex, encore lu) | Codex | utilisateur |
  | `<dépôt>/.agents/skills`, `<dépôt>/.codex/skills` | Codex | dépôt |
  | racines d'Orca pour les 40 autres agents | eux | → J14 |

  Décision : **Claude et Codex en J8, les racines propres des autres agents en J14** — pourquoi : ce sont les agents du
  propriétaire (J6, J7) ; `~/.agents/skills`, lue par plusieurs autres, est couverte d'office.
- **Lecture** : `SKILL.md` de 64 Kio au plus (Orca), frontmatter YAML par `yaml-rust2` (`name`, `description`,
  `when_to_use`, `argument-hint`, `disable-model-invocation`, `user-invocable`) ; une skill illisible apparaît en
  « illisible » avec la raison, sans bloquer les autres. Liens symboliques suivis pour la lecture, jamais pour
  l'écriture hors de la racine.
- **Surveillance** : `notify` sur les racines utilisateur, relecture regroupée (500 ms) ; racines de dépôt lues à
  l'ouverture de la page ou à la demande. `SkillsChanged` prévient les clients.

### 5.7 Skills : installer, mettre à jour, supprimer (l. 425, 426, 454)

- **Copie canonique et liens.** Décision : **comme Orca, la skill est écrite une fois dans `~/.agents/skills/<nom>`
  (portée globale) ou `<espace>/.agents/skills/<nom>` (portée de l'espace, `--local`), puis un lien symbolique est posé
  dans la racine de chaque agent choisi qui ne lit pas la canonique** (Claude : `~/.claude/skills/<nom>` et la racine
  de chaque compte ; `.claude/skills/<nom>` pour `--local`, seulement si le dépôt a déjà `.claude/`, règle d'Orca) —
  pourquoi : une seule copie à mettre à jour ; Codex lit la canonique nativement. Windows : copie au lieu du lien
  (lien symbolique soumis au mode développeur), notée dans `skill_installs`.
- **Plan puis écriture** (Orca : `--dry-run` et « plan digest ; a real run plans again and writes only if the plan
  still matches ») : `SkillPlan` rend la liste des opérations (créer, lier, remplacer, sauter, sauvegarder) et une
  empreinte ; `SkillApply { digest }` refait le plan et n'écrit que s'il est identique, sinon `plan_changed`. L'écriture
  passe par un dossier voisin puis `rename` ; un lien existant qui pointe ailleurs n'est jamais remplacé sans
  `--force`.
- **Classification des copies** (Orca : `bundled-skill-classification.ts`) : pour les skills livrées par Nyris,
  `absente`, `à jour`, `ancienne` (empreinte d'une version livrée connue, `SKILL.md` seul), `modifiée`, `autre` ;
  empreinte SHA-256 du texte aux fins de ligne normalisées. Seules `ancienne` se mettent à jour en place ; `modifiée` et
  `autre` sont sautées, ou remplacées avec `--force` après sauvegarde dans `~/.agents/.nyris-skill-backups/<horodatage>`
  (chemin affiché). Décision : **une skill posée par Orca (dossier `orca-*` ou empreinte d'Orca) n'est jamais touchée**
  — pourquoi : même règle que les hooks d'Orca en J6 ; le propriétaire garde Orca à côté pendant la migration.
- **Sources** : skills livrées (embarquées dans `nyris-runtime`), dossier local, dépôt git (`git clone --depth 1
  --no-recurse-submodules` dans un dossier temporaire privé, `GIT_TERMINAL_PROMPT=0` ; dépôt privé = aides
  d'identification git de l'utilisateur, comme les catalogues d'Orca), plugin (§5.12). Une source git garde son URL et
  son commit dans `skill_installs` : « Mettre à jour » refait le clone et montre les fichiers changés avant d'écrire.
- **Contrôles d'une source** : `SKILL.md` présent et nom valide (`[a-z0-9-]`, 64 caractères), aucun lien qui sort du
  dossier, aucun fichier spécial, 10 Mio au plus ; les scripts (fichiers exécutables, `scripts/`) sont listés en
  « Cette skill contient des scripts que l'agent pourra lancer » dans l'aperçu.
- **Supprimer** : retire les liens posés par Nyris puis la copie canonique ; une skill que Nyris n'a pas posée se
  supprime seulement sur confirmation, avec sauvegarde. Les skills de plugin de Claude sont en lecture seule (« Gérée
  par le plugin <nom> de Claude Code »).
- **Fraîcheur** (Orca : badges et « nudge ») : une pastille « Mise à jour » sur les skills livrées `ancienne` et sur les
  sources git dont la branche a avancé (vérifiée à l'ouverture de la page, `git ls-remote`, au plus une fois par heure) ;
  réglage `skills.autoUpdateBundled` (actif) met à jour les copies livrées `ancienne` au démarrage du démon après une
  mise à jour de Nyris.
- **Exemples** (Orca : `SkillUsageExamplesSection`) : la fiche d'une skill livrée montre ses exemples d'invite ; celle
  d'une autre skill montre `when_to_use` et `argument-hint` de son frontmatter.

### 5.8 Skills livrées (l. 427, 421)

- **`nyris-cli`** : un `SKILL.md` court (description et déclencheurs comme `orca-cli`) qui dit à l'agent de prendre
  `$NYRIS_CLI` s'il est posé, sinon `nyris`, puis d'exécuter `<cli> skills get nyris-cli` pour lire le guide de la
  version installée. Décision : **le guide vit dans le binaire,
  la skill n'est qu'un renvoi** (Orca : « This discovery stub loads the version-matched guide ») — pourquoi : le
  guide suit toujours la CLI réellement installée, et la skill posée ne vieillit presque jamais. `nyris skills get
  <sujet> [--reference <nom>]` et `nyris skills list` sont locaux, sans démon. Un test vérifie que chaque commande citée
  par le guide existe dans l'arbre clap.
- **`nyris-theme`** (l. 421) : le guide donne le format `ThemeSet` de gpui-kit, l'exemple complet d'Atelier
  (`crates/nyris-ui/themes/atelier.json`), les jetons, la règle de contraste de J1 et le dossier `themes/` surveillé par
  l'app (J1 §5) ; il demande d'écrire un fichier par thème, clair et sombre.
- **`nyris-plugin`** (Orca : `plugin-authoring`) : format du manifeste, profils, `nyris plugin create|validate|dev
  load` (§5.13). Livrée par J8e, pas par J8c : elle cite des commandes qui n'existent qu'après J8e.
- **Guide tenu par chaque plan** : J8b écrit le guide `nyris-cli` et son test (chaque commande citée existe dans clap) ;
  J8c, J8d et J8e y ajoutent leurs commandes (`skills`, `mcp`, `plugin`), le test les couvre alors.
- **Les autres skills d'Orca** partent avec leur jalon : `orchestration`, `linear`, `jira` → J10 ;
  `per-workspace-env` → J11 ; `computer-use`, `emulator` → J12.

### 5.9 « Demander à un agent de faire un thème » (l. 421)

Commande de palette et bouton de Réglages > Apparence : un champ « Décrivez le thème » (« sombre, bleu nuit, accent
cuivre »), puis Nyris s'assure que `nyris-theme` est installée pour l'agent par défaut (plan de §5.7, sans question si
la skill est absente), ouvre un onglet de terminal **dans l'espace actif** avec pour dossier `<NYRIS_HOME>/themes`, et
lance l'agent par défaut (J6 `AgentLaunch`) avec l'invite « Utilise la skill nyris-theme pour créer un thème : <texte> ».
Quand un nouveau fichier apparaît dans `themes/`, l'app propose « Essayer le thème <nom> » (toast). Décision : **pas
de commande `nyris theme check`** — pourquoi : l'analyse des thèmes est celle de gpui-kit, liée à GPUI, que la CLI ne
tire pas ; l'app signale déjà un thème illisible (J1) et l'utilisateur le dit à l'agent.

### 5.10 Serveurs MCP : lire (l. 430, 432, 458)

- **Sources lues** :
  - Claude : `~/.claude.json` et celui de chaque compte (`$CLAUDE_CONFIG_DIR/.claude.json`, J6d), **en lecture
    seule**, clés `mcpServers` (portée utilisateur) et `projects.<dossier>.mcpServers` (portée locale) ; documentation
    « MCP installation scopes ». Plugins de Claude : leurs serveurs, en lecture seule.
  - Dépôt : `.mcp.json` à la racine de chaque espace (portée dépôt, fichier suivi par git).
  - Codex : `config/read` par le client `codex app-server` de J6b (même processus que les approbations de hooks),
    `mcp_servers.*` avec l'origine de chaque valeur (couche utilisateur ou projet), par `CODEX_HOME`.
- **Ce qui est gardé** : nom, transport (`stdio`, `http`, `sse`), commande et arguments, URL sans requête ni
  identifiants, **noms** des variables et des en-têtes, `enabled` (Codex), portée, origine. Décision : **aucune valeur
  de variable ni d'en-tête ne sort du lecteur** — pourquoi : J6 décision 18 (« souvent des clés en clair ») ; la page
  montre `GITHUB_TOKEN = •••`.
- **Ligne de la page** : un nom de serveur, ses agents (Claude, Codex) et ses portées ; deux définitions différentes
  sous le même nom sont signalées « Définitions différentes ».

### 5.11 Serveurs MCP : écrire, santé, connexion (l. 430, 432)

- **Écrire par le code de l'agent.** Décision : **Claude par `claude mcp add-json -s user|local <nom> -` (JSON sur
  stdin) et `claude mcp remove -s <portée> <nom>` ; Codex par `config/batchWrite` du serveur d'app, `keyPath:
  "mcp_servers"` et une valeur objet, `expectedVersion` (J6 §5.5), un conflit fait relire et recommencer une fois** —
  pourquoi : Nyris ne doit pas écrire `~/.claude.json` (J6 décision 6) ; `add-json` lit stdin (`--help` : « or - to read
  it from stdin »), donc rien ne passe par les arguments visibles dans `ps` ; `codex mcp add --env KEY=VALUE` mettrait la
  valeur en argument. Portée locale : `claude` lancé dans le dossier de l'espace. Une fois par compte
  (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`). Après écriture, Codex reçoit `config/mcpServer/reload`.
- **Secrets en références.** Décision : **le formulaire et le collage n'écrivent que des références : `${NOM}` chez
  Claude (développé dans `command`, `args`, `env`, `url`, `headers`, documentation), `env_vars = ["NOM"]`,
  `bearer_token_env_var` et `env_http_headers` chez Codex (aucun `${}` chez Codex, `mcp_types.rs`)** ; une valeur
  littérale collée devient une référence, avec « Posez NOM dans votre profil de shell » — pourquoi : la valeur vit
  dans l'environnement de connexion que J2 transmet aux terminaux ; Nyris n'a pas de coffre avant J14.
- **Ajout une fois** : « Ajouter un serveur » demande nom, transport, commande ou URL, variables (noms), agents
  (Claude, Codex, cochés s'ils sont installés) et portée (tous les projets, ou des projets choisis). Un serveur limité
  à un projet est écrit en portée locale de Claude dans chaque espace du projet, gardé dans `mcp_project_choices` et
  rejoué à la création d'un espace — un worktree par tâche rendrait sinon le choix inutile. Codex n'a pas de portée
  locale : un tel serveur n'est écrit que pour Claude, et la page le dit (« Codex : global seulement »). **Non
  vérifié** : que Claude range la portée locale par dossier de worktree plutôt que par checkout principal (fixé au plan
  sur un `HOME` de test) ; l'écriture de la couche projet de Codex (`.codex/config.toml`) par `config/batchWrite`.
- **Collage** (Orca : `mcp-server-paste.ts`) : une URL, une commande de lancement, un bloc `mcpServers` (JSON), ou
  des lignes `claude mcp add …` / `codex mcp add …` ; fonction pure dans `nyris-runtime`. Un collage qui ne nomme aucun
  serveur est refusé avec la raison.
- **Serveurs du dépôt et choix par projet** (l. 432) : une section « Du dépôt » liste les `.mcp.json` des projets avec
  leur état chez Claude (approuvé, refusé, en attente). Un interrupteur par projet écrit `enabledMcpjsonServers` ou
  `disabledMcpjsonServers` dans `.claude/settings.local.json` de chaque espace du projet, par l'écriture sûre de J6b
  (lien résolu, octets comparés, sauvegarde 0600) ; Claude écrit lui-même ce fichier quand on approuve dans son dialogue
  (documentation « settings-reference »). Le choix est gardé (`mcp_project_choices`) et rejoué à la création d'un
  espace (J3c). `.claude/settings.local.json` est ajouté à `info/exclude` du dépôt commun s'il n'est pas déjà ignoré.
  Décision : **Nyris n'écrit jamais `.mcp.json`** (Orca : « A repo's own file is shared with the team ») ; le refus
  l'emporte sur l'approbation chez Claude, donc couper suffit. Codex ne lit pas `.mcp.json`.
- **Santé.** Décision : **à la demande seulement, jamais sur une minuterie** — pourquoi : vérifier démarre le serveur
  (`claude mcp list --help` : les serveurs approuvés sont « health-checked » ; un serveur stdio est lancé). Selon le
  serveur :
  - présent chez Codex : `mcpServerStatus/list { serverName, detail: "toolsAndAuthOnly" }` (outils, `authStatus`) ;
  - stdio chez Claude seul : Nyris le lance par la supervision de J7a avec l'environnement de connexion et les
    références développées, envoie `initialize` puis `tools/list` par le pair JSON-lines de J7a, et l'arrête (délai
    10 s). Décision : **un serveur de `.mcp.json` n'est vérifié que s'il est approuvé dans un fichier de réglages non
    suivi par git, ou si le projet a répondu oui à la question de confiance de J7 §5.15 (`chat_trusted_at`) ; sinon
    « Approuvez d'abord ce serveur dans Claude »** — pourquoi : sa commande vient du dépôt, et Claude lui-même ne lance
    pas un serveur en attente d'approbation (« ⏸ Pending approval and not connected to », `claude mcp list --help`) ;
  - HTTP chez Claude seul : « Vérifier dans un terminal » ouvre un onglet avec `claude mcp get <nom>`. Nyris n'a pas de
    client HTTP.

  Résultat : « Répond · 12 outils », « Connexion requise », « Échec : <première ligne de stderr> ». **Non vérifié** : si
  `codex mcp list --json` démarre les serveurs ; Nyris ne l'appelle pas.
- **Connexion** (OAuth) : « Se connecter » ouvre un onglet de terminal avec `claude mcp login <nom>` ou `codex mcp
  login <nom>` (`--help` des deux), le compte choisi par `CLAUDE_CONFIG_DIR` ou `CODEX_HOME` (J6d) — le geste de la
  connexion des comptes de J6. Décision : **une connexion par agent et par compte** (Orca : une seule, par son relais)
  — pourquoi : chaque agent garde ses jetons ; Nyris n'en voit aucun.
- **Agents lancés par Nyris** : rien n'est injecté au lancement ; les chats ACP de J7 gardent `mcpServers: []`.
- **MCP servis par un serveur** (« MCP-served skills », l. 431) → J12 : listage HTTP et SSE, il faut la pile réseau.

### 5.12 Plugins : format et installation (l. 433, 434, 436, 439)

- **Manifeste `nyris-plugin.json`**, calqué sur le format 2 d'Orca (`plugin-manifest.md`) : `manifestVersion: 1`,
  `id` (kebab-case), `name`, `version` (semver `x.y.z`), `description`, `author`, `repository`, `license`, `engines.nyris`
  (`>=x.y.z`), `execution` (`data`, `declarative`, `process` réservé), `contributes`, `permissions`. Décision :
  **validation stricte, toute clé inconnue est refusée** (règle d'Orca : « an older Orca never silently ignores
  something a plugin relies on ») ; chemins relatifs, sans `..`, sans lien qui sort du dossier. La clé d'installation
  est `<éditeur>.<id>`, l'éditeur tiré du propriétaire du dépôt (`local` pour un dossier), comme Orca. Les plugins
  d'Orca (`orca-plugin.json`) ne sont pas lus : leurs jetons CSS ne sont pas ceux de Nyris.
- **Contributions** :

  | Point | Profil | Effet |
  |---|---|---|
  | `themes` | `data` | thèmes d'app au format `ThemeSet` de J1, chargés par l'app comme les thèmes utilisateur |
  | `terminalThemes` | `data` | palettes ANSI proposées à côté de One Dark et Tango (J2) |
  | `fonts` | `data` | familles ajoutées par `add_fonts` (J1), proposées dans les choix de police |
  | `keybindings` | `declarative` | raccourcis vers des commandes intégrées ou du plugin, sous le keymap de l'utilisateur (J1) |
  | `commands` | `declarative` | entrées de palette qui lancent une action intégrée (liste fermée, comme Orca) |
  | `skills` | `declarative` | dossiers de skills, installés par le plan du §5.7 (source `plugin`) |
  | `mcpServers` | `declarative` | serveurs proposés dans la page MCP sous « Des plugins », ajoutés seulement sur clic (§5.11) |

  Hors J8 : `panels`, `events`, `hooks`, `statusBarItems`, `settings` → J12 (§4) ; `languagePacks` → J14 (l'interface
  n'est qu'en français avant la sortie, architecture §18) ; `iconThemes`, `syntaxes`, `customEditors`, `newFiles` → J9 ;
  `vmRecipes` → J11.
- **Permissions** (Orca : `capabilities`, accordées à l'installation) : en J8, une seule a un effet, `mcp:offer` (un
  serveur MCP proposé peut lancer un programme) ; les skills contribuées sont montrées fichier par fichier. Décision :
  **revue à l'installation, et de nouveau à toute mise à jour qui demande plus** (Orca : « permissions review ») ; une
  mise à jour qui en demande plus reste en attente avec la pastille « Approbation requise ».
- **Installation** depuis un dossier, un dépôt git (`git clone --depth 1`, même garde qu'au §5.7) ou un catalogue :
  copie dans `<NYRIS_HOME>/plugins/<clé>/<version>`, validation, plan (contributions, permissions, conflits de nom de
  commande ou de raccourci), puis bascule atomique du lien `current`. La version précédente reste sur le disque.
- **Activer, désactiver, désinstaller** ; interrupteur global « Plugins » (Orca : `plugin system on|off`) qui coupe
  tout sans rien désinstaller.
- **Mises à jour automatiques et retour arrière.** Décision : **mise à jour automatique depuis le catalogue d'origine,
  active par défaut comme Orca, sauf si les permissions augmentent ; « Revenir à <version> » rebascule `current` sur la
  version gardée** — pourquoi : un thème cassé se répare d'un clic. Une seule version précédente est gardée.
- **Catalogues** (l. 436 ; Orca : un dépôt git avec `orca-catalog.json`) : un dépôt git avec `nyris-catalog.json` à sa
  racine (`plugins: [{ id, repository, ref, version, sha }]`), ajouté par URL et référence (branche ou commit),
  rafraîchi par `git fetch` à la demande et une fois par jour. Un catalogue privé passe par les aides d'identification
  git de l'utilisateur (« Keep tokens and passwords out of the URL », Orca) : une URL qui contient un mot de passe est
  refusée. Le catalogue officiel est le dossier `plugins/` du dépôt Nyris. Les catalogues gérés par une entreprise →
  **écartés** (un seul utilisateur, aucune politique d'organisation).
- **Plugins livrés** (l. 438 ; Orca : `bundled-plugins.json`) : « Thèmes VS Code par défaut » (Dark Modern, Light
  Modern) et « Thème GitHub » (Dark, Light), au profil `data`, convertis une fois au plan à partir des couleurs des
  thèmes MIT, sans convertisseur (celui des thèmes OpenVSX reste en J14, J2 §8). Installés désactivables, jamais
  désinstallables.

### 5.13 Outils de développement de plugins (l. 437, 459)

`nyris plugin create <id> [--profile data|declarative]` (dossier d'exemple), `validate <dossier>` (local, sans démon :
la validation est une fonction de `nyris-runtime` ; un plugin invalide sort avec 1 et `plugin_invalid`, 2 restant
l'erreur d'usage de clap), `inspect` (contributions et
permissions telles que Nyris les lit), `release-entry` (entrée de catalogue avec `sha`), `dev load <dossier>` (plugin
de développement, rechargé à chaque modification par `notify`), `dev reload`, `dev unload`. Décision : **`types`,
`test`, `shot`, `dev emit|hook|request`, `logs` et `restart` partent en J12 avec les workers** — pourquoi : ils ne
servent qu'aux plugins qui s'exécutent (types TypeScript de l'API, captures de panneau, événements, journaux de worker).

### 5.14 Pages, rail d'icônes (J4 §8)

- **Rail d'icônes** à gauche de la barre de projets (J4 §8 : ses destinations arrivent avec J8) : « Skills »,
  « Plugins ». Repli, réordonnancement et masquage d'une entrée au clic droit, comme la barre d'état de J4. Tâches (J10),
  Automatisations (J13) et Mobile (J11) s'y ajouteront.
- **Page Skills** (vue typée `skills` dans la feuille `view`) : liste virtualisée, une ligne par skill (nom,
  description, agents qui la lisent, portée, source, pastille de fraîcheur) ; filtres par agent, portée et source ;
  recherche ; fiche (frontmatter, fichiers, exemples, chemins) ; actions « Installer pour… », « Mettre à jour »,
  « Supprimer », « Ouvrir le dossier » ; « Ajouter une skill » (dossier ou dépôt git) avec l'aperçu du plan.
- **Page Plugins** (vue `plugins`) : onglets « Installés » et « Catalogue » ; carte (nom, version, éditeur, profil,
  contributions, permissions) ; « Installer », « Mettre à jour », « Revenir à… », « Désactiver », « Désinstaller » ;
  « Sources de catalogue… » ; dialogue de permissions qui montre la commande exacte de chaque serveur MCP proposé.
- **Réglages > Serveurs MCP** (Orca les met dans les réglages) : liste fusionnée du §5.10 avec, par ligne, une puce par
  agent (portée, état), santé, « Vérifier », « Se connecter », « Modifier », « Retirer » ; sections « Du dépôt » et
  « Des plugins » ; « Ajouter un serveur » et « Coller une configuration ».

### 5.15 Données (migration de J8, posée par J8a)

Décision : **une seule migration pour tout J8**, numéro suivant celle de J7 — pourquoi : plans parallèles (J5 décision
22, J6 décision 19, J7 décision 18).

| Table | Colonnes |
|---|---|
| `review_note_replies` | `id`, `note_id`, `author` (`agent:<terminal ou chat>`, `cli`), `text`, `at` |
| `skill_installs` | `name`, `scope` (`global`, `workspace`), `workspace_id?`, `source_kind` (`bundled`, `folder`, `git`, `plugin`), `source`, `rev?`, `digest`, `canonical_path`, `links` (JSON : racine, agent, compte, lien ou copie), `installed_at`, `updated_at` |
| `mcp_project_choices` | `project_id`, `server`, `enabled`, `at` |
| `plugins` | `key`, `version`, `previous_version?`, `source_kind`, `source`, `catalog_id?`, `enabled`, `dev`, `auto_update`, `granted` (JSON), `pending_version?`, `installed_at`, `updated_at` |
| `plugin_catalogs` | `id`, `url`, `ref`, `commit?`, `builtin`, `added_at`, `refreshed_at?` |

Réglages du démon (`plugins.enabled`, `plugins.autoUpdate`, `skills.autoUpdateBundled`) dans `daemon_settings` (J5a).
Aucun secret : les serveurs MCP restent chez les agents.

### 5.16 Protocole

Noms indicatifs ; numéros à la suite de J7f, arrêtés par plan.

| Plan | Requêtes | Réponses | Événements, champs |
|---|---|---|---|
| J8a (`app.command.v1`) | `AppCommandSend { command, timeout_ms }`, `AppCommandDone { id, ok, error }` (app → démon), `WorkspaceResolve { selector, cwd, caller_workspace_id }`, `DiagnosticsGet` | `AppCommandResult`, `WorkspaceResolved { workspace_id, candidates }`, `Diagnostics` | `AppCommand { id, command }` ; `Status.app_connected`, `Status.pty_host_pid`, `Status.pty_host_version` |
| J8b (`cli.v1`) | `ReviewNoteReply { note_id, text }`, `ReferenceFind { query, project_id? }` | `References` | `ReviewNote.replies` ; `CleanupPlan.last_run_at`, `.next_run_at` |
| J8c (`skills.v1`) | `SkillList { workspace_id? }`, `SkillPlan { op, skills, source, agents, scope, force }`, `SkillApply { digest }` | `Skills`, `SkillPlanResult { ops, digest }` | `SkillsChanged` |
| J8d (`mcp.v1`) | `McpList { workspace_id? }`, `McpPaste { text }`, `McpApply { server, agents, accounts, scope, workspace_ids }`, `McpRemove { name, agents, scope }`, `McpRepoChoice { project_id, server, enabled }`, `McpCheck { name, agent }` (opération longue) | `McpServers`, `McpPasteResult` | `McpChanged` |
| J8e (`plugin.v1`) | `PluginList`, `PluginPlan { source }`, `PluginInstall { digest, grant }`, `PluginUpdate`, `PluginRollback`, `PluginSetEnabled`, `PluginSystemSet`, `PluginUninstall`, `PluginCatalogEdit`, `PluginCatalogRefresh`, `PluginDevLoad { path }` | `Plugins`, `PluginPlanResult`, `PluginCatalog` | `PluginsChanged` |

- Écritures par la `WriteGate` de J3.
- **Codes d'erreur stables** : `app_unavailable`, `selector_not_found`, `selector_ambiguous`,
  `confirmation_required`, `note_not_found`, `skill_invalid`, `skill_conflict`, `skill_foreign`, `plan_changed`,
  `git_source_failed`, `mcp_paste_empty`, `mcp_agent_failed`, `mcp_config_conflict`, `mcp_check_failed`,
  `plugin_invalid`, `plugin_needs_newer_nyris`, `plugin_profile_unsupported`, `plugin_approval_required`,
  `plugin_conflict`, `catalog_failed`, `catalog_url_has_credentials`.

### 5.17 Clavier, commandes, menus

Décision : **aucun raccourci par défaut** — pourquoi : pages consultées rarement ; Orca n'en a pas pour elles ; le rail
et la palette suffisent. Commandes de palette : « Skills », « Plugins », « Serveurs MCP », « Ajouter une skill… »,
« Ajouter un serveur MCP… », « Coller une configuration MCP… », « Demander à un agent de faire un thème… »,
« Rafraîchir les catalogues de plugins ». Menu contextuel d'une note de diff : « Réponses (2) » déplie les réponses.

### 5.18 Apparence

Atelier : graphite `#0e0f11`, un seul accent ambre `#e0a458`, dense. L'ambre ne sert qu'au focus, à l'élément du rail
actif et à la pastille « Approbation requise » ; « Mise à jour » est en texte atténué avec une icône ; l'état ne passe
jamais par la seule couleur (icône, texte). Les lignes du rail ont 36 px, icônes Lucide. Les réponses d'agent sous une
note de diff sont en retrait de 18 px, préfixées de l'agent. Thèmes clair et sombre recalculés par `NyrisTokens` (J1) ;
les thèmes de plugin passent par le même calcul.

### 5.19 Budgets

| Mesure | Budget |
|---|---|
| `nyris` commande de lecture (connexion, requête, sortie) | ≤ 50 ms p50 sur un démon chaud |
| `nyris skills get`, `nyris agent-context` (sans démon) | ≤ 20 ms |
| Découverte des skills, 500 skills | ≤ 150 ms ; l'app reste fluide |
| Page MCP (fichiers lus + `config/read` de Codex) | ≤ 1 s, serveur d'app de Codex démarré compris ; délai dur 10 s |
| Santé d'un serveur | délai dur 10 s |
| Activation d'un thème de plugin | ≤ 100 ms |
| Installation d'un plugin depuis un dossier | ≤ 1 s |

### 5.20 Accessibilité

- Rail : éléments nommés (« Skills », « Plugins, 1 mise à jour ») ; focus visible en ambre ; tout au clavier.
- Pages : listes avec `aria_active_descendant` ; ligne « nyris-cli, Claude et Codex, globale, à jour ».
- Dialogue de permissions lisible au lecteur d'écran, commande exacte comprise ; bouton par défaut « Annuler ».
- Santé MCP annoncée une fois dans une région vivante (« github : répond, 12 outils »).
- CLI : aucune information portée par la seule couleur ; `--json` pour les outils.

## 6. Tests

- **Fonctions pures** (`nyris-runtime`) :
  - sélecteurs : chaque forme, valeur nue, `active` par variable puis par dossier, espace le plus profond, ambiguïté ;
  - codes de sortie : usage 2, confirmation 3, délai 124 ; `nyris hook` toujours 0 (test de J6a gardé) ;
  - `agent-context` : goldens de l'arbre clap ; guide `nyris-cli` : chaque commande citée existe ;
  - frontmatter de skill : champs, YAML cassé, 64 Kio, nom invalide ;
  - classification des copies livrées : fins de ligne CRLF, `ancienne`, `modifiée`, `autre`, dossier d'Orca ;
  - plan de skills : empreinte stable, plan changé, lien existant ailleurs, Windows en copie ;
  - collage MCP : URL, commande, bloc `mcpServers`, `claude mcp add` avec `-e`, `codex mcp add --env`, valeur littérale
    changée en référence ; aucun secret dans la sortie ;
  - manifeste de plugin : clé inconnue, `..`, lien sortant, profil `process` refusé, `engines.nyris` trop récent ;
  - catalogue : URL avec mot de passe refusée, entrée sans `sha`.
- **Intégration démon** (faux agents en script, `HOME`, `CLAUDE_CONFIG_DIR` et `CODEX_HOME` temporaires) :
  - `app_command_relay` : client de bureau factice qui répond ; sans client, `app_unavailable` ;
  - `skills_install_links` : canonique et liens dans deux comptes Claude ; mise à jour d'une `ancienne` ; `modifiée`
    sautée ; `--force` sauvegarde ; dossier `orca-*` jamais touché ;
  - `skills_git_source` : dépôt git local cloné, mise à jour qui montre les fichiers changés ;
  - `mcp_claude_add_json` : faux `claude` qui enregistre ses arguments et son stdin ; aucune valeur dans `argv` ;
  - `mcp_codex_batch_write` : faux serveur d'app ; `expectedVersion`, conflit puis nouvel essai ;
  - `mcp_repo_choice` : `.claude/settings.local.json` écrit par l'écrivain de J6b, rejoué à la création d'un espace,
    `info/exclude` complété ;
  - `mcp_stdio_check` : faux serveur MCP stdio (`initialize`, `tools/list`) ; délai dépassé ;
  - `mcp_check_refuses_untrusted_repo` : serveur de `.mcp.json` d'un dépôt ni approuvé ni de confiance → refus, aucun
    processus lancé ;
  - `plugin_install_rollback` : installation d'un dossier, mise à jour, retour arrière ; mise à jour à permissions
    augmentées mise en attente ;
  - `plugin_catalog_git` : catalogue local, rafraîchissement, installation par catalogue.
- **CLI** (`assert_cmd`, comme `tests/{cli,term,project}.rs`) : chaque commande du §5.5 en texte et en JSON sur un
  démon de test ; destructive sans `--yes` hors terminal → 3 ; `term wait --for exit` ; `note reply` visible dans
  `note list --json`.
- **App** (fenêtres headless de gpui-kit) : rail au clavier, page Skills filtrée, dialogue d'installation avec plan,
  dialogue de permissions, thème de plugin appliqué, `AppCommand` qui ouvre un diff sans voler le focus.

### Vérification manuelle : non vérifiée, à faire par le propriétaire

Mac AZERTY, `NYRIS_HOME`, `HOME` de test, `CLAUDE_CONFIG_DIR` et `CODEX_HOME` temporaires (un compte de test connecté
dans chacun), jamais les vrais dossiers de configuration ; Nyris lancé depuis `target/Nyris.app` (J6c).
- Un Claude dans un terminal Nyris reçoit « liste les espaces et ouvre le diff de README.md » : il trouve la skill
  `nyris-cli`, lit le guide, ouvre l'onglet sans voler le focus.
- Skills : installer `nyris-cli` pour Claude et Codex ; `/skills` de Claude et `$nyris-cli` de Codex la voient.
- MCP : ajouter un serveur stdio pour Claude et Codex ; `claude mcp list` et `codex mcp list` le montrent ; couper un
  serveur `.mcp.json` pour un projet ; « Se connecter » à un serveur HTTP de test.
- Plugins : installer le plugin GitHub, l'activer, revenir en arrière ; ajouter un catalogue git local.
- « Demander à un agent de faire un thème » de bout en bout.
- VoiceOver sur le rail, les pages et le dialogue de permissions.

## 7. Découpage en plans (décision)

Ordre : **J8a → (J8b ∥ J8c) → (J8d ∥ J8e)**, 56 tâches. Les numéros de protocole et de migration suivent J7f. Chaque
plan se livre seul, coche ses lignes de `docs/features.md`, crédite Orca et se relit tâche par tâche puis en entier.
Au plus deux agents lourds sur la machine ; deux plans parallèles ont chacun un seul agent lourd (règle de J5). **À la
fusion de deux plans parallèles** : les deux ajoutent leurs blocs à `cli.proto` ou `extend.proto` (numéros disjoints,
arrêtés à chaque contrat), des sous-commandes à `crates/nyris-cli/src/main.rs` et des entrées à `commands.rs` ; le
second fusionné garde les lignes des deux et additionne les comptes (règle de J6).

- **J8a — Socle de la CLI et relais d'interface** (10 tâches) :
  1. contrat `cli.proto` (blocs J8a), capacité `app.command.v1`, codes d'erreur, champs de `Status` — seule ;
  2. migration de J8 (toutes les tables) ;
  3. sélecteurs dans `nyris-runtime`, `WorkspaceResolve` côté démon ;
  4. options globales : `--json` global, erreurs JSON, codes de sortie, confirmation et `--yes` ; `hook_never_fails`
     gardé vert ;
  5. relais `AppCommand` côté démon (client le plus récemment actif, délai, `app_unavailable`) ;
  6. app : exécuteur des commandes d'interface ; `windows/doc.rs` déplacé dans `nyris-runtime` ;
  7. `nyris open`, `nyris status` enrichi, `NYRIS_CLI` dans les terminaux et les chats ;
  8. `nyris agent-context` tiré de clap, goldens ;
  9. `nyris diagnostics memory` (`DiagnosticsGet`) ;
  10. bout en bout, notices, `features.md`.

  **Voies** : 1–2 d'abord ; puis démon (3, 5, 9) ∥ CLI (4, 7, 8) ∥ app (6 sur faux démon) ; 10. **Livré** : `nyris
  open`, `nyris status --json`, sélecteurs et erreurs stables ; un relais qui ouvre un espace dans l'app.
- **J8b — Commandes** (13 tâches) :
  1. contrat `cli.v1` (`ReviewNoteReply`, `ReferenceFind`, champs de `ReviewNote` et `CleanupPlan`) ;
  2. `workspace` (`worktree`) : `list`, `show`, `current`, `activate`, `create`, `set`, `rm` ;
  3. `workspace cleanup preview|run|report` ;
  4. `project` : `show`, `set`, `hide`, `unhide`, `set-base-ref`, `search-refs`, `clone`, `create` ;
  5. `term` (`terminal`) : `show`, `wait`, `rename`, `split`, `focus`, options de `new` ;
  6. `tab`, `window` ;
  7. `file diff`, `file open-changed`, `ports` ;
  8. `reference list|add|remove|find` ;
  9. `note list|reply|resolve` (démon, CLI, réponses affichées sous la note dans le diff de J5b) ;
  10. `agent launch|installed|models|list|show|read|send|wait`, `agent hooks status|on|off` ;
  11. `chat list|rename|archive|unarchive`, `search`, `account list|add|select|rm` ;
  12. guide `nyris-cli` et `nyris skills get|list` (locaux), test guide ↔ clap ;
  13. bout en bout, `features.md`.

  **Voies** : CLI (2–8, 10–12) et démon (1, 9) ; un seul agent lourd, J8c à côté.
- **J8c — Skills et rail** (11 tâches) :
  1. contrat `skills.v1` ;
  2. découverte : racines de Claude (comptes compris), `~/.agents/skills`, Codex, dépôt, plugins de Claude ; frontmatter ;
     `notify` ;
  3. classification des copies livrées, empreintes des versions ;
  4. plan et écriture : canonique, liens, `--local`, sauvegardes, `--force`, copie sous Windows, empreinte du plan ;
  5. sources dossier et git, mise à jour d'une source git, suppression ;
  6. skills livrées (`nyris-cli`, `nyris-theme`), mise à jour au démarrage ; `nyris skills installed|install|update|rm`
     et leur part du guide `nyris-cli` ;
  7. app : rail d'icônes ;
  8. app : page Skills (liste, filtres, fiche, fraîcheur, exemples) ;
  9. app : dialogue « Ajouter une skill » et « Installer pour… » avec aperçu du plan ;
  10. « Demander à un agent de faire un thème… », toast « Essayer le thème » ;
  11. accessibilité, bout en bout, `features.md`.

  **Voies** : démon (1–6) puis app (7–10) ; 11. Un seul agent lourd, J8b à côté.
- **J8d — Serveurs MCP** (10 tâches) :
  1. contrat `mcp.v1` ;
  2. lecteurs : `~/.claude.json` et ceux des comptes (lecture seule, noms seulement), `.mcp.json`, Codex par
     `config/read`, plugins de Claude ;
  3. collage (fonction pure), secrets changés en références ;
  4. écriture chez Claude (`add-json` sur stdin, `remove`, portées, comptes) ;
  5. écriture chez Codex (`config/batchWrite`, `expectedVersion`, `config/mcpServer/reload`) ;
  6. serveurs du dépôt : état, choix par projet, `.claude/settings.local.json`, rejeu à la création d'un espace,
     `info/exclude` ;
  7. santé à la demande (Codex, stdio par le pair de J7a, terminal pour HTTP) et connexion dans un terminal ;
  8. app : Réglages > Serveurs MCP ;
  9. `nyris mcp list|add|rm|check` et leur part du guide `nyris-cli` ;
  10. bout en bout, `features.md`.

  **Voies** : démon (1–7) puis app (8) et CLI (9) ; 10. Un seul agent lourd, J8e à côté.
- **J8e — Plugins** (12 tâches) :
  1. contrat `plugin.v1` ;
  2. manifeste et validation (fonction pure, profils, `process` réservé) ;
  3. installation dossier et git, versions, bascule `current`, retour arrière ;
  4. catalogues git (ajout, retrait, rafraîchissement, catalogue officiel) ;
  5. permissions, activation, interrupteur global, mises à jour automatiques ;
  6. contributions `data` : thèmes d'app, palettes de terminal, polices ;
  7. contributions `declarative` : commandes, raccourcis, skills (plan de J8c) ;
  8. contribution `mcpServers` (section « Des plugins » de la page MCP) — **après la fusion de J8d** ;
  9. plugins livrés (thèmes VS Code par défaut, GitHub) ;
  10. app : page Plugins, dialogue de permissions, sources de catalogue ;
  11. skill livrée `nyris-plugin`, part du guide `nyris-cli` ; CLI `nyris plugin create|validate|inspect|release-entry|list|install|update|uninstall|enable|disable|rollback|
      open|catalog add|list|rm|system on|off|dev load|reload|unload` ;
  12. bout en bout, `features.md`.

  **Voies** : démon (1–5, 7) puis app (6, 10) ; CLI (11) ; 8 attend J8d ; tout le reste se livre sans lui. Un seul agent
  lourd, J8d à côté. **À la fusion de J8d et J8e** : J8e fusionne en second.

J8 n'est fini qu'après les cinq plans.

## 8. Backlog : ce que J8 déplace

Numéros de `docs/features.md` sur `j3-projets`.

**Reportés de J1** : l. 421 « Demander à un agent de faire un thème » → J8c ; « publier un thème » reste en J14 (J1 §8).

**Orca : skills, MCP, plugins** :
- l. 425 page Skills → J8c. l. 426 transactions d'installation multi-agents → J8c ; envoi vers un hôte distant
  (« runtime upload ») → **J11**.
- l. 427 skills livrées : `orca-cli` → `nyris-cli` (J8b, J8c), `plugin-authoring` → `nyris-plugin` (J8e) ;
  `orchestration`, `linear`, `jira` → **J10** ; `per-workspace-env` → **J11** ; `computer-use`, `emulator` → **J12**.
- l. 428 partage par lien non répertorié (`[cloud]`) → **écarté** (architecture §18 : pas de backend).
- l. 429 partage de skills privées entre hôtes → **J11**.
- l. 430 serveurs MCP → J8d, sans liste propre (§4) ; « une connexion » devient une par agent.
- l. 431 skills servies par MCP (HTTP, SSE) → **J12** (pile réseau).
- l. 432 `.mcp.json` et choix par dépôt → J8d (Claude ; Codex ne lit pas `.mcp.json`).
- l. 433 système de plugins → J8e (catalogue, dossier, git, permissions, activation, mises à jour, retour arrière).
- l. 434 contributions : thèmes, polices, commandes, raccourcis → J8e ; panneaux, événements, hooks → **J12** ;
  paquets de langue → **J14** ; éditeurs personnalisés, coloration, nouveaux fichiers → **J9** ; recettes de VM →
  **J11**.
- l. 435 cadres isolés et API d'hôte → **J12** (vue web).
- l. 436 catalogues personnalisés et privés → J8e ; gérés par une entreprise → **écartés**.
- l. 437 outils de développement : `create`, `validate`, `inspect`, `dev load|reload|unload` → J8e ; `check` → `validate`
  ; `types`, `test`, `shot`, `dev watch|emit|hook|request` → **J12** (workers).
- l. 438 plugins livrés → J8e.
- l. 439 thèmes d'app et de terminal → J8e ; thèmes d'icônes → **J9** (l'explorateur).

**Orca : CLI** :
- l. 445 `open | status` → J8a. l. 446 `serve` et service → **J11**. l. 447 `pair` → **J11**.
- l. 448 `auth` (`[cloud]`) → **écarté**. l. 449 `diagnostics memory` → J8a. l. 450 `agent-context` → J8a.
- l. 451 `reference` → J8b. l. 452 `search` → J8b (`--index-status` écarté). l. 453 `account` → J8b.
- l. 454 `skills installed|list|get|install|update` → J8b (`get`, `list`), J8c (le reste) ; `share` → **écarté**.
- l. 455 `artifacts` (`[cloud]`) → **écarté** (architecture §18). l. 456 `host` → **J11**. l. 457 `environment` →
  **J11**.
- l. 458 `mcp list` → J8d (`list`, `add`, `rm`, `check`) ; `connect`, `env`, `exec` → **écartés** (ils servent le relais
  d'Orca, que Nyris n'a pas).
- l. 459 `plugin …` → J8e (§5.13 pour la part reportée en J12).
- l. 460 `vm recipe doctor | vm env doctor` → **J11**.
- l. 461 `automations` → **J13**. l. 462 `webhooks` (`[cloud]`) → **J13**, qui tranche le `[cloud]`.
- l. 463–467 `bot …` → **J13**. l. 468 `slack` → **J13**. l. 469–472 `google`, `gmail`, `calendar`, `drive`, `docs`,
  `sheets`, `contacts` → **J13**.
- l. 473 `project list|setup-existing-folder|setup-clone|setup-create` → J8b (`list`, `add`, `clone`, `create`) ;
  configurations par hôte (`setups`, `setup-update`, `setup-delete`) → **J11**.
- l. 474 `repo …` → J8b, sous `nyris project`.
- l. 475 `worktree list|show|activate|current|create|set|rm` → J8b (`nyris workspace`, alias `worktree`) ; `ps` →
  **J10** (l. 546).
- l. 476 `ports` → J8b. l. 477 `workspace cleanup` → J8b.
- l. 478 `agent …` et `agent hooks on|off|status` → J8b ; `prepare-codex` → **écarté** : l'approbation des hooks de
  Codex se fait par `codex app-server` à l'activation (J6 §5.5).
- l. 479 `claude-teams` → **J10** (J6 §8).
- l. 480 `chat rename` → J8b (avec `list`, `archive`, `unarchive`).
- l. 481 `file diff`, `open-changed --mode diff` → J8b ; `file open`, `--mode edit|both` → **J9**.
- l. 482 `terminal …` (`[~]`, J2a a livré `new|list|send|read|kill`) → J8b pour le reste ; `set-pane-title` fondu dans
  `rename`, `switch` dans `focus`, `create` dans `new`, `close` dans `kill`.
- l. 483 `terminal-daemon status` → `nyris status` (J8a) ; `restart` → **J14** (mises à jour : redémarrer le pty-host
  tue tous les terminaux ; J6 décision 24 en a besoin après une mise à jour du pty-host).
- l. 484 `orchestration` → **J10**. l. 485 `computer` → **J12**. l. 486 `linear`, l. 487 `jira` → **J10** (page
  Tâches). l. 488 `emulator` → **J12**.
- l. 489 `tab …` d'Orca, qui désigne les **onglets du navigateur** (`src/cli/browser`), et `tab profile`,
  `extension` → **J12** sous `nyris browser …` ; `nyris tab` désigne en J8 les onglets de Nyris (J4 §8).
- l. 490, 491 commandes de page du navigateur → **J12**.
- l. 492 `profile state` → **J14** (réglages). l. 493 `window list|focus` → J8b. l. 494 `speech` → **J14** (dictée,
  J6 §8).
- l. 495 `--json` et sélecteurs → J8a ; `--environment`, `--pairing-code` → **J11**.

**Reports entrants** (hors des lignes de J8) :
- **J3 §8** : note d'espace écrite par les agents → J8b (`workspace set --comment`) ; `nyris workspace cleanup` → J8b ;
  `nyris ports` → J8b ; recherche de références par URL ou clé → J8b (`reference find`). **J3c** : `nyris worktree
  new|rm` → J8b (`workspace create|rm`).
- **J4 §8** : rail d'icônes → J8c (Skills, Plugins) ; sorte d'onglet et panneaux de plugin → **J12** (§4) ; `nyris tab
  …` et `nyris window list|focus` → J8b ; `windows/doc.rs` dans `nyris-runtime` → J8a.
- **J5 §8** : `nyris diff` → J8b sous la forme `nyris file diff` ; `nyris file open-changed` → J8b ; réponses d'agent
  aux notes → J8b (`note reply`, ajout de Nyris) ; `nyris reference` → J8b ; `nyris ports`, `nyris workspace cleanup` →
  J8b ; panneaux de plugin dans la barre de droite → **J12**.
- **J6 §2, §8** : `nyris agent …` → J8b ; notes publiées par les agents → J8b.
- **J7 §2, §8** : `nyris search` et `nyris chat …` → J8b.
- **J10** : l. 547 (`agent send|read|wait`) et l. 549 (`agent-context`) se cochent par J8b et J8a ; l. 546 (`worktree
  ps`) et l. 548 (expéditeurs) restent en J10.

### Écarts relevés dans les specs précédentes (à corriger dans leurs plans, non touchés ici)

- **Noms de la CLI** : J3 écrit `nyris worktree set --comment`, J3c `nyris worktree new|rm`, J5 `nyris diff` et
  `nyris workspace cleanup`. J8 retient `nyris workspace` (alias `worktree`) et `nyris file diff` ; les plans qui citent
  les anciens noms n'ont rien à changer, l'alias les couvre, sauf `nyris diff` qui n'existera pas.
- **`orca tab` est le navigateur** : J4 §8 envoie `nyris tab …` en J8 en le lisant comme les onglets de l'app ; les
  deux sens sont séparés (§8, l. 489).
- **Lignes en double dans J10** (l. 547, 549) : voir ci-dessus ; J10 ne les refait pas.
- **`NYRIS_CLI`** : J6 §5.3 et J7 §5.2 retirent toutes les variables `NYRIS_*` des enfants du démon ; J8a y fait une
  exception pour `NYRIS_CLI` (§5.2). Le test `chat_children_env` de J7 doit l'accepter.

Précaution, pas un écart (aucune spec ni aucun plan ne l'emploie aujourd'hui) : `codex -c` est marqué « Deprecated.
Override a legacy configuration key » par `codex --help` 0.179.0 ; les plans à venir ne s'en servent pas pour lancer
un agent ou un chat.

## 9. Décisions prises par Claude (à relire)

Chaque décision porte son coût si elle est fausse.

1. Décision : **les agents se servent de Nyris par la CLI et une skill `nyris-cli`, pas par un serveur MCP** —
   pourquoi : choix d'Orca, déjà dans les habitudes des agents du propriétaire ; rien à déclarer par agent. *Coût* :
   l'agent doit lire le guide avant sa première commande.
2. Décision : **la skill `nyris-cli` n'est qu'un renvoi vers `nyris skills get nyris-cli`, guide embarqué dans le
   binaire** — pourquoi : le guide suit la CLI installée (Orca). *Coût* : une commande de plus par session d'agent.
3. Décision : **un nom par objet (`workspace`, `term`), alias d'Orca (`worktree`, `terminal`), sélecteurs d'Orca avec
   `pr:` et `issue:` séparés ; `active` = `NYRIS_WORKSPACE_ID` puis dossier courant** — pourquoi : un mot de
   l'interface, la mémoire d'Orca gardée ; J6a pose la variable, J7 la retire des chats. *Coût* : deux noms pour une
   même commande dans l'aide.
4. Décision : **`--json` global sans enveloppe, erreurs JSON sur stderr, codes 0, 1, 2, 3, 124** — pourquoi : sorties de
   J2a à J5 inchangées ; 2 est pris par clap. *Coût* : scripts écrits pour Orca à adapter (`.result`, code 2).
5. Décision : **commandes destructives : question sur un terminal, `--yes` exigé sinon (sortie 3)** — pourquoi : geste de
   `claude plugin install -y` ; un agent doit l'écrire. *Coût* : un mot de plus dans les scripts ; `project rm` gagne
   une question.
6. Décision : **commandes d'interface relayées par le démon à l'app, sans voler le focus sans `--focus`** — pourquoi :
   l'app ouvre ses vues par son code ; règle d'Orca. *Coût* : rien sans app ouverte (`app_unavailable`).
7. Décision : **`agent-context` tiré de l'arbre clap** — pourquoi : un seul endroit à tenir. *Coût* : les notes et
   exemples d'Orca n'y sont pas ; elles vivent dans le guide.
8. Décision : **skills : copie canonique dans `~/.agents/skills`, liens vers les racines de Claude et de chaque compte,
   plan à empreinte, mise à jour en place seulement d'une copie intacte, sauvegarde avant `--force`, rien d'Orca touché**
   — pourquoi : modèle d'Orca, Codex lit la canonique ; J6 ne touche jamais à ce qu'Orca a posé. *Coût* : copies sous
   Windows ; un lien cassé si l'utilisateur déplace `~/.agents`.
9. Décision : **racines de Claude et de Codex en J8, celles des 40 autres agents en J14** — pourquoi : agents du
   propriétaire. *Coût* : une skill d'un autre agent n'apparaît que si elle est dans `~/.agents/skills`.
10. Décision : **MCP sans liste propre : la configuration de chaque agent est la source, Nyris l'écrit par le code de
    l'agent (`claude mcp add-json` sur stdin, `config/batchWrite` de Codex), jamais `~/.claude.json` lui-même** —
    pourquoi : marche pour un `claude` tapé à la main ; J6 décision 6. *Coût* : un processus d'agent par écriture ;
    deux formats à lire.
11. Décision : **aucun secret chez Nyris : références `${NOM}` (Claude) et `env_vars` / `bearer_token_env_var`
    (Codex), valeurs dans le profil du shell ; connexion OAuth dans un terminal, une par agent et par compte** —
    pourquoi : J6 décision 18, pas de coffre avant J14, pas de client HTTP. *Coût* : l'utilisateur pose ses variables
    lui-même ; plusieurs connexions au même serveur.
12. Décision : **santé MCP à la demande seulement ; Codex par `mcpServerStatus/list`, stdio par le pair de J7a, HTTP de
    Claude dans un terminal** — pourquoi : vérifier lance le serveur ; aucun client HTTP. *Coût* : pas d'état « en
    panne » sans clic ; un serveur HTTP de Claude seul se vérifie hors de la page.
13. Décision : **`.mcp.json` jamais écrit ; le choix par projet passe par `disabledMcpjsonServers` dans
    `.claude/settings.local.json` de chaque espace, rejoué à la création, fichier exclu de git** — pourquoi : fichier de
    l'équipe (Orca) ; le refus l'emporte chez Claude. *Coût* : un fichier local de plus par espace ; Codex non concerné.
14. Décision : **plugins aux profils `data` et `declarative` en J8 ; workers, événements, hooks, panneaux et cadres
    HTML en J12 ; profil `process` réservé** — pourquoi : pas de JS ni de vue web avant J12 ; les seuls plugins qu'Orca
    livre sont des thèmes. *Coût* : pas de panneau de plugin dans la barre de droite avant J12 (promis par J4 et J5 pour
    J8).
15. Décision : **manifeste `nyris-plugin.json` calqué sur le format 2 d'Orca, validation stricte ; les plugins d'Orca
    ne sont pas lus** — pourquoi : leurs thèmes sont des jetons CSS ; un champ inconnu ne doit pas être ignoré. *Coût* :
    le catalogue d'Orca ne sert pas.
16. Décision : **catalogues = dépôts git par la CLI `git`, mise à jour automatique sauf permissions augmentées, une
    version précédente gardée pour revenir** — pourquoi : forme d'Orca, sans client HTTP ni backend. *Coût* : un clone
    par plugin ; une seule version de retour.
17. Décision : **thèmes livrés VS Code et GitHub convertis une fois au plan, sans convertisseur** — pourquoi : le
    convertisseur des thèmes OpenVSX est en J14 (J2 §8). *Coût* : conversion à la main, à refaire si les thèmes
    d'origine changent.
18. Décision : **rail d'icônes en J8 avec Skills et Plugins ; serveurs MCP dans les réglages ; aucun raccourci par
    défaut** — pourquoi : comme Orca ; pages rares. *Coût* : un rail à deux entrées jusqu'à J10.
19. Décision : **une seule migration pour J8, posée par J8a ; numéros à la suite de J7f** — pourquoi : plans
    parallèles ; plans J7 pas encore écrits. *Coût* : tables créées avant leur plan.
20. Décision : **découpage J8a → (J8b ∥ J8c) → (J8d ∥ J8e)**, 56 tâches — pourquoi : J8a pose le socle commun ; les
    commandes et les skills ne se touchent qu'au `main.rs` de la CLI ; MCP et plugins ne se touchent qu'à la
    contribution `mcpServers`, placée après la fusion de J8d. *Coût* : J8e attend J8d pour une tâche.
21. Décision : **reports** : orchestration, Linear, Jira, `claude-teams`, `worktree ps` en J10 ; serveur, appairage,
    hôtes, environnements, VM, envoi de skills entre hôtes en J11 ; navigateur, computer use, émulateur, panneaux et
    workers de plugin, skills servies par MCP en J12 ; bots, automatisations, Slack, Google, webhooks en J13 ; langues,
    dictée, profils de réglages, redémarrage du pty-host, `nyris` dans le PATH en J14 ; `file open` et thèmes d'icônes en J9 ; `auth`,
    `artifacts`, `skills share`, relais MCP d'Orca, catalogues d'entreprise écartés — pourquoi : chacun dépend de son
    jalon, ou d'un backend que Nyris n'a pas (§8). *Coût* : ces lignes attendent.
