# J5 — Git, git graph et hébergeurs : conception

Date : 2026-12-24. Spec parente : `2026-12-17-nyris-architecture-design.md` (§2 anti-objectifs, §3 licences, §7
données, §8 briques, §15 mesures du graphe). Specs voisines : `2026-12-18-j1-design.md` (§5.5 raccourcis, §5.6
accessibilité), `2026-12-18-j2-terminal-design.md` (§8 historique du shell → J5),
`2026-12-21-j3-projets-sidebar-design.md` (§5.3 git par la CLI, §5.4 opérations longues, §8 reports vers J5),
`2026-12-24-j4-onglets-splits-fenetres-design.md` (§5.2 feuilles `view`, §5.10 raccourcis, §8 reports vers J5).
Plans lus pour les numéros et le cadre : `2026-12-22-j3c-worktrees-scripts.md`, `2026-12-22-j3d-organisation.md`,
`2026-12-24-j4{a,b,c,d}-*.md`. Code lu sur `j3-projets` : `nyris-daemon/src/projects/{git,clone,discovery,bases,
create,delete}.rs`, `shell-integration/zsh/.zshrc`, `nyris-pty-host/src/process_tree.rs`, `proto/nyris/v1/*.proto`,
`nyris-protocol/src/{lib,frame}.rs`, `nyris-app/src/keymap/defaults.rs`. Orca lu au commit `aa011193` (MIT) :
`src/main/git`, `src/shared/git`, `src/main/source-control`, `src/main/github`, `src/main/gitlab`, `src/main/ports`,
`src/renderer/src/components/{right-sidebar,source-control,editor/git-graph,diff-comments,pull-request-page,
workspace-space,workspace-cleanup,cmd-j}`. gpui 0.3.0 et gpui-component 1.0.0 (Apache-2.0) lus pour `uniform_list`,
le module `diff` (vue de patch virtualisée, `DiffConflict`), l'éditeur de code et le surligneur. Aucun code GPL lu
(crates `git`, `git_ui`, `terminal`, `terminal_view`, `settings`, `workspace`, `pane` de Zed, Kitty, Ghostty,
GitButler) ; Zed et GitKraken ne sont cités que d'usage.

**Mode de décision.** Le propriétaire est absent et a délégué toutes les décisions de J5. Elles sont tranchées depuis
ses habitudes et en choisissant entre Orca, T3Code et Zed. Ses habitudes : Orca tous les jours, un worktree par tâche,
beaucoup d'agents qui écrivent du code à relire, Mac AZERTY. `gh` et `glab` sont installés et connectés, `gh` garde son
jeton dans le trousseau. Sa configuration git globale porte `pull.rebase=true` et `push.autoSetupRemote=true`. Ses
distants se répartissent en 12 sur github.com, 10 sur des GitLab auto-hébergés, et aucun sur Bitbucket, Azure DevOps
ni Gitea. Chaque choix est écrit « Décision : … — pourquoi » et relevé au §9 avec son coût en cas d'erreur. Le dépôt
est public : aucun nom de compte, d'hôte ni de dépôt du propriétaire n'apparaît ici, seulement des comptes.

## 1. Intention

- **Relire et livrer le travail des agents sans quitter Nyris.** Voir ce qui a changé dans un espace, le relire en
  diff, annoter et renvoyer les notes au terminal de l'agent. Puis indexer, commiter, pousser, ouvrir la PR et suivre
  la CI. C'est la boucle quotidienne du propriétaire dans Orca.
- **Un graphe git de la classe de GitKraken.** Toutes les branches, distants, tags, stashes, worktrees et PR, en
  couleurs, défilement fluide sur 100k+ commits (architecture §2 : 120 fps), actions au clic droit et au glisser.
- **GitHub et GitLab comme Orca**, par leurs CLI : pastilles de PR sur les cartes, page de PR en onglet, vérifications,
  création d'un espace depuis une PR ou une issue.
- **L'entretien des espaces.** Ports à l'écoute, place occupée sur le disque, nettoyage des espaces dont la PR est
  fusionnée.
- **Rien de dangereux par surprise.** Un dépôt inconnu ne lance aucune commande en arrière-plan, aucun jeton ne
  traverse un journal, et une opération git faite depuis Nyris s'annule.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs.** À la fin de J5 :
1. une **barre de droite** par fenêtre avec trois panneaux : Modifications, Revue (PR et vérifications), Ports ;
2. **Modifications** : statut vivant, vue arbre ou liste, indexer et désindexer par fichier et par bloc, abandonner,
   commiter (avec modification du dernier commit), pousser (dont `--force-with-lease`), tirer, récupérer, publier,
   synchroniser ; badge HEAD détachée, choix de la base, avance et retard sur l'amont ;
3. **diff en onglet** : unifié ou côte à côte, budgets pour les gros fichiers, comparaison d'images, espaces, replis,
   retour à la ligne, coloration, mots changés ; sources : non indexé, indexé, tout l'espace, branche contre sa base,
   commit, intervalle, PR ;
4. **notes de revue** sur une ligne ou un intervalle, gardées par le démon, envoyées en un lot au terminal choisi ;
5. **résolution de conflits à 3 volets** (nôtre, leur, résultat éditable) pour fusion, rebase, cherry-pick et revert ;
6. **graphe git** en onglet : toutes les références, défilement à 120 fps sur 150k commits, détail d'un commit,
   recherche, filtres par branche et par auteur, actions au clic droit, glisser-déposer pour fusionner ou rebaser,
   stashes, worktrees et PR sur le graphe ;
7. **annuler la dernière opération git** faite depuis Nyris (journal, recoupé par le reflog) ;
8. **GitHub et GitLab** par `gh` et `glab` : PR et MR par branche, pastilles sur les cartes, page de PR en onglet
   (conversation, vérifications, fichiers, relecteurs, fusion automatique, mentions), création de PR, journaux de CI
   envoyés au terminal, budget d'API, hors ligne propre ;
9. création d'un espace depuis une PR, une MR ou une issue (modes Smart, GitHub, GitLab), `#123` et `!45` dans ⌘J ;
10. **historique du shell par espace** (reporté de J2 §8) ;
11. **ports par espace** (reporté de J3 et J4), **espace disque** et **nettoyage automatique** (reportés de J3 et J4) ;
12. tout le reste de la section J5 de `docs/features.md` et des reports vers J5, ou déplacé avec sa raison (§8).

**Non-objectifs** :
- génération de messages, titres de PR et noms de branche par un agent → J6 ;
- attribution IA ou humain par ligne → J6 ;
- blame dans l'éditeur et la barre d'état → J9 (J4 §8) ;
- explorateur de fichiers → J9 ;
- rebase interactif, staging par ligne → backlog après J9 (il faut l'éditeur) ;
- Bitbucket, Azure DevOps, Gitea, Forgejo → J14 ;
- GitHub Projects v2 → J10 ;
- CLI `nyris diff | ports | workspace cleanup` → J8.

**Anti-objectifs** :
- une commande venue de la configuration locale d'un dépôt (`core.fsmonitor`, filtre, `textconv`, `sshCommand`)
  lancée **en arrière-plan** sans approbation ;
- un crochet git lancé par une opération que l'utilisateur n'a pas demandée ;
- un jeton d'hébergeur écrit dans SQLite, un journal, un message d'erreur ou un argument de processus ;
- un travail perdu par un bouton : abandonner, réinitialiser, supprimer une branche ou un stash s'annulent ;
- une page de PR ou une pastille qui ment hors ligne (état vieilli montré comme frais) ;
- un graphe qui saccade, ou qui charge tout l'historique avant la première ligne ;
- un fichier énorme qui fige l'app ;
- un bouton « Envoyer à l'agent » qui n'atteint rien ;
- du code GPL lu ou repris.

## 3. Contraintes

- **Numéros du protocole.** Sur `j3-projets`, `Request` va jusqu'à 44, `Response` 21, `Event` 11, migration `0007`.
  J3d prend `Request` 45–46 et `Response` 22. J4 n'ajoute ni requête, ni réponse, ni événement ; il prend
  `TerminalCreate` 8–9, `TerminalInfo` 10–11, `Status` 7–8 et la migration `0008` (plans J3d et J4a, tableaux des
  numéros). Les champs de `project.proto` ne bougent ni en J3d ni en J4. Premiers numéros libres pour J5 :

  | Message | Premier libre | J5 prend |
  |---|---|---|
  | `Request` (oneof) | 47 | 47–84 (§5.5, réparties par plan au §7) |
  | `Response` (oneof) | 23 | 23–43 |
  | `Event` (oneof) | 12 | 12–13 |
  | `Workspace` | 34 | 34–40 |
  | `Checkout` | 12 | 12 |
  | `Project` | 13 | 13 |
  | `WorkspaceUpdate` | 11 | 11–13 |
  | `WorkspaceCreate` (`worktree.proto`, J3c) | 11 | 11–12 |
  | `ProjectSnapshot`, `ProjectUpdate` | 7, 10 | aucun |
  | `TerminalCreate`, `TerminalInfo`, `Status` | 10, 12, 9 | aucun |
  | Migration | `0009` | `0009` (J5a), `0010` (J5d) |

- **Protocole additif**, nouveau fichier `proto/nyris/v1/git.proto` importé par `daemon.proto`, sur le modèle de
  `worktree.proto`. Il y a trois capacités, annoncées par le démon :
  - `git.v1` : statut, diff, opérations, notes, conflits, annulation et graphe ;
  - `forge.v1` : hébergeurs ;
  - `workspace.upkeep.v1` : ports, espace disque et nettoyage.

  Un client sans ces capacités ne voit rien de nouveau. Une app J5 face à un démon plus ancien masque la barre de
  droite et ce qui en dépend, avec le toast « Démon trop ancien » et le bouton « Redémarrer le démon » de J4 §5.3.
- **Taille de trame : 16 Mio** (`MAX_FRAME_LEN`). Ni un diff entier, ni l'historique, ni un journal de CI ne tiennent
  dans une réponse. Tout gros contenu va donc par morceaux : le diff par fichier, le graphe par pages de lignes, le
  journal de CI par sa fin.
- **Git par sa CLI** (J3 §3, décision 2) ; `git` ≥ 2.30 exigé (`--force-if-includes`, `--pathspec-from-file`), lu une
  fois par `git --version` au démarrage du démon ; en dessous, bandeau « Git trop ancien » et opérations J5 refusées
  (`git_too_old`).
- **Dépendances.** Aucun crate nouveau dans le démon. Dans l'app, on active des features de gpui-kit déjà dépendu :
  `tree-sitter` et une langue chacune pour rust, typescript, tsx, javascript, json, toml, yaml, markdown, bash, css,
  html, python et go. Ces features tirent les crates `tree-sitter-*` (MIT), une compilation C de plus à la première
  construction. `encoding_rs` (déjà au `Cargo.lock`) sert pour windows-1252. Le module `diff` et l'éditeur de
  gpui-component sont déjà là.
- **Licences.** Les valeurs et règles d'Orca sont créditées dans `THIRD_PARTY_NOTICES.md` : environnement git, files
  d'admission, cadences, budgets de diff, plafonds de statut, algorithme des couloirs, format des notes, seuils de
  budget d'API, disjoncteur, invite des vérifications en échec, scanner de ports, règles de nettoyage. Aucun fichier
  d'Orca n'est repris tel quel. GitKraken (propriétaire) n'est qu'une inspiration visuelle.
- **Machine du propriétaire.** macOS 27, AZERTY. Les opérations lourdes passent par la file `background` à faible
  priorité (§5.2). Au plus 3 processus git réseau à la fois.
- **Mesure de référence** (Mac du propriétaire, charge 6 sur 11 cœurs). Le clone d'Orca compte 153 293 commits et a
  un fichier commit-graph. `git log --all --topo-order -z` avec un format court lit tout en 1,67 s (27,6 Mo) et rend
  ses 1 700 premiers commits en 0,18 s. Les budgets du §5.21 partent de là.

## 4. Approches considérées

**Moteur git, opération par opération** :

| Opération | CLI `git` (décision) | `gix` | `git2` (libgit2) |
|---|---|---|---|
| Statut | `status --porcelain=v2 -z --branch` : fsmonitor, cache des non-suivis, sparse, sous-modules, comme le terminal | `gix status` encore partiel (sous-modules, fsmonitor, filtres) | complet, mais licence |
| Diff (liste, patch) | `diff --numstat -z`, `diff -M --no-ext-diff` : attributs, `working-tree-encoding` et renommages comme git | diff d'arbre bon ; diff du worktree avec filtres partiel | complet |
| Contenu à une révision, étages d'un conflit | `cat-file --batch` long-vivant, un par emplacement | rapide en lecture | rapide |
| Graphe | `log --topo-order -z`, flux unique (mesuré au §3) | lecture directe du commit-graph, plus rapide | `revwalk`, rapide |
| Écritures (commit, push, pull, rebase, cherry-pick, stash, reset, tag) | seule voie qui honore crochets, signature, aides d'identifiants, `pull.rebase` | écritures incomplètes (pas de rebase, de push complet ni de crochets) | crochets non lancés, signature à la main |
| Windows | `git.exe` présent ; coût d'un lancement (~30 ms) amorti par `cat-file --batch` et le flux unique du graphe | natif | natif, lib C |
| Licence | rien d'embarqué (architecture §3) | MIT/Apache | GPLv2 avec exception de lien : hors de la règle MIT/Apache/BSD de l'architecture §3 |
| Construction | rien | arbre de dépendances lourd, API 0.x qui casse chaque mois | lib C, OpenSSL sous Linux |

Décision : **la CLI git pour toutes les opérations de J5** ; `gix` devient un repli nommé pour la seule lecture du
graphe, à n'ajouter que si le banc du §5.21 échoue sur le dépôt de 150k commits — pourquoi :
- un seul module (`projects/git.rs`), un seul comportement, celui que le propriétaire voit dans son terminal ;
- les écritures exigent la CLI de toute façon ;
- la mesure du §3 tient déjà le budget de première image.

`git2` est écarté (licence, et crochets non lancés). L'architecture §8, qui prévoyait `gix` pour les lectures, reste
amendée, comme en J3.

**Hébergeurs** :

| | Forme | Pour | Contre |
|---|---|---|---|
| **A. CLI `gh` et `glab`** (décision, comme Orca) | `gh api`, `gh api graphql`, `gh pr …`, `glab api`, `glab mr …` | aucun jeton dans Nyris ; GHE et GitLab auto-hébergé déjà connus de la CLI ; proxys, certificats et rafraîchissement OAuth gérés par la CLI ; le propriétaire est déjà connecté | un processus par appel (~30–80 ms) ; ETag à la main (`--include`) |
| B. REST et GraphQL directs, jeton de Nyris dans le trousseau | client HTTP dans le démon | connexions réutilisées, ETag naturel | un écran de connexion OAuth à écrire. Le démon n'est pas signé (pas de compte Apple, architecture §3) : le trousseau de macOS redemande l'accès à chaque reconstruction. Il faut Secret Service (D-Bus) sous Linux, et un nouveau crate HTTP dans le démon |
| C. Jeton lu par `gh auth token`, HTTP par Nyris | hybride | rapide | un jeton en mémoire dans Nyris, une surface de fuite de plus, et B sans son écran |

A est retenue. **Décision : Nyris ne stocke aucun jeton d'hébergeur en J5** — pourquoi : `gh` et `glab` gardent le
leur dans le trousseau de l'OS (Keychain, Gestionnaire d'identifiants, Secret Service), `glab auth login` le fait
par défaut quand un trousseau existe et ne retombe sur son fichier de configuration qu'à défaut ; Nyris n'a qu'à
lancer la CLI ; c'est la règle de l'architecture
§7 (« aucun secret en clair dans SQLite ») tenue sans code. Les hébergeurs à jeton (Bitbucket, Azure DevOps, Gitea,
J14) mettront leur jeton dans le trousseau par le crate `keyring` (MIT/Apache), jamais en base, jamais en argument
de processus.

**Où vit le graphe** :

| | Forme | Pour | Contre |
|---|---|---|---|
| **A. Le démon lance `git log`, calcule les couloirs et sert des pages de lignes** (décision) | requête par page de 300 lignes | démon propriétaire de git (architecture §5) ; le mobile (J11) lira les mêmes pages ; trame bornée | une requête par saut de défilement (≤ 5 ms en local) |
| B. L'app reçoit tous les commits et calcule | une réponse énorme | rendu le plus simple | 27 Mo pour 150k commits, au-delà de la trame ; contraire au client mince |

A est retenue.

**Conflits.** Orca résout dans le fichier, avec marqueurs décorés et sans boutons nôtre/leur. GitKraken propose trois
volets. La ligne « Nouveau » du backlog demande trois volets. Décision : **trois volets** (nôtre | leur au-dessus,
résultat éditable dessous), le fichier à marqueurs restant la vérité écrite sur disque — pourquoi : c'est la demande,
et gpui-component sait déjà lire les blocs de conflit (`DiffConflict::parse_conflicts`, base `|||||||` comprise) et
éditer du code (`Editor`).

## 5. Conception

### 5.1 Vocabulaire

- **Emplacement** (`checkout`, J3) : un dépôt sur la machine ; les références et le graphe lui appartiennent.
- **Espace** (J3) : un worktree de cet emplacement ; statut, index, conflits et opérations en cours lui appartiennent.
- **Source de diff** : `unstaged` (worktree contre index), `staged` (index contre HEAD), `head` (worktree contre
  HEAD), `branch` (worktree contre `merge-base(base, HEAD)` de l'espace, J3 `base_ref`), `commit <sha>` (contre son
  premier parent, ou un parent choisi), `range <a> <b>` (`a..b` ou `a...b`), `review <provider> <n>` (base de la PR
  contre sa tête, depuis les références récupérées).
- **Hébergeur** (`forge`) : `github` ou `gitlab`, avec son hôte (github.com, GHE, instance GitLab) et le chemin du
  dépôt (`owner/repo`, `group/sub/projet`).
- **Revue** : PR (GitHub) ou MR (GitLab). **Élément** : issue.
- **Opération git** : toute écriture lancée depuis Nyris, inscrite au journal d'annulation (§5.12).

### 5.2 Couche git du démon

J5 étend `projects/git.rs`, sans le déplacer : J3c, J3d et J4 y ajoutent encore du code. La couche J5 vit dans un
nouveau module `crates/nyris-daemon/src/scm/` (statut, diff, opérations, graphe, conflits, annulation). Les
hébergeurs vont dans `forge/`, l'entretien des espaces dans `upkeep/`.

- **Environnement**. On garde J3 : `GIT_TERMINAL_PROMPT=0`, messages anglais par `LANGUAGE=C` et `LC_MESSAGES=C`,
  variables de lieu retirées, `--` avant tout chemin. On y ajoute d'Orca (`git-process-env.ts`,
  `git-credential-prompt-env.ts`) :
  - `GCM_INTERACTIVE=never` ;
  - `GIT_ASKPASS` et `SSH_ASKPASS` vides s'ils ne sont pas déjà posés ;
  - `GIT_SSH_COMMAND="ssh -o BatchMode=yes"` quand ni `GIT_SSH`, ni `GIT_SSH_COMMAND`, ni `core.sshCommand` n'est
    réglé : une clé à phrase de passe sans agent échoue vite, avec le message « Ajoutez la clé à ssh-agent », au lieu
    de pendre ;
  - `-c core.quotePath=false` sur les listes de chemins ;
  - `GIT_NO_LAZY_FETCH=1` sur les lectures **d'arrière-plan**, pour qu'un clone partiel ne télécharge rien sans
    geste ; un diff ouvert par l'utilisateur dans un clone partiel peut, lui, récupérer l'objet manquant.
- **Trois files d'admission** (Orca : `git-admission-state.ts`, ramené à nos plafonds). Décision : `interactive`
  (geste de l'utilisateur, 4 processus), `status` (relectures, 2), `background` (récupération périodique, scans,
  2), plus un plafond réseau de 3 (fetch, pull, push) commun aux files. Une attente de plus de 15 s monte d'une file.
  Pourquoi : un `status` lancé par un agent qui écrit beaucoup ne doit jamais retarder un clic, et la machine du
  propriétaire limite les processus parallèles.
- **Délais** : lectures 15 s (J3) ; `status` et `diff` 60 s (Orca en laisse 120) ; flux (`log` du graphe, `cat-file
  --batch`) sans délai mais annulés quand leur lecteur part ; écritures sans délai, annulables (J3 `Mode::Long`).
- **État de mutation** (Orca : `git-worktree-mutation-state.ts`). Toute écriture prend le `write_lock` de l'espace
  (J3). Une relecture de statut qui trouve le verrou pris attend sa libération plus 50 ms, au lieu de lire un état à
  moitié écrit. Un `index.lock` posé par git dans le terminal est sondé toutes les 50 ms pendant 1 s au plus (Orca),
  puis la relecture est reportée à l'événement suivant.
- **`cat-file --batch` long-vivant**, un par emplacement, sous `GIT_OPTIONAL_LOCKS=0` et `-c core.fsmonitor=false`,
  fermé après 60 s d'inactivité (Orca : `git-cat-file-batch-pool.ts`). Il sert les images, les étages d'un conflit
  et les fichiers à une révision, sans payer un lancement de processus par objet (ce qui compte sous Windows).
- **Opérations longues** : commit (les crochets peuvent durer), push, pull, fetch, rebase, fusion, cherry-pick,
  revert, stash, création de PR. Elles rendent `OperationStarted` et suivent `OperationProgress` et `OperationDone` de
  J3c, chaque ligne de stderr (crochets compris) passée par `redact`. Une opération en cours figure dans
  l'instantané : un client qui se reconnecte la voit encore.
- **Objets en quarantaine** (Orca : `git-object-quarantine.ts`). L'aperçu « conflits probables » du glisser-déposer
  (§5.11) lance `git merge-tree --write-tree` avec `GIT_OBJECT_DIRECTORY` sur un dossier jetable et
  `GIT_ALTERNATE_OBJECT_DIRECTORIES` sur le vrai magasin : aucun objet orphelin dans le dépôt.
- **Force push** : `push --force-with-lease --force-if-includes`. Décision : `--force-if-includes` en plus d'Orca —
  pourquoi : la récupération périodique (§5.3) met à jour les références distantes en arrière-plan, et un
  `--force-with-lease` nu écraserait alors un commit distant jamais vu.
- **Tirer** : `pull` honore `pull.rebase` et `branch.<b>.rebase`. Le propriétaire a `pull.rebase=true`. Sur
  « branches divergentes » sans réglage, Nyris relance avec `--no-rebase` (Orca : `git-remote-error.ts:219-237`).
  « Avance rapide » = `pull --ff-only`. Récupérer = `fetch --prune`.

**Sécurité de la configuration locale** (Orca n'a pas ce garde-fou ; il fait seulement ses lectures d'arrière-plan
avec `-c core.fsmonitor=`) :

- **Menace** : un `.git/config` qui n'est pas celui de l'utilisateur, venu d'une archive avec `.git`, d'un dossier
  partagé, ou écrit par un agent. Un clone ne copie jamais `.git/config` ni `.git/hooks`. Plusieurs clés y lancent
  une commande à la simple lecture : `core.fsmonitor` (s'il vaut une commande), `filter.<n>.clean|smudge|process`,
  `diff.<n>.textconv`, `diff.external`. D'autres en lancent à l'écriture ou en réseau : `core.sshCommand`,
  `core.gitProxy`, `credential.helper`, `gpg.program`, `gpg.<f>.program`, `core.editor`,
  `sequence.editor`, `merge.<n>.driver`, `remote.<n>.uploadpack|receivepack`, `uploadpack.packObjectsHook`.
- **Classement**. À chaque relecture d'un emplacement dont `.git/config` ou `config.worktree` a changé (mtime), on
  lance `git config --list --show-scope -z` une fois. Une clé de la liste ci-dessus vue en portée `local` ou
  `worktree` (inclusions comprises) est « exécutable ». `core.hooksPath` n'est pas relevé : les crochets
  ne tournent qu'aux gestes de l'utilisateur et sont coupés en arrière-plan (ci-dessous), et husky le pose en portée
  locale dans chaque dépôt JavaScript. Restent aussi permises sans question : un booléen pour `core.fsmonitor`, et
  `filter.lfs.*` dont la valeur commence par `git-lfs ` (c'est ce que `git lfs install --local`
  pose).
- **Lectures d'arrière-plan** (statut, récupération, graphe, `cat-file`, scans), toujours :
  - `-c core.fsmonitor=false` (comme Orca) et `--no-ext-diff --no-textconv` ;
  - `-c core.hooksPath=<dossier vide de Nyris>` pour la récupération : son crochet `reference-transaction` ne doit
    pas tourner sans geste de l'utilisateur ;
  - et, tant que la configuration exécutable n'est pas approuvée, `-c <clé>=` qui neutralise chaque clé relevée :
    filtres vidés avec `filter.<n>.required=false`, `core.sshCommand=ssh`.

  Décision — pourquoi : personne n'a demandé ces commandes ; c'est l'anti-objectif J3 « script de dépôt exécuté sans
  approbation » appliqué à git.
- **Gestes de l'utilisateur** (commit, push, pull, checkout, rebase…). Les crochets tournent comme dans le terminal
  (pas de `--no-verify`, comme Orca). Décision : aucune approbation pour les crochets — pourquoi : husky et
  lint-staged font partie du travail du propriétaire ; `git commit` dans son terminal les lancerait aussi ; et
  approuver chaque changement d'un fichier `.husky/` serait du bruit. Une configuration exécutable non approuvée
  demande, elle, une approbation au premier geste. Le dialogue « Configuration locale qui lance des commandes » montre
  chaque clé avec sa valeur exacte. L'approbation est l'empreinte SHA-256 des couples clé=valeur, gardée par
  `HookTrust` de J3c avec `kind = "git-config"` et `file = ".git/config"` (table `hook_trust`, sans migration ;
  `git-config` s'ajoute à la liste `KINDS` de `trust.rs`).
  « Toujours pour ce projet » vaut comme en J3c. Le panneau Modifications porte le bandeau tant que ce n'est pas
  approuvé.
- **Transports** : `GIT_ALLOW_PROTOCOL=https:http:ssh:git:file` (J3 `TRANSPORTS`) s'étend à fetch, pull et push.
  Décision — pourquoi : `insteadOf` dans une configuration locale pourrait mener vers `ext::`. *Coût* : un assistant
  de distant exotique (`codecommit::`, `hg::`) est refusé, avec le message `protocol_blocked`.
- **Masquage**. `redact` sort de `clone.rs` vers `projects/redact.rs`, partagé par git, `gh` et `glab`, sans changer
  son comportement. Il gagne les motifs de jetons :
  - `gh[pousr]_[A-Za-z0-9]{20,}`, `github_pat_[A-Za-z0-9_]{20,}`, `glpat-[A-Za-z0-9_-]{20,}` ;
  - `Bearer \S+`, `Authorization: \S+( \S+)?`, `PRIVATE-TOKEN: \S+`.

  Tout texte venu d'un processus externe passe par `redact` avant `tracing`, `OperationProgress` ou une erreur. Un test
  sème un faux jeton dans le stderr d'un faux `gh` et vérifie qu'il n'apparaît ni dans les journaux ni dans les
  messages (§6).
- **Propriété douteuse** : `dubious_ownership` rendu tel quel (J3) ; Nyris ne pose jamais `safe.directory` (Orca non
  plus).

### 5.3 Statut, veille et récupération

- **Commande** : `git status --porcelain=v2 -z --branch --show-stash -unormal`. Les dossiers non suivis restent
  repliés, et un dossier est déplié à la demande dans l'arbre. Plafond de 1 000 entrées (Orca :
  `DEFAULT_GIT_STATUS_LIMIT`). Au-delà, bandeau « Trop de changements (N) » et relecture automatique suspendue jusqu'au
  prochain geste. L'avance et le retard viennent de `# branch.ab` ; l'opération en cours de `MERGE_HEAD`,
  `CHERRY_PICK_HEAD`, `REVERT_HEAD`, `rebase-merge/`, `rebase-apply/` (Orca : `git-conflict-operation.ts:34-53`) ; le
  type de chaque conflit des masques DD, AU, UD, UA, DU, AA, UU.
- **Veille**. On garde J3 (`<common>` non récursif, `<common>/worktrees` récursif, anti-rebond 300 ms) et on y ajoute :
  - `<common>/refs` récursif, `packed-refs` et `FETCH_HEAD` ;
  - pour chaque espace, `index`, `HEAD`, `MERGE_HEAD` et `REBASE_*` (dans `<common>` pour le principal, dans
    `<common>/worktrees/<nom>/` pour les autres, déjà couverts).

  `concerned()` range chaque chemin en `status`, `refs` ou `worktrees`.
- **Arbre de travail**. Sous macOS et Windows, il est surveillé récursivement : FSEvents et `ReadDirectoryChangesW`
  ne prennent qu'une poignée par racine. On le fait pour chaque espace qui a un terminal vivant ou qui est montré
  (fenêtre, onglet de diff ou de graphe). Sous Linux, seulement pour les espaces montrés. Pourquoi : inotify prend une
  surveillance par dossier, et `node_modules` en épuise la limite. Les autres espaces sont relus toutes les 2 min s'ils
  ont un terminal vivant, sinon toutes les 15 min. « Montré » vient de la requête `GitWatch`, que chaque connexion
  envoie avec l'ensemble de ses espaces visibles ; un client qui part libère le sien.
- **Cadence** (Orca : `use-worktree-git-status-observation.ts:42-51`) :
  - anti-rebond de 125 ms sur les événements de l'arbre ;
  - au moins 3 s entre deux relectures d'un même espace ;
  - relecture de sûreté toutes les 60 s pour un espace montré ;
  - recul jusqu'à 5 min quand une relecture dure plus de 2 s.
- **Diffusion**. Décision : le statut détaillé ne va pas dans `ProjectSnapshot` — pourquoi : J3 relit tout
  l'instantané à chaque `ProjectsChanged`, et un agent qui écrit cent fichiers le ferait relire cent fois.
  - L'événement `GitChanged { workspace_id, checkout_id, kinds }` (`kinds` : `status`, `refs`, `review`, `checks`) dit
    quoi relire. Le panneau relit par `GitStatusGet`, le graphe se recalcule sur `refs`.
  - L'instantané porte un **résumé lent** par espace : `Workspace.git` (champ 34), c'est-à-dire branche amont, avance,
    retard, sale ou propre, conflits oui ou non, opération en cours. Il n'est republié par `ProjectsChanged` que s'il
    change, au plus une fois par 2 s.
- **Récupération périodique**. Décision : `fetch --prune` de chaque emplacement qui a un espace montré, toutes les
  10 min tant qu'une fenêtre est visible, dans la file `background`, crochets coupés. Réglage `git.auto_fetch_min`
  (10 par défaut, 0 = jamais). Pourquoi : l'avance, le retard et le graphe mentent sans elle ; GitKraken le fait à la
  minute, ce qui est trop pour 20 dépôts. Le bouton Récupérer reste immédiat. Hors ligne, l'échec est silencieux
  jusqu'au prochain essai.

### 5.4 Données (migrations)

**`0009_git.sql`** (J5a) pose aussi les tables de J5b et J5e. Pourquoi : deux plans parallèles ne doivent jamais
porter chacun une migration, sinon l'ordre d'application dépend de l'ordre des fusions.

| Table | Colonnes |
|---|---|
| `git_undo` | `id` INTEGER PK, `workspace_id`, `op` (`commit`, `amend`, `checkout`, `branch_create`, …), `label` (texte affiché), `refs_json` (`[{ref, before, after}]`), `head_before`, `head_after`, `safety` (sha d'un `stash create`, ou dossier de fichiers non suivis mis de côté), `created_at` ; 20 lignes gardées par espace |
| `review_notes` | `id` (UUIDv7), `workspace_id`, `path`, `side` (`old`/`new`), `line_start`, `line_end` (0 = fichier entier, Orca), `body`, `source` (`diff`), `state` (`open`, `sent`, `resolved`), `created_at`, `updated_at`, `sent_at?` |
| `daemon_settings` | `key` PK, `json` : `cleanup` (§5.18), `forge.refresh` (§5.13) ; réglages qui doivent vivre app fermée |
| `workspace_space` | `workspace_id` PK, `bytes`, `reclaimable_bytes`, `scanned_at` |

**`0010_forge.sql`** (J5d) :

| Table | Colonnes |
|---|---|
| `review_cache` | `provider`, `host`, `repo`, `number`, `head_branch`, `head_sha`, `summary_json`, `etag?`, `fetched_at`, PK (`provider`, `host`, `repo`, `number`) |
| `workspaces` | `+ linked_review TEXT` (`github:<n>` / `gitlab:<iid>`, autorité sur la recherche par branche, comme Orca), `+ linked_issue TEXT` |

Les liens d'Orca importés en J3 (`linkedIssue`, `linkedGitLabIssue`, `linkedPR` gardés dans `extra_json`) sont
recopiés dans ces colonnes au premier démarrage J5d, par le démon et non en SQL : la promesse de J3 §5.2 (« repris sans
réimport ») est tenue.

Aucun jeton, aucun corps de journal de CI en base (§4). Le cache de revue ne garde que des résumés publics du dépôt,
pour afficher hors ligne un état daté.

### 5.5 Protocole

Noms indicatifs, que le constructeur peut changer (architecture §20). Les numéros sont arrêtés et répartis par plan
pour que les voies parallèles du §7 ne se croisent pas. `Empty ok` (réponse 3) sert pour toute requête sans
contenu ; les opérations longues rendent `OperationStarted` (réponse 16).

| Plan | `Request` | `Response` | `Event` | Champs |
|---|---|---|---|---|
| J5a (`git.v1`) | 47 `GitWatch { workspace_ids }`, 48 `GitStatusGet`, 49 `GitStage { paths, patch, unstage }`, 50 `GitDiscard { paths, patch }`, 51 `GitCommit { message, amend, then }` (`then` : rien, push, sync), 52 `GitRemoteOp { kind, remote, force }` (fetch, pull, push, publish, sync, fast_forward), 53 `GitRefOp { kind, … }` (checkout, branche créer / renommer / supprimer, tag, stash push / apply / pop / drop, reset soft / mixed / hard / keep, merge, rebase, cherry-pick, revert, continue, abort, skip), 54 `GitUndo { workspace_id, dry_run }`, 55–57 réservés | 23 `GitStatus`, 24 `UndoPlan` | 12 `GitChanged` | `Workspace.git` 34 (`GitSummary`), `Checkout.config_risk` 12 (`ConfigRisk { keys, approved, hash }`), `WorkspaceUpdate.base_ref` 11 |
| J5b (`git.v1`) | 58 `GitDiffList { source }`, 59 `GitDiffFile { source, path, old_path, context, whole_file, ignore_whitespace }`, 60 `GitBlobGet { checkout, rev_or_stage, path, max_bytes }`, 61 `ReviewNoteList`, 62 `ReviewNoteSet { note, delete }`, 63 `GitConflictGet { path }`, 64 `GitConflictResolve { path, content, take, mark_resolved }` | 25 `DiffSummary`, 26 `DiffPatch`, 27 `Blob`, 28 `ReviewNotes`, 29 `Conflict` | — | — |
| J5c (`git.v1`) | 65 `GitGraphOpen { checkout_id, filter }`, 66 `GitGraphRows { graph_id, from, count }`, 67 `GitGraphSearch { graph_id, query, kind }`, 68 `GitCommitGet { checkout_id, sha }`, 69 `GitMergePreview { checkout_id, ours, theirs }` | 30 `GraphInfo`, 31 `GraphRows`, 32 `GraphMatches`, 33 `CommitDetail`, 34 `MergePreview` | — | — |
| J5d (`forge.v1`) | 70 `ForgeStatus`, 71 `ReviewGet { workspace_id | repo + number }`, 72 `ReviewAction { kind, … }` (commenter, répondre, résoudre un fil, modifier titre et corps, relecteurs, prête, approuver, demander des changements, fusionner, fusion automatique, fermer, rouvrir, relancer les vérifications en échec), 73 `ReviewCreate { workspace_id, title, body, base, draft, dry_run }`, 74 `ChecksGet`, 75 `CheckLogGet { check_id, tail_lines }`, 76 `WorkItemSearch { project_id, query, kinds }`, 77 `ForgeRefresh { workspace_id }` | 35 `ForgeState`, 36 `Review`, 37 `ReviewDraft`, 38 `Checks`, 39 `CheckLog`, 40 `WorkItems` | — | `Workspace.review` 35, `.issue` 36, `.linked_review` 37, `.linked_issue` 38 ; `Project.forge` 13 (`ForgeRef { provider, host, repo }`) ; `WorkspaceUpdate.linked_review` 12, `.linked_issue` 13 ; `WorkspaceCreate.from_review` 11, `.from_issue` 12 |
| J5e (`workspace.upkeep.v1`) | 78 `PortsList`, 79 `PortKill { pid, start }`, 80 `SpaceScan`, 81 `SpaceReportGet`, 82 `CleanupPolicySet`, 83 `CleanupPreview`, 84 `CleanupRun` | 41 `Ports`, 42 `SpaceReport`, 43 `CleanupPlan` | 13 `PortsChanged` | `Workspace.ports` 39, `.disk_bytes` 40 |

- Les écritures passent par la `WriteGate` de J3 (refus `db` démon arrêté) et par `mutates()`.
- **Codes d'erreur stables** : `git_too_old`, `stale_diff` (le bloc à indexer ne correspond plus au fichier),
  `config_approval_required`, `protocol_blocked`, `nothing_to_undo`, `undo_stale` (l'historique a bougé depuis
  l'opération), `dirty_worktree` (J3), `conflicts`, `rejected_non_fast_forward`, `hook_failed`, `signing_failed`,
  `forge_cli_missing`, `forge_unauthenticated`, `forge_offline`, `forge_rate_limited`, `too_large`.
- **`GitStatus`** : branche, amont, avance et retard, opération en cours, entrées (chemin, ancien chemin, X et Y,
  type de conflit, sous-module), troncature à 1 000, `revision`.
- **`DiffSummary`** : fichiers (statut, chemins, `+`/`−` de `--numstat`, binaire, taille de chaque côté, sous-module),
  totaux, `truncated`. **`DiffPatch`** : texte du patch d'un fichier (UTF-8, ou décodé et marqué, §5.7), ou
  `too_large { bytes, lines }`, ou `binary { old_size, new_size, image }`. Plafond de 8 Mio par patch : la moitié d'une
  trame.
- **`GraphRows`** : par ligne, le sha (20 octets), les indices des parents, le sujet, l'auteur, la date, les
  références (indices dans la table de `GraphInfo`), le couloir du nœud, sa couleur, et les segments de la ligne
  (couloir d'entrée, couloir de sortie, couleur), compactés en octets. Une page de 300 lignes fait environ 45 Kio.

### 5.6 Barre de droite et panneau Modifications

**Barre de droite** (Orca : `right-sidebar/`, `right-sidebar-width.ts`) :
- **Forme.** Une par fenêtre complète, absente des fenêtres d'onglets. Une bande d'icônes de 40 px au bord droit,
  avec les panneaux **Modifications**, **Revue** et **Ports**, dans cet ordre. Ils se réordonnent et se masquent par
  clic droit, comme les éléments de la barre d'état de J4.
- **Panneaux absents.** Décision : aucune entrée pour l'explorateur (J9), le coffre de sessions (J6) ou les plugins
  (J8) — pourquoi : pas de bouton mort (J4).
- **Taille.** Fermée par défaut. Largeur 320 px, minimum 220 px. Le maximum est la largeur de la fenêtre moins 320 px
  et moins la barre de gauche (Orca : 280 par défaut, 350 à l'hydratation ; 320 tient l'arbre et les boutons du
  commit à notre densité de 13 px).
- **Persistance.** Ouverture, panneau et largeur vont dans l'entrée de la fenêtre d'`ui.windows` (J4c), clé
  `right: {open, panel, width}`.
- **Région F6** ajoutée : Barre de gauche → Onglets → Zone → **Barre de droite** → Barre d'état.
- **Espace suivi.** Le panneau suit l'espace de la fenêtre. Un panneau Modifications ouvert compte comme espace
  « montré » pour `GitWatch`.

**Modifications** (Orca : `right-sidebar/source-control`, `source-control/`) :

```
┌ main ↑2 ↓1 · origin/main          [Récupérer] [⋯] ┐   branche, avance/retard, amont ; ◆ HEAD détachée
│ Base : origin/main ▾        (changer la base)       │
│ ┌ Message du commit (⌘↩ pour valider) ──────────┐  │
│ └───────────────────────────────────────────────┘  │
│ [Valider ▾]  ☐ Modifier le dernier commit          │   ▾ : Valider et pousser, Valider et synchroniser
│ ▸ Conflits (2)                                      │
│ ▾ Indexés (3)                       [−]            │
│ ▾ Modifiés (7)                      [+] [↶]        │
│ ▸ Non suivis (2)                    [+]            │
│ [Pousser ↑2]  [Tirer ↓1]   ⧉ Arbre / Liste         │
└─────────────────────────────────────────────────────┘
```

- **Sections** :
  - Conflits, Indexés, Modifiés, Non suivis ;
  - lettre d'état en texte et en couleur (M, A, D, R, C, U, T, ?) ;
  - vue arbre ou liste (réglage `scm.view`, arbre par défaut comme Orca), dossiers compactés ;
  - un fichier renommé montre `ancien → nouveau`.
- **Gestes** :
  - **indexer et désindexer**, par fichier, par dossier (arbre) ou par section : `add` et `reset -q`, par
    `--pathspec-from-file=- --pathspec-file-nul` au-delà de 50 chemins (Orca) ;
  - **par bloc**, depuis le diff (§5.7) : `apply --cached --recount` d'un patch que le démon construit depuis le diff
    qu'il a servi. Le démon refuse en `stale_diff` si l'identifiant du blob a changé depuis. Le staging par ligne est
    reporté (§2) ;
  - **abandonner**, par fichier, par bloc ou par section, toujours confirmé (« 3 fichiers, changements perdus — on
    peut annuler ») et toujours annulable :
    - fichiers suivis : un `git stash create` (commit hors de toute référence) est pris avant `restore`, et son sha est
      inscrit au journal ;
    - fichiers non suivis : ils sont déplacés dans `<données>/discarded/<horodatage>/`, gardés 7 jours ;
  - double-clic ou Entrée sur un fichier : onglet de diff (source selon la section) ; Alt-Entrée : ouvrir le fichier
    dans l'éditeur du système (l'éditeur interne arrive en J9).
- **Valider** :
  - **Champ.** `Editor` de gpui-component, multiligne, sans coloration. Il est prérempli par `commit.template`. Une règle
    discrète marque 72 caractères sur la première ligne, sans jamais bloquer.
  - **Commandes.** `git commit -F -` (message par stdin, jamais en argument), dans la file `interactive`, en opération
    longue : la sortie des crochets s'affiche en direct. Pour finir une fusion : `commit --no-edit --cleanup=strip`
    (Orca). Valider est refusé pendant un `git am` (Orca).
  - **Modifier le dernier commit** (Orca n'en a pas ; la ligne du backlog le demande). La case recharge le dernier
    message. Si ce commit est déjà dans l'amont : « Déjà poussé : il faudra forcer », sans blocage.
  - **Signature.** Elle suit la configuration (`commit.gpgsign`, `gpg.format=ssh`), comme Orca. Un échec rend
    `signing_failed` avec le stderr masqué.
  - **Raccourci et nom d'utilisateur.** ⌘↩ (Ctrl-Entrée ailleurs) valide depuis le champ. Le « nom d'utilisateur git
    par hôte » est le `git_username` d'emplacement de J3, préfixe de branche ; J5 ne fait que l'afficher.
- **Pousser, tirer, synchroniser** :
  - Pousser publie la branche (`--set-upstream`) si elle n'a pas d'amont ; le propriétaire a `push.autoSetupRemote`.
  - « Forcer » est dans ▾, toujours confirmé, et vaut `--force-with-lease --force-if-includes` (§5.2).
  - « Synchroniser » = tirer puis pousser.
  - Un refus non-avance-rapide propose « Tirer puis pousser ».
- **Badges et base** :
  - **HEAD détachée** (Orca : `DetachedHeadBadge.tsx`) : badge « Détachée à a1b2c3d », avec l'action « Créer une
    branche ici ».
  - **Choix de la base** (Orca : `BaseRefPicker.tsx`) : sélecteur alimenté par `RefSearch` (J3c). Il écrit
    `WorkspaceUpdate.base_ref` (champ 11) et sert à la source `branch` et à la base par défaut des PR.
- **Opération en cours** (fusion, rebase, cherry-pick, revert). Un bandeau « Rebase en cours (3/7) — 2 conflits »
  porte Continuer, Passer et Abandonner. Chaque fichier en conflit ouvre la vue à 3 volets (§5.9).
- **Configuration exécutable non approuvée** : bandeau (§5.2) avec « Voir » et « Faire confiance ».
- **Barre d'état** : élément « Branche » (`main ↑2 ↓1`, ou la pastille d'opération en cours). Un clic ouvre
  Modifications.
- **États vides** : « Aucun changement » avec la date de la dernière récupération ; « Pas un dépôt git » pour un espace
  dossier, le panneau proposant alors `git init` (ProjectCreate de J3) ; « Trop de changements (N) » (§5.3).

### 5.7 Diff en onglet

- **Vue typée `diff`** (feuille `view` de J4b, `view_slot.rs` gagne une fabrique par sorte) :
  `{"view": "diff", "id": "v-…", "workspace": "<id>", "source": {…}, "path"?: "…", "mode": "unified" | "split",
  "wrap": false, "ws": true, "collapse": true}`. Sans `path`, c'est un **diff combiné** : tous les fichiers de la
  source dans une liste virtualisée, comme le « combined diff » d'Orca. L'onglet se restaure, se scinde et s'arrache
  comme tout onglet de J4. Son titre est « Δ <fichier> » ou « Δ <source> (N fichiers) ».
- **Rendu** par la vue `diff` de gpui-component, en lecture seule et virtualisée. Le patch vient du démon, analysé par
  `DiffParseOptions`, avec :
  - en-têtes collants, indicateur `+`/`−` dans la gouttière (l'état ne passe jamais par la seule couleur) ;
  - mots changés (`DiffInlineUnit::Word`, au-dessus de 25 % de similarité, valeur du kit) ;
  - replis des parties inchangées, avec 3 lignes de contexte.
- **Réglages.** Décision : vue unifiée, retour à la ligne coupé, replis actifs, espaces **montrés** — pourquoi : les
  défauts d'Orca, sauf les espaces. Orca les ignore en fin de ligne, mais un patch qui ignore des espaces ne
  s'applique pas, et l'indexation par bloc (§5.6) en a besoin. « Ignorer les espaces » (`-w`) reste un bouton, qui
  désactive l'indexation par bloc tant qu'il est actif.
- **Contexte au-delà des blocs** : « Afficher tout le fichier » redemande le patch avec `whole_file` (`-U` égal au
  nombre de lignes), dans le budget ci-dessous.
- **Budgets** (Orca : `large-diff-render-limit.ts`, `git-show-max-bytes.ts`, `combined-diff-on-demand-load.ts`) :

  | Seuil | Effet |
  |---|---|
  | Ligne > 1 000 caractères | ni coloration ni mots changés sur cette ligne (défauts de gpui-component) |
  | Fichier > 10 000 lignes changées | dans le diff combiné : replié, « Charger (12 400 lignes) » |
  | Patch > 8 Mio | `too_large` : « Trop volumineux pour l'affichage (23 Mio) », boutons « Ouvrir dans l'éditeur du système » et « Copier la commande git diff » |
  | > 120 000 lignes d'un côté ou > 6 M caractères | même message (plafond de rendu d'Orca) |
  | Blob > 10 Mio | non lu, `too_large` (Orca : `MAX_GIT_SHOW_BYTES`) |
  | Diff combiné | 6 premiers fichiers chargés à l'ouverture, les suivants à l'approche du défilement (surbalayage de 5), 30 s par fichier au plus |
  | Liste de `DiffSummary` | 5 000 fichiers ; au-delà, `truncated` et bandeau |

- **Binaires** : un NUL dans les 8 192 premiers octets (Orca), ou le `Binary files differ` de git. Le fichier montre
  ses tailles avant et après.
- **Images** (png, jpeg, gif, webp, bmp, ico, svg ; ≤ 10 Mio de chaque côté, lues par `GitBlobGet`) : « Avant » et
  « Après » côte à côte, ou empilées en mode unifié, avec dimensions et taille (Orca : `ImageDiffViewer.tsx`, sans
  balayage ni pelure d'oignon). L'aperçu HTML va au navigateur intégré, J12.
- **Encodages.** Git convertit déjà selon `working-tree-encoding`. Nyris décode l'UTF-8 et repère les BOM UTF-16 et
  UTF-32. Un fichier qui n'est pas de l'UTF-8 valide est lu en windows-1252 (`encoding_rs`), avec la note « Encodage
  supposé : windows-1252 ». La détection fine (chardet d'Orca, une vingtaine de pages de code) et le choix manuel vont
  en J9, avec l'éditeur.
- **Coloration** par le surligneur tree-sitter de gpui-kit, pour les 13 langues du §3 ; une autre extension est
  affichée sans coloration. Décision : la coloration dès J5 plutôt qu'en J9 — pourquoi : le propriétaire relit chaque
  jour du code d'agent, et un diff sans coloration est en dessous d'Orca. *Coût* : une compilation C de plus à la
  première construction ; J9 ajoute les autres langues.
- **Navigation** : F7 et Maj-F7 vont au bloc suivant et précédent (Orca), en passant au fichier suivant dans le diff
  combiné. Une liste des fichiers repliable (arbre) sert dans le diff combiné.
- **Actions de bloc** (sources `unstaged` et `staged`) : boutons au survol de l'en-tête de bloc, et au clavier sur le
  bloc courant. Les libellés sont « Indexer le bloc », « Retirer de l'index » et « Abandonner le bloc » (confirmé,
  annulable).
- **Ouvrir les modifications en onglets** (Orca `orca file open-changed`) : la commande ouvre un onglet de diff par
  fichier modifié de l'espace, avec confirmation au-delà de 20. La CLI `nyris file open-changed` va en J8.
- **Fraîcheur** : un onglet de diff d'une source vivante (`unstaged`, `staged`, `head`, `branch`) se relit sur
  `GitChanged{status}` et garde sa position de défilement sur la ligne visible.

### 5.8 Notes de revue et envoi au terminal

- **Note** (Orca : `diff-comments/`, `diff-comments-format.ts:8-40`). Elle porte un fichier, un côté, un intervalle de
  lignes (0 = tout le fichier), un texte et un état : ouverte, envoyée ou résolue. Elle est gardée par le démon
  (`review_notes`) et survit donc au redémarrage et à un autre client.
- **Saisie et affichage** :
  - ⌘⇧A (Ctrl-Maj-A ailleurs) dans un diff note la ligne ou la sélection de lignes, comme Orca ;
  - le « + » de la gouttière (`on_add_annotation` de gpui-component) fait de même ;
  - la note s'affiche en annotation sous sa ligne (`annotations`), avec un marqueur de gouttière ;
  - modifier, supprimer et résoudre se font sur la note ;
  - les réponses (d'un agent) passent par la CLI, en J8.
- **Étagère** : en tête du diff, « 4 notes ouvertes » avec « Tout envoyer », « Copier » et « Tout résoudre ».
- **Envoi**. Décision : J5 envoie le lot **au terminal choisi de l'espace**, par collage encadré
  (`bracketed paste`, `paste_bytes` de J2c1), **sans Entrée** — pourquoi : n'importe quel agent en CLI (claude,
  codex…) qui tourne dans ce terminal le reçoit comme une invite à valider, sans attendre le catalogue d'agents de J6 ;
  l'utilisateur relit avant d'envoyer.
  - **Cible** : le dernier terminal actif de l'espace. S'il y en a plusieurs, un menu liste leurs titres (« claude »,
    « Terminal 2 »).
  - **Format, celui d'Orca** : `File: <chemin>` puis `Line: N` ou `Lines: a-b` ou `Scope: file`, puis
    `User comment: "<texte échappé>"`, les notes séparées par une ligne vide. La fonction pure vit dans
    `nyris-runtime`, partagée avec la CLI de J8.
  - **Texte non sûr.** Un journal de CI d'une PR de fork, un bloc de conflit ou une note peuvent contenir des
    séquences d'échappement. Décision : tout envoi passe par `paste_bytes` (J2c1), qui retire déjà les marqueurs
    `ESC[200~` et `ESC[201~`, l'échappement et les autres contrôles C0, et change les fins de ligne en `\r` à
    l'intérieur du collage. L'envoi n'a lieu que si le terminal cible a le collage encadré actif (mode 2004 de
    l'émulateur) ; sinon il est refusé avec « Ce programme n'accepte pas le collage encadré : texte copié dans le
    presse-papiers » — pourquoi : sans mode 2004, chaque fin de ligne validerait une commande. Un test envoie un
    journal contenant `\e[201~rm -rf x\n` et vérifie qu'il arrive inerte, dans un seul collage.
  - **Après l'envoi** : les notes passent à « envoyée ».
  - **J6** ajoutera la cible « agent » (choisir un agent, suivre la livraison).
- Aucune note n'est envoyée sur le réseau.

### 5.9 Conflits à 3 volets

```
┌ Nôtre (HEAD · main) ─────────┬ Leur (feature/x) ─────────────┐
│ … lecture seule, alignés …   │ … lecture seule …             │
├ Résultat (src/app.rs) ── conflit 2/5 ── [Nôtre] [Leur] [Les deux] [Base] ┤
│ … éditable, marqueurs surlignés …                                         │
└ [Marquer résolu]  [Ouvrir dans l'éditeur du système]  F7 / ⇧F7 ───────────┘
```

- **Vue typée `conflict`** (`{"view": "conflict", "workspace", "path"}`), ouverte depuis Modifications, le bandeau
  d'opération ou le graphe.
- **Contenu** :
  - les volets du haut montrent les étages `:2:` (nôtre) et `:3:` (leur), lus par `GitConflictGet` (`cat-file`) ;
  - le résultat est le fichier du worktree avec ses marqueurs, édité dans l'`Editor` de gpui-component ;
  - les blocs viennent de `DiffConflict::parse_conflicts`, base `|||||||` comprise : Nyris pose
    `-c merge.conflictStyle=diff3` sur les fusions, rebases, cherry-picks et reverts qu'il lance, sans toucher la
    configuration de l'utilisateur.
- **Boutons par bloc** : Nôtre, Leur, Les deux (nôtre puis leur), Base. Le défilement des trois volets est lié par
  bloc.
- **Écrire.** « Marquer résolu » écrit le résultat par `GitConflictResolve` (le démon écrit le fichier, puis
  `git add`). Il est refusé s'il reste un marqueur `<<<<<<<`, `=======` ou `>>>>>>>` en début de ligne, avec
  « Marquer quand même » pour un fichier qui en contient légitimement.
- **Conflits sans texte** :
  - suppression d'un côté (UD, DU) : « Garder le fichier » ou « Le supprimer » ;
  - ajout des deux côtés (AA) : traité comme un texte ;
  - binaire : « Garder le nôtre » ou « Garder le leur » (`checkout --ours|--theirs`, puis `add`).
- **Budget.** Trois volets jusqu'à 2 Mio et 20 000 lignes. Au-delà, la vue n'a qu'un volet, le fichier à marqueurs,
  avec « Ouvrir dans l'éditeur du système ».
- **Fin d'opération** : quand le dernier conflit est résolu, le bandeau propose Continuer.
- Les invites d'Orca pour faire résoudre un conflit par un agent vont en J6 ; en J5, « Envoyer au terminal » colle le
  chemin et les blocs, comme les notes (§5.8).

### 5.10 Graphe git

- **Vue typée `graph`** (`{"view": "graph", "checkout": "<id>", "filter": {…}, "selected"?: "<sha>"}`), un onglet
  par emplacement. Ouverte par ⌘⇧H, la palette, ⌘J ou le menu ⋯ de Modifications.

  ```
  ┌ [Rechercher ⌘F] [Branches ▾] [Auteurs ▾] [☐ Distants ☐ Tags ☐ Premier parent]  153 293 commits ┐
  │ ●─┐   main  origin/main  #412   Corrige la reprise du flottant     A. Auteur   il y a 2 h       │
  │ │ ●   ◆ espace lagon            Ajoute le panneau Modifications     B. Autre    hier            │
  │ ●─┘                             Fusion de feature/x                  …                            │
  ├──────────────── détail du commit sélectionné (redimensionnable) ──────────────────────────────┤
  │ a1b2c3d · parents · auteur, committeur, dates · message · fichiers (+/−) → diff intégré           │
  └────────────────────────────────────────────────────────────────────────────────────────────────┘
  ```
- **Données** (démon, §4 A) :
  - **Commande.** `GitGraphOpen` lance un seul flux, dans la file `background` :
    `git log -z --topo-order --no-color --no-show-signature --encoding=UTF-8 --format=%H%x1f%P%x1f%aN%x1f%aE%x1f%at%x1f%ct%x1f%D%x1f%s`
    sur `--branches --remotes --tags HEAD`, avec les filtres. Pas de `--skip` : Orca pagine par `--skip`, ce qui
    reparcourt l'historique à chaque page.
  - **Analyse.** Le flux est lu et la disposition calculée au fil de l'eau, par tranches de 2 000 commits.
    `GraphInfo` rend tout de suite `graph_id`, la table des références et le nombre de lignes déjà prêtes. Il est
    republié tous les 10 000 commits jusqu'à `complete`.
  - **Corps du message** : lu à la demande par `GitCommitGet` (`%B` et `--numstat`), jamais dans le flux.
  - **Stashes** : `git stash list --format=%H%x1f%P%x1f%gd%x1f%s`. Chaque stash devient un nœud sur un couloir à part,
    relié à son commit de base (GitKraken).
  - **Worktrees** : la liste de J3. Chaque HEAD d'espace porte le badge « ◆ espace <nom> » ; un clic active l'espace.
  - **PR** (J5d) : badge `#412` (GitHub) ou `!45` (GitLab) à côté de la branche de tête, coloré par état.
  - **Commit-graph absent** : `--topo-order` doit alors tout parcourir avant la première ligne. Une barre de progression
    s'affiche avec « Accélérer le graphe » : `git commit-graph write --reachable --changed-paths`, lancé par
    l'utilisateur et jamais d'office, parce que c'est une écriture dans `.git`.
- **Disposition des couloirs.** C'est la famille de VS Code, comme Orca (`git-history-graph.ts:116-192`). La
  frontière est une liste ordonnée des sha attendus.
  1. Une ligne prend le couloir le plus à gauche qui l'attend. Les autres couloirs qui l'attendaient convergent vers
     elle et se ferment. Si aucun ne l'attend, elle prend le couloir libre le plus à gauche.
  2. Le premier parent hérite du couloir.
  3. Chaque parent suivant déjà attendu reçoit une arête vers son couloir ; sinon il ouvre un couloir libre à droite.
  4. Les couloirs libérés sont réutilisés.

  Décision : la compaction s'ajoute à Orca — pourquoi : sans elle, un dépôt à longues branches dérive vers la droite.
  La couleur est fixée à l'ouverture du couloir : HEAD prend l'ambre réservé, et les autres tournent sur 8 tons (§5.20).
  Coût : O(lignes × couloirs). On stocke par ligne le couloir du nœud et ses segments (u16), en Vec compact.
- **Pagination.** L'app demande `GitGraphRows` par pages de 300 lignes autour de la zone visible, en garde 5 000 en
  mémoire (LRU), et préfetche une page au-dessus et une page en dessous. Une ligne pas encore reçue se peint en
  squelette pendant une image au plus (budget §5.21).
- **Rendu** :
  - `uniform_list` de gpui (hauteur fixe 26 px, densité J1), qui ne construit que les lignes visibles ;
  - le dessin de chaque ligne se limite à ses propres segments ;
  - Décision : traits verticaux en quads de 2 px, courbes de changement de couloir en chemins (rayon 5), nœuds en
    disques de rayon 4, fusions en anneaux — pourquoi : les quads coûtent presque rien, et seuls les changements de
    couloir demandent un tracé ;
  - colonne du graphe redimensionnable, défilement horizontal au-delà de 24 couloirs.
- **Colonnes** : graphe, références (étiquettes à icône, §5.20), sujet, auteur, date relative (absolue au survol), sha
  court. Les étiquettes en trop se replient en « +3 ».
- **Recherche** (⌘F dans le graphe). Le démon cherche sur les lignes chargées (sujet, sha, auteur ; casse ignorée) et
  rend les indices. Entrée et Maj-Entrée vont au suivant et au précédent. « Chercher dans le code (-S) » lance
  `log -S` en opération longue, annulable.
- **Filtres** : branches (sélection multiple), auteurs, distants, tags, premier parent (`--first-parent`), ordre
  (`--date-order` en option). Chaque filtre ouvre un nouveau flux et garde le commit sélectionné s'il est encore là.
- **Fraîcheur** : sur `GitChanged{refs}`, le flux est relancé en arrière-plan puis échangé, sans saut : la ligne du
  sha visible en haut reste en haut.
- **Mémoire** : un graphe ouvert coûte au plus 64 Mio au démon pour 150k commits. Il est libéré 5 min après la
  fermeture de son dernier onglet. Un seul flux par emplacement et par filtre, partagé par les onglets.

### 5.11 Actions du graphe

- **Menu contextuel** (clic droit, Maj-F10, touche menu) d'un commit :
  - Extraire (détachée, confirmé ; sur une étiquette de branche : la branche) ;
  - Créer une branche ici, Créer un tag (léger ou annoté) ;
  - Cherry-pick, Revert ;
  - Réinitialiser la branche courante ici › Douce / Mixte / Dure (confirmé ; la dure liste ce qui sera perdu et prend
    un instantané d'annulation) ;
  - Rebaser la branche courante ici, Fusionner dans la branche courante ;
  - **Créer un espace ici** (dialogue de J3c, base = sha) ;
  - Comparer avec la copie de travail ; Copier le sha ; Copier le message.
- **Étiquettes.** Sur une branche : Extraire, Renommer, Supprimer (non fusionnée : confirmation renforcée, J3 ;
  annulable), Pousser, Ouvrir la PR. Sur un stash : Appliquer, Restaurer (pop), Supprimer (annulable), Voir le diff.
- **Où s'exécute l'action.** Une opération qui touche la branche courante s'exécute dans l'espace de l'onglet actif de
  la fenêtre si cet espace est sur l'emplacement du graphe. Une fusion ou un rebase **vers une branche extraite dans un
  autre worktree** s'exécute dans ce worktree, comme le veut git. Une branche extraite nulle part est d'abord extraite
  dans l'espace courant, s'il est propre, après confirmation. Un espace sale refuse en `dirty_worktree`, avec
  « Remiser puis continuer ».
- **Glisser-déposer.** On glisse une étiquette de branche sur un commit ou une autre étiquette ; le glisser suit J4b
  (démarrage à 12 px, jamais `external_drag_payload`).
  - **Au dépôt**, un menu propose « Fusionner <a> dans <b> », « Rebaser <a> sur <b> » ou « Annuler ».
  - **Aperçu.** Le menu montre « Sans conflit » ou « 3 fichiers en conflit probable », calculé par `GitMergePreview`
    (`merge-tree --write-tree` en quarantaine, §5.2, 15 s au plus, Orca).
  - Décision : toujours un menu, jamais d'action immédiate — pourquoi : un glisser accidentel ne doit rien réécrire.
    L'équivalent clavier est dans le menu contextuel.
- **Détail du commit** : sous la liste (ou à droite si la fenêtre est large), redimensionnable. Message complet,
  parents cliquables, auteur et committeur, signature (« Signé » d'après `%G?`, lu avec le détail), fichiers avec +/−.
  Un fichier ouvre un diff intégré (source `commit`) ou, avec Alt-Entrée, un onglet de diff.

### 5.12 Annuler la dernière opération git

- **Journal** (`git_undo`, 20 par espace). Avant chaque écriture lancée depuis Nyris, le démon note HEAD et chaque
  référence touchée (`rev-parse`) ; après, leurs nouvelles valeurs. Les écritures journalisées : commit, modification
  du dernier commit, extraction, branche créée, renommée ou supprimée, tag, réinitialisation, fusion, rebase,
  cherry-pick, revert, stash, abandon, tirer (sa partie locale).
- **Annuler** (⌘Z dans Modifications et le graphe, bouton « Annuler : <libellé> » dans un toast de 8 s après chaque
  opération, commande de palette). `GitUndo { dry_run }` montre d'abord ce qui sera fait :

  | Opération | Annulation |
  |---|---|
  | commit, modification du dernier commit | `reset --soft <avant>` (les changements restent indexés) |
  | fusion, rebase, cherry-pick, revert, tirer, réinitialisation | `reset --keep <avant>` (refuse plutôt que d'écraser un fichier modifié depuis) ; réinitialisation dure : puis `stash apply <instantané>` |
  | extraction | extraire la référence d'avant |
  | branche créée / supprimée / renommée, tag | `branch -D` si elle pointe encore sur `après` ; recréée sur `avant` ; renommée en retour |
  | stash supprimé | `stash store <sha>` |
  | abandon | `stash apply <instantané>` ; fichiers non suivis remis depuis `discarded/` |

- **Déjà poussé.** Si `après` est déjà dans l'amont, le plan le dit (« Ce commit est déjà poussé : l'annuler
  demandera de forcer ») et demande une confirmation.
- **Garde.** L'annulation n'a lieu que si chaque référence vaut encore sa valeur `après`. Sinon `undo_stale`
  (« L'historique a bougé depuis : commit fait dans le terminal ? »). Le reflog sert de recoupement : la dernière
  entrée de `HEAD@{0}` doit être celle de l'opération. Il sert aussi de secours pour retrouver le sha d'une branche
  supprimée hors du journal.
- **Annulation de l'annulation**. Décision : non — pourquoi : c'est une opération journalisée comme une autre ; on
  l'annule à son tour, sans pile de rétablissement.
- **Pas d'annulation** pour un push (le distant appartient à d'autres) ni pour une opération faite dans le terminal.
  Décision : on ne devine pas les opérations du terminal depuis le reflog — pourquoi : un `reset --keep HEAD@{1}`
  deviné peut défaire autre chose que ce que l'utilisateur croit. GitKraken ne le fait pas non plus.
- Les instantanés (`stash create`) ne sont rattachés à aucune référence. `git gc` les élague après
  `gc.pruneExpire` (2 semaines par défaut) ; au-delà, l'annulation d'un abandon échoue avec un message clair.

### 5.13 Hébergeurs : GitHub et GitLab

- **Détection** (Orca : `public-forge-host.ts`, `forge-provider-detection.ts`). L'emplacement prend le distant `origin`,
  sinon le seul distant ; un réglage de projet permet d'en choisir un autre. L'URL est lue en `hôte` et `chemin` ;
  les alias SSH sont résolus par `ssh -G <alias>` (ligne `hostname`).
  - **GitHub** : github.com, `*.ghe.com`, ou un hôte connu de `gh auth status`.
  - **GitLab** : gitlab.com, ou un hôte connu de `glab auth status`. Le chemin peut porter des sous-groupes.
  - **Ordre** : GitLab d'abord (ses sous-groupes ne passent pas pour un dépôt GitHub), puis GitHub.
  - **Cache** : l'inventaire des hôtes est gardé 15 min, un échec 60 s (Orca). Le résultat va dans `Project.forge`
    (champ 13) ; un projet sans hébergeur reconnu n'a pas de panneau Revue (« Aucun hébergeur reconnu pour
    origin »).
- **Transport** (§4 A) : `gh api` (REST), `gh api graphql`, `gh pr …`, `gh run rerun --failed` ; `glab api`,
  `glab mr …`. Délai 30 s par appel (Orca) ; au plus 4 appels à la fois par hôte (Orca : `github-operation-slots.ts`).
  Les corps (commentaires, description de PR) passent par stdin (`--input -` ou `-F body=@-`), jamais en argument.
  Chaque stderr passe par `redact`.
- **Comptes** : celui qui est actif dans `gh` ou `glab` pour l'hôte. Décision : un seul compte par hôte en J5 —
  pourquoi : le propriétaire n'en a qu'un. Orca sait résoudre `gh auth token --user` pour plusieurs comptes ; cela va
  en J14. Le panneau des hébergeurs (palette « Hébergeurs », réglages en J14) montre `gh` et `glab` (présent ou non,
  version, hôtes connectés). Ses boutons ouvrent un onglet de terminal qui lance `gh auth login` ou `glab auth login`,
  car c'est la CLI qui s'authentifie et range le jeton au trousseau. Si `glab auth status` dit le jeton rangé dans son
  fichier (pas de trousseau, Linux sans Secret Service), le panneau l'indique, sans rien lire de ce fichier.
- **États d'un hôte** : `ok`, `cli_missing`, `unauthenticated`, `offline`, `rate_limited`, `error`.
  - `ForgeStatus` les rend avec le budget.
  - La barre d'état a l'élément « GitHub » ou « GitLab », masqué quand tout va bien. Il est ambre sous 25 % du budget,
    rouge sous 10 % ou hors ligne (seuils d'Orca : `github-rate-limit-display.tsx`).
- **Budget d'API** (Orca : `rate-limit.ts`, `gh-rate-limit-breaker.ts`, `gh-retry-policy.ts`) :
  - **Lecture.** GitHub par `gh api rate_limit`, qui ne coûte rien. Résultat gardé 30 s, débité localement à chaque
    appel. Seaux `core`, `graphql`, `search`. GitLab par les en-têtes `ratelimit-*` de `glab api -i`, gardés 30 s.
  - **Planchers.** Plus d'appel d'arrière-plan sous 50 en `core` ou `graphql`, ni sous 2 en `search`. Un geste de
    l'utilisateur passe jusqu'à 0.
  - **Disjoncteur.** Sur un 403 ou 429 de limite, on n'appelle plus du tout : `search` 70 s, `core` et `graphql`
    5 min, puis une sonde de remise affine.
  - **Réessais.** Après 250 ms puis 1 s ; `Retry-After` est honoré jusqu'à 30 s.
  - **ETag.** Les lectures REST répétées passent `If-None-Match` (`gh api --include`). Un 304 ne coûte rien. 512
    entrées en mémoire au plus.
- **Cadence** (Orca : `review-refresh-policy.ts`, `pr-refresh-pacing.ts`) :
  - **Interroger par dépôt, pas par espace.** Décision : une liste des PR ouvertes par dépôt
    (`repos/o/r/pulls?state=open&per_page=100`, avec ETag ; GitLab
    `projects/:id/merge_requests?state=opened&per_page=100`) relie chaque branche d'espace à sa PR, en exigeant que le dépôt de tête (`head.repo`) soit celui de l'amont de la
    branche, pour qu'une PR de fork au même nom de branche ne soit jamais prise. Puis une requête
    GraphQL par dépôt, avec un alias par PR, ramène l'état des vérifications et la décision de revue. Pourquoi : 20
    dépôts et 50 espaces coûtent ainsi 40 appels par tour au lieu de 100. Une branche sans PR ouverte est cherchée
    parmi les PR fermées ou fusionnées (`pulls?state=closed&head=…`) toutes les 15 min.
  - **Intervalles** :

    | Cas | Espace sélectionné | Autres espaces |
    |---|---|---|
    | PR ouverte | 60 s | 120 s |
    | Pas encore de PR | 60 s | 15 min |
    | PR fusionnée, vérifications en cours | 60 s, puis arrêt | 60 s, puis arrêt |
    | PR fermée | 15 min | 15 min |

    Un dépôt sans espace montré ni terminal vivant n'est pas interrogé.
  - **Bornes** : 10 s de répit entre deux interrogations d'un même dépôt ; au plus 20 lectures d'arrière-plan par
    5 min et par hôte ; 2,5 s d'attente après un push avant de relire.
  - Réglage `forge.refresh` (`daemon_settings`) : `default`, `reduced` (×5), `minimal` (×10) ou `off`, comme Orca.
  - Un clic sur « Rafraîchir » ou `ForgeRefresh` passe outre l'attente, jamais le disjoncteur.
- **Hors ligne.** Un stderr contenant une erreur réseau donne `forge_offline`. Le recul va de 60 s à 15 min, en 4
  doublements au plus (Orca). Les pastilles et la page de PR montrent le dernier état connu de `review_cache`,
  **grisé** et daté (« Vu il y a 2 h — hors ligne »), jamais comme frais (anti-objectif). Git local, diff et graphe ne
  dépendent jamais de l'hébergeur.

### 5.14 Revue : pastilles, panneau, page de PR, vérifications

- **Résumé par espace** (`Workspace.review`, champ 35) : fournisseur, numéro, titre, état (brouillon, ouverte,
  fusionnée, fermée), état des vérifications (aucune, en cours, réussies, en échec), décision de revue, URL et
  `fetched_at`. Il est republié par `ProjectsChanged` quand il change. `Workspace.issue` (36) donne l'issue liée.
- **Cartes** (report J3b) : pastille `#412` ou `!45`, une icône par état (la couleur ne porte jamais seule
  l'information), et un point de vérifications à côté. Au survol : titre, état et vérifications.
- **Panneau Revue** (barre de droite, l'équivalent des « PR Checks » d'Orca) :
  - en-tête : PR de l'espace (titre, état, base ← tête), boutons « Ouvrir la page », « Ouvrir dans le navigateur » et
    « Rafraîchir » ;
  - liste des vérifications : nom, état, durée. Un clic ouvre la fin du journal ;
  - fils de revue non résolus (compte et premiers fils), qui renvoient à la page ;
  - sans PR : bouton « Créer la PR » ;
  - vérifications de GitLab : pipelines et jobs groupés par étape. Le dessin en graphe des pipelines va en J14.
- **Journaux et envoi au terminal** (Orca : `pr-checks-fix-prompt.ts`) :
  - **Fin du journal** : `CheckLogGet` rend les 150 dernières lignes, cherchées dans les 256 derniers Kio, sur un
    téléchargement de 64 Mio au plus (GitHub `actions/jobs/{id}/logs`, GitLab `jobs/:id/trace`). Rien n'est écrit en
    base.
  - **« Envoyer les échecs au terminal »** : les 5 premières vérifications en échec (`failure`, `cancelled`,
    `timed_out`), chacune avec ses 150 dernières lignes masquées par `redact`, collées comme les notes (§5.8).
    L'envoi à un agent choisi va en J6.
  - **« Relancer les échecs »** : `gh run rerun --failed`, ou le retry des jobs GitLab.
- **Page de PR, vue typée `review`** (`{"view": "review", "provider", "host", "repo", "number"}` ; Orca :
  `pull-request-page/`). Le titre de l'onglet est « #412 Titre ». Elle a trois onglets internes, comme Orca :
  - **Conversation** :
    - description en Markdown, modifiable ;
    - commentaires et fils de revue (GraphQL `reviewThreads` paginé, commentaires REST à `per_page=100`) ;
    - répondre, résoudre, commenter avec mentions (`@` propose l'auteur, les participants et les personnes
      assignables, Orca : `mentions/options.ts`) ;
    - relecteurs (`gh pr edit --add-reviewer/--remove-reviewer`) ;
    - « Prête pour la revue », « Approuver » et « Demander des changements » (`gh pr review`) ;
    - **fusionner** (fusion, squash ou rebase, d'après ce que le dépôt permet), **fusion automatique** (GraphQL
      `enablePullRequestAutoMerge` avec `expectedHeadOid`), fermer et rouvrir ;
    - GitLab : `glab mr note`, `glab mr approve`, `glab mr merge --auto-merge`.
  - **Vérifications** : le panneau en grand, avec journaux et relance.
  - **Fichiers** : diff combiné (§5.7), source `review`. Les références de tête et de base sont récupérées dans
    `refs/nyris/pull/<distant>/<n>` (GitLab : `refs/nyris/merge-requests/<distant>/<iid>`), dans l'espace de noms de
    Nyris, sans toucher les branches de l'utilisateur. Les commentaires de revue sur une ligne s'y affichent en
    annotations, et y commenter crée un commentaire de revue (REST `pulls/N/comments`).

  Décision : pas d'onglet Commits — pourquoi : le graphe filtré sur la branche le montre mieux, et Orca n'en a pas.
- **Créer la PR ou la MR** (`ReviewCreate`, opération longue) :
  - **Dialogue** : titre (sujet du premier commit si la branche n'en a qu'un, sinon le nom de la branche), corps,
    base, brouillon.
  - **Corps.** Il vient du premier modèle trouvé, comme Orca (`pull-request-template.ts:5-20`) :
    `.github/pull_request_template.md`, `PULL_REQUEST_TEMPLATE.md` à la racine ou dans `docs/`, ou
    `.gitlab/merge_request_templates/Default.md`. Sinon, la liste des commits.
  - **Base** : la branche du parent de l'espace s'il a une lignée (J3d), c'est-à-dire une **PR empilée** ; sinon la
    base de l'espace ; sinon la branche par défaut.
  - **Publication.** La branche est poussée d'abord si elle n'a pas d'amont. L'issue liée est citée (`Closes #N`) si
    elle existe.
  - **Hors J5.** Le texte rédigé par un agent va en J6. Les piles natives de GitHub (API `stacks`, file de fusion)
    vont en J14 : la lignée de J3 donne déjà la base empilée.

### 5.15 Espaces liés aux PR et aux issues ; palette ⌘J ; icônes

- **Créer un espace depuis une PR, une MR ou une issue** (reporté de J3 §8 ; Orca : `new-workspace/`,
  `smart-workspace-name-field-model.ts`). Le dialogue de J3c gagne les modes **Smart** (toutes les sources mêlées),
  **GitHub** et **GitLab**, à côté de Nom et Branche ; le mode Linear va en J10.
  - **Recherche** : `WorkItemSearch`, après 200 ms sans frappe, 12 résultats (Orca). Un `#123`, un `!45` ou une URL
    collée est reconnu directement.
  - **Depuis une PR du même dépôt** : l'espace extrait la branche de tête, avec son amont, pour que pousser mette à
    jour la PR.
  - **Depuis une PR d'un fork** : branche locale `pr-<n>` créée depuis `refs/nyris/pull/<distant>/<n>`, sans amont,
    et la note « PR d'un fork : pousser demande les droits du fork ».
  - **Depuis une issue** : nom et branche tirés du titre (règles de nommage de J3c). L'issue est liée.
  - **Liens** : `WorkspaceCreate.from_review` (11) et `.from_issue` (12) remplissent `linked_review` et `linked_issue`.
- **`issueCommand`** (clé d'`orca.yaml`, reportée de J3) : modèle de commande pour l'élément lié, avec
  `{{artifact_url}}` et `{{issue}}`, comme Orca (`orca-yaml.mdx`). Une surcharge locale `.orca/issue-command` passe
  avant le YAML. Les valeurs substituées sont validées (URL `https:` de l'hébergeur du projet, numéro entier) puis
  citées pour le shell du terminal, selon la règle de collage de chemin de J2c1 (note du coffre « citation selon le
  shell ») : un titre d'issue n'entre jamais dans la commande.
  - **Lancement.** À la création depuis une issue ou une PR, la commande est écrite dans un nouvel onglet de terminal
    de l'espace, au premier OSC 133 A, comme `defaultTabs` (J4 §5.13). Elle est soumise à la confiance de J3c : elle
    fait partie de l'empreinte du fichier.
  - Décision : en J5, une simple commande de terminal — pourquoi : c'est ce qu'elle est chez Orca, même quand elle
    lance un agent. Le choix d'agent intégré au dialogue va en J6.
- **Lier, délier** : dans « Détails » de l'espace (J3d), « PR liée » et « Issue liée » (`WorkspaceUpdate` 12 et 13).
  Une PR liée a autorité sur la recherche par branche (Orca : `get-pr-for-branch.ts`).
- **Références d'espace** (report J3 §8). Une URL de PR ou d'issue posée dans les liens de l'espace et qui pointe sur
  le dépôt du projet est validée contre l'hébergeur, puis montrée avec son titre et son état. La recherche par URL ou
  par clé va en J8 (`nyris reference`).
- **Palette ⌘J** (report J4 §8 ; Orca : `worktree-palette-evidence.ts:169-203`, `worktree-checks-review-index.ts`) :
  - chaque espace porte en indices `#412 <titre>` (GitHub) ou `!45 <titre>` (GitLab), son issue liée et ses ports.
    Ces indices viennent du cache : taper ne déclenche aucun appel ;
  - sur une saisie `#n`, `!n` ou une URL sans espace correspondant, la ligne « Créer un espace depuis #n » ouvre le
    dialogue dans le bon mode ;
  - actions rapides : « Ouvrir le graphe », « Ouvrir la PR », « Ouvrir les modifications ».
- **Icônes de projet** (report J3 §8). Le sélecteur d'icône de J3d gagne « Avatar GitHub » et « Favicon du site ».
  - **Avatar GitHub** : `https://<hôte>/<owner>.png?size=64`, comme Orca.
  - **Favicon** : `/favicon.ico` du site du champ `homepage` de `package.json`, demandé au site lui-même. Décision :
    pas le relais `google.com/s2/favicons` d'Orca — pourquoi : ne pas dire à Google quels sites le propriétaire
    utilise.
  - **Téléchargement** par l'app, avec le client HTTP déjà dans l'arbre (`reqwest` par gpui-kit-assets ; à confirmer
    en J5d, sinon `gh api` pour l'avatar). L'image est rangée en icône `data:` selon les bornes de J3a (256 Kio), puis
    plus aucun accès réseau.
  - **Quand** : sur le geste seulement, jamais d'office.

### 5.16 Historique du shell par espace (reporté de J2 §8)

- **Fichier** (Orca : `terminal-history.ts`, `worktree-history-file-path.ts`). Chaque terminal d'un espace
  (`workspace_id` non vide) reçoit du démon, à sa création ou sa restauration :
  - `HISTFILE=<données>/history/<workspace_id>/<shell>_history` (zsh, bash) ;
  - `NYRIS_HISTFILE`, même valeur.

  Pour fish : `fish_history=nyris_<id sans tirets>`. L'identifiant UUIDv7 stable de J3 sert de clé, au lieu du
  hachage d'Orca, puisqu'il ne dépend pas du chemin.
- **zsh.** Le `.zshrc` d'intégration remet `HISTFILE` à `$NYRIS_HISTFILE`, plutôt qu'à l'historique de l'utilisateur,
  quand `/etc/zshrc` de macOS l'a écrasé. On remplace une ligne, et le test `shell.rs` existant s'étend.
- **Ce qui n'est pas portée par espace** :
  - un `HISTFILE` déjà posé dans l'environnement de connexion de l'utilisateur est respecté (Orca) ;
  - un `HISTFILE` hérité d'un terminal Nyris est retiré, pour qu'un shell imbriqué n'écrive pas chez un autre espace ;
  - les terminaux « Hors projet » gardent l'historique global ;
  - pwsh et cmd ne sont pas portés par espace (Orca non plus) ;
  - un `HISTFILE` réécrit par le `.zshrc` de l'utilisateur gagne : c'est son choix.
- **Réglage** `terminal.history_scope` : `workspace` (défaut, comme Orca) ou `global`. Un nouvel espace commence avec
  un historique vide (Orca).
- **Ménage** : le dossier d'un espace oublié ou supprimé est effacé 30 jours après `gone_at` ou la suppression.
- **Reprise** : un terminal restauré après un redémarrage (J2 §5.4) garde le même `workspace_id`, donc le même
  historique.

### 5.17 Ports par espace (reporté de J3 et J4)

- **Scanner** (démon ; Orca : `local-workspace-platform-port-scanner.ts`, `local-workspace-port-attribution.ts`) :
  - **macOS** : `lsof -nP -w -iTCP -sTCP:LISTEN -FpcnT`, plus `lsof -a -p <pids> -d cwd -Fn` pour les dossiers ;
  - **Linux** : `/proc/net/tcp{,6}`, inodes rapprochés par `/proc/*/fd`, puis `comm`, `cmdline` et `cwd` ;
  - **Windows** : `netstat -ano -p TCP`, plus le chemin de l'image du processus.
- **Attribution** : le dossier du processus est dans le worktree, sinon sa ligne de commande contient le chemin du
  worktree (règle d'Orca). Décision : pas d'attribution par l'arbre des processus des terminaux — pourquoi :
  - la règle d'Orca attrape aussi les serveurs lancés par un agent ou hors de Nyris ;
  - l'arbre demanderait un ajout au protocole du pty-host.

  *Coût* : un serveur lancé depuis un terminal de l'espace avec un dossier extérieur n'est pas rattaché.
- **Cadence** : toutes les 30 s tant qu'une fenêtre est visible. Une relecture part 1 s après qu'une URL
  `localhost:<port>` apparaît dans un terminal (détection de liens de J2c1). Un scan trop long recule de 60 s à 5 min
  (Orca). `PortsChanged` est poussé quand le résultat change.
- **Panneau Ports** (barre de droite) : par espace, chaque ligne montre port, adresse, processus et commande.
  - **Actions** : Ouvrir dans le navigateur (`http://localhost:<port>`, navigateur système ; navigateur intégré en
    J12), Copier l'URL, Arrêter le processus (`PortKill`, confirmé, avec l'identité PID et instant de départ relevée au
    scan, pour qu'un PID réattribué ne soit jamais tué). Le pty-host est un binaire à part : la lecture de l'instant
    de départ (une vingtaine de lignes de `process_tree.rs`) est recopiée dans `upkeep/`, avec la même règle.
  - **Hors J5** : le transfert vers une autre machine va en J11, les noms d'hôte par worktree en J12.
- **Cartes** : « 3 ports » (`Workspace.ports`, champ 39). **⌘J** : les ports sont des indices de recherche.

### 5.18 Espace disque et nettoyage automatique (reportés de J3 et J4)

- **Mesure** (Orca : `workspace-space-analysis.ts`). C'est un parcours Rust (pas `du`, pour un seul code sur les 3 OS),
  sans suivre les liens.
  - **Blocs alloués** : `st_blocks × 512` sous Unix, taille de fichier sous Windows.
  - **Liens physiques** dédupliqués par (périphérique, inode), 200 000 entrées au plus, comme Orca. « Récupérable » est
    ce que la suppression libérerait.
  - **Exécution** : un espace à la fois, dans la file `background`, 120 s au plus par espace. Résultat dans
    `workspace_space` (Orca : 2 min de validité pour les pages ; nous, à la demande et une fois par jour).
- **Vue typée `space`** (« Espace disque », l'équivalent de `space.html` d'Orca, J4 §8). Les espaces sont triés par
  taille, avec projet, branche, PR, dernière activité et taille récupérable. Elle permet de sélectionner puis de
  supprimer par le pipeline de suppression de J3c, ses confirmations et son script d'archive. Barre d'état : élément
  « Espace disque » (total des espaces, masquable).
- **Nettoyage automatique** (Orca : `workspace-cleanup-policy.ts:79-88`, `workspace-cleanup.ts:293-297`) :
  - **Règles**. La règle « PR fusionnée » demande qu'une PR fusionnée contienne HEAD, ou que HEAD soit dans la branche
    par défaut ; elle est **désactivée** par défaut. « Inchangé depuis N jours » : désactivée, 1 jour par défaut.
    « Inactif depuis N jours » : désactivée, 30 jours. N va de 1 à 3 650.
  - **Action** : supprimer, ou mettre en veille (J3d).
  - **Bloquants** : changements non commités, commits non poussés, PR ouverte, terminal vivant, espace épinglé.
  - Décision : tout désactivé par défaut, comme Orca (sa règle « bots » n'a pas d'objet avant J13) — pourquoi : une
    suppression ne doit jamais surprendre. Le propriétaire activera « PR fusionnée », c'est la règle qu'il cite (J3 §8).
  - **Calendrier** : dans le démon, 2 min après le démarrage, puis toutes les heures (jamais plus de 12 h d'écart).
    Politique dans `daemon_settings.cleanup`.
  - **Confirmation**. Décision : la suppression automatique demande la confirmation d'un client — pourquoi : l'app peut
    être fermée et rien ne meurt sans demande (J3). Le démon dresse le plan et l'app montre « Supprimer 3 espaces ? »
    (aperçu, « Supprimer définitivement » ou « Plus tard »). Le seul mode sans question est « mettre en veille », qui ne
    détruit rien.
  - **Branches gardées** (J3 décision 13 : « des branches gardées à nettoyer en J5 »). L'aperçu du nettoyage liste
    aussi les branches locales sans espace dont la fusion est prouvée (dans la branche par défaut, ou PR fusionnée).
    Elles sont supprimées sur confirmation, et chaque suppression est inscrite au journal d'annulation.
  - **Hors J5** : `nyris workspace cleanup` va en J8 (J3 §8).

### 5.19 Clavier, commandes, menus

**Raccourcis par défaut.** Ils sont écrits en toutes lettres, comme dans `default_bindings`. Hors macOS, jamais de
Ctrl+lettre nu dans un contexte global ni dans `Terminal`.

| Commande | macOS | Linux, Windows | Contexte | Note |
|---|---|---|---|---|
| Barre de droite | `cmd-l` | `ctrl-shift-l` | global | Orca Mod+L ; J4 l'a gardé libre. Ctrl-L nu est l'effacement du shell |
| Panneau Modifications | `cmd-shift-g` | `ctrl-shift-g` | global | Orca `sidebar.sourceControl.toggle` ; dans le champ de recherche du terminal, ⌘⇧G reste « précédent » (contexte plus précis) |
| Panneau Ports | `cmd-shift-i` | `ctrl-shift-i` | global | Orca (macOS) |
| Panneau Revue | aucun | aucun | — | Orca n'en a pas ; palette |
| Graphe de l'espace | `cmd-shift-h` | aucun (palette, ⌘J) | global | `ctrl-shift-h` est « Tous les projets » (J3) |
| Valider | `cmd-enter` | `ctrl-enter` | `CommitMessage` | Orca |
| Bloc suivant / précédent | `f7` / `shift-f7` | idem | `Diff`, `Conflict` | Orca ; Fn-F7 sur un MacBook |
| Noter la ligne | `cmd-shift-a` | `ctrl-shift-a` | `Diff` | Orca ; `ctrl-shift-a` reste « Tout sélectionner » dans `Terminal` |
| Retour à la ligne du diff | `alt-z` | `alt-z` | `Diff` | Orca, VS Code |
| Rechercher | `cmd-f` | `ctrl-f` | `Graph`, `Diff` | voir l'exception ci-dessous |
| Annuler la dernière opération git | `cmd-z` | `ctrl-z` | `SourceControl`, `Graph` | voir l'exception ci-dessous |
| Indexer / désindexer le fichier | `space` | `space` | `SourceControlList` | |
| Ouvrir le diff du fichier | `enter` | `enter` | `SourceControlList` | Alt-Entrée : éditeur du système |
| Abandonner le fichier | `delete`, `backspace` (macOS) | `delete` | `SourceControlList` | toujours confirmé, annulable |
| Menu contextuel | `shift-f10`, `menu` | idem | `SourceControlList`, `Graph` | J3 |
| Ligne suivante, précédente, page, début, fin | flèches, `pageup`, `pagedown`, `home`, `end` | idem | `SourceControlList`, `Graph` | |

- **Touches de liste** : liées au seul contexte `SourceControlList` (la liste focalisée), jamais à `SourceControl`
  qui contient aussi le champ du message : une espace tapée dans le message n'indexe rien. `CommitMessage` lie en plus
  `NoAction` à ces touches, comme `SidebarEdit` en J3 (contrainte C7). Un test tape « a b » puis Entrée dans le
  message et vérifie que l'index n'a pas bougé.
- **Exception Ctrl+lettre (Linux, Windows)** pour `ctrl-f` et `ctrl-z`, liés seulement dans `Graph`, `Diff` et
  `SourceControl`. Décision — pourquoi : la règle de J1 et J2 protège les frappes du shell, et ces contextes ne
  contiennent jamais de terminal. Un test vérifie qu'aucune liaison J5 ne vit dans `Terminal` ni en global avec
  Ctrl+lettre.
- **Collisions vérifiées** contre `defaults.rs` (HEAD) et la table de J4 §5.10 :
  - `cmd-l`, `cmd-shift-h`, `cmd-shift-i`, `ctrl-shift-g`, `ctrl-shift-i` et `ctrl-shift-l` sont libres ;
  - `cmd-shift-g` est déjà lié dans `TerminalSearch`, où il garde son sens ;
  - `cmd-enter` vit dans `CommitMessage`, sans croiser `cmd-shift-enter` (zoom du panneau, J4) ;
  - `cmd-z` dans `CommitMessage` reste l'annulation de texte de l'`Input` de gpui-kit, un contexte plus précis que
    `SourceControl`.

  Aucun chord ne commence par une touche déjà liée seule. Pas de touche morte AZERTY (`^`, `` ` ``). Aucun
  ⌘+chiffre, donc `uses_key_equivalents` ne change pas.
- **AZERTY.** Option-Z donne « Â » sur un Mac français. Un test rejoue la frappe enregistrée, comme pour J4 §5.10. Si
  `alt-z` ne correspond pas, la table l'indique et la commande reste dans la palette et le menu ⋯ du diff (un
  raccourci affiché qui ne répond pas est pire qu'un raccourci absent).
- **Commandes** :
  - catégorie « Git » : ouvrir Modifications, Revue, Ports, la barre de droite et le graphe ; récupérer, tirer,
    pousser, forcer, synchroniser, publier, valider, valider et pousser, modifier le dernier commit ; ouvrir les
    modifications de l'espace, de la branche contre sa base, de l'index ; ouvrir les modifications en onglets ;
    remiser, restaurer le dernier stash ; annuler la dernière opération ; continuer, abandonner ou passer l'opération ;
    accélérer le graphe ; envoyer les notes au terminal ;
  - catégorie « Hébergeurs » : créer la PR, ouvrir la PR, ouvrir la PR dans le navigateur, rafraîchir, relancer les
    vérifications en échec, envoyer les échecs au terminal, état des hébergeurs ;
  - catégorie « Espaces » : espace disque, aperçu du nettoyage, créer un espace depuis une PR ou une issue.

  Chacune passe `every_command_is_wired` et le décompte par catégorie.
- **Menus** : Affichage gagne Barre de droite, Modifications, Revue, Ports et Graphe. Un menu « Git » (macOS) reprend
  Récupérer, Tirer, Pousser, Valider, Annuler la dernière opération et Créer la PR, avec les raccourcis du keymap.

### 5.20 Apparence, thèmes clair et sombre

- **Jetons nouveaux** dans `nyris-ui` (thèmes clair et sombre ; contrastes vérifiés par `contrast`) :
  - **Diff** : `diff.added.bg`, `diff.removed.bg`, `diff.added.word`, `diff.removed.word`, `diff.gutter`,
    `diff.hunk.header`. Les fonds restent sourds pour que la coloration syntaxique garde 4,5:1 dessus.
  - **Conflits** : `conflict.ours`, `conflict.theirs`, `conflict.base`.
  - **Couloirs du graphe** : `graph.lane.0…7`. Ce sont les 8 couleurs d'onglet de J4 §5.9 (bleu, violet, rose, rouge,
    orange, jaune, vert, sarcelle ; le gris est retiré). Décision : la palette d'onglets plutôt que les 5 tons d'Orca —
    pourquoi : une seule famille de couleurs dans l'app, déjà accordée aux deux thèmes et vérifiée à 3:1 contre le
    fond. HEAD prend l'ambre `#e0a458`, réservé au focus, au non-lu et à « ici ».
- **Étiquettes de référence** : une icône plus du texte, jamais la couleur seule.
  - icônes : branche locale ⎇, distante ☁, tag ◇, HEAD ●, stash ▤, espace ◆, PR `#n` ;
  - la branche courante est en gras ; une distante qui suit la locale se fond dans son étiquette
    (`main ⇄ origin/main`).
- **États** :
  - lettre d'état et icône dans Modifications ;
  - PR par icône et libellé (brouillon ◌, ouverte ○, fusionnée ✓, fermée ✕) ;
  - vérifications : ● en cours (animé seulement hors « mouvement réduit »), ✓, ✕.
- **Mouvement** : aucune animation au défilement du graphe ; transitions de 140 ms comme J4 ; « mouvement réduit » du
  système respecté (aucune pulsation).
- **Densité** : J1, avec des lignes de 26 px et une UI de 13 px. Le diff et le graphe utilisent la police mono du
  terminal (J2) et sa taille, réglable à part par `diff.font_size`.

### 5.21 Budgets

Mesurés par des bancs au plan, sur le dépôt synthétique de 150 000 commits du §6 et sur le clone d'Orca, et rapportés
au rapport final.

| Mesure | Budget |
|---|---|
| Graphe : première image (200 lignes) après ouverture, commit-graph présent | ≤ 250 ms (mesure de départ, §3 : 1 700 commits en 180 ms) |
| Graphe : 150 000 commits lus et disposés | ≤ 3 s, en arrière-plan, l'onglet reste utilisable |
| Graphe : calcul des couloirs | ≤ 300 ms pour 150 000 lignes (hors lecture de git) |
| Graphe : page de 300 lignes, démon | ≤ 5 ms, plus le transport local |
| Graphe : peinture d'une image à 60 lignes visibles | ≤ 4 ms (120 fps tenus avec la marge de l'app) |
| Graphe : mémoire du démon pour 150 000 commits | ≤ 64 Mio, libérée 5 min après fermeture |
| Graphe : mémoire de l'app | ≤ 5 000 lignes en cache, ≤ 8 Mio |
| Statut : dépôt de 10 000 fichiers suivis, sans changement | ≤ 150 ms (p50) |
| Panneau Modifications : 1 000 entrées | défilement à 120 fps (liste virtualisée) |
| Diff : fichier de 120 000 lignes | première image ≤ 300 ms, défilement à 120 fps |
| Diff combiné de 300 fichiers | première image ≤ 200 ms (6 fichiers chargés) |
| Appels d'hébergeur d'arrière-plan | ≤ 20 lectures / 5 min / hôte (§5.13) |
| Ports : un scan | ≤ 500 ms sous macOS avec 200 processus à l'écoute |

### 5.22 Accessibilité

- **Barre de droite** : la bande est une `TabList` verticale, chaque panneau un `TabPanel` nommé.
- **Modifications** :
  - l'arbre est un `Tree` aux éléments `TreeItem`, libellés « src/app.rs, modifié, indexé » ;
  - les sections sont des groupes nommés avec leur compte ;
  - les boutons ont des libellés complets (« Indexer src/app.rs »).
- **Diff** :
  - chaque fichier est une région nommée par son chemin et son compte de +/− ;
  - F7 annonce « Bloc 3 sur 12, lignes 40 à 52 » (région vivante de gpui-component) ;
  - les lignes ajoutées et supprimées sont lues avec leur signe ;
  - les notes sont des annotations nommées.
- **Graphe** : liste (`ListBox`, `ListBoxOption` avec `aria_active_descendant`). Chaque ligne est libellée « Sujet,
  auteur, il y a 2 h, branches main et origin/main, fusion de 2 parents ». Le dessin des couloirs est décoratif.
  Chaque glisser-déposer a son équivalent dans le menu (§5.11).
- **Conflits** : les trois volets sont des régions nommées (« Nôtre : HEAD, main ») ; les boutons de bloc sont
  annoncés avec la position du bloc.
- **Revue, Ports** : listes nommées ; l'état d'une vérification se lit en texte.
- **Tout au clavier** : F6 jusqu'à la barre de droite, menus par Maj-F10, aucune action à la souris seule. Focus
  visible en ambre (J1).

### 5.23 Reprise

J5 n'a pas de condition de reprise propre ; il tient celle de J4 :
- les onglets de diff, de graphe, de conflit, de PR et d'espace disque reviennent comme toute feuille `view`, avec leur
  source, leur mode et leur sélection ;
- la barre de droite revient par `ui.windows` ;
- les notes de revue, le journal d'annulation et le cache des revues reviennent du démon (SQLite) ;
- une opération longue coupée par un `kill -9` du démon laisse git dans son état (rebase en cours…) : le bandeau
  d'opération le montre au retour, avec Continuer et Abandonner.

## 6. Tests

- **Fonctions pures** (démon, `nyris-runtime`) :
  - **analyse du statut** `--porcelain=v2 -z` : renommage, copie, conflit de chaque type, sous-module, non suivi,
    `branch.ab`, troncature à 1 000 ;
  - **analyse des listes** `--numstat -z` et `--name-status -z` ;
  - **découpe d'un patch** en blocs et patch d'un bloc (aller-retour par `git apply --check` sur un dépôt réel) ;
  - **analyse du flux** `log -z` et de `%D` ;
  - **disposition des couloirs**, sur des goldens :
    - historique linéaire ;
    - une branche et sa fusion ;
    - fusion octopus ;
    - croisement (criss-cross) ;
    - plusieurs racines ;
    - branche longue, avec compaction ;
    - stash ;
    - 10 000 commits synthétiques, en propriété : chaque parent atteint par une arête, au plus un nœud par ligne,
      aucun couloir orphelin ;
  - **classement de la configuration exécutable** : portées, `filter.lfs` permis, booléen de `core.fsmonitor` ;
  - **`redact`** : cas de J3c inchangés, plus jetons `ghp_`, `github_pat_`, `glpat-`, `Bearer` et
    `Authorization` ;
  - **format des notes** : valeurs d'Orca, échappement ;
  - **décisions** : plan d'annulation pour chaque opération, plan de nettoyage (bloquants), cadence des hébergeurs
    (table du §5.13), budget, disjoncteur, recul, détection des hôtes (URL HTTPS et SSH, alias, sous-groupes GitLab,
    GHE).
- **Démon avec un vrai git** (environnement isolé de `test_git`, note du coffre « tests du démon qui appellent git »),
  dépôt distant nu en `file://` :
  - **commit et push** : indexer, désindexer, valider, modifier le dernier commit, pousser, tirer avec
    `pull.rebase=true` et sans réglage (divergence → `--no-rebase`) ;
  - **forcer** : `--force-if-includes` refuse quand une récupération d'arrière-plan a rapporté un commit distant
    jamais intégré ;
  - **indexation par bloc** : réussie, puis `stale_diff` quand le fichier a changé entre-temps ;
  - **annulation** : abandon annulé (suivis et non suivis), et chaque ligne du tableau du §5.12 annulée, puis
    `undo_stale` quand un commit a été fait « dans le terminal » entre les deux ;
  - **conflits** : fusion, rebase, cherry-pick et revert ; UD, DU, AA et binaire ; « Marquer résolu » refusé avec un
    marqueur restant ;
  - **crochets** : un `pre-commit` qui écrit un fichier témoin tourne au commit ; un `reference-transaction` témoin ne
    tourne **pas** pendant la récupération d'arrière-plan ;
  - **configuration non sûre** : `core.fsmonitor`, `diff.x.textconv` et `filter.x.clean` locaux, dont la commande
    écrit un témoin, ne tournent **jamais** pendant le statut, le diff ou le graphe d'arrière-plan. Le premier commit
    rend `config_approval_required`, puis tourne une fois l'empreinte approuvée ;
  - **transports** : `protocol_blocked` sur un `insteadOf` vers `ext::` ;
  - **veille** : un fichier modifié dans un espace montré donne `GitChanged{status}` en moins de 500 ms ; un
    `git commit` dans le terminal donne `GitChanged{refs}` ;
  - **graphe** : pages cohérentes (concaténées, elles redonnent le flux entier) ; filtre, recherche, stash, badge
    d'espace ; `merge-tree` en quarantaine sans objet orphelin (`count-objects` inchangé) ;
  - **historique du shell** : `HISTFILE` par espace (zsh, bash, fish), `/etc/zshrc` simulé (test `shell.rs` étendu),
    `HISTFILE` de l'utilisateur respecté, imbriqué retiré ;
  - **ports** : un processus de test écoute sur `127.0.0.1:0` avec son dossier dans un worktree ; il est attribué,
    listé, puis arrêté par `PortKill`, et un PID réattribué n'est pas tué ;
  - **espace disque** : liens physiques comptés une fois ;
  - **migrations** `0009` sur une base `0008`, et `0010` sur `0009` ; recopie des liens d'Orca.
- **Hébergeurs** : un faux `gh` et un faux `glab`, écrits en Rust (cible de test), placés en tête du `PATH`. Ils
  rendent des réponses enregistrées par scénario, et ils écrivent leur argv et leur stdin pour vérification.
  - **Données** : PR par dépôt, fermées par branche, vérifications, fils, création, fusion automatique.
  - **Limites et réseau** : 304 avec ETag (aucun débit), 403 de limite (disjoncteur, plus aucun lancement pendant
    5 min sur l'horloge du test), erreur réseau (hors ligne, recul, cache grisé et daté), CLI absente, non connectée.
  - **Secrets** : un faux jeton semé dans le stderr ne paraît ni dans les journaux (`tracing` capturé), ni dans
    `OperationProgress`, ni dans une erreur ; aucun corps de commentaire ni jeton dans l'argv.
- **App (GPUI, `TestAppContext`, faux démon)** :
  - **barre de droite** : ouverture, largeur bornée, F6, persistance dans `ui.windows` ;
  - **Modifications** : Espace, Entrée et Suppr ; abandon confirmé puis toast « Annuler » ; ⌘↩ ; bandeau d'opération ;
    bandeau de configuration ;
  - **diff** : vue `diff` restaurée, budget au-delà de 8 Mio montré en message (jamais rendu), image, F7, note ⌘⇧A ;
    envoi au terminal (collage encadré reçu par le faux démon, `\e[201~rm -rf x\n` inerte, refus sans mode 2004) ;
  - **conflits** : boutons de bloc, « Marquer résolu » ;
  - **graphe** : `uniform_list` ne construit que les lignes visibles ; pages demandées autour de la zone ; squelette
    puis contenu ; menu contextuel ; glisser vers un menu (jamais d'action directe) ;
  - **hébergeurs** : pastilles et état grisé hors ligne ; ⌘J `#412` ;
  - **ensemble** : `every_command_is_wired`, décomptes, rôles AccessKit.
- **Clavier** : `defaults_cover_spec_table` (table du §5.19), `no_default_chord_shadows_a_single_key`, aucune liaison
  J5 Ctrl+lettre en global ni dans `Terminal`, frappe AZERTY enregistrée pour `alt-z`.
- **Bancs** (`#[ignore]` chronométrés, chiffres au rapport final) : ceux du §5.21. Le dépôt synthétique de 150 000
  commits est fabriqué par `git fast-import` depuis un flux déterministe (40 branches, une fusion tous les 50
  commits) ; une variante sans commit-graph sert d'étalon.
- **Thèmes** : contrastes des jetons de diff, de conflit et des 8 couloirs dans les deux thèmes.
- **3 OS en CI** : le scanner de ports a un test par OS ; sous Linux, la veille limitée aux espaces montrés est
  vérifiée.

### Vérification manuelle : non vérifiée, à faire par le propriétaire

Mac AZERTY, `NYRIS_HOME` temporaire, un vrai dépôt GitHub et un vrai GitLab auto-hébergé.

- **Boucle quotidienne** : un agent modifie un espace ; Modifications se met à jour ; diff de branche contre base ;
  deux notes envoyées au terminal de l'agent ; l'agent corrige ; indexer un bloc, valider (husky tourne), pousser,
  créer la PR ; la pastille passe à « en cours » puis « réussies » ; fusion automatique ; la règle « PR fusionnée »
  propose la suppression.
- **Graphe** : clone d'Orca (153k commits). Mesurer la première image, faire défiler vite tout l'historique (aucune
  saccade visible), chercher, filtrer, glisser une branche sur une autre (menu), cherry-pick puis ⌘Z.
- **Conflits** : un rebase à trois conflits, résolus dans la vue à 3 volets ; Continuer.
- **Clavier** : ⌘L, ⌘⇧G, ⌘⇧I, ⌘⇧H, ⌘↩, F7 (Fn), ⌘⇧A, Option-Z sous AZERTY, ⌘Z dans le graphe.
- **Hors ligne** : couper le Wi-Fi ; pastilles grisées et datées ; aucun toast en boucle ; rétablir.
- **Sécurité** : un dépôt d'archive avec un `core.fsmonitor` qui écrit un témoin : aucun témoin à l'ouverture ;
  bandeau ; dialogue au premier commit.
- **VoiceOver** : Modifications, F7 dans un diff, une ligne du graphe, la page de PR ; thèmes clair et sombre.

## 7. Découpage en plans (décision)

Ordre : **J5a → (J5b ∥ J5c) → (J5d ∥ J5e)**, 50 tâches. Chaque plan se livre seul (app utilisable à chaque étape),
coche ses lignes de `docs/features.md`, crédite Orca et se relit tâche par tâche puis en entier. Au plus deux agents
lourds (implémenteur ou relecteur qui compile) en même temps sur la machine. Quand deux plans avancent en parallèle,
chacun n'a donc **qu'un agent lourd à la fois** (précédent J3c ∥ J3d), et ses « voies » démon et app se suivent au
lieu de se chevaucher. Les voies indiquées ci-dessous ne valent en parallèle que pour un plan qui tourne seul (J5a).

- **J5a — Socle git, barre de droite, Modifications** (13 tâches) :
  1. contrat `git.proto` (blocs J5a), capacités, codes d'erreur — seul ;
  2. exécuteur : environnement d'Orca, trois files, délais, `cat-file --batch`, `redact` déplacé et étendu ;
  3. configuration exécutable : classement, neutralisation, approbation `git-config` ;
  4. statut, résumé, `GitChanged`, veille étendue, `GitWatch`, cadence, récupération périodique ;
  5. migration `0009`, journal, `GitUndo` ;
  6. indexer, abandonner (instantanés), valider, modifier le dernier commit ;
  7. pousser, forcer, tirer, récupérer, publier, synchroniser ;
  8. `GitRefOp` (extraction, branches, tags, stash, réinitialisation, fusion, rebase, cherry-pick, revert, continuer,
     abandonner, passer) ;
  9. app : barre de droite (bande, largeur, `ui.windows`, F6) ;
  10. app : panneau Modifications, élément « Branche » de la barre d'état ;
  11. raccourcis, commandes, menus (table du §5.19 pour J5a) ;
  12. historique du shell par espace ;
  13. bout en bout, notices, `features.md`.

  **Voies** : 1 d'abord ; puis démon (2–8, 12) ∥ app (9–11, sur faux démon) ; 13 en dernier. **Livré** : on voit, on
  indexe, on valide, on pousse, on annule, sans diff ni graphe (le double-clic ouvre le fichier dans l'éditeur du
  système en attendant J5b).
- **J5b — Diff, notes, conflits** (10 tâches) :
  1. sources de diff et analyses pures ;
  2. `GitDiffList`, `GitDiffFile`, `GitBlobGet`, budgets, encodages ;
  3. patch de bloc, `stale_diff` ;
  4. app : vue `diff` (fabrique de `view_slot`), modes, messages de budget, images ;
  5. coloration (features de gpui-kit) ;
  6. diff combiné, chargement à la demande, F7, ouvrir les modifications en onglets ;
  7. notes (requêtes, annotations, étagère) ;
  8. envoi au terminal ;
  9. conflits à 3 volets (démon et app) ;
  10. thèmes, accessibilité, bancs du diff.

  **Voies** : démon (1–3, partie démon de 9) puis app (4–8, partie app de 9, 10). Un seul agent lourd, J5c tournant
  à côté.
- **J5c — Graphe** (9 tâches) :
  1. disposition des couloirs, fonction pure et goldens — seule ;
  2. flux `git log`, analyse, stockage compact, `GitGraphOpen` et `GitGraphRows`, mémoire ;
  3. recherche, filtres, `GitCommitGet`, stashes, badges d'espace ;
  4. `GitMergePreview` en quarantaine ;
  5. app : vue `graph`, peinture, pagination, squelettes ;
  6. détail du commit et diff intégré (réutilise J5b s'il est fusionné, sinon liste des fichiers seule, complétée à
     la fusion) ;
  7. menus contextuels et actions (`GitRefOp`, journal) ;
  8. glisser-déposer ;
  9. bancs 150k, « Accélérer le graphe », accessibilité.

  **Voies** : 1 d'abord ; démon (2–4) puis app (5–6) ; 7–9. Un seul agent lourd, J5b tournant à côté.
- **À la fusion de J5b et J5c**. Les deux ajoutent leurs blocs à `git.proto` (numéros disjoints, §5.5), à
  `keymap/defaults.rs` (table `SPEC`) et aux décomptes de `commands.rs`. Le second à fusionner garde les lignes des
  deux et additionne les comptes, comme J3c, J3d, J4b et J4d.
- **J5d — Hébergeurs** (12 tâches) :
  1. contrat `forge`, migration `0010`, recopie des liens d'Orca ;
  2. détection des hôtes, `ForgeStatus`, états ;
  3. exécuteur `gh` et `glab` (créneaux, délais, stdin, `redact`, ETag, budget, disjoncteur, recul) ;
  4. cadence par dépôt, `Workspace.review`, `review_cache`, hors ligne ;
  5. page de PR côté démon, pour GitHub ;
  6. la même pour GitLab ;
  7. vérifications, journaux, relance, envoi au terminal ;
  8. app : pastilles, panneau Revue, élément de barre d'état ;
  9. app : vue `review` (trois onglets, références `refs/nyris/…`, annotations) ;
  10. `ReviewCreate` (modèles, base empilée, publication) ;
  11. espace depuis une PR ou une issue, `issueCommand`, ⌘J, liens, références ;
  12. icônes, PR sur le graphe, notices, `features.md`.

  **Voies** : 1 d'abord ; démon (2–7) puis app (8–9) ; 10–12. Un seul agent lourd, J5e tournant à côté.
- **J5e — Entretien des espaces** (6 tâches) :
  1. scanner de ports (3 OS), `PortsChanged`, `PortKill` ;
  2. panneau Ports, cartes, indices ⌘J ;
  3. mesure du disque, `SpaceScan` ;
  4. vue `space`, élément de barre d'état ;
  5. nettoyage : politique, plan, calendrier, confirmation ;
  6. bout en bout, notices, `features.md`.

  **Voies** : démon (1, 3, 5) puis app (2, 4), un agent lourd (J5d tourne à côté). **Ordre de fusion** : après J5d. La règle « PR fusionnée » lit
  `review_cache` (migration `0010`) ; sans J5d, seule sa moitié locale (HEAD dans la branche par défaut) marcherait.

- **À la fusion de J5d et J5e** : même règle. J5d possède les lignes « Hébergeurs » de la table `SPEC` et de
  `commands.rs`, J5e la catégorie « Espaces » hors « créer un espace depuis une PR » ; J5e fusionne en second et
  additionne. Les deux ajoutent des cartes (pastille de PR, compteur de ports) dans `sidebar/card.rs`, par ajouts en
  fin de bloc.

J5 n'est fini qu'après les cinq plans.

## 8. Backlog : ce que J5 déplace

Entièrement en J5 :
- section « Nouveau » : lignes 199 à 202 (graphe) en J5c ; 203 (conflits à 3 volets) en J5b ; 204 (annuler) en J5a,
  étendue aux actions du graphe en J5c ;
- l. 195 et l. 113, historique du shell par worktree (J5a) ;
- l. 208, panneau Modifications (J5a) ;
- l. 214, vue Git Graph (J5c) ;
- l. 215, conflits (J5b) ;
- l. 217, HEAD détachée et choix de la base (J5a) ;
- l. 219, exécuteur et état de mutation (J5a ; quarantaine en J5c) ;
- l. 221, page de PR (J5d) ;
- l. 227, GitHub par `gh` (J5d) ;
- l. 229, GitLab par `glab` (J5d ; dessin en graphe des pipelines en J14).

Le reste, ligne par ligne (numéros de `docs/features.md` sur `j3-projets`) :

- **l. 209 Génération IA** (message de commit, titre et corps de PR, nom de branche, recettes par dépôt) → **J6**.
  Orca lance `claude -p` ou `codex exec` ; il faut le catalogue et la détection d'agents de J6. Le dialogue de PR de
  J5d a déjà le champ, pas de bouton mort.
- **l. 210 Diff** : J5b. L'aperçu HTML va en **J12** (navigateur intégré), la détection fine et le choix d'encodage en
  **J9**.
- **l. 211 Annoter le diff**, **l. 212 livraison des notes** : notes, lot et envoi au terminal en J5b. Le choix d'un
  agent et le suivi de livraison vont en **J6** ; les réponses d'un agent passent par la CLI en **J8**.
- **l. 213 Attribution IA ou humain** → **J6**. Il faut savoir quelles lignes un agent a écrites (hooks d'agent), et
  Orca ne l'a pas implémentée : le document existe, aucun code.
- **l. 216 Blame** → **J9** (J4 §8 : barre d'état ; l'éditeur porte le blame en ligne).
- **l. 218 Signature et nom d'utilisateur par hôte** : la signature suit la configuration, comme Orca, et ses erreurs
  sont rendues (J5a). Le nom d'utilisateur par emplacement existe depuis J3 (`git_username`).
- **l. 220 PR empilées, revues multi-dépôts des dossiers de tâches, modèles de PR, issues liées** : modèles, issues
  liées et base empilée par la lignée en J5d. Les piles natives de GitHub (API `stacks`, file de fusion) vont en
  **J14**, les revues de dossiers de tâches en **J10**, avec les dossiers de tâches.
- **l. 222 Vérifications** : J5d, envoi au terminal compris. L'envoi à un agent va en **J6**.
- **l. 223 Ouvrir les modifications en onglets** : J5b. La CLI `nyris file open-changed` va en **J8**.
- **l. 228 GitHub Projects v2** → **J10** (page Tâches : tableau, colonnes, feuille de route).
- **l. 230 Bitbucket**, **l. 231 Azure DevOps**, **l. 232 Gitea et Forgejo** → **J14**. Aucun distant du
  propriétaire n'y pointe (12 GitHub, 10 GitLab). Leurs jetons iront dans le trousseau par `keyring`, avec le problème
  du démon non signé (§4) à régler à l'empaquetage de J14.
- **l. 233 Rafraîchissement OAuth des hôtes git** : **écarté**. `gh` et `glab` gèrent leurs jetons ; chez Orca,
  `host-oauth` ne rafraîchit que Linear et Google (J10, J13).
- **l. 234 Dialogues d'élément GitHub et GitLab depuis les Tâches** → **J10** (la page Tâches les ouvre). La page de
  PR de J5d sert déjà de détail de PR.
- **l. 238 Guides de revue rédigés par un agent** (T3Code) → **J6**. **l. 239 Surveillance de PR par un fil** →
  **J7** (fils de chat).
- **l. 240 Projets multi-dépôts** (T3Code) et **l. 132** (mode « un projet sur plusieurs dépôts » d'Orca, reporté
  par J3 §8) → **J10**. Aucun projet multi-dépôt chez le propriétaire ; les commits et PR croisés vont avec les
  dossiers de tâches.
- **l. 241 Forges branchables** : J5d a deux fournisseurs (GitHub, GitLab) derrière une énumération interne ; les
  autres fournisseurs vont en **J14**.
- **l. 242 PR partagées entre environnements, vues enregistrées par appareil** → **J11** (plusieurs machines).
- **Reports de J3** :
  - l. 133 dossiers de tâches et `worktree.include` → **J10** ;
  - l. 135, l. 136 (élément lié GitHub et GitLab) et l. 137 (modes Smart, GitHub, GitLab) : J5d ; Linear → **J10** ;
    préréglage sparse (l. 136, l. 141) → **J14** (finitions ; aucun champ sparse dans les données d'Orca du
    propriétaire) ;
  - l. 143 `issueCommand` : J5d ;
  - l. 147 badges de PR et d'issue : J5d ;
  - l. 153 nettoyage automatique : J5e, CLI en **J8** ; « branches gardées à nettoyer » (J3 décision 13) : aperçu du
    nettoyage, J5e ;
  - l. 154 espace disque : J5e ;
  - l. 155 favicon et avatar : J5d ;
  - l. 156 ports : J5e. Les URL transférées vont en **J11** et `nyris ports` en **J8** ; l. 157 (noms d'hôte
    `localhost`) reste en **J12** ;
  - l. 161 validation des références contre l'hébergeur : J5d ; recherche par URL ou clé en **J8**.
- **Reports de J4** :
  - l. 173 sortes d'onglet : diff (J5b), graphe (J5c), PR (J5d), espace disque (J5e) ;
  - l. 180 correspondances `#123` et `!45`, actions git dans ⌘J : J5d ;
  - l. 183 barre de droite : Modifications, Revue et Ports en J5. L'explorateur va en **J9**, le coffre en **J6**, les
    panneaux de plugin en **J8** (J4 §8) ;
  - l. 184 barre d'état : Branche (J5a), Hébergeur (J5d), Espace disque (J5e). Git blame va en **J9**.

## 9. Décisions prises par Claude (à relire)

Chaque décision porte son coût si elle est fausse.

1. Décision : **la CLI git pour toutes les opérations**, `gix` en repli nommé pour la seule lecture du graphe si le banc
   échoue, `git2` écarté — pourquoi :
   - un seul comportement, celui du terminal (crochets, signature, aides, `pull.rebase`) ;
   - la mesure du §3 tient la première image ;
   - libgit2 est hors de la règle de licences.

   *Coût* : un lancement par appel (amorti par `cat-file --batch` et le flux unique), et le graphe dépend de la
   présence d'un commit-graph pour sa première image.
2. Décision : **les hébergeurs par `gh` et `glab`, aucun jeton stocké par Nyris** — pourquoi : les CLI gardent déjà le
   jeton (trousseau pour `gh`), connaissent GHE et GitLab auto-hébergé, et le démon non signé ferait redemander le
   trousseau à chaque mise à jour. *Coût* : un processus par appel (30–80 ms) ; l'ETag se fait à la main ;
   l'utilisateur doit installer et connecter les CLI (un onglet de terminal le guide).
3. Décision : **interroger par dépôt et non par espace**, avec la cadence et le budget d'Orca, ETag, disjoncteur et
   planchers — pourquoi : 20 dépôts et 50 espaces tiennent sous 20 lectures par 5 min. *Coût* : une PR créée hors de
   l'amont suivi (autre distant) n'est pas trouvée ; un lien explicite (`linked_review`) corrige.
4. Décision : **pas de configuration locale exécutable en arrière-plan** (neutralisée), approbation par empreinte au
   premier geste, crochets libres pour les gestes de l'utilisateur — pourquoi : la menace réelle est un `.git/config`
   étranger, et husky fait partie du travail. *Coût* : un dépôt à `core.fsmonitor` local en commande perd fsmonitor en
   arrière-plan (comme chez Orca) ; un dépôt LFS ou husky n'a rien à approuver (`core.hooksPath` et `filter.lfs` ne sont pas relevés), un dépôt à
   filtre maison une fois.
5. Décision : **le graphe calculé et paginé par le démon**, flux `git log` unique, couloirs de la famille VS Code avec
   compaction, rendu `uniform_list` avec quads et chemins — pourquoi : trame bornée, client mince, mobile prêt,
   120 fps. *Coût* : un aller-retour par saut de défilement (squelette pendant une image au plus) et jusqu'à 64 Mio au
   démon par graphe ouvert.
6. Décision : **le statut détaillé hors de `ProjectSnapshot`** (`GitChanged` plus `GitStatusGet`), seul un résumé lent
   y figure — pourquoi : un agent qui écrit ne fait pas relire tout l'instantané. *Coût* : une requête de plus à
   l'ouverture du panneau.
7. Décision : **la veille de l'arbre de travail est récursive sous macOS et Windows pour les espaces vivants ou
   montrés ; sous Linux, seulement pour les espaces montrés** — pourquoi : la limite d'inotify. *Coût* : sous Linux, la
   pastille « sale » d'un espace caché peut avoir 2 min de retard.
8. Décision : **la récupération périodique toutes les 10 min**, crochets coupés — pourquoi : l'avance, le retard et le
   graphe mentent sans elle. *Coût* : du trafic réseau d'arrière-plan ; un réglage la coupe.
9. Décision : **force = `--force-with-lease --force-if-includes`** — pourquoi : la récupération d'arrière-plan rend le
   bail seul dangereux. *Coût* : git ≥ 2.30 exigé.
10. Décision : **un journal d'annulation propre à Nyris**, recoupé par le reflog, sans deviner les opérations du
    terminal — pourquoi : défaire exactement ce que Nyris a fait, jamais autre chose. *Coût* : un commit fait dans le
    terminal ne s'annule pas depuis Nyris.
11. Décision : **conflits à 3 volets** (nôtre, leur, résultat éditable), le fichier à marqueurs restant la vérité, et
    `merge.conflictStyle=diff3` posé seulement sur nos commandes — pourquoi : demande du backlog ; gpui-component sait
    lire les blocs et éditer. *Coût* : au-delà de 2 Mio, un seul volet ; un rebase lancé dans le terminal n'a pas la
    base dans les marqueurs.
12. Décision : **les espaces montrés par défaut dans le diff** (Orca les ignore en fin de ligne), et l'indexation par
    bloc — pourquoi : un patch sans espaces ne s'applique pas. *Coût* : des diffs plus bruyants sur les fichiers aux
    fins de ligne sales ; un bouton les masque.
13. Décision : **les budgets de diff d'Orca** (10 Mio par blob, 120 000 lignes ou 6 M caractères au rendu, 10 000
    lignes changées repliées), plus un plafond de 8 Mio par patch dû à la trame — pourquoi : des valeurs éprouvées, et
    la trame impose le reste. *Coût* : un fichier généré géant s'ouvre dans l'éditeur du système.
14. Décision : **la coloration du diff dès J5**, pour 13 langues tree-sitter — pourquoi : relire du code d'agent sans
    coloration est en dessous d'Orca. *Coût* : une compilation C de plus à la première construction.
15. Décision : **notes et vérifications envoyées au terminal choisi par collage encadré, sans Entrée** ; la cible
    « agent » en J6 — pourquoi : n'importe quel agent en CLI les reçoit dès J5, sans bouton mort. *Coût* : l'utilisateur
    choisit le terminal s'il y en a plusieurs, et valide l'invite lui-même.
16. Décision : **barre de droite à trois panneaux** (Modifications, Revue, Ports), 320 px, état dans `ui.windows` —
    pourquoi : ce que le propriétaire utilise chez Orca, sans entrée morte. *Coût* : l'explorateur manque jusqu'à J9.
17. Décision : **raccourcis** ⌘L, ⌘⇧G, ⌘⇧I, ⌘⇧H (macOS), ⌘↩, F7, ⌘⇧A, ⌥Z ; ⌘Z et ⌘F dans les contextes du graphe et
    des listes, Ctrl+lettre permis dans ces seuls contextes hors macOS — pourquoi : les gestes d'Orca, et aucun conflit
    avec J1 à J4. *Coût* : pas de raccourci du graphe hors macOS ; ⌥Z peut manquer sous AZERTY (vérifié par un test).
18. Décision : **l'historique du shell par espace par défaut**, clé = identifiant d'espace — pourquoi : défaut d'Orca,
    et la clé survit à un déplacement du dossier. *Coût* : un nouvel espace part d'un historique vide (Ctrl-R n'y
    retrouve pas les commandes des autres) ; un réglage repasse en global.
19. Décision : **les ports par dossier et ligne de commande** (règle d'Orca) plutôt que par l'arbre des terminaux —
    pourquoi : couvre les serveurs lancés hors de Nyris, sans toucher au pty-host. *Coût* : un serveur dont le dossier
    est hors du worktree n'est pas rattaché.
20. Décision : **le nettoyage automatique désactivé par défaut, la suppression toujours confirmée par un client** —
    pourquoi : rien ne meurt sans demande (J3). *Coût* : le propriétaire doit activer « PR fusionnée » et répondre au
    dialogue.
21. Décision : **pas de relais Google pour les favicons** ; téléchargement au geste — pourquoi : vie privée. *Coût* : un
    site sans `/favicon.ico` n'a pas d'icône.
22. Décision : **les migrations regroupées** (`0009` pose aussi les tables de J5b et J5e ; `0010` pour J5d seul) —
    pourquoi : deux plans parallèles ne portent jamais chacun une migration. *Coût* : deux tables créées avant leur
    plan.
23. Décision : **reports** : génération IA, attribution et agent cible en J6 ; fils de PR en J7 ; CLI en J8 ; blame,
    explorateur et encodages en J9 ; Projects v2, multi-dépôts et dossiers de tâches en J10 ; partage multi-appareils
    en J11 ; HTML en J12 ; Bitbucket, Azure, Gitea, piles natives, sparse et dessin des pipelines en J14 — pourquoi :
    chacun dépend de son jalon, ou n'est pas utilisé par le propriétaire (§8). *Coût* : ces lignes attendent leur
    jalon.
24. Décision : **découpage J5a → (J5b ∥ J5c) → (J5d ∥ J5e)**, 50 tâches — pourquoi : J5a livre seul la boucle « voir,
    valider, pousser, annuler » ; diff et graphe ne se touchent pas ; les hébergeurs ont besoin du diff (onglet
    Fichiers) et du graphe (badges). *Coût* : les PR arrivent en quatrième ; d'ici là, Orca reste l'outil des PR.
