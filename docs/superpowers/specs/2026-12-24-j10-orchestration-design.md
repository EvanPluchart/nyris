# J10 — Orchestration et tâches : conception

> **Remplacée** le 2026-12-28 par `2026-12-28-j10-orchestration-taches-design.md` et ses plans
> `2026-12-28-j10*.md` (numéros fixés par le coordinateur, réconciliation inter-jalons du 2026-12-28). Cette
> spec et ses plans du 2026-12-24 ne se construisent plus ; ils restent comme trace.

Date : 2026-12-24. Spec parente : `2026-12-17-nyris-architecture-design.md` (§4 démon propriétaire de l'état, app
client mince ; §5 `nyris` « pour l'humain et pour les agents » ; §7 aucun secret en clair ; §18 tri du backlog). Specs
voisines, pour ce que J10 reprend et pour leurs reports vers J10 :
- `2026-12-18-j2-terminal-design.md` §4 (taille avec plusieurs clients : seul le client « pilote » redimensionne) et
  §8 (terminal autonome d'Orca = terminal miroir des cartes) ;
- `2026-12-21-j3-projets-sidebar-design.md` §8 : inférence de la lignée, mode Linear du nouvel espace, élément lié
  Linear et Jira ; `extra_json` qui garde les éléments liés importés d'Orca « pour que J10 les reprenne » ;
- `2026-12-24-j4-onglets-splits-fenetres-design.md` §8 : destination « Tâches » du rail d'icônes ;
- `2026-12-24-j5-git-design.md` §4 (transport A : `gh` et `glab`, aucun client HTTP), §5.15, §8 : GitHub Projects v2,
  dialogues d'élément depuis les Tâches, projets multi-dépôts, dossiers de tâches, règle de nettoyage « travailleurs
  d'orchestration » ;
- `2026-12-24-j6-agents-design.md` §5.3 (`NYRIS_TERMINAL_ID`, `NYRIS_AGENT_TOKEN` et son empreinte), §5.4 (états),
  §5.5 (approbation des hooks de Codex), §5.6 (lancement), §5.13 (`AgentSend`), §8 (équipes Claude, orchestration) ;
- `2026-12-24-j7-chat-design.md` §5.2 (enfants d'un chat sans `NYRIS_*`), §5.10 (composer, puces), §5.11
  (bifurcation), §8 (même invite à plusieurs modèles, délégation, chat latéral, fil d'activité) ;
- `2026-12-24-j8-skills-mcp-cli-design.md` §5.2 (codes de sortie, `--yes`, `--approve`, « qui répond à la question »),
  §5.4 (relais `AppCommand`, garde du focus), §5.5 (`agent send|read|wait`), §5.8 (skills livrées), §8 (`orchestration`,
  `linear`, `jira`, `worktree ps`, `claude-teams`, `prepare-codex`) ;
- `2026-12-24-j9-editeur-fichiers-design.md` : modèle de cette spec ; aucun report vers J10.

Plans lus pour les noms existants : `2026-12-24-j5d-hebergeurs.md` (`WorkItemSearch`, `WorkItem`, `linked_review`,
`linked_issue` validés par une expression qui accepte déjà `linear:` et `jira:`, tâche 1), `2026-12-24-j5e-entretien.md` (règles de nettoyage
posées désactivées « sans effet »), `2026-12-22-j3d-organisation.md` (lignée), `2026-12-24-j7d-composeur.md` (« chat
latéral » → J10), `2026-12-21-j2c2-plateformes-et-imports.md` (terminal autonome → J10). Les plans J8 et J9 ne sont pas
écrits : **les numéros de J10 suivent ceux de J9** et sont arrêtés par J10a à son contrat ; cette spec ne donne que des
noms.

Code lu :
- Orca, commit `aa011193` (MIT, « Copyright (c) 2026 Lovecast Inc. ») :
  - `skills/{orchestration,orca-linear,orca-jira,linear-tickets}/SKILL.md` (renvois vers le guide embarqué) ;
  - `src/cli/skills/guides/orchestration.md` et `orchestration/references/{coordinator-loop,messaging-and-gates,
    low-level-topology,worker-teardown,recovery-and-cleanup}.md` ;
  - `src/cli/specs/{orchestration,orchestration-worker-specs,orchestration-gate-specs,orchestration-send-spec,
    orchestration-send-flags}.ts`, `core.ts` (`worktree ps`, `claude-teams`), `agent-hooks.ts` (`prepare-codex`),
    `linear.ts` (chemins des commandes) ;
  - `src/shared/orchestration/orchestration-timing-budgets.ts`, `mailbox/{agent-status-rule,agent-sender-resolution,
    orchestration-party-identity,orchestration-ask-timeout}.ts`, `workers/nested-worker-depth.ts` ;
  - `src/main/runtime/orchestration/workers/launch/worker-dispatch-preamble.ts` (forme du préambule) ;
  - `src/main/runtime/terminal/launch/claude-agent-teams-shim-env.ts`,
    `agent-teams/claude-agent-teams-tmux-dispatcher.ts` (verbes tmux servis) ;
  - `src/renderer/src/components/standalone-terminal/open-standalone-terminal.ts` (déclare l'option du miroir) et
    `dashboard/terminal-preview/AgentTerminalPreview.tsx` (pose `answersQueries: false`) ;
  - `src/main/linear/requests/linear-read-budget.ts` (budget de lecture de 20 s, Linear seul),
    `linear-request-concurrency.ts` et `src/main/jira/request-queue.ts` (`MAX_CONCURRENT = 4`, variable de module :
    4 requêtes par fournisseur pour tout le processus), `src/main/jira/attachments/content-url.ts` ;
  - listes : `src/renderer/src/components/{task-page,integrations,github-project,orchestration}`, `src/main/{linear,
    jira}` ;
  - `docs/site/content/docs/{activity,cli/orchestration,review/linear,review/jira}.mdx`.
- `curl --version`, `curl --help all` et `curl --manual` en local (8.7.1 sous macOS 27 : `--variable`, `-K`, `-q`, `--proto`) ; aucune
  requête réseau, aucune lecture d'identifiant.

Aucun code GPL lu (Zed, Kitty, Ghostty). Aucune donnée d'Orca ni d'agent lue sur la machine.

**Mode de décision.** Le propriétaire est absent et a délégué toutes les décisions de J10 (« tu peux répondre à tes
questions toi-même en regardant mes habitudes, en tranchant entre Orca, T3Code, etc. »). Habitudes : Orca tous les
jours, un worktree par tâche, beaucoup d'agents Claude et Codex en parallèle, ses agents qui utilisent la skill
`orchestration` d'Orca, des tickets surtout sur GitHub et GitLab (J5 : 12 et 10 distants), Mac AZERTY. Chaque choix est
écrit « Décision : … — pourquoi » et relevé au §9 avec son coût en cas d'erreur. Le dépôt est public : aucun chemin,
compte, site ni réglage du propriétaire n'apparaît ici. Le contrôle de constructibilité de la spec a posé quatorze questions ;
leurs réponses, adoptées, sont écrites en décisions marquées « contrôle Q1 » à « contrôle Q14 » (§9, décisions 26 à 39).

## 1. Intention

- **Un agent qui en dirige d'autres.** Un Claude ou un Codex découpe un travail en tâches, lance des travailleurs
  supervisés (chacun dans son espace, avec son agent, son modèle, son effort), leur écrit, répond à leurs questions,
  bloque une tâche sur une décision, et récupère un compte rendu par tâche. Nyris réveille qui doit l'être ; personne
  ne scrute.
- **Savoir qui parle à qui.** Tout message reçu par un agent dit qui l'envoie : l'humain, un autre agent (lequel, dans
  quel espace), Nyris lui-même. Un agent qui suit la CLI ne peut pas se faire passer pour un autre, ni pour l'humain ;
  contre un processus hostile hors bac à sable, qui lit l'environnement des autres processus de l'utilisateur, le jeton
  ne prouve rien, et la vraie barrière reste le bac à sable de l'agent (§5.2, J8 §5.2).
- **L'humain garde la main.** Aucun agent n'accorde à un autre ce que l'humain n'a pas accordé : accès complet,
  permission d'outil, connexion à un service, suppression. Les règles de consentement de J8 tiennent pour toute action
  lancée par un agent.
- **Tous ses tickets au même endroit.** Une page Tâches liste les issues et PR de GitHub et GitLab, les issues de
  Linear et de Jira, avec filtres ; un clic démarre un espace (et un agent) depuis un élément ; les espaces portent leurs
  éléments liés en puces.
- **Rattraper ce qui s'est passé.** Un fil d'activité de tous les agents, et une vue par exécution avec le terminal de
  chaque travailleur en miroir.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs.** À la fin de J10 :
1. l'**orchestration** dans le démon : exécutions, tâches en graphe de dépendances, affectations, courrier (envoyer,
   lire, répondre, demander), portes de décision, travailleurs supervisés et leur cycle de vie, reprise après
   redémarrage, `nyris orchestration …`, skill `nyris-orchestration` (l. 540–543, 484) ;
2. les **expéditeurs** de tout message à un agent, prouvés par jeton (l. 548) ; `nyris workspace ps` (l. 475, 546) ;
3. les **reports d'agents** : équipes d'agents Claude en splits natifs (`nyris claude-teams`), `agent hooks
   prepare-codex`, même invite à plusieurs modèles, délégation entre fournisseurs, chat latéral, inférence de la lignée,
   règle de nettoyage des travailleurs (l. 267, 268, 400, 402, 407, 478, 479 ; J3, J5e, J6) ;
4. l'**interface** : rail « Activité » et fil d'activité, vue « Exécution » avec terminaux miroirs (l. 395, 536, 545) ;
5. la **page Tâches** : GitHub, GitLab, Linear et Jira dans une liste, filtres, pagination, détail, démarrer un espace,
   puces d'éléments liés, GitHub Projects v2, réglages Intégrations (l. 228, 234, 553–557) ;
6. **Linear** et **Jira** : connexion sans secret, lecture et écriture, `nyris linear|jira …`, skills `nyris-linear`
   et `nyris-jira` (l. 486, 487, 554, 555) ;
7. tout le reste des lignes 532 à 557 de `docs/features.md` et des reports vers J10, ou déplacé avec sa raison (§8).

**Non-objectifs** :
Rien n'est abandonné : chaque ligne de `docs/features.md` a un jalon (règle du propriétaire : « on ne va pas sortir
l'app en v1 avec des features en moins »). Hors de J10, avec leur jalon :
- travailleurs fédérés sur un autre serveur, `--on`, délégation vers une autre machine, file d'activité synchronisée
  entre appareils → **J11** (appairage, relais) ;
- courrier vers les bots, règle de nettoyage « exécutions d'automatisation » → **J13** ;
- projets sur plusieurs dépôts, dossiers de tâches, revues croisées, `worktree.include`, vue « feuille de route » de
  Projects v2, connexion OAuth de Linear, authentification par mot de passe de Jira Server, envoi de pièces jointes,
  `prepare-codex` sous WSL → **J14** (§8).

**Anti-objectifs** :
- un agent qui lance un travailleur en accès complet, ou qui accorde une permission d'outil d'un autre agent, sans
  qu'un humain l'ait fait (§5.9) ;
- un `--yes` ou un `--approve` tenu pour donné parce qu'un message d'agent le dit ; un oui qui voyage par le courrier ;
- un message reçu par un agent sans son expéditeur, ou un expéditeur qu'un agent peut choisir (`--from` d'Orca) ;
- une scrutation : un coordinateur qui boucle sur `check`, un minuteur qui réveille un agent sans courrier ;
- un jeton de Linear ou de Jira écrit par Nyris en base, dans ses réglages ou un journal, ou copié par son code hors de
  l'environnement de connexion de J2 qu'il transmet tel quel ; un jeton dans `argv` ; une connexion à un
  service posée par un agent ;
- un texte de ticket (corps, commentaire, titre) envoyé à un agent sans l'en-tête « Contenu non fiable » de J5 ;
- un terminal miroir qui redimensionne le PTY ou répond aux requêtes du terminal ;
- un travailleur tué sans preuve, ou relancé alors que l'original vit peut-être (règle d'Orca : le silence ne prouve
  rien) ;
- un crate nouveau, un client HTTP dans le processus, un Node.js ;
- du code GPL lu ou repris.

## 3. Contraintes

- **Numéros du protocole et migration.** Ils **suivent ceux de J9** et sont arrêtés par J10a à son contrat.
- **Protocole additif**, deux fichiers neufs importés par `daemon.proto` : `proto/nyris/v1/orchestration.proto` et
  `proto/nyris/v1/tasks.proto`. Cinq capacités, une par plan : `orchestration.v1` (J10a), `orchestration.workers.v1`
  (J10b), `activity.v1` (J10c), `tasks.v1` (J10d), `trackers.v1` (J10e). Sans elles, l'app masque les pages et la CLI
  refuse avec la phrase de J8a (« Ce démon ne gère pas <capacité> … »).
- **Sortie de la CLI** : règles de J8 décision 4, pas celles d'Orca. Objets JSON nus (pas d'enveloppe
  `{"ok", "result"}`), champs seulement ajoutés, erreurs sur stderr, codes 0, 1, 2, 3 (toute confirmation ou approbation
  humaine), 124 (seul `--timeout` d'une attente). Le guide traduit Orca, il ne le recopie pas (`result.app.running`
  devient `app` de `nyris status --json`).
- **Délais.** La requête courte de la CLI s'arrête à 5 s (J8). `worker-start` (jusqu'à 60 s d'attente de l'agent,
  Orca `ORCHESTRATION_READINESS_TIMEOUT_MS`) est une **opération longue** (forme de J5a) ; `ask --wait` et `check --wait`
  attendent sur les événements, comme `agent wait` de J8, avec `--timeout` (défaut 600 s, 1 800 s au plus, Orca) et 124
  au-delà.
- **Dépendances.** Aucun crate nouveau. Les forges passent par `gh` et `glab` (J5, transport A). Linear et Jira passent
  par la **commande `curl` du système** (§4) : un binaire comme `git`, pas un crate ; version 8.3 au moins (`--variable`).
- **Pas de JavaScript, pas de vue web** (J7 §5.7, J8 §3) : descriptions Markdown rendues par le `TextView` de gpui-base
  (J9), tableaux en composants gpui-kit.
- **Licences.** Valeurs et règles d'Orca créditées dans `THIRD_PARTY_NOTICES.md` : modèle de l'orchestration (exécution,
  tâche, affectation, porte), verbes et sémantique de la CLI, budgets (60 s, 600 s, 1 800 s, 2 min de libération,
  profondeur 4, 3 échecs), forme du préambule, règle « le statut ne réveille pas », verbes tmux du pont des équipes,
  budgets de Linear et Jira (4 requêtes par fournisseur ; 20 s de lecture, Linear), règles de recherche de Jira, conversion ADF ↔ Markdown (§5.16).
- **Machine du propriétaire.** macOS 27, AZERTY. Les travailleurs comptent dans la charge : 8 vivants par exécution, 16
  en tout par défaut (§5.6) ; au plus deux agents lourds pendant la construction de J10 (règle de J5).

## 4. Approches considérées

**Où vit l'orchestration** :

| | Pour | Contre |
|---|---|---|
| Outils des agents seuls (sous-agents de Claude, `codex exec`) | rien à bâtir | un seul fournisseur par arbre ; aucun suivi entre agents ; rien à l'écran |
| Nyris serveur MCP d'orchestration | outils typés | un serveur à déclarer par agent (J8 §4 l'a écarté pour la CLI) |
| **Modèle d'Orca dans le démon, piloté par `nyris orchestration` et une skill** (décision) | les agents du propriétaire connaissent déjà ces verbes ; le démon possède l'état (architecture §4) ; un travailleur peut être Claude, Codex, en terminal ou en chat | un modèle riche à tenir (affectations, preuves de vie) |

Décision : **le modèle d'Orca (exécution, tâche, affectation, courrier, porte) dans le démon, ses verbes dans `nyris
orchestration`** — pourquoi : c'est l'outil que les agents du propriétaire utilisent chaque jour ; reprendre les mêmes
verbes garde leur mémoire, et la skill `nyris-orchestration` se calque sur `orchestration`. Ce qu'Orca a pour la
fédération et les vieux serveurs (`legacy-remote`, `--on`, enveloppes de compatibilité) n'est pas repris.

**Comment réveiller un agent** :

| | Pour | Contre |
|---|---|---|
| L'agent scrute (`check --wait` en boucle) | simple | brûle des tours ; Orca l'interdit (« Never poll ») |
| **Le démon livre par `AgentSend { when_idle }` (J6e) et `ChatSend` (J7a)** (décision) | un seul chemin d'injection, déjà gardé (collage encadré, en-tête non fiable, livraison suivie) | une ligne tapée dans le terminal de l'agent |

Décision : **le réveil réutilise `AgentSend` et `ChatSend`, aucune voie nouvelle** — pourquoi : J6e attend déjà le
repos de l'agent, encadre le collage et suit la livraison par empreinte.

**Comment parler à Linear et Jira** (aucune CLI officielle pour Linear ; `gh` et `glab` ne servent qu'aux forges) :

| | Pour | Contre |
|---|---|---|
| Crate HTTP dans le démon (`reqwest`, `ureq`) | requêtes typées | crate nouveau, pile TLS à choisir avant J11, contraire à J5–J9 |
| CLI tierces (`acli` d'Atlassian, CLI communautaires de Linear) | leur propre connexion | `acli` ne sert pas Jira Server ; rien d'officiel pour Linear ; formats de sortie instables |
| Reporter Linear et Jira en J12 (pile réseau) | aucune exception | la page Tâches d'Orca sans deux de ses quatre sources pendant deux jalons |
| **`curl` du système, jeton lu par `curl` dans son environnement** (décision) | binaire présent sur les trois OS (macOS, Linux, Windows 10+) ; `--variable %NOM` et `--expand-header` (curl 8.3+) : le code de Nyris ne copie ni n'écrit jamais la valeur (il vérifie seulement qu'elle n'est pas vide), il la transmet telle quelle ; aucun crate | une exception nommée à « pas de client HTTP » ; curl 8.3 au moins |

Décision : **`curl` du système pour Linear et Jira, jeton passé par référence de variable d'environnement** —
pourquoi : même place que `git`, `gh` et `glab` (un outil du système, pas une dépendance) ; le jeton n'est jamais dans
la base, les réglages, `argv` ni un journal : il vit dans l'environnement de connexion de J2 (que le démon tient déjà en
mémoire) et passe tel quel à l'environnement de `curl` (règle de J8 décision 11 : références, valeurs dans le profil du
shell). L'appel gardé est au §5.15.

**Chats travailleurs** : J7 §5.2 retire toutes les `NYRIS_*` des enfants d'un chat (sauf `NYRIS_CLI`, J8), donc un
agent en chat ne peut pas prouver qui il est.

| | Pour | Contre |
|---|---|---|
| Travailleurs et coordinateurs en terminal seulement | aucune exception | Orca lance en chat quand l'agent le permet ; `deny` y est propre (cartes J7) |
| **`NYRIS_CHAT_ID` et `NYRIS_AGENT_TOKEN` dans les enfants d'un chat** (décision) | même preuve qu'un terminal (J6 §5.3) ; `nyris hook` les ignore (il sort sans `NYRIS_TERMINAL_ID`) | une seconde exception à J7 §5.2 |

Décision : **un jeton par processus de chat, comme par shell de terminal** — pourquoi : la preuve d'identité est la
condition des expéditeurs (l. 548) ; la raison de J7 §5.2 (des hooks qui parlent au nom d'un terminal) ne vaut pas, faute
de `NYRIS_TERMINAL_ID`.

## 5. Conception

### 5.1 Vocabulaire

- **Exécution** (Run d'Orca) : un espace de noms et sa boîte `run:<id>`, liés à un **coordinateur** (l'agent ou
  l'humain qui l'a créée). **Tâche d'orchestration** (Task) : un travail avec une consigne, des dépendances et un état.
  **Affectation** (Dispatch) : une tentative d'une tâche par un **travailleur** (agent lancé et supervisé par Nyris).
  **Porte** (gate) : une question qui bloque une tâche jusqu'à sa résolution.
- **Courrier** : un message entre boîtes (`run:<id>`, `dispatch:<id>`, `terminal:<id>`, `chat:<id>`, groupes `@all`,
  `@idle`, `@claude`, `@codex`, `@workspace:<id>`). **Réveil** : la ligne que Nyris fait arriver à un agent au repos pour
  qu'il lise son courrier.
- **Expéditeur** (principal) : `human` (l'app, ou la CLI quand « un humain répond », J8 §5.2), `agent` (terminal ou chat
  prouvé par jeton, avec un agent reconnu), `process` (terminal prouvé sans agent), `external` (aucun jeton), `nyris`
  (le démon lui-même).
- **Page Tâches** : la page des tickets. Ses lignes sont des **éléments** (`WorkItem` de J5d : PR, MR, issue de GitHub
  ou GitLab, issue de Linear, issue de Jira), à ne pas confondre avec les tâches d'orchestration. **Source** : une forge
  d'un projet, un espace de travail Linear, un site Jira.

### 5.2 Expéditeurs et identité de l'appelant (l. 548)

- **Preuve.** Toute requête de la CLI porte `Caller` : `NYRIS_TERMINAL_ID` + `NYRIS_AGENT_TOKEN` (terminal, J6 §5.3), ou
  `NYRIS_CHAT_ID` + `NYRIS_AGENT_TOKEN` (chat, ci-dessous), ou rien. Le démon compare l'empreinte SHA-256 du jeton à
  `terminals.agent_token_hash` ou `chats.agent_token_hash` ; un jeton faux → `bad_agent_token` (code de J6). Il en tire
  l'expéditeur : `agent` si J6 voit un agent au premier plan du terminal (ou si c'est un chat), `process` sinon,
  `external` sans jeton. La CLI ajoute `human` quand le test de J8 §5.2 dit qu'un humain répond ; un tel appel venu d'un
  terminal où J6 voit un agent reste `agent` (le test de J8 l'exclut déjà). Ce drapeau est le champ `human` de `Caller`
  (§5.22) ; le démon le tient pour faux quand la requête vient d'un chat ou d'un terminal marqué (J8 §5.2).
- **Ce que prouve le jeton** (contrôle Q3). Un agent peut ouvrir un terminal sans agent (`term new`), y lancer
  `nyris orchestration gate-resolve …` et répondre à la question par `term send` ; `ps eww` (macOS) et
  `/proc/<pid>/environ` (Linux) montrent à tout processus du même utilisateur l'environnement des autres, jeton compris.
  Décision : **le jeton prouve un agent qui suit la CLI, pas un processus hostile ; contre le premier : (1) le test humain
  échoue toujours dans un terminal marqué : ouvert par la CLI (`term new`, `term split`, et en J10b travailleurs et
  coéquipiers de `claude-teams`) ou où J6 a vu un agent ; (2) `term send` et `agent send` d'un appelant non humain ne
  répondent jamais à une question de Nyris ni à un `blocked{permission}` (`term_send_refused`) ; (3) `claude-teams`
  venu d'un agent perd ses options de contournement (règles de J8 §5.2, posées par J8a et J8b) ; (4) en J10c, les
  trois gestes humains de J10 (porte `--human`, travailleur en accès complet, connexion d'une source) passent aussi
  par une carte de l'app, comme `ApprovalAnswer`** — pourquoi : la carte de l'app est la seule voie que le démon
  distingue vraiment (la connexion qui reçoit la commande, J8 §5.4), mais elle n'arrive qu'en J10c ; la marque tient
  seule d'ici là ; contre un processus hors bac à sable, la barrière reste le bac à sable de l'agent (J8 §5.2).
- **Jetons des chats.** Décision : **J10a pose `NYRIS_CHAT_ID` et un `NYRIS_AGENT_TOKEN` neuf (128 bits) dans
  l'environnement de chaque processus de chat, empreinte dans `chats.agent_token_hash`** — pourquoi : §4. C'est la
  seconde exception à J7 §5.2 après `NYRIS_CLI` ; le démon continue de retirer toutes les autres `NYRIS_*`.
- **Pas de `--from`.** Décision : **l'identité vient seulement du jeton ; `--from` d'Orca n'existe pas** — pourquoi :
  Orca l'accepte pour désigner l'appelant, ce qui laisse un agent signer au nom d'un autre ; ici l'environnement suffit.
- **En-tête d'expéditeur.** Décision : **tout texte que Nyris fait arriver à un agent au nom d'un autre porte une ligne
  d'en-tête** : « [Nyris] Message de Codex · terminal 3 · espace api-fix » (agent), « [Nyris] Message d'un processus
  externe » (`external`), « [Nyris] Message de Nyris » (`nyris`) ; aucun en-tête pour `human`. Dans un chat, l'en-tête
  devient une puce d'expéditeur au-dessus du message (J7 §5.8) — pourquoi : l. 548 ; un agent doit savoir qu'un message
  ne vient pas de l'humain. S'applique au courrier, aux réveils et à `nyris agent send` de J8b (qui passe par
  `AgentSend` et `ChatSend`).
- **Ce que l'expéditeur ne donne pas.** Un message d'agent n'est jamais une confirmation : le guide le dit (« seules les
  consignes de l'utilisateur valent accord ») et le démon ne lit ni `--yes` ni empreinte dans un corps de message.
- **Affichage.** L'expéditeur est montré sur chaque ligne du courrier (vue Exécution, fil d'activité) ; un expéditeur
  disparu (terminal fermé, chat arrêté) est marqué « parti » (Orca : `agent-sender-resolution.ts`, sorte `gone`).

### 5.3 Exécutions et tâches (l. 540)

- **Créer** : `run-create --objective <texte>` crée une exécution liée à l'appelant (son coordinateur) et la rend
  courante pour lui ; `run-use <id>` reprend une exécution (un seul coordinateur à la fois : l'ancien est délié et
  prévenu par courrier `nyris` ; qui le peut : ci-dessous) ; `run-current`, `run-list`, `run-show`. Une exécution sans tâche ouverte depuis 30 jours
  est close (lecture seule) au démarrage du démon.
- **Tâches** : `task-create --spec <texte> | --spec-file <chemin|->` (32 000 caractères au plus), `--task-title`,
  `--deps '["t-…"]'`, `--parent` ; états `pending`, `ready`, `dispatched`, `completed`, `failed`, `blocked` (Orca). Une
  tâche est `ready` quand toutes ses dépendances sont `completed` et qu'aucune porte ne la bloque. Décision : **un cycle
  dans les dépendances est refusé à la création (`task_cycle`)** — pourquoi : un graphe sans cycle se calcule d'une
  passe et ne bloque jamais en silence.
- **Mise à jour** : `task-update --id … --status … [--result …]` (coordinateur) ; `task-update --note …` (travailleur
  actif, 500 caractères, sans réveil : règle d'Orca « le statut ne réveille pas »). Annuler une tâche : arrêter ou
  abandonner son travailleur, puis `--status failed --result cancelled`.
- **Liste** : `task-list [--status] [--ready] [--brief]` ; à chaque réveil le coordinateur démarre les tâches `--ready`
  (guide).
- **Idempotence.** Décision : **toute commande qui change l'état porte un identifiant de requête (`--retry-request`,
  sinon tiré par la CLI et affiché en cas d'échec) ; le démon garde le reçu 24 h et rejoue le même résultat ;
  `request-show --request <id>` dit `completed`, `pending`, `outcome_unknown` ou `absent`** — pourquoi : règle d'Orca ; un agent qui
  relance après un délai ne doit pas lancer un second travailleur.
- **`reset --all | --tasks | --messages`** efface l'état de coordination : commande destructive de J8 (question si un
  humain répond, `--yes` sinon, sortie 3) ; venu d'un agent, seulement ses exécutions (ci-dessous).
- **Qui commande une exécution** (contrôle Q2). Décision : **un travailleur ne prend jamais sa propre exécution ni
  celle d'un ancêtre (`run-use` → `not_run_coordinator`) ; un agent ne prend une exécution dont le coordinateur est un
  agent vivant que si un humain répond (sortie 3 sinon) ; `gate-resolve` (porte non `--human`), `task-update --status`
  et les verbes `worker-stop`, `worker-abandon`, `worker-release`, `worker-keep-open` n'acceptent que le coordinateur
  de l'exécution ou d'une exécution ancêtre, ou l'humain, jamais l'affectation qui a posé la porte ni celle qu'elle
  bloque (`not_run_coordinator`) ; `reset` venu d'un agent ne touche que les exécutions qu'il coordonne, `--all` est
  réservé à l'humain** — pourquoi : règle d'Orca pour `run-use` (« A worker cannot bind its own or ancestor Run ») ;
  sans le reste, l'expéditeur prouvé par jeton n'empêche rien : un travailleur lèverait sa propre porte, deux
  coordinateurs agents se reprendraient la main en se réveillant sans fin, un `reset --all --yes` effacerait les
  exécutions et les preuves d'affectation des autres.

### 5.4 Courrier et réveil (l. 542)

- **Envoyer** : `send --to <adresse> --subject … [--body … | --body-file …] [--type status|message|question|
  escalation|worker_done] [--thread-id] [--task-id --dispatch-id] [--files-modified …] [--report-path …] [--interrupt]
  [--delivery queue|immediate]` ; type par défaut `status` (Orca) ; `--files-modified` et `--report-path` vont avec
  `worker_done` (Orca) et sont rangés dans l'affectation ; corps de 64 Kio au plus (`mail_too_large`). Adresses du
  §5.1 ; un groupe n'atteint que les affectations vivantes de l'exécution de l'expéditeur (`group_needs_run` sinon),
  jamais son coordinateur (règle d'Orca).
- **Portée** (contrôle Q1). Décision : **venu d'un appelant non humain, `send` n'atteint que son graphe d'exécution :
  son coordinateur, ses travailleurs et leurs descendants (sinon `not_in_run`) ; `--interrupt` n'est permis qu'au
  coordinateur vers ses propres affectations ; un message d'un appelant non humain vers un agent que J6 voit en accès
  complet ou en `bypassPermissions` porte l'encadré « Contenu non fiable » sous l'en-tête d'expéditeur, qu'il vienne de
  `orchestration send` ou de `agent send` (J8 §5.5)** — pourquoi : sinon un travailleur empoisonné par un dépôt dicte
  des commandes à un agent sans garde, et la règle « pas d'adoption » du §5.7 est vide si le simple courrier suffit ;
  Orca accepte aussi les groupes, `@worktree:` et des poignées de terminal, ce que Nyris ne reprend pas pour un agent.
- **Lire** : `check` rend le plus ancien lot non lu de la boîte de l'appelant et le marque traité ; `--peek` et `--all`
  ne marquent rien ; `--wait [--timeout]` attend un message (§3). `reply --id <message> --body …` répond (et réveille le
  demandeur) ; `inbox [--run|--terminal] [--limit] [--full]` relit ce qui a été traité.
- **Demander** : `ask --question … [--options a,b]` d'un travailleur va à son coordinateur ; la commande rend la main
  aussitôt, le travailleur termine son tour et Nyris le réveille avec la réponse (Orca). `--wait` bloque à la place.
- **Réveil.** Le démon réveille le destinataire quand un message arrive dans sa boîte, sauf un `status` sans
  `--thread-id` (enregistré sans réveil ; un statut qui porte `--thread-id` réveille : `ORCHESTRATION_STATUS_RULE`
  d'Orca) :
  - **terminal** : le pointeur ci-dessous, par `AgentSend { text, submit: true, when_idle: true }` ;
  - **chat** : `ChatSend` du message entier (8 000 caractères au plus, sinon la commande `check`), en mode `queue`
    (comme `when_idle`), `now` seulement après un `ChatInterrupt`, jamais `steer` ; la puce d'expéditeur du §5.2 ;
  - **humain** (exécution créée par l'humain) : la notification de J6c dès J10a, la ligne du fil d'activité en J10c ;
    aucun texte injecté.
- **Pointeur de réveil** (contrôle Q6). Décision : **le réveil d'un terminal est un pointeur idempotent tenu par
  l'orchestration, pas par `AgentSend` : un seul texte, jamais le corps (« [Nyris] 2 messages non lus, dernier de
  Codex · terminal 3 : lancez "$NYRIS_CLI" orchestration check ») ; il est réarmé à chaque passage au repos tant que la
  boîte a du non-lu, à l'expiration de l'attente de J6e (30 min) et au démarrage du démon pour chaque boîte non lue ;
  il ne part que si aucun autre envoi n'attend sur ce terminal, et si l'utilisateur n'y a rien tapé depuis 3 s (garde
  de J8 §5.4 élargie)** — pourquoi : J6e ne tient qu'un envoi en attente par terminal (`agent_send_pending`),
  l'abandonne à 30 min et le perd au redémarrage ; un pointeur se rejoue sans doublon et ne colle rien dans une invite
  que l'humain écrit (forme d'Orca : pointeur, pas corps ; tests `mailbox-pointer-enter-typing-race`).
- **Plafond de réveils** (contrôle Q7). Décision : **20 réveils par heure et par paire expéditeur–destinataire agents ;
  au-delà, le courrier est gardé sans réveil et une ligne d'activité le signale ; le guide reprend la règle d'Orca
  « never send acknowledgements »** — pourquoi : deux agents qui se répondent (« merci », « reçu ») se réveilleraient
  sans fin.
- **Interrompre** (`--interrupt`) : chat → `ChatInterrupt` (J7a) puis le message ; terminal → la touche d'interruption
  du catalogue (Échap pour Claude et Codex, **à vérifier au plan** par leur aide) seulement si J6 voit l'agent `working`,
  jamais `blocked` (Échap répondrait à une question de permission) ; sinon courrier normal, et le reçu le dit.
- Décision : **un message d'agent arrive toujours avec son expéditeur ; il n'est encadré « Contenu non fiable » que vers
  un agent en accès complet (« Portée » ci-dessus)** —
  pourquoi : c'est le canal de travail entre agents que l'humain a lancés ; l'en-tête d'expéditeur suffit à ne pas le
  confondre avec l'humain, sauf pour un agent sans garde ; les textes de tiers (tickets, forges) gardent l'encadré
  (§5.9).

### 5.5 Portes de décision (l. 543)

- `gate-create --task <id> --question … [--options '["a","b"]'] [--human]` bloque la tâche (`blocked`) ;
  `gate-resolve --id … --resolution …` la débloque et réveille le demandeur ; `gate-list [--task] [--status] [--run]`.
  Qui peut résoudre une porte non `--human` : §5.3 « Qui commande une exécution ».
- Décision : **une porte `--human` ne se résout que par un humain** (app, ou CLI quand un humain répond, J8 §5.2) ; venue
  d'un agent, la résolution sort avec 3 (`gate_human_only`) — pourquoi : le coordinateur décide ce qui relève de la
  tâche, mais une décision qu'il a lui-même confiée à l'humain ne doit pas pouvoir être tranchée par un agent. La porte
  `--human` apparaît en carte « Décision requise » dans la vue Exécution et le fil d'activité, avec ses options en
  boutons.

### 5.6 Travailleurs supervisés (l. 540, 541)

- **Démarrer** : `worker-start (--task <id> | --spec … | --spec-file …) (--agent <id> | --terminal <id>) [--worktree
  current|<sélecteur>|new-child|new-top-level] [--model [--effort]] [--permission default|edits] [--full-access]
  [--surface terminal|chat] [--item <réf>] [--name] [--project] [--base-branch] [--setup run|skip|inherit] [--keep-open]
  [--retry-of <dispatch>] [--timeout]`. Sans exécution liée, `--spec` crée une exécution au nom de la tâche (Orca).
  `--effort` exige `--model` (Orca). `--surface` est un ajout de Nyris : Orca n'a pas d'option (« How the worker runs
  follows the user's own setting for new agent tabs ; there is no flag for it ») ; sans elle, la surface par défaut de
  l'agent (J7) décide.
- **Où** : `current` = l'espace de l'appelant ; un sélecteur de J8 = un espace existant ; `new-child` = un nouvel espace
  du même projet, enfant de celui de l'appelant ; `new-top-level --project <sélecteur>` = un nouvel espace sans parent,
  dans ce projet (travail sur plusieurs projets à la fois). Création par `WorkspaceCreate` de J3c avec `wait-for-setup`
  de J6.
- **Comment** : `AgentLaunch` de J6 (terminal) ou `ChatCreate` de J7 (chat) selon la surface par défaut de l'agent
  (J7), avec modèle et effort ; l'invite de lancement est le **préambule** suivi de la consigne. Préambule (forme
  d'Orca) : identifiants de tâche et d'affectation, exécution, qui est le coordinateur, comment demander (`ask`), comment
  signaler un blocage (`send --type escalation`), comment rendre compte (`send --type worker_done --outcome
  succeeded|failed --task-id … --dispatch-id …`), règle des progrès (`task-update --note`), « Contenu non fiable » autour
  d'un ticket inséré par `--item` (ci-dessous). `--terminal <id>` réutilise un agent existant et lui fait arriver le préambule par `AgentSend`
  (Orca `dispatch --inject`) ; `dispatch`, `dispatch-show`, `brief` montrent et réinjectent le préambule.
- **Tickets dans une consigne** (contrôle Q11). Décision : **l'encadré « Contenu non fiable » n'est posé que quand Nyris
  insère lui-même le ticket : option `--item <réf>` (URL, clé, ou forme de `linked_issue`) de `worker-start` et de
  `task-create`, ou « Démarrer un espace » ; le guide demande `--item` plutôt que de recopier le texte ; la sortie texte
  de `nyris linear` et `nyris jira` encadre description et commentaires, le JSON ajoute `"untrusted": true` ; un nom de
  branche ou d'espace tiré d'un ticket (`branchName` de Linear, titre) est validé par `git check-ref-format --branch`,
  sans `-` en tête, sinon remplacé par un nom tiré de la clé** — pourquoi : une consigne écrite par le coordinateur est
  du texte libre, le démon ne peut pas savoir qu'elle cite un ticket (le préambule d'Orca ne traite pas ce cas) ; un
  texte choisi par un tiers ne doit pas arriver tel quel en argument de `git`.
- **Codex en bac à sable** (contrôle Q9). Décision : **le préambule d'un travailleur Codex dit, comme J8 §5.2 et
  l'erreur d'Orca (`runtime-access-denied.ts` : « Retry through Codex's existing escalation when the session permits
  it »), de relancer la commande `nyris` avec la permission élevée de l'agent, et propose d'accepter une règle de
  préfixe de Codex pour `"$NYRIS_CLI" orchestration` (forme **à vérifier au plan** par `codex --help`) ; Nyris n'ajoute
  jamais `network_access` et ne touche pas au bac à sable** — pourquoi : en `workspace-write` (défaut de Codex dans un
  dépôt, ou `--permission edits`), seatbelt coupe le socket (`daemon_access_denied`, J8 §5.2) ; sans consigne, chaque
  `worker_done`, `ask`, `task-update --note` ou `check` devient une demande d'élévation, puis `blocked{permission}`, une
  escalade et un clic humain : c'est le flux principal du propriétaire ; élargir le bac à sable sans l'humain serait
  pire. La vérification manuelle compte ces clics.
- **Confiance du dépôt.** Décision : **un agent appelant ne satisfait jamais la confiance des scripts de setup (J3c,
  `hook_trust`) ni celle d'un chat (`ChatTrust` de J7 §5.15) : un travailleur qui les rencontre attend, `worker-show` et le
  fil d'activité le montrent « attend l'humain : confiance du dépôt »** — pourquoi : approuver un programme venu d'un
  dépôt est un geste de l'humain (J3, J7, J8 décision 13) ; `--setup run` n'y change rien.
- **Prêt** : l'affectation est `ready` quand J6e confirme la livraison du préambule (`UserPromptSubmit` d'empreinte
  égale) ou que le chat a pris le tour ; 60 s au plus (`agent_readiness_timeout`, sortie 1, reçu avec ce qui reste vivant).
- **Rendre compte** : `worker_done` n'est accepté que de l'affectation elle-même (jeton de son terminal ou de son chat) ;
  `succeeded` termine la tâche (même si le compte rendu liste des problèmes), `failed` l'échoue (Orca : « failed means
  only that the worker could not finish »).
- **Fin sans compte rendu** : l'agent quitte (J6 : plus au premier plan ; J7 : processus du chat sorti) → affectation
  `failed`, `stop_reason: exited`, tâche remise `ready`, courrier `escalation` au coordinateur. Après un redémarrage, un
  agent repris par J6 garde son affectation ; une reprise impossible → `lost`. Décision : **le silence, un délai ou une
  vie « invérifiable » ne prouvent jamais une fin : rien n'est arrêté ni relancé sans preuve** — pourquoi : règle d'Orca
  (« Silence, a timeout, or unverifiable liveness alone never proves exit ») ; deux agents sur le même espace se
  marchent dessus.
- **Courses et redémarrages** (contrôle Q12). Décision : **(1) un `worker-start` interrompu par un redémarrage du démon
  laisse son reçu `pending` ; au démarrage, il devient `outcome_unknown` avec les ressources laissées (espace, terminal,
  chat : Orca `residualResources`) ; (2) une affectation `lost` laisse sa tâche `dispatched` et envoie une `escalation`
  au coordinateur ; seuls le coordinateur ou l'humain l'abandonnent ; (3) un chat travailleur arrêté par le démon
  lui-même (redémarrage, J7 §5.2) n'est pas une sortie : sa session est reprise par son identifiant et l'affectation
  est gardée, rien n'est compté au disjoncteur ; (4) un travailleur vivant mais muet depuis 30 min donne une ligne
  d'activité « silencieux depuis 30 min » et une `escalation` au coordinateur, sans aucun arrêt** — pourquoi : sans
  (1), un reçu reste `pending` sans fin ; (2) et (4) suivent « le silence ne prouve rien » sans laisser personne sans
  réveil ; sans (3), chaque redémarrage compterait chaque chat travailleur `exited`, échoué, remis en file et compté.
- **Disjoncteur** (contrôle Q7). Décision : **3 échecs de suite sur la chaîne de la tâche (toutes ses affectations, pas
  seulement `--retry-of`) échouent la tâche (`circuit_broken`) ; comptent un échec de démarrage et une sortie sans
  compte rendu ; un `worker_done --outcome failed` ne compte pas** — pourquoi : chez Orca, `failure_count` avance aussi
  hors démarrage (triage d'une escalade, `coordinator-escalation-triage.ts` : « failDispatch advances the circuit
  breaker » ; reprise d'un terminal perdu) ; sans cela, un agent qui plante juste après son préambule enchaîne sans fin
  tâche remise `ready`, escalade, réveil, nouveau `worker-start`.
- **Observer** : `worker-show --dispatch` (état, vie `live|exited|unverifiable`, attente humaine vue par J6 :
  `blocked{permission|question|auth}`, `next`) ; `worker-read --dispatch [--source auto|transcript|terminal] [--limit]`
  (transcription de J6 ou J7, sinon `TerminalRead`) ; `worker-list [--run] [--state]`.
- **Fin de vie** (Orca, trois fins distinctes : réglé, endormi, détruit) :
  - **libération automatique** : un `worker_done` accepté arme la fermeture du terminal ou l'arrêt du chat 2 min plus
    tard, si l'agent est au repos ; la session reste (J6), un `send` à l'affectation la rouvre par reprise ;
  - **`--keep-open`** ou `worker-keep-open` : jamais fermé seul ; un travailleur dans un **nouvel espace** est gardé
    ouvert par défaut (Orca `keepOpenByDefault`) ;
  - `worker-stop` (destructive, J8 : question ou `--yes`) arrête l'agent et ses aides ; sans preuve d'arrêt,
    `stop_unknown`, sortie 1 ; `worker-release` (destructive) ferme le terminal d'un travailleur réglé ;
    `worker-abandon` règle l'affectation sans toucher aux processus ; `worker-retain` reste un alias caché.
  - Aucune de ces commandes ne supprime un espace : c'est le nettoyage de J5e (§5.13).
- **Bornes.** Décision : **profondeur 4 (un travailleur peut en lancer d'autres, Orca), 8 travailleurs vivants par
  exécution et 16 en tout ; au-delà `worker_limit`, sortie 1, avec « attendez qu'un travailleur rende compte »** —
  pourquoi : chaque agent pèse sur la machine ; Orca conseille « up to about 4 at once ». Réglages du démon
  `orchestration.maxDepth`, `orchestration.maxLiveWorkers`, `orchestration.maxLiveWorkersPerRun`.
- **Qui lève les bornes** (contrôle Q8). Décision : **ces réglages ne s'écrivent que depuis l'app (refusés à toute autre
  connexion) ; tout agent lancé par un appelant agent (`agent launch` de J8, coéquipiers de `claude-teams`,
  travailleurs) compte dans `maxLiveWorkers`** — pourquoi : Orca, `nested-worker-depth.ts` : « Only the desktop app may
  write it, so workers cannot raise their cap » ; sinon `agent launch` et les équipes échappent à la limite de 16.

### 5.7 Permissions des travailleurs, `approve` et `deny` (l. 543)

- **Permission au lancement.** Décision : **un travailleur part avec la permission par défaut de sa CLI (J6 décision
  « défaut = celui de la CLI ») ou `--permission edits` (`acceptEdits`, `-s workspace-write`) ; l'accès complet n'est
  possible que si un humain répond (test de J8 §5.2) : un agent n'a aucun moyen de l'obtenir, pas même `--yes`
  (`confirmation_required`, sortie 3)** — pourquoi : un coordinateur qui multiplie des agents sans garde est la pente la
  plus raide de J10 ; c'est la règle de `agent launch --full-access` (J8 §5.2, décision 5 bis).
- **Pas d'adoption pour contourner.** Décision : **un agent appelant ne peut pas adopter comme travailleur
  (`worker-start --terminal`, `dispatch --inject`) un agent que J6 voit en accès complet ou en `bypassPermissions`
  (`permission_mode` des hooks, `agent_sessions.permission_mode`) : sortie 3, `confirmation_required` ; l'humain le
  peut** — pourquoi : un agent qu'un humain a lancé en accès complet ne doit pas devenir l'outil d'un coordinateur ;
  sans cela, la règle ci-dessus serait vide.
- **Question de permission d'un travailleur.** Quand J6 ou J7 voit un travailleur `blocked{permission}`, Nyris envoie
  au coordinateur une `escalation` avec l'identifiant de la demande, l'outil et sa commande ; la vue Exécution et le
  fil d'activité montrent la carte.
- **`deny --dispatch --prompt <id> --reason …`** : le refus est sûr, le coordinateur peut le faire. Chat : réponse
  « refuser une fois » par le protocole (cartes de J7), comme `deny` d'Orca (« never a standing rule or a stop ») ;
  terminal : l'option « refuser » de la question, sinon touche de refus du catalogue, **à vérifier au plan** pour Claude
  et pour Codex (Échap peut arrêter le tour plutôt que refuser : rien n'est tenu pour acquis), sinon `deny_unsupported` ; la raison arrive ensuite en courrier. Décision : **en
  terminal, la touche ne part que si J6 voit encore `blocked{permission}` venu du même `PermissionRequest` (même session,
  même `stamp_ms` que l'escalade) et que l'utilisateur n'a rien tapé dans ce terminal depuis 1 s (garde de J8 §5.4) ;
  sinon `deny_stale`, rien n'est envoyé** — pourquoi : une touche tapée dans un terminal ne doit répondre qu'à la
  question qu'elle vise.
- **`approve --dispatch --prompt <id> --reason …`.** Décision : **une proposition, jamais une approbation : la carte
  « Le coordinateur propose d'autoriser : <outil, commande> — <raison> » apparaît à l'humain (vue Exécution, fil
  d'activité, notification de J6c) avec « Autoriser une fois » et « Refuser » ; seul son clic répond à l'agent (chat :
  réponse du protocole ; terminal : l'app montre le terminal du travailleur et l'humain répond) ; la carte tire
  `<outil, commande>` de la demande enregistrée par J6 ou J7, jamais des arguments du coordinateur, montre la commande en
  entier et la raison du coordinateur en citation (contrôle Q14)** — pourquoi : la
  permission d'outil est le consentement de l'humain ; un coordinateur ne doit pas pouvoir décrire autre chose que ce
  que l'humain autorise ; Orca la laisse aux coordinateurs derrière un réglage, que Nyris
  ne reprend pas (une approbation globale n'est pas liée au contenu, J8 contrôle Q4). La commande rend `proposed`.
- **Pas de frappe à la place de l'humain.** `term send` et `agent send` d'un appelant non humain vers un travailleur
  `blocked{permission}` sont refusés (`term_send_refused`, J8 §5.2) : sinon ils contourneraient « `approve` n'est qu'une
  proposition ».
- **Avant J10c** (contrôle Q10) : sans carte d'`ApprovalAnswer`, une escalade de permission ou « attend l'humain :
  confiance du dépôt » envoie la notification de J6c, qui ouvre le terminal ou le chat du travailleur ; l'humain y
  répond (cartes de J7 en chat).
- Une porte ou une question que seul l'humain peut trancher n'est jamais remplie par Nyris à sa place : le travailleur
  attend, l'activité le montre.

### 5.8 `nyris workspace ps` (l. 475, 546)

`nyris workspace ps [--since 7d] [--limit n] [--agent-wait]` (alias `worktree ps`) : une ligne par espace (projet, PR
et issue liées, exécution et tâche s'il en porte une), puis une ligne par agent ouvert : agent, état J6, ce qu'on lui a
demandé en dernier et ce qu'il a dit en dernier. Décision : **les deux textes sont lus à la demande dans la
transcription de J6 ou l'historique de J7 (fin du fichier, 256 Kio au plus, 120 caractères), jamais gardés en base** —
pourquoi : J6 n'enregistre de l'invite qu'une empreinte et un titre de 48 caractères (anti-objectif de J6) ; `ps` ne
doit pas y déroger. `--since` (30m, 12h, 7d, 2w) ne garde que les espaces actifs dans ce délai, le plus récent en tête ;
`--agent-wait` ajoute l'attente humaine de chaque agent.

### 5.9 Consentement : récapitulatif (règles de J8 appliquées à J10)

| Action venue d'un agent | Règle |
|---|---|
| `worker-start` en accès complet | humain seulement (§5.7), sortie 3 sinon, `--yes` sans effet |
| adopter un agent en accès complet (`--terminal`, `dispatch --inject`) | humain seulement (§5.7), sortie 3 sinon |
| confiance des scripts de setup (J3c) ou d'un chat (J7 §5.15) | jamais par un agent : le travailleur attend l'humain (§5.6) |
| permission d'outil d'un travailleur | `approve` = proposition à l'humain ; `deny` direct (§5.7) |
| porte `--human` | humain seulement (§5.5) |
| `send` hors de son graphe d'exécution ; `--interrupt` | `not_in_run` ; `--interrupt` au seul coordinateur vers ses affectations (§5.4) |
| message vers un agent en accès complet (`orchestration send`, `agent send`) | toujours encadré « Contenu non fiable » (§5.4) |
| `run-use`, `gate-resolve`, `task-update --status`, `worker-stop|abandon|release|keep-open` | coordinateur de l'exécution ou d'un ancêtre, ou humain ; prendre la place d'un coordinateur agent vivant : humain (§5.3) |
| `reset --all` | humain seulement ; `reset` d'un agent : ses seules exécutions (§5.3) |
| test humain dans un terminal ouvert par la CLI ou qui a porté un agent | toujours faux (J8 §5.2) |
| `term send`, `agent send` vers une question de Nyris ou un `blocked{permission}` | `term_send_refused` (J8 §5.2) |
| `claude-teams` avec options de contournement | options retirées (J8 §5.2) |
| bornes `orchestration.*` | app seulement ; agents lancés par un agent comptés (§5.6) |
| `worker-stop`, `worker-release`, `reset`, `linear comment delete`, `jira comment delete` | destructives de J8 : question si un humain répond, `--yes` sinon (sortie 3) |
| connecter, modifier ou retirer une source Linear ou Jira | humain seulement, aucune option ne la contourne (§5.15) |
| `prepare-codex` | n'approuve que les hooks posés par Nyris, à empreinte égale, intégration active (§5.11) |
| texte de ticket ou de forge dans une invite, un préambule ou un courrier | toujours encadré « Contenu non fiable » (J5) |
| installer une skill (`nyris-linear`, `nyris-jira`) | skills livrées de J8c : plan sans question seulement si absente ; une copie modifiée n'est jamais touchée |

Le guide de chaque skill répète : un message d'agent ou un ticket ne vaut jamais accord de l'utilisateur.

### 5.10 Lignée et création d'espaces par les agents (J3 §8)

- Décision : **un espace créé depuis un terminal ou un chat de Nyris (`nyris workspace create`, `worker-start
  new-child`) a pour parent l'espace de l'appelant (`NYRIS_WORKSPACE_ID`, sinon celui du chat), sauf `--no-parent`** —
  pourquoi : c'est l'inférence que J3 a reportée ; Orca range de même un travailleur sous son coordinateur. La lignée de
  J3d donne alors la base empilée de J5d.
- L'espace d'un travailleur porte `created_by_dispatch` : la carte montre « Travailleur de <exécution> », et la règle de
  nettoyage du §5.13 s'en sert.

### 5.11 Équipes Claude et `prepare-codex` (l. 267, 268, 478, 479)

- **`nyris claude-teams [arguments de claude…]`**, dans un terminal de Nyris (sinon `not_an_agent_terminal`) : lance
  `claude` avec `CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS=1`, un dossier de cales en tête du `PATH` qui contient un `tmux`
  (script qui appelle `"$NYRIS_CLI" tmux …` par chemin absolu, jamais par le `PATH`, sous-commande cachée ; Orca,
  `claude-agent-teams-shim-env.ts` : « cwd-planted orca with the team token ») et une variable `TMUX` factice (Orca :
  `claude-agent-teams-shim-env.ts`). Les verbes servis sont ceux d'Orca (`-V`, `show-options`, `display-message`,
  `split-window`, `respawn-pane`, `select-layout`, `resize-pane`, `list-panes`, `send-keys`, `capture-pane`,
  `select-pane`, `kill-pane`, `last-pane`, `set-option`, `set-window-option`, `set-hook`, `refresh-client`,
  `attach-session`, `detach-client`, `source-file`, `wait-for`, `has-session`, et les alias courts : `splitw`, `send`,
  `lsp`…) ; l'équipe est marquée par une variable d'équipe (Orca : `ORCA_AGENT_TEAMS_TEAM_ID`) ; `split-window` crée un panneau de l'onglet par le relais de
  J8a, chaque coéquipier est un terminal suivi par J6, marqué (J8 §5.2) et compté dans `maxLiveWorkers` (§5.6).
  Lancé par un appelant non humain, `claude-teams` retire `--dangerously-skip-permissions`,
  `--allow-dangerously-skip-permissions` et `--permission-mode bypassPermissions` de ses arguments et le dit sur stderr
  (J8 §5.2).
- Décision : **le pont tmux ne vise que les panneaux de sa propre équipe** (jeton du terminal de tête, table des panneaux
  de l'équipe) — pourquoi : `send-keys` tape dans un terminal ; il ne doit pas atteindre ceux de l'utilisateur.
- Sous Windows : mode « in-process » de Claude, `--teammate-mode in-process` (Orca,
  `claude-agent-teams-tmux-compat.ts`). Entrée
  « Claude (équipes) » dans le menu « Nouvel agent » de J6.
- **`nyris agent hooks prepare-codex [--account <id>]`** : refait, sans l'app, l'approbation de J6 §5.5 pour un
  `CODEX_HOME` (compte de J6d) : `hooks/list` puis `config/batchWrite` des seules entrées posées par Nyris dont
  l'empreinte est égale, et la confiance du checkout principal pour un projet `pre-trust`. Refus si l'utilisateur a
  coupé l'intégration (`integration_disabled`). `worker-start --agent codex` l'appelle avant de lancer. WSL → J14.

### 5.12 Plusieurs modèles, délégation, chat latéral (l. 400, 402, 407)

- **Même invite à plusieurs modèles** (T3Code : ⇧-clic sur les modèles) : dans « Nouvel agent… » et « Nouvel espace »,
  ⇧-clic sélectionne plusieurs modèles ; Nyris crée une exécution sans coordinateur (l'humain), une tâche de même
  consigne par modèle, chacune dans un nouvel espace `<nom>-<modèle>` gardé ouvert. La vue Exécution les montre côte à
  côte, avec le diff de chaque espace (J5b).
- **Délégation entre fournisseurs** (T3Code `delegate_task`) : un agent délègue par `worker-start --agent <autre>
  [--model] --keep-open` (fil enfant interactif) ; le guide l'explique. Dans le composer de J7d, une puce `@<modèle>`
  (`@opus`, `@codex`) ajoute au message le bloc « Délègue à : <agent>, modèle <modèle> » que le guide sait lire. La
  délégation vers une autre machine → J11.
- **Chat latéral** (T3Code « Ask in side chat ») : sur un passage sélectionné d'une réponse de chat, « Demander dans un
  chat latéral » bifurque la session au tour courant (J7b, J7c) dans un split à droite, avec le passage cité dans le
  composer ; pour un agent ACP sans bifurcation, un nouveau chat avec la citation seule.

### 5.13 Nettoyage (J5e, J6)

- Règle « **Travailleurs d'orchestration** » de J5e, désactivée par défaut comme chez Orca : un espace créé par un
  travailleur (`created_by_dispatch`) dont l'affectation est réglée et libérée depuis N jours (1 par défaut).
- **Bloquant** ajouté à la liste de J5e, après « agent vivant » : « travailleur d'orchestration actif » (affectation non
  réglée dans l'espace).

### 5.14 Page Tâches : forges (l. 228, 234, 553, 556)

- **Rail** : entrée « Tâches » (J4 §8, J8 §5.14) ; vue typée `tasks` dans la feuille `view`.
- **Sources** : barre de sources (GitHub et GitLab des projets, espaces Linear, sites Jira), portée « ce projet » ou
  « tous les projets » ; la dernière source est retenue par projet (`tasks.lastSource`, carte projet → source dans `daemon_settings` — Erratum (pré-vol J9/J10) :
  `ProjectSettings` de J3 n'a pas de clé libre). Une source
  peut être masquée (Réglages > Intégrations).
- **Liste** : une ligne par élément : icône de source, clé (`#412`, `!45`, `ABC-123`), titre, état, assigné, étiquettes,
  mise à jour, puce « Dans un espace » s'il est lié à un espace (clic : l'ouvre). Filtres : source, ouvert ou fermé,
  assigné à moi, créé par moi, étiquette, équipe ou projet, « dans un espace » (Orca « Has Workspace »). Recherche
  (texte ; `#123`, `!45`, URL et clé reconnues, règle de J5d). Pagination par curseur : 50 lignes, « Charger plus »,
  1 000 lignes au plus en mémoire.
- **Transport** : `gh` et `glab` comme J5d (`WorkItemSearch` étendu à des filtres et un curseur), file de lecture de
  J5, cache 60 s.
- **Limites de débit** (contrôle Q13). Décision : **portée « tous les projets » : un seul `gh search issues|prs` (et
  `glab api /issues?scope=…`) pour tous les dépôts, jamais un appel par dépôt ; portée « ce projet » : `gh issue list`
  et `gh pr list` du dépôt ; une seule file de lecture de J5, partagée avec le rafraîchissement des forges de J5d ;
  recul sur 403 ou 429 de limite secondaire, `forge_rate_limited` (code de J5d) au-delà ; mutations de Projects v2 une à
  la fois** — pourquoi : 12 distants GitHub et 10 GitLab ; l'API de recherche a un quota par minute bas (valeur **à
  vérifier au plan**), et les vues de Projects v2 coûtent des points GraphQL ; glisser une carte fait une mutation.
- **Détail** (l. 234) : panneau à droite : description Markdown (`TextView`), commentaires, champs modifiables (état,
  assigné, étiquettes ; jalons sur GitHub et GitLab), ajout de commentaire ; « Démarrer un espace », « Ouvrir dans le
  navigateur », « Copier la clé ». Le détail d'une PR renvoie à la page de PR de J5d.
- **Démarrer un espace** depuis un élément : dialogue de J5d (modes Smart, GitHub, GitLab), avec « Lancer un agent »
  (J6 `issueCommand`) ; l'invite cite l'élément sous l'en-tête « Contenu non fiable ».
- **Puces d'éléments liés** (l. 556) : sur la carte d'espace et dans son en-tête, une puce par élément lié (PR de J5d,
  issue de toute source), clic → détail ; « Modifier les détails » lie, change ou délie (coller une URL ou une clé).
  Décision : **`linked_issue` accepte aussi `linear:<espace>/<CLÉ-n>` et `jira:<site>/<CLÉ-n>`** ; le sélecteur `issue:`
  et `reference find` de J8 acceptent `ABC-123` et les URL de Linear et Jira — pourquoi : une seule colonne, une seule
  puce ; le plan J5d accepte déjà ces formes (tâche 1).
- **GitHub Projects v2** (l. 228) par `gh api graphql` : choix d'un projet (organisation ou utilisateur), vues
  **tableau** (colonnes de champs, tri, regroupement) et **planche** (colonnes d'un champ à choix unique, glisser une
  carte change le champ), édition des champs (texte, nombre, date, choix unique, itération), type d'issue. Il faut la
  portée `project` (`gh project --help` : « add the `project` scope by running `gh auth refresh -s project` » ;
  `read:project` ne suffit qu'à lire par `gh api graphql`) : sans elle, `projects_scope_missing` et le bouton
  « Autoriser dans un terminal » ouvre un onglet qui lance `gh auth refresh -s project` (connexion de `gh` lui-même).
  `gh auth refresh` ne touche que le compte actif : avec plusieurs comptes, l'onglet lance d'abord `gh auth switch` vers
  le compte du projet. La vue
  « feuille de route » → J14.
- **Réglages > Intégrations** (l. 557), partie forges : pour GitHub et GitLab, CLI trouvée, état de connexion tel que J5d
  le lit déjà, bouton « Se connecter dans un terminal » ; masquer une source.

### 5.15 Linear et Jira : connexion et transport (l. 554, 555, 557)

- **Connexion.** Réglages > Intégrations, cartes « Linear » et « Jira » :
  - Linear : nom de l'espace de travail, **nom** de la variable d'environnement qui porte la clé d'API personnelle
    (défaut `LINEAR_API_KEY`) ; plusieurs espaces de travail, une variable chacun ;
  - Jira Cloud : URL du site `https://…`, adresse Atlassian (facultative : sans elle, jeton à portée en Bearer par la
    passerelle `api.atlassian.com/ex/jira/<cloudId>`, l'identifiant étant lu sans jeton, règle d'Orca), nom de la
    variable du jeton (défaut `JIRA_API_TOKEN`) ; Jira Server ou Data Center : URL et variable d'un jeton d'accès
    personnel (Bearer). Plusieurs sites.
  - Décision : **Nyris ne garde que des noms de variables, jamais une valeur ; la valeur vit dans le profil du shell et
    `curl` la lit lui-même** — pourquoi : règle de J8 décision 11 ; aucun coffre avant J14. Nom validé
    (`^[A-Z_][A-Z0-9_]{0,63}$`).
  - Décision : **connecter, modifier ou retirer une source est un geste humain seulement (app, ou CLI quand un humain
    répond) ; venu d'un agent, sortie 3 sans contournement** — pourquoi : connecter une source décide vers quel hôte
    partira un jeton et quelles skills les agents recevront ; c'est un consentement de l'humain (J8). Le motif n'est pas
    de cacher le jeton : un agent lit déjà l'environnement de son shell. La confirmation montre « Nyris enverra la
    valeur de $<VARIABLE> à <hôte> » ; pour Jira Cloud sans adresse, l'hôte nommé est `api.atlassian.com`, où part
    vraiment le jeton, pas le site (contrôle Q14).
  - « Tester » appelle `viewer` (Linear) ou `myself` (Jira) et montre le compte ; une variable absente ou vide dans
    l'environnement de connexion de J2 donne « $<VARIABLE> n'est pas posée dans votre shell » (`tracker_env_missing`).
  - **Ce que le jeton devient** (contrôle Q4). Décision : **le démon retire les noms `token_env` des sources connectées
    de l'environnement qu'il donne aux chats, aux agents et aux travailleurs qu'il lance ; il ne peut pas retirer ce
    qu'un shell interactif relit dans son profil, et la spec ne le promet pas ; `RLIMIT_CORE` vaut 0 pour le démon et
    pour l'enfant `curl`, et aucun rapport de plantage ne porte l'environnement ; le test de présence vérifie seulement
    que la valeur n'est pas vide, sans la journaliser ; Nyris ne copie ni n'écrit jamais la valeur, qu'il tient en
    mémoire avec tout l'environnement de connexion de J2** — pourquoi : la valeur vit dans le profil du shell, donc dans
    chaque terminal, et `ps eww` (macOS) ou `/proc/<pid>/environ` (Linux) montrent l'environnement de `curl` à tout
    processus du même utilisateur ; Orca garde ses jetons dans un coffre (`site-credential-store.ts`) ; sans coffre
    avant J14, il faut au moins ne rien promettre de faux.
- **Appel gardé** (une seule fonction du démon, comme l'appel `git` gardé de J8 §5.7) : `curl -q --proto =https
  --tlsv1.2 -sS --max-time 20 --max-filesize 16M --variable %<VARIABLE> --expand-header "Authorization: …{{<VARIABLE>}}"
  [--data-binary @-] -w <code HTTP> <url>` :
  - `-q` en premier : le `.curlrc` de l'utilisateur n'est jamais lu (il pourrait ajouter `-L`, une sortie fichier) ;
  - jeton importé par `curl` depuis son propre environnement (`--variable %NOM` exige la variable posée mais accepte
    une valeur vide : le démon vérifie avant l'appel qu'elle n'est pas vide, sinon `tracker_env_missing`) ; il n'est ni
    dans `argv`, ni dans la base, ni dans un journal ; le démon le transmet tel quel depuis l'environnement de connexion
    de J2 sans le copier ni l'écrire ; Jira Cloud avec
    adresse : `--expand-user "<adresse>:{{<VARIABLE>}}"` ;
  - corps (GraphQL, JSON), quand la requête en a un, sur stdin par `--data-binary @-`, jamais dans `argv` (il porte le
    texte des tickets) ; les lectures de Jira sont des GET sans corps ;
  - HTTPS seulement (`--proto =https`, URL `http://` refusée à la connexion : `tracker_http_refused`) ; **aucune
    redirection suivie** (pas de `-L`) : un 3xx donne `tracker_redirect`, le jeton ne part jamais vers un autre hôte ;
  - environnement réduit : `PATH`, variables de proxy (`https_proxy`, `HTTPS_PROXY`, `no_proxy`, `NO_PROXY`,
    `all_proxy`, `ALL_PROXY` : la forme en minuscules l'emporte et `ALL_PROXY` sert de repli, manuel de curl) et de
    certificats (`SSL_CERT_FILE`, `CURL_CA_BUNDLE`), et la seule variable du jeton, tirées de l'environnement de
    connexion de J2 ; `RLIMIT_CORE` à 0 ;
  - `curl` cherché d'abord à son chemin système (`/usr/bin/curl`, `%SystemRoot%\System32\curl.exe`), puis dans le `PATH`
    ; version lue une fois au démarrage du démon, 8.3 au moins sinon `curl_too_old` (« Mettez curl à jour : 8.3 ou plus
    récent ») ;
  - stderr de `curl` jamais montré tel quel : réduit au code et au message de `curl`, sans l'URL de requête complète.
- **Budgets** (Orca) : 4 requêtes simultanées par fournisseur (Linear, Jira) pour tout le démon, comme le
  `MAX_CONCURRENT` de module d'Orca ; budget de lecture de 20 s (celui de Linear chez Orca, que Nyris applique aussi à
  Jira) ; 429 → attente de `Retry-After`
  (`tracker_rate_limited` au-delà de 60 s), réponse de 16 Mio au plus, cache de lecture de 60 s en mémoire.

### 5.16 Linear et Jira : fonctions (l. 486, 487, 554, 555)

- **Linear** (GraphQL `api.linear.app`) : issues (lecture complète, activité), recherche, listes filtrées (équipe,
  projet, état, assigné, étiquette, priorité), équipes (membres, états, étiquettes), projets (liste, création), vues
  personnalisées, création et mise à jour (`save-issue` : état, assigné, priorité, estimation, échéance, étiquettes,
  parent), commentaires (ajouter, modifier, supprimer), relations (ajouter, retirer), pièce jointe par lien
  (`attach`). Vues liste et **planche** (colonnes par état ; glisser change l'état), même composant que la planche de
  Projects v2. « Copier le nom de branche suggéré » (`branchName` de Linear) ; un espace créé depuis une issue Linear
  prend ce nom de branche (Orca), validé comme au §5.6 (« Tickets dans une consigne »).
- **Synchronisation d'état** (Orca, opt-in par équipe) : à la création d'un espace depuis une issue, l'issue passe à
  l'état « commencé » de son équipe. Inactive par défaut.
- **Jira** (REST v3 Cloud, v2 Server et Data Center) : issues, recherche JQL avec repli texte (Orca : une entrée sans
  opérateur JQL cherche le texte ; une clé `ABC-1` est cherchée d'abord ; un 400 sur une requête JQL montre les résultats
  texte et la raison de Jira sous « Détails »), transitions, commentaires, champs (priorité, assigné, étiquettes, champs
  de création du projet), filtres favoris, projets et types.
- **ADF ↔ Markdown** : fonction pure de `nyris-runtime` (paragraphes, titres, listes, listes de tâches, code, citations,
  tableaux, liens, mentions, marques de texte), règles d'Orca créditées ; un nœud inconnu est rendu en texte brut, jamais
  perdu à la relecture (il n'est pas réécrit si le texte n'a pas changé).
- **Médias** (contrôle Q5). Décision : **téléchargement authentifié seulement si l'origine de l'URL est celle de la
  source (site Jira, passerelle `api.atlassian.com/ex/jira/<cloudId>`, `api.linear.app`, et l'hôte de stockage des
  envois de Linear, **à vérifier au plan**) ; pièce jointe Jira reconstruite depuis son identifiant,
  `…/attachment/content/<id>?redirect=false` ; toute autre image n'est pas chargée (lien seulement)** — pourquoi : une
  description `![x](https://ailleurs/…)` ferait sinon partir `Authorization` vers un hôte choisi par le ticket ; sans
  `redirect=false`, l'API de contenu de Jira redirige et la règle « aucune redirection » rendrait `tracker_redirect`
  pour chaque image ; pas de client HTTP pour le reste, ni de pixel espion (forme d'Orca, `attachments/content-url.ts`).
  Les médias admis sont téléchargés par l'appel gardé (10 Mio par fichier) dans
  `<NYRIS_HOME>/cache/tasks/` (200 Mio, purge à 7 jours), affichées dans le détail ; « Lancer un agent » depuis un élément
  joint leurs chemins à l'invite (J2c1 terminal, J7d chat), comme Orca. Envoi de pièces jointes → J14.
- **Nouvel espace** : mode **Linear** et mode **Jira** à côté de Smart, GitHub, GitLab (J5d) : recherche, URL ou clé
  collée, nom et branche tirés de l'élément, élément lié.
- **Import d'Orca** : J10e relit une fois les éléments liés Linear et Jira gardés par J3a dans `extra_json` et les pose en
  `linked_issue` (quand la source correspondante est connectée), sans écraser un lien existant.

### 5.17 Activité (l. 395)

- **Rail** : entrée « Activité » avec pastille non-lu ; vue typée `activity`.
- **Événements** (`activity_events`, produits par le démon) : tour d'agent fini, agent bloqué, espace créé, travailleur
  qui rend compte, escalade, porte `--human` en attente, proposition d'`approve`, courrier pour l'humain. Regroupés par
  agent (fil), agents au travail épinglés en tête (Orca).
- **Aperçu** : la dernière réponse de l'agent, lue à l'affichage dans l'historique de J7 ou la transcription de J6 (200
  caractères, gardée en mémoire de l'app) ; rien de l'agent n'est écrit en base hors titres (règle du §5.8).
- **Gestes** : clic → l'espace et le panneau (passage de J6c) ; ⌘F filtre ; clic droit : marquer lu ou non lu, effacer ;
  ⌘-clic (Ctrl-clic sous Linux et Windows) sélectionne plusieurs lignes. Une ligne qui attend l'humain ne s'efface pas.
- **Rétention** : 30 jours et 10 000 lignes (réglage `activity.retentionDays`). Synchronisation entre appareils → J11.

### 5.18 Vue Exécution et terminal miroir (l. 536, 545)

- **Vue `run`** (feuille `view`), ouverte depuis le fil d'activité, `run-show --open`, la palette (« Exécutions
  d'orchestration… ») ou un identifiant `task_…`/`d-…` cliqué dans un terminal (liens de J2c1) : objectif ; tâches en
  colonnes par profondeur du graphe, liens de dépendance, état en icône et en texte ; une carte par travailleur (agent,
  modèle, espace, état J6, note de progrès, `worker_done`) ; portes ; courrier de l'exécution en fil ; cartes
  « Décision requise » et « Le coordinateur propose d'autoriser ».
- **Terminal miroir** (`standalone-terminal` d'Orca) : chaque carte de travailleur en terminal montre son terminal en
  direct, par une seconde `TerminalView` attachée au même terminal. Décision : **le miroir n'est jamais client pilote : il
  ne redimensionne pas le PTY (règle de J2 §4 : il montre la grille rognée ou avec marges), et il ne répond à aucune
  requête du terminal (le démon répond, une seule fois)** ; la frappe y est permise et part au terminal, mais le miroir ne prend le focus qu'au clic, jamais par Tab (contrôle Q14 :
  Échap dans la vue Exécution partirait sinon au terminal et interromprait Claude) ; « Agrandir »
  ouvre le vrai onglet — pourquoi : Orca pose `answersQueries: false` pour la même raison ; une carte étroite ne doit
  pas réduire le terminal de l'agent.
- Hors J10 : la vue n'a pas d'interrupteur « expérimental » (Orca l'a) ; elle se montre dès qu'une exécution existe.

### 5.19 Skills et guides (l. 427)

- `nyris-orchestration` (renvoi vers `nyris skills get nyris-orchestration`, forme de J8 §5.8), livrée avec `nyris-cli`
  par J10a ; références `--reference coordinator|messaging|workers|recovery|teardown|delegation`. Le guide traduit celui
  d'Orca : terminer son tour après avoir lancé des travailleurs, ne jamais scruter, `worker-read` plutôt que le
  terminal, ne jamais créer soi-même un checkout, codes et sorties de J8, consentement du §5.9.
- `nyris-linear`, `nyris-jira` (J10e) : posées quand une source de ce type est connectée, retirées quand la dernière est
  retirée (plan de J8c, sans question : skills livrées) — pourquoi : une skill coûte son nom dans le contexte de chaque
  agent ; sans source, elle ne sert à rien.
- Le test de J8a (chaque commande citée par un guide existe dans l'arbre clap) couvre les trois guides.

### 5.20 CLI

| Commande | Verbes | Plan |
|---|---|---|
| `orchestration` | `run-create`, `run-use`, `run-current`, `run-list`, `run-show [--open]`, `task-create`, `task-list`, `task-update`, `send`, `check`, `reply`, `inbox`, `ask`, `gate-create`, `gate-resolve`, `gate-list`, `request-show`, `reset` | J10a |
| `orchestration` | `worker-start`, `worker-show`, `worker-read`, `worker-list`, `worker-stop`, `worker-abandon`, `worker-release`, `worker-keep-open` (`worker-retain` caché), `approve`, `deny`, `dispatch`, `dispatch-show`, `brief` | J10b |
| `workspace` (`worktree`) | `ps` ; `create` infère le parent (§5.10) | J10a |
| `claude-teams`, `tmux` (caché) | — | J10b |
| `agent hooks` | `prepare-codex` | J10b |
| `linear` | `connect` (humain), `issue`, `search`, `list`, `list-issues`, `save-issue`, `create`, `team list|members|states|labels`, `project list|create`, `view list`, `status|assignee|priority|estimate|due-date set|clear`, `label add|remove`, `comment add|edit|delete`, `relation add|remove`, `attach` | J10e |
| `jira` | `connect` (humain), `issue`, `list`, `search` (JQL), `create`, `project list|types|fields`, `comment add|edit|delete`, `status set`, `assignee set|clear`, `priority set`, `label add|remove`, `filter list` | J10e |

Option `--current` des commandes `linear` et `jira` : l'élément lié à l'espace de l'appelant (Orca). `--on` et
`--environment` sont refusés avec « Serveurs appairés : J11 » (`placement_unsupported`).

### 5.21 Données (migration de J10, posée par J10a)

Décision : **une seule migration pour tout J10**, numéro suivant celle de J9 — pourquoi : plans parallèles (J5
décision 22, J8 décision 19, J9 décision 24).

| Table | Colonnes |
|---|---|
| `orch_runs` | `id`, `objective`, `coordinator_kind`, `coordinator_id`, `workspace_id?`, `created_at`, `closed_at?` |
| `orch_tasks` | `id`, `run_id`, `title`, `spec`, `deps` (JSON), `parent_id?`, `status`, `result?`, `note?`, `note_at?`, `created_by`, `created_at`, `updated_at` |
| `orch_dispatches` | `id`, `task_id`, `run_id`, `retry_of?`, `chain_failures`, `target_kind` (`terminal`, `chat`), `target_id`, `workspace_id`, `agent`, `model?`, `effort?`, `permission`, `depth`, `keep_open`, `state`, `stop_reason?`, `outcome?`, `report?`, `report_path?`, `files_modified?`, `auto_release_at?`, `released_at?`, `started_at`, `settled_at?` |
| `orch_messages` | `id`, `run_id?`, `from_kind`, `from_id`, `to_address`, `type`, `subject`, `body`, `thread_id?`, `task_id?`, `dispatch_id?`, `created_at`, `handled_at?` |
| `orch_gates` | `id`, `task_id`, `run_id`, `question`, `options` (JSON), `human_only`, `status`, `resolution?`, `resolved_by?`, `created_at`, `resolved_at?` |
| `orch_approvals` | `id`, `dispatch_id`, `prompt_ref`, `summary`, `reason`, `state` (`proposed`, `allowed`, `denied`, `expired`), `created_at`, `answered_at?` |
| `orch_requests` | `request_id`, `caller`, `command`, `result` (JSON), `created_at` (purge à 24 h) |
| `activity_events` | `id`, `kind`, `workspace_id?`, `terminal_id?`, `chat_id?`, `run_id?`, `title`, `created_at`, `read_at?`, `cleared_at?` |
| `tracker_sources` | `id`, `kind` (`linear`, `jira_cloud`, `jira_dc`), `label`, `base_url?`, `email?`, `token_env`, `cloud_id?`, `hidden`, `status_sync` (JSON), `created_at` |
| `chats` | `+ agent_token_hash BLOB` (§5.2) |
| `workspaces` | `+ created_by_dispatch TEXT` (§5.10) |

Réglages du démon (`orchestration.*`, écrits par l'app seule, §5.6 ; `activity.retentionDays`) dans `daemon_settings`
(J5a) ; `tasks.lastSource` aussi dans
`daemon_settings` (Erratum (pré-vol J9/J10) : les réglages de projet de J3 n'ont pas de clé libre). Aucun secret : les sources ne gardent que des noms de variables. Le texte des messages entre
agents est en base (comme les notes de revue de J5b) ; le cache des tickets reste en mémoire, les médias dans
`<NYRIS_HOME>/cache/tasks/`.

### 5.22 Protocole

Noms indicatifs ; numéros à la suite de J9, arrêtés par plan.

| Plan | Requêtes | Réponses | Événements, champs |
|---|---|---|---|
| J10a (`orchestration.v1`) | `OrchRunCreate`, `OrchRunUse`, `OrchRunList`, `OrchRunGet`, `OrchTaskCreate`, `OrchTaskList`, `OrchTaskUpdate`, `OrchSend`, `OrchCheck`, `OrchReply`, `OrchInbox`, `OrchAsk`, `OrchGateCreate`, `OrchGateResolve`, `OrchGateList`, `OrchRequestGet`, `OrchReset`, `WorkspacePs` | `OrchReceipt { …, next }`, `OrchRuns`, `OrchTasks`, `OrchMessages`, `OrchGates`, `WorkspacePsResult` | `OrchChanged` ; `Caller { terminal_id, chat_id, token, human }` sur les requêtes (`human` déclaré par la CLI, tenu pour faux d'un chat ou d'un terminal marqué, §5.2) ; `ChatCreate` pose `NYRIS_CHAT_ID` et le jeton ; `AgentSend.sender` |
| J10b (`orchestration.workers.v1`) | `WorkerStart` (opération longue), `WorkerGet`, `WorkerRead`, `WorkerList`, `WorkerStop`, `WorkerAbandon`, `WorkerRelease`, `WorkerKeepOpen`, `WorkerDeny`, `WorkerApprove`, `OrchDispatch`, `OrchBrief`, `CodexPrepare`, `TeamTmux` | `Worker`, `Workers`, `WorkerOutput` | `CleanupBlocker` gagne `orchestration_worker` (Erratum (pré-vol J9/J10) : J5e n'a pas de message `CleanupBlocker`, les bloquants sont les chaînes `blockers` ; id `orchestration-worker`, règle `CleanupPolicy.orchestration_worker_days`) ; `Workspace.created_by_dispatch` |
| J10c (`activity.v1`) | `ActivityList`, `ActivityMark`, `ApprovalAnswer` (app seule, humain) | `Activity` | `ActivityChanged` |
| J10d (`tasks.v1`) | `TaskItemsList { sources, filters, cursor }`, `TaskItemGet`, `TaskItemUpdate`, `ProjectsV2List`, `ProjectsV2Get`, `ProjectsV2FieldSet` | `TaskItems`, `TaskItem`, `ProjectsV2` | `WorkspaceUpdate.linked_issue` élargi |
| J10e (`trackers.v1`) | `TrackerSourceList`, `TrackerSourceSet` (humain), `TrackerSourceTest`, `TrackerSourceRemove` (humain), `LinearCall { source, op, args }`, `JiraCall { source, op, args }`, `TrackerMediaGet` | `TrackerSources`, `TrackerResult`, `TrackerMedia` | `TrackersChanged` |

- Écritures par la `WriteGate` de J3.
- **Codes d'erreur stables** : `run_not_found`, `task_not_found`, `task_cycle`, `task_not_ready`, `dispatch_not_found`,
  `dispatch_settled`, `not_dispatch_owner`, `not_in_run`, `not_run_coordinator`, `caller_unknown`, `group_needs_run`, `mail_too_large`, `gate_human_only`,
  `worker_limit`, `worker_depth`, `agent_readiness_timeout`, `circuit_broken`, `stop_unknown`, `release_unknown`,
  `deny_unsupported`, `deny_stale`, `placement_unsupported`, `integration_disabled`, `projects_scope_missing`, `tracker_not_connected`,
  `tracker_env_missing`, `tracker_auth_failed`, `tracker_scope_missing`, `tracker_rate_limited`, `tracker_redirect`,
  `tracker_http_refused`, `tracker_failed`, `curl_missing`, `curl_too_old`, `jql_invalid`. Les codes de J6
  (`bad_agent_token`, `not_an_agent_terminal`) et de J8 (`confirmation_required`, sortie 3 ; `term_send_refused`) sont réutilisés.

### 5.23 Clavier, commandes, menus

Décision : **aucun raccourci global par défaut** — pourquoi : règle de J8 décision 18 pour les pages du rail ; le rail
et la palette suffisent. Dans les pages : ⌘F (Ctrl+F) filtre le fil d'activité ou la liste des Tâches (contextes
`Activity`, `Tasks`, hors `Terminal`) ; Entrée ouvre la ligne ; Échap ferme le détail. Chacun passe le contrôle de
conflits de J1 et les règles AZERTY de J8 décision 23. Commandes de palette : « Activité », « Tâches », « Exécutions
d'orchestration… », « Même invite à plusieurs modèles… », « Demander dans un chat latéral », « Connecter Linear… »,
« Connecter Jira… », « GitHub Projects… ». Menu « Nouvel agent » : « Claude (équipes) ».

### 5.24 Apparence

Atelier : graphite `#0e0f11`, un seul accent ambre `#e0a458`, dense. L'ambre ne sert qu'au focus, à la pastille
« a besoin de vous » et aux cartes « Décision requise » ; les états des tâches et des travailleurs passent par une icône
et un mot, jamais la seule couleur. Graphe des tâches : colonnes de 240 px, liens en traits fins. Miroir : police du
terminal à 85 %, bordure de carte, « Agrandir » au survol. Puces d'éléments liés : icône de source + clé. Thèmes clair et
sombre recalculés par `NyrisTokens` (J1).

### 5.25 Budgets

| Mesure | Budget |
|---|---|
| Commande `orchestration` de lecture (`check`, `task-list`, `worker-show`) | ≤ 50 ms p50 sur un démon chaud |
| `worker-start` hors lancement de l'agent (espace existant) | ≤ 300 ms ; attente de l'agent ≤ 60 s |
| Réveil d'un agent au repos après l'arrivée d'un message | ≤ 500 ms |
| `workspace ps`, 100 espaces, 200 agents | ≤ 300 ms (transcriptions lues en fin de fichier) |
| Fil d'activité, 10 000 lignes, ouverture | ≤ 100 ms |
| Page Tâches, page en cache ; page fraîche | ≤ 50 ms ; ≤ 1,5 s (réseau, `gh` ou `curl`) |
| Miroir de terminal | même cadence que la vue principale, aucun redimensionnement |

### 5.26 Accessibilité

- Fil d'activité et listes : `aria_active_descendant`, ligne lue « Codex, api-fix, a fini, il y a 2 min, non lu ».
- Vue Exécution : tâches en liste au clavier (le graphe est un dessin, la liste en donne l'ordre et les dépendances en
  mots) ; cartes « Décision requise » dans une région vivante, une fois, bouton par défaut « Refuser » pour une
  proposition d'`approve`.
- Miroir : nommé « Terminal de <agent>, miroir » ; le focus n'y entre qu'au clic, jamais par Tab (§5.18) ; « Agrandir »
  est atteint par Tab et ouvre le vrai onglet.
- Page Tâches : filtres et détail au clavier ; état d'un élément en mot.

## 6. Tests

- **Fonctions pures** (`nyris-runtime`, démon) :
  - graphe : prêtes, cycle refusé, porte qui bloque, dépendance échouée ;
  - adresses : `run:`, `dispatch:`, `terminal:`, `chat:`, groupes, groupe sans exécution, coordinateur exclu des
    groupes ;
  - expéditeur : jeton juste, faux, absent ; terminal avec ou sans agent ; humain selon le test de J8 ; texte des
    en-têtes ;
  - préambule et texte de réveil (goldens) ; « Contenu non fiable » autour d'un ticket inséré par `--item`, absent d'une
    consigne libre ; nom de branche tiré d'un ticket (`-x`, `a..b` refusés) ;
  - disjoncteur : trois échecs (démarrage ou sortie sans compte rendu) sur la chaîne de la tâche, `failed` rapporté non
    compté ; libération armée et annulée ; plafond de 20 réveils par heure et par paire ;
  - `ps` : `--since`, lecture de fin de transcription bornée ;
  - appel `curl` gardé : `-q` en premier, `--proto =https`, aucune valeur de jeton dans `argv` ni dans l'environnement
    hors sa variable, corps sur stdin, aucun `-L`, nom de variable invalide refusé ; proxy en minuscules transmis ;
    `RLIMIT_CORE` à 0 ;
  - médias : URL hors de l'origine de la source non chargée ; pièce jointe Jira en `?redirect=false` ;
  - ADF ↔ Markdown : aller-retour sur les nœuds connus, nœud inconnu gardé ;
  - recherche Jira : clé, texte, JQL, repli texte sur 400 ;
  - `linked_issue` et sélecteurs : `github:`, `gitlab:`, `linear:`, `jira:`, URL ;
  - pont tmux : analyse des verbes, panneau hors de l'équipe refusé.
- **Intégration démon** (faux agents en script, `HOME`, `NYRIS_HOME` temporaires, faux `gh`, faux `curl` qui enregistre
  `argv`, son environnement et stdin) :
  - `orch_worker_done_settles` : préambule livré, `worker_done` du travailleur règle la tâche ; `worker_done` d'un autre
    jeton → `not_dispatch_owner` ;
  - `orch_exit_escalates` : agent qui quitte sans compte rendu → `exited`, tâche `ready`, courrier au coordinateur ;
  - `orch_wake_when_idle` : message à un agent `working`, réveil seulement au repos, en-tête d'expéditeur présent ;
    statut d'un travailleur à son coordinateur sans réveil ;
  - `orch_chat_worker` : faux pair JSON-lines de J7a, `NYRIS_CHAT_ID` et jeton dans l'environnement, réveil par
    `ChatSend` ;
  - `orch_restart_recovery` : démon redémarré, affectation reprise ; reprise impossible → `lost`, tâche `dispatched`,
    escalade, rien relancé ; `worker-start` coupé par le redémarrage → `outcome_unknown` avec ses ressources ; chat
    travailleur arrêté par le démon → session reprise, affectation gardée, disjoncteur inchangé ; travailleur muet 30 min
    → ligne d'activité et escalade, aucun arrêt ;
  - `orch_consent` : `worker-start --full-access --yes` d'un agent → 3 ; `approve` → `proposed`, aucune réponse envoyée à
    l'agent sans `ApprovalAnswer` ; porte `--human` résolue par un agent → 3 ; `worker-stop` sans `--yes` → 3 ;
    `worker-start --terminal` d'un agent en `bypassPermissions` par un agent → 3 ; `deny` après que la question a
    changé → `deny_stale`, aucune touche envoyée ; travailleur devant un setup non approuvé → attend, rien d'approuvé ;
  - `orch_retry_request` : même identifiant de requête → même reçu, un seul travailleur ;
  - `orch_scope` : `send` d'un travailleur hors de son exécution → `not_in_run` ; `--interrupt` d'un travailleur →
    refusé ; message d'agent vers un agent en `bypassPermissions` encadré, par `orchestration send` comme par
    `agent send` ;
  - `orch_authority` : `run-use` de sa propre exécution par un travailleur → `not_run_coordinator` ; prise d'un
    coordinateur agent vivant sans humain → 3 ; `gate-resolve` par l'affectation bloquée → `not_run_coordinator` ;
    `reset --all` d'un agent → 3 ;
  - `orch_wake_pointer` : envoi de J5b en attente puis courrier → le pointeur attend ; expiration à 30 min → réarmé ;
    démon redémarré avec du non-lu → réarmé ; frappe de l'utilisateur dans les 3 s → différé ; chat réveillé en `queue` ;
  - `orch_marked_terminal` : terminal de travailleur ou de coéquipier → marqué, test humain faux ; `term send` vers un
    travailleur `blocked{permission}` → `term_send_refused` ; porte `--human` résolue depuis un terminal ouvert par
    `term new` → 3 ;
  - `orch_settings_app_only` : `orchestration.maxLiveWorkers` écrit hors de l'app → refusé ; `agent launch` d'un agent
    compté dans `maxLiveWorkers` ;
  - `tracker_env_stripped` : `token_env` d'une source connectée absent de l'environnement d'un chat et d'un travailleur ;
  - `orch_limits` : profondeur 5 refusée, 9e travailleur d'une exécution refusé ;
  - `tracker_connect_human_only` : `linear connect` depuis un terminal d'agent → 3 ; aucune ligne `tracker_sources` ;
  - `tracker_curl_guarded` : jeton absent de `argv` et des journaux ; 3xx → `tracker_redirect` ; URL `http://` refusée ;
    variable absente → `tracker_env_missing` ;
  - `projects_v2_scope` : faux `gh` qui rend l'erreur de portée → `projects_scope_missing` ;
  - `forge_search_budget` : portée « tous les projets » sur 22 distants → un seul `gh search` et un seul `glab api` ;
    429 secondaire → recul, puis `forge_rate_limited` ; deux glissers de carte → deux mutations successives ;
  - `orca_linked_import` : `extra_json` d'un espace importé → `linked_issue` Linear, lien existant gardé ;
  - `cleanup_worker_blocker` : affectation non réglée → bloquant ; règle désactivée par défaut ;
  - `claude_teams_tmux` : faux `claude` qui appelle `tmux split-window` et `send-keys` → panneaux de l'onglet ; panneau
    étranger refusé.
- **CLI** (`assert_cmd`) : chaque verbe du §5.20 en texte et en JSON ; `check --wait --timeout 1` → 124 ; destructives
  sans `--yes` hors terminal → 3 ; `--on` → `placement_unsupported` ; `linear --current`.
- **App** (fenêtres headless de gpui-kit) : rail Activité et Tâches au clavier ; fil filtré, multi-sélection ; vue
  Exécution avec graphe, carte « propose d'autoriser » qui ne répond qu'au clic et montre la commande de la demande enregistrée ; Tab ne
  donne jamais le focus au miroir ; miroir qui ne change pas la taille du
  terminal ; page Tâches : sources, filtres, « Charger plus », détail, démarrer un espace ; planche Projects v2 et
  Linear ; Réglages > Intégrations ; chat latéral ; ⇧-clic sur plusieurs modèles.

### Vérification manuelle : non vérifiée, à faire par le propriétaire

Mac AZERTY, `NYRIS_HOME` et `HOME` de test, comptes de test, Nyris lancé depuis `target/Nyris.app` (J6c).
- Demander à un Claude « découpe ce travail et fais faire chaque partie par un Codex dans son worktree » : il lit
  `nyris-orchestration`, lance trois travailleurs, termine son tour ; chaque `worker_done` le réveille ; la vue
  Exécution montre les trois miroirs. Compter les clics demandés par les travailleurs Codex en `workspace-write`
  (contrôle Q9).
- Un travailleur demande une permission : la carte arrive, `approve` du coordinateur reste une proposition, le clic
  « Autoriser une fois » débloque.
- Quitter l'app au milieu d'une exécution, la rouvrir : tout est là ; redémarrer le démon : les affectations reprennent.
- `nyris workspace ps` dans un terminal avec dix agents ouverts.
- `nyris claude-teams` : les coéquipiers s'ouvrent en splits.
- Page Tâches avec un projet GitHub et un GitLab ; démarrer un espace depuis une issue ; Projects v2 après
  `gh auth refresh`.
- Connecter un espace Linear de test et un site Jira de test par variable d'environnement ; `ps eww` pendant une
  requête : le jeton n'est que dans l'environnement de `curl` (et des shells qui lisent le profil), jamais dans `argv`.
- VoiceOver sur le fil, la vue Exécution et la page Tâches.

## 7. Découpage en plans (décision)

Ordre : **J10a → (J10b ∥ J10d) → (J10c ∥ J10e)**, 49 tâches. Les numéros de protocole et de migration suivent J9.
Chaque plan se livre seul, coche ses lignes de `docs/features.md`, crédite Orca et se relit tâche par tâche puis en
entier. Au plus deux agents lourds sur la machine ; deux plans parallèles ont chacun un seul agent lourd. **À la fusion
de deux plans parallèles** : les deux ajoutent des blocs à `orchestration.proto` ou `tasks.proto` (numéros disjoints,
arrêtés à chaque contrat), des sous-commandes à `crates/nyris-cli/src/main.rs`, des entrées au rail et à `commands.rs` ;
le second fusionné garde les lignes des deux (règle de J6).

- **J10a — Socle : exécutions, tâches, courrier, expéditeurs** (11 tâches) :
  1. contrat `orchestration.proto` (blocs J10a), capacité `orchestration.v1`, codes d'erreur, `Caller` — seule ;
  2. migration de J10 (toutes les tables) ;
  3. expéditeurs : jeton des chats (`NYRIS_CHAT_ID`), résolution de l'appelant, en-tête sur `AgentSend`, `ChatSend` et
     `nyris agent send` ;
  4. exécutions et tâches : graphe, prêtes, cycles, notes, clôture à 30 jours ;
  5. courrier : `send`, `check`, `reply`, `inbox`, `ask`, groupes, portée (`not_in_run`), encadré vers l'accès complet,
     reçus d'idempotence ;
  6. réveil : pointeur de terminal par `AgentSend { when_idle }` (réarmement, garde de frappe, plafond), chat par
     `ChatSend` en `queue`, humain par la notification de J6c, `--interrupt` ;
  7. portes, `--human`, autorité du coordinateur (`run-use`, `gate-resolve`, `task-update --status`, `reset`) ;
  8. CLI `nyris orchestration` (verbes J10a), `request-show`, `reset`, attentes sur événements (124) ;
  9. `nyris workspace ps`, parent inféré de `workspace create` ;
  10. skill livrée `nyris-orchestration`, guide et références, test des commandes citées ;
  11. bout en bout, notices, `features.md`.

  **Voies** : 1–2 d'abord ; puis démon (3–7) ∥ CLI (8–10) ; 11. **Livré** : un agent crée une exécution, des tâches, écrit
  à un autre agent qui est réveillé avec l'expéditeur.
- **J10b — Travailleurs supervisés** (11 tâches) :
  1. contrat (blocs J10b), capacité `orchestration.workers.v1` ;
  2. `worker-start` : placement (`current`, sélecteur, `new-child`, `new-top-level`), lignée, `created_by_dispatch` ;
  3. lancement : agent, modèle, effort, permission, surface, `--item`, préambule (consigne Codex en bac à sable),
     attente de l'agent, terminaux marqués, `--terminal`, `dispatch`, `brief`, `dispatch-show` ;
  4. règlement : `worker_done`, sortie sans compte rendu, `lost`, `--retry-of`, disjoncteur, reprise au redémarrage,
     courses du contrôle Q12 (`outcome_unknown`, chat arrêté par le démon, travailleur muet) ;
  5. observation : `worker-show`, `worker-read`, `worker-list` ;
  6. fin de vie : `stop`, `abandon`, `release`, `keep-open`, libération à 2 min, aides, bornes (écrites par l'app
     seule, agents lancés par un agent comptés) ;
  7. permissions : escalade, `deny`, `approve` en proposition (côté démon), notification de J6c qui ouvre le terminal
     ou le chat du travailleur ;
  8. `prepare-codex` et son appel par `worker-start` ;
  9. nettoyage : règle et bloquant ;
  10. `nyris claude-teams` (options de contournement retirées venant d'un agent), pont `tmux`, entrée « Claude
      (équipes) » du menu de l'app ;
  11. bout en bout, `features.md`.

  **Voies** : démon (1–9) puis CLI ; 10 à part : démon, CLI et menu de l'app, seule tâche de J10b qui touche l'app ;
  un seul agent lourd, J10d à côté.
- **J10d — Page Tâches : forges** (9 tâches) :
  1. contrat `tasks.proto` (blocs J10d), capacité `tasks.v1`, `linked_issue` élargi, sélecteurs de J8 ;
  2. démon : `TaskItemsList` sur `gh` et `glab` (filtres, curseur, cache, recherche groupée, recul, file partagée) ;
  3. app : rail « Tâches », page, barre de sources, liste, filtres, « Charger plus », dernière source par projet ;
  4. détail GitHub et GitLab (l. 234), commentaires, champs ;
  5. démarrer un espace depuis un élément, invite non fiable ;
  6. puces d'éléments liés sur les cartes et l'en-tête ;
  7. Projects v2 : tableau, planche (composant partagé), champs, types d'issue, portée manquante ;
  8. Réglages > Intégrations (forges, masquer une source) ;
  9. bout en bout, `features.md`.

  **Voies** : 1–2 puis app ; un seul agent lourd, J10b à côté.
- **J10c — Activité, vue Exécution, miroir** (8 tâches) — **après J10b** :
  1. capacité `activity.v1`, événements du démon, rétention, `ActivityList`, `ActivityMark` ;
  2. app : rail « Activité », fil, filtre, multi-sélection, passage au panneau, aperçus lus à l'affichage ;
  3. vue `run` : graphe, cartes de travailleurs, portes, courrier, liens `task_…` dans les terminaux ;
  4. terminal miroir (jamais pilote, aucune réponse aux requêtes) ;
  5. cartes humaines : `ApprovalAnswer`, portes `--human`, travailleur en accès complet, connexion d'une source (§5.2),
     lignes d'activité des réveils humains, notifications de J6c ;
  6. même invite à plusieurs modèles ;
  7. chat latéral, puce `@<modèle>` du composer ;
  8. accessibilité, bout en bout, `features.md`.

  **Voies** : 1 puis app ; un seul agent lourd, J10e à côté.
- **J10e — Linear et Jira** (10 tâches) — **après J10d** :
  1. contrat (blocs J10e), capacité `trackers.v1` ;
  2. appel `curl` gardé, version, environnement réduit (proxy complet, `RLIMIT_CORE`), `token_env` retiré des enfants,
     budgets, médias de même origine en cache ;
  3. sources : connexion humaine, test, cartes des Réglages > Intégrations, skills `nyris-linear` et `nyris-jira`
     posées et retirées ;
  4. Linear : issues, équipes, projets, vues, création et mise à jour, commentaires, relations, pièces jointes par
     lien, plusieurs espaces de travail ;
  5. Linear dans la page Tâches : liste, planche, synchronisation d'état, nom de branche, mode Linear du nouvel espace ;
  6. Jira : Cloud (passerelle) et Data Center, JQL et repli texte, transitions, commentaires, champs, filtres favoris ;
  7. ADF ↔ Markdown ;
  8. Jira dans la page Tâches, mode Jira du nouvel espace, médias dans le détail et dans l'invite ;
  9. CLI `nyris linear …`, `nyris jira …`, guides, import des liens d'Orca ;
  10. bout en bout, `features.md`.

  **Voies** : 1–3 puis Linear (4–5) ∥ Jira (6–8) dans le même agent ; 9 ; 10.

J10 n'est fini qu'après les cinq plans.

## 8. Backlog : ce que J10 déplace

Numéros de `docs/features.md` sur `j3-projets`.

**Reporté de J2** :
- l. 536 terminal autonome (miroir des cartes) → J10c, dans les cartes de travailleur (§5.18).

**Orca : orchestration, agent à agent** :
- l. 540 exécutions, tâches, travailleurs dans leurs espaces → J10a, J10b.
- l. 541 travailleurs supervisés (démarrer, montrer, lire, arrêter, abandonner, libérer, garder ouvert, `retry-of`,
  modèle et effort) → J10b ; démarrer **sur un serveur appairé** → **J11**.
- l. 542 courrier `send`, `ask`, `reply`, `check`, `inbox`, réveil → J10a.
- l. 543 portes → J10a ; `approve` (proposition à l'humain) et `deny` → J10b, J10c (§5.7).
- l. 544 travailleurs fédérés → **J11** (appairage, relais).
- l. 545 panneau d'orchestration → J10c (vue Exécution).
- l. 546 `worktree ps` → J10a (`nyris workspace ps`).
- l. 547 `agent send|read|wait` → **déjà J8b** ; J10 ne le refait pas, J10a ajoute l'en-tête d'expéditeur.
- l. 548 expéditeurs → J10a.
- l. 549 `agent-context` → **déjà J8a** ; J10 ne le refait pas.

**Orca : tickets et page Tâches** :
- l. 553 page Tâches → J10d (GitHub, GitLab), J10e (Linear, Jira).
- l. 554 Linear → J10e (clés d'API par variable d'environnement, plusieurs espaces de travail) ; connexion OAuth et son
  rafraîchissement (J5 §8 les nommait) → **J14** : il faut garder un jeton de rafraîchissement, donc le stockage sûr.
- l. 555 Jira → J10e (Cloud, Server et Data Center par jeton d'accès personnel, médias affichés) ; authentification
  par nom et mot de passe des vieux Server sans jeton → **J14** (stockage sûr) ; envoi de pièces jointes → **J14**.
- l. 556 éléments liés en puces → J10d (forges), J10e (Linear, Jira).
- l. 557 Réglages Intégrations → J10d (forges), J10e (suivis de tickets).

**Reports entrants** (hors des lignes de J10) :
- **l. 132** (un projet sur plusieurs dépôts), **l. 133** (dossiers de tâches), **l. 220** (revues multi-dépôts des
  dossiers de tâches), **l. 240** (projets multi-dépôts de T3Code), clé `worktree.include` → **J14**. Raison, redonnée
  après J3 et J5 : aucun projet multi-dépôt chez le propriétaire ; le besoin courant (plusieurs dépôts en parallèle) est
  couvert en J10 par des travailleurs `new-top-level --project` dans plusieurs projets, sans espace commun. Ces lignes
  passent avec les finitions, où un vrai dossier de tâches (démontage par inode, bases par membre, J3 §8) se conçoit seul.
- **l. 228** Projects v2 → J10d (tableau, planche, champs, types d'issue) ; vue « feuille de route » → **J14** (un
  dessin de calendrier, peu utilisé).
- **l. 234** dialogues d'élément GitHub et GitLab → J10d.
- **l. 267** (part « équipes ») et **l. 268** équipes d'agents Claude en splits → J10b.
- **l. 395** fil d'activité → J10c ; synchronisation entre appareils → **J11** ; éléments de bots → **J13**.
- **l. 400** même invite à plusieurs modèles → J10c.
- **l. 402** délégation entre fournisseurs → J10b (`worker-start --keep-open` par un agent), J10c (puce `@<modèle>`) ;
  vers une autre machine → **J11**.
- **l. 407** chat latéral → J10c (citer reste à J7d).
- **l. 427** skills `orchestration` → J10a (`nyris-orchestration`) ; `linear`, `jira` → J10e (`nyris-linear`,
  `nyris-jira`).
- **l. 475** `ps` → J10a. **l. 478** `prepare-codex` → J10b ; sous WSL → **J14** (WSL, J6 §8). **l. 479**
  `claude-teams` → J10b.
- **l. 484** `orchestration …` → J10a, J10b (`approve` en proposition ; `request-show`, `worker-retain` caché).
- **l. 486** `linear …`, **l. 487** `jira …` → J10e.
- **J3 §8** : inférence de la lignée → J10a (`workspace create`), J10b (`new-child`) ; mode Linear du nouvel espace et
  élément lié Linear et Jira → J10e ; éléments liés d'Orca dans `extra_json` → J10e.
- **J4 §8** : rail « Tâches » → J10d ; J10c ajoute « Activité ».
- **J5e, J6 §8** : règle de nettoyage « travailleurs d'orchestration » → J10b ; « exécutions d'automatisation » →
  **J13**.
- **J8 §8** : `orchestration`, `linear`, `jira`, `worktree ps`, `claude-teams`, `prepare-codex` → ci-dessus.

**Non repris d'Orca** (aucune ligne de `docs/features.md`) : le réglage « Laisser les coordinateurs approuver les
permissions des travailleurs » (§5.7) ; `--from` (§5.2) ; l'interrupteur « expérimental » de l'orchestration ; les
anciennes commandes `run`, `run-stop`, `coordinator-start|stop` qu'Orca garde sans effet.

### Écarts relevés dans les specs précédentes

- **J5d** validait `linked_issue` par `^(github|gitlab):[1-9][0-9]{0,9}$` : corrigé dans la spec J5 (§5.4, tableau des données) et le plan J5d
  (tâche 1), qui acceptent déjà `linear:<espace>/<CLÉ-n>` et `jira:<site>/<CLÉ-n>` ; J10d les pose.
- **J8 §5.3 et §5.5** : le sélecteur `issue:` et `reference find` ne prenaient que des numéros ; corrigé dans la spec J8
  (clés `ABC-123` et URL de Linear et Jira).
- **J7 §5.2** retire toutes les `NYRIS_*` des enfants d'un chat ; J10a y ajoute `NYRIS_CHAT_ID` et
  `NYRIS_AGENT_TOKEN` (après `NYRIS_CLI` de J8) : amendement porté dans la spec J7 (§5.2, §6) et le plan J7a (test
  `chat_children_env`), marqué « Amendement (spec J10) ».
- **J8 §5.5** laissait un agent lancer `agent launch --full-access --yes` : corrigé dans la spec J8 (§5.2 « Accès
  complet », décision 5 bis) ; l'accès complet exige qu'un humain réponde, `--yes` n'y suffit jamais. Contrôles Q1 et
  Q3, portés aussi dans la spec J8 (§5.2, §5.5, décision 5 bis) : terminaux marqués (ouverts par la CLI ou qui ont
  porté un agent) où le test humain échoue toujours ; `term send` et `agent send` refusés vers une question de Nyris ou
  une permission (`term_send_refused`) ; `claude-teams` d'un agent sans options de contournement ; `agent send` d'un
  agent vers un agent en accès complet toujours encadré.
- **« Pas de client HTTP »** (J5 §3, J6 §3, J8 §3) : J10e appelle la commande `curl` du système pour Linear et Jira,
  exception nommée et gardée (§5.15) ; aucun crate n'entre.
- **J8 §5.8** nomme `orchestration`, `linear`, `jira` les skills à venir : elles s'appellent `nyris-orchestration`,
  `nyris-linear`, `nyris-jira`, comme `nyris-cli`.
- **J6e `AgentSend`** gagne `sender` (§5.2) ; **J8b `agent send`** passe par lui et montre l'en-tête : J10a touche ce code.

## 9. Décisions prises par Claude (à relire)

Chaque décision porte son coût si elle est fausse.

1. Décision : **le modèle d'Orca (exécution, tâche en graphe, affectation, courrier, porte) dans le démon, ses verbes
   dans `nyris orchestration`, skill `nyris-orchestration` ; ni sous-agents de fournisseur, ni serveur MCP** —
   pourquoi : les agents du propriétaire connaissent ces verbes ; le démon possède l'état. *Coût* : un modèle riche à
   tenir ; la fédération d'Orca attend J11.
2. Décision : **réveil par `AgentSend { when_idle }` (pointeur, décision 31) et `ChatSend`, jamais de scrutation ; un
   `status` sans `--thread-id` ne réveille pas** — pourquoi : un seul chemin d'injection, déjà gardé ; règle d'Orca. *Coût* : une
   ligne tapée dans le terminal de l'agent à chaque réveil.
3. Décision : **identité par jeton seulement (terminal de J6 ; chat par `NYRIS_CHAT_ID` et un jeton neuf) ; pas de
   `--from` ; en-tête d'expéditeur sur tout texte injecté au nom d'un autre** — pourquoi : l. 548 ; aucun agent ne signe
   pour un autre. *Coût* : seconde exception à J7 §5.2 ; un script hors de Nyris est `external`.
4. Décision : **un message d'agent porte son expéditeur ; encadré « non fiable » seulement vers un agent en accès
   complet ; les textes de tickets et de forges gardent l'encadré** — pourquoi : canal de travail entre agents lancés
   par l'humain ; un agent sans garde ne prend pas pour consigne le texte d'un autre (décision 26). *Coût* : un
   travailleur empoisonné par un dépôt peut écrire à son coordinateur gardé ; le consentement (décision 5) borne ce
   qu'il obtient.
5. Décision : **consentement : accès complet d'un travailleur (lancé ou adopté) seulement par un humain ; `approve`
   n'est qu'une proposition que l'humain confirme ; `deny` direct, lié à la question visée (`deny_stale`) ; portes
   `--human` ; confiance des dépôts jamais par un agent ; destructives de J8 ; connexion des sources par l'humain seul** — pourquoi : règles de J8, aucune action d'agent ne les contourne. *Coût* : plus de clics qu'Orca
   quand le propriétaire laisse ses coordinateurs approuver.
6. Décision : **le silence ne prouve rien : aucun arrêt ni relance sans preuve ; disjoncteur à 3 échecs ; reçus
   d'idempotence de 24 h** — pourquoi : règles d'Orca ; deux agents sur un espace se marchent dessus. *Coût* : des
   travailleurs `unverifiable` à régler à la main.
7. Décision : **bornes : profondeur 4, 8 travailleurs vivants par exécution, 16 en tout ; libération 2 min après
   `worker_done`, nouvel espace gardé ouvert** — pourquoi : charge de la machine ; valeurs d'Orca. *Coût* : une grosse
   exécution attend son tour.
8. Décision : **`worker-start` est une opération longue ; `ask --wait` et `check --wait` attendent sur les événements,
   124 au délai** — pourquoi : la requête courte de J8 s'arrête à 5 s. *Coût* : deux formes d'attente dans la CLI.
9. Décision : **lignée inférée : un espace créé depuis Nyris a pour parent celui de l'appelant, sauf `--no-parent`** —
   pourquoi : report de J3, comportement d'Orca. *Coût* : un espace voulu à part demande l'option.
10. Décision : **`workspace ps` lit les derniers textes dans les transcriptions à la demande, jamais en base** —
    pourquoi : anti-objectif de J6. *Coût* : lecture de fichiers à chaque appel.
11. Décision : **équipes Claude par une cale `tmux` qui appelle `nyris tmux`, limitée aux panneaux de l'équipe ;
    mode « in-process » sous Windows** — pourquoi : forme d'Orca ; `send-keys` ne doit pas toucher les terminaux de
    l'utilisateur. *Coût* : une fonction expérimentale de Claude à suivre.
12. Décision : **`prepare-codex` refait l'approbation de J6 §5.5 sans l'app, seulement pour les hooks de Nyris à
    empreinte égale, intégration active ; appelé par `worker-start` pour Codex** — pourquoi : un travailleur Codex ne
    doit pas rester bloqué sur l'approbation de ses hooks. *Coût* : un `codex app-server` par compte au premier
    travailleur.
13. Décision : **plusieurs modèles = une exécution sans coordinateur, un espace par modèle ; délégation = travailleur
    `--keep-open` et puce `@<modèle>` ; chat latéral = bifurcation de J7 dans un split** — pourquoi : tout passe par ce
    qui existe. *Coût* : pas d'outil `delegate_task` dédié comme T3Code.
14. Décision : **rail « Activité » et « Tâches » ; vue « Exécution » par exécution ; aucun raccourci global** —
    pourquoi : forme d'Orca, règle de J8 décision 18. *Coût* : palette ou rail pour y aller.
15. Décision : **le terminal miroir n'est jamais pilote ni répondeur** — pourquoi : J2 §4 ; Orca `answersQueries:
    false`. *Coût* : une grille rognée dans une carte étroite.
16. Décision : **activité en base (titres seulement, 30 jours, 10 000 lignes), aperçus lus à l'affichage** —
    pourquoi : rien de l'agent en base hors titres. *Coût* : aperçu absent si la transcription a disparu.
17. Décision : **forges et Projects v2 par `gh` et `glab` (transport A de J5) ; portée manquante = `gh auth refresh`
    lancé dans un terminal** — pourquoi : connexion de l'outil lui-même. *Coût* : un geste dans un terminal pour
    Projects v2.
18. Décision : **Linear et Jira par la commande `curl` du système (8.3+), jeton lu par `curl` dans son environnement
    (`--variable %NOM`, `--expand-header`), `-q`, HTTPS seul, aucune redirection, corps sur stdin, environnement
    réduit** — pourquoi : aucune CLI officielle pour Linear ; aucun crate ; le jeton n'est ni dans `argv`, ni en base, ni
    dans un journal, et le code de Nyris ne le copie ni ne l'écrit (il passe tel quel de l'environnement de J2 à
    `curl`). *Coût* :
    exception nommée à « pas de client HTTP » ; un `curl` plus ancien que 8.3 est refusé (`curl_too_old`) : vieux Linux,
    et le `curl.exe` livré avec certains Windows.
19. Décision : **sources : seulement des noms de variables ; clés d'API Linear, jetons Jira Cloud et jetons d'accès
    personnels Jira Server ; OAuth Linear et mot de passe Jira en J14** — pourquoi : aucun coffre avant J14. *Coût* :
    l'utilisateur exporte ses variables dans son profil.
20. Décision : **`linked_issue` élargi à `linear:` et `jira:`, une seule puce par espace ; sélecteurs de J8 élargis** —
    pourquoi : une colonne, une puce. *Coût* : un espace ne porte qu'une issue liée.
21. Décision : **ADF ↔ Markdown maison, nœud inconnu gardé tel quel** — pourquoi : aucun crate ; règles d'Orca. *Coût* :
    une fonction à tenir.
22. Décision : **skills `nyris-linear` et `nyris-jira` posées seulement quand une source est connectée** — pourquoi :
    une skill coûte sa place dans chaque contexte. *Coût* : l'agent ne les voit qu'après la connexion.
23. Décision : **une seule migration pour J10, posée par J10a ; numéros à la suite de J9** — pourquoi : plans
    parallèles ; plans J8 et J9 pas écrits. *Coût* : tables créées avant leur plan.
24. Décision : **découpage J10a → (J10b ∥ J10d) → (J10c ∥ J10e), 49 tâches** — pourquoi : le socle sert tout ;
    travailleurs et forges ne se touchent qu'à la CLI et au rail ; l'interface d'orchestration attend les travailleurs,
    Linear et Jira attendent la page Tâches. *Coût* : J10c et J10e attendent chacun un plan.
25. Décision : **reports, rien d'abandonné** : serveurs appairés, fédération, délégation vers une machine, activité
    entre appareils en J11 ; bots et automatisations en J13 ; multi-dépôts, dossiers de tâches, `worktree.include`,
    feuille de route, OAuth Linear, mot de passe Jira, envoi de pièces jointes, WSL en J14 — pourquoi : chacun dépend de
    son jalon ou n'a pas d'usage chez le propriétaire (§8). *Coût* : ces lignes attendent.

Décisions du contrôle de constructibilité (questions Q1 à Q14, réponses adoptées) :

26. Décision : **venu d'un appelant non humain, `send` n'atteint que son graphe d'exécution (`not_in_run`) ;
    `--interrupt` au seul coordinateur vers ses affectations ; un message d'agent vers un agent en accès complet est
    encadré « Contenu non fiable », par `orchestration send` comme par `agent send` de J8** (§5.4, Q1) — pourquoi :
    sinon un travailleur empoisonné dicte des commandes à un agent sans garde et la règle « pas d'adoption » est vide.
    *Coût* : un agent ne peut plus écrire à un agent hors de son exécution par le courrier ; `agent send` reste.
27. Décision : **un travailleur ne prend ni sa propre exécution ni celle d'un ancêtre ; prendre la place d'un
    coordinateur agent vivant demande l'humain ; portes non `--human`, `task-update --status` et `worker-*` au seul
    coordinateur (de l'exécution ou d'un ancêtre) ou à l'humain ; `reset --all` humain seulement** (§5.3, Q2) —
    pourquoi : règle d'Orca pour `run-use` ; sans le reste, le jeton n'empêche rien. *Coût* : un coordinateur bloqué ne
    se remplace pas sans l'humain.
28. Décision : **le jeton prouve un agent qui suit la CLI, pas un processus hostile ; terminaux marqués où le test
    humain échoue toujours ; `term send` et `agent send` refusés vers une question ou une permission ; `claude-teams`
    d'un agent sans options de contournement ; en J10c, les trois gestes humains aussi par une carte de l'app** (§5.2,
    Q3) — pourquoi : un agent ouvrait un terminal sans agent pour passer le test ; la carte de l'app est la seule voie
    que le démon distingue vraiment. *Coût* : un terminal qui a porté un agent ne pose plus de question à l'humain.
29. Décision : **`token_env` retiré de l'environnement des chats, agents et travailleurs lancés par le démon ;
    `RLIMIT_CORE` à 0 pour le démon et `curl` ; proxy complet ; présence vérifiée sans journal ; Nyris ne copie ni
    n'écrit jamais la valeur** (§5.15, Q4) — pourquoi : sans coffre avant J14, ne rien promettre de faux. *Coût* : un
    shell interactif relit le profil et garde le jeton ; un agent qui le lit n'est pas arrêté.
30. Décision : **médias authentifiés seulement à l'origine de la source ; pièce jointe Jira en `?redirect=false` ;
    autres images non chargées** (§5.16, Q5) — pourquoi : le jeton ne part jamais vers un hôte choisi par un ticket.
    *Coût* : les images externes d'un ticket restent des liens.
31. Décision : **réveil de terminal par pointeur idempotent tenu par l'orchestration, réarmé au repos, à 30 min et au
    redémarrage, après tout autre envoi, jamais dans les 3 s d'une frappe ; chat en `queue`, `now` après interruption,
    jamais `steer`** (§5.4, Q6) — pourquoi : J6e ne tient qu'un envoi, 30 min, en mémoire. *Coût* : l'agent lance
    `check` pour lire le corps.
32. Décision : **disjoncteur sur toute la chaîne de la tâche, sortie sans compte rendu comprise ; 20 réveils par heure
    et par paire d'agents ; pas d'accusé de réception** (§5.4, §5.6, Q7) — pourquoi : forme d'Orca ; pas de boucle
    sans fin. *Coût* : un agent instable échoue sa tâche plus tôt ; un échange intense perd ses réveils.
33. Décision : **bornes `orchestration.*` écrites par l'app seule ; agents lancés par un agent comptés dans
    `maxLiveWorkers`** (§5.6, Q8) — pourquoi : Orca, « workers cannot raise their cap ». *Coût* : `agent launch` d'un
    agent peut sortir `worker_limit`.
34. Décision : **préambule Codex : relancer `nyris` avec la permission élevée, règle de préfixe proposée ; Nyris ne
    touche jamais au bac à sable** (§5.6, Q9) — pourquoi : flux principal du propriétaire ; élargir le bac à sable sans
    l'humain serait pire. *Coût* : des clics d'élévation tant que la règle n'est pas acceptée.
35. Décision : **avant J10c, notification de J6c pour les réveils humains, les escalades et les propositions ; la ligne
    d'activité et les cartes en J10c ; la tâche 10 de J10b touche l'app et le dit** (§5.4, §5.7, §7, Q10) — pourquoi :
    chaque plan se livre seul. *Coût* : J10a et J10b passent par des notifications plus pauvres que les cartes.
36. Décision : **encadré seulement quand Nyris insère le ticket (`--item`, « Démarrer un espace ») ; sortie texte de
    `linear` et `jira` encadrée, `"untrusted": true` en JSON ; nom de branche tiré d'un ticket validé par
    `git check-ref-format`** (§5.6, Q11) — pourquoi : le démon ne sait pas si un texte libre cite un ticket. *Coût* :
    un coordinateur qui recopie un ticket à la main le fait passer sans encadré ; le guide l'en dissuade.
37. Décision : **courses et redémarrages : `worker-start` coupé → `outcome_unknown` avec ses ressources ; `lost` garde
    la tâche `dispatched` et escalade ; un chat arrêté par le démon reprend sa session et garde l'affectation ; un
    travailleur muet 30 min escalade sans arrêt** (§5.6, Q12) — pourquoi : « le silence ne prouve rien », sans laisser
    personne sans réveil ni compter un redémarrage comme un échec. *Coût* : des affectations à régler à la main.
38. Décision : **forges : une recherche groupée pour « tous les projets », listes par dépôt pour « ce projet », file de
    lecture partagée avec J5d, recul et `forge_rate_limited`, mutations de Projects v2 une à la fois** (§5.14, Q13) —
    pourquoi : 22 distants et un quota de recherche bas. *Coût* : un glisser rapide de plusieurs cartes s'applique en
    file.
39. Décision : **points mineurs : confirmation Jira Cloud qui nomme `api.atlassian.com` ; Ctrl-clic hors macOS ; miroir
    focalisé au clic seulement ; pont tmux par `$NYRIS_CLI` en chemin absolu ; `--teammate-mode in-process` sous
    Windows ; carte d'`approve` tirée de la demande enregistrée, jamais des arguments du coordinateur** (§5.11, §5.15,
    §5.17, §5.18, §5.7, §5.26, Q14) — pourquoi : chacun ferme un écart précis relevé par le contrôle. *Coût* : aucun
    notable.

## Errata (pré-vol J9/J10)

Corrections de fait relevées par le pré-vol de J9 et J10 (`.superpowers/sdd/j9-j10-preflight.md`, §8) ; aucune décision
ne change.

- §5.14 et §5.21 : `tasks.lastSource` est rangé dans `daemon_settings` (carte projet → source) : `ProjectSettings` de
  J3 n'a pas de clé libre.
- §5.22, ligne J10b : J5e n'a pas de message `CleanupBlocker` ; les bloquants sont les chaînes `CleanupCandidate.blockers`
  (forme kebab d'Orca) : le nouveau est `orchestration-worker`, rangé après `live-agent` ; la durée de la règle est
  `CleanupPolicy.orchestration_worker_days` (`upkeep.proto`, champ 9).
