# J7 — Mode chat : conception

Date : 2026-12-24. Spec parente : `2026-12-17-nyris-architecture-design.md` (§7 données, §14 statut des agents, §18
tri du backlog). Specs voisines : `2026-12-24-j6-agents-design.md` (catalogue, états, sessions, reprise, attention,
limites, comptes, génération, envoi à un agent, panneau Sessions ; §2 non-objectifs et §8 reports vers J7),
`2026-12-24-j5-git-design.md` (§5.7 diff, §5.8 envoi au terminal et en-tête « Contenu non fiable », §5.14 revue et
vérifications, §8 l. 239 vers J7), `2026-12-24-j4-onglets-splits-fenetres-design.md` (feuille `view`, palette de saut
⌘J, renommage d'onglet), `2026-12-21-j3-projets-sidebar-design.md` (confiance des scripts), `2026-12-18-j2-terminal-
design.md` (environnement de connexion, image collée). Plans : les plans J6 sont en cours d'écriture ; seul `2026-12-24-j6d-limites.md` est apparu pendant la
rédaction (lu pour son en-tête : `CodexRpc` de J6b). J6e, dont J7 suit les numéros, n'y est pas : les numéros de J7
sont laissés aux plans (§3).

Code lu sur `j3-projets` : `Cargo.toml` (dépendances du workspace) et ceux des crates, `proto/nyris/v1/daemon.proto`
(`StreamData`, `Event`, capacités), `nyris-daemon/src/projects/{git,trust}.rs` (groupe de processus, SIGTERM puis
SIGKILL, job Windows ; confiance par empreinte), `nyris-daemon/src/terminals/login_env.rs`, `nyris-app/src/keymap/
defaults.rs`, arborescence de `nyris-app/src/terminal/`. Orca lu au commit `aa011193` (MIT) : `src/main/claude/
{claude-stream-json-connection,claude-agent-sdk-loader,claude-goal-journaling}.ts`, `src/main/codex/app-server/`
(liste, `codex-app-server-session.ts`, `shared-servers/codex-shared-server-key.ts`), `src/main/acp/` (liste ; l'en-tête
Apache-2.0 du schéma généré `generated/`), `src/main/acp/launch/acp-launch-command.ts`, `src/shared/agent-launch/
catalog/acp-chat-command-display.ts`, `src/main/native-chat/` (liste ; notes de `conversation-adoption/`),
`src/main/provider-process/` (liste), `src/main/jsonl-rpc/` (liste), `src/shared/settings/{default-native-chat-settings,
default-global-settings,host-owned-settings}.ts`, `src/shared/native-chat/settings/native-chat-idle-stop.ts`,
`src/shared/keybindings/definitions-core-4.ts`. gpui-component 1.0.0 et gpui-base 1.0.0 (Apache-2.0) lus pour le rendu
: `message.rs`, `message_scroller.rs`, `text/` (`TextView::markdown`, `TextViewState::push_str`, `stream_fade`),
`questionnaire/` (`with_multiple`, `with_freeform`), `attachment.rs`, `diff/`, `input/` (`auto_grow`, complétion et
suggestion en ligne de l'éditeur). CLI consultées par leur seul `--help` : `claude`, `codex` (codex-cli 0.179.0),
`codex app-server`, `codex app-server generate-json-schema`, `codex resume`, `gemini`, `opencode`, `omp` ; aucune
commande réseau, aucune lecture d'identifiants. Documentation publique : code.claude.com/docs/en/agent-sdk
(streaming-output, user-input, références TypeScript et Python), DeepWiki de `claude-agent-sdk-python` (MIT : protocole
de contrôle, `subprocess_cli.py`, `query.py`), github.com/openai/codex (`codex-rs/app-server/README.md`,
`app-server-protocol` v2 : `thread.rs`, `ServerNotification.ts`), agentclientprotocol (schéma v1, `method_dispatch.rs`,
RFD « elicitation »). T3Code n'est pas dans `.refs/` : ses lignes sont conçues depuis le backlog seul. Aucun code GPL
lu (crates `terminal`, `terminal_view`, `settings`, `workspace`, `pane`, `git`, `git_ui`, `agent`, `agent_ui` et `acp`
de Zed, Kitty, Ghostty).

**Mode de décision.** Le propriétaire est absent et a délégué toutes les décisions de J7. Elles sont tranchées depuis
ses habitudes, en choisissant entre Orca, T3Code, Claude Code et Codex. Habitudes : Orca tous les jours, un worktree
par tâche, Claude Code et Codex tapés à la main dans des terminaux, beaucoup d'agents en parallèle, Mac AZERTY.
`claude`, `codex`, `omp`, `gemini` et `opencode` sont installés. Chaque choix est écrit « Décision : … — pourquoi » et
relevé au §9 avec son coût en cas d'erreur. Le dépôt est public : aucun chemin, compte ni réglage du propriétaire
n'apparaît ici.

## 1. Intention

- **Un agent qu'on lit au lieu d'un terminal qu'on déchiffre.** Réponses en Markdown rendu, code coloré, appels
  d'outil repliés en une ligne, modifications en diff, demandes de permission et questions en cartes cliquables.
- **Le terminal reste la maison.** Chaque agent s'ouvre en terminal par défaut ; un chat se choisit par agent ou par
  onglet, et ⌘⇧J fait passer une même session du terminal au chat et retour, sans perdre la conversation.
- **Rien de perdu.** Un chat vit dans le démon : fermer l'app ne l'arrête pas ; un redémarrage le reprend sur sa
  session ; un tour interrompu reprend son travail.
- **Les mêmes agents, par leur protocole.** Claude par `stream-json`, Codex par son serveur d'app, Gemini, OpenCode et
  omp par ACP. L'interface montre ce que chaque agent sait faire et cache le reste.
- **Les agents suivent leur PR** (report de J5) : une vérification en échec ou une revue de robot repart vers l'agent
  qui a écrit la branche, encadrée comme contenu non fiable.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs.** À la fin de J7 :
1. une **supervision des processus d'agent** dans le démon (groupe, drain des sorties, arrêt gradué, garde
   d'orphelins) et un **pair JSON-lines** commun aux trois protocoles (l. 265, 266, 367) ;
2. un **chat Claude** par `stream-json` direct depuis Rust, sans SDK (l. 267) ;
3. un **chat Codex** par un `codex app-server` par chat (l. 269) ;
4. un **client ACP** pour Gemini, OpenCode et omp (l. 271, 276, 296, 366) ;
5. une **vue `chat`** : transcription, Markdown en flux, outils, réflexion, agents secondaires, résumé de tour, puces de
   fichiers, cartes de PR (l. 364, 373, 377) ;
6. un **composer** : mentions de fichiers, commandes et skills, images, brouillons, file d'attente et pilotage,
   réserve, citation, puces de contexte, suggestion d'invite (l. 368, 369, 404–408) ;
7. des **contrôles par capacité** : modèle, effort, permission, mode Plan, bifurcation (l. 370–372, 415) ;
8. la **bascule chat ↔ terminal** et la surface par défaut par agent (l. 364, 365) ;
9. le **cycle de vie** : arrêt au repos, reprise après redémarrage, reprise après limite, puce de reprise, erreurs
   actionnables, nommage, archivage, apparence (l. 378–387, 403) ;
10. l'**historique** (panneau Sessions de J6e étendu), la **recherche** plein texte et le **passage de relais** (l. 391–393,
    401) ;
11. la **surveillance de PR** (J5 l. 239) ;
12. tout le reste des lignes 358 à 416 de `docs/features.md` et des reports vers J7, ou déplacé avec sa raison (§8).

**Non-objectifs** :
- rendus HTML dans le chat (visuels, MCP Apps, outil d'artefact de Claude), aperçus de liens → J12 (navigateur intégré)
  ;
- même invite à plusieurs modèles, délégation entre fournisseurs, chat latéral, fil d'activité → J10 ;
- ACP et intégrations des 41 autres agents du catalogue, import de transcriptions étrangères → J14 ;
- lecture à voix haute, cartes de secret, correcteur orthographique, variables d'environnement par chat → J14 ;
- CLI `nyris search` et `nyris chat …` → J8.

**Anti-objectifs** :
- un identifiant d'agent lu, copié ou journalisé (règle de J6) ;
- un chat lancé dans un dépôt dont l'utilisateur n'a pas accepté les hooks et serveurs MCP (`-p` saute la question de
  confiance de Claude, §5.15) ;
- deux processus qui écrivent la même session (Codex ne verrouille pas ses fils, note d'Orca) ;
- un chat lancé ou relancé en accès complet sans que l'utilisateur l'ait choisi ;
- une copie des transcriptions des fournisseurs dans Nyris, ou du texte de conversation en clair dans la base hors de ce
  que l'utilisateur a tapé ou va relire avant d'envoyer (brouillons, dont le résumé d'un relais, file, réserve) ;
- un texte d'hébergeur (journal de CI, commentaire de robot) envoyé à un agent sans l'en-tête « Contenu non fiable » ;
- une commande ou un contrôle affiché qu'un agent ne sait pas faire (il est masqué, pas grisé puis en échec) ;
- un client HTTP, un crate nouveau, un Node.js ou une CLI d'agent téléchargés par Nyris ;
- du code GPL lu ou repris.

## 3. Contraintes

- **Numéros du protocole et migration.** Les plans J6 ne sont pas encore écrits : les numéros de `Request`,
  `Response`, `Event` et des champs ajoutés, et le numéro de migration de J7, **suivent ceux de J6e** et sont arrêtés
  par J7a au moment de son contrat. Cette spec ne donne que des noms.
- **Protocole additif**, nouveau fichier `proto/nyris/v1/chat.proto` (feuille, importée par `daemon.proto`), qui importe
  `agent.proto` (J6) pour `AgentState` et `AgentLaunch`. Deux capacités :
  - `chat.v1` : chats, flux, envoi, réponses aux cartes, options, bascule, composer (J7a à J7e) ;
  - `chat.history.v1` : recherche, passage de relais, surveillance de PR (J7f).

  Un client sans `chat.v1` ne voit aucun chat ; les états des chats restent visibles dans la section Agents par
  `agent.v1`. Une app J7 face à un démon plus ancien masque « Nouveau chat » et ⌘⇧J, avec le toast « Démon trop
  ancien » de J4 §5.3.
- **Flux vers l'app par `StreamData`** (J0, déjà utilisé par `TerminalAttach`) : un chat attaché reçoit ses
  changements dans des trames de son `stream_id`. Trame : 16 Mio ; un élément plus gros est tronqué par le démon (§5.4).
- **Pas de client HTTP, aucun crate nouveau** (J5 §3, J6 §3). Les trois protocoles sont écrits à la main sur
  `serde_json` et `tokio::process`, déjà dans le démon. Le crate `agent-client-protocol` (Apache-2.0) n'est pas pris :
  le client tient en peu de messages (§5.6).
- **Rendu.** gpui-component 1.0.0 fournit déjà ce qu'il faut ; aucune feature nouvelle hors de celles de J5 :
  - `MessageScroller` (liste virtualisée, suit la fin, `append`, `splice`, `remeasure_items`, bouton « Aller en bas ») ;
  - `TextView::markdown` sur un `TextViewState` alimenté par `push_str` (analyse incrémentale regroupée, `stream_fade`
    à 30 images par seconde) ;
  - `Message` / `MessageGroup` sans `Bubble` ; `questionnaire` (choix multiple, réponse libre) ; `attachment` ;
  - vue `diff` (J5 §5.7) ; coloration des blocs de code par le surligneur tree-sitter, avec les 12 features de langue
    ajoutées par J5a (pas encore dans le `Cargo.lock` de `j3-projets`).
- **Licences.** Valeurs et règles d'Orca créditées dans `THIRD_PARTY_NOTICES.md` (défauts du chat, durée d'arrêt au
  repos et ses choix, raccourci ⌘⇧J, commandes ACP, texte d'invite de correction des vérifications). La ligne 366 porte
  `[license]` parce que le schéma ACP généré d'Orca est sous Apache-2.0 : Nyris n'en reprend rien et écrit ses types
  depuis la documentation du protocole. Le crate `acp` de Zed (GPL) n'est pas lu.
- **Machine du propriétaire.** macOS 27, AZERTY. Un processus d'agent par chat vivant ; l'arrêt au repos (§5.12) borne
  leur nombre ; au plus deux agents lourds pendant la construction (règle de J5).

## 4. Approches considérées

**Parler à Claude** :

| | Forme | Pour | Contre |
|---|---|---|---|
| A. SDK TypeScript (Orca : `@anthropic-ai/claude-agent-sdk`, `pathToClaudeCodeExecutable` = la CLI installée) | Node dans le démon | API documentée, suivie par Anthropic | un runtime Node, un SDK embarqué : contraire à « aucune CLI ni runtime embarqués » |
| **B. `stream-json` direct depuis Rust** (décision) | `claude -p --input-format stream-json --output-format stream-json`, protocole de contrôle sur stdin/stdout | aucune dépendance, la CLI de l'utilisateur, même flux que le SDK | le protocole de contrôle (`can_use_tool`, `interrupt`, `set_model`) n'est décrit que par le code des SDK |
| C. Lire la TUI dans un PTY | rien à apprendre | illisible, fragile |

Décision : **B** — pourquoi : le SDK n'est qu'un client de ce flux (il lance la CLI avec ces drapeaux) ; Nyris n'a ni
Node ni npm. Le protocole de contrôle est figé par des fixtures (§5.3).

**Parler à Codex** :

| | Pour | Contre |
|---|---|---|
| **Un `codex app-server` par chat** (décision, « par terminal » du backlog) | chaque chat a son environnement, son `CODEX_HOME`, son arrêt ; un plantage n'emporte qu'un chat | un processus par chat vivant (borné par l'arrêt au repos) |
| Serveurs partagés par compte (Orca : `shared-servers/`, une soixantaine de fichiers, environnement par fil via `shell_environment_policy.set`) | moins de processus | file, baux, routage, garde de mémoire ; un environnement commun, le piège que J6 a dû contourner pour les hooks |
| `codex exec --json` par tour | simple | ni approbation, ni pilotage, ni reprise vivante |

**Autres agents** : ACP natif (`gemini --acp`, `opencode acp`, `omp --mode acp`, vus dans leur `--help`) contre
adaptateurs Node (Orca télécharge un Node géré pour certains, l. 362). Décision : **ACP natif seulement** — pourquoi :
les trois agents installés le parlent eux-mêmes ; Claude et Codex ont leur propre protocole ; aucun adaptateur ne sert.

**Où vivent les processus de chat** :

| | Pour | Contre |
|---|---|---|
| **Enfants du démon** (décision) | le démon possède déjà l'état ; l'app peut fermer | un redémarrage du démon (mise à jour) les arrête |
| Sous le pty-host (Orca : « runs under the terminal daemon where it can ») | survivent au démon | un protocole de tubes non-PTY à ajouter au pty-host |
| Dans l'app | rien de neuf | fermer l'app arrête le chat |

Décision : **enfants du démon, reprise par l'identifiant de session** — pourquoi : un redémarrage du démon est rare
(mise à jour) et la reprise d'un tour interrompu existe de toute façon pour le redémarrage de la machine (§5.12). *Coût*
: un tour en cours pendant une mise à jour du démon est coupé puis repris.

**Historique d'un chat** :

| | Pour | Contre |
|---|---|---|
| Journal propre de Nyris (Orca : `agent-session-journal`) | format stable | une copie de chaque conversation, code compris |
| **Historique du fournisseur** (décision) : transcription de Claude, `thread/resume` de Codex, `session/load` d'ACP | aucune copie ; c'est déjà ce que la reprise de J6 utilise | le format des transcriptions de Claude n'est pas documenté ; un agent ACP sans `loadSession` n'a pas d'historique après redémarrage |

La transcription de Claude porte les mêmes messages que `stream-json` (`type: user|assistant`, `message` au format de
l'API) : un seul convertisseur sert au flux vivant et à l'historique. Les seuls éléments propres à Nyris (permission
accordée, envoi de surveillance, erreur) sont gardés en base sans contenu (§5.18).

## 5. Conception

### 5.1 Vocabulaire

- **Chat** : une conversation d'un agent affichée par Nyris, attachée à un espace ; elle a une **session** (J6) et, quand
  elle vit, un **processus d'agent**. **Surface** : terminal ou chat. **Tour** : d'un message de l'utilisateur à la fin
  de la réponse.
- **Élément** : une unité de la transcription (message de l'utilisateur, texte de l'agent, réflexion, appel d'outil,
  carte de permission, question, plan, avis de Nyris, résumé de tour).
- **Capacité** : ce qu'un agent sait faire, lu à son initialisation (§5.7). Un contrôle sans capacité est masqué.
- **Pilotage** : un message envoyé pendant un tour et pris par l'agent au prochain point d'arrêt. **File** : un message
  gardé jusqu'à la fin du tour.

### 5.2 Supervision des processus (l. 265, 266)

- Décision : **la garde de processus de `projects/git.rs` est extraite dans un module commun du démon** (`process.rs`)
  et sert aux chats, à l'exécuteur de génération (J6e) et au `codex app-server` des limites (J6d) — pourquoi : elle
  fait déjà le groupe de processus (`process_group(0)`), SIGTERM puis SIGKILL après un délai, le job Windows et le
  repli `kill_on_drop` sans runtime.
- **Lancement** : environnement de connexion du démon (J2, `login_env.rs`) **sans les variables `NYRIS_*`** (J6 §5.3 :
  les hooks de Nyris restent muets dans un chat, l'état vient du flux), plus `CLAUDE_CONFIG_DIR` ou `CODEX_HOME` du
  compte (J6d) ; dossier = celui de l'espace ; stdin, stdout tubés ; stderr gardé dans un anneau de 64 Kio pour les
  erreurs (§5.13).
- **Arrêt** : fermer stdin (Claude, Codex et les agents ACP sortent sur fin d'entrée), attendre 3 s, puis SIGTERM au
  groupe, puis SIGKILL après 3 s.
- **Orphelins.** Décision : **le démon note le pid et l'heure de démarrage de chaque processus de chat** (`chats.pid`,
  `chats.pid_started_at`) **et, à son démarrage, tue le groupe de ceux qui vivent encore avec la même heure** —
  pourquoi : un démon tué (SIGKILL, plantage) laisse ses enfants ; la fin d'entrée suffit d'habitude, l'heure de
  démarrage empêche de tuer un pid réutilisé.
- **Relais** (l. 266) : le démon est le relais. L'app ne parle jamais à l'agent ; fermer l'app ne change rien au
  processus ni au tour en cours. Les clients mobiles (J11) passeront par le même flux.

### 5.3 Pair JSON-lines (l. 367)

Un seul lecteur-écrivain pour les trois protocoles (Orca : `jsonl-rpc/`). Il généralise le client `CodexRpc` que J6b
écrit pour `codex app-server` (approbations des hooks, limites de J6d) : un seul code pour tous les tubes JSON.
- **Cadrage** : une ligne = un objet JSON. Décision : **ligne plafonnée à 32 Mio ; au-delà, la ligne est lue jusqu'au
  bout sans être gardée et devient l'élément « Élément trop volumineux (48 Mio) ignoré »** — pourquoi : un `Read` de
  Claude sur un gros fichier produit une ligne énorme ; garder le flux vivant vaut mieux que de couper le chat (Orca :
  `peer-oversized-record.ts`).
- **Dialectes** :
  - JSON-RPC 2.0 avec en-tête `jsonrpc` (ACP) ou sans (serveur d'app de Codex) ; corrélation par `id` ; requêtes du
    serveur (approbations) traitées comme des cartes ;
  - Claude : messages `type` libres plus `control_request` / `control_response` corrélés par `request_id`.
- **Délais** : poignée de main 30 s ; requête de contrôle 60 s ; aucun délai sur un tour.
- **Fixtures.** Décision : **chaque dialecte est figé par des fixtures capturées au plan** — Claude par une session
  réelle sur une machine de développement avec un `CLAUDE_CONFIG_DIR` de test, comparée au code du SDK Python (MIT) ;
  Codex par `codex app-server generate-json-schema --experimental` (local) ; ACP par le schéma publié — pourquoi : le
  protocole de contrôle de Claude n'apparaît que dans le code des SDK, et `--permission-prompt-tool` n'est cité par
  `claude --help` qu'en passant (sous `--permission-prompts`). **Non vérifié avant le plan** : la forme exacte de
  `control_request` et le drapeau `--permission-prompt-tool stdio`.

### 5.4 Modèle commun d'un chat

- **Éléments** (`ChatItem`, oneof) : `user` (texte, images, puces de contexte), `agent_text` (Markdown, en flux),
  `reasoning` (repliée), `tool` (nom, résumé d'une ligne, entrée, sortie, état, durée, `parent` pour un agent
  secondaire), `edit` (chemin, patch unifié), `permission`, `question`, `plan_approval`, `plan` (étapes), `notice`
  (avis de Nyris), `turn_summary`, `pr_card`, `error`.
- **Tours** : début, fin, raison (`end_turn`, `interrupted`, `error`, `limit`), jetons et coût si l'agent les donne.
- **Capacités** (`ChatCapabilities`, lues à l'initialisation et à chaque changement) : `steer`, `queue`, `interrupt`,
  `fork`, `fork_at_message`, `plan_mode`, `permission_levels`, `set_model`, `set_effort_live`, `images`,
  `slash_commands`, `suggestions`, `history`, `switch_to_terminal`.
- **Mémoire du démon** : les 2 000 derniers éléments d'un chat vivant, 32 Mio au plus ; la sortie d'un outil est
  gardée sur ses 256 derniers Kio (« Sortie tronquée — 3,2 Mio »). Plus haut, « Charger les messages précédents »
  relit l'historique du fournisseur.
- **Flux** : `ChatAttach { chat_id, after_seq }` rend un `stream_id` ; le démon envoie l'état complet puis des
  `ChatDelta` (élément ajouté, remplacé, texte ajouté à un élément) numérotés par chat, regroupés toutes les 50 ms.
  Un client qui revient avec `after_seq` ne reçoit que la suite si le démon l'a encore, sinon l'état complet.
- **État de l'agent** : décision : **`AgentState` de J6 devient l'état d'une cible, terminal ou chat**
  (`AgentChanged` gagne `chat_ids`, `ChatInfo.agent`), et les états d'un chat viennent du flux — pourquoi : pastilles,
  section Agents, ⌘J « A besoin de vous », titre de fenêtre et notifications de J6c marchent alors pour les chats sans
  code de plus. Correspondance :

  | Flux | État |
  |---|---|
  | tour commencé | `working` |
  | carte de permission ou d'approbation de plan ouverte | `blocked{permission}` |
  | question ouverte | `blocked{question}` |
  | fin de tour | `done`, puis `idle` une fois vu (règle de J6) |
  | tour en échec, processus mort sans demande | `error` |

- **Sessions** : un chat a une ligne `agent_sessions` (J6) avec `chat_id` au lieu de `terminal_id`. Décision : **une
  session n'a qu'un écrivain** — le démon tient `agent_sessions.live_owner` (terminal ou chat) ; lancer un chat ou une
  reprise sur une session qui a déjà un écrivain est refusé (`session_busy`, « Ouverte dans <onglet> — Aller ») ; un
  `SessionStart{source: resume}` de hook sur une session tenue par un chat affiche dans les deux « Deux processus écrivent
  cette session » avec « Arrêter le chat » — pourquoi : Claude et Codex divergent en silence quand deux processus
  écrivent la même conversation (note d'Orca, `structured-agent-session-history-adoption.ts`).

### 5.5 Claude (`stream-json`, l. 267)

- **Lancement** (catalogue de J6, entrée `claude`, mode chat) :

  ```
  claude -p --input-format stream-json --output-format stream-json --verbose
         --include-partial-messages --replay-user-messages --permission-prompt-tool stdio
         --forward-subagent-text --prompt-suggestions
         (--session-id <uuid v4> | --resume <id>) [--model m] [--effort e] [--permission-mode p]
         [--allow-dangerously-skip-permissions]
  ```

  - `--session-id` choisi par Nyris pour un chat neuf (J6 §5.6) ;
  - `--replay-user-messages` : chaque message envoyé revient sur stdout, ce qui confirme qu'un message en file ou de
    pilotage a été pris ;
  - `--allow-dangerously-skip-permissions` seulement si l'utilisateur a choisi « Accès complet » (§5.9) ;
  - `--prompt-suggestions` : un `prompt_suggestion` après chaque tour (§5.10) ;
  - `--forward-subagent-text` : le texte des agents secondaires arrive avec `parent_tool_use_id` (§5.11).
- **Entrée** : un message `{"type":"user","message":{"role":"user","content":[…]}}` par envoi ; images en blocs
  `image` base64 (5 Mio au plus par image, refusée au-delà avec « Image trop grande pour Claude (7,1 Mio) »).
- **Sortie** : `system/init` (version, modèle, outils, `slash_commands`, skills, agents, mode de permission) donne les
  capacités ; `stream_event` donne les deltas de texte et de réflexion ; `assistant` et `user` donnent les blocs
  complets (texte, `tool_use`, `tool_result`) ; `result` clôt le tour (coût, jetons, `terminal_reason`).
- **Contrôle** : `interrupt` (Échap), `set_permission_mode`, `set_model` ; requêtes entrantes `can_use_tool`
  (permissions et `AskUserQuestion`, §5.9). Un événement de contrôle inconnu est refusé poliment (réponse d'erreur), jamais
  ignoré en silence : la CLI attendrait.
- **SDK** (l. 267, « chargeur du SDK ») : **remplacé** par ce flux direct ; rien à charger.
- **Limites** : un éventuel `rate_limit_event` du flux nourrit `usage_readings` de J6d (même champs que le
  `statusLine`) ; vérifié sur fixture.
- **Hooks** : `-p` lance les hooks de l'utilisateur et du dépôt. Ceux de Nyris sont muets (pas de `NYRIS_HOOK`), ceux
  d'Orca sont inertes hors d'Orca. Ceux du dépôt imposent la question de confiance du §5.15.
- **Historique** (reprise, bascule, « Charger les messages précédents ») : la transcription de la session
  (`transcript_path` vu par les hooks ou le `statusLine` de J6, sinon le chemin du projet sous le dossier du compte),
  lue par le convertisseur du flux ; une ligne illisible devient « Élément illisible » sans bloquer (règle de J6d).
- **Journal d'objectifs** (l. 267, Orca : `claude-goal-journaling.ts`) : les messages `system` d'objectif et
  d'avancement sont affichés comme des avis ; aucun journal à part.
- **Attribution** (J6e §5.14) : le démon calcule les empreintes des lignes ajoutées depuis les `tool_use` d'écriture
  du flux (`Write`, `Edit`, `MultiEdit`), avec la fonction de J6e déplacée dans `nyris-runtime`. Aucun hook n'est
  nécessaire.

### 5.6 Codex (`codex app-server` par chat, l. 269)

- **Lancement** : `codex app-server` (transport stdio par défaut), `CODEX_HOME` du compte, sans `NYRIS_*`. Décision :
  **pas de `--no-daemon` sur cette sous-commande** — pourquoi : `codex app-server --help` (0.179.0) ne le montre pas ;
  il n'existe que sous `codex` et `codex resume`. Le serveur en stdio est déjà privé au chat. **Non vérifié** : qu'il ne
  délègue jamais au serveur partagé démarré par la TUI ; vérifié au plan sur fixture.
- **Poignée de main** : `initialize` avec `clientInfo` Nyris et `experimentalApi: true` (Orca le passe aussi ; la
  politique d'approbation par fil est marquée expérimentale dans `thread.rs`), puis `initialized`. La version est lue
  dans la réponse ; une méthode absente (`-32601`) masque sa capacité.
- **Fils et tours** : `thread/start { cwd, model, approvalPolicy, sandbox }`, `thread/resume { threadId }` (rend les
  tours passés et rejoue les éléments du tour en cours : c'est l'historique), `turn/start { input }` avec texte et
  `localImage`, `turn/interrupt { threadId, turnId }`. Pilotage par `turn/steer { threadId, input, expectedTurnId }`
  (`app-server-protocol` v2, `turn.rs` : refusé si le tour actif a changé), file sinon.
- **Éléments** : `item/started`, `item/completed`, `item/agentMessage/delta`, `item/reasoning/summaryTextDelta`,
  `item/commandExecution/outputDelta`, `item/fileChange/patchUpdated`, `item/mcpToolCall/progress` ; `turn/diff/updated`
  donne le diff du tour (§5.11) ; `turn/plan/updated` les étapes ; `thread/name/updated` le titre ;
  `thread/prediction/updated` la suggestion d'invite ; `account/rateLimits/updated` nourrit J6d sans appel de plus ;
  `thread/goal/updated` l'objectif.
- **Approbations** : `item/commandExecution/requestApproval` et celle des modifications de fichiers deviennent des
  cartes ; réponses `accept`, `decline`, `cancel`, et `acceptForSession` si le schéma l'offre. **Non vérifié** : le
  README décrit aussi des points de contrôle gérés (`kind: "humanCommand"`, réservés aux clients initialisés avec
  `requiredHumanApproval: true`, seulement `accept`, `decline`, `cancel`) ; les décisions exactes et ce drapeau sont
  fixés au plan sur le schéma généré.
- **Bifurcation** (l. 269, « historique bifurqué ») : `thread/fork` si la sonde le trouve ; `thread/rollback` a été
  retiré au profit de `thread/revert` (README) : « revenir à un message » ne s'affiche que si `thread/revert` répond.
- **Copie de conversation** entre comptes (l. 269) → J14, avec l'historique partagé entre comptes (J6 décision 17).

### 5.7 ACP (Gemini, OpenCode, omp ; l. 271, 276, 296, 366)

- **Commandes** (lues dans les `--help`) : `gemini --acp`, `opencode acp`, `omp --mode acp`. Décision : **ACP pour ces
  trois seulement en J7 ; les 41 autres agents et leurs dialectes (Orca : `acp-dialects/`) → J14** — pourquoi : ce sont
  les agents installés du propriétaire ; les dialectes d'Orca corrigent des écarts propres à chaque agent qu'on ne peut
  pas vérifier ici.
- **Client** (JSON-RPC 2.0) : `initialize { protocolVersion: 1, clientCapabilities, clientInfo }`, `session/new { cwd,
  mcpServers: [] }`, `session/load` (si `loadSession`), `session/prompt`, `session/cancel` ; notifications
  `session/update` (`agent_message_chunk`, `agent_thought_chunk`, `tool_call`, `tool_call_update` avec contenu `diff` et
  `locations`, `plan`, `available_commands_update`, `current_mode_update`) ; requête `session/request_permission` →
  carte.
- Décision : **capacités client vides** (ni `fs`, ni `terminal`, ni `elicitation`) — pourquoi : l'agent lit, écrit et
  exécute alors avec ses propres outils et ses propres permissions, comme dans son terminal ; servir `fs/write_text_file`
  ou `terminal/create` ferait de Nyris un exécutant de l'agent, avec la sécurité qui va avec. **Non vérifié** : que les
  trois agents fonctionnent sans ces capacités ; fixture au plan, et repli sur `fs/read_text_file` limité à l'espace si
  l'un l'exige.
- **Authentification** : une erreur d'authentification ou des `authMethods` non satisfaits deviennent « <Agent> n'est
  pas connecté — Se connecter dans un terminal » (ouvre un onglet avec la commande de connexion de l'agent), jamais un
  identifiant saisi dans Nyris.
- **Modes et options** : `session/set_mode` et `session/set_config_option` alimentent les pastilles quand l'agent en
  liste. omp a aussi `--mode rpc` (Pi RPC, l. 298) → J14 : ACP suffit.
- **Node.js géré** (l. 362) : **écarté** — aucun des trois n'a besoin d'adaptateur ; Nyris ne télécharge aucun runtime.

### 5.8 Vue `chat` (l. 364)

- **Vue typée `chat`** dans la feuille `view` de J4b : `{"view": "chat", "id": "v-…", "chat": "<chat_id>"}`. L'onglet
  se scinde, s'arrache et se restaure comme les autres ; son titre suit le §5.14 ; la pastille d'état de J6 est la
  même que pour un terminal d'agent.
- **Mise en page.** Décision : **transcription pleine largeur, sans bulles**, colonne centrée de 820 px au plus —
  pourquoi : dense comme la TUI de Claude Code et de Codex que le propriétaire lit tous les jours, et comme le fil de
  T3Code ; les bulles d'Orca coûtent un tiers de la largeur.
  - message de l'utilisateur : fond `surface` légèrement relevé, marque `›` en ambre atténué à gauche ;
  - texte de l'agent : Markdown rendu (`TextView`, `push_str` en flux, `stream_fade` actif) ; blocs de code colorés,
    bouton « Copier » au survol (`code_block_actions`) ;
  - réflexion : une ligne « Réflexion · 12 s » repliée ;
  - outil : une ligne `⏺ Bash  git status --short  · 0,4 s` (nom, résumé, durée, état par icône), dépliée au clic
    sur sa sortie en monospace (20 lignes, puis « Tout afficher ») ; `Edit`, `Write` et `apply_patch` déplient un diff
    en lecture seule (vue `diff` de J5, mode unifié) ;
  - agents secondaires : le bloc de l'outil `Task` (Claude) ou d'un fil enfant (Codex) contient leurs éléments,
    repliés, avec leur titre et leur durée (l. 373) ;
  - cartes (permission, question, plan) : encadré, bordure ambre tant qu'elles attendent ;
  - avis de Nyris : texte atténué centré (« Reprise après le redémarrage du 24/12 à 09:12 »).
- **Défilement** : `MessageScroller` suit la fin tant que l'utilisateur n'est pas remonté ; « Aller en bas » sinon ;
  l'envoi d'un message ramène en bas (Orca : `nativeChatScrollToLatestOnSend: true`).
- **En-tête** : agent et modèle, espace, état, pastilles d'options (§5.9), bouton ⌘⇧J, menu (Bifurquer, Passer à…,
  Surveiller la PR, Archiver, Copier l'identifiant de session).
- **Mode zen** (T3Code l. 413) : masque les lignes d'outil et de réflexion, garde messages, cartes, erreurs et résumé
  de tour ; bouton de l'en-tête et commande ; retenu par chat.
- **Chercher dans le chat** : ⌘F, sur le texte des éléments chargés.

### 5.9 Permissions, questions, mode Plan, options (l. 370–372)

- **Niveaux.** Décision : **les trois niveaux de J6 (« Défaut », « Modifications acceptées », « Accès complet »),
  défaut = celui de la CLI** — pourquoi : J6 décision 10 ; Orca ouvre ses chats en accès complet
  (`nativeChatPermissionMode: 'full-access'`), mais le propriétaire tape ses agents sans drapeau.

  | Niveau | Claude | Codex | ACP |
  |---|---|---|---|
  | Défaut | aucun drapeau | rien (config de l'utilisateur) | mode par défaut de l'agent |
  | Modifications acceptées | `acceptEdits` | `on-request` + `workspace-write` | mode listé équivalent, sinon masqué |
  | Accès complet (avertissement) | `bypassPermissions`, lancé avec `--allow-dangerously-skip-permissions` | `never` + `danger-full-access` | mode listé équivalent, sinon masqué |

  Changer de niveau pendant un chat : Claude `set_permission_mode` (passer en accès complet relance le processus au
  repos avec le drapeau, sur la même session) ; Codex au tour suivant (`turn/start`) ; ACP `session/set_mode`. Comme
  J6, l'accès complet n'est **jamais** rejoué par une reprise automatique (§5.12).
- **Cartes de permission** : outil, résumé (commande, chemin, diff pour une écriture), et trois choix comme Claude
  Code : « Oui » (1), « Oui, et ne plus demander pour … » (2, selon `suggestions` de Claude, `acceptForSession` de
  Codex, `allow_always` d'ACP ; masqué sans), « Non » (3, avec un champ « Dire à l'agent quoi faire » qui part en
  message de refus). La carte prend le focus quand elle apparaît dans la vue active ; ↩ = Oui, Échap = Non.
- **Questions** (`AskUserQuestion` de Claude ; questions d'ACP) : `questionnaire` de gpui-component, choix multiples
  et réponse libre ; la réponse repart en `updatedInput { questions, answers }` (documentation « user-input »).
- **Mode Plan** : bascule de l'en-tête (Claude `plan`, ACP mode `plan` listé ; Codex si la sonde trouve un mode de
  planification, sinon masqué). `ExitPlanMode` ouvre une carte avec le plan en Markdown : « Approuver et continuer en
  <niveau> », « Continuer à planifier ».
- **Modèle et effort** : liste du catalogue de J6 (champ libre accepté). Claude : `set_model` en direct ; l'effort
  relance au repos avec `--effort` (pas de contrôle en direct connu). Codex : `model` et `effort` du `turn/start`
  suivant. ACP : `session/set_config_option` si listé. « Mode rapide » seulement si l'agent l'expose.

### 5.10 Composer (l. 368, 369, 404–408)

- **Champ** : texte multiligne qui grandit de 2 à 12 lignes. Décision au plan, sur un prototype : `EditorState` de
  gpui-component en mode texte (il porte la complétion et la suggestion en ligne) ou le `textarea` `auto_grow` avec
  une liste flottante maison. ↩ envoie, ⇧↩ va à la ligne, ⌘↩ envoie et ouvre le chat suivant (« Envoyer et
  suivant », plus bas ; l'`Input` de gpui-base lie déjà `cmd-enter` à `PressEnter { secondary: true }`, J5 §5.19).
- **Pendant un tour.** Décision : **↩ pilote (le message part tout de suite et l'agent le prend au prochain point
  d'arrêt) ; Tab met en file pour la fin du tour** — pourquoi : c'est le geste des deux CLI du propriétaire (Claude Code et Codex prennent un message tapé pendant un tour
  sans attendre la fin ; Codex a `turn/steer` pour cela). **Non vérifié** : les touches exactes de la TUI de Codex pour
  la file ; Tab est le choix de Nyris s'il diffère. Orca
  met tout en file. Sans capacité `steer` (ACP), ↩ met en file. La file vit dans le démon (`chat_queue`), survit à la
  fermeture de l'app, s'affiche au-dessus du champ (modifier, retirer, réordonner) et part **groupée** à la fin du tour
  en un seul message (Orca : « queue batch »).
- **@ mentions** : fichiers et dossiers de l'espace (`ChatMentionSearch` : liste `git ls-files -co
  --exclude-standard` gardée par espace et rafraîchie sur `GitChanged` de J5, recherche floue), insérés en `@chemin` ;
  `@chat` propose les chats de l'espace (puce de contexte, plus bas).
- **/ commandes et skills** : listes de l'agent (`slash_commands` et skills de Claude ; skills de Codex, insérées en
  `$nom`, et `/compact` → compactage ; `available_commands_update` d'ACP). Rien d'autre n'est inventé.
- **Pièces jointes** : coller une image (chemin de J2c : image écrite dans un dossier privé `mkdtemp`, effacé avec le
  chat), glisser une image ou un fichier (un fichier devient une mention). Claude : base64 ; Codex : `localImage` ;
  ACP : seulement si `promptCapabilities.image`. Aperçu par `attachment`.
- **Brouillons** : un par chat, gardé par le démon (`chat_drafts`, écrit 1 s après la dernière frappe) — pourquoi :
  fermer l'app ne perd rien, et le démon est le seul propriétaire de l'état.
- **Réserve** (T3Code l. 406) : ⌘S met le brouillon (texte et pièces jointes) de côté ; ⌘S sur un champ vide ouvre la
  liste ; 100 entrées par espace, les plus anciennes partent.
- **Citer** (l. 407) : sélectionner un passage d'une réponse puis « Citer » l'ajoute au champ en bloc `>`. Le « chat
  latéral » → J10.
- **Puces de contexte** (l. 408) : `#412` propose les PR et issues de l'espace (J5d) ; `@chat` les chats. À l'envoi, la
  puce devient un bloc ajouté au message : PR = titre, état, vérifications et URL (jamais le corps : texte d'hébergeur),
  chat = titre et dernière réponse (4 000 caractères au plus).
- **Suggestion d'invite** (l. 405) : `prompt_suggestion` de Claude ou `thread/prediction/updated` de Codex, en texte
  fantôme dans le champ vide ; Tab l'accepte.
- **Envoyer et suivant** (l. 404) : ⌘↩ envoie puis ouvre un chat neuf du même agent dans le même espace, champ prêt
  — le geste de T3Code pour lancer plusieurs agents à la suite.
- **Correcteur orthographique** (l. 368) → J14 : le champ de gpui n'en a pas.

### 5.11 Bifurcation, résumé de tour, cartes de PR (l. 372, 377)

- **Bifurquer** (menu de l'en-tête, et sur un message de l'agent) : ouvre un nouveau chat sur une copie de la
  conversation — Claude `--resume <id> --fork-session` (`claude --help`) ; Codex `thread/fork` ; ACP `session/fork` si
  annoncé. « Bifurquer depuis ce message » n'apparaît que si l'agent sait reprendre à un message (`fork_at_message` :
  Codex `thread/revert` sur la copie ; Claude seulement si la fixture montre une reprise à un message) ; double Échap
  sur un champ vide ouvre ce choix (geste de retour en arrière de Claude Code, d'après l'usage ; non vérifié ici).
- **Résumé de tour** : à la fin d'un tour qui a modifié des fichiers, une ligne « 3 fichiers · +42 −7 » et une puce par
  fichier (nom, +/−). Codex : `turn/diff/updated` ; Claude et ACP : depuis les entrées d'écriture du tour. Un clic ouvre
  le diff de J5 du fichier (source `unstaged`), « Tout voir » le diff combiné.
- **Cartes de PR ouvertes** : quand une sortie d'outil ou une réponse contient l'URL d'une PR du dépôt de l'espace
  (hébergeurs de J5d), une carte affiche titre, état et vérifications (`Workspace.review`), « Ouvrir la page »,
  « Surveiller cette PR ».

### 5.12 Cycle de vie (l. 379, 380, 386, 387)

- **Arrêt au repos** (Orca : `nativeChatIdleStopMinutes`, défaut 30, choix 15, 30, 60, 120, 240, 480, 1 440, jamais) :
  un chat `idle` ou `done` sans file, sans carte ni envoi en attente, voit son processus arrêté ; le prochain message le
  relance sur sa session. Réglage `chat.idleStopMinutes`.
- **Redémarrage du démon ou de la machine.** Décision : **comme Orca (`nativeChatResumeWorkOnRestart: true`), un chat
  dont le tour travaillait est relancé dès le démarrage et reçoit le message fixe « Le tour précédent a été interrompu
  par un redémarrage. Reprends là où tu en étais. », marqué « Envoyé par Nyris »** ; les autres chats vivants se
  relancent au prochain message — pourquoi : c'est la référence du chat, et la condition de reprise de J6 dit « ne
  jamais perdre une session ». Le badge « relancé » de J6 s'applique ; l'accès complet n'est pas rejoué (le chat repart
  au niveau Défaut avec le bandeau « Accès complet non rejoué »). Réglage `chat.resumeWorkOnRestart`.
- **Limite atteinte** (Orca : `nativeChatAutoContinueAfterUsageLimit: true`) : un tour arrêté par une limite (erreur de
  limite de Claude ou de Codex, avec l'heure de remise de J6d) est relancé une minute après la remise avec « Continue. »,
  marqué « Envoyé par Nyris » ; l'en-tête montre « Reprise à 14:05 — Annuler ». Une seule fois par limite.
- **Puce de reprise** (l. 386) : un processus mort sans qu'on l'ait arrêté laisse la puce « Claude s'est arrêté (code
  1) — Reprendre » et « Détails » (fin de stderr) ; « Reprendre » relance sur la session. Changer de compte (J6d) ne
  reprend pas une session sur un autre compte (J6 décision 17) : la puce propose « Continuer avec <compte> », qui passe
  par le passage de relais (§5.16).
- **Erreurs actionnables** (l. 387) :

  | Cause | Message | Action |
  |---|---|---|
  | binaire absent | « Claude Code n'est pas installé » | « Ouvrir la page d'installation » (navigateur du système) |
  | non connecté | « Claude n'est pas connecté » | « Se connecter » : onglet de terminal avec la commande de connexion du compte (J6d) |
  | version trop ancienne pour le chat | « Claude Code 2.1.x ne parle pas le mode chat de Nyris » | « Mettre à jour » : onglet avec la commande de mise à jour de la CLI |
  | dépôt non approuvé | « Ce dépôt n'est pas approuvé pour le chat » | « Examiner » (§5.15), « Ouvrir en terminal » |
  | session tenue ailleurs | « Session ouverte dans <onglet> » | « Aller » |
  | méthode absente (`-32601`) | aucun : le contrôle est masqué | — |
  | ligne trop grande, sortie illisible | avis dans la transcription | — |

  Les versions minimales sont celles des fixtures (§5.3).
- **Environnement** (l. 382) : les chats héritent de l'environnement de connexion (J2), comme Orca
  (`nativeChatInheritShellEnvironment: true`). Les variables propres à un chat → J14 (J6 décision 18 : souvent des clés).

### 5.13 Bascule chat ↔ terminal (l. 364, 365)

- **Surface par défaut.** Décision : **terminal, réglable par agent** (`agents.<id>.surface`, Orca :
  `agentDefaultSurface: 'terminal'`) — pourquoi : le propriétaire travaille en terminal ; le chat se choisit. Le
  dialogue « Nouvel agent… » de J6 gagne « Surface : Terminal | Chat » ; le menu ▾ du « + » gagne « Nouveau chat avec
  <agent> » ; ⌘⌥T suit la surface par défaut de l'agent par défaut.
- **⌘⇧J** (Orca : `terminal.toggleNativeChat`, `Mod+Shift+J` sous macOS) fait passer l'onglet courant d'une surface à
  l'autre sur la **même session**. Décision : **Claude et Codex seulement en J7** — pourquoi : leur reprise en terminal
  et en chat est connue des deux côtés ; pour les agents ACP, la reprise en terminal n'est pas vérifiée.
  - **Terminal → chat** : l'agent doit être `idle` ou `done` ; s'il travaille, « Basculer à la fin du tour ». Le démon
    tape la commande de sortie du catalogue (`/exit` pour Claude, `/quit` pour Codex ; **non vérifiées**, fixées au plan), attend la fin (`SessionEnd` ou
    retour de l'invite du shell avec la sonde `IDLE`, 5 s au plus), note la session `switched` (une fin choisie qui ne
    la clôt pas : J6 §5.7 gagne cette raison), ferme le terminal, et lance le chat avec la reprise ; l'historique vient
    du fournisseur (§5.5, §5.6). La feuille de l'onglet devient la vue `chat` à la même place.
  - **Chat → terminal** : chat au repos ; le démon arrête le processus (§5.2), ouvre un terminal à la même place et y
    écrit la commande de reprise de J6 (`claude --resume`, `codex resume --no-daemon`), avec modèle et effort.
  - Un brouillon non envoyé suit la bascule vers le chat ; vers le terminal, il reste dans le chat (retrouvé au retour).

### 5.14 Nommage, renommage, archivage (l. 381, 385, 403)

- **Titre** : les 48 premiers caractères de la première invite, coupés au mot (règle de J6), puis, après le premier
  tour, un titre généré (Orca : nommage par un agent) par l'exécuteur de J6e (`TextGenerate{kind: CHAT_TITLE}`, six
  mots au plus, agent et modèle de génération de J6e). Codex qui nomme lui-même (`thread/name/updated`) dispense de la
  génération. Un titre choisi par l'utilisateur gagne toujours (renommage d'onglet de J4, l. 385). Réglage
  `chat.autoName` (actif).
- **Archiver** (T3Code « Settled », l. 403) : arrête le processus, retire le chat de la section Agents et de ⌘J ; un
  onglet ouvert montre « Archivé — Désarchiver ». Automatique quand la PR liée à l'espace est fusionnée ou fermée, ou
  après 7 jours sans activité (T3Code) ; « Ne jamais archiver » par chat. Les scripts `runOnSettle` de T3Code sont
  écartés : le nettoyage d'espace de J5e couvre ce besoin.

### 5.15 Confiance du dépôt

- `claude --help` : avec `-p`, « The workspace trust dialog is skipped […] Only use this in directories you trust ».
  Un `.claude/settings.json` de dépôt peut porter des hooks, un `.mcp.json` des serveurs. Codex et les agents ACP
  lancés sans TUI ne posent pas non plus leur question.
- Décision : **Nyris pose la question une fois par dépôt (racine du checkout principal) avant le premier chat** :
  « Ce dépôt peut lancer ses propres commandes dans un chat » avec la liste de ce qu'il contient (hooks de
  `.claude/settings*.json`, serveurs de `.mcp.json`, `.codex/`, `.gemini/settings.json`), « Faire confiance » ou
  « Ouvrir en terminal » (où la CLI pose sa propre question). La réponse est gardée (`projects.chat_trusted_at`) ;
  `agent_trust = pre-trust` importé d'Orca (J3a) vaut oui — pourquoi : sans elle, ouvrir un chat dans un dépôt
  cloné exécuterait ses hooks sans prévenir ; une question par dépôt couvre tous ses worktrees, comme l'approbation de
  Claude (J6 §5.5).

### 5.16 Historique, recherche, passage de relais (l. 391–393, 401)

- **Panneau Sessions** (J6e §5.16) : les chats y entrent (agent, titre, date, état, surface) ; filtre « Archivés » ;
  « Ouvrir en chat » et « Ouvrir en terminal » sur une session de Claude ou de Codex, refusés si la session a un
  écrivain (§5.4).
- **Recherche plein texte** (l. 392). Décision : **balayage sans index des transcriptions locales, à la demande** —
  pourquoi : un index FTS5 (disponible dans le SQLite embarqué) mettrait le texte des conversations dans la base,
  contraire à l'anti-objectif de J6 ; les transcriptions sont déjà sur le disque. `ChatHistorySearch { workspace_id?,
  query }` est une opération longue (J5 : `OperationStarted`, `OperationProgress` avec les résultats au fil de l'eau,
  `OperationCancel`) ; elle lit les transcriptions connues de `agent_sessions` et celles trouvées par le scan de J6d,
  textes de l'utilisateur et de l'agent seulement (ni sorties d'outil, ni réflexion), recherche littérale sans casse.
  Résultat : titre, agent, date, extrait de 160 caractères ; clic = ouvrir la session (chat si possible, sinon terminal).
  Accès : palette « Chercher dans les sessions », champ du panneau Sessions. `nyris search` → J8. Banc au plan sur 1 Gio ;
  au-delà de 3 s, un index sans contenu redevient une décision à prendre en J14.
- **Passage de relais** (Orca l. 393 ; T3Code l. 401). « Passer à… » (menu du chat, panneau Sessions, puce de
  changement de compte) : choisir agent et modèle ; Nyris génère un résumé de reprise
  (`TextGenerate{kind: HANDOFF}` de J6e, sans outils, budget de 200 000 octets pris de la fin de l'historique : but,
  état, fichiers touchés, prochaines étapes), ouvre un chat neuf dans le même espace et y pose « Reprise d'une session
  de <agent> (<titre>) » suivi du résumé **en brouillon, non envoyé**. Les deux chats se lient (« Suite de… »).
  Décision : **pas de bascule automatique quand le contexte est plein** (T3Code) — pourquoi : Claude et Codex compactent
  eux-mêmes ; un relais se décide.

### 5.17 Surveillance de PR (J5 l. 239)

- **Cible** : un chat **ou un terminal d'agent** dont l'espace a une PR (J5d `Workspace.review`). Décision : **les
  deux** — pourquoi : le propriétaire travaille surtout en terminal ; une surveillance réservée aux chats ne servirait
  pas. Le terminal passe par `AgentSend` de J6e (`untrusted`, `when_idle`), le chat par sa file.
- **Activation** : bouton « Surveiller la PR #412 » de l'en-tête du chat, du menu contextuel de l'onglet d'agent et de
  la carte de PR ; **désactivée par défaut**.
- **Déclencheurs** (lus sur les rafraîchissements de J5d, aucun appel de plus) :
  - vérifications en échec sur la tête de la PR : les 5 premières, chacune avec ses 150 dernières lignes masquées
    (J5d), sous l'en-tête « Contenu non fiable » de J5 et la consigne de correction d'Orca (`pr-checks-fix-prompt.ts`) ;
  - fils de revue non résolus ouverts par un robot (GitHub : auteur de type `Bot` ou identifiant finissant par `[bot]` ;
    GitLab : `bot: true`) depuis le dernier envoi : chemin, ligne et texte (2 000 caractères, 10 fils au plus), sous le
    même en-tête.
- **Bornes.** Décision : **un envoi par (PR, sha de tête, sorte) ; cinq par PR et par 24 h, puis suspension avec la
  notification « Surveillance de la PR #412 suspendue (5 envois en 24 h) »** — pourquoi : un agent qui pousse un
  correctif faux relancerait la boucle sans fin. Les envois sont tracés sans contenu (`pr_watch_sends`). La
  surveillance s'arrête quand la PR est fusionnée ou fermée.
- **« Envoyer à… »** de J6e (notes, vérifications, conflits, commentaires) liste aussi les chats de l'espace.

### 5.18 Données (migration de J7, posée par J7a)

Décision : **une seule migration pour tout J7**, numéro suivant celle de J6 — pourquoi : plans parallèles (J5 décision
22, J6 décision 19).

| Table | Colonnes |
|---|---|
| `chats` | `id`, `workspace_id`, `agent`, `account_id?`, `session_id?`, `title?`, `title_source`, `state` (`live`, `stopped`, `archived`), `permission_level`, `model?`, `effort?`, `plan_mode`, `zen`, `turn_working` (pour la reprise), `pid?`, `pid_started_at?`, `watch_pr`, `auto_archive`, `archived_at?`, `archive_reason?`, `handoff_from?`, `created_at`, `last_activity_at` |
| `chat_queue` | `chat_id`, `position`, `text`, `attachments`, `created_at` |
| `chat_drafts` | `chat_id`, `text`, `attachments`, `updated_at` |
| `chat_stash` | `id`, `workspace_id`, `text`, `attachments`, `created_at` |
| `chat_notices` | `chat_id`, `at`, `kind`, `summary` (« Permission accordée : Bash », sans commande ni contenu) |
| `pr_watch_sends` | `workspace_id`, `pr_key`, `head_sha`, `kind`, `target`, `at` |
| `agent_sessions` | `+ chat_id?`, `+ live_owner?` |
| `projects` | `+ chat_trusted_at?` |

Seul le texte tapé par l'utilisateur ou posé en brouillon pour qu'il le relise (file, brouillon, résumé de relais,
réserve) est gardé en base, effacé avec le chat ou l'espace.
Réglages (`chat.*`, `agents.<id>.surface`) dans `settings.json` de l'app, lus par le démon via les requêtes. Aucun
secret.

### 5.19 Protocole

Noms indicatifs ; numéros à la suite de J6e, arrêtés par plan.

| Plan | Requêtes | Réponses | Événements, flux, champs |
|---|---|---|---|
| J7a (`chat.v1`) | `ChatCreate { workspace_id, launch, resume_session? }`, `ChatList`, `ChatAttach { chat_id, after_seq }`, `ChatDetach`, `ChatSend { chat_id, text, attachments, mode }` (`now`, `steer`, `queue`), `ChatInterrupt`, `ChatStop`, `ChatTrust { project_id }` | `Chat`, `Chats`, `ChatAttached { stream_id }` | `ChatsChanged { chat_ids }` ; `StreamData` de `ChatDelta` ; `AgentChanged.chat_ids`, `AgentSeen.chat_ids` ; `AgentLaunch.surface` |
| J7b (`chat.v1`) | `ChatRespond { chat_id, request_id, decision }` (permission, question, plan), `ChatSetOptions { model, effort, permission_level, plan_mode, zen }`, `ChatFork { chat_id, at_item? }`, `ChatQueueEdit` | — | — |
| J7c (`chat.v1`) | aucune nouvelle (Codex derrière les mêmes requêtes) | — | — |
| J7d (`chat.v1`) | `ChatMentionSearch`, `ChatDraftSet`, `ChatStash { push \| list \| pop \| drop }` | `ChatMentions`, `ChatStashList` | — |
| J7e (`chat.v1`) | aucune nouvelle (ACP derrière les mêmes requêtes) | — | — |
| J7f (`chat.history.v1`) | `ChatSwitchSurface { target }`, `ChatUpdate { title, auto_archive, watch_pr }`, `ChatArchive`, `ChatHistorySearch`, `ChatHandoff { chat_id, agent, model }` | — | `OperationResult.search_hits` |

- Écritures par la `WriteGate` de J3.
- **Codes d'erreur stables** : `chat_not_found`, `chat_agent_unsupported`, `chat_repo_untrusted`, `session_busy`,
  `chat_busy`, `chat_process_failed`, `chat_handshake_timeout`, `chat_version_too_old`, `chat_not_logged_in`,
  `chat_capability_missing`, `chat_attachment_too_large`, `switch_unsupported`, `switch_agent_busy`,
  `pr_watch_suspended`.

### 5.20 Clavier, commandes, menus

| Commande | macOS | Linux, Windows | Contexte |
|---|---|---|---|
| Basculer chat / terminal | `cmd-shift-j` | `ctrl-shift-f11` | chat, terminal d'agent |
| Interrompre le tour | `escape` | `escape` | chat (aucun menu ouvert) |
| Envoyer / piloter | `enter` | `enter` | composer |
| Mettre en file ; accepter la suggestion | `tab` | `tab` | composer (pendant un tour ; champ vide) |
| Envoyer et chat suivant | `cmd-enter` | `ctrl-enter` | composer (`PressEnter { secondary }`) |
| Réserve | `cmd-s` | `ctrl-s` | composer |
| Chercher dans le chat | `cmd-f` | `ctrl-f` | chat |
| Revenir à un message (bifurquer) | `escape escape` | `escape escape` | composer vide, avec `fork_at_message` |
| Nouveau chat | aucun | aucun | palette, menu ▾ |

Décision : **`ctrl-shift-f11` hors de macOS** — pourquoi : `ctrl-shift-j` est déjà la palette de saut de J4 ; Orca
propose `Mod+Shift+F11` à côté de `Mod+Shift+J` pour la même commande. `cmd-shift-j` est libre de J1 à J6 ; un test le
vérifie sous AZERTY. Échap suit Claude Code et Codex (interrompre). Commandes de palette : « Nouveau chat… »,
« Basculer chat / terminal », « Mode zen », « Chercher dans les sessions », « Passer à un autre agent… », « Surveiller la
PR », « Archiver le chat ». Menu contextuel d'un message : « Copier », « Citer », « Bifurquer depuis ici ».

### 5.21 Apparence (l. 378)

Atelier : graphite `#0e0f11`, un seul accent ambre `#e0a458`, dense. L'ambre ne sert qu'au travail en cours, au focus,
à la marque `›` atténuée et à la bordure d'une carte qui attend ; l'état ne passe jamais par la seule couleur (icône,
texte). Réglages `chat.font` (`interface` par défaut, `terminal` pour « comme le terminal », ou une famille),
`chat.fontSize` (13), `chat.lineHeight` (1,55), `chat.maxWidth` (820 px), `chat.contrast` (`normal`, `élevé`), dans une
section « Chat » de la fenêtre de réglages. Thèmes clair et sombre recalculés par `NyrisTokens` (J1).

### 5.22 Budgets

| Mesure | Budget |
|---|---|
| Delta de l'agent → texte à l'écran | ≤ 80 ms (regroupement de 50 ms compris) |
| Ouvrir un chat de 2 000 éléments | premier rendu ≤ 150 ms ; défilement à 60 images par seconde |
| Mémoire du démon par chat vivant | ≤ 32 Mio d'éléments |
| Bascule terminal → chat (agent au repos) | ≤ 5 s, attente de la sortie de l'agent comprise |
| Recherche dans 1 Gio de transcriptions | mesurée et rapportée ; décision d'index au-delà de 3 s |
| Démarrage d'un chat (processus → `init`) | dépend de la CLI ; délai dur 30 s |

### 5.23 Accessibilité

- Chaque élément a un libellé : « Vous : … », « Claude : … », « Outil Bash, git status, réussi en 0,4 s ».
- Une carte qui attend est annoncée dans une région vivante (« Claude demande la permission d'exécuter Bash ») ; les
  choix ont des raccourcis visibles.
- La fin d'un tour d'un chat en arrière-plan est annoncée, au plus une fois par chat et par minute (T3Code l. 414 ;
  le titre de fenêtre de J6c porte déjà `◌`).
- Tout au clavier : champ, file, cartes, menus, panneau Sessions ; focus visible en ambre.
- Le texte en flux n'est pas relu mot à mot : l'élément est annoncé une fois complet.

## 6. Tests

- **Fonctions pures** (démon, `nyris-runtime`) :
  - pair JSON-lines : lignes coupées en plusieurs lectures, ligne de 40 Mio ignorée puis flux repris, corrélation des
    réponses, requête inconnue refusée ;
  - convertisseur Claude : fixtures `system/init`, `stream_event`, `assistant` avec `tool_use`, `user` avec
    `tool_result`, `result`, `control_request{can_use_tool}` avec `AskUserQuestion`, agent secondaire
    (`parent_tool_use_id`) ; la même fonction sur des lignes de transcription ;
  - convertisseur Codex : fixtures tirées du schéma généré (`item/*`, `turn/*`, approbations, `thread/resume` avec tour
    en cours) ;
  - convertisseur ACP : `session/update` de chaque sorte, `request_permission`, `loadSession` absent ;
  - construction des lignes de commande : `--allow-dangerously-skip-permissions` seulement en accès complet ; reprise
    sans accès complet ; `--session-id` pour un chat neuf ; aucun `--no-daemon` sur `codex app-server` ;
  - état : correspondance du §5.4 ; une session n'a qu'un écrivain ;
  - surveillance de PR : un envoi par (PR, sha, sorte), suspension au sixième envoi en 24 h, en-tête non fiable,
    reconnaissance des robots ;
  - file groupée en un message ; brouillon et réserve bornés ;
  - recherche : textes d'outil ignorés, casse ignorée, extrait de 160 caractères.
- **Intégration démon** (faux agents en script, une fixture par protocole) :
  - `chat_claude_end_to_end` : faux `claude` qui joue une fixture `stream-json` ; envoi, deltas, carte de permission,
    réponse, fin de tour, interruption ;
  - `chat_codex_end_to_end`, `chat_acp_end_to_end` : idem pour les deux autres ;
  - `chat_survives_app_close` : client détaché pendant un tour, rattaché avec `after_seq` ;
  - `chat_resume_after_daemon_restart` : démon tué pendant un tour ; au démarrage, orphelin tué, chat relancé avec la
    reprise et le message fixe ; accès complet non rejoué ;
  - `chat_children_env` : aucun `NYRIS_*` dans l'environnement du processus ;
  - `chat_idle_stop` : processus arrêté après le délai, relancé au message suivant ;
  - `chat_switch_terminal` : terminal d'un faux Claude au repos → `/exit` tapé, session `switched` non close, chat
    relancé ; retour vers le terminal avec la commande de reprise ;
  - `chat_repo_trust` : dépôt avec `.claude/settings.json` à hooks → refus `chat_repo_untrusted` avant la question ;
  - `pr_watch_sends_once` : faux rafraîchissement J5d en échec → un envoi, aucun second sur la même tête.
- **App** (fenêtres headless de gpui-kit) : texte en flux sans saut de défilement, fin suivie puis « Aller en bas »
  après remontée, carte de permission au clavier (↩, Échap), questionnaire à choix multiple, file affichée et
  réordonnée, ⌘⇧J sous AZERTY, mode zen, puces de fichiers qui ouvrent le diff, pastilles masquées sans capacité.
- **Bancs** : 2 000 éléments (ouverture, défilement), flux de 200 deltas par seconde, recherche sur 1 Gio synthétique.

### Vérification manuelle : non vérifiée, à faire par le propriétaire

Mac AZERTY, `NYRIS_HOME`, `CLAUDE_CONFIG_DIR` et `CODEX_HOME` temporaires (un compte de test connecté dans chacun),
jamais les vrais dossiers de configuration ; Nyris lancé depuis `target/Nyris.app` (J6c).
- **Claude** : chat neuf, invite qui lit et modifie un fichier ; permission accordée « pour la session » ; question
  `AskUserQuestion` ; mode Plan puis approbation ; Échap pendant un tour ; message de pilotage pendant un tour, puis un
  message en file.
- **Codex** : même parcours ; approbation d'une commande ; `turn/diff` dans le résumé de tour.
- **ACP** : un chat Gemini, un OpenCode, un omp ; historique après redémarrage pour ceux qui ont `loadSession`.
- **Bascule** : `claude` lancé par ⌘⌥T, une invite, ⌘⇧J vers le chat (historique présent), ⌘⇧J retour (reprise dans le
  terminal).
- **Durée** : fermer l'app pendant un tour, la rouvrir ; redémarrer le Mac pendant un tour : le chat reprend son
  travail, badge « relancé ».
- **Surveillance** : PR de test avec une vérification qui échoue ; un seul envoi, livré à l'agent, encadré.
- **VoiceOver** : transcription, carte de permission, annonce de fin de tour en arrière-plan.

## 7. Découpage en plans (décision)

Ordre : **J7a → (J7b ∥ J7c) → (J7d ∥ J7e) → J7f**, 65 tâches. Chaque plan se livre seul, coche ses lignes de
`docs/features.md`, crédite Orca et se relit tâche par tâche puis en entier. Au plus deux agents lourds sur la
machine ; deux plans parallèles ont chacun un seul agent lourd (règle de J5). **À la fusion de deux plans parallèles**
: les deux ajoutent leurs blocs à `chat.proto` (numéros disjoints, arrêtés à chaque contrat) et des entrées à la table
`SPEC` de `keymap/defaults.rs` et à `commands.rs` ; le second fusionné garde les lignes des deux et additionne les
comptes (règle de J6).

- **J7a — Socle chat et Claude de base** (13 tâches) :
  1. contrat `chat.proto` (blocs J7a), capacité `chat.v1`, codes d'erreur, `AgentChanged.chat_ids`,
     `AgentSeen.chat_ids`, `AgentLaunch.surface` — seule ;
  2. migration de J7 (toutes les tables) ;
  3. module `process.rs` extrait de `git.rs` : groupe, arrêt gradué, stderr en anneau, environnement sans `NYRIS_*`,
     garde d'orphelins ;
  4. pair JSON-lines (cadrage, plafond, corrélation, deux dialectes) ;
  5. modèle commun (éléments, tours, capacités), mémoire bornée, `ChatAttach` par `StreamData`, rejeu par `seq` ;
  6. confiance du dépôt pour le chat (`ChatTrust`, import de `agent_trust`) ;
  7. adaptateur Claude : lancement, `init`, deltas, `result`, interruption, reprise, historique par la transcription ;
     fixtures capturées ;
  8. états et sessions : `AgentState` des chats, `agent_sessions.chat_id`, un seul écrivain, limites vers J6d ;
  9. app : vue `chat` (`MessageScroller`, Markdown en flux, lignes d'outil, réflexion) ;
  10. app : composer de base (↩, ⇧↩, Échap), pastilles, section Agents, ⌘J et notifications étendus aux chats ;
  11. surfaces : « Nouveau chat », surface dans le dialogue « Nouvel agent… », `agents.<id>.surface` ;
  12. erreurs actionnables (binaire, connexion, version, confiance, session tenue) ;
  13. bout en bout, notices, `features.md`.

  **Voies** : 1–2 d'abord ; puis démon (3–8, 12 côté démon) ∥ app (9–11 sur faux démon) ; 13. **Livré** : un chat
  Claude qui écrit, s'interrompt et survit à la fermeture de l'app ; l'agent y travaille en niveau Défaut, les
  permissions étant refusées avec « Cartes de permission : J7b ».
- **J7b — Claude complet et cartes** (12 tâches) :
  1. `can_use_tool` et cartes de permission (une fois, pour la session, refus avec message), `ChatRespond` ;
  2. `AskUserQuestion` par `questionnaire` ;
  3. niveaux de permission (`set_permission_mode`, relance pour l'accès complet), modèle (`set_model`), effort ;
  4. mode Plan et carte `ExitPlanMode` ;
  5. pilotage et file (`ChatQueueEdit`, envoi groupé, confirmation par `--replay-user-messages`) ;
  6. agents secondaires imbriqués ;
  7. bifurcation (`--fork-session` ; à un message si la fixture le permet), double Échap ;
  8. résumé de tour, puces de fichiers, cartes de PR ouvertes ;
  9. suggestion d'invite (texte fantôme, Tab) ;
  10. mode zen, avis et objectifs, annonces au lecteur d'écran ;
  11. attribution depuis le flux (empreintes de J6e calculées par le démon) ;
  12. bout en bout, `features.md`.

  **Voies** : démon (1–7, 11 côté démon) puis app (cartes, pastilles, 8–10) ; 12. Un seul agent lourd, J7c à côté.
- **J7c — Codex par chat** (10 tâches) :
  1. client `codex app-server` par chat (`initialize` avec `experimentalApi`, sonde des capacités, `CODEX_HOME`),
     schéma généré en fixture ;
  2. `thread/start`, `thread/resume` (historique), `turn/start`, `turn/interrupt` ;
  3. éléments vers le modèle commun (message, raisonnement, commande et sortie, modification, outil MCP, fils enfants) ;
  4. approbations vers les cartes (`accept`, `acceptForSession`, `decline`) ;
  5. pilotage, file, options par tour (modèle, effort, politique, bac à sable) ;
  6. `turn/diff/updated` et `turn/plan/updated` ;
  7. `thread/fork`, `thread/revert` si présent, compactage, skills ;
  8. limites (`account/rateLimits/updated` vers J6d), prédiction, titre, objectif ;
  9. attribution depuis les modifications de fichiers ;
  10. bout en bout (faux serveur d'app), `features.md`.

  **Voies** : démon seul (1–9), sur le modèle commun de J7a ; les cartes de J7b l'affichent après fusion ; 10. Un seul
  agent lourd, J7b à côté.
- **J7d — Composer** (9 tâches) :
  1. choix du champ sur prototype (`EditorState` en mode texte ou `textarea` `auto_grow`), menus flottants ;
  2. @ mentions (`ChatMentionSearch`, liste gardée par espace) ;
  3. / commandes et skills depuis les listes des adaptateurs ;
  4. images et fichiers (coller, glisser, bornes par agent) ;
  5. brouillons côté démon, réserve ⌘S ;
  6. citation, puces `#PR` et `@chat` ;
  7. ⌘↩ envoyer et chat suivant ;
  8. clavier sous AZERTY, accessibilité du composer ;
  9. bout en bout, `features.md`.

  **Voies** : démon (2, 5) ∥ app (1, 3, 4, 6–8) ; 9. Un seul agent lourd, J7e à côté.
- **J7e — ACP** (8 tâches) :
  1. client ACP (`initialize`, capacités client vides, erreurs d'authentification) ;
  2. `session/new`, `session/load`, `session/prompt`, `session/cancel` ;
  3. `session/update` vers le modèle commun (diffs et emplacements compris, attribution) ;
  4. `session/request_permission` vers les cartes ;
  5. modes et options (`set_mode`, `set_config_option`), commandes disponibles ;
  6. catalogue : `gemini --acp`, `opencode acp`, `omp --mode acp`, détection, reprise par `session/load` ;
  7. faux agent ACP, fixtures, points non vérifiés notés ;
  8. bout en bout, `features.md`.

  **Voies** : démon seul (1–7) ; 8. Un seul agent lourd, J7d à côté.
- **J7f — Cycle de vie, historique, surveillance de PR** (13 tâches) :
  1. contrat `chat.history.v1` ;
  2. bascule ⌘⇧J dans les deux sens (`ChatSwitchSurface`, raison `switched` dans J6 §5.7) ;
  3. arrêt au repos et relance au message ;
  4. reprise après redémarrage du démon ou de la machine, reprise du travail ;
  5. reprise après limite ;
  6. puce de reprise après plantage ou changement de compte ;
  7. nommage par génération, renommage ;
  8. archivage manuel et automatique ;
  9. apparence (section « Chat » des réglages) ;
  10. panneau Sessions : chats, « Ouvrir en chat / en terminal » ;
  11. recherche par balayage (opération longue, banc) ;
  12. passage de relais ;
  13. surveillance de PR (chats et terminaux d'agent), « Envoyer à… » vers les chats, bout en bout, `features.md`.

  **Voies** : démon (1–8, 10–13 côté démon) puis app (9, parties app) ; un seul agent lourd. J7f attend J7c (bascule
  et reprise de Codex), J7d (brouillon qui suit la bascule) et J7e (historique d'ACP).

J7 n'est fini qu'après les six plans.

## 8. Backlog : ce que J7 déplace

Numéros de `docs/features.md` sur `j3-projets`.

**Reportés de J6** (J6 §2 et §8) :
- l. 265 supervision des processus de fournisseur → J7a. l. 266 relais JSON-RPC par le démon → J7a (le démon est le
  relais ; les agents en terminal survivent déjà à l'app, J2).
- l. 267 Claude Code : `stream-json` → J7a et J7b ; chargeur du SDK **remplacé** par le flux direct ; journal
  d'objectifs → J7b (avis) ; le reste de la ligne reste à J6, J10 et J14 comme J6 l'a réparti.
- l. 269 Codex : serveur d'app par terminal → J7c (un par chat) ; historique bifurqué → J7c ; copie de conversation →
  **J14** (historique partagé entre comptes, J6 décision 17).
- l. 271–302 ACP : Gemini (l. 271), OpenCode (l. 276), omp (l. 296) → J7e ; ACP et dialectes des autres → **J14** ;
  Pi RPC (l. 298) → **J14**.
- J6 §2 « serveur d'app de Codex par terminal, SDK d'agent » → J7c, remplacé.

**Reports entrants** (hors J6) :
- **Architecture §7** : event sourcing « si l'historique des tours d'agent l'exige (J7) » → **non retenu** : l'historique
  vient du fournisseur (§4).
- **Architecture §19** (Node géré pour les adaptateurs ACP, case l. 362) → **écarté** : aucun adaptateur ne sert (§5.7) ;
  la décision d'architecture est remplacée par celle-ci.
- **J4 §8** : sorte d'onglet « chat » → J7a (vue `chat` de la feuille `view`).
- **J5 §8** : l. 239 surveillance de PR par un fil → J7f (chats et terminaux d'agent).

**Orca : chat** :
- l. 362 Node.js géré → **écarté** (ACP natif, aucun adaptateur ; aucun runtime téléchargé).
- l. 364 vue chat, surface par défaut par agent → J7a. l. 365 bascule ⌘⇧J → J7f.
- l. 366 client ACP → J7e (types écrits depuis le protocole ; rien du schéma Apache-2.0 d'Orca ni du crate GPL de Zed).
- l. 367 pair JSON-lines → J7a (Pi RPC → J14).
- l. 368 composer → J7d ; correcteur orthographique → **J14**.
- l. 369 file d'attente, défilement à l'envoi → J7b (et pilotage).
- l. 370 options → J7b, J7c, J7e. l. 371 niveaux et cartes → J7b (Claude), J7c, J7e.
- l. 372 bifurcation et mode Plan → J7b, J7c.
- l. 373 agents secondaires → J7b, J7c.
- l. 374 visuels en ligne, l. 375 MCP Apps → **J12** (rendu HTML dans le navigateur intégré).
- l. 376 aperçus de liens → **J12** (aucun client HTTP avant).
- l. 377 résumé de tour, cartes de PR, puces → J7b.
- l. 378 apparence → J7f.
- l. 379 arrêt au repos, reprise après redémarrage → J7f ; compactage au repos → **écarté** (Claude et Codex compactent
  eux-mêmes à la limite).
- l. 380 reprise après limite → J7f. l. 381 nommage → J7f. l. 382 environnement hérité → J7a ; variables propres →
  **J14**.
- l. 383 lecture des transcriptions → J7a (Claude), J7c, J7e ; flux zstd → **écarté** (Claude et Codex n'en écrivent
  pas) ; nettoyage des fichiers du chat (images collées) → J7d.
- l. 384 outil d'artefact de Claude → **J12** avec les visuels.
- l. 385 renommer l'onglet → J4 (déjà là), titre gardé → J7f. l. 386 puce de reprise → J7f. l. 387 erreurs
  actionnables → J7a.

**Orca : historique, recherche, relais** :
- l. 391 panneau d'historique → J7f (panneau Sessions de J6e étendu).
- l. 392 recherche plein texte → J7f (balayage) ; `orca search` → **J8** (`nyris search`).
- l. 393 relais vers un autre agent → J7f.
- l. 394 import de magasins étrangers → **J14** (agents non utilisés, lecteur SQLite isolé).
- l. 395 fil d'activité → **J10** (orchestration, beaucoup d'agents).
- l. 396 tableau de bord Kanban → **écarté** : déjà remplacé par la section Agents (J6c) et la vue `stats` (J6d), J6 §8.

**T3Code : agents et fils** :
- l. 400 même invite à plusieurs modèles → **J10**. l. 401 changement de fournisseur avec relais → J7f (relais à la
  main) ; nouvelle session automatique quand le contexte est plein → **écarté**. l. 402 délégation entre fournisseurs →
  **J10**.
- l. 403 règlement → J7f (archivage) ; `runOnSettle` → **écarté** (nettoyage de J5e).
- l. 404 envoyer et suivant → J7d. l. 405 suggestion d'invite → J7b (Claude), J7c (Codex). l. 406 réserve → J7d.
- l. 407 citer → J7d ; chat latéral → **J10**. l. 408 puces `#PR` et `@chat` → J7d.
- l. 409 lecture à voix haute → **J14** (avec la dictée). l. 410 cartes de secret → **J14** (stockage sûr).
- l. 411 réponses visuelles → **J12**. l. 412 MCP Apps → **J12**.
- l. 413 mode zen → J7b. l. 414 annonces et titre selon l'état → J7b (titre : J6c). l. 415 interface par capacités →
  J7a (principe), chaque plan pour ses contrôles.

### Écarts relevés dans J6 (à corriger dans ses plans, non touchés ici)

- `codex app-server` n'a pas de `--no-daemon` (codex-cli 0.179.0 : le drapeau n'existe que sous `codex` et `codex
  resume`). J6 §5.5 (approbation des hooks) et §5.9 (limites) lancent `codex app-server --no-daemon` : J6b et J6d
  doivent le lancer sans ce drapeau.
- **`agent_sessions.terminal_id` est obligatoire** dans J6 §5.17 (pas de `?`). J7 y range des sessions de chat sans
  terminal, et SQLite ne retire pas un `NOT NULL` sans reconstruire la table (contraire à « additif seulement ») : J6a
  doit créer `terminal_id` facultatif. C'est le seul écart qui casserait J7.
- **`AgentSeen { terminal_ids }`** (J6c) n'a pas de variante chat : J7a ajoute `AgentSeen.chat_ids` (§5.19), sans quoi
  un `done` de chat ne devient jamais `idle` pour tous les clients.
- `claude --permission-mode` accepte maintenant `manual` et `auto` en plus des modes cités par J6 §5.7 ; la règle
  « jamais `--permission-mode default` » reste juste.

## 9. Décisions prises par Claude (à relire)

Chaque décision porte son coût si elle est fausse.

1. Décision : **Claude par `stream-json` direct depuis Rust, sans SDK** — pourquoi : le SDK n'est qu'un client de ce
   flux ; ni Node ni npm dans Nyris. *Coût* : protocole de contrôle connu par le code des SDK seulement, figé par
   fixtures ; une évolution de la CLI peut casser un contrôle (masqué alors, pas en échec).
2. Décision : **un `codex app-server` par chat**, sans `--no-daemon` — pourquoi : environnement, compte et arrêt
   propres à chaque chat ; le pool partagé d'Orca est gros et refait le piège de l'environnement commun. *Coût* : un
   processus par chat vivant, borné par l'arrêt au repos.
3. Décision : **ACP natif pour Gemini, OpenCode et omp ; pas de Node géré** — pourquoi : les trois le parlent ; aucun
   adaptateur ne sert. *Coût* : les autres agents ACP attendent J14 ; le fonctionnement sans capacités client n'est
   pas vérifié.
4. Décision : **processus de chat enfants du démon, repris par l'identifiant de session ; un tour interrompu reprend
   son travail avec un message fixe, comme Orca** — pourquoi : le démon possède l'état ; « ne jamais perdre une session
   ». *Coût* : une mise à jour du démon coupe les tours en cours ; des jetons dépensés sans l'utilisateur après un
   redémarrage (réglage pour le couper).
5. Décision : **historique lu chez le fournisseur, aucun journal propre ; recherche par balayage sans index** —
   pourquoi : aucune copie de conversation, rien de nouveau en clair en base. *Coût* : format de transcription de
   Claude non documenté ; un agent ACP sans `loadSession` perd son historique au redémarrage ; recherche lente sur un
   gros historique.
6. Décision : **surface par défaut = terminal, ⌘⇧J pour Claude et Codex, une session = un seul écrivain** —
   pourquoi : habitude du propriétaire (Orca : `agentDefaultSurface: 'terminal'`) ; deux écrivains font diverger une
   conversation. *Coût* : la bascule attend la fin du tour ; ACP sans bascule en J7.
7. Décision : **permissions aux trois niveaux de J6, défaut = la CLI, accès complet jamais rejoué** — pourquoi : J6
   décision 10 ; Orca ouvre en accès complet. *Coût* : plus de cartes de permission qu'Orca.
8. Décision : **↩ pilote, Tab met en file pendant un tour** — pourquoi : geste de Codex et de Claude Code. *Coût* :
   l'inverse d'Orca ; sans pilotage (ACP), ↩ met en file.
9. Décision : **Nyris pose la question de confiance du dépôt avant le premier chat** — pourquoi : `-p` saute celle de
   Claude et les hooks du dépôt partiraient. *Coût* : une question par dépôt jamais approuvé.
10. Décision : **transcription pleine largeur, sans bulles** — pourquoi : densité, lecture proche de la TUI. *Coût* :
    moins de séparation visuelle entre les tours (fond du message de l'utilisateur, marque `›`).
11. Décision : **contrôles par capacité, masqués quand absents** — pourquoi : T3Code l. 415 ; trois protocoles
    inégaux. *Coût* : une fonction absente pour un agent disparaît sans explication.
12. Décision : **capacités client ACP vides** — pourquoi : l'agent garde ses outils et ses permissions ; Nyris n'exécute
    rien pour lui. *Coût* : pas de suivi des écritures par le client ; repli à prévoir si un agent l'exige.
13. Décision : **surveillance de PR pour les chats et les terminaux d'agent, désactivée par défaut, un envoi par tête
    et par sorte, cinq par 24 h** — pourquoi : le propriétaire vit en terminal ; une boucle d'agent qui pousse faux doit
    s'arrêter. *Coût* : un sixième échec du jour attend l'utilisateur.
14. Décision : **arrêt au repos à 30 min, reprise après limite, nommage par génération, archivage à la fusion ou après
    7 jours** — pourquoi : défauts d'Orca et de T3Code. *Coût* : un premier message après le repos attend le démarrage
    de la CLI (1 à 3 s).
15. Décision : **file, brouillons (résumé de relais compris) et réserve en base ; rien d'autre de la conversation** —
    pourquoi : ce que l'utilisateur a tapé ou doit relire ne doit pas se perdre à la fermeture de l'app. *Coût* : son texte non envoyé est en clair dans la base (comme
    dans la transcription de la CLI).
16. Décision : **passage de relais en brouillon, jamais envoyé seul ; pas de session neuve automatique** — pourquoi :
    un relais se relit ; les CLI compactent seules. *Coût* : un clic de plus.
17. Décision : **`ctrl-shift-f11` pour la bascule hors de macOS** — pourquoi : `ctrl-shift-j` est la palette de saut de
    J4 ; Orca a cet autre raccourci. *Coût* : un raccourci peu mémorisable.
18. Décision : **une seule migration pour J7, posée par J7a ; numéros à la suite de J6e** — pourquoi : plans parallèles
    ; plans J6 pas encore écrits. *Coût* : tables créées avant leur plan.
19. Décision : **découpage J7a → (J7b ∥ J7c) → (J7d ∥ J7e) → J7f**, 65 tâches — pourquoi : J7a livre un chat Claude
    seul ; Claude et Codex ne se touchent pas côté démon ; composer et ACP non plus ; le cycle de vie a besoin des
    trois protocoles. *Coût* : la bascule ⌘⇧J n'arrive qu'en fin de jalon.
20. Décision : **reports** : HTML, visuels, MCP Apps, aperçus de liens en J12 ; plusieurs modèles, délégation, chat
    latéral, fil d'activité en J10 ; autres agents ACP, voix, secrets, correcteur, variables, import étranger, copie
    entre comptes en J14 ; `nyris search` en J8 ; Node géré, compactage au repos, zstd, `runOnSettle`, tableau de bord
    écartés — pourquoi : chacun dépend de son jalon ou ne sert pas le propriétaire (§8). *Coût* : ces lignes attendent.
