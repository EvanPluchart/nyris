# J10 — Orchestration et tâches : conception (révision du 2026-12-28)

Date : 2026-12-28. **Remplace** `2026-12-24-j10-orchestration-design.md` et ses cinq plans du 2026-12-24 : cette
révision reprend leurs décisions qui tiennent encore. Elle les ancre dans le code réel de `main` et de `j6a`. Elle
range J10 dans les numéros que le coordinateur a réservés et applique la règle de sécurité « jetons dans le trousseau
du système ». Les anciens fichiers restent dans le dépôt comme historique. Un constructeur ne les suit plus : chaque
plan du 2026-12-28 le rappelle dans son en-tête.

Spec parente : `2026-12-17-nyris-architecture-design.md`. J10 en suit trois paragraphes :
- §4 : le démon possède l'état, l'app est un client mince ;
- §5 : `nyris` sert l'humain et les agents ;
- §7 : aucun secret en clair.

Specs voisines, pour ce que J10 reprend d'elles et pour les reports qu'elles lui font :
- **J2** §4 (seul le client pilote redimensionne) et §8 (terminal autonome d'Orca = miroir des cartes) ;
- **J3** §8 : inférence de la lignée, mode Linear du nouvel espace, éléments liés Linear et Jira ;
- **J4** §8 : destination « Tâches » du rail ;
- **J5** :
  - §4 : transport A, `gh` et `glab`, aucun client HTTP ;
  - §8 : GitHub Projects v2, dialogues d'élément, multi-dépôts, règle de nettoyage « travailleurs d'orchestration » ;
- **J6** :
  - §5.3 : `NYRIS_TERMINAL_ID`, `NYRIS_AGENT_TOKEN` ;
  - §5.4 : états ;
  - §5.5 : approbation des hooks de Codex ;
  - §5.13 : `AgentSend` ;
  - §8 : équipes Claude ;
- **J7** :
  - §5.2 : les enfants d'un chat n'ont pas de `NYRIS_*` ;
  - §5.11 : bifurcation ;
  - §8 : même invite à plusieurs modèles, délégation, chat latéral ;
- **J8** :
  - §5.2 : codes de sortie, `--yes`, « qui répond » ;
  - §5.4 : relais `AppCommand` ;
  - §5.5 : `agent send|read|wait` ;
  - §5.8 : skills livrées ;
  - §5.14 : rail ;
  - §8 : `orchestration`, `linear`, `jira`, `worktree ps`, `claude-teams`, `prepare-codex` ;
- **J9** : modèle de forme ; aucun report vers J10.

## 0. Entrées lues et état réel du code

**Code de Nyris** (lu le 2026-12-27 ; `main` = J0 à J5 fusionnés, `788e0d1` ; `origin/j6a` = J6a en cours ; les
branches `j6b` et `j6c` ne sont pas encore poussées) :
- **`proto/nyris/v1/daemon.proto`** :
  - plus hauts numéros sur `main` : `Request` 84 (`cleanup_run`), `Response` 44, `Event` 13 ;
  - sur `j6a` : 88, 45 et 14 ;
  - J6a réserve 89–125 et 46–67 pour J6b–J6e ;
  - capacités : constantes `CAP_*` de `crates/nyris-protocol/src/lib.rs`, liste `CAPABILITIES` de
    `crates/nyris-daemon/src/server.rs`, filtre des événements par `ClientCaps::forwards`.
- **`server.rs`** :
  - `dispatch` est un seul `match` ;
  - `mutates(method)` fait passer les écritures par la `WriteGate` (`state.writes.run`) ;
  - événements sur un `broadcast::Sender<v1::Event>` (`Projects::publish`, `Terminals::publish`) ;
  - opérations longues par `projects/operations.rs` (`operations::start`, `OpHandle::{progress, done, abandon}`,
    événements `OperationProgress` et `OperationDone`).
- **Migrations** : `crates/nyris-daemon/migrations/0001…0010` sur `main`, `0011_agents.sql` sur `j6a` ; elles sont
  enregistrées dans `MIGRATIONS` de `db.rs`. J7 à J9 prennent `0012` à `0014` (plans) ; **J10 prend `0015`**.
- **Forges** :
  - `forge/exec.rs` : `Cli::{Gh, Glab}`, `ForgeCall`, 4 appels simultanés, 30 s, 8 Mio, environnement par listes
    `PASSED`, `KEPT` et `SET`, stderr passé par `projects/redact.rs::redact` ;
  - `forge/budget.rs` : `Bucket::{Core, Graphql, Search}`, disjoncteur de 70 s pour la recherche, recul hors ligne
    de 60 s à 15 min, ETags ;
  - `forge/items.rs` : `search` sert `WorkItemSearch` sur le seul dépôt du projet, 12 résultats ; `parse_query`
    reconnaît `#123`, `!45` et les URL.
- **Éléments liés** :
  - colonnes `workspaces.linked_review` et `linked_issue` (migration `0010`) ;
  - `projects/mutate.rs::issue_link_ok` accepte **déjà** `linear:<espace>/<CLÉ-n>` et `jira:<site>/<CLÉ-n>` (le
    commentaire cite J10) ;
  - import d'Orca : `orca_import.rs::copy_orca_links` copie PR, MR et issues GitHub et GitLab, jamais Linear ni Jira.
- **Nettoyage** (J5e) :
  - `CleanupPolicy.orchestration_workers = 8` (booléen) et `Reason::OrchestrationWorker` (`"orchestration-worker"`)
    existent dans `upkeep/cleanup/{policy,rules}.rs` ;
  - aucune preuve ne produit encore cette raison ;
  - l'énumération `Blocker` n'a pas de bloquant d'orchestration.
- **Agents** (`j6a`) :
  - `agents/token.rs::terminal_env` pose `NYRIS_TERMINAL_ID`, `NYRIS_AGENT_TOKEN` (128 bits, hex), `NYRIS_HOOK` et
    `NYRIS_WORKSPACE_ID` ; seule l'empreinte SHA-256 est gardée (`terminals.agent_token_hash`) ;
  - `scrub_nyris_env` retire les `NYRIS_*` des enfants hors terminal ;
  - `agent.proto` : `AgentStatus::{IDLE, WORKING, BLOCKED, DONE, ERROR}`, `BlockKind::{PERMISSION, QUESTION, AUTH}` ;
  - catalogue `nyris_runtime::agents::CATALOG` (`AgentDef`, `model_flag`, `effort_flag`, `resume`) ;
  - table `agent_sessions` (`permission_mode`, `transcript_path`, `terminal_id` nul pour un chat de J7) ;
  - **aucune requête `AgentSend`** : elle viendra de J6e.
- **CLI** : `crates/nyris-cli/src/main.rs` (clap, 1 391 lignes : `status`, `term`, `project`) ; `nyris hook` caché sur
  `j6a`. Ni `cli.proto` ni `AppCommand` : ils viennent de J8a.
- **App** :
  - `view_slot.rs::make_view` ouvre une vue par sorte (`graph`, `diff`, `conflict`, `review`, espace) ;
  - `right_bar.rs::Panel::{Changes, Review, Ports}` ;
  - **aucun rail d'icônes** : il vient de J8c ;
  - `sidebar/card.rs::review_badge` (puce de PR seule) ; `sidebar/lineage.rs` ;
  - `settings_window` ne porte que « Apparence » et « Raccourcis » ;
  - `terminal/header.rs` ;
  - `nyris_ui::zoom::scaled(px, cx) -> Pixels` ;
  - thème `nyris-ui/themes/atelier.json` (`#0e0f11`, ambre `#e0a458` sur `ring`, `caret`, sélection),
    `NyrisTokens` (`agent_working`, `agent_waiting`, …).
- **Secrets** :
  - aucun crate de trousseau ;
  - `projects/redact.rs::redact` masque jetons, en-têtes d'authentification et requêtes d'URL ;
  - `private.rs` crée les dossiers en 0700 et les fichiers en 0600 ;
  - `terminals/login_env.rs` tient l'environnement du shell de connexion.
- **Dépendances** (`Cargo.toml`) : tokio 1.54, rusqlite 0.44, gpui `=0.3.0`, gpui-kit 1.0.0, prost 0.14, clap 4,
  sha2, subtle, getrandom, uuid. Aucun client HTTP direct : `reqwest` et `hyper` ne sont au lock que par transitivité.

**Ce que J10 consomme avant d'être construit.** Les plans J6b à J9 ne sont pas encore fusionnés. Leurs noms viennent
de leurs plans du 2026-12-24, et chaque plan de J10 les vérifie au Step 0 de sa tâche 1 :
- `AgentSend` et `AgentSendState` (J6e) ;
- `AgentLaunch`, `wait-for-setup`, comptes `CODEX_HOME` (J6b, J6d) ;
- `notify.rs` (J6c) ;
- `ChatCreate`, `ChatSend`, `ChatInterrupt`, la table `chats`, les cartes de permission, la bifurcation (J7a à J7f) ;
- `cli.proto`, `AppCommand`, `Caller` et le test « un humain répond », `confirm.rs`, `describe`, le rail, les skills
  livrées, `agent send|read|wait`, `workspace create` (J8a à J8c) ;
- `TextView` Markdown, liens de chemins (J9).

Si un nom a changé à la fusion, la tâche 1 du plan concerné écrit l'écart dans son en-tête, puis le suit.

**Orca** (commit `aa011193`, MIT, « Copyright (c) 2026 Lovecast Inc. », cloné hors du dépôt) :
- `src/cli/specs/orchestration*.ts` : 32 verbes, relevés un par un ;
- `src/shared/orchestration/{mailbox,approvals,dock,fleet}/`, dont :
  - `dock/worker-dock.ts` : bande des travailleurs ; 24 h, 1 h, 4 h, 4 échecs au plus ;
  - `approvals/worker-approval-time-left.ts` ;
  - `orchestration-crew.ts` : rangs `manager`, `worker`, `peer` ;
- `src/renderer/src/components/task-page/` :
  - `PaginationBar.tsx` : pages numérotées ;
  - `task-page-work-item-pagination.ts` : curseur `updatedAt` inclusif, dédoublonnage `repo:id` ;
  - `SourceBar.tsx`, `linked-issues/` ;
- `src/renderer/src/components/integrations/{task-trackers,source-control}` ;
- `src/main/jira/` : `site-credential-store.ts`, jetons chiffrés hors du JSON des sites ; `request-queue.ts` ;
  `adf-*.ts` et `markdown-adf.ts` ; `attachments/` ;
- `src/main/linear/{accounts,requests,issues,teams,projects,custom-views}` : jetons chiffrés, métadonnées lisibles
  sans ouvrir le trousseau.

La spec du 2026-12-24 a lu en outre, et ses relevés restent valables :
- les guides `src/cli/skills/guides/orchestration*.md` ;
- `orchestration-timing-budgets.ts` ;
- `nested-worker-depth.ts` ;
- le pont tmux des équipes Claude ;
- `linear-read-budget.ts`.

**Aucun code GPL lu** : ni les crates de Zed, ni Kitty, ni Ghostty. Aucune donnée d'Orca, d'agent ni de trousseau de la
machine n'a été lue.

**Mode de décision.** Le propriétaire est absent et a délégué. Ses habitudes :
- Orca tous les jours, un worktree par tâche ;
- beaucoup de Claude et de Codex en parallèle, coordonnés par la skill `orchestration` d'Orca ;
- tickets surtout sur GitHub et GitLab ;
- Mac AZERTY.

Chaque choix s'écrit `Ruling: <décision> — <pourquoi> — <coût si faux>` à l'endroit où il sert, et il est relevé au §12.
Ce qui exige vraiment le propriétaire (compte tiers, argent, accord externe) est au §13, avec une recommandation, sans
bloquer la suite. Le dépôt est public : aucun chemin, compte ni réglage du propriétaire n'apparaît ici.

**Ce qui change par rapport au 2026-12-24** (rien d'autre ne change de sens) :
1. **Numéros** dans les blocs réservés (§10.1). Les verbes de fin de vie des travailleurs passent par une requête,
   ceux de permission par une autre, et `dispatch`, `dispatch-show` et `brief` par une troisième.
2. **Jetons de Linear et Jira dans le trousseau du système** (`keyring-core` 1.1 et les magasins du système), collés dans l'app comme chez Orca.
   Ils partent vers `curl` par sa configuration sur stdin (`-K -`), jamais par l'environnement ni `argv`. La référence
   à une variable d'environnement ne reste qu'en repli, quand la machine n'a pas de trousseau (§5.15).
3. **Ancrage** sur les vrais modules :
   - la règle de nettoyage existe déjà, J10b ne fait que produire sa preuve ;
   - `issue_link_ok` accepte déjà `linear:` et `jira:` ;
   - pas de rail avant J8c ;
   - aucun `AgentSend` avant J6e.
4. **Page Tâches en pages numérotées** (forme d'Orca), plutôt que « Charger plus ».
5. **Bande d'équipe** (le « dock » d'Orca) sous l'en-tête du terminal ou du chat d'un coordinateur (J10c).
6. **Pas de nouveau champ de durée sur `CleanupPolicy`** : le booléen de J5e suffit (§5.13).

## 1. Intention

- **Un agent qui en dirige d'autres.** Un Claude ou un Codex fait ceci :
  - il découpe un travail en tâches et lance des travailleurs supervisés, chacun avec son espace, son agent, son modèle
    et son effort ;
  - il leur écrit et répond à leurs questions ;
  - il bloque une tâche sur une décision ;
  - il reçoit un compte rendu par tâche.

  Nyris réveille qui doit l'être. Personne ne scrute.
- **Savoir qui parle à qui.** Tout message qu'un agent reçoit dit qui l'envoie : l'humain, un autre agent (lequel, dans
  quel espace) ou Nyris. Un agent qui suit la CLI ne peut se faire passer ni pour un autre agent ni pour l'humain.
- **L'humain garde la main.** Aucun agent n'accorde à un autre ce que l'humain n'a pas accordé : accès complet,
  permission d'outil, confiance d'un dépôt, connexion à un service, suppression.
- **Tous ses tickets au même endroit.** La page Tâches réunit les issues et PR de GitHub et de GitLab et les issues de
  Linear et de Jira. Un clic démarre un espace et son agent depuis un élément. Chaque espace porte ses éléments liés en
  puces.
- **Rattraper ce qui s'est passé.** Un fil d'activité couvre tous les agents. Une vue par exécution montre le terminal
  de chaque travailleur en miroir.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs.** À la fin de J10, Nyris offre ceci. Les numéros de ligne renvoient à `docs/features.md` sur `main`.
1. **Orchestration dans le démon** (l. 540–543, 484) :
   - exécutions, tâches en graphe de dépendances et affectations ;
   - courrier : envoyer, lire, répondre, demander ;
   - portes de décision ;
   - travailleurs supervisés, leur cycle de vie et leur reprise après redémarrage ;
   - `nyris orchestration …` et la skill `nyris-orchestration`.
2. **Expéditeurs** prouvés par jeton (l. 548) et `nyris workspace ps` (l. 475, 546).
3. **Reports d'agents** (l. 267, 268, 400, 402, 407, 478, 479 ; J3 l. 146 ; J5e) :
   - équipes Claude en splits (`nyris claude-teams`) ;
   - `agent hooks prepare-codex` ;
   - même invite à plusieurs modèles ;
   - délégation entre fournisseurs ;
   - chat latéral ;
   - inférence de la lignée ;
   - preuve de la règle de nettoyage des travailleurs.
4. **Interface** (l. 115, 395, 536, 545) : rail « Activité » et fil, vue « Exécution » avec terminaux miroirs, bande
   d'équipe.
5. **Page Tâches** (l. 136, 137, 228, 234, 553, 556, 557) :
   - GitHub, GitLab, Linear et Jira dans une liste ;
   - filtres, pages, détail ;
   - démarrer un espace depuis un élément ;
   - puces d'éléments liés ;
   - GitHub Projects v2 ;
   - Réglages > Intégrations.
6. **Linear et Jira** (l. 486, 487, 554, 555) :
   - jetons au trousseau ;
   - lecture et écriture ;
   - `nyris linear|jira …` ;
   - skills `nyris-linear` et `nyris-jira`.
7. Toute autre ligne de J10, et tout report vers J10, est soit servie, soit déplacée avec sa raison (§11).

**Non-objectifs.** Rien n'est abandonné (« On ne sort pas l'app en v1 avec des features en moins »). Hors de J10, avec
leur jalon :
- **J11** (lien, relais) :
  - travailleurs sur un serveur appairé, fédération, `--on` ;
  - délégation vers une autre machine ;
  - fil d'activité synchronisé entre appareils ;
  - écran Tâches mobile (l. 637).
- **J13** : courrier vers les bots ; règle « exécutions d'automatisation ».
- **J14** :
  - projets multi-dépôts et dossiers de tâches (l. 133, 220, 240) ;
  - vue « feuille de route » de Projects v2 ;
  - OAuth de Linear ;
  - mot de passe de Jira Server ;
  - envoi de pièces jointes ;
  - `prepare-codex` sous WSL.

  Raisons au §11. Ces lignes attendent un compte tiers, le coffre complet ou le jalon qui les porte.

**Anti-objectifs** :
- un agent qui obtient pour un travailleur l'accès complet, une permission d'outil ou la confiance d'un dépôt sans geste
  humain ;
- un `--yes` ou un oui qui voyage par le courrier ; un expéditeur choisi par l'appelant (pas de `--from`) ;
- une scrutation : un coordinateur qui boucle sur `check`, ou un minuteur qui réveille un agent sans courrier ;
- un jeton dans la base, les réglages, un journal, `argv`, l'environnement d'un enfant ou le dépôt ;
- un texte de ticket envoyé à un agent sans l'encadré « Contenu non fiable » de J5 ;
- un terminal miroir qui redimensionne le PTY ou répond aux requêtes du terminal ;
- un travailleur tué ou relancé sans preuve (« le silence ne prouve rien ») ;
- un client HTTP dans le processus, un Node.js, du code GPL.

## 3. Contraintes

- **Numéros réservés par le coordinateur** (on n'en sort pas) :
  - `Request` 216–259, `Response` 109–129, `Event` 35–44, `AppCommand` 25–29 ;
  - migration `0015`, une seule pour tout le jalon ;
  - champs ajoutés aux messages partagés : premier numéro libre après les plans J6 à J9, **+0 à +9** (J11 prend +10–19
    et ainsi de suite).

  La table complète est au §10.1.
- **Protocole additif.** Deux fichiers neufs, importés par `daemon.proto` : `proto/nyris/v1/orchestration.proto`
  (sections `// J10a`, `// J10b`, `// J10c`) et `proto/nyris/v1/tasks.proto` (sections `// J10d`, `// J10e`). Cinq
  capacités, une par plan :
  - `orchestration.v1` ;
  - `orchestration.workers.v1` ;
  - `activity.v1` ;
  - `tasks.v1` ;
  - `trackers.v1`.

  Sans capacité, l'app masque la page et la CLI refuse avec la phrase de J8a (« Ce démon ne gère pas <capacité> »).
  `ClientCaps::forwards` ne pousse chaque événement neuf qu'aux clients qui ont déclaré sa capacité.
- **Sortie de la CLI** : règles de J8.
  - Objets JSON nus, sans l'enveloppe `{ok, result}` d'Orca, et champs seulement ajoutés.
  - Erreurs sur stderr.
  - Codes : 0, 1, 2, 3 (confirmation ou geste humain requis), 124 (délai d'une attente). Le guide traduit Orca, il ne
    le recopie pas.
- **Délais.**
  - Une requête courte s'arrête à 5 s (J8).
  - `worker-start` attend l'agent 60 s au plus (Orca) : c'est une opération longue (`operations::start`).
  - `check --wait` et `ask --wait` attendent sur les événements, `--timeout` 600 s par défaut et 1 800 s au plus,
    puis 124.
- **Dépendances.**
  - Crates neufs en dépendance directe, tous « MIT OR Apache-2.0 », pour le trousseau (§4, §5.15, §15) :
    - `keyring-core` et les trois magasins que `keyring` 4.2 tire : `apple-native-keyring-store`,
      `windows-native-keyring-store` et `zbus-secret-service-keyring-store`, aux mêmes versions. `keyring` lui-même
      n'est pas pris : sans sa feature `v1`, il ne compile pas, et `v1` impose le magasin global (plan J10e) ;
    - `zeroize`, déjà au lock par transitivité.
  - Forges par `gh` et `glab` (J5).
  - Linear et Jira par la commande `curl` du système, comme `git` : un binaire, pas un crate.
- **Pas de vue web.** Les descriptions Markdown sont rendues par le `TextView` de gpui-base (J9) ; tableaux et planches
  sont faits de composants gpui-kit.
- **Interface.**
  - Atelier : graphite `#0e0f11`, barre latérale `#121316`.
  - Un seul accent ambre `#e0a458`, réservé au focus, au non-lu, à un setup en cours et à la ligne de dépôt.
  - Dense, clavier d'abord, textes en français.
  - Toute taille passe par `zoom::scaled`.
- **Licences.** Valeurs et règles d'Orca créditées dans `THIRD_PARTY_NOTICES.md` :
  - modèle exécution, tâche, affectation, porte ;
  - verbes ;
  - budgets : 60 s, 600 s, 1 800 s, 2 min, profondeur 4, 3 échecs, 4 requêtes par fournisseur, 20 s de lecture ;
  - forme du préambule ;
  - règle « le statut ne réveille pas » ;
  - pont tmux ;
  - règles de recherche de Jira ;
  - ADF ↔ Markdown ;
  - bande d'équipe ;
  - pagination.
- **Machine.** macOS 27 AZERTY, Linux et Windows en CI. Au plus deux agents lourds pendant la construction (règle de
  J5).

## 4. Approches envisagées et choix

**Où vit l'orchestration**

| | Pour | Contre |
|---|---|---|
| Outils des agents seuls (sous-agents de Claude, `codex exec`) | rien à bâtir | un fournisseur par arbre, aucun suivi, rien à l'écran |
| Nyris serveur MCP d'orchestration | outils typés | un serveur à déclarer par agent (J8 §4 l'a écarté) |
| **Modèle d'Orca dans le démon, piloté par `nyris orchestration` et une skill** | les agents du propriétaire connaissent ces verbes ; le démon possède l'état ; un travailleur peut tourner en terminal ou en chat | un modèle riche à tenir |

Ruling: le modèle d'Orca (exécution, tâche, affectation, courrier, porte) vit dans le démon, ses verbes dans `nyris
orchestration` — c'est l'outil que les agents du propriétaire utilisent chaque jour, et les mêmes verbes gardent leur
mémoire — coût si faux : un modèle riche à maintenir ; la fédération attend J11.

**Comment réveiller un agent**

| | Pour | Contre |
|---|---|---|
| L'agent scrute (`check --wait` en boucle) | simple | brûle des tours ; Orca l'interdit |
| **Le démon livre un pointeur par `AgentSend { when_idle }` (J6e) ou `ChatSend` (J7a)** | un seul chemin d'injection, déjà gardé | une ligne tapée dans le terminal de l'agent |

Ruling: le réveil passe par `AgentSend` et `ChatSend`, aucune voie neuve — J6e attend déjà le repos, encadre le collage
et suit la livraison — coût si faux : une ligne visible dans le terminal à chaque réveil.

**Comment parler à Linear et Jira** (Linear n'a pas de CLI officielle)

| | Pour | Contre |
|---|---|---|
| Crate HTTP (`reqwest`, `ureq`) | requêtes typées | pile TLS à choisir avant J12, contraire à J5–J9 |
| CLI tierces (`acli`, CLI communautaires) | leur propre connexion | rien d'officiel pour Linear, `acli` ne sert pas Jira Data Center |
| Reporter en J12 (pile réseau) | aucune exception | la page Tâches sans deux sources sur quatre pendant deux jalons |
| **`curl` du système, configuration et jeton sur stdin (`-K -`)** | présent sur les trois OS ; ni `argv` ni environnement ne portent le jeton ; aucun crate réseau | une exception nommée à « pas de client HTTP » |

Ruling: Linear et Jira passent par la commande `curl` du système, et le jeton n'arrive à `curl` que par sa
configuration lue sur stdin — c'est la même place que `git`, `gh` et `glab`, et c'est la forme que J14d prévoyait —
coût si faux : une exception à « pas de client HTTP » ; si J12 change de pile, `net/curl.rs` (§5.15) est le seul point
à remplacer.

**Où garder les jetons** (règle du coordinateur : « jetons dans le trousseau du système »)

| | Pour | Contre |
|---|---|---|
| Variable d'environnement nommée dans les réglages (spec du 24) | aucun crate | le jeton est dans chaque shell et visible par `ps eww` ; contraire à la règle |
| Fichier chiffré à côté de la base (forme d'Orca, `safeStorage`) | pas d'invite du trousseau | une clé de chiffrement à ranger quelque part : le trousseau, de toute façon |
| **Trousseau du système par `keyring-core` 1.1 et trois magasins** (Keychain, Gestionnaire d'identifiants, Secret Service) | règle du coordinateur ; J14d le choisit déjà | un crate neuf ; une invite du trousseau à chaque nouveau binaire non signé (§13 Q1) |

Ruling: les jetons de Linear et de Jira vivent dans le trousseau du système, écrits par le démon au moment où
l'humain les colle dans l'app, et lus seulement pour l'appel `curl` qui en a besoin — c'est la règle du coordinateur et
la forme de J14d ; un jeton hors de l'environnement ne fuit plus vers chaque shell — coût si faux : J14d doit reprendre
ce magasin au lieu de le créer (`vault/store.rs` posé ici, §14).

Ruling: si aucun trousseau n'existe (Linux sans Secret Service, session SSH), le repli est un fichier
`<NYRIS_HOME>/secrets/tracker-<id>` en 0600, dans un dossier en 0700, et jamais l'environnement ; l'app le dit en clair
à la connexion — un serveur Linux sans bureau doit pouvoir lire ses tickets, et une variable d'environnement finirait
dans chaque shell et chaque transcription d'agent (relecture, sécurité 5) — coût si faux : un secret en clair sur
disque, protégé seulement par les droits du fichier, sur ces seules machines.

**Chats travailleurs**

J7 §5.2 retire les `NYRIS_*` des enfants d'un chat. Un agent en chat ne pourrait donc pas prouver qui il est.

Ruling: chaque processus de chat reçoit `NYRIS_CHAT_ID` et un `NYRIS_AGENT_TOKEN` neuf de 128 bits ; seule leur
empreinte est gardée, dans `chats.agent_token_hash` — c'est la même preuve qu'un terminal (J6 §5.3), et `nyris hook`
l'ignore faute de `NYRIS_TERMINAL_ID` — coût si faux : une seconde exception à J7 §5.2, après `NYRIS_CLI`.

**Pagination de la page Tâches**

Ruling: pages numérotées de 50 éléments, sur un curseur `updatedAt` inclusif et un dédoublonnage `source:id` (forme
d'Orca) — le propriétaire a cette barre de pages dans les doigts, et un curseur inclusif ne perd pas les éléments
d'horodatage égal — coût si faux : une page lointaine se charge en plusieurs appels ; « Charger plus » se remet en une
tâche.

## 5. Design détaillé

### 5.1 Vocabulaire

- **Exécution** (Run d'Orca) : un espace de noms et sa boîte `run:<id>`, lié à un **coordinateur**, l'agent ou
  l'humain qui l'a créé.
- **Tâche d'orchestration** : un travail avec une consigne, des dépendances et un état.
- **Affectation** (Dispatch) : une tentative d'une tâche par un **travailleur**, c'est-à-dire un agent que Nyris lance
  et supervise.
- **Porte** : une question qui bloque une tâche jusqu'à sa résolution.
- **Courrier** : un message entre boîtes. Adresses :
  - `run:<id>`, `dispatch:<id>`, `terminal:<id>`, `chat:<id>` ;
  - groupes `@all`, `@idle`, `@claude`, `@codex`, `@workspace:<id>`.
- **Réveil** : la ligne que Nyris fait arriver à un agent au repos pour qu'il lise son courrier.
- **Expéditeur** : il prend l'une de ces formes :
  - `human` : l'app, ou la CLI quand le test de J8 dit qu'un humain répond ;
  - `agent` : un terminal ou un chat prouvé par jeton, avec un agent reconnu ;
  - `process` : un terminal prouvé, sans agent ;
  - `external` : pas de jeton ;
  - `nyris` : le démon lui-même.
- **Élément** : une ligne de la page Tâches (PR, MR, issue de GitHub ou GitLab, issue de Linear ou de Jira). À ne pas
  confondre avec une tâche d'orchestration.
- **Source** : une forge d'un projet, un espace de travail Linear ou un site Jira.

### 5.2 Identité de l'appelant et expéditeurs (l. 548)

- **Preuve.**
  - Toute requête d'orchestration porte `OrchCaller { terminal_id, chat_id, token, human }` (champ 1 des requêtes de
    `orchestration.proto`) ; `AgentMessage` de J8b le reçoit en champ 7. **Le démon décide qui appelle** par
    l'ascendance du pair (`ConnHandle.peer`, J8a) ; le jeton prouve un chat et contre-vérifie le terminal (§15, Q1).
  - Le démon compare l'empreinte SHA-256 du jeton, en temps constant (`subtle`, déjà au lock), à
    `terminals.agent_token_hash` (J6a, `agents/token.rs::check`) ou à `chats.agent_token_hash`. Un jeton faux donne
    `bad_agent_token` (code de J6).
  - L'expéditeur s'en déduit :
    - `agent` si J6 voit un agent au premier plan du terminal, ou si c'est un chat ;
    - `process` si le terminal est prouvé sans agent ;
    - `external` sans jeton.
  - `human` est déclaré par la CLI selon le test de J8. Le démon le tient pour faux quand la requête vient d'un chat ou
    d'un **terminal marqué** : un terminal ouvert par la CLI, ou un terminal où J6 a vu un agent (J8 §5.2).
- **Ce que prouve le jeton.** Le jeton prouve un agent qui suit la CLI, pas un processus hostile : `ps eww` et
  `/proc/<pid>/environ` montrent l'environnement à tout processus du même utilisateur. Contre un agent qui suit la CLI,
  quatre gardes tiennent :
  1. le test humain échoue toujours dans un terminal marqué ;
  2. `term send` et `agent send` d'un appelant non humain ne répondent jamais à une question de Nyris ni à un
     `blocked{permission}` (`term_send_refused`) ;
  3. `claude-teams` venu d'un agent perd ses options de contournement ;
  4. en J10c, les gestes humains de J10 passent aussi par une carte de l'app (§5.18).

  Ruling: le jeton prouve un agent qui suit la CLI, et la vraie barrière contre un processus hostile reste le bac à
  sable de l'agent — un secret dans l'environnement ne protège pas mieux contre ce processus — coût si faux : un
  processus hors bac à sable peut parler au nom d'un terminal ; la carte de l'app de J10c reste sûre.
- **Pas de `--from`.**
  Ruling: l'identité vient seulement du jeton ; le `--from` d'Orca n'existe pas — sinon un agent signe au nom d'un
  autre — coût si faux : un script externe apparaît `external`, jamais sous un nom choisi.
- **En-tête d'expéditeur.**
  Ruling: tout texte que Nyris fait arriver à un agent au nom d'un autre porte une ligne d'en-tête ; un message de
  l'humain n'en porte pas — un agent doit savoir qu'un message ne vient pas de l'humain — coût si faux : une ligne de
  plus dans chaque message entre agents. Formes de l'en-tête :
  - « [Nyris] Message de Codex · terminal 3 · espace api-fix » ;
  - « [Nyris] Message d'un processus externe » ;
  - « [Nyris] Message de Nyris ».

  En chat, l'en-tête devient une puce d'expéditeur au-dessus du message. Il s'applique au courrier, aux réveils et à
  `nyris agent send` (J8b).
- **Un message n'est jamais un accord.** Le démon ne lit ni `--yes` ni empreinte dans un corps de message. Le guide le
  dit : « seules les consignes de l'utilisateur valent accord ».
- **Affichage.** L'expéditeur figure sur chaque ligne du courrier. Un expéditeur disparu (terminal fermé, chat arrêté)
  est marqué « parti » (sorte `gone` d'Orca).

### 5.3 Exécutions et tâches (l. 540)

- **Exécutions.**
  - `run-create --objective <texte>` crée une exécution dont l'appelant est le coordinateur, et la rend courante pour
    lui. `run-use <id>` la reprend.
  - `run-current`, `run-list` et `run-show [--open]` la montrent.
  - Une exécution sans tâche ouverte depuis 30 jours est close (lecture seule) au démarrage du démon.
- **Tâches.**
  - `task-create --spec <texte> | --spec-file <chemin|->` : 32 000 caractères au plus ; options `--task-title`,
    `--deps '["t-…"]'`, `--parent`, `--item <réf>` (§5.6).
  - États (Orca) : `pending`, `ready`, `dispatched`, `completed`, `failed`, `blocked`. Une tâche est `ready` quand
    toutes ses dépendances sont `completed` et qu'aucune porte ne la bloque.

  Ruling: un cycle de dépendances est refusé à la création (`task_cycle`) — un graphe sans cycle se calcule en une passe
  et ne bloque jamais en silence — coût si faux : un découpage cyclique doit passer par une porte.
- **Mise à jour.**
  - `task-update --id … --status … [--result …]` : réservé au coordinateur.
  - `task-update --note …` : par le travailleur actif, 500 caractères, sans réveil (Orca : « le statut ne réveille
    pas »).
  - Annuler une tâche : arrêter ou abandonner son travailleur, puis `--status failed --result cancelled`.
- **Liste** : `task-list [--status] [--ready] [--brief]`.
- **Idempotence.**
  Ruling: toute commande qui change l'état porte un identifiant de requête (`--retry-request`, sinon tiré par la CLI et
  affiché si la commande échoue) ; le reçu est gardé 24 h ; `request-show` rend `completed`, `pending`,
  `outcome_unknown` ou `absent` — c'est la règle d'Orca, et un agent qui relance après un délai ne doit pas lancer un
  second travailleur — coût si faux : une table de plus, purgée chaque heure.
- **`reset --all | --tasks | --messages`** : c'est une commande destructive de J8. Un humain qui répond reçoit une
  question ; sinon `--yes` est exigé, faute de quoi la commande sort avec 3.
- **Qui commande une exécution.**
  Ruling: les gestes de commande sont réservés au coordinateur de l'exécution ou d'une exécution ancêtre, ou à
  l'humain — sans cela, le jeton n'empêche rien (un travailleur lèverait sa propre porte, deux coordinateurs se
  reprendraient la main sans fin) — coût si faux : un coordinateur bloqué ne se remplace pas sans l'humain. En détail :
  - un travailleur ne prend jamais sa propre exécution ni celle d'un ancêtre : `run-use` sort avec
    `not_run_coordinator` (règle d'Orca) ;
  - prendre la place d'un coordinateur agent vivant exige l'humain, sinon la commande sort avec 3 ;
  - `gate-resolve` (porte non `--human`), `task-update --status` et `worker-*` n'acceptent que ce coordinateur ou
    l'humain, jamais l'affectation qui a posé la porte ni celle qu'elle bloque ;
  - `reset` venu d'un agent ne touche que les exécutions qu'il coordonne, et `--all` est réservé à l'humain.

### 5.4 Courrier et réveil (l. 542)

- **Envoyer.**
  - Forme : `send --to <adresse> --subject … [--body … | --body-file …] [--type
    status|message|question|escalation|worker_done] [--thread-id] [--task-id --dispatch-id] [--files-modified …]
    [--report-path …] [--interrupt]`.
  - Type par défaut : `status`.
  - Corps de 64 Kio au plus, sinon `mail_too_large`.
  - Un groupe n'atteint que les affectations vivantes de l'exécution de l'expéditeur, jamais son coordinateur ; hors
    exécution, `group_needs_run`.
- **Portée.**
  Ruling: venu d'un appelant non humain, `send` n'atteint que son graphe d'exécution (`not_in_run` sinon) — sans
  cela, un travailleur empoisonné par un dépôt dicterait des commandes à un agent sans garde — coût si faux : un agent
  hors exécution se joint par `agent send`, qui reste. En détail :
  - le graphe d'exécution comprend le coordinateur, les travailleurs et leurs descendants ;
  - `--interrupt` est réservé au coordinateur, vers ses propres affectations ;
  - un message d'agent vers un agent que J6 voit en accès complet ou en `bypassPermissions`
    (`agent_sessions.permission_mode`) porte l'encadré « Contenu non fiable », par `orchestration send` comme par
    `agent send`.
- **Lire.**
  - `check` rend le plus ancien lot non lu et le marque traité.
  - `--peek` et `--all` ne marquent rien.
  - `--wait [--timeout]` attend.
  - `reply --id <message> --body …` répond et réveille le demandeur.
  - `inbox [--run|--terminal] [--limit] [--full]` relit ce qui est déjà traité.
- **Demander.** `ask --question … [--options a,b]` va d'un travailleur à son coordinateur. La commande rend la main
  aussitôt : le travailleur finit son tour, et Nyris le réveille avec la réponse. `--wait` bloque à la place.
- **Réveil.** Il part à l'arrivée d'un message, sauf pour un `status` sans `--thread-id`.
  - Terminal : un **pointeur** (ci-dessous).
  - Chat : `ChatSend` du message entier, 8 000 caractères au plus (sinon, la commande `check`). Mode `queue` ; `now`
    seulement après un `ChatInterrupt` ; jamais `steer`.
  - Humain : notification de J6c en J10a, ligne d'activité en J10c, jamais de texte injecté.
- **Pointeur de réveil.**
  Ruling: le réveil d'un terminal est un pointeur idempotent tenu par l'orchestration, jamais le corps du message —
  J6e ne tient qu'un envoi en attente par terminal, l'abandonne à 30 min et le perd au redémarrage ; un pointeur se
  rejoue sans doublon — coût si faux : l'agent lance `check` pour lire le corps. Le pointeur :
  - texte : « [Nyris] 2 messages non lus, dernier de Codex · terminal 3 : lancez "$NYRIS_CLI" orchestration check »
    (forme d'Orca) ;
  - réarmé à chaque passage au repos tant que la boîte a du non-lu, à l'expiration des 30 min de J6e, et au démarrage
    du démon ;
  - ne part que si aucun autre envoi n'attend sur ce terminal, et si l'utilisateur n'y a rien tapé depuis 3 s.
- **Plafond.**
  Ruling: au plus 20 réveils par heure et par paire expéditeur–destinataire d'agents ; au-delà, le courrier est gardé
  sans réveil et une ligne d'activité le dit ; le guide reprend « never send acknowledgements » d'Orca — deux agents
  qui se remercient se réveilleraient sans fin — coût si faux : un échange intense perd ses réveils.
- **Interrompre** (`--interrupt`) :
  - chat : `ChatInterrupt`, puis le message ;
  - terminal : la touche d'interruption du catalogue, seulement si J6 voit l'agent `working`, jamais `blocked`.
    Échap pour Claude et Codex : à vérifier au plan, par leur aide.

### 5.5 Portes (l. 543)

- `gate-create --task <id> --question … [--options '["a","b"]'] [--human]` bloque la tâche.
- `gate-resolve --id … --resolution …` la débloque et réveille le demandeur.
- `gate-list [--task] [--status] [--run]` les liste.

Ruling: une porte `--human` ne se résout que par l'humain (app, ou CLI quand un humain répond), sinon 3 et
`gate_human_only` — une décision que le coordinateur a lui-même confiée à l'humain ne doit pas être tranchée par un
agent — coût si faux : aucun. La porte apparaît en carte « Décision requise », avec ses options en boutons (J10c) ; en
J10a, par la notification de J6c.

### 5.6 Travailleurs supervisés (l. 540, 541)

- **Démarrer.**
  - Forme : `worker-start (--task <id> | --spec … | --spec-file …) (--agent <id> | --terminal <id>) [--worktree
    current|<sélecteur>|new-child|new-top-level] [--project] [--model [--effort]] [--permission default|edits]
    [--full-access] [--surface terminal|chat] [--item <réf>] [--name] [--base-branch] [--setup run|skip|inherit]
    [--keep-open] [--retry-of <dispatch>] [--timeout]`.
  - Sans exécution liée, `--spec` crée une exécution au nom de la tâche.
  - `--effort` exige `--model`.
  - `--surface` est un ajout de Nyris ; sans lui, la surface par défaut de l'agent (J7) décide.
- **Où.**
  - `current` : l'espace de l'appelant.
  - Un sélecteur de J8 : un espace existant.
  - `new-child` : un nouvel espace, enfant de celui de l'appelant.
  - `new-top-level --project <sélecteur>` : un nouvel espace sans parent.

  La création passe par `WorkspaceCreate` (J3c, `projects/create.rs`) et attend le setup (J6).
- **Comment.**
  - `AgentLaunch` (J6b) ou `ChatCreate` (J7a), avec modèle et effort (`AgentDef.model_flag`, `effort_flag`).
  - L'invite est le **préambule** (forme d'Orca), puis la consigne. Le préambule donne :
    - les identifiants ;
    - le coordinateur ;
    - comment demander (`ask`) ;
    - comment signaler un blocage (`send --type escalation`) ;
    - comment rendre compte (`send --type worker_done --outcome succeeded|failed`) ;
    - la règle des progrès (`task-update --note`).
  - `--terminal <id>` adopte un agent existant : le préambule lui arrive par `AgentSend`.
  - `dispatch`, `dispatch-show` et `brief` montrent et réinjectent le préambule.
- **Tickets dans une consigne.**
  Ruling: l'encadré « Contenu non fiable » n'est posé que quand Nyris insère lui-même le ticket — par `--item <réf>` de
  `worker-start` et `task-create`, ou par « Démarrer un espace » — et le guide demande `--item` plutôt qu'une copie —
  le démon ne peut pas savoir qu'un texte libre cite un ticket — coût si faux : un coordinateur qui recopie un ticket à
  la main le fait passer sans encadré. Un nom de branche ou d'espace tiré d'un ticket passe par
  `git check-ref-format --branch`, sans `-` en tête ; s'il est refusé, le nom est tiré de la clé.
- **Codex en bac à sable.**
  Ruling: le préambule d'un travailleur Codex dit de relancer `nyris` avec la permission élevée de l'agent, et propose
  une règle de préfixe pour `"$NYRIS_CLI" orchestration` (forme à vérifier au plan par `codex --help`) ; Nyris ne touche
  jamais au bac à sable — en `workspace-write`, seatbelt coupe le socket (`daemon_access_denied`), et élargir le bac à
  sable sans l'humain serait pire — coût si faux : des clics d'élévation tant que la règle n'est pas acceptée ; la
  vérification manuelle les compte.
- **Confiance du dépôt.**
  Ruling: un agent appelant ne satisfait jamais la confiance des scripts de setup (J3c `hook_trust`,
  `projects/trust.rs`) ni celle d'un chat (J7) ; le travailleur attend, et `worker-show` montre « attend l'humain :
  confiance du dépôt » — approuver un programme venu d'un dépôt est un geste humain — coût si faux : un clic de plus au
  premier travailleur d'un dépôt neuf.
- **Prêt.** L'affectation est `ready` quand J6e confirme la livraison du préambule (empreinte égale) ou que le chat a
  pris le tour. 60 s au plus, sinon `agent_readiness_timeout`.
- **Rendre compte.**
  - `worker_done` n'est accepté que de l'affectation elle-même (son jeton), sinon `not_dispatch_owner`.
  - `succeeded` termine la tâche ; `failed` l'échoue.
- **Fin sans compte rendu.** L'agent quitte : l'affectation passe `failed` (`exited`), la tâche redevient `ready` et
  une `escalation` part au coordinateur. Une reprise impossible après un redémarrage donne `lost`.

  Ruling: le silence, un délai ou une vie « invérifiable » ne prouvent jamais une fin, et rien n'est arrêté ni relancé
  sans preuve — c'est la règle d'Orca, et deux agents sur un espace se marchent dessus — coût si faux : des travailleurs
  `unverifiable` à régler à la main.
- **Courses et redémarrages.**
  Ruling: quatre cas sont tranchés — sans eux, un reçu reste `pending` sans fin, et chaque redémarrage compte comme un
  échec — coût si faux : des affectations à régler à la main :
  1. un `worker-start` coupé par un redémarrage devient `outcome_unknown`, avec ses ressources laissées ;
  2. `lost` garde la tâche `dispatched` et escalade ; seuls le coordinateur ou l'humain l'abandonnent ;
  3. un chat arrêté par le démon lui-même reprend sa session et garde l'affectation, sans compter au disjoncteur ;
  4. un travailleur muet depuis 30 min donne une ligne d'activité et une escalade, sans arrêt.
- **Disjoncteur.**
  Ruling: 3 échecs de suite sur la chaîne d'une tâche l'échouent (`circuit_broken`) ; comptent un échec de démarrage
  et une sortie sans compte rendu, pas un `worker_done --outcome failed` — c'est la forme d'Orca, et elle évite qu'un
  agent qui plante relance sans fin — coût si faux : un agent instable échoue sa tâche plus tôt.
- **Observer.**
  - `worker-show --dispatch` : état, vie `live|exited|unverifiable`, attente humaine (`blocked{permission|question|auth}`)
    et `next`.
  - `worker-read --dispatch [--source auto|transcript|terminal] [--limit]` lit la transcription de J6 ou de J7, sinon
    le terminal.
  - `worker-list [--run] [--state]`.
- **Fin de vie** (Orca) :
  - un `worker_done` accepté arme la fermeture 2 min plus tard si l'agent est au repos ; la session reste, et un `send`
    la rouvre par reprise ;
  - `--keep-open` ou `worker-keep-open` : jamais fermé seul ; un travailleur dans un nouvel espace est gardé ouvert par
    défaut ;
  - `worker-stop` est destructif (J8) ; sans preuve d'arrêt, `stop_unknown` ;
  - `worker-release` est destructif : il ferme un travailleur réglé ;
  - `worker-abandon` règle l'affectation sans toucher aux processus ;
  - `worker-retain` est un alias caché ;
  - aucune de ces commandes ne supprime un espace : c'est le rôle du nettoyage (§5.13).
- **Bornes.**
  Ruling: profondeur 4, 8 travailleurs vivants par exécution, 16 en tout, `worker_limit` au-delà ; les réglages
  `orchestration.maxDepth`, `maxLiveWorkers` et `maxLiveWorkersPerRun` ne s'écrivent que depuis l'app, et tout agent
  lancé par un agent (`agent launch`, coéquipiers, travailleurs) compte — chaque agent pèse sur la machine, et Orca
  interdit aux travailleurs de lever leur plafond — coût si faux : une grosse exécution attend son tour.

### 5.7 Permissions, `approve` et `deny` (l. 543)

- **Au lancement.**
  Ruling: un travailleur part avec la permission par défaut de sa CLI ou avec `--permission edits` ; l'accès complet
  n'est possible que si un humain répond, et `--yes` n'y suffit pas (`confirmation_required`, sortie 3) — un
  coordinateur qui multiplie des agents sans garde est la pente la plus raide de J10 — coût si faux : un clic humain par
  travailleur en accès complet.
- **Pas d'adoption pour contourner.**
  Ruling: un agent ne peut pas adopter comme travailleur (`--terminal`, `dispatch --inject`) un agent que J6 voit en
  accès complet ou en `bypassPermissions` ; la commande sort avec 3 ; l'humain le peut — sinon la règle précédente est
  vide — coût si faux : aucun.
- **Question de permission.** Quand J6 ou J7 voit un travailleur `blocked{permission}`, une `escalation` part au
  coordinateur avec l'identifiant de la demande, l'outil et la commande.
- **`deny --dispatch --prompt <id> --reason …`** :
  - chat : « refuser une fois » par le protocole de J7 ;
  - terminal : l'option « refuser » de la question, sinon la touche de refus du catalogue (à vérifier au plan pour
    Claude et Codex), sinon `deny_unsupported`.

  Ruling: en terminal, la touche ne part que si J6 voit encore la même demande (même session, même `since_ms`) et que
  l'utilisateur n'a rien tapé depuis 1 s, sinon `deny_stale` — une touche ne doit répondre qu'à la question qu'elle
  vise — coût si faux : un refus perdu, que la raison envoyée en courrier rattrape.
- **`approve --dispatch --prompt <id> --reason …`.**
  Ruling: `approve` n'est qu'une proposition ; la carte « Le coordinateur propose d'autoriser : <outil, commande> —
  <raison> » arrive à l'humain avec « Autoriser une fois » et « Refuser » ; outil et commande sont tirés de la demande
  enregistrée par J6 ou J7, jamais des arguments du coordinateur ; la commande rend `proposed` — la permission d'outil
  est le consentement de l'humain ; Orca la laisse aux coordinateurs derrière un réglage, que Nyris ne reprend pas —
  coût si faux : plus de clics qu'Orca.

  En J10b, la proposition part par la notification de J6c, qui ouvre le terminal ou le chat du travailleur ; la carte
  arrive en J10c.
- `term send` et `agent send` d'un appelant non humain vers un travailleur `blocked{permission}` sont refusés
  (`term_send_refused`).

### 5.8 `nyris workspace ps` (l. 475, 546)

`nyris workspace ps [--since 7d] [--limit n] [--agent-wait]` (alias `worktree ps`) donne :
- une ligne par espace : projet, PR et issue liées, exécution et tâche ;
- puis une ligne par agent : agent, état J6, ce qu'on lui a demandé en dernier, ce qu'il a dit en dernier.

Ruling: ces deux textes sont lus à la demande dans la transcription (`agent_sessions.transcript_path`) ou l'historique
de J7, sur 256 Kio de fin de fichier et 120 caractères, et ne sont jamais gardés en base — J6 ne garde de l'invite
qu'une empreinte et un titre — coût si faux : une lecture de fichiers à chaque appel (budget au §6).

### 5.9 Consentement : récapitulatif

| Action venue d'un agent | Règle |
|---|---|
| `worker-start --full-access`, adopter un agent en accès complet | humain seulement, sortie 3, `--yes` sans effet |
| confiance des scripts de setup ou d'un chat | jamais par un agent : le travailleur attend |
| permission d'outil d'un travailleur | `approve` = proposition ; `deny` direct et lié à sa question |
| porte `--human` | humain seulement |
| `send` hors de son graphe ; `--interrupt` | `not_in_run` ; `--interrupt` au seul coordinateur |
| message vers un agent en accès complet | encadré « Contenu non fiable » |
| `run-use`, `gate-resolve`, `task-update --status`, `worker-*` | coordinateur (ou ancêtre), ou humain |
| `reset --all` | humain seulement |
| `worker-stop`, `worker-release`, `reset`, `linear\|jira comment delete` | destructives de J8 (question, ou `--yes`) |
| connecter, modifier, retirer une source Linear ou Jira ; lire son jeton | humain seulement, aucune option ne contourne ; le jeton n'est jamais rendu |
| bornes `orchestration.*` | app seulement |
| texte de ticket ou de forge dans une invite | toujours encadré |

### 5.10 Lignée (J3 §8, l. 146)

Ruling: un espace créé depuis un terminal ou un chat de Nyris (`nyris workspace create`, `worker-start new-child`) a
pour parent l'espace de l'appelant (`NYRIS_WORKSPACE_ID`, ou l'espace du chat), sauf avec `--no-parent`
(`WorkspaceCreate.no_parent`) — c'est l'inférence que J3 a reportée, et Orca range de même un travailleur sous son
coordinateur — coût si faux : un espace voulu à part demande l'option.

Le parent est écrit par `WorkspaceCreate.parent_id` (champ 9, déjà là). `sidebar/lineage.rs` l'affiche sans
changement. L'espace d'un travailleur porte `Workspace.created_by_dispatch`, et sa carte dit « Travailleur de
<exécution> ».

### 5.11 Équipes Claude et `prepare-codex` (l. 267, 268, 478, 479)

- **`nyris claude-teams [arguments de claude…]`**, dans un terminal de Nyris (sinon `not_an_agent_terminal`).
  - Il lance `claude` avec `CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS=1`, une cale `tmux` en tête du `PATH` (un script qui
    appelle `"$NYRIS_CLI" tmux …` par chemin absolu) et un `TMUX` factice (forme d'Orca).
  - Verbes servis : ceux d'Orca, dont `split-window`, `send-keys`, `capture-pane`, `list-panes`, `kill-pane`,
    `display-message`, `has-session` et les alias courts.
  - `split-window` crée un panneau de l'onglet par le relais de J8a. Chaque coéquipier est un terminal suivi par J6,
    marqué, et compté dans les bornes.
  - `TerminalInfo.team_id` porte l'équipe.

  Ruling: le pont tmux ne vise que les panneaux de sa propre équipe — `send-keys` tape dans un terminal, il ne doit pas
  atteindre ceux de l'utilisateur — coût si faux : aucun.
- Lancé par un agent, `claude-teams` retire `--dangerously-skip-permissions`, `--allow-dangerously-skip-permissions`
  et `--permission-mode bypassPermissions`, et le dit sur stderr.
- Sous Windows : `--teammate-mode in-process`.
- Le menu « Nouvel agent » gagne l'entrée « Claude (équipes) ».
- **`nyris agent hooks prepare-codex [--account <id>]`** refait l'approbation de J6 §5.5 sans l'app, pour un
  `CODEX_HOME` :
  - seulement les entrées posées par Nyris, à empreinte égale ;
  - refus si l'intégration est coupée (`integration_disabled`) ;
  - `worker-start --agent codex` l'appelle avant de lancer ;
  - WSL → J14.

### 5.12 Plusieurs modèles, délégation, chat latéral (l. 400, 402, 407)

- **Même invite à plusieurs modèles** (T3 Code). Dans « Nouvel agent… » et « Nouvel espace », ⇧-clic sélectionne
  plusieurs modèles. Nyris crée alors :
  - une exécution sans coordinateur agent (l'humain la coordonne) ;
  - une tâche de même consigne par modèle, chacune dans un espace `<nom>-<modèle>` gardé ouvert.

  La vue Exécution les montre côte à côte, avec le diff de chaque espace (J5b).
- **Délégation entre fournisseurs** (T3 Code `delegate_task`). Un agent délègue par `worker-start --agent <autre>
  [--model] --keep-open`. Dans le composer de J7d, une puce `@<modèle>` ajoute le bloc « Délègue à : <agent>, modèle
  <modèle> », que le guide sait lire.
- **Chat latéral.** « Demander dans un chat latéral » bifurque la session au tour courant (J7) dans un split à droite,
  avec le passage cité. Un agent sans bifurcation reçoit un nouveau chat avec la citation seule.

Ruling: ces trois fonctions passent par ce qui existe (exécution, `worker-start`, bifurcation de J7), sans outil
`delegate_task` dédié — moins de surface à tenir — coût si faux : la délégation reste une consigne lue par le guide.

### 5.13 Nettoyage (J5e)

- J10b ne fait que produire la preuve de la règle `orchestration_workers` de J5e :
  `upkeep/cleanup/evidence.rs` ajoute `Reason::OrchestrationWorker` à un espace dont `created_by_dispatch` est posé,
  dont l'affectation est réglée et libérée depuis 24 h, et qui n'a plus de terminal vivant.
- Bloquant neuf `Blocker::OrchestrationWorkerActive` (`"orchestration-worker-active"`, cause « travailleur actif »),
  rangé après `LiveAgent` : une affectation non réglée dans l'espace.

Ruling: aucun champ de durée n'est ajouté à `CleanupPolicy` ; le délai est une constante de 24 h — le booléen de J5e
existe déjà, désactivé par défaut comme chez Orca — coût si faux : un champ +0 de `CleanupPolicy` (§10.1) le rendrait
réglable.

### 5.14 Page Tâches : forges (l. 228, 234, 553, 556, 557)

- **Accès.** Une entrée « Tâches » du rail de J8c ouvre la vue typée `tasks` (`view_slot.rs::make_view`). La palette
  offre aussi « Tâches ».
- **Sources.**
  - Barre de sources : GitHub et GitLab des projets, espaces Linear, sites Jira.
  - Portée « ce projet » ou « tous les projets ».
  - La dernière source est retenue par projet, dans `daemon_settings` (`tasks.lastSource`).
  - Une source peut être masquée dans Réglages > Intégrations.
- **Liste.**
  - Une ligne par élément : icône de source, clé (`#412`, `!45`, `ABC-123`), titre, état en mot, assigné,
    étiquettes, date de mise à jour.
  - Une puce « Dans un espace » ouvre l'espace lié à l'élément.
  - Filtres : ouvert ou fermé, assigné à moi, créé par moi, étiquette, équipe ou projet, « dans un espace ».
  - Recherche : texte, `#123`, `!45`, URL et clé, avec les règles de `forge/items.rs::parse_query`, élargies aux clés
    Linear et Jira.
  - **Pages numérotées** de 50 éléments, 1 000 éléments au plus en mémoire (§4).
- **Transport.**
  - `gh` et `glab` par `forge/exec.rs`, cache de 60 s.
  - `WorkItemSearch` de J5d reste pour le dialogue de création. La page a ses propres requêtes (`TaskItemsList`), qui
    rendent un `TaskItem` plus riche que `WorkItem`.

  Ruling: la portée « tous les projets » fait un seul `gh search issues|prs` (et un seul `glab api /issues?scope=…`)
  pour tous les dépôts, dans le seau `Bucket::Search` de `forge/budget.rs` ; la portée « ce projet » fait `gh issue
  list` et `gh pr list` ; les mutations de Projects v2 passent une à la fois — 12 distants GitHub et 10 GitLab chez le
  propriétaire, et un quota de recherche bas — coût si faux : un glisser rapide de plusieurs cartes s'applique en file.
- **Détail** (l. 234), en panneau à droite :
  - description Markdown (`TextView`) et commentaires ;
  - champs modifiables : état, assigné, étiquettes, jalon ;
  - ajout de commentaire ;
  - « Démarrer un espace », « Ouvrir dans le navigateur », « Copier la clé ».

  Une PR renvoie à la page de PR de J5d.
- **Démarrer un espace** depuis un élément : dialogue de J5d (modes Smart, GitHub, GitLab, puis Linear et Jira en
  J10e), avec « Lancer un agent ». L'invite cite l'élément sous l'encadré « Contenu non fiable ».
  `WorkspaceCreate.from_item` porte la référence.
- **Puces d'éléments liés** (l. 556). Sur la carte d'espace et dans son en-tête, une puce par élément lié, à côté de
  `review_badge` : icône de source et clé. Un clic ouvre le détail. « Modifier les détails » lie, change ou délie, en
  collant une URL ou une clé.

  Ruling: une seule colonne `linked_issue`, une seule puce d'issue par espace, avec les formes que
  `issue_link_ok` accepte déjà — rien à migrer — coût si faux : un espace ne porte qu'une issue liée.
- **GitHub Projects v2** (l. 228), par `gh api graphql` :
  - choix d'un projet ;
  - vues **tableau** (champs en colonnes, tri, regroupement) et **planche** (colonnes d'un champ à choix unique ;
    glisser une carte change le champ) ;
  - édition des champs : texte, nombre, date, choix unique, itération ;
  - types d'issue.

  La portée `project` manquante donne `projects_scope_missing` et un bouton « Autoriser dans un terminal », qui lance
  `gh auth refresh -s project` (précédé de `gh auth switch` si plusieurs comptes).
- **Réglages > Intégrations** (l. 557, section neuve de `settings_window`). Partie forges :
  - CLI trouvée ;
  - état de connexion lu comme en J5d ;
  - « Se connecter dans un terminal » ;
  - masquer une source.

### 5.15 Linear et Jira : connexion, trousseau, transport (l. 554, 555, 557)

- **Connexion**, cartes « Linear » et « Jira » de Réglages > Intégrations :
  - Linear : nom de l'espace de travail et clé d'API personnelle, collée dans un champ masqué. Plusieurs espaces de
    travail sont permis.
  - Jira Cloud : URL `https://…` du site, adresse Atlassian, jeton d'API. Sans adresse, un jeton à portée part en
    Bearer par `api.atlassian.com/ex/jira/<cloudId>` ; l'identifiant est lu sans jeton (règle d'Orca).
  - Jira Server et Data Center : URL et jeton d'accès personnel (Bearer).
  - « Tester » appelle `viewer` (Linear) ou `myself` (Jira) et montre le compte.
- **Trousseau.**
  - Module `crates/nyris-daemon/src/vault/` (`store.rs` sur `keyring-core` 1.1 et les trois magasins du §3 ;
    `curl_stdin.rs`). **J10e possède le coffre de tout Nyris** (réconciliation du 2026-12-28, §16) : service
    `dev.nyris.app`, compte `<espace de noms>/<nom>` (espace de noms de 16 caractères `[a-z0-9]` tiré une fois et
    gardé dans `meta`, clé `vault.namespace`, forme de J11a1) ; le jeton d'une source a le nom `tracker/<id de
    source>` ; chaque entrée a sa ligne dans `vault_entries` (§5.21) ; la constante `CAP_VAULT = "vault.v1"` est
    posée ici, annoncée par J13a avec la première requête du coffre.
  - Chaque appel au trousseau passe par `spawn_blocking`, 10 s au plus, sinon `vault_locked` (« Le trousseau ne répond
    pas : déverrouillez-le »).
  - Aucun appel au trousseau au démarrage du démon : la liste des sources se lit en base.
  - La valeur lue est gardée 60 s en mémoire dans un `Zeroizing<String>`, puis effacée.
  - **Le protocole n'a aucune requête qui rend un jeton.** `TrackerSourceSet` en reçoit un. `TrackerSource` dit
    seulement `secret: keychain|file|missing`.
  - Le magasin est injecté : les tests passent le magasin d'essai de `keyring-core`. Les essais contre un vrai
    trousseau sont `#[ignore]`.

  Ruling: connecter, modifier ou retirer une source, et donc écrire son jeton, est un geste humain seulement (app, ou
  CLI quand un humain répond, `nyris linear connect` lisant le jeton sur stdin masqué) ; venu d'un agent, sortie 3 sans
  contournement ; la confirmation dit « Nyris enverra ce jeton à <hôte> » (pour Jira Cloud sans adresse :
  `api.atlassian.com`) — connecter une source décide vers quel hôte part un secret et quelles skills les agents
  reçoivent — coût si faux : aucun.
- **Repli `file`** (§4, §15). Il s'applique quand aucun magasin du système ne s'ouvre (`NoDefaultStore`, ou échec à la
  création du magasin). Le fichier est `<NYRIS_HOME>/secrets/tracker-<id>` (0600, dossier 0700).
  `tracker_sources.secret` vaut alors `file`. Les points qui suivent décrivaient l'ancien repli par variable
  d'environnement, retiré par la relecture : ils ne s'appliquent plus.
  - Le nom est validé (`^[A-Z_][A-Z0-9_]{0,63}$`).
  - La valeur est lue dans l'environnement de connexion (`terminals/login_env.rs`) au moment de l'appel.
  - La carte dit : « Aucun trousseau sur cette machine : la valeur reste dans le profil de votre shell ».
  - Le démon retire ce nom de l'environnement des chats, agents et travailleurs qu'il lance (`strip_tracker_envs`).
- **Appel gardé** : une seule fonction, `crates/nyris-daemon/src/net/curl.rs::call`.
  - Ligne de commande : `curl -q -K - -sS --proto =https --tlsv1.2 --max-time 20 --max-filesize 16M -o <fichier 0600>
    -w '%{http_code} %{content_type}'`. Aucune URL ni en-tête dans `argv`.
  - Sur stdin, une configuration écrite par `vault::curl_stdin::config` :
    - `url = "…"` ;
    - `header = "Authorization: Bearer …"`, ou `user = "<adresse>:<jeton>"` pour Jira Cloud avec adresse ;
    - `header = "Content-Type: application/json"` ;
    - `data-binary = "…"` pour le corps JSON ou GraphQL, échappé par `config_quote` (guillemets, `\\`, `\"`, `\t`,
      `\n`, `\r`).
  - Le fichier de sortie se crée sous `<NYRIS_HOME>/tmp/` (0600) et s'efface après lecture, même en erreur.
  - `-q` d'abord : le `.curlrc` de l'utilisateur n'est jamais lu.
  - **Aucune redirection suivie** (pas de `-L`) : un 3xx donne `tracker_redirect`.
  - URL `http://` refusée à la connexion (`tracker_http_refused`).
  - Environnement réduit : `PATH`, les variables de proxy (`https_proxy`, `HTTPS_PROXY`, `no_proxy`, `NO_PROXY`,
    `all_proxy`, `ALL_PROXY`) et de certificats (`SSL_CERT_FILE`, `CURL_CA_BUNDLE`), tirées de l'environnement de
    connexion. Aucune variable de jeton.
  - `RLIMIT_CORE` à 0 pour l'enfant (Unix).
  - Chemin de `curl` : d'abord `/usr/bin/curl` ou `%SystemRoot%\System32\curl.exe`, puis le `PATH`. Sa version est lue
    une fois ; en dessous de 7.76 (`net::curl::MIN_VERSION`, plancher unique du projet), `curl_too_old`. Le Step 0 vérifie dans le manuel de `curl` que `-K -`,
    `--proto`, `-w` et `--fail-with-body` sont servis à cette version.
  - stderr de `curl` est réduit à son code et son message, passé par `redact`, sans l'URL.

  Ruling: tout ce qui porte un secret ou du texte de ticket passe par stdin, rien par `argv` ni l'environnement — `ps`
  montre `argv` et l'environnement à tout processus du même utilisateur, pas un tube — coût si faux : un fichier de
  sortie temporaire par appel.
- **Budgets** (Orca) : 4 requêtes simultanées par fournisseur pour tout le démon ; 20 s de lecture ; un 429 attend
  `Retry-After` (au-delà de 60 s, `tracker_rate_limited`) ; réponse de 16 Mio au plus ; cache de lecture de 60 s en
  mémoire.

### 5.16 Linear et Jira : fonctions (l. 486, 487, 554, 555)

- **Linear** (GraphQL, `api.linear.app`) :
  - issues : lecture complète et activité ;
  - recherche, et listes filtrées par équipe, projet, état, assigné, étiquette ou priorité ;
  - équipes (membres, états, étiquettes) ;
  - projets : liste et création ;
  - vues personnalisées ;
  - création et mise à jour : état, assigné, priorité, estimation, échéance, étiquettes, parent ;
  - commentaires : ajouter, modifier, supprimer ;
  - relations ;
  - pièce jointe par lien ;
  - vues liste et **planche** (même composant que Projects v2) ;
  - « Copier le nom de branche » (`branchName`), validé comme au §5.6.

  Synchronisation d'état (Orca, activée par équipe, inactive par défaut) : à la création d'un espace, l'issue passe à
  l'état « commencé » de son équipe.
- **Jira** (REST v3 pour Cloud, v2 pour Server et Data Center) :
  - issues ;
  - recherche JQL avec repli texte (règles d'Orca : une clé `ABC-1` est cherchée d'abord ; une entrée sans opérateur
    est cherchée en texte ; un 400 montre les résultats texte et la raison de Jira sous « Détails ») ;
  - transitions et commentaires ;
  - champs : priorité, assigné, étiquettes, champs de création ;
  - filtres favoris, projets et types.
- **ADF ↔ Markdown** : fonction pure de `nyris-runtime` (`adf.rs`), règles d'Orca. Elle couvre les paragraphes,
  titres, listes, listes de tâches, code, citations, tableaux, liens, mentions et marques. Un nœud inconnu est rendu en
  texte, et n'est jamais réécrit si le texte n'a pas changé.
- **Médias.**
  Ruling: un média n'est téléchargé avec le jeton que si son origine est celle de la source (site Jira, passerelle,
  `api.linear.app` et l'hôte d'envoi de Linear, à vérifier au plan) ; une pièce jointe Jira est relue en
  `…/attachment/content/<id>?redirect=false` ; toute autre image reste un lien — sinon une description
  `![x](https://ailleurs/…)` ferait partir le jeton vers un hôte choisi par le ticket — coût si faux : les images
  externes d'un ticket restent des liens.

  Les médias font 10 Mio au plus et vont dans `<NYRIS_HOME>/cache/tasks/` (200 Mio, purge à 7 jours). « Lancer un
  agent » depuis un élément joint leurs chemins à l'invite.
- **Nouvel espace** : modes **Linear** et **Jira** à côté de Smart, GitHub et GitLab (l. 136, 137).
- **Import d'Orca** : J10e relit une fois `workspaces.extra_json` (clés d'Orca `linkedLinearIssue` et
  `linkedLinearIssueOrganizationUrlKey`, `linkedWorkItem` et `linkedItems[]` où `provider == "jira"` ; relevé du plan J10e) et pose `linked_issue` quand la source est connectée, sans écraser un lien existant. Marque :
  `daemon_settings` `tasks.orca_links_copied`, forme de `copy_orca_links`.
- **Sortie non fiable** : la sortie texte de `nyris linear` et `nyris jira` encadre descriptions et commentaires ; le
  JSON ajoute `"untrusted": true`.

### 5.17 Activité (l. 395)

- **Rail** : entrée « Activité », avec une pastille non-lu ambre ; vue typée `activity`.
- **Événements** (table `activity_events`), écrits par le démon :
  - tour d'agent fini ;
  - agent bloqué ;
  - espace créé ;
  - travailleur qui rend compte ;
  - escalade ;
  - porte `--human` ;
  - proposition d'`approve` ;
  - courrier pour l'humain ;
  - plafond de réveils atteint ;
  - travailleur muet.

  Ils sont regroupés par agent, et les agents au travail sont épinglés en tête.
- **Aperçu** : la dernière réponse de l'agent, lue à l'affichage (200 caractères, en mémoire de l'app). Rien de
  l'agent n'est gardé en base hors titres.
- **Gestes** :
  - clic : l'espace et le panneau (passage de J6c) ;
  - ⌘F : filtre ;
  - clic droit : lu ou non lu, effacer ;
  - ⌘-clic (Ctrl-clic hors macOS) : sélection multiple.

  Une ligne qui attend l'humain ne s'efface pas.
- **Rétention** : 30 jours et 10 000 lignes (`activity.retentionDays`).

### 5.18 Vue Exécution, bande d'équipe, miroir, cartes humaines (l. 115, 536, 545)

- **Vue `run`.**
  - Ouverture : fil d'activité, `run-show --open` (`AppCommand.run_show`), palette (« Exécutions d'orchestration… »),
    ou lien `task_…` / `d-…` dans un terminal.
  - Contenu :
    - objectif ;
    - tâches en colonnes par profondeur, avec liens de dépendance et état en icône et en mot ;
    - une carte par travailleur : agent, modèle, espace, état J6, note, `worker_done` ;
    - portes ;
    - courrier en fil ;
    - cartes humaines.
- **Bande d'équipe** (`dock/worker-dock.ts` d'Orca), sous l'en-tête du terminal (`terminal/header.rs`) ou du chat d'un
  coordinateur :
  - une puce par travailleur vivant (agent, état, tâche) ;
  - les échecs récents : 4 h, 4 au plus ;
  - un démarrage ou un arrêt à l'issue inconnue s'efface après 1 h ;
  - un clic ouvre la carte dans la vue Exécution.

  Ruling: la bande d'équipe reprend le dock d'Orca, à l'endroit où le propriétaire regarde déjà son coordinateur — on
  voit ses travailleurs sans changer de vue — coût si faux : une ligne de hauteur prise au terminal du coordinateur ;
  elle se masque.
- **Terminal miroir** (`standalone-terminal` d'Orca). Une seconde `TerminalView` est attachée au même terminal.
  Ruling: le miroir n'est jamais client pilote (il ne redimensionne pas le PTY et montre la grille rognée ou avec des
  marges) et ne répond à aucune requête du terminal ; il prend le focus au clic seulement, jamais par Tab — c'est J2 §4
  et `answersQueries: false` d'Orca, et Échap dans la vue partirait sinon à l'agent — coût si faux : une grille rognée
  dans une carte étroite. « Agrandir » ouvre le vrai onglet.
- **Cartes humaines** (`HumanAnswer`, app seule) :
  - « Le coordinateur propose d'autoriser » ;
  - « Décision requise » (porte `--human`) ;
  - « Accès complet demandé pour un travailleur » ;
  - « Attend l'humain : confiance du dépôt » (renvoie au dialogue de J3c).

  Le démon n'accepte `HumanAnswer` que d'une connexion qui a annoncé `activity.v1` et le rôle `app` du `Hello` (J8a).
  Le bouton par défaut est « Refuser ».

### 5.19 Skills (l. 427)

- **`nyris-orchestration`** (J10a) est livrée avec `nyris-cli`, forme de J8c. Références `--reference
  coordinator|messaging|workers|recovery|teardown|delegation`. Le guide traduit celui d'Orca :
  - finir son tour après avoir lancé des travailleurs ;
  - ne jamais scruter ;
  - `worker-read` plutôt que le terminal ;
  - ne jamais créer un checkout soi-même ;
  - consentement du §5.9.
- **`nyris-linear` et `nyris-jira`** (J10e) sont posées quand une source de ce type est connectée, et retirées avec la
  dernière.
- Le test de J8a (« toute commande citée par un guide existe dans l'arbre clap ») couvre les trois guides.

### 5.20 CLI

| Commande | Verbes | Plan |
|---|---|---|
| `orchestration` | `run-create`, `run-use`, `run-current`, `run-list`, `run-show [--open]`, `task-create`, `task-list`, `task-update`, `send`, `check`, `reply`, `inbox`, `ask`, `gate-create`, `gate-resolve`, `gate-list`, `request-show`, `reset` | J10a |
| `orchestration` | `worker-start`, `worker-show`, `worker-read`, `worker-list`, `worker-stop`, `worker-abandon`, `worker-release`, `worker-keep-open` (`worker-retain` caché), `approve`, `deny`, `dispatch`, `dispatch-show`, `brief` | J10b |
| `workspace` (`worktree`) | `ps` ; `create` infère le parent, `--no-parent` | J10a |
| `claude-teams`, `tmux` (caché) ; `agent hooks prepare-codex` | — | J10b |
| `tasks` | `list [--source] [--state] [--mine] [--page]`, `show <réf> [--open]` | J10d |
| `linear` | `connect` (humain, jeton sur stdin), `disconnect` (humain), `issue`, `search`, `list`, `list-issues`, `save-issue`, `create`, `team list\|members\|states\|labels`, `project list\|create`, `view list`, `status\|assignee\|priority\|estimate\|due-date set\|clear`, `label add\|remove`, `comment add\|edit\|delete`, `relation add\|remove`, `attach` | J10e |
| `jira` | `connect` (humain), `disconnect` (humain), `issue`, `list`, `search`, `create`, `project list\|types\|fields`, `comment add\|edit\|delete`, `status set`, `assignee set\|clear`, `priority set`, `label add\|remove`, `filter list` | J10e |

L'option `--current` de `linear` et de `jira` désigne l'élément lié à l'espace de l'appelant (Orca). `--on` et
`--environment` sont refusés : « Serveurs appairés : J11 » (`placement_unsupported`).

### 5.21 Données (migration `0015_orchestration.sql`, posée par J10a pour tout J10)

| Table | Colonnes |
|---|---|
| `orch_runs` | `id`, `objective`, `coordinator_kind`, `coordinator_id`, `parent_run_id?`, `workspace_id?`, `created_at`, `closed_at?` |
| `orch_tasks` | `id`, `run_id`, `title`, `spec`, `item_ref?`, `deps` (JSON), `parent_id?`, `status`, `result?`, `note?`, `note_at?`, `created_by`, `created_at`, `updated_at` |
| `orch_dispatches` | `id`, `task_id`, `run_id`, `retry_of?`, `chain_failures`, `target_kind`, `target_id`, `workspace_id`, `agent`, `model?`, `effort?`, `permission`, `surface`, `preamble`, `depth`, `keep_open`, `state`, `stop_reason?`, `outcome?`, `report?`, `report_path?`, `files_modified?` (JSON), `auto_release_at?`, `released_at?`, `last_heard_at`, `started_at`, `settled_at?` |
| `orch_messages` | `id`, `run_id?`, `from_kind`, `from_id`, `from_label`, `to_address`, `type`, `subject`, `body`, `thread_id?`, `task_id?`, `dispatch_id?`, `files_modified?`, `report_path?`, `outcome?`, `created_at` |
| `orch_deliveries` | `message_id`, `mailbox`, `handled_at?` (une ligne par destinataire, §15 Q6) |
| `orch_current` | `caller_key` (clé primaire), `run_id` (§15 Q7) |
| `orch_gates` | `id`, `task_id`, `run_id`, `dispatch_id?`, `question`, `options` (JSON), `human_only`, `status`, `resolution?`, `resolved_by?`, `created_at`, `resolved_at?` |
| `orch_human_cards` | `id`, `kind` (`approve`, `gate`, `full_access`, `trust`), `dispatch_id?`, `gate_id?`, `prompt_ref?`, `summary`, `reason?`, `state` (`open`, `allowed`, `denied`, `expired`), `created_at`, `answered_at?` |
| `orch_requests` | `request_id`, `caller`, `command`, `state`, `result` (JSON), `created_at` (purge à 24 h) |
| `activity_events` | `id`, `kind`, `workspace_id?`, `terminal_id?`, `chat_id?`, `run_id?`, `dispatch_id?`, `title`, `needs_human`, `created_at`, `read_at?`, `cleared_at?` |
| `tracker_sources` | `id`, `kind` (`linear`, `jira_cloud`, `jira_dc`), `label`, `base_url?`, `email?`, `cloud_id?`, `secret` (`keychain` ou `file`, `CHECK`), `link_key` (§15, Q15), `account_label?`, `hidden`, `status_sync` (JSON), `created_at` |
| `vault_entries` (coffre de tout Nyris, §16) | `name` (clé), `kind` (`token`, `oauth`, `password`, `api_key`, `env`, `key`), `label` (défaut `''`), `owner` (défaut `''` ; ici `tracker:<id>`), `created_at`, `used_at?` — noms seulement, jamais une valeur ; J11, J12e, J13a et J14d y ajoutent leurs lignes sans changer le schéma |
| `chats` (J7a) | `+ agent_token_hash BLOB` |
| `workspaces` | `+ created_by_dispatch TEXT` |
| `terminals` | `+ team_id TEXT` |

Les réglages (`orchestration.*`, `activity.retentionDays`, `tasks.lastSource`) vont dans `daemon_settings`. **Aucun
secret en base** : `tracker_sources.secret` dit seulement où est le jeton. Le texte des messages entre agents est en
base, comme les notes de revue de J5b. Le cache des tickets reste en mémoire.

### 5.22 Protocole

Noms et numéros au §10.1. Messages :
- **J10a** :
  - `Caller` ;
  - `OrchReceipt { request_id, state, ids…, next }` ;
  - `OrchRun`, `OrchTask`, `OrchMessage`, `OrchGate` et leurs listes ;
  - `WorkspacePsResult` ;
  - `OrchChanged { run_ids }`.
- **J10b** :
  - `WorkerStart` (rend une `Operation`, `OperationResult.dispatch_id`) ;
  - `WorkerGet`, `WorkerRead`, `WorkerList` ;
  - `WorkerEnd { action: stop|abandon|release|keep_open|retain }` ;
  - `WorkerPermission { verb: approve|deny }` ;
  - `OrchDispatch { mode: inject|show|brief }` ;
  - `CodexPrepare` ;
  - `TeamTmux { argv, team_id }` ;
  - `Worker`, `Workers`, `WorkerOutput`.
- **J10c** :
  - `ActivityList`, `ActivityMark` ;
  - `HumanAnswer { card_id, choice }` ;
  - `Activity`, `ActivityChanged`.
- **J10d** :
  - `TaskItemsList { scope, sources, filters, page, page_cursor }` ;
  - `TaskItemGet`, `TaskItemUpdate` ;
  - `ProjectsV2List`, `ProjectsV2Get`, `ProjectsV2FieldSet` ;
  - `TaskItems`, `TaskItem`, `ProjectsV2` ;
  - `TaskItemsChanged`.
- **J10e** :
  - `TrackerSourceList`, `TrackerSourceSet` (humain, porte le jeton une fois), `TrackerSourceTest`,
    `TrackerSourceRemove` (humain) ;
  - `LinearCall { source, op, args_json }`, `JiraCall { … }` ;
  - `TrackerMediaGet` ;
  - `TrackerSources`, `TrackerResult`, `TrackerMedia`, `TrackersChanged`.

Les écritures passent par la `WriteGate` (`mutates`).

**Codes d'erreur stables** :
- exécutions, tâches et courrier : `run_not_found`, `task_not_found`, `task_cycle`, `task_not_ready`,
  `dispatch_not_found`, `dispatch_settled`, `not_dispatch_owner`, `not_in_run`, `not_run_coordinator`,
  `caller_unknown`, `group_needs_run`, `mail_too_large`, `gate_human_only` ;
- travailleurs : `worker_limit`, `worker_depth`, `agent_readiness_timeout`, `circuit_broken`, `stop_unknown`,
  `release_unknown`, `deny_unsupported`, `deny_stale`, `placement_unsupported`, `integration_disabled` ;
- forges : `projects_scope_missing` ;
- suivis de tickets : `tracker_not_connected`, `tracker_secret_missing`, `tracker_auth_failed`,
  `tracker_scope_missing`, `tracker_rate_limited`, `tracker_redirect`, `tracker_http_refused`, `tracker_failed`,
  `jql_invalid` ;
- trousseau : `vault_locked`, `vault_unavailable` ;
- `curl` : `curl_missing`, `curl_too_old`.

Sont réutilisés : `bad_agent_token`, `not_an_agent_terminal` (J6a) ; `confirmation_required`, `term_send_refused` (J8) ;
`forge_rate_limited` (J5d).

### 5.23 Clavier, commandes, menus

Ruling: aucun raccourci global neuf — c'est la règle de J8 pour les pages du rail ; le rail et la palette suffisent —
coût si faux : un geste de plus pour aller aux Tâches.

- Dans les pages : ⌘F (Ctrl+F) filtre (contextes `Activity`, `Tasks`, `Run`, hors `Terminal`) ; Entrée ouvre ; Échap
  ferme le détail ; ↑ et ↓ parcourent ; ⌥← et ⌥→ (Alt) changent de page.
- Chaque raccourci passe le contrôle de conflits de J1 (`keymap/conflicts.rs`) et les règles AZERTY de J8.
- Palette : « Activité », « Tâches », « Exécutions d'orchestration… », « Même invite à plusieurs modèles… »,
  « Demander dans un chat latéral », « Connecter Linear… », « Connecter Jira… », « GitHub Projects… ».

### 5.24 Apparence

- Atelier : graphite `#0e0f11`, barre latérale `#121316`.
- **L'ambre ne sert qu'à quatre choses** :
  - au focus ;
  - à la pastille non-lu du rail Activité et des lignes non lues ;
  - au setup en cours d'un espace de travailleur ;
  - à la ligne de dépôt de la planche (glisser une carte).

  Les états des tâches et des travailleurs, les cartes humaines et la bande d'équipe utilisent les jetons d'état de
  `NyrisTokens` (`agent_working`, `agent_waiting`, …), toujours avec une icône et un mot, jamais la couleur seule.
- Toute taille passe par `zoom::scaled` :
  - lignes de 28 px dans la liste des Tâches et de 32 px dans le fil ;
  - colonnes de graphe de 240 px ;
  - bande d'équipe de 24 px ;
  - miroir à 85 % de la police du terminal.
- Les thèmes clair et sombre sont recalculés par `NyrisTokens` (J1).

### 5.25 Données en mémoire et purge

- Cache des éléments : 60 s, 1 000 éléments par portée.
- Cache des médias : 200 Mio, 7 jours.
- Jetons lus au trousseau : 60 s, `Zeroizing`.
- Reçus d'idempotence : purgés à 24 h.
- Activité : 30 jours et 10 000 lignes.

## 6. Budgets de performance

| Mesure | Budget | Où il se teste |
|---|---|---|
| Commande `orchestration` de lecture (`check`, `task-list`, `worker-show`) | ≤ 50 ms p50 sur un démon chaud | J10a, J10b bout en bout |
| `worker-start` hors lancement de l'agent (espace existant) | ≤ 300 ms ; attente de l'agent ≤ 60 s | J10b |
| Réveil d'un agent au repos après l'arrivée d'un message | ≤ 500 ms | J10a |
| `workspace ps`, 100 espaces et 200 agents | ≤ 300 ms (transcriptions lues en fin de fichier) | J10a |
| Fil d'activité, 10 000 lignes, ouverture | ≤ 100 ms (liste virtualisée) | J10c |
| Vue Exécution, 50 tâches et 16 travailleurs | ≤ 100 ms jusqu'au premier dessin | J10c |
| Page Tâches : page en cache ; page fraîche | ≤ 50 ms ; ≤ 1,5 s (réseau, `gh` ou `curl`) | J10d, J10e |
| Miroir de terminal | même cadence que la vue principale, aucun redimensionnement | J10c |
| Lecture du trousseau | ≤ 10 s (sinon `vault_locked`), aucune au démarrage | J10e |

Les budgets se mesurent par des tests `#[ignore]` lancés à la main (`-- --ignored perf_`), comme en J5.

## 7. Accessibilité

- Fil d'activité et listes : `aria_active_descendant`. Une ligne se lit « Codex, api-fix, a fini, il y a 2 min, non
  lu ».
- Vue Exécution : la liste des tâches au clavier donne en mots l'ordre et les dépendances, car le graphe n'est qu'un
  dessin.
- Cartes humaines : annoncées une fois dans une région vivante. Bouton par défaut « Refuser ».
- Miroir : nommé « Terminal de <agent>, miroir ». Il prend le focus au clic seulement. « Agrandir » s'atteint par Tab.
- Bande d'équipe : chaque puce se lit « <agent>, <état>, tâche <titre> » et s'atteint par Tab depuis l'en-tête.
- Page Tâches : filtres, pages et détail au clavier ; l'état d'un élément est dit en mot. La planche offre « Déplacer
  vers… » au clavier, à la place du glisser.
- Contrastes : jetons de J1, vérifiés par `contrast.rs` (≥ 4,5:1 pour le texte).

## 8. Sécurité

**Secrets.**
- Les jetons de Linear et de Jira ne vivent que dans le trousseau du système, ou, en repli sur une machine sans
  trousseau, dans un fichier 0600 (§4, §5.15).
- Jamais dans la base, `daemon_settings`, un journal, une trace, `argv`, l'environnement d'un enfant, un rapport de
  plantage ni le dépôt.
- Aucune requête du protocole ne rend un jeton.
- La configuration de `curl` passe par un tube. Le fichier de sortie est 0600 et s'efface.
- `RLIMIT_CORE` vaut 0 pour `curl`.
- `redact` passe sur tout stderr de `curl`.
- Un test (`vault_value_never_logged`) écrit un jeton connu, fait des appels réussis et ratés, puis cherche la valeur
  dans `daemon.log`, la base, `argv` et l'environnement enregistrés par un faux `curl` : elle ne doit apparaître nulle
  part.

**Identité.**
- Empreinte SHA-256 comparée en temps constant.
- Jetons de 128 bits tirés par `getrandom`.
- Pas de `--from`.
- Test humain toujours faux dans un terminal marqué ou un chat (§5.2).

**Consentement.** Table du §5.9. Les cartes humaines de J10c sont la seule voie que le démon distingue vraiment.

**Contenu non fiable.**
- Tout texte de ticket ou de forge inséré par Nyris est encadré.
- Tout message d'agent vers un agent sans garde est encadré.
- Un nom de branche tiré d'un ticket passe `git check-ref-format`.
- Un média n'est chargé avec le jeton que depuis l'origine de sa source.
- Les sorties texte de `linear` et `jira` sont encadrées.

**Réseau.**
- HTTPS seul et aucune redirection suivie.
- `.curlrc` ignoré.
- Proxy de l'utilisateur respecté.
- TLS 1.2 au moins.

**Agents.**
- Le pont tmux ne touche que son équipe.
- `claude-teams` venu d'un agent perd ses options de contournement.
- Les bornes ne s'écrivent que depuis l'app.
- Le bac à sable de Codex n'est jamais élargi par Nyris.

**Journaux.** Le démon journalise les identifiants (exécution, tâche, affectation) et les codes, jamais le corps d'un
message, une consigne, un texte de ticket ni un jeton.

## 9. Tests

- **Purs** (`nyris-runtime`, démon) :
  - graphe : tâches prêtes, cycle, porte, dépendance échouée ;
  - adresses et groupes ;
  - expéditeur : jeton juste, faux ou absent ; terminal avec ou sans agent ; texte des en-têtes ;
  - préambule et pointeur (goldens) ;
  - encadré de `--item` ;
  - noms de branche refusés (`-x`, `a..b`) ;
  - disjoncteur ;
  - plafond de réveils ;
  - `ps --since` ;
  - `config_quote` : guillemets, retours, `\` ;
  - configuration de `curl` : aucune valeur hors stdin ;
  - médias hors origine refusés ;
  - ADF ↔ Markdown aller-retour, nœud inconnu gardé ;
  - recherche Jira : clé, texte, JQL, repli sur 400 ;
  - pagination : curseur inclusif, dédoublonnage `source:id` ;
  - verbes tmux, panneau étranger refusé.
- **Intégration du démon.** Faux agents en script, `HOME` et `NYRIS_HOME` temporaires, faux `gh`, faux `glab`, faux
  `curl` qui enregistre `argv`, son environnement et stdin. Le serveur `nyris-fake-tracker` (crate de test, forme de
  `nyris-fake-forge`) sert Linear et Jira sur HTTPS local avec un certificat de test. Les noms de tests sont donnés
  dans les plans :
  - `orch_worker_done_settles`, `orch_exit_escalates`, `orch_wake_when_idle`, `orch_wake_pointer`,
    `orch_chat_worker`, `orch_restart_recovery`, `orch_consent`, `orch_retry_request`, `orch_scope`,
    `orch_authority`, `orch_marked_terminal`, `orch_settings_app_only`, `orch_limits` ;
  - `cleanup_worker_evidence`, `claude_teams_tmux`, `projects_v2_scope`, `forge_search_budget` ;
  - `tracker_connect_human_only`, `tracker_curl_guarded`, `vault_value_never_logged`, `vault_locked_timeout`,
    `tracker_file_fallback_0600`, `orca_linked_import`.
- **CLI** (`assert_cmd`) :
  - chaque verbe du §5.20, en texte et en JSON ;
  - `check --wait --timeout 1` → 124 ;
  - destructives sans `--yes` hors terminal → 3 ;
  - `--on` → `placement_unsupported` ;
  - `linear connect` depuis un terminal d'agent → 3 ;
  - test des commandes citées par les guides.
- **App** (fenêtres sans tête de gpui-kit, faux démon) :
  - rails Activité et Tâches au clavier ;
  - fil filtré et sélection multiple ;
  - vue Exécution, avec une carte « propose d'autoriser » qui ne répond qu'au clic ;
  - Tab ne donne jamais le focus au miroir, et le miroir ne change pas la taille du terminal ;
  - bande d'équipe ;
  - page Tâches : sources, filtres, pages, détail, démarrer un espace ;
  - planches de Projects v2 et de Linear ;
  - Réglages > Intégrations : champ de jeton masqué, jamais relu ;
  - chat latéral ;
  - ⇧-clic sur plusieurs modèles ;
  - l'ambre ne sert qu'aux quatre usages du §5.24.

### Vérification manuelle (propriétaire, Mac AZERTY, `NYRIS_HOME` et `HOME` de test)

- Un Claude découpe un travail en trois tâches et les fait faire par trois Codex : la bande d'équipe et la vue
  Exécution les montrent, chaque `worker_done` réveille le coordinateur. Compter les clics d'élévation de Codex.
- Une permission demandée par un travailleur : `approve` reste une proposition, et le clic « Autoriser une fois » la
  lève.
- Quitter l'app ou redémarrer le démon au milieu d'une exécution : tout reprend.
- `nyris workspace ps` avec dix agents ; `nyris claude-teams`.
- Page Tâches avec un projet GitHub et un projet GitLab ; Projects v2 après `gh auth refresh`.
- Connecter un Linear et un Jira de test. Le trousseau montre l'entrée `Nyris` ; `ps eww` pendant une requête ne montre
  le jeton nulle part.
- VoiceOver sur le fil, la vue Exécution et la page Tâches.

## 10. Découpage en sous-plans

Ordre : **J10a → (J10b ∥ J10d) → (J10c ∥ J10e)**.
- J10c attend J10b (il montre les travailleurs) ; J10e attend J10d (il remplit la page Tâches).
- J10a part de `main` **après la fusion de J9** (J6 à J9 fusionnés).
- Chaque plan se livre seul, coche ses lignes de `docs/features.md`, crédite Orca, et se relit tâche par tâche puis en
  entier.
- Deux plans parallèles ont un seul agent lourd chacun.
- **À la fusion de deux plans parallèles**, le second fusionné garde les lignes des deux (règle de J6), dans ces
  fichiers :
  - les blocs de `orchestration.proto` et de `tasks.proto` (numéros disjoints) ;
  - les sous-commandes de `crates/nyris-cli/src/main.rs` ;
  - les entrées du rail et de `commands.rs` ;
  - les bras de `server.rs::dispatch` et de `mutates`, et `CAPABILITIES`.

| Plan | Fichier | Tâches | Dépend de | Livré |
|---|---|---|---|---|
| J10a — Socle : exécutions, tâches, courrier, expéditeurs | `2026-12-28-j10a-socle-orchestration.md` | 11 | J6–J9 fusionnés | un agent crée une exécution et des tâches, écrit à un autre agent, qui est réveillé avec l'expéditeur ; `workspace ps` |
| J10b — Travailleurs supervisés | `2026-12-28-j10b-travailleurs.md` | 11 | J10a | un coordinateur lance des travailleurs Claude ou Codex, reçoit leurs comptes rendus, survit à un redémarrage ; équipes Claude |
| J10c — Activité, vue Exécution, miroir | `2026-12-28-j10c-activite-execution.md` | 10 | J10b | fil, vue Exécution, bande d'équipe, miroir, cartes humaines, plusieurs modèles, chat latéral, `agent wait --follow` (report de J8b) |
| J10d — Page Tâches : forges | `2026-12-28-j10d-taches-forges.md` | 9 | J10a | page Tâches GitHub et GitLab, détail, démarrer un espace, puces, Projects v2, Intégrations |
| J10e — Linear et Jira, trousseau | `2026-12-28-j10e-linear-jira.md` | 11 | J10d | sources au trousseau, `curl` gardé, Linear et Jira dans la page et la CLI, skills |

### 10.1 Table des numéros (fixe, reprise telle quelle par les cinq plans)

Le Step 0 de la tâche 1 de chaque plan vérifie qu'aucun de ses numéros n'est pris. Un plan qui manque de place
s'arrête et le signale ; il ne déborde jamais sur le bloc d'un autre.

| Ressource | J10a | J10b | J10c | J10d | J10e | Libre après J10 |
|---|---|---|---|---|---|---|
| `Request` (`daemon.proto`) | 216–233, 259 | 234–242 | 243–245 | 246–251 | 252–258 | — |
| `Response` | 109–114 | 115–117 | 118 | 119–121 | 122–124 | 125–129 |
| `Event` | 35 `orch_changed` | — | 36 `activity_changed` | 37 `task_items_changed` | 38 `trackers_changed` | 39–44 |
| `AppCommand` (`cli.proto`) | 25 `run_show` (servi par J10c) | — | — | 26 `task_item_show` | — | 27–29 |
| `AgentSend` (`agent.proto`, J6e 1–8 ; J10 : 9–18) | 9 `sender` (posé par le démon seul) | — | — | — | — | 10 |
| `ChatSend` (`chat.proto`, blocs J7 jusqu'à 59 ; J10 : 60–69) | 60 `sender` | — | — | — | — | 61 |
| `AgentMessage` (`cli.proto`, J8b 1–6 ; J10 : 7–16) | 7 `caller` (`OrchCaller`) | — | — | — | — | 8 |
| `AgentHookEvent` (`agent.proto`, libre après J9 : 26 ; J10 : 26–35) | — | 26 `tool_input` | — | — | — | 27 |
| `WorkspaceCreate` (`worktree.proto` ; J10 : 23–32) | 23 `no_parent` | — | — | 24 `from_item` | — | 25 |
| `Workspace` (`project.proto` ; J10 : 54–63) | — | 54 `created_by_dispatch` | — | — | — | 55 |
| `TerminalInfo` (`terminal.proto` ; J10 : 28–37) | — | 28 `dispatch_id`, 29 `team_id` | — | — | — | 30 |
| `OperationResult` (`worktree.proto` ; J10 : 11–20) | — | 11 `dispatch_id` | — | — | — | 12 |
| `CleanupPolicy`, `WorkspaceUpdate`, `ProjectSettings` | — | — | — | — | — | inchangés (J10 : 9–18, 26–35, 23–32 ; `ProjectSettingsSet` 12–21) |
| Migration | `0015_orchestration.sql` (toutes les tables du §5.21) | — | — | — | — | `0016` |
| Capacité | `orchestration.v1` | `orchestration.workers.v1` | `activity.v1` | `tasks.v1` | `trackers.v1` | — |

**Requêtes** :
- J10a : 216 `orch_run_create`, 217 `orch_run_use`, 218 `orch_run_list`, 219 `orch_run_get`, 220 `orch_task_create`,
  221 `orch_task_list`, 222 `orch_task_update`, 223 `orch_send`, 224 `orch_check`, 225 `orch_reply`, 226 `orch_inbox`,
  227 `orch_ask`, 228 `orch_gate_create`, 229 `orch_gate_resolve`, 230 `orch_gate_list`, 231 `orch_request_get`,
  232 `orch_reset`, 233 `workspace_ps`, 259 `j10_settings_set` (§15, Q13) ;
- J10b : 234 `worker_start`, 235 `worker_get`, 236 `worker_read`, 237 `worker_list`, 238 `worker_end`,
  239 `worker_permission`, 240 `orch_dispatch`, 241 `codex_prepare`, 242 `team_tmux` ;
- J10c : 243 `activity_list`, 244 `activity_mark`, 245 `human_answer` ;
- J10d : 246 `task_items_list`, 247 `task_item_get`, 248 `task_item_update`, 249 `projects_v2_list`,
  250 `projects_v2_get`, 251 `projects_v2_field_set` ;
- J10e : 252 `tracker_source_list`, 253 `tracker_source_set`, 254 `tracker_source_test`, 255 `tracker_source_remove`,
  256 `linear_call`, 257 `jira_call`, 258 `tracker_media_get`.

**Réponses** :
- J10a : 109 `orch_receipt`, 110 `orch_runs`, 111 `orch_tasks`, 112 `orch_messages`, 113 `orch_gates`,
  114 `workspace_ps_result` ;
- J10b : 115 `worker`, 116 `workers`, 117 `worker_output` ;
- J10c : 118 `activity` ;
- J10d : 119 `task_items`, 120 `task_item`, 121 `projects_v2` ;
- J10e : 122 `tracker_sources`, 123 `tracker_result`, 124 `tracker_media`.

Ruling: les verbes de fin de vie (`stop`, `abandon`, `release`, `keep-open`, `retain`), de permission (`approve`,
`deny`) et de préambule (`dispatch`, `dispatch-show`, `brief`) passent chacun par une requête à variante, alors que le
plan du 24 leur en donnait une par verbe — les 44 requêtes réservées doivent couvrir cinq plans et laisser une
réserve, et ces verbes partagent leurs champs — coût si faux : un `match` de plus dans le démon.

## 11. Backlog : lignes servies et déplacées

**Lignes de J10** (`docs/features.md`, `main`) :
- l. 536 (et l. 115) terminal miroir → J10c ;
- l. 540 → J10a, J10b ;
- l. 541 → J10b ; démarrer sur un serveur appairé → **J11** ;
- l. 542 → J10a ;
- l. 543 portes → J10a ; `approve` et `deny` → J10b, J10c ;
- l. 544 fédération → **J11** ;
- l. 545 panneau → J10c ;
- l. 546 → J10a ;
- l. 547 `agent send|read|wait` → **déjà J8b** ; J10a ajoute l'en-tête d'expéditeur ;
- l. 548 → J10a ;
- l. 549 `agent-context` → **déjà J8a** ;
- l. 553 → J10d, J10e ;
- l. 554 → J10e ; OAuth de Linear → **J14** (§13 Q2) ;
- l. 555 → J10e ; mot de passe de Jira Server et envoi de pièces jointes → **J14** ;
- l. 556, l. 557 → J10d, J10e.

**Reports entrants** :
- l. 136, l. 137 (Linear et Jira du dialogue de création) → J10e ;
- l. 146 inférence de la lignée → J10a, J10b ;
- l. 228 Projects v2 → J10d ; feuille de route → **J14** ;
- l. 234 → J10d ;
- l. 267 (équipes), l. 268, l. 479 → J10b ;
- l. 395 → J10c ; entre appareils → **J11** ; éléments de bots → **J13** ;
- l. 400 → J10c ;
- l. 402 → J10b, J10c ; vers une autre machine → **J11** ;
- l. 407 → J10c ;
- l. 427 → J10a (`nyris-orchestration`), J10e (`nyris-linear`, `nyris-jira`) ;
- l. 475 `ps` → J10a ;
- l. 478 `prepare-codex` → J10b ; WSL → **J14** ;
- l. 484 → J10a, J10b ;
- l. 486, l. 487 → J10e ;
- l. 133, l. 220, l. 240 (multi-dépôts, dossiers de tâches) → **J14**.

  Ruling: les projets multi-dépôts et les dossiers de tâches restent en J14 — le propriétaire n'a aucun projet
  multi-dépôt, et le besoin courant (plusieurs dépôts en parallèle) est couvert par des travailleurs `new-top-level
  --project` — coût si faux : un dossier de tâches commun attend J14.
- J5e, règle « travailleurs d'orchestration » → J10b ; « exécutions d'automatisation » → **J13**.

**Non repris d'Orca** (aucune ligne de `docs/features.md`) :
- le réglage « Laisser les coordinateurs approuver » ;
- `--from` ;
- l'interrupteur « expérimental » ;
- `run`, `run-stop`, `coordinator-start|stop`, qu'Orca garde sans effet.

## 12. Index des Rulings

Chaque Ruling est écrit en entier à l'endroit où il sert. Liste :
- **§4** (sept Rulings) :
  - modèle d'Orca dans le démon ;
  - réveil par `AgentSend` et `ChatSend` ;
  - `curl` du système, secret sur stdin ;
  - trousseau par `keyring-core` (`vault/`) ;
  - repli par fichier 0600 ;
  - jeton des chats ;
  - pages numérotées.
- **§5.2** : le jeton prouve un agent qui suit la CLI ; pas de `--from` ; en-tête d'expéditeur.
- **§5.3** : cycles refusés ; idempotence ; autorité du coordinateur.
- **§5.4** : portée du courrier ; pointeur de réveil ; plafond de réveils.
- **§5.5** : porte `--human`.
- **§5.6** :
  - encadré de `--item` ;
  - Codex en bac à sable ;
  - confiance du dépôt ;
  - « le silence ne prouve rien » ;
  - courses et redémarrages ;
  - disjoncteur ;
  - bornes.
- **§5.7** : accès complet ; pas d'adoption ; `deny_stale` ; `approve` proposé.
- **§5.8** : `ps` lu à la demande.
- **§5.10** : lignée inférée.
- **§5.11** : pont tmux borné à l'équipe.
- **§5.12** : plusieurs modèles, délégation et chat latéral sur l'existant.
- **§5.13** : pas de champ de durée de nettoyage.
- **§5.14** : recherche groupée et mutations en file ; une seule puce d'issue.
- **§5.15** : source connectée par l'humain seul ; secret et texte par stdin.
- **§5.16** : médias de même origine.
- **§5.18** : bande d'équipe ; miroir jamais pilote.
- **§5.23** : aucun raccourci global.
- **§10.1** : requêtes à variante.
- **§11** : multi-dépôts en J14.

Les plus lourds de conséquences sont les trois de la sécurité (trousseau et `curl` par stdin, `approve` proposé,
jeton = agent qui suit la CLI) et le découpage.

## 13. Questions au propriétaire

Aucune ne bloque la construction : chaque recommandation est appliquée par défaut.

- **Q1. Invite du trousseau macOS sur les binaires non signés.** Tant que J14a n'a pas signé Nyris, chaque nouveau
  binaire du démon est une autre application aux yeux du trousseau, qui redemande l'accès à l'entrée `Nyris`.
  *Recommandation* : accepter ces invites pendant le développement (« Toujours autoriser ») ; elles disparaissent avec
  la signature de J14a. Autre choix possible : signer dès maintenant les builds de développement avec votre identité
  Apple. Cela demande un compte Apple Developer payant, que vous seul pouvez ouvrir ou utiliser.
- **Q2. OAuth de Linear.** Il faut une application OAuth enregistrée chez Linear, au nom du propriétaire du dépôt, et
  son secret client. *Recommandation* : clés d'API personnelles en J10 (comme Orca à ses débuts) et OAuth en J14 ;
  n'ouvrir l'application Linear que si un utilisateur autre que vous le demande.
- **Q3. Comptes de test Linear et Jira.** La vérification manuelle demande un espace de travail Linear et un site Jira
  Cloud de test, à votre nom. Les deux ont une offre gratuite. *Recommandation* : en créer un de chaque, séparés de vos
  vrais comptes ; la CI n'en a pas besoin, car elle utilise `nyris-fake-tracker`.
- **Q4. Jira Data Center.** Aucun accès à un vrai Data Center n'est prévu. *Recommandation* : livrer Server et Data
  Center sur la base de leur API documentée et du faux serveur, et le marquer « non vérifié sur un vrai serveur » dans
  `features.md` jusqu'à ce que quelqu'un en ait un.

## 14. Notes pour les autres jalons (à reporter par leurs specs, sans toucher leurs fichiers ici)

- **J12i** (pile réseau) : `crates/nyris-daemon/src/net/{mod.rs,curl.rs}` sont créés par J10e ; J12i les étend
  (`net::fetch` au-dessus des briques de `net::curl`) au lieu de les créer. J11d, J13a et J14a les étendent aussi
  (réconciliation du 2026-12-28, §16).
- **J13a et J14d** (coffre) : `vault/store.rs` (`keyring-core` 1.1 et les trois magasins, `keyring` n'est pas pris :
  §3) et `vault/curl_stdin.rs` sont créés par J10e, avec la table `vault_entries` (posée par J10a dans `0015`) et la
  constante `CAP_VAULT`. J11a1 et J12e y rangent leurs clés ; J13a ajoute `SecretOp` (et annonce `vault.v1`) ; J14d
  l'étend (références `vault:<nom>`, page Secrets, cartes de secret) et reprend `tracker_sources.secret` tel quel :
  aucune colonne `vault_ref` n'est à ajouter.
- **J11** : le jeton des chats et `Caller` servent au relais. Une requête relayée arrive `external`, sauf preuve de
  J11.
- **J13** : le courrier vers les bots réutilise `orch_messages`, sur une adresse `bot:<id>` à ajouter par J13.

## 15. Relecture de constructibilité : réponses adoptées

Un sous-agent neuf a relu cette spec comme un constructeur (2026-12-27). Ses réponses sont adoptées ci-dessous.
**Elles priment sur le texte des sections précédentes là où elles le précisent ou le contredisent.** Les plans du
2026-12-28 les appliquent.

### 15.1 Erreurs de fait corrigées

1. **Identité.** J8a règle 0 : « le démon décide qui appelle ; la parole du client ne compte jamais ».
   - L'identité vient de l'ascendance du pair : `ConnHandle.peer`, `HelloAck.caller_terminal_id`,
     `caller_human_possible`, `caller_tty_trusted`.
   - Le message proto prend le nom **`OrchCaller`**. `Caller` reste la struct de la CLI de J8a.
   - Le jeton prouve un chat, que le pty-host n'héberge pas, et contre-vérifie le terminal. S'il désigne un autre
     terminal ou chat que l'ascendance, `bad_agent_token`.
   - `human` n'est vrai qu'avec `caller_human_possible`.
2. **`agent send`** passe par `AgentMessage` de J8b (`cli.proto`, Request 154), pas par `AgentSend`.
   - `AgentMessage.caller = 7` porte l'`OrchCaller`.
   - Le démon construit lui-même l'`AgentSend` et l'en-tête : `AgentSend.sender = 9` est posé par le démon seul et
     effacé s'il vient d'un client.
3. **`ChatSend.sender = 60`.** Les blocs de J7 vont jusqu'à 59 dans chaque message créé par J7a.
4. **Crates.**
   - `keyring-core` 1.1, les trois magasins du système et `zeroize` en dépendance directe (pas `keyring`, §5.15, §16).
   - Le magasin global de la feature `v1` (`LazyLock`) n'est pas utilisé : `vault/store.rs` choisit et construit
     lui-même le magasin du système à la première utilisation. Les tests injectent celui de `keyring-core`. Le
     Step 0 de J10e vérifie l'API exacte dans les sources du crate.
   - Le repli se déclenche sur `NoDefaultStore` ou sur un échec à la création du magasin. L'échec n'est pas gardé en
     cache : « Tester » le refait.
5. **Ambre.** `NyrisTokens.agent_working` vaut `theme.ring`, l'ambre (J6a), et `atelier.json` met l'ambre sur
   `list.active` et `sidebar.primary`.
   - Les surfaces de J10 ne montrent un état d'agent ou de tâche qu'avec une icône, un mot et des tons neutres ou
     `agent_done`/`agent_waiting`. **Jamais `agent_working`.**
   - Le test « ambre » de J10c porte sur les seules surfaces neuves de J10.
   - L'écart de J6a avec la règle du coordinateur est signalé au §14 (note pour J6).
6. **Permission en attente.** J6a ne garde ni commande ni identifiant de demande.
   - `AgentHookEvent.tool_input = 26` (`agent.proto`, bloc J10 26–35) est posé par J10b : une chaîne de 4 Kio au
     plus, la commande ou le chemin tirés du `tool_input` du hook de Claude (`PermissionRequest`).
   - `prompt_ref = hex(sha256(terminal_id|session_id|since_ms))[..12]`.
   - Codex : outil seul, « commande inconnue » sur la carte.
7. **Nettoyage.** Nouvelle `KeepCause::OrchestrationWorker` (`"orchestration-worker"`, « travailleur actif ») ;
   `PROTECTIONS` passe de 16 à 17 couples (`upkeep/cleanup/rules.rs`).
8. **`WorkspaceCreate` n'a pas d'appelant.** Le démon infère le parent depuis le terminal ou le chat du pair (J8a).
   `no_parent = 23` reste.

### 15.2 Questions et réponses

| Q | Réponse adoptée |
|---|---|
| Q1 qui fait foi | ascendance du pair (J8a) ; jeton = preuve d'un chat et contre-vérification ; `human` = déclaré **et** `caller_human_possible` ; question dans le terminal seulement avec `caller_tty_trusted` |
| Q2 geste humain dans la CLI | toujours `HumanConfirm` de J8a (empreinte de la requête exacte, modale de l'app) ; repli dans le terminal seulement hors de l'app et dans un terminal de confiance ; `worker-start` est confirmé entier, à empreinte égale |
| Q3 « Autoriser une fois » en terminal | touche d'acceptation du catalogue, garde de `deny_stale` (même session, même `since_ms`, rien tapé depuis 1 s) ; sinon la carte passe `expired`, et l'humain ouvre le terminal |
| Q4 identifiant de demande | `prompt_ref` et `tool_input` (§15.1, point 6) |
| Q5 états d'une affectation | `starting`, `ready`, `running`, `settled` (avec `outcome` : `succeeded`, `failed`, `exited`, `lost`, `abandoned`, `circuit_broken`), `released`, `outcome_unknown` ; la vie (`live`, `exited`, `unverifiable`) se calcule à l'affichage ; J10a publie la table des transitions dans `nyris-runtime/src/orch.rs` |
| Q6 courrier de groupe | table `orch_deliveries (message_id, mailbox, handled_at?)` : une ligne par destinataire, créée à l'envoi ; `orch_messages.handled_at` disparaît |
| Q7 exécution courante | table `orch_current (caller_key PRIMARY KEY, run_id)` dans `0015` |
| Q8 attentes longues | `check --wait` et `ask --wait` sont des lectures hors `mutates`, avec un délai fixé par le client et `select!` sur la fermeture de la `WriteGate` ; le marquage « traité » se fait dans une écriture courte après le réveil |
| Q9 délai de `LinearCall` et `JiraCall` | délai client de 35 s pour `trackers.v1` ; un seul appel au trousseau en vol, les autres sortent aussitôt en `vault_locked` |
| Q10 dépendance échouée | les tâches dépendantes passent `blocked` (raison `dep_failed`) et une escalade part ; `completed → *` est permis à l'humain seul ; les autres transitions sont dans la table de Q5 |
| Q11 parent et `from_item` | parent inféré par le démon ; `from_item = 24` reste (chaîne `linear:`, `jira:`, URL), car `from_issue = 12` est un numéro de J5d |
| Q12 équipe tmux | `team_id` = id du terminal meneur, posé par le verbe `init` de `TeamTmux` ; un panneau créé avec un `team_id` est marqué d'office, même s'il est créé par le relais de l'app |
| Q13 réglages | `Request` 259 `j10_settings_set { key, value_json }`, connexion `Desktop` effective seulement ; clés `orchestration.*`, `activity.retentionDays`, `tasks.lastSource`, `tasks.hiddenSources` |
| Q14 liens d'Orca | relus à chaque connexion d'une source ; marque par source (`tasks.orca_links_copied.<source>`) |
| Q15 lien vers une source | colonne `tracker_sources.link_key` : la clé d'URL de l'espace Linear, ou l'hôte du site Jira, en minuscules, comme l'exige `issue_link_ok` |
| Q16 recherche multi-hôtes | un appel par hôte ; les `repo:` sont groupés en tranches de moins de 256 caractères (`QUERY_MAX`) |
| Q17 `curl` sous Windows | le test au vrai `curl` en HTTPS local est `#[cfg(unix)]` ; Windows utilise le faux `curl` |
| Q18 `--outcome` | ajouté à `send`, refusé hors du type `worker_done` |
| Q19 qui est l'app | genre effectif `Desktop` de J8a (pas de « rôle app » dans `Hello`) |
| Q20 `run-show --open` en J10a | `AppCommand` 25 défini ; la CLI sort avec 1 : « La vue Exécution arrive avec J10c » |

### 15.3 Sécurité : réponses adoptées

1. **Test humain sans jeton** (`env -u NYRIS_AGENT_TOKEN`). La règle Q1 le ferme : `caller_human_possible` est faux
   dans un terminal marqué, quel que soit le jeton. Test `orch_human_without_token_refused`.
2. **Jeton et confirmation.**
   - `TrackerSourceSet` se confirme **sans** jeton.
   - Le jeton suit dans `TrackerSourceSet { id, secret }`, accepté une seule fois, de la même connexion, dans les
     2 min qui suivent la confirmation.
   - Le champ `secret` est exclu du `Debug` de prost (`prost_build::Config::skip_debug`, `Debug` écrit à la main qui
     masque la valeur).
   - `vault_value_never_logged` couvre ce chemin.
   - Depuis l'app (`Desktop`), le jeton part dans la requête unique.
3. **`send-keys` du pont tmux** passe par `guard::input_refused` de J8a : il ne répond jamais à une permission ni à
   une question de Nyris.
4. **`claude-teams`.** Les options passent par une **liste blanche** (`--model`, `--resume`, `--continue`, `-p` et la
   liste fixée au plan), pour la tête comme pour chaque `split-window`. `--settings`, `--permission-mode` sous toutes
   leurs formes et `--dangerously-*` sont refusés à un appelant agent.
5. **Repli des jetons** par fichier 0600, jamais l'environnement (§4).
6. **Mode de permission inconnu** (agent tapé à la main, Codex sans hook) : refusé à l'adoption par un appelant agent.
7. **`--report-path`** : un chemin seul, confiné au worktree de l'affectation, jamais lu par le démon.
8. **Corps de `curl`** : refusé s'il commence par `@`. Toute copie du jeton (`format!` de l'en-tête) est en
   `Zeroizing`.
9. **`workspace ps`** lancé par un agent ne lit invites et réponses que dans son graphe d'exécution ; hors graphe,
   seulement l'état J6.
10. **Trousseau qui bloque** : un seul appel en vol (Q9).

### 15.4 Tables et budgets touchés

- §5.21 :
  - `orch_messages` perd `handled_at` ;
  - nouvelles tables `orch_deliveries` et `orch_current` ;
  - `tracker_sources` : `secret` vaut `keychain` ou `file`, et gagne `link_key`.
- §10.1 :
  - `Request` 259 `j10_settings_set` (J10a) ;
  - `AgentMessage.caller = 7`, `AgentSend.sender = 9` ;
  - `ChatSend.sender = 60` ;
  - `AgentHookEvent.tool_input = 26` (J10b).
- **Note pour J6** (§14) : `agent_working` sur l'ambre contredit la règle « ambre réservé » ; J10 ne s'en sert pas.

## 16. Réconciliation inter-jalons (2026-12-28)

Cette section vient de la relecture croisée des specs et plans J10 à J14 (`.superpowers/sdd/docs-j10-j14-cross-review.md`
dans l'arbre de travail du coordinateur). **Elle prime sur le texte qui précède** là où elle le précise ou le contredit ;
les plans du 2026-12-28 de ce jalon sont corrigés en conséquence. Règle générale : le premier jalon de la chaîne
J10 → J11 → J12 → J13 → J14 qui pose un module, une capacité, une table, un message ou une grammaire le possède ; les
suivants l'étendent (« Modify », `ALTER`, variantes neuves) et ne le recréent jamais.

### 16.1 Portées sur un lien (C1)

J11a2 classe toutes les requêtes de J10 (216 à 259) dans `link::scope::rule`, sous leurs noms du 2026-12-28 (§10.1) :
`orch_dispatch { show, brief }` en `Read`, `{ inject }` en `Control` ; `worker_end` et `worker_permission { deny }` en
`Control`, `worker_permission { approve }` par `refusal(conn)` ; `human_answer` en `ControlHuman` ; `tracker_source_set`
et `tracker_source_remove` en `HumanGesture` ; `j10_settings_set` en `LocalOnly`. J10 n'a rien à écrire dans
`link/scope.rs`, qui n'existe pas encore à sa fusion.

### 16.2 Ce que J10 possède et ce qui a changé

- **Réseau (C3)** : J10e crée `crates/nyris-daemon/src/net/{mod.rs,curl.rs}` (`net::curl::call`, `locate`,
  `parse_version`, `MIN_VERSION`, `Provider`, `Call`, `Net`). J11d (mode « cible secrète » des notifications), J12i
  (`net::fetch`, `guard.rs`, `cache.rs`, `log.rs`), J13a (`Provider::Service`) et J14a (`hosts.rs`, `proxy.rs`, usages)
  l'étendent. Le faux `curl` des tests est celui de `nyris-fake-tracker` pour tous (M11).
- **Coffre (C2)** : J10e crée `vault/` (`keyring-core` 1.1 et les trois magasins ; `keyring` n'est pas pris), un seul
  service de trousseau `dev.nyris.app`, des comptes `<espace de noms>/<nom>` (espace de noms de 16 caractères dans `meta`,
  clé `vault.namespace`), la constante `CAP_VAULT = "vault.v1"` (annoncée par J13a) et `vault/curl_stdin.rs`. La table
  `vault_entries` est créée par J10a dans `0015` (§5.21) ; `0018` et `0019` ne la recréent pas. J11a1 (clés du lien),
  J12e (clé maîtresse du coffre du navigateur, `browser/<id>`), J13a (`SecretOp`, `Fallback::Refuse` posé par J12e) et J14d (variantes
  de `SecretOp`, migration des anciens emplacements) l'étendent.
- **Champs partagés (I2)** : `ProjectSettings` 23–32 et `ProjectSettingsSet` 12–21 (premier numéro libre après J9 :
  `forge_remote` 20 et `ProjectSettingsSet` 9 sont pris par J5d, J9b se décale en 21–22 et 10–11). Les jalons suivants
  prennent chacun dix numéros : J11 33–42 / 22–31, J12 43–52 / 32–41, J13 53–62 / 42–51, J14 63–72 / 52–61.
- **Ancienne spec (I8)** : la spec et les cinq plans J10 du 2026-12-24 portent l'encart « Remplacé ».
- **Chaîne** : J10 → J11 → J12 → J13 → J14 ; J14 part après la fusion de J13.
