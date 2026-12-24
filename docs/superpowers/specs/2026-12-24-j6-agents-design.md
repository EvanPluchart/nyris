# J6 — Agents (Claude, Codex…) et limites d'usage : conception

Date : 2026-12-24. Spec parente : `2026-12-17-nyris-architecture-design.md` (§7 données, §12 signature, §14 statut des
agents, §18 tri du backlog, §19 bis reprise). Specs voisines : `2026-12-18-j1-design.md` (jetons d'agent : travaille,
attend ta réponse, terminé, au repos, relancé), `2026-12-18-j2-terminal-design.md` (§5.4 relance des agents, §8 invite
d'agent et sonnerie), `2026-12-21-j3-projets-sidebar-design.md` (§5.5 non-lu sur sonnerie, §8 reports vers J6, décision
11), `2026-12-24-j4-onglets-splits-fenetres-design.md` (§5.6 titre automatique, §5.8 titre de fenêtre, §5.12 barre
d'état, §5.13 `defaultTabs`, §8 reports vers J6), `2026-12-24-j5-git-design.md` (§5.8 envoi au terminal, §5.14
vérifications et création de PR, §5.15 `issueCommand`, §8 reports vers J6). Plans lus pour les numéros et le cadre :
`2026-12-24-j4{a,b,c,d}-*.md`, `2026-12-24-j5{a,b,c,d}-*.md` et `2026-12-24-j5e-entretien.md` (en-têtes des numéros,
tables de reports). Code lu sur `j3-projets` : `nyris-daemon/src/terminals/{mod,osc,restore,shell}.rs`,
`nyris-daemon/src/projects/{activity,trust,runner,orca_import,mod}.rs`, `nyris-daemon/src/private.rs`,
`nyris-daemon/migrations/000{6,7}_*.sql`, `nyris-pty-host/src/{process_inspect,process_tree}.rs`,
`proto/nyris/v1/{daemon,terminal,pty_host,worktree}.proto`, `nyris-cli/src/main.rs`,
`nyris-app/src/{sidebar/view.rs,terminal/quick_commands.rs,terminal/keys.rs,keymap/defaults.rs}`,
`nyris-ui/src/tokens.rs`. Orca lu au commit `aa011193` (MIT) : `src/main/agent-hooks/README.md` et
`installation/scripts/hook-post-command.ts`, `src/main/claude/hooks/{hook-settings,claude-managed-hook-events,
statusline-install}.ts`, `src/shared/agent-launch/catalog/{tui-agent-config,tui-agent-config-types}.ts`,
`src/shared/agent-launch/startup/{agent-resume-argv,agent-resume-launch-command}.ts`,
`src/shared/agent-session/lifecycle/agent-session-resume.ts`, `src/shared/agent-status/contracts/agent-status-types.ts`,
`src/shared/agent-status/presentation/agent-list-status.ts`, `src/shared/program-status/{protocol,query-responder}.ts`,
`src/shared/agent-usage/rate-limits/claude-statusline-rate-limits.ts`, `src/main/rate-limits/` (liste et
`service-live-usage.ts`, `providers/codex/codex-rpc-rate-limit-probe.ts`), `src/main/codex/trust/` (liste),
`src/main/pi/managed-extensions/titlebar-extension-service.ts`, `src/shared/source-control/ai/generation/
{commit-message-agent-specs-primary,commit-message-prompt}.ts`, `src/shared/source-control/ai/settings/
auto-rename-branch-from-work-settings.ts`, `src/shared/notifications/notification-settings-defaults.ts`,
`src/main/power/macos-system-sleep-assertion.ts`, `src/shared/settings/default-global-settings.ts` (clés d'agent),
`src/shared/terminal/quick-commands/terminal-quick-command-types.ts`, `src/shared/workspace-setup/orca-yaml.ts`,
`src/shared/keybindings/definitions-core-{1,2}.ts`, `docs/site/content/docs/review/attribution.mdx`. gpui 0.3.0
(Apache-2.0) lu pour `show_system_notification` (`gpui_platform_macos/src/system_notifications.rs`) ; gpui-component
1.0.0 pour `chart::BarChart`. CLI installées consultées par leur seul `--help` (`claude`, `claude auth`, `claude agents`,
`codex`, `codex resume`, `codex exec`, `codex login`) ; aucune commande réseau, aucune lecture d'identifiants ni de
données d'usage. Formats des hooks, du `statusLine` et du serveur d'app de Codex lus dans la documentation publique
(code.claude.com/docs : hooks, statusline, settings, permissions ; github.com/openai/codex : `codex-rs/hooks/src/
schema.rs`, `app-server-protocol/…/v2/account.rs`, `HookMetadata.ts`, `tui/src/hooks_rpc.rs`). T3Code n'est pas dans
`.refs/` : ses lignes sont conçues depuis le backlog seul, sans comportement inventé. Aucun code GPL lu (crates
`terminal`, `terminal_view`, `settings`, `workspace`, `pane`, `git`, `git_ui` et crates d'agent de Zed, Kitty, Ghostty).

**Mode de décision.** Le propriétaire est absent et a délégué toutes les décisions de J6. Elles sont tranchées depuis
ses habitudes et en choisissant entre Orca, T3Code, Claude Code et Codex. Ses habitudes : Orca tous les jours, un
worktree par tâche, Claude Code et Codex tapés à la main dans des terminaux, beaucoup d'agents en parallèle, Mac
AZERTY. `claude`, `codex`, `omp`, `gemini` et `opencode` sont installés sur sa machine. Orca y a très probablement
déjà posé ses hooks dans les configurations globales de Claude et de Codex. Chaque choix est écrit « Décision : … —
pourquoi » et relevé au §9 avec son coût en cas d'erreur. Le dépôt est public : aucun chemin, compte ni réglage du
propriétaire n'apparaît ici.

## 1. Intention

- **Savoir ce que fait chaque agent sans regarder son terminal.** Travaille, attend une permission ou une réponse, a
  fini, au repos : sur l'onglet, la carte de l'espace, le titre de fenêtre, la section Agents et ⌘J. Une notification
  système quand un agent finit ou a besoin de vous, et que vous regardez ailleurs.
- **Ne jamais perdre une session.** Après un redémarrage, chaque agent repart sur sa session (`claude --resume <id>`,
  `codex resume <id>`, omp), sans clic, et l'interface dit qu'il a été relancé.
- **Lancer un agent comme dans Orca** : nouvel onglet d'agent, nouvel espace avec un agent et une invite, commande
  rapide d'invite, avec modèle, effort et permission.
- **Voir ses limites d'usage.** Pourcentage utilisé et remise à zéro pour Claude et Codex, compte par compte, dans la
  barre d'état ; statistiques de jetons et de coût tirées des transcriptions locales.
- **Faire travailler les agents sur la revue** (reports de J5) : message de commit, titre et corps de PR, nom de
  branche ; notes, vérifications en échec et conflits envoyés à un agent avec suivi de livraison ; lignes écrites par
  un agent marquées dans le diff ; guide de lecture d'une PR.
- **Rien de dangereux par surprise.** Nyris ne lit aucun identifiant d'agent, ne casse aucune configuration d'agent
  ni les hooks d'Orca, et n'injecte aucun texte d'hébergeur dans un agent sans l'encadrer.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs.** À la fin de J6 :
1. un **catalogue** des 47 agents d'Orca (détection, lancement, mode d'invite, reprise), activer ou désactiver un
   agent, agent par défaut, surcharges par agent (commande, arguments) ;
2. un **état par terminal** (`idle`, `working`, `blocked`, `done`, `error`) tiré, par ordre de priorité, des hooks,
   du protocole OSC 7501, du titre et du processus au premier plan ;
3. les **intégrations** Claude Code et Codex (hooks globaux, à interrupteur, coexistant avec ceux d'Orca) et omp
   (extension), qui donnent l'identifiant de session ;
4. la **reprise** : sessions gardées par le démon, agents relancés au redémarrage, badge « relancé » ;
5. le **lancement** : ⌘⌥T, dialogue « Nouvel agent », agent et invite dans « Nouvel espace », commandes rapides
   d'invite, agent dans `issueCommand`, `wait-for-setup` ;
6. l'**attention** : pastilles d'onglet et de carte, `◌` dans le titre de fenêtre, section Agents, « a besoin de
   vous » en tête de ⌘J, non-lu à la fin d'un agent, sourdine par espace ;
7. les **notifications système** (agent fini, agent bloqué, vérifications en échec, sonnerie en option), supprimées
   quand le terminal est sous les yeux, badge du Dock en option, machine gardée éveillée en option ;
8. les **limites** Claude (par le `statusLine`) et Codex (par son serveur d'app) dans la barre d'état et sa
   fenêtre de détail, minuteur du cache d'invite ;
9. les **comptes** Claude et Codex multiples (dossiers de configuration isolés, connexion dans un terminal, choix du
   compte par défaut, pause) ;
10. les **statistiques** de jetons et de coût par jour, par modèle et par session, depuis les transcriptions locales ;
11. les **reports de J5** : génération de texte, cible « agent » et livraison, attribution par ligne, guides de revue,
    renommage de branche d'après le premier travail, panneau Sessions dans la barre de droite ;
12. tout le reste des lignes 244 à 357 de `docs/features.md` et des reports vers J6, ou déplacé avec sa raison (§8).

**Non-objectifs** :
- mode chat, `stream-json`, ACP, serveur d'app de Codex par terminal, SDK d'agent → J7 ;
- intégrations dédiées (hooks, ACP, transcriptions) des 44 autres agents → J14 ; en J6 ils ont le lancement et l'état
  par OSC 7501, titre et processus ;
- équipes d'agents Claude dans des splits, orchestration → J10 ;
- hibernation des agents → J11 (avec le déchargement côté démon de J4 §5.12) ;
- dictée vocale, animal animé, icône de barre des menus → J14 ;
- usages et comptes des autres fournisseurs → J14 ;
- CLI `nyris agent …` → J8 (seule la sous-commande cachée `nyris hook` arrive en J6).

**Anti-objectifs** :
- un identifiant d'agent (jeton OAuth, `auth.json`, trousseau) lu, copié ou journalisé par Nyris ;
- une configuration d'agent cassée : écrire dans `~/.claude/settings.json` ou `~/.codex/hooks.json` sans relire,
  fusionner, sauvegarder et écrire atomiquement ; toucher une entrée qu'on n'a pas posée ;
- un hook d'Orca retiré, remplacé ou neutralisé ;
- un hook de Nyris qui ralentit, bloque ou fait échouer un agent lancé hors de Nyris ;
- un `statusLine` de l'utilisateur qui disparaît ;
- un texte d'hébergeur (journal de CI, commentaire) envoyé à un agent sans l'en-tête « Contenu non fiable » de J5 ;
- une commande de reprise construite depuis une donnée non validée (identifiant de session, dossier) ;
- un agent lancé avec ses permissions levées sans que l'utilisateur l'ait choisi ;
- du code ou une invite écrits en clair en base pour l'attribution ou la livraison ;
- un appel à un point d'accès non documenté qui demande un identifiant d'agent ;
- du code GPL lu ou repris.

## 3. Contraintes

- **Numéros du protocole.** Les plans J5 laissent libres `Request` 85, `Response` 44, `Event` 14, `Workspace` 41,
  `Project` 14, `WorkspaceUpdate` 14, `WorkspaceCreate` 13 (`worktree.proto`), `TerminalCreate` 10, `TerminalInfo`
  12, `Status` 9, `OperationResult` 8, `Probe` 2, `InspectOk` 3 (`pty_host.proto`), migration `0011` (en-têtes des
  plans J5d et J5e : J5e finit à `Request` 84, `Response` 43, `Event` 13, `Workspace` 40, sans migration ; `0010` est à
  J5d). J6 prend :

  | Message | J6 prend |
  |---|---|
  | `Request` (oneof) | 85–100 (§5.18, répartis par plan) |
  | `Response` (oneof) | 44–51 |
  | `Event` (oneof) | 14–15 |
  | `Workspace` / `WorkspaceUpdate` | 41 / 14 (`muted`) |
  | `WorkspaceCreate` | 13 (`agent`) |
  | `TerminalCreate` / `TerminalInfo` | 10 (`agent`) / 12 (`agent`) |
  | `OperationResult` | 8 (`generated`) |
  | `Probe` (`terminal.proto`) / `InspectOk` (`pty_host.proto`) | 2 (`command`) / 3 (`name`) |
  | `Project`, `Status`, `ProjectSnapshot` | aucun |
  | Migration | `0011` (J6a, toutes les tables de J6) |

  Si un plan J5 prend l'un de ces numéros à sa fusion, J6a renumérote à la valeur libre suivante avant son contrat ;
  rien de J6 n'est publié entre-temps.
- **Protocole additif**, nouveau fichier `proto/nyris/v1/agent.proto` (feuille sans import) importé par `daemon.proto`,
  `terminal.proto` et `worktree.proto`. Trois capacités :
  - `agent.v1` : catalogue, états, hooks, intégrations, lancement, reprise, attention (J6a, J6b, J6c) ;
  - `agent.usage.v1` : limites, comptes, statistiques (J6d) ;
  - `agent.assist.v1` : génération, envoi à un agent, sessions, attribution (J6e).

  Un client sans ces capacités ne voit rien de nouveau. Une app J6 face à un démon plus ancien masque pastilles,
  section Agents et éléments d'usage, avec le toast « Démon trop ancien » de J4 §5.3.
- **Taille de trame : 16 Mio.** Un hook de Claude peut porter un fichier entier (`Write`) : `nyris hook` réduit
  l'événement avant l'envoi (§5.3), plafonné à 64 Kio.
- **Pas de serveur HTTP, pas de client HTTP** (J5 §3). Les hooks passent par la socket locale du démon via la CLI ;
  les limites passent par `statusLine` (local) et par `codex app-server` (la CLI de Codex fait l'appel réseau).
- **Dépendances.** Aucun crate nouveau. On active ou on importe ce qui est déjà dans l'arbre : `objc2-app-kit`
  (badge du Dock, déjà tiré par `gpui_platform_macos`), `chart` de gpui-component (statistiques), `uuid` (déjà là,
  identifiants de session de Claude), `sha2` (déjà là, empreintes de lignes).
- **Notifications système.** `cx.show_system_notification` (gpui 0.3.0) passe par `UNUserNotificationCenter`, qui
  abandonne hors d'un paquet `.app` ; gpui ne fait alors rien et l'écrit au journal (`system_notifications.rs`).
  Nyris tourne aujourd'hui en binaire nu (aucun paquet avant J14). Voir §5.8.
- **Licences.** Les valeurs et règles d'Orca sont créditées dans `THIRD_PARTY_NOTICES.md` : catalogue, événements de
  hooks, correspondances d'états, arguments de reprise, budgets de génération (200 000 octets de diff), réglages par
  défaut des notifications, arguments de `caffeinate`, règle de renommage de branche. Le texte de l'extension omp est
  écrit pour Nyris d'après le gestionnaire d'Orca. Les CLI d'agents ne sont jamais embarquées (recherche de pile, «
  never bundle ») : Nyris lance ce que l'utilisateur a installé.
- **Machine du propriétaire.** macOS 27, AZERTY. Le scan des statistiques tourne en file `background` (J5a), à faible
  priorité ; au plus un `codex app-server` vivant pour les limites.

## 4. Approches considérées

**Source de l'état d'un agent** :

| Source | Ce qu'elle donne | Limites |
|---|---|---|
| **Hooks** de la CLI (Orca, architecture §14) | état, identifiant de session, transcription, dossier, permission, effort, outil, invite | à installer dans la config globale ; Claude les retient tant que le dossier n'est pas approuvé ; Codex tant que le hook n'est pas approuvé |
| **OSC 7501** (Program Status Protocol) | état, motif du blocage (`permission`, `question`, `auth`), une ligne, progression | ni session, ni invite ; Claude ne l'envoie qu'à un terminal qui répond à la sonde `OSC 7501 ; ?` ; envoyé par Claude, Codex, Grok, pi, omp, Kimi (tableau d'Orca du 2026-11-17) |
| **Titre** (OSC 0/2) | glyphe d'activité de Claude (`✳`, `⠂`) | Claude le retire dès qu'on répond à la sonde 7501 ; fragile |
| **Processus au premier plan** | quel agent tourne | ni état, ni session |

Décision : **les quatre, dans cet ordre de priorité, comme Orca** — les hooks gagnent ; OSC 7501 comble là où ils se
taisent (hooks coupés, non installés, agent sans intégration, hook muet depuis 2 min sur un état que le programme a
quitté) ; le titre sert aux agents qui n'ont ni l'un ni l'autre ; le processus nomme l'agent — pourquoi : c'est la
règle éprouvée d'Orca (`hook-precedence.ts`), et OSC 7501 seul ne donne pas l'identifiant de session dont la reprise a
besoin.

**Transport des hooks** :

| | Forme | Pour | Contre |
|---|---|---|---|
| A. Serveur HTTP local, `curl` (Orca) | jeton en variable d'environnement | rien à compiler côté agent | un serveur HTTP dans le démon, un fichier de config `curl` par panneau pour garder le jeton hors d'`argv` |
| **B. Sous-commande cachée `nyris hook`** (décision) | lit l'événement sur stdin, parle à la socket du démon avec le jeton local, repli sur un dossier d'attente | aucun serveur nouveau, socket déjà privée (0700), jeton déjà géré par la CLI, réduit l'événement avant l'envoi | un lancement de binaire par événement (~5 ms) |
| C. Dossier d'attente seul | le démon surveille un dossier | aucun lancement réseau | latence de la veille de fichiers, nettoyage |

B est retenue, avec C comme repli quand le démon ne répond pas en 300 ms (architecture §14 le prévoit).

**Où installer les hooks** :

| | Pour | Contre |
|---|---|---|
| **Configuration globale** (`~/.claude/settings.json`, `$CODEX_HOME/hooks.json`), entrées inertes hors de Nyris (décision, comme Orca) | couvre `claude` tapé à la main, l'habitude du propriétaire | modifie un fichier de l'utilisateur |
| `claude --settings <json>` à chaque lancement | rien d'écrit | ne couvre que les agents lancés par Nyris ; Codex n'a pas d'équivalent |
| Faux `claude` en tête du `PATH` des terminaux | rien d'écrit | casse `which`, les gestionnaires de versions et les mises à jour de la CLI |

**Limites d'usage** :

| Fournisseur | Voie documentée | Voie non documentée (Orca) |
|---|---|---|
| Claude | `rate_limits` du JSON de `statusLine` (Claude ≥ 2.1.80 : `five_hour`, `seven_day`, `used_percentage`, `resets_at`), vivant, gratuit, abonnés Pro/Max/Ultra seulement | `api.anthropic.com/api/oauth/usage` avec le jeton OAuth lu dans le trousseau |
| Codex | `account/rateLimits/read` de `codex app-server` (`usedPercent`, `windowDurationMins`, `resetsAt`, crédits) ; `token_count` des transcriptions | `chatgpt.com/backend-api/wham` |

Décision : **les voies documentées en J6** ; l'appel OAuth de Claude est reporté en J14 — pourquoi : il faut lire le
jeton de Claude dans le trousseau, et le démon non signé redemanderait l'accès à chaque reconstruction (J5 §4) ; la
règle de l'architecture §18 (« les cases `[undocumented]` sont faites ») est tenue en J14 avec la signature. Codex :
`codex app-server` interroge le même service que `wham`, la CLI gardant son jeton ; la ligne 312 est donc faite.

## 5. Conception

### 5.1 Vocabulaire

- **Agent** : une CLI du catalogue (`claude`, `codex`, `omp`…). **Session** : une conversation d'un agent, avec son
  identifiant chez le fournisseur. **Terminal d'agent** : un terminal où un agent est reconnu au premier plan.
- **États** (vocabulaire d'OSC 7501, que les hooks rejoignent) : `idle` (au repos), `working` (travaille), `blocked`
  (a besoin de vous : `permission`, `question`, `auth`), `done` (a fini, pas encore vu), `error` (tour en échec).
  L'architecture §14 disait `waiting` : c'est `blocked{question}`.
- **A besoin de vous** : `blocked`, ou `done` non vu. **Relancé** : terminal dont l'agent a été repris par Nyris
  après un redémarrage, jusqu'à ce que l'utilisateur le regarde.
- **Intégration** : ce que Nyris pose dans la configuration d'un agent (hooks, `statusLine`, extension).

### 5.2 Catalogue, détection, surcharges

- **Catalogue** (Orca : `tui-agent-config.ts`, 47 entrées) recopié en table Rust dans `nyris-runtime` (le démon et
  l'app la partagent) : identifiant, nom affiché, commande de détection et alias, commande de lancement, processus
  attendu, mode d'invite (`argv`, `flag-prompt`, `stdin-after-start`…), séparateur `--`, arguments de reprise, de
  modèle et d'effort. Les champs d'Orca propres à Windows, à WSL ou au collage d'Electron ne sont pas repris.
  - Décision : **pas de `--prefill` pour Claude** — pourquoi : Orca s'en sert (`draftPromptFlag`), mais `claude --help`
    ne le montre pas ; l'invite passe par `argv` après `--`, comme Orca le fait déjà au lancement.
- **Détection** (`AgentDetect`) : chaque commande cherchée dans le `PATH` de l'environnement de connexion du démon
  (J2, `login_env.rs`), sans lancer le binaire (ni `--version` ni `--help` : certaines CLI font un appel réseau au
  démarrage). Relancée à la connexion d'un client, au plus toutes les 5 min quand l'app reprend le focus, et sur «
  Redétecter » (Orca : revalidation en arrière-plan). WSL → J14, hôtes distants → J11.
- **Réglages** (`settings.json` de l'app, lus par le démon via la requête de lancement) : `agents.default` (défaut :
  `claude` s'il est installé, sinon le premier installé, comme `defaultTuiAgent` d'Orca), `agents.disabled` (défaut
  : les agents qu'Orca désactive), `agents.<id>.command` et `agents.<id>.args`. Décision : **pas de variables
  d'environnement par agent en J6** — pourquoi : elles portent souvent une clé d'API, et `settings.json` est en clair ;
  elles viendront avec le stockage sûr de J14.
- **Processus au premier plan.** Le pty-host connaît le groupe au premier plan (`foreground_pgrp`) ; J6a ajoute son
  nom (`InspectOk.name` : `proc_name` sous macOS, `/proc/<pid>/comm` sous Linux, rien sous Windows en J6). La sonde de
  J2c1 le rend (`Probe.command`) : la confirmation de fermeture de J4a peut enfin dire « claude travaille ».

### 5.3 Identité des terminaux et `nyris hook`

- **Environnement de chaque terminal** (chemin `command` de `terminals/mod.rs` et `restore.rs`, pas seulement les
  scripts de `runner.rs`) :
  - `NYRIS_TERMINAL_ID` : identifiant du terminal (stable à travers un redémarrage, J2) ;
  - `NYRIS_AGENT_TOKEN` : 128 bits aléatoires, renouvelés à chaque lancement du shell du terminal ;
  - `NYRIS_HOOK` : chemin absolu du binaire `nyris` livré avec le démon ;
  - `NYRIS_WORKSPACE_ID` comme les scripts.

  Décision : **un jeton par terminal, en plus de la socket privée** — pourquoi : un processus qui a hérité d'un vieil
  environnement (agent lancé avant un redémarrage, sous-processus d'un autre terminal) ne peut pas attribuer ses
  événements au mauvais terminal ; le démon garde l'empreinte SHA-256 du jeton par terminal (`terminals.agent_token_hash`,
  migration `0011`) et rejette tout événement dont le jeton n'est pas celui du shell vivant. L'empreinte en base fait
  survivre l'acceptation à un redémarrage du démon seul (le pty-host et les agents vivent, J2), dossier d'attente compris.
- **`nyris hook <agent> [statusline]`** (sous-commande cachée de la CLI) :
  1. sort aussitôt avec 0 si `NYRIS_TERMINAL_ID` est vide (agent lancé hors de Nyris) ;
  2. lit l'événement JSON sur stdin (8 Mio au plus) et le **réduit** : nom de l'événement, `session_id`,
     `transcript_path`, `cwd`, `permission_mode`, `effort.level`, `model`, `source`, `notification_type`, `message`
     (512 caractères), `session_title`, `tool_name`, l'empreinte des 200 premiers caractères de l'invite (livraison,
     §5.13), le titre tiré de l'invite (48 caractères, §5.6), et pour un outil d'écriture les empreintes des lignes
     ajoutées (§5.14). Ni l'invite, ni le code ne quittent le processus du hook ;
  3. ajoute `stamp_ms` (horloge au lancement du hook), `CLAUDE_CONFIG_DIR` ou `CODEX_HOME` s'ils sont posés ;
  4. envoie `AgentHookEvent` par la socket avec le jeton local de la CLI (jamais en argument), délai 300 ms ;
  5. sinon ajoute la ligne à `$NYRIS_HOME/agents/spool/<terminal>.jsonl` (0600, 1 Mio au plus par terminal), que le
     démon vide à son démarrage ;
  6. sort toujours avec 0 et n'écrit rien sur stdout (une sortie de hook peut être lue par l'agent comme une
     décision).
- **Ordre.** Décision : **hooks synchrones, `PreToolUse` et `PostToolUse` asynchrones** (`async: true` de Claude,
  `async` de Codex) ; le démon applique les événements d'une session par `stamp_ms` croissant et ignore un événement
  d'outil arrivé après un `Stop` du même tour — pourquoi : les deux événements d'outil tombent à chaque appel d'outil
  et ne doivent pas ralentir l'agent ; les autres portent les transitions et doivent arriver dans l'ordre. `async` est
  documenté pour Claude ; sa prise en charge par Codex est **à vérifier au plan** (sinon ces deux hooks restent
  synchrones chez Codex, coût ~5 ms par outil). Délai de
  chaque hook : 5 s (le hook finit en moins de 20 ms).

### 5.4 États

Le démon tient un `AgentState` par terminal (`TerminalInfo.agent`, champ 12) : agent, état, motif, une ligne
(`msg` d'OSC 7501 ou message de notification), session, titre, `resumed_at`, `seen`, source de l'état, compte
d'agents secondaires. Il publie `AgentChanged { terminal_ids }` (événement 14), regroupé toutes les 100 ms.

**Hooks → états** (Orca : `server-claude-status-rules.ts`, ramené à cinq états) :

| Événement (Claude ; Codex a les mêmes noms) | État |
|---|---|
| `SessionStart` | `idle` ; enregistre la session (`source` : `startup`, `resume`, `clear`, `compact`, `fork`) |
| `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `SubagentStart` | `working` |
| `PermissionRequest`, `Notification{permission_prompt}`, `Elicitation` | `blocked{permission}` ou `{question}` |
| `Notification{idle_prompt}` | `done` s'il n'est pas vu, sinon `idle` |
| `Stop`, `PostCompact` (Orca : un `/compact` manuel peut omettre `Stop`) | `done` |
| `StopFailure` | `error` |
| `SessionEnd` | `idle`, session close |

- **OSC 7501** (Orca : `program-status/protocol.ts`) : le scanner OSC du démon (`terminals/osc.rs`, qui lit déjà OSC 7
  et 133) lit aussi `7501`. À la sonde `OSC 7501 ; ?`, le démon écrit dans le PTY la réponse d'Orca
  (`ESC]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth ESC\`, sans espace ; `ESC` =
  0x1b, `ESC\` = ST), jamais pendant
  le rejeu d'une restauration. Les rapports (`state`, `kind`, `progress`, `app`, `msg`) suivent les bornes d'Orca
  (4 096 octets, `msg` décodé ≤ 2 048, contrôles C0 refusés). `app=claude-code` → `claude`, comme
  `APP_TO_AGENT_TYPE`. Décision : **Nyris répond à la sonde** — pourquoi : c'est le seul repli qui donne
  `blocked{permission}` quand les hooks sont coupés ; Claude retire alors son glyphe du titre, ce qui ne gêne pas
  puisque la source titre ne sert qu'à défaut.
- **OSC 9 et 777** (reportés de J3) : `OSC 9 ; <texte>` (hors `9;4` de progression) et `OSC 777 ; notify ; <titre> ;
  <texte>` deviennent une notification du terminal (§5.8), bornée à 256 caractères.
- **Titre** : pour un agent sans hook ni 7501, un titre qui commence par un glyphe tournant (`⠁`–`⣿`) = `working`, `✳`
  = `idle` (Orca : `agent-title-status.ts`). Règles fixes dans le catalogue. Décision : **pas de fichier de règles
  téléchargé** (Orca met à jour ses règles par le réseau) — pourquoi : elles arrivent avec les mises à jour de Nyris ;
  la surcharge locale (`agent-state-rules.json`) va en J14 avec les réglages.
- **Fin** : quand l'invite du shell revient (OSC 133 A) ou que le processus de l'agent n'est plus au premier plan,
  l'état disparaît ; un `done` non vu reste affiché sur l'onglet jusqu'à ce qu'il soit vu.
- **Vu** : un `done` devient `idle` quand un client montre le terminal à l'écran (onglet actif d'une fenêtre au
  premier plan) ; l'app l'annonce par `AgentSeen { terminal_ids }` (requête 91, J6c) pour que tous les clients
  s'accordent.

### 5.5 Intégrations : Claude, Codex, omp

Chaque intégration a un interrupteur dans Réglages > Agents (`AgentIntegrationSet`), actif par défaut si l'agent est
installé, comme `agentStatusHooksEnabled` d'Orca. Le démon pose, vérifie et retire les entrées ; l'app montre l'état
(`posé`, `absent`, `illisible`, `à approuver`).

- **Commande des hooks** (même texte pour tous les événements, POSIX) :
  `[ -z "$NYRIS_HOOK" ] || "$NYRIS_HOOK" hook claude # nyris-agent-hook`.
  Hors d'un terminal Nyris, `NYRIS_HOOK` est vide : le test réussit, rien n'est lancé. Le commentaire final est la
  **marque** de Nyris. Décision : **la commande passe par une variable, pas par un chemin absolu** — pourquoi : le
  binaire change de place d'une construction à l'autre ; la commande reste la même, donc l'approbation de Codex (liée
  à l'empreinte de la commande) survit aux mises à jour. Windows : les intégrations sont désactivées avec « Hooks sous
  Windows : J14 ».
- **Écriture sûre** de `~/.claude/settings.json` (ou `$CLAUDE_CONFIG_DIR/settings.json` par compte, §5.10) et de
  `$CODEX_HOME/hooks.json` :
  - lecture, analyse JSON ; un fichier illisible n'est jamais réécrit (état `illisible`, message avec le chemin) ;
  - seules les entrées qui portent la marque sont ajoutées, mises à jour ou retirées ; les entrées d'Orca (marque
    `ORCA_…`) et de l'utilisateur ne sont jamais touchées ;
  - copie `settings.json.nyris-bak` à la première écriture ; écriture dans un fichier voisin puis `rename` ; si le
    fichier a changé entre la lecture et l'écriture (taille et date), on recommence une fois puis on abandonne ;
  - vérifiée au démarrage du démon et à chaque `AgentDetect` : une entrée retirée par l'utilisateur alors que
    l'interrupteur est actif est remise, comme Orca.
- **Claude** : événements d'Orca (`claude-managed-hook-events.ts`) — `SessionStart`, `UserPromptSubmit`, `Stop`,
  `StopFailure`, `SubagentStart`, `SubagentStop`, `PreToolUse`, `PostToolUse`, `PostToolUseFailure`,
  `PermissionRequest`, `PostCompact`, `Notification`, `SessionEnd`, `Elicitation`.
  - **Confiance du dossier.** Claude retient les hooks et le `statusLine` de tout fichier de réglages tant que le
    dossier n'est pas approuvé ; dans un dépôt, l'approbation porte sur la racine du dépôt, et un worktree reprend
    celle du checkout principal (documentation « permissions »). Décision : **Nyris n'écrit pas la confiance de
    Claude** (Orca pré-écrit `~/.claude.json`) — pourquoi : une approbation par dépôt couvre tous ses worktrees, ce qui
    suffit à « un worktree par tâche » ; et `~/.claude.json` est réécrit en continu par chaque Claude vivant, toute
    écriture concurrente risque de perdre l'état de l'utilisateur. Le réglage `agent_trust` importé d'Orca (J3a) reste
    sans effet pour Claude et l'interface le dit.
  - **`statusLine`** (limites, titre, cache d'invite, §5.9) : une seule place. Décision : **Nyris enchaîne le
    `statusLine` existant au lieu de le remplacer** — pourquoi : celui de l'utilisateur ou d'Orca continue de
    s'afficher et de recevoir ses données, et Nyris reçoit les siennes. Mécanique :
    - Nyris écrit `$NYRIS_HOME/agents/claude-statusline.sh` (POSIX, 0700) : il lit stdin ; si `NYRIS_HOOK` est posé,
      il passe une copie à `"$NYRIS_HOOK" hook claude statusline` en arrière-plan (qui n'envoie qu'une fois toutes les
      15 s par terminal, plancher d'Orca) ; puis il exécute la commande d'origine, gardée dans
      `claude-statusline.original`, avec la même entrée, et rend sa sortie telle quelle ;
    - `statusLine.command` pointe sur ce script (chemin absolu : il doit marcher hors de Nyris aussi, ce que la
      variable ne permet pas) ; place vide : le script n'affiche rien de plus ;
    - retirer l'intégration remet la commande d'origine au caractère près ; si l'utilisateur a changé `statusLine`
      depuis, Nyris n'y touche plus et oublie son original.
- **Codex** : `$CODEX_HOME/hooks.json` (défaut `~/.codex`), événements `SessionStart`, `UserPromptSubmit`,
  `PreToolUse`, `PermissionRequest`, `PostToolUse`, `Stop`, `SessionEnd`, `PostCompact`, `SubagentStart`,
  `SubagentStop`.
  - **Approbation des hooks.** Codex n'exécute un hook de `hooks.json` qu'approuvé (`hooks.state.<clé>.trusted_hash`
    dans `config.toml`) ; le seul contournement est `--dangerously-bypass-hook-trust`. Orca calcule l'empreinte et
    édite `config.toml` à la main (`codex/trust/`, avec un correctif de tables dupliquées). Décision : **Nyris passe par
    le serveur d'app de Codex** — `codex app-server` en stdio, `hooks/list` (rend `key`, `currentHash`, `trustStatus`)
    puis `config/batchWrite` sur `hooks.state` avec `trusted_hash` = `currentHash`, pour les seules entrées qui
    portent la marque, exactement comme l'écran de revue de la TUI (`hooks_rpc.rs`) — pourquoi : l'empreinte et
    l'écriture du TOML restent le code de Codex, aucun format interne recopié. Échec (Codex trop ancien,
    `-32601`) : état `à approuver` et « Ouvrez Codex : il proposera d'approuver les hooks de Nyris ».
  - **Confiance du dossier** (report J3 §8) : pour un projet dont `agent_trust` vaut `pre-trust` (importé d'Orca), le
    même `config/batchWrite` pose `projects.<chemin>.trust_level = "trusted"` sur la racine du checkout et sur chaque
    worktree créé par Nyris. La clé exacte que Codex lit pour un worktree est vérifiée au plan sur un vrai worktree.
- **omp** (nommé par la condition de reprise). omp envoie OSC 7501 sans sonde (état sans hook) ; son identifiant de
  session vient d'une extension, comme chez Orca (`titlebar-extension-service.ts` : fichier géré, marqué, écrit dans
  le dossier `extensions/` du dossier d'agent d'omp, jamais par-dessus un fichier de l'utilisateur). Décision :
  **une extension Nyris de quelques lignes**, inerte sans `NYRIS_HOOK`, qui envoie `session_start` (`session_id`,
  `session_file`) et la fin de tour à `nyris hook omp` — pourquoi : c'est la seule voie qu'Orca a trouvée ; le dossier
  d'agent et l'API d'extension sont relus au plan dans `pi-agent-kind.ts` et `agent-status-handler-source.ts` d'Orca
  (MIT), et le drapeau `--resume` d'omp vérifié par `omp --help`.
- **Les 44 autres agents** : lancement, état par OSC 7501 (Grok, pi, Kimi, Kiro, Qoder l'envoient), titre et
  processus. Leurs hooks → J14.

### 5.6 Lancer un agent

- **Où** : décision : **l'agent démarre dans un shell** — le démon crée un terminal de shell et y écrit la commande
  suivie d'Entrée au premier OSC 133 A (sinon après 2 s), comme `defaultTabs` (J4 §5.13) — pourquoi : c'est ce que
  fait Orca, l'utilisateur retrouve son shell quand l'agent quitte, la commande reste dans l'historique, et la reprise
  emprunte le même chemin. La commande est citée pour le shell du terminal (règle de J2c1).
- **`AgentLaunch`** (`TerminalCreate.agent`, champ 10 ; `WorkspaceCreate.agent`, champ 13) : agent, invite, modèle,
  effort, permission, compte (J6d). Le démon construit `argv` depuis le catalogue ; jamais depuis un texte libre
  sauf la surcharge `agents.<id>.command` de l'utilisateur.
  - Claude : `claude --session-id <uuid v4> [--model m] [--effort e] [--permission-mode p] -- "<invite>"`.
    Décision : **Nyris choisit l'identifiant de session des Claude qu'il lance** (`--session-id`) — pourquoi : la
    reprise marche même hooks coupés ; les hooks restent nécessaires pour un `claude` tapé à la main et pour `/clear`
    (nouvelle session).
  - Codex : `codex [-m model] [-c model_reasoning_effort=e] [-s sandbox] -- "<invite>"`. `-c` est marqué déprécié par
    `codex --help` ; c'est ce qu'Orca passe pour l'effort, faute de drapeau dédié ; s'il disparaît, le champ effort se
    masque pour Codex.
  - Autres : selon `promptInjectionMode` du catalogue ; `stdin-after-start` colle l'invite au premier état `idle`.
- **Permission.** Décision : **défaut = celui de la CLI** (ni `--dangerously-skip-permissions` ni `bypassPermissions`)
  ; le dialogue propose « Défaut », « Modifications acceptées » (`acceptEdits` / `-s workspace-write`) et « Accès
  complet » (`bypassPermissions` / `--dangerously-bypass-approvals-and-sandbox`, avec un avertissement) ; le dernier
  choix est retenu par agent — pourquoi : Orca lance par défaut en accès complet (`agentPermissionDefault:
  'full-access'`), mais le propriétaire tape `claude` sans drapeau ; un lancement depuis Nyris ne doit pas être moins
  gardé que celui qu'il tape.
- **Surfaces** :
  - **⌘⌥T** (macOS seulement, comme `tab.newAgent` d'Orca ; aucun défaut ailleurs : Ctrl-Alt est AltGr sous Windows et
    Ctrl-Alt-T ouvre un terminal sous Linux) : nouvel onglet avec l'agent par défaut, sans invite ;
  - menu ▾ du « + » de la barre d'onglets : un élément par agent installé et « Nouvel agent… » ;
  - **dialogue « Nouvel agent… »** : agent, invite multiligne, modèle (liste du catalogue d'Orca, champ libre accepté),
    effort, permission, compte ; ⌘↩ lance (même règle que J5 §5.19 : `PressEnter { secondary: true }`) ;
  - **« Nouvel espace »** (reporté de J3 §8) : section repliable « Agent » (agent, invite, modèle, effort) ;
  - **commandes rapides d'invite** (reporté de J2 §8, Orca : `action: 'agent-prompt'`) : une entrée `quick_commands`
    avec `"agent": "<id>"` et `"prompt"` à la place de `"command"` ouvre un onglet d'agent avec cette invite dans
    l'espace actif ; bornes de J2c1 (invite 4 000 caractères) ;
  - **`issueCommand`** (J5 §5.15) : le dialogue « depuis une issue » propose « Lancer un agent » avec l'agent par
    défaut et l'URL de l'issue en invite, à la place de la commande du dépôt ; la commande du dépôt reste l'autre choix.
- **`wait-for-setup`** (reporté de J3 §8 et J4 §5.13 ; Orca : `setupAgentStartupPolicy`, défaut `start-immediately`) :
  clé lue dans `orca.yaml` et réglage par projet. Avec `wait-for-setup`, l'agent d'un nouvel espace **et** les
  `defaultTabs` attendent `setup_state = succeeded` ; un échec laisse l'onglet avec la commande non lancée et le toast
  « Setup en échec : agent non lancé » avec « Lancer quand même ».
- **Titre d'onglet** (reporté de J4 §5.6) : `session_title` de Claude (`--name`, `/rename`, ou le titre qu'il
  génère, que le `statusLine` donne en `session_name`), sinon les 48 premiers caractères de la première invite,
  coupés au mot. Aucun appel à un modèle. Un titre choisi par l'utilisateur gagne toujours.

### 5.7 Sessions et reprise (condition de J6)

- **`agent_sessions`** (§5.17) : une ligne par session vue (hook, lancement ou extension), avec terminal, espace,
  agent, identifiant, transcription, dossier, compte, modèle, effort, permission, titre, état, dates et motif de fin.
  Un `SessionStart{source: clear|fork}` ouvre une nouvelle ligne pour le même terminal.
- **Fin d'une session** : `SessionEnd`, ou retour de l'invite du shell après l'agent, ou fermeture du terminal. Une
  session finie n'est jamais relancée ; elle reste dans le panneau Sessions (§5.16).
- **Reprise.** Au redémarrage de la machine ou du pty-host, J2 restaure chaque terminal avec un shell neuf. Pour
  chaque terminal dont la dernière session n'était pas finie, le démon écrit au premier OSC 133 A :
  `cd -- '<dossier de la session>' && <commande de reprise>` (le `cd` seulement si le dossier diffère).
  - Commandes (Orca : `agent-resume-argv.ts`) : `claude [--effort e] [--permission-mode p] --resume <id>` (effort et
    permission relus du dernier hook, parce que Claude ne les restaure pas) ; `codex resume <id>` ; omp
    `omp --resume <fichier de session ou id>` ; les 44 autres : pas de reprise en J6 (J14).
  - **Validation** : l'identifiant est un UUID (Claude, Codex) ou un chemin de fichier existant sous le dossier d'agent
    d'omp ; le dossier existe et appartient à l'espace ou à son dépôt ; sinon pas de reprise et le bandeau «
    Session non reprise : <raison> ». Le compte de la session (J6d) repose `CLAUDE_CONFIG_DIR` ou `CODEX_HOME`.
  - **Interruption vs reprise** : un démon redémarré sans perte du pty-host ne relance rien (l'agent n'a jamais été
    interrompu). `AgentState.resumed_at` marque un agent relancé : l'onglet et la carte prennent le style « relancé
    » de J1 (fond ambre sourd, texte ambre) et l'infobulle « Relancé après le redémarrage du <date> », jusqu'à ce que
    l'utilisateur le regarde.
  - **Garde-fou** : une session relancée qui retombe à l'invite du shell en moins de 10 s n'est pas relancée une
    seconde fois (bandeau « Reprise échouée », avec « Réessayer »).
- **Suppression d'un espace** (reporté de J3 §8) : ses sessions sont closes (`end_reason = workspace_deleted`), gardées
  dans l'historique ; J5e reçoit son bloquant `live-agent` : un agent `working` ou `blocked` bloque le nettoyage
  automatique.

### 5.8 Attention et notifications

- **Pastilles** (jetons de J1 : ambre = travaille, danger = besoin de vous, succès = fini, atténué = au repos) :
  - onglet : point à gauche du titre ; un `blocked` ajoute l'icône du motif (cadenas, point d'interrogation, clé) ;
  - carte d'espace (reporté de J3 §8) : un point par état présent, avec un compte (`◉2`) ; la carte n'est jamais en
    veille tant qu'un agent y vit (report J3 §8) ; « Mettre en veille » liste les agents vivants avant de confirmer ;
  - titre de fenêtre (reporté de J4 §5.8) : `◌ ` quand un agent de la fenêtre travaille, `● ` sur non-lu ou besoin de
    vous, la règle de J4c gardant `● ` prioritaire ;
  - section **Agents** de la barre de gauche (posée en J1, repliée jusqu'ici) : un rang par terminal d'agent vivant,
    trié comme Orca (`AGENT_LIST_STATUS_RANK` : besoin de vous, en échec, travaille, fini, au repos), avec espace,
    titre, ligne d'état et durée ; clic = aller au terminal ;
  - **⌘J** (reporté de J4 §8) : les terminaux qui ont besoin de vous en tête, sous « A besoin de vous ».
- **Non-lu** (J3 décision 11) : un `done` dans un espace qui n'est l'espace actif d'aucun client lève `unread`, comme
  une sonnerie.
- **Notifications système** (app ; Orca : réglages par défaut de `notification-settings-defaults.ts`) :
  - catégories : agent fini (activé), agent qui a besoin de vous (activé), vérifications en échec de la PR d'un espace
    (J5d, activé), sonnerie du terminal et OSC 9 / 777 (désactivé, comme `terminalBell: false`) ;
  - supprimées quand la fenêtre de Nyris a le focus et que le terminal est visible (`suppressWhenFocused`) ;
  - texte : « Claude a fini — <titre> » / « Claude attend votre permission — Bash » ; étiquette = identifiant du
    terminal (une nouvelle remplace l'ancienne) ; clic = fenêtre au premier plan, espace et onglet montrés ;
  - **sourdine par espace** (`Workspace.muted`, champ 41, `WorkspaceUpdate.muted`, 14) : aucune notification, pastille
    gardée ;
  - son : celui du système, coupable ; sons personnalisés → J14.
  - Décision : **J6c ajoute `scripts/macos-dev-app.sh`**, qui assemble `target/Nyris.app` (Info.plist, identifiant
    `dev.nyris.app`, binaires de l'app, du démon, du pty-host et de la CLI, signature ad hoc) ; lancée hors d'un
    paquet, l'app montre une fois le toast « Notifications système : lancez Nyris.app » et garde les pastilles —
    pourquoi : gpui n'en envoie aucune hors d'un paquet ; `osascript` les attribuerait à Script Editor, dont le clic
    ouvre Script Editor ; l'empaquetage complet reste en J14. Sous Linux, gpui passe par son propre chemin
    (non vérifié faute de machine) ; Windows → J14.
  - **App fermée** : aucune notification ; les terminaux et l'état vivent dans le démon. Les notifications sans app
    arrivent avec ntfy en J11.
- **Badge du Dock** (macOS, Orca `dockUnreadBadge: false`) : réglage désactivé par défaut ; le nombre de terminaux qui
  ont besoin de vous, par `NSApp.dockTile.setBadgeLabel` (`objc2-app-kit`). Lanceur Linux → J14.
- **Machine éveillée** (Orca : `keepComputerAwakeWhileAgentsRun: false`, `caffeinate -i -s -w <pid>`) : réglage du
  démon, désactivé par défaut. Actif, le démon lance `/usr/bin/caffeinate -i -s -w <pid du démon>` dès qu'un agent
  est `working` et le tue 60 s après le dernier ; nouvel essai après 30 s en cas d'échec, doublé jusqu'à 16 fois
  (valeurs d'Orca). Élément de barre d'état « Éveillé » quand il tient. Linux et Windows → J14.

### 5.9 Limites d'usage

- **Claude** : le `statusLine` enchaîné (§5.5) envoie `rate_limits.five_hour`, `rate_limits.seven_day` (`used_percentage`,
  `resets_at`), `session_name`, `prompt_cache` et `CLAUDE_CONFIG_DIR`. Le démon garde la dernière lecture par compte
  (`usage_readings`) avec sa date ; une fenêtre dont `resets_at` est passée est effacée. Seuls les abonnés Pro, Max et
  Ultra reçoivent `rate_limits`, et seulement après la première réponse d'une session : sans lecture, l'élément dit «
  Claude : en attente d'une session ».
- **Codex** : `account/rateLimits/read` par `codex app-server` (stdio, `CODEX_HOME` du compte), au plus toutes les 5
  min pour le compte actif et toutes les 30 min pour les autres, plus après chaque `Stop` d'un agent Codex (au plus une
  fois par minute) ; recul doublé jusqu'à 30 min sur échec, `ordinaryUsageAllowed = false` affiché tel quel. Les
  `token_count` des transcriptions servent de lecture entre deux appels. Le serveur est lancé pour l'appel puis
  arrêté après 60 s d'inutilité ; un seul à la fois.
  - **Crédits de remise à zéro** (« Use reset » d'Orca) : `rateLimitResetCredits.availableCount` affiché ; «
    Utiliser une remise à zéro » appelle `account/rateLimitResetCredit/consume` après une confirmation qui dit qu'un
    crédit sera dépensé ; méthode absente (`-32601`) → bouton masqué.
- **Barre d'état** (élément « Limites », reporté de J4 §8 ; Orca : roster compact) : `C 42 % · 5h` `X 18 %` — le plus
  haut pourcentage de chaque fournisseur, avec sa fenêtre ; ambre au-delà de 80 %, danger à 100 %. Clic : popover avec
  chaque compte, chaque fenêtre (barre, pourcentage, « remise dans 2 h 14 »), la date de lecture (« lu il y a 3 min »)
  et « Rafraîchir » (Codex). Une lecture de plus de 6 h est grisée et datée, jamais montrée comme fraîche.
- **Cache d'invite** (Orca : minuteur TTL) : avec `prompt_cache` du `statusLine`, l'onglet d'un Claude `done` montre
  le temps restant avant l'expiration du cache (« cache 3:12 ») ; rien sans la donnée.

### 5.10 Comptes

- **Modèle** (Orca : `claude-accounts`, `codex-accounts`) : un compte = un dossier de configuration isolé sous
  `$NYRIS_HOME/accounts/<fournisseur>/<id>/`, passé par `CLAUDE_CONFIG_DIR` ou `CODEX_HOME`. Le « compte système »
  (`~/.claude`, `~/.codex`) est toujours là.
- **Ajouter** : Nyris crée le dossier et ouvre un onglet de terminal avec la variable posée et `claude auth login` ou
  `codex login` ; l'utilisateur se connecte dans la CLI. Nyris ne voit jamais l'identifiant ; « connecté » se lit à la
  première session ou lecture de limites réussie. Les hooks et le `statusLine` de Nyris sont posés dans le
  `settings.json` du dossier, avec les règles du §5.5.
- **Choisir** : un compte par défaut par fournisseur ; les nouveaux lancements le prennent ; les agents vivants
  gardent le leur. Pause (exclu des choix), libellé, ordre, retrait (le dossier part à la corbeille après confirmation).
- **Page Réglages > Comptes** (Orca : `provider-accounts`) : liste par fournisseur, badge « par défaut », limites
  du compte, recherche, ordre.
- **Limite atteinte** : une session `error` ou un `statusLine` à 100 % propose « Prochain lancement avec <compte> »
  (choix manuel). Décision : **pas de bascule automatique ni de reprise sur un autre compte en J6** — pourquoi : la
  transcription de Claude vit dans le dossier du compte qui l'a écrite, `--allow-account-switch` ne marche qu'avec
  `--print`, et Orca a dû copier les historiques entre dossiers ; l'historique partagé et la bascule → J14.

### 5.11 Statistiques

- **Sources locales, lecture seule** (Orca : `claude-usage`, `codex-usage`) : transcriptions de Claude
  (`<dossier>/projects/*/*.jsonl` : `message.model` et `message.usage`) de chaque compte, transcriptions de Codex
  (`<CODEX_HOME>/sessions/**/rollout-*.jsonl` : `token_count`). Le format des transcriptions de Claude n'est pas
  documenté : une ligne illisible est comptée et signalée (« 12 lignes ignorées »), jamais bloquante.
- **Scan** incrémental en file `background` : par fichier, taille, date et décalage lu (`usage_scan`) ; on ne relit que
  la fin ajoutée. Agrégats par jour, fournisseur, compte et modèle (`usage_daily`). Rien d'autre n'est gardé : ni
  invite, ni réponse.
- **Coût** : table de prix d'Orca (crédit), surchargeable par `usage.prices` de `settings.json` (T3Code l. 354),
  modèles filtrables.
- **Vue `stats`** en onglet (feuille `view` de J4) : barres par jour (`chart::BarChart` de gpui-component), totaux par
  modèle, 20 dernières sessions (titre, espace, jetons, coût). Ouverte depuis le popover des limites et la palette.

### 5.12 Génération de texte (reporté de J5 §8, l. 209)

- **Exécuteur** : le démon lance la CLI de l'agent choisi, invite sur stdin, sans terminal, file `background`, délai
  60 s, annulable (`OperationCancel`), dans le dossier de l'espace :
  - Claude : `claude -p --no-session-persistence --output-format text --model <m> --tools "" --strict-mcp-config
    --settings '{"disableAllHooks":true}'` ;
  - Codex : `codex exec --ephemeral --skip-git-repo-check -s read-only [--model m]`.

  Que `--tools ""` coupe bien tous les outils (`--help` montre le drapeau, pas l'effet d'une valeur vide) est **à
  vérifier au plan** ; repli : `--disallowedTools` avec la liste des outils intégrés.

  Décision : **sans outils, sans hooks, sans session** — pourquoi : `claude -p` traite le dossier comme approuvé et
  lancerait les hooks d'un `.claude/settings.json` venu du dépôt (documentation « hooks ») ; un diff peut contenir
  des instructions ; sans outil, le pire est un mauvais texte, que l'utilisateur relit toujours avant de l'employer.
  L'environnement de l'exécuteur n'a pas `NYRIS_TERMINAL_ID` : les hooks de Nyris restent muets.
- **`TextGenerate { kind, workspace_id, source, instructions }`** (requête 97) → `OperationStarted`, puis
  `OperationDone` avec `OperationResult.generated` (champ 8 : `text`, `title`, `body`, `items`).
  - **Message de commit** (J5a) : bouton ✨ du champ du message ; diff indexé, budget de 200 000 octets réparti
    équitablement entre fichiers (Orca : `STAGED_DIFF_BYTE_BUDGET`, `allocateBudgetFairly`) ; le texte remplace le champ
    s'il est vide, sinon s'ajoute après une ligne vide.
  - **Titre et corps de PR** (J5d, le champ existait sans bouton) : diff de branche contre sa base, liste des
    commits, modèle de PR du dépôt en gabarit ; sortie JSON `{title, body}` (`--json-schema` de Claude,
    `--output-schema` de Codex).
  - **Nom de branche** : depuis la première invite (≤ 4 mots, règles de nommage de J3c).
  - **Recettes par dépôt** (Orca : `source-control-ai-repo-settings`) : par projet, agent, modèle et consignes ajoutées
    à l'invite pour chaque sorte (« messages en anglais, style Conventional Commits »).
- **Défaut** : l'agent par défaut, modèle `haiku` pour Claude (premier de la liste d'Orca), modèle de la CLI pour
  Codex.
- **Renommage de branche d'après le premier travail** (reporté de J3 §8 ; Orca : `autoRenameBranchFromWork`, actif
  par défaut) : au premier `Stop` d'un agent dans un espace dont la branche porte encore un nom généré par J3c
  (`creatures.rs`), sans amont ni commit poussé, Nyris génère un nom depuis la première invite et renomme la branche
  et l'espace (titre non choisi par l'utilisateur seulement). Une fois par espace ; réglage pour le couper.

### 5.13 Envoi à un agent (reporté de J5 §8, l. 211–212, 222 ; J5 §5.9 conflits)

- **Cible « agent »** : les menus « Envoyer au terminal » de J5b et J5d deviennent « Envoyer à… » et listent d'abord
  les terminaux d'agent de l'espace (« Claude — Corriger le login · au repos »), puis les autres terminaux.
- **`AgentSend { terminal_id, text, untrusted, submit, when_idle }`** (requête 98), côté démon parce que l'app peut
  fermer avant que l'agent ne se libère :
  - le démon vérifie le collage encadré dans son émulateur (mode 2004), applique la fonction de collage de J2c1
    (déplacée dans `nyris-runtime`), l'en-tête « Contenu non fiable » de J5 quand `untrusted` ;
  - **Claude** (Orca : `pasteNeedsTypedRequest`) : une ligne d'amorce tapée hors collage (« Traite le contenu collé
    ci-dessous. »), puis le collage, puis Entrée si `submit` ; **Codex** : collage, Entrée, et une seconde Entrée
    après 1,2 s si l'invite n'a pas été prise (Orca : `submitRetryDelayMs`) ;
  - agent `working` ou `blocked` : avec `when_idle`, l'envoi attend `idle` ou `done` (30 min au plus, un envoi en
    attente par terminal, annulable ; l'onglet montre « Envoi en attente ») ; sans, refus `agent_busy`.
- **Livraison** : le prochain `UserPromptSubmit` du terminal dont l'empreinte des 200 premiers caractères correspond
  au texte envoyé, dans les 60 s, marque l'envoi « livré » ; les notes de J5b passent de « envoyée » à « livrée ».
  Sans hook, elles restent « envoyée ».
- **Sources** : notes de revue (J5b), vérifications en échec (J5d, toujours `untrusted`), conflits (J5b : « Demander
  à un agent » envoie le chemin, les étages et la consigne de résoudre puis de `git add`, invites d'Orca reprises) ;
  commentaires de PR (J5d, `untrusted`).

### 5.14 Attribution IA ou humain (reporté de J5 §8, l. 213)

Orca la documente sans l'avoir écrite (`attribution.mdx`). Décision : **attribution par empreinte de contenu des
lignes, calculée dans le hook** — pourquoi : aucune copie du fichier, aucun code en base, et une ligne retouchée par
un humain change d'empreinte et redevient humaine, ce que demande la page d'Orca.
- `nyris hook` lit, pour `PostToolUse` d'un outil d'écriture, les lignes ajoutées : Claude `Write.content`,
  `Edit.new_string`, `MultiEdit.edits[].new_string` ; Codex `apply_patch` (lignes `+` du patch ; forme exacte de
  `tool_input` capturée en fixture au plan). Il en garde l'empreinte (SHA-256 tronqué à 64 bits de la ligne sans
  espaces de fin), en ignorant les lignes de moins de 4 caractères non blancs (`}`, `*/`), et le chemin relatif.
- `agent_lines(workspace_id, path, hash, agent, at)`, 200 000 lignes au plus par espace (les plus anciennes partent),
  effacées avec l'espace.
- **`AttributionGet { workspace_id, path }`** (requête 100) : le démon lit le fichier courant, rend les numéros de
  lignes dont l'empreinte est connue et l'agent. Le diff (J5b) marque ces lignes du côté nouveau par un trait atténué
  dans la gouttière, infobulle « Écrit par Claude », libellé lu par VoiceOver. Limites dites dans l'aide : une
  écriture par `sed` ou un script n'est pas vue ; une ligne humaine identique à une ligne d'agent est marquée IA.
- Locale, jamais commitée. L'export d'Orca (métadonnées du diff) → J14.

### 5.15 Guides de revue (T3Code, reporté de J5 §8, l. 238)

Ligne du backlog seule (dépôt de T3Code absent de `.refs/`). « Guide de lecture » dans le diff combiné (J5b) et
l'onglet Fichiers de la page de PR (J5d) : `TextGenerate{kind: REVIEW_GUIDE}` sur la source, budget de 200 000
octets, sortie JSON d'au plus 30 étapes `{path, start_line, end_line, title, why}` dans l'ordre de lecture conseillé.
Une colonne à gauche du diff liste les étapes ; clic = défilement au bloc. Le résultat est gardé (`agent_generated`,
clé = source + sha de tête) et refait sur demande.

### 5.16 Panneau Sessions (coffre, reporté de J4 §8)

Quatrième panneau de la barre de droite (J5a), après Ports. `AgentSessionList { workspace_id, query }` (requête 99) :
sessions de l'espace connues de Nyris, plus celles trouvées dans les transcriptions locales dont le dossier est celui
de l'espace (en-tête de chaque fichier lu par le scan du §5.11 : dossier, date, premier titre). Rangs : titre, agent,
date, état ; « Reprendre » ouvre un onglet avec la commande de reprise (§5.7), « Copier l'identifiant ». Recherche
sur les titres seulement.

### 5.17 Données (migration `0011`, J6a)

Décision : **une seule migration pour tout J6**, posée par J6a — pourquoi : J6b ∥ J6c puis J6d ∥ J6e tournent en
parallèle, et deux plans parallèles ne portent jamais chacun une migration (J5 décision 22).

| Table | Colonnes |
|---|---|
| `agent_sessions` | `id`, `terminal_id`, `workspace_id?`, `agent`, `session_id`, `transcript_path?`, `cwd`, `account_id?`, `model?`, `effort?`, `permission_mode?`, `title?`, `state`, `started_at`, `last_event_at`, `ended_at?`, `end_reason?`, `resumed_at?`, `resume_count` |
| `agent_lines` | `workspace_id`, `path`, `hash`, `agent`, `at` ; clé (`workspace_id`, `path`, `hash`) |
| `agent_generated` | `key`, `kind`, `text`, `created_at` |
| `agent_accounts` | `id`, `provider`, `label`, `home`, `position`, `paused`, `is_default`, `created_at` |
| `usage_readings` | `provider`, `account_id`, `window`, `used_percent`, `resets_at?`, `observed_at`, `source` |
| `usage_scan` | `path`, `size`, `mtime`, `offset`, `bad_lines` |
| `usage_daily` | `day`, `provider`, `account_id`, `model`, `input`, `output`, `cache_read`, `cache_write`, `cost_micros` |
| `workspaces` | `+ muted INTEGER NOT NULL DEFAULT 0` |
| `terminals` | `+ agent_token_hash BLOB` (SHA-256 du jeton du shell vivant, §5.3) |

Réglages du démon (intégrations, machine éveillée, renommage de branche) dans `daemon_settings` (J5a). Aucun secret.

### 5.18 Protocole

Noms indicatifs ; numéros arrêtés par plan.

| Plan | `Request` | `Response` | `Event` | Champs |
|---|---|---|---|---|
| J6a (`agent.v1`) | 85 `AgentCatalogGet`, 86 `AgentDetect { force }`, 87 `AgentStatesGet`, 88 `AgentHookEvent { terminal_id, token, agent, event, fields, stamp_ms }` | 44 `AgentCatalog`, 45 `AgentStates` | 14 `AgentChanged` | `TerminalInfo.agent` 12 (`AgentState`), `Probe.command` 2, `InspectOk.name` 3 |
| J6b (`agent.v1`) | 89 `AgentIntegrationGet`, 90 `AgentIntegrationSet { agent, account_id, enabled }` | 46 `AgentIntegrations` | — | `TerminalCreate.agent` 10, `WorkspaceCreate.agent` 13 (`AgentLaunch`) |
| J6c (`agent.v1`) | 91 `AgentSeen { terminal_ids }` | — | — | `Workspace.muted` 41, `WorkspaceUpdate.muted` 14 |
| J6d (`agent.usage.v1`) | 92 `UsageGet`, 93 `UsageRefresh`, 94 `AccountList`, 95 `AccountAction { kind, … }` (ajouter, retirer, défaut, pause, renommer, ordre, utiliser une remise à zéro), 96 `StatsGet { from, to }` | 47 `Usage`, 48 `Accounts`, 49 `Stats` | 15 `UsageChanged` | — |
| J6e (`agent.assist.v1`) | 97 `TextGenerate`, 98 `AgentSend`, 99 `AgentSessionList`, 100 `AttributionGet` | 50 `AgentSessions`, 51 `Attribution` | — | `OperationResult.generated` 8 |

- Les écritures passent par la `WriteGate` de J3 ; `AgentHookEvent` aussi, mais un refus (démon qui s'arrête) fait
  écrire l'événement au dossier d'attente par la CLI.
- **Codes d'erreur stables** : `agent_not_installed`, `agent_disabled`, `agent_busy`, `agent_send_pending`,
  `not_an_agent_terminal`, `bad_agent_token`, `integration_unreadable`, `integration_needs_approval`,
  `resume_invalid`, `generation_failed`, `generation_timeout`, `codex_app_server_failed`, `not_bracketed`.

### 5.19 Import d'Orca

`orca_import.rs` lit déjà le domaine `settings`. J6a y ajoute, en ajout seul et sans écraser un réglage Nyris :
`defaultTuiAgent`, `disabledTuiAgents`, `agentCmdOverrides`, `agentDefaultArgs`, `agentStatusHooksEnabled`, les
réglages de notifications (`enabled`, `agentTaskComplete`, `agentNeedsInput`, `terminalBell`,
`suppressWhenFocused`, `dockUnreadBadge`), `keepComputerAwakeWhileAgentsRun`, `autoRenameBranchFromWork`, et
`setupAgentStartupPolicy` par dépôt. `agentDefaultEnv` n'est pas importé (valeurs possiblement secrètes) : le rapport
liste ses noms de variables sans valeur. Les comptes gérés par Orca (dossiers sous les données d'Orca) ne sont pas
importés : leurs dossiers appartiennent à Orca.

### 5.20 Clavier, commandes, menus

| Commande | macOS | Linux, Windows | Contexte |
|---|---|---|---|
| Nouvel onglet d'agent (agent par défaut) | `cmd-alt-t` | aucun (palette) | global |
| Nouvel agent… (dialogue) | aucun | aucun | palette, menu ▾ |
| Aller au prochain agent qui a besoin de vous | aucun | aucun | palette ; ⌘J le met en tête |
| Panneau Sessions | aucun | aucun | palette, bande de la barre de droite |

`cmd-alt-t` est libre (J1 à J5 prennent `cmd-alt-{a,p,flèches}`) ; un test vérifie qu'il marche sous AZERTY, où
Option-T produit un caractère (même vérification que ⌥Z en J5). Commandes de palette : « Nouvel agent… », « Agents :
redétecter », « Agents : intégrations », « Limites d'usage », « Statistiques d'usage », « Sessions de l'espace », «
Générer le message de commit », « Envoyer les notes à un agent », « Guide de lecture ». Menu Affichage : « Section
Agents ». Menu contextuel d'un onglet d'agent : « Copier l'identifiant de session », « Marquer comme vu », « Couper
les notifications de cet espace ».

### 5.21 Apparence

Atelier : graphite `#0e0f11`, un seul accent ambre `#e0a458`, dense. L'ambre ne sert qu'à « travaille », au focus et
au style « relancé » (J1) ; besoin de vous = danger, fini = succès, au repos = atténué ; la couleur ne porte jamais
seule l'information (icône du motif, texte de l'infobulle). Le marqueur d'attribution est un trait atténué, pas une
couleur nouvelle. Thèmes clair et sombre recalculés par `NyrisTokens` (J1).

### 5.22 Budgets

| Mesure | Budget |
|---|---|
| `nyris hook` hors de Nyris (variable vide) | aucun lancement du binaire ; seul le test du shell |
| `nyris hook` dans Nyris, de bout en bout | ≤ 20 ms p50, ≤ 300 ms au pire (puis dossier d'attente) |
| Événement de hook → pastille à l'écran | ≤ 150 ms (regroupement de 100 ms compris) |
| Script `statusLine` enchaîné | ≤ 5 ms de plus que la commande d'origine |
| Détection des 47 agents | ≤ 50 ms (recherche dans le `PATH`, sans lancement) |
| Scan initial des statistiques, 1 Gio de transcriptions | en arrière-plan, l'app reste fluide ; mesuré et rapporté |
| Scan incrémental | ≤ 200 ms par passage sans fichier neuf |
| Génération d'un message de commit | dépend de la CLI ; délai dur 60 s |

### 5.23 Accessibilité

- Pastille d'onglet et de carte dans le libellé : « api, Claude travaille », « Claude attend votre permission ».
- Section Agents : liste avec `aria_active_descendant` ; rang « Claude, espace login, a fini il y a 2 min ».
- Changement d'état vers « besoin de vous » annoncé dans une région vivante, au plus une fois par terminal par minute.
- Barre d'état Limites : texte complet (« Claude 42 % de la fenêtre de 5 h, remise dans 2 h 14 »).
- Graphique des statistiques doublé d'un tableau lisible.
- Tout au clavier : dialogue d'agent, menus « Envoyer à… », panneau Sessions. Focus visible en ambre.

## 6. Tests

- **Fonctions pures** (`nyris-runtime`, démon, CLI) :
  - catalogue : toutes les entrées ont détection, lancement, mode d'invite ; construction d'`argv` (Claude avec
    `--session-id`, `--` avant une invite qui commence par `-`, invite `help` restée invite) ;
  - réduction d'un événement de hook : payloads de la documentation de Claude (`SessionStart`, `Notification`,
    `PreToolUse` avec un `Write` de 5 Mio → ≤ 64 Kio, aucun contenu) et du schéma de Codex ;
  - empreintes de lignes : `Edit`, `MultiEdit`, `Write`, patch de Codex ; lignes courtes ignorées ;
  - machine d'état : table du §5.4, ordre par `stamp_ms`, outil après `Stop` ignoré, repli 7501 après 2 min de
    silence des hooks, titre seulement sans les deux autres ;
  - OSC 7501 : grammaire, bornes, sonde, aucune réponse pendant un rejeu ; OSC 9, `9;4` ignoré, 777 ;
  - fusion JSON des réglages de Claude : entrées d'Orca et de l'utilisateur intactes au caractère près, idempotence,
    retrait exact, fichier illisible jamais réécrit, `statusLine` enchaîné puis rendu ;
  - commande de reprise : citation selon le shell, UUID invalide refusé, dossier hors espace refusé, `cd` seulement
    si nécessaire ;
  - budget de diff de génération (répartition équitable d'Orca) ;
  - limites : `rate_limits` absent, fenêtre passée effacée, `utilization` accepté à la place de `used_percentage`
    (dérive tolérée par Orca) ; réponse `account/rateLimits/read` ; agrégats de statistiques.
- **Intégration démon** :
  - `hook_end_to_end` : un faux agent (script) lancé dans un terminal appelle `nyris hook` avec des événements de
    fixture ; états publiés dans l'ordre ; jeton d'un autre terminal refusé ;
  - `spool_when_daemon_down` : démon arrêté, événements écrits au dossier d'attente puis appliqués au démarrage ;
  - `token_survives_daemon_restart` : démon redémarré, pty-host gardé ; les hooks d'un agent vivant sont acceptés ;
  - `resume_after_restore` : terminal restauré (chemin de J2), session ouverte → commande de reprise écrite au premier
    OSC 133 A ; session close → rien ; démon redémarré sans perte du pty-host → rien ;
  - `osc7501_probe_reply` : un programme envoie la sonde, reçoit la réponse exacte ;
  - `codex_trust_via_app_server` : faux `codex app-server` (script JSON-RPC) ; `hooks/list` puis `config/batchWrite`
    sur nos seules clés ;
  - `agent_send_when_idle` : envoi en attente pendant `working`, parti au `Stop`, livré au `UserPromptSubmit` ;
  - `generation_has_no_tools` : la ligne de commande construite contient `--tools ""` et `disableAllHooks`.
- **App** (fenêtres headless de gpui-kit) : pastilles et libellés, `◌` du titre, section Agents triée, ⌘J en tête,
  dialogue « Nouvel agent » au clavier, ⌘⌥T sous AZERTY, popover des limites périmées grisées, marqueurs
  d'attribution dans le diff, notification supprimée quand le terminal est visible (plateforme de test).
- **Bancs** : `nyris hook` (p50, p99), script `statusLine`, scan de statistiques sur 1 Gio synthétique.

### Vérification manuelle : non vérifiée, à faire par le propriétaire

Mac AZERTY, `NYRIS_HOME` temporaire, Nyris lancé depuis `target/Nyris.app` (`scripts/macos-dev-app.sh`).

- **Intégrations** : activer Claude et Codex ; relire `~/.claude/settings.json` et `~/.codex/hooks.json` : entrées
  d'Orca intactes, entrées Nyris marquées ; ouvrir Codex : aucune demande d'approbation ; `claude` dans iTerm : rien
  de changé, `statusLine` d'origine affiché.
- **États** : `claude` tapé à la main dans un terminal Nyris ; une invite → ambre ; une commande à permission →
  danger + notification (fenêtre au second plan) ; fin → succès, non-lu sur la carte, `◌` puis `●` dans le titre.
- **Reprise** : trois agents (deux Claude, un Codex) en cours, redémarrer le Mac ; au retour, chacun repart sur sa
  session sans clic, badge « relancé » ; un agent fini avant l'arrêt ne repart pas.
- **Lancement** : ⌘⌥T ; « Nouvel espace » avec agent et invite et `wait-for-setup` ; commande rapide d'invite.
- **Limites** : élément Claude après une réponse, élément Codex ; compte secondaire ajouté et connecté dans le
  terminal.
- **Revue** : message de commit généré ; notes envoyées à Claude pendant qu'il travaille (en attente puis livrées) ;
  lignes d'agent marquées dans le diff ; guide de lecture d'une PR.
- **Retrait** : couper chaque intégration ; fichiers revenus à l'état d'avant (diff avec la copie `.nyris-bak`).
- **VoiceOver** : section Agents, pastille d'onglet, élément Limites.

## 7. Découpage en plans (décision)

Ordre : **J6a → (J6b ∥ J6c) → (J6d ∥ J6e)**, 54 tâches. Chaque plan se livre seul, coche ses lignes de
`docs/features.md`, crédite Orca et se relit tâche par tâche puis en entier. Au plus deux agents lourds sur la
machine ; deux plans parallèles ont donc chacun un seul agent lourd, leurs voies démon et app se suivant (règle de
J5).

- **J6a — Socle agents** (12 tâches) :
  1. contrat `agent.proto` (blocs J6a), capacités, codes d'erreur, champs `TerminalInfo.agent`, `Probe.command`,
     `InspectOk.name` — seule ;
  2. migration `0011` (toutes les tables de J6) ;
  3. catalogue (`nyris-runtime`), construction d'`argv`, notice d'Orca ;
  4. détection, réglages `agents.*`, `AgentCatalogGet`, `AgentDetect` ;
  5. nom du processus au premier plan (pty-host macOS, Linux), sonde enrichie ;
  6. environnement des terminaux (`NYRIS_TERMINAL_ID`, `NYRIS_AGENT_TOKEN`, `NYRIS_HOOK`) dans `command` et
     `restore.rs` ;
  7. `nyris hook` : lecture, réduction, empreintes de lignes, envoi, dossier d'attente ;
  8. `AgentHookEvent`, vidage du dossier d'attente, ordre par `stamp_ms` ;
  9. OSC 7501 (lecture, réponse à la sonde), OSC 9 et 777, titre ;
  10. machine d'état, `AgentChanged`, `AgentStatesGet` ;
  11. import d'Orca (réglages d'agent) ;
  12. app : pastille d'onglet minimale, bout en bout, notices, `features.md`.

  **Voies** : 1–2 d'abord ; puis démon (3–11) ∥ app (12 sur faux démon). **Livré** : chaque terminal Nyris montre si
  un agent y travaille (par OSC 7501, titre ou hooks posés à la main), sans encore rien installer.
- **J6b — Intégrations, lancement, reprise** (12 tâches) :
  1. écriture sûre des réglages JSON (fusion, marque, sauvegarde, `rename`) ;
  2. intégration Claude (hooks, `statusLine` enchaîné), `AgentIntegrationGet/Set` ;
  3. intégration Codex (`hooks.json`, approbation par `codex app-server`, confiance des dossiers `pre-trust`) ;
  4. extension omp ;
  5. sessions (`agent_sessions`, ouverture, fin, `clear`, `fork`) ;
  6. reprise après restauration, validation, garde-fou, `resumed_at` ;
  7. `AgentLaunch` côté démon (shell puis commande, `--session-id`, permission) ;
  8. `wait-for-setup` (agents et `defaultTabs`) ;
  9. app : ⌘⌥T, menu ▾, dialogue « Nouvel agent… » ;
  10. app : section Agent de « Nouvel espace », agent dans `issueCommand` ;
  11. commandes rapides d'invite, titre d'onglet depuis la session ;
  12. Réglages > Agents (intégrations, défaut, désactivés, surcharges), bout en bout, `features.md`.

  **Voies** : démon (1–8) puis app (9–12). Un seul agent lourd, J6c à côté.
- **J6c — Attention et notifications** (9 tâches) :
  1. `AgentSeen`, `done` vu, non-lu sur fin d'agent ;
  2. `muted` (champ, `WorkspaceUpdate`) et bloquant `live-agent` de J5e ;
  3. pastilles de carte, règle de veille ;
  4. titre de fenêtre `◌`, ⌘J « A besoin de vous » ;
  5. section Agents de la barre de gauche ;
  6. `scripts/macos-dev-app.sh` et notifications système (catégories, suppression, clic, sourdine) ;
  7. badge du Dock ;
  8. machine éveillée (`caffeinate`), élément de barre d'état ;
  9. accessibilité, thèmes, bout en bout, `features.md`.

  **Voies** : démon (1–2, 8) puis app (3–7, 9). Un seul agent lourd, J6b à côté. **À la fusion de J6b et J6c** : les
  deux ajoutent leurs blocs à `agent.proto` (numéros disjoints) et des entrées à la table `SPEC` de
  `keymap/defaults.rs` et à `commands.rs` ; le second fusionné garde les lignes des deux et additionne les comptes.
- **J6d — Limites, comptes, statistiques** (10 tâches) :
  1. contrat `agent.usage.v1` ;
  2. lectures du `statusLine` de Claude, `usage_readings`, cache d'invite ;
  3. client `codex app-server` (limites, crédits, cadence, recul) ;
  4. comptes : dossiers, connexion dans un terminal, défaut, pause, intégrations par compte ;
  5. scan incrémental des transcriptions, agrégats, prix ;
  6. app : élément Limites et popover ;
  7. app : Réglages > Comptes ;
  8. app : vue `stats` ;
  9. « Prochain lancement avec <compte> » à la limite atteinte ;
  10. bancs, accessibilité, `features.md`.

  **Voies** : démon (1–5) puis app (6–9) ; 10. Un seul agent lourd, J6e à côté.
- **J6e — Agents dans la revue** (11 tâches) :
  1. contrat `agent.assist.v1`, `OperationResult.generated` ;
  2. exécuteur de génération (sans outils, sans hooks), budget de diff ;
  3. message de commit, titre et corps de PR, recettes par dépôt ;
  4. nom de branche et renommage d'après le premier travail ;
  5. `AgentSend` côté démon (amorce de Claude, seconde Entrée de Codex, attente, en-tête non fiable) ;
  6. livraison et états des notes ; menus « Envoyer à… » (notes, vérifications, conflits, commentaires) ;
  7. attribution : `agent_lines`, `AttributionGet` ;
  8. app : marqueurs d'attribution dans le diff ;
  9. guides de lecture (démon et colonne du diff) ;
  10. panneau Sessions (`AgentSessionList`, reprise depuis le panneau) ;
  11. bout en bout, notices, `features.md`.

  **Voies** : démon (1–7, partie démon de 9–10) puis app (8, parties app de 9–10) ; 11. Un seul agent lourd, J6d à
  côté. **À la fusion de J6d et J6e** : même règle ; J6e fusionne en second (il touche les vues de J5b et J5d).

J6 n'est fini qu'après les cinq plans ; la condition de reprise est vérifiée à la fin de J6b.

## 8. Backlog : ce que J6 déplace

Numéros de `docs/features.md` sur `j3-projets`.

**Reportés de J2** :
- l. 248 commandes rapides d'invite → J6b ; l. 249 notifications de la sonnerie et attention → J6c ; l. 251 condition
  de reprise → J6b (omp compris) ; colonne `argv` de J2 §5.4 : remplacée par `agent_sessions` (J6a), aucune colonne
  ajoutée à `terminals`.

**Orca : fournisseurs et lancement** :
- l. 255 catalogue → J6a. l. 256 détection, activer, défaut → J6a ; WSL → **J14**, hôtes distants → **J11**.
- l. 257 surcharges → J6a (commande, arguments) ; variables d'environnement → **J14** (stockage sûr).
- l. 258 lancement avec invite, modèle, effort, refus → J6b.
- l. 259 hooks d'état et interrupteur → J6b (pose) et J6a (réception).
- l. 260 règles de détection : règles intégrées en J6a ; téléchargement des règles **écarté** (elles suivent les mises
  à jour de Nyris) ; surcharge locale `agent-state-rules.json` → **J14**.
- l. 261 vérification et mise à jour des CLI d'agents → **J14** (mises à jour) ; Claude et Codex se mettent à jour
  seuls.
- l. 262 registre de CLI installées par Orca → **écarté** : Nyris n'installe ni n'embarque de CLI d'agent.
- l. 263 hibernation → **J11**, avec le déchargement côté démon de J4 §5.12 (même besoin : beaucoup d'agents).
- l. 264 détection par espace et revalidation → J6a.
- l. 265 supervision de processus de fournisseur, l. 266 relais JSON-RPC → **J7** (mode chat) ; les agents en
  terminal survivent déjà à l'app (J2).
- l. 267 Claude Code : configuration et hooks en J6b ; `stream-json`, chargeur du SDK, journal d'objectifs → **J7** ;
  agents secondaires comptés en J6a, équipes → **J10** ; synchronisation du thème → **J14**.
- l. 268 équipes Claude en splits → **J10**.
- l. 269 Codex : hooks en J6b ; serveur d'app par terminal, historique bifurqué, copie de conversation → **J7** ;
  environnement géré **écarté** (pas d'agent embarqué).
- l. 270 enveloppe de Codex (WSL, Windows) → **J14** ; verrou de `CODEX_HOME` avec les comptes en J6d.
- l. 271–302 intégrations dédiées : lancement et état (OSC 7501, titre, processus) en J6a pour tous ; omp (l. 296) en
  J6b (extension, reprise) ; hooks, ACP, transcriptions et modèles des autres → **J14** (hooks) et **J7** (ACP) ;
  l. 284 clés DeepSeek et l. 294 MiniMax (`[undocumented]`) → **J14** avec le stockage sûr.
- l. 303 agents du catalogue seul → J6a.
- l. 304 machine éveillée → J6c (macOS) ; Linux et Windows → **J14**.
- l. 305 avatars des bots → **J13**.

**Orca : comptes, limites, statistiques** :
- l. 309 élément Limites → J6d. l. 310 service d'interrogation : Claude et Codex en J6d, autres → **J14**.
- l. 311 usage OAuth de Claude (`[undocumented]`) → **J14** : il faut lire le jeton de Claude au trousseau, et le
  démon non signé redemanderait l'accès à chaque reconstruction ; J6d lit les mêmes fenêtres par le `statusLine`.
- l. 312 usage et crédits de Codex → J6d par `codex app-server`.
- l. 313–318 usages Cursor, Grok, Antigravity, Copilot, ZCode, OpenCode Go → **J14** (`[undocumented]`, agents non
  utilisés par le propriétaire ; règle §18 tenue là).
- l. 319 comptes Claude, l. 320 comptes Codex → J6d ; historique partagé entre comptes de Codex → **J14**.
- l. 321 comptes gérés d'autres fournisseurs et bascule automatique → **J14** ; J6d propose la bascule à la main.
- l. 322 comptes Antigravity → **J14**. l. 323 page des comptes → J6d.
- l. 324 statistiques Claude, l. 325 Codex, l. 328 scan et cache → J6d ; l. 326 OpenCode, l. 327 Muse → **J14**.
- l. 329 carte d'usage à partager (image) → **J14**. l. 330 flux de statistiques de sessions et de PR → **J14**.
- l. 331 minuteur du cache d'invite → J6d.
- l. 332 compte Orca (`[cloud]`) → **écarté** (architecture §18 : pas de backend) ; l. 333 avis de déconnexion
  inattendue (du compte Orca) → **écarté** avec lui.

**Orca : notifications, attention, voix** :
- l. 337 notifications : agent et vérifications en J6c ; mise à jour disponible → **J14** ; sons personnalisés →
  **J14**.
- l. 338 focus en J6c ; présence (absent) → **J11** (elle sert au routage vers le mobile).
- l. 339 sourdine par espace, sonnerie persistante, marquer non lu → J6c ; filtres par machine → **J11**.
- l. 340 badge du Dock → J6c ; lanceur Linux → **J14**.
- l. 341 icône de barre des menus et réduction → **J14** (gpui 0.3 n'a pas d'API d'icône d'état).
- l. 342 indicateurs d'attention → J6c.
- l. 343–345 dictée → **J14**. l. 346 animal animé → **J14**.
- l. 347 avis de performance → **J14**. l. 348 gestionnaire de ressources par agent → **J14** (J4d a l'élément
  Ressources).

**T3Code** :
- l. 352 CLIProxyAPI, l. 353 sources de quota HTTP, l. 355 quotas mis en commun → **J14** (pas de client HTTP ;
  `[undocumented]`). l. 354 prix personnalisés → J6d. l. 356 pression mémoire dans les clients → **J11**.

**Reports entrants** :
- **J3** : agent, invite, modèle, effort dans « Nouvel espace » → J6b ; `wait-for-setup` → J6b ; renommage de branche
  et de titre → J6e et J6b ; pastilles de carte → J6c ; agent qui garde l'espace éveillé → J6c ; fermeture des
  sessions à la suppression → J6b ; reprise des sessions Conductor → **J14** (jamais utilisé) ; fichiers de confiance :
  Codex en J6b, Claude écarté (§5.5) ; notes publiées par les agents → **J8** (CLI).
- **J4** : titre depuis la session → J6b ; `◌` et attention dans le titre → J6c ; « a besoin de vous » dans ⌘J → J6c
  ; coffre des sessions → J6e (panneau Sessions) ; Limites et machine éveillée dans la barre d'état → J6d, J6c ;
  fenêtre compagne « tableau de bord » d'Orca → remplacée par la section Agents (J6c) et la vue `stats` (J6d) ; nom de
  la commande dans la confirmation de J4a → J6a (`Probe.command`).
- **J5** : l. 209 génération → J6e ; l. 211–212 cible agent et livraison → J6e ; l. 213 attribution → J6e ; l. 222
  envoi des vérifications à un agent → J6e ; l. 238 guides de revue → J6e ; résolution de conflit par un agent → J6e ;
  choix d'agent dans `issueCommand` → J6b ; bloquant `live-agent` de J5e → J6c ; règle de nettoyage « travailleurs
  d'orchestration » → **J10**.

## 9. Décisions prises par Claude (à relire)

Chaque décision porte son coût si elle est fausse.

1. Décision : **état par quatre sources, hooks d'abord puis OSC 7501, titre, processus** — pourquoi : règle d'Orca ;
   7501 ne donne pas de session. *Coût* : deux chemins à maintenir pour Claude et Codex.
2. Décision : **hooks transportés par `nyris hook` (socket, jeton de la CLI), dossier d'attente en repli, jeton par
   terminal** — pourquoi : aucun serveur HTTP ; l'événement est réduit avant de quitter le hook. *Coût* : un
   lancement de binaire par événement (~5 ms) ; les événements d'outil sont asynchrones et peuvent arriver en retard.
3. Décision : **hooks dans la configuration globale, inertes hors de Nyris, marqués, jamais par-dessus Orca** —
   pourquoi : le propriétaire tape `claude` à la main. *Coût* : un shell de plus par événement hors de Nyris ; un
   fichier de l'utilisateur modifié (sauvegarde, retrait exact).
4. Décision : **`statusLine` enchaîné, pas remplacé** — pourquoi : celui d'Orca ou de l'utilisateur continue de marcher
   et Nyris reçoit les limites. *Coût* : un script de plus à chaque rafraîchissement de la ligne de Claude, même hors
   de Nyris.
5. Décision : **approbation des hooks et confiance de Codex par `codex app-server` (`hooks/list`,
   `config/batchWrite`)**, pas de TOML édité à la main — pourquoi : le code de Codex calcule et écrit. *Coût* : dépend
   d'une API dite expérimentale ; repli : Codex demande lui-même l'approbation.
6. Décision : **aucune écriture de la confiance de Claude** (`~/.claude.json`) — pourquoi : l'approbation par dépôt
   couvre ses worktrees ; le fichier est réécrit en continu. *Coût* : une question de Claude par dépôt jamais ouvert.
7. Décision : **Nyris fixe `--session-id` des Claude qu'il lance, et relance chaque session non finie au premier
   OSC 133 A après une restauration**, effort et permission rejoués, identifiant et dossier validés — pourquoi :
   condition de reprise ; la reprise marche même hooks coupés pour ce que Nyris lance. *Coût* : un agent lancé à la
   main avec hooks coupés n'est pas repris ; les 44 autres agents ne sont pas repris avant J14.
8. Décision : **omp par une extension Nyris**, comme Orca — pourquoi : seule voie vers son identifiant de session.
   *Coût* : une API d'extension relue chez Orca, à vérifier sur `omp --help` au plan.
9. Décision : **l'agent démarre dans un shell** (commande écrite au premier OSC 133 A) — pourquoi : Orca ; shell
   retrouvé à la sortie ; même chemin que la reprise. *Coût* : 0,1 à 2 s de plus avant l'agent.
10. Décision : **permission par défaut = celle de la CLI**, accès complet seulement sur choix — pourquoi : habitude du
    propriétaire. *Coût* : plus de demandes de permission qu'avec le défaut d'Orca.
11. Décision : **limites par les voies documentées** (`statusLine`, `codex app-server`) ; OAuth de Claude en J14 —
    pourquoi : aucun identifiant lu, aucun trousseau sollicité. *Coût* : pas de limites Claude sans session récente,
    ni pour un compte non abonné.
12. Décision : **notifications par gpui depuis un `Nyris.app` de développement** (`scripts/macos-dev-app.sh`) —
    pourquoi : `UNUserNotificationCenter` exige un paquet ; `osascript` attribue la notification à Script Editor.
    *Coût* : lancer Nyris depuis le paquet pour les avoir ; signature ad hoc : l'autorisation est redemandée à chaque
    reconstruction (architecture §12) ; rien quand l'app est fermée (ntfy en J11).
13. Décision : **réglages de notification, badge et machine éveillée aux défauts d'Orca** (fin et besoin activés,
    sonnerie, badge et éveil désactivés, supprimées sous les yeux) — pourquoi : défauts éprouvés. *Coût* : l'éveil est
    à activer pour les longues nuits d'agents.
14. Décision : **génération sans outils, sans hooks, sans session**, `haiku` par défaut, budget de 200 000 octets —
    pourquoi : `-p` approuve le dossier et lancerait les hooks du dépôt. *Coût* : l'agent ne peut pas lire de fichier
    hors du diff fourni.
15. Décision : **envoi à un agent côté démon, attente du repos, amorce tapée pour Claude, livraison par empreinte
    de l'invite** — pourquoi : l'app peut fermer ; Claude suit un collage seulement si une ligne tapée le demande
    (Orca). *Coût* : sans hooks, la livraison n'est jamais confirmée.
16. Décision : **attribution par empreinte des lignes ajoutées, calculée dans le hook** — pourquoi : rien de code en
    base ; une retouche humaine rend la ligne humaine. *Coût* : écritures par shell non vues ; faux positifs sur une
    ligne identique.
17. Décision : **comptes par dossiers isolés, connexion dans un terminal, pas de bascule automatique** — pourquoi :
    Nyris ne voit aucun identifiant ; une transcription de Claude ne change pas de compte. *Coût* : changer de compte
    au milieu d'une session demande une nouvelle session.
18. Décision : **pas de variables d'environnement par agent, ni importées d'Orca** — pourquoi : souvent des clés en
    clair. *Coût* : une clé d'API passée par Orca est à remettre dans le profil du shell.
19. Décision : **une seule migration `0011` pour J6** — pourquoi : plans parallèles. *Coût* : tables créées avant
    leur plan.
20. Décision : **raccourci unique ⌘⌥T (macOS)** — pourquoi : celui d'Orca ; aucun défaut sûr ailleurs. *Coût* : palette
    sous Linux et Windows ; ⌥T à vérifier sous AZERTY.
21. Décision : **reports** : chat, ACP et serveur d'app par terminal en J7 ; équipes et orchestration en J10 ;
    hibernation, présence et filtres par machine en J11 ; avatars de bots en J13 ; autres agents, autres usages,
    OAuth de Claude, dictée, barre des menus, mises à jour des CLI et stockage sûr en J14 ; compte Orca écarté —
    pourquoi : chacun dépend de son jalon, ou sert des agents que le propriétaire n'utilise pas (§8). *Coût* : ces
    lignes attendent.
22. Décision : **découpage J6a → (J6b ∥ J6c) → (J6d ∥ J6e)**, 54 tâches — pourquoi : J6a livre les états seul ;
    intégrations et attention ne se touchent pas ; limites et revue dépendent des intégrations de J6b. *Coût* : la
    condition de reprise n'est vérifiable qu'à la fin de J6b.
