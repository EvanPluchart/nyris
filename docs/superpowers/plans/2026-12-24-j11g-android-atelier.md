# J11g — Android : atelier : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j11*.md` et la spec
> `2026-12-28-j11-relay-distant-mobile-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** neuvième plan de J11 (spec §7), **en parallèle de J11h** (iOS), **après la fusion de J11f et de
J11i**. Il vit dans le dépôt **`nyris-android`** (créé par J11d T1) et part de l'étiquette **`link-v1.2`** du dépôt
principal (posée par le second fusionné de J11f et J11i : contrats `hosts.v1` et `ssh.v1`, leurs goldens et ceux des
écrans d'avant J11 enregistrés par J11f T12). Il ajoute à l'app « Piloter » de J11d l'atelier : fichiers, git, revue
et PR, nouvel espace, Tâches, historique, commandes rapides, comptes et usage, MCP, machine, liens d'invite. Ensuite :
J11j ∥ J11k.

**Goal :** à la fin de J11g, depuis un téléphone Android, on parcourt et modifie les fichiers d'un espace (aperçu par
les visionneuses du système), on indexe et committe, on relit un diff ligne à ligne avec des notes, on gère une PR
(vérifications, approbation, fusion), on crée un espace sur une machine choisie ou ajoute un projet, on trie les
Tâches, on reprend une session ou confie un espace, on lance une commande rapide, on change de compte d'agent, on gère
les serveurs MCP, on met à jour un démon géré par preuve humaine et on ouvre un lien d'invite en brouillon jamais
envoyé.

**Architecture :**
- **Dépôt `nyris-android`** seulement ; aucun changement du dépôt principal (un manque de contrat s'ajoute par un
  amendement au plan propriétaire de la capacité, avant l'étiquette suivante : règle de J11a1).
- `app/src/main/kotlin/dev/nyris/android/ui/atelier/{files,git,review,create,tasks,history,quick,accounts,mcp,machine,
  links}/` (écrans Compose) ; `model/atelier/` (vues-modèles) ; `store/Views.kt` (vues enregistrées par appareil) ;
  `share/Preview.kt` (`FileProvider` et `ACTION_VIEW`).
- Toutes les requêtes passent par `LinkClient.request` (J11d T1) en octets Wire ; les gestes humains par
  `HumanGesture.run` (J11d T9) ; les envois hors ligne par `Outbox` (J11d T10), seulement pour les requêtes à
  `client_op_id` ; la saisie de terminal jamais.
- Un écran dont la capacité manque sur l'hôte (`HelloAck.capabilities`) reste **masqué** ; ses tests rejouent les
  goldens de la capacité (`core/crates/nyris-link/goldens/*.json`).

**Tech Stack :** celle de J11d (Kotlin, Jetpack Compose, Wire, `androidx.biometric`, Photo Picker) ;
`androidx.core.content.FileProvider` ; Storage Access Framework (`ACTION_CREATE_DOCUMENT`, `ACTION_OPEN_DOCUMENT`) pour
envoyer et télécharger. **Aucune dépendance neuve** hors d'AndroidX déjà présent ; une visionneuse absente du téléphone
(EPUB) le dit, l'app n'en embarque aucune.

**Spec :** `docs/superpowers/specs/2026-12-24-j11-relay-distant-mobile-design.md` : §5.9 (portées vues du téléphone) ;
§5.10 (geste humain) ; §5.17 (commandes rapides) ; §5.18 (« Ajouter un projet ») ; §5.20 (démons gérés, invites SSH) ;
§5.25 « Atelier » en entier ; §5.30 ; §5.32 ; §6 « Apps mobiles » ; §7 « J11g » ; §8 l. 242, 563, 609, 633–641, 643,
650, 669–672, 674, 677, 684–686. Plans amont : `2026-12-24-j11d-android-piloter.md` (dépôt, `LinkClient`,
`HumanGesture`, `Outbox`, `Links`, écrans communs), `2026-12-24-j11f-plusieurs-machines.md` (`hosts.v1`, goldens de
l'atelier, `prompt_links.json`), `2026-12-24-j11i-hotes-ssh.md` (`ssh.v1`), `2026-12-24-j9a-socle-fichiers.md`
(`FileRead`, `FileWrite`, `DirList`, `FileOp`, `FileSearch`), `2026-12-24-j5a-socle-git.md` (`GitStatusGet`,
`GitStage`, `GitCommit`, `GitDiffFile`), `2026-12-24-j5c-graphe.md` (`GitGraphRows`, `GitCommitGet`),
`2026-12-24-j5b-diff-revue.md` (`ReviewNoteSet`, `ReviewNotes`), `2026-12-24-j5d-hebergeurs.md` (`ReviewGet`,
`ReviewAction`, `ChecksGet`, `CheckLogGet`, `ReviewCreate`), `2026-12-24-j10d-taches-forges.md` et
`2026-12-24-j10e-linear-jira.md` (`TaskItemsList`, `TaskItemGet`, `TaskItemUpdate`, `ItemComment`, tri),
`2026-12-24-j6e-revue-agents.md` (`AgentSessionList`, `AgentSessionOpen`), `2026-12-24-j7f-cycle-historique.md`
(`ChatHandoff`), `2026-12-24-j6d-limites.md` (`AccountList`, `AccountAction`, `UsageGet`),
`2026-12-24-j8d-mcp.md` (`McpList`, `McpCheck`, `McpApply`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local
`/Users/e-pluchart/projects/perso/.refs/orca` : `mobile/app/h/[hostId]/{files,source-control,review,tasks,
agent-history,accounts.tsx,mcp.tsx}`, `mobile/src/host-update-notice`, `mobile/src/worktree` (parcours et textes,
aucun code React repris). T3Code (MIT, d'après le texte de `docs/features.md` seulement) : revue native, PR, tickets,
graphiques d'usage, tri, liens d'invite.

**Écart avec la spec §7 :** aucun dans l'ordre (neuf tâches). Décision « à vérifier au plan » :
- **l. 672** (« Workflow run timeline and step approvals », `t3:apps/mobile/src/features/workflows`) : ce sont les flux
  d'automatisation de T3Code, pas GitHub Actions → **J13** (avec les automatisations). Les vérifications d'une PR
  (exécutions de GitHub Actions comprises, journal par `CheckLogGet`) sont à l'écran PR de la tâche 3 (l. 635).

## Numéros

**Aucun numéro** (table de J11a1, ligne J11g) : l'app lit `proto/` à l'étiquette.

## Étiquettes et dépôts

| Quoi | Valeur |
|---|---|
| Dépôt | `nyris-android` (J11d T1) |
| Étiquette de départ | `link-v1.2` (dépôt principal, posée par le second fusionné de J11f et J11i) |
| Sous-module | `core/` passé de `link-v1.1` à `link-v1.2` par la tâche 1 ; Wire régénéré ; jamais modifié depuis l'app |
| Étiquette posée | aucune |

## Écrans et textes de l'atelier (contrat partagé avec J11h)

Cette table est la source ; J11h la reprend telle quelle. Français ; anglais par les fichiers de langue.

| Écran | Textes et éléments |
|---|---|
| Fichiers | arbre (dossiers d'abord), « Rechercher dans l'espace », « Nouveau fichier », « Nouveau dossier », « Renommer », « Supprimer… » (« Supprimer <nom> ? Il part à la corbeille de l'espace »), « Envoyer un fichier ici », « Télécharger sur le téléphone », « Ouvrir avec… » ; édition : « Enregistrer », conflit : « Le fichier a changé sur la machine — Recharger / Garder le mien » ; « Aucune application ne lit ce format » |
| Git | « Changements », « Indexés », « Indexer », « Retirer de l'index », champ « Message du commit », « Committer » ; « Commits de la branche », fichiers d'un commit |
| Revue | diff par fichier, « Afficher le contexte », sélection de lignes, « Ajouter une note », notes de revue ; « Commentaires de la PR » |
| PR | état, discussion, « Vérifications » (réussies, échouées, en cours ; « Voir le journal »), relecteurs, « Approuver », « Fusionner » (geste), « Modifier le titre », « Modifier la description », espaces et agents liés |
| Nouvel espace | modes « Smart », « GitHub », « GitLab », « Linear », « Jira », « Branche », « Nom » ; « Exécuter sur : <machine> » (« Automatique ») ; « Ajouter un projet » : « Dossier existant », « Cloner », « Créer » |
| Tâches | sources, filtres, détail, « État », « Assigné à », « Étiquettes », « Commenter », « Vues » (enregistrées sur ce téléphone), « Démarrer un espace », « Cloner vers… » (Projects v2), « Trier avec un agent » ; bandeau « Contenu non fiable » |
| Historique | sessions d'agents par espace, « Reprendre », « Changer d'agent », « Confier l'espace » (champ « Objectif ») |
| Commandes rapides | « Terminal » / « Invite d'agent », « Avec Entrée » / « Sans Entrée », « Ajouter », « Modifier », « Supprimer », portée « Globale » / « Ce projet », « Copier » |
| Comptes et usage | compte actif par agent, « Changer de compte », fenêtres d'usage, « Réinitialisé dans 2 h 14 », « Crédits de réinitialisation Codex : Utiliser », coût par jour (graphique), limites partagées ; composer : « Limite presque atteinte (92 %) » |
| MCP | serveurs par agent, état, « Vérifier », « Activer pour ce projet » |
| Machine | pression (« Charge 1,2 par cœur · mémoire 64 % », pastille « chargée »), version du démon, « Mettre à jour » (geste humain, démon géré), « Mise à jour des CLI d'agents et de l'app de bureau : bientôt » |
| Liens | `nyris://prompt?…` → brouillon rempli, « Envoyer » reste à toucher ; liens profonds vers machine, espace, agent, PR |
| Invite SSH | « Phrase de passe pour <clé> » (masquée), « Code de vérification », « Empreinte de <hôte> : SHA256:… — Se connecter / Annuler », « Touchez votre clé de sécurité » |

Direction « Atelier » : graphite `#0e0f11`, un seul accent ambre `#e0a458` ; teintes de machine de `NyrisTokens`
(`machine_accents`, `tokens.json`) ; état en icône **et** en mot.

## Règles du coordinateur

0. **Un geste humain n'est composé que par le démon** : « Fusionner », « Mettre à jour » un démon géré, une approbation
   qui élargit une permission passent par `HumanGesture.run`, qui montre le résumé rendu par le démon pour les octets
   exacts envoyés. Propriétaire : **tâches 3, 8**.
1. **Un lien d'invite n'envoie jamais** : il remplit un brouillon (`Drafts` de J11d). Propriétaire : **tâche 8**.
2. **Rien ne sort du bac à sable sans geste** : un aperçu passe par un fichier du cache de l'app partagé par
   `FileProvider` avec `FLAG_GRANT_READ_URI_PERMISSION` seulement ; un téléchargement passe par le sélecteur du système ;
   le cache de l'atelier est vidé au verrou (5 min). Propriétaire : **tâche 1**.
3. **Écran masqué sans sa capacité** : une capacité absente masque l'écran ou l'action, jamais d'erreur à l'usage.
   Propriétaire : **tâche 9** (test transverse), chaque tâche pour ses écrans.

## Carte du parallélisme

Un agent pour ce dépôt. Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9**. Construction en CI ; sur le Mac, seuls les tests
JVM, jamais un émulateur.

## Global Constraints

- Celles de J11d valent sans changement : `nice -n 10 ./gradlew --max-workers=3 …` ; commande des Steps 2 et 4 quand
  la tâche n'en écrit pas : `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest --tests '<classe de test de
  la tâche>'` (FAIL puis PASS) ; tests d'interface sur émulateur **en CI seulement** ; licences Apache-2.0, MIT, BSD,
  OFL ; Android 11 et plus ; aucun Google Play Services ; actions GitHub épinglées par SHA.
- Contrats : chaque écran a un test de contrat qui rejoue le golden de sa requête contre le faux hôte `test-host`
  (`ContractTest`, J11d T12) ; aucune requête construite à la main hors de Wire.
- Bornes : aperçu ≤ 50 Mio (au-delà : « Trop gros pour le téléphone — Télécharger ») ; envoi d'un fichier ≤ 50 Mio par
  les écritures de J9 ; édition de texte ≤ 2 Mio.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, messages en français.

## Review Focus

1. **Une mise à jour de démon sans preuve** : « Mettre à jour » envoie `ManagedServerAction { UPDATE }` au démon qui
   gère l'hôte par `HumanGesture.run` ; sans biométrie, rien ne part ; le texte montré est le résumé du démon. → tâche
   8 (`managed_update_uses_human_gesture`).
2. **Un lien d'invite qui envoie** : vecteurs `prompt_links.json` rejoués ; aucun `ChatSend`, `AgentSend` ni
   `TerminalInput` émis par l'ouverture d'un lien. → tâche 8 (`prompt_link_never_sends`).
3. **Un fichier qui fuit du bac à sable** : aperçu par `content://` à droit de lecture temporaire, jamais `file://` ;
   cache vidé au verrou. → tâche 1 (`preview_uses_fileprovider_grant`, `atelier_cache_cleared_on_lock`).
4. **Un tri qui fait confiance au contenu d'un ticket** : « Trier avec un agent » montre « Contenu non fiable » et
   transmet le texte du ticket encadré comme le fait J8b. → tâche 5 (`triage_marks_untrusted`).
5. **Un écran qui appelle une capacité absente** : hôte sans `hosts.v1` → « Commandes rapides » et pastille masquées ;
   sans `ssh.v1` → « Mettre à jour » masqué ; aucune requête émise. → tâche 9 (`screens_hidden_without_capability`).

---

### Task 1 : fichiers (arbre, recherche, aperçu système, édition, envoi, téléchargement)

**Files :** Modify `.gitmodules`/`core` (→ `link-v1.2`), `link/build.gradle.kts` (Wire régénéré) ; Create
`app/src/main/kotlin/dev/nyris/android/ui/atelier/files/{FilesScreen.kt,FileEditor.kt,FileSearchSheet.kt}`,
`model/atelier/FilesViewModel.kt`, `share/Preview.kt`, `app/src/main/res/xml/file_paths.xml` ; Modify
`AndroidManifest.xml` (`FileProvider`), `ui/host/HostHomeScreen.kt` (entrée « Fichiers ») ; Test :
`FilesViewModelTest.kt`, `PreviewTest.kt`, `FilesContractTest.kt`, `FilesScreenTest.kt` (CI).

**Interfaces :**
- Consumes : `DirList`, `FileRead` (par morceaux), `FileWrite` (version attendue, garde de conflit de J9), `FileOp`
  (créer, renommer, corbeille), `FileSearch`, `TextSearch` (J9) ; `Links`, verrou (J11d T2).
- Produces :
  - `FilesViewModel` : arbre paresseux par `DirList`, recherche (noms puis texte), opérations (suppression confirmée),
    édition (texte et Markdown ≤ 2 Mio ; `FileWrite` avec la version lue ; conflit → choix de la table) ;
  - `Preview.open(file)` : lecture dans `cacheDir/atelier/`, `FileProvider.getUriForFile`, `ACTION_VIEW` avec
    `FLAG_GRANT_READ_URI_PERMISSION` (images, PDF, audio, vidéo, EPUB si une app le lit, CSV) ; aucune app → texte de la
    table ; `Preview.clear()` appelé par le verrou ;
  - envoi : `ACTION_OPEN_DOCUMENT` → écriture dans le dossier choisi (≤ 50 Mio) ; téléchargement :
    `ACTION_CREATE_DOCUMENT` → lecture par morceaux.
- [ ] **Step 0 :** `git -C core fetch --tags && git -C core checkout link-v1.2`, régénérer Wire, `nice -n 10 ./gradlew
  --max-workers=3 :app:testDebugUnitTest` → les tests de J11d restent verts.
- [ ] **Step 1 : tests rouges** : `tree_lazy_dirs_first` ; `edit_conflict_guard` (version changée → choix montré, rien
  écrasé) ; `delete_needs_confirmation` ; `preview_uses_fileprovider_grant` (`Intent.data.scheme == "content"`, drapeau
  de lecture seul) ; `atelier_cache_cleared_on_lock` ; `preview_size_cap_50mib` ; contrat `files_against_test_host`
  (goldens de J9) ; Compose `files_screen_actions`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : fichiers, aperçu système, édition, envoi et téléchargement ».

### Task 2 : git (changements, indexer, committer, commits)

**Files :** Create `ui/atelier/git/{GitScreen.kt,CommitSheet.kt,CommitsScreen.kt}`, `model/atelier/GitViewModel.kt` ;
Test : `GitViewModelTest.kt`, `GitContractTest.kt`, `GitScreenTest.kt` (CI).

**Interfaces :**
- Consumes : `GitStatusGet`, `GitStage` (indexer, retirer), `GitCommit`, `GitGraphRows` (commits de la branche),
  `GitCommitGet` (fichiers d'un commit), `GitChanged` (événement).
- Produces : écran des changements (indexés, non indexés), indexer et retirer par fichier, message et « Committer »
  (bouton inactif sans message ni fichier indexé) ; commits de la branche et leurs fichiers ; erreur de git du démon
  montrée telle quelle.
- [ ] **Step 1 : tests rouges** : `stage_unstage_roundtrip` ; `commit_disabled_without_message` ;
  `branch_commits_listed` ; contrat `git_against_test_host` ; Compose `git_screen_states`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : git, indexer, committer, commits ».

### Task 3 : revue et PR (diff, notes, commentaires, vérifications, fusion)

**Files :** Create `ui/atelier/review/{DiffScreen.kt,NoteSheet.kt,PrScreen.kt,ChecksScreen.kt}`,
`model/atelier/{ReviewViewModel.kt,PrViewModel.kt}`, `store/Views.kt` ; Test : `ReviewViewModelTest.kt`,
`PrViewModelTest.kt`, `ReviewContractTest.kt`, `PrScreenTest.kt` (CI).

**Interfaces :**
- Consumes : `GitDiffFile`, `ReviewNoteSet`, `ReviewNotes` (J5b) ; `ReviewGet`, `ReviewAction` (approuver, fusionner,
  titre, description, commentaire), `ChecksGet`, `CheckLogGet` (J5d) ; `HumanGesture.run` (J11d T9).
- Produces :
  - diff natif par fichier (lignes ajoutées, retirées, contexte replié « Afficher le contexte »), sélection d'une plage
    de lignes → note de revue ; commentaires de la PR ;
  - écran PR : état, discussion, vérifications et journal, relecteurs, « Approuver », « Fusionner » (geste humain quand
    le démon l'exige ; sinon `control`), modifier titre et description, espaces et agents liés ; PR de toutes les
    machines regroupées (même dépôt distant, J11f T11) ; vues de PR enregistrées **sur ce téléphone** (`store/Views.kt`,
    jamais envoyées).
- [ ] **Step 1 : tests rouges** : `line_selection_to_note` ; `context_folding` ; `merge_through_human_gesture` (résumé
  du démon montré) ; `checks_states_and_log` ; `pr_views_local_only` (aucune requête à l'enregistrement d'une vue) ;
  `prs_grouped_across_hosts` ; contrat `review_against_test_host`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : revue native, notes, PR, vérifications, fusion ».

### Task 4 : nouvel espace et ajout de projet, choix de machine

**Files :** Create `ui/atelier/create/{CreateWorkspaceSheet.kt,AddProjectSheet.kt}`,
`model/atelier/CreateViewModel.kt` ; Test : `CreateViewModelTest.kt`, `CreateContractTest.kt` (CI).

**Interfaces :**
- Consumes : création d'espace de J3/J5d/J10e (modes Smart, GitHub, GitLab, Linear, Jira, Branche, Nom) ; `ProjectAdd`,
  `ProjectClone`, `ProjectCreate` (J3) et `ProjectSetupCreate` (J11f) ; `HostPressure` (J11f) ; règle « automatique »
  de J11f (`pick_auto` : plus petite charge parmi les machines connectées qui ont un emplacement, égalité → la machine
  du bureau qui sert le téléphone).
- Produces : feuille « Nouvel espace » (mode, nom ou ticket, « Exécuter sur ») ; « Ajouter un projet » (dossier
  existant sur la machine, clonage par les identifiants de la machine, création) ; `client_op_id` sur chaque création
  (`Outbox` dédoublonne) ; opération longue suivie (`OperationProgress`).
- [ ] **Step 1 : tests rouges** : `run_on_lists_hosts_with_checkout` ; `auto_picks_lowest_pressure` (même table de
  cas que J11f) ; `create_has_client_op_id` ; `add_project_three_ways` ; contrat `create_against_test_host`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : nouvel espace, ajout de projet, choix de machine ».

### Task 5 : Tâches (détail, édition, vues par appareil, cloner vers, trier avec un agent)

**Files :** Create `ui/atelier/tasks/{TasksScreen.kt,TaskDetailScreen.kt,TriageSheet.kt}`,
`model/atelier/TasksViewModel.kt` ; Modify `store/Views.kt` ; Test : `TasksViewModelTest.kt`, `TasksContractTest.kt`,
`TasksScreenTest.kt` (CI).

**Interfaces :**
- Consumes : `TaskItemsList`, `TaskItemGet`, `TaskItemUpdate`, `ItemComment` (J10d, J10e), « Cloner vers » de Projects
  v2 (J10d), démarrage d'un espace depuis un ticket, tri par un agent (J10d).
- Produces : liste par source et filtres ; détail (état, assigné, étiquettes, commentaires) ; vues enregistrées sur ce
  téléphone (l. 242) ; « Démarrer un espace » (tâche 4) ; « Cloner vers… » ; « Trier avec un agent » : feuille
  d'agent, bandeau « Contenu non fiable », texte du ticket transmis encadré (règle de J8b).
- [ ] **Step 1 : tests rouges** : `filters_and_sources` ; `edit_state_assignee_labels` ; `task_views_local_only` ;
  `triage_marks_untrusted` ; `clone_to_project_v2` ; contrat `tasks_against_test_host`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : Tâches, vues du téléphone, tri par un agent ».

### Task 6 : historique des sessions, reprendre, confier l'espace ; commandes rapides

**Files :** Create `ui/atelier/history/{HistoryScreen.kt,HandoffSheet.kt}`, `ui/atelier/quick/{QuickCommandsScreen.kt,
QuickCommandEditor.kt}`, `model/atelier/{HistoryViewModel.kt,QuickCommandsViewModel.kt}` ; Modify
`ui/terminal/TerminalScreen.kt` (J11d : menu « Commandes rapides ») ; Test : `HistoryViewModelTest.kt`,
`QuickCommandsViewModelTest.kt`, `HistoryContractTest.kt`, `QuickContractTest.kt` (CI).

**Interfaces :**
- Consumes : `AgentSessionList`, `AgentSessionOpen` (J6e), reprise d'agent de J6b, `ChatHandoff` (J7f), lancement
  d'agent de J6b (objectif en invite) ; `QuickCommandList`, `QuickCommandSet`, `QuickCommandDelete`,
  `QuickCommandsChanged` (J11f, `hosts.v1`).
- Produces :
  - historique par espace ; « Reprendre » ; « Changer d'agent » ; « Confier l'espace » (agent, objectif ; même
    chemin que le lancement de J11d T9, geste humain pour l'accès complet) ;
  - commandes rapides **de la machine du terminal** : lancer (terminal avec ou sans Entrée ; invite d'agent vers le
    composer, jamais envoyée seule), ajouter, modifier, supprimer, portée, copier ; liste à jour par
    `QuickCommandsChanged` (sens bureau → téléphone et retour) ; un lancement passe par `TerminalInput` (jamais en
    file, règle 2 de J11d).
- [ ] **Step 1 : tests rouges** : `resume_session` ; `handoff_with_goal` ; `quick_list_from_terminal_host` ;
  `quick_agent_prompt_fills_composer` ; `quick_terminal_never_queued` ; `quick_changed_refreshes` ; contrats
  `history_against_test_host`, `quick_against_test_host` (goldens `hosts.v1`).
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : historique, reprise, confier l'espace, commandes rapides ».

### Task 7 : comptes, usage, crédits de Codex, avertissements du composer

**Files :** Create `ui/atelier/accounts/{AccountsScreen.kt,UsageChart.kt}`, `model/atelier/AccountsViewModel.kt` ;
Modify `ui/chat/Composer.kt` (J11d) ; Test : `AccountsViewModelTest.kt`, `AccountsContractTest.kt`,
`UsageChartTest.kt`.

**Interfaces :**
- Consumes : `AccountList`, `AccountAction` (changer de compte, utiliser un crédit de réinitialisation Codex), `UsageGet`,
  `UsageChanged` (J6d).
- Produces : compte actif par agent et bascule ; fenêtres d'usage et compte à rebours ; « Utiliser » un crédit Codex
  (idempotent : `client_op_id`, rejoué sans double usage) ; graphique du coût par jour (Canvas Compose, sans
  bibliothèque), limites partagées ; composer : avertissement au-delà de 90 % de la fenêtre courante.
- [ ] **Step 1 : tests rouges** : `switch_account` ; `codex_credit_idempotent` ; `reset_countdown_text` ;
  `composer_warns_above_90` ; `usage_chart_points` ; contrat `accounts_against_test_host`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : comptes, usage, crédits Codex, alerte du composer ».

### Task 8 : MCP, machine (pression, mise à jour d'un démon géré), liens d'invite

**Files :** Create `ui/atelier/mcp/McpScreen.kt`, `ui/atelier/machine/{MachineScreen.kt,SshPromptSheet.kt}`,
`ui/atelier/links/PromptLinks.kt`, `model/atelier/{McpViewModel.kt,MachineViewModel.kt}` ; Modify `DeepLinks.kt`
(J11d T11), `AndroidManifest.xml` (filtre `nyris://prompt`) ; Test : `McpViewModelTest.kt`, `MachineViewModelTest.kt`,
`PromptLinksTest.kt`, `McpContractTest.kt`, `MachineContractTest.kt`.

**Interfaces :**
- Consumes : `McpList`, `McpCheck`, `McpApply` (J8d) ; `HostPressureSubscribe`, `HostPressureChanged` (J11f) ;
  `ManagedServerGet`, `ManagedServerAction`, `SshPrompt`, `SshPromptAnswer` (J11i) ; `HumanGesture.run` ;
  `prompt_links.json` (J11f T12).
- Produces :
  - MCP : serveurs par agent, état, « Vérifier », « Activer pour ce projet » ;
  - Machine : pression (abonnée tant que l'écran est visible), pastille « chargée » aussi dans la liste des machines
    (J11d T4 la lit déjà) ; version du démon ; « Mettre à jour » un démon géré : `ManagedServerAction { UPDATE }` envoyé
    **au démon qui gère l'hôte** (le bureau qui l'a installé) par `HumanGesture.run` ; feuille d'invite SSH quand une
    connexion lancée depuis ce téléphone demande une phrase de passe, un code ou une empreinte (la réponse n'est
    jamais gardée) ;
  - liens : `nyris://prompt?…` analysé selon les vecteurs de J11f (texte ≤ 16 Kio, inconnus ignorés) → brouillon dans
    `Drafts`, composer ouvert, rien d'envoyé ; liens profonds `nyris://machine/…`, `…/workspace/…`, `…/agent/…`,
    `…/pr/…`.
- [ ] **Step 1 : tests rouges** : `mcp_check_and_enable` ; `pressure_subscribed_while_visible` ;
  `managed_update_uses_human_gesture` ; `ssh_prompt_answer_not_stored` ; `prompt_link_never_sends` ;
  `prompt_link_vectors` ; `deep_links_route` ; contrats `mcp_against_test_host`, `machine_against_test_host` (goldens
  `ssh.v1`).
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : MCP, machine et mise à jour par preuve, liens d'invite ».

### Task 9 : accessibilité, bout en bout

**Files :** Create `app/src/androidTest/…/AtelierEndToEndTest.kt`, `CapabilitiesTest.kt` ; Modify les écrans de
l'atelier (descriptions TalkBack), `NOTICE.md`, `docs/verification-manuelle.md` ; dépôt principal :
`docs/features.md` (branche et fusion à part).

- [ ] **Step 1 : accessibilité** (spec §5.32) : descriptions TalkBack sur chaque contrôle de l'atelier, cibles de 48 dp,
  texte à 200 %, diff lisible ligne à ligne (« ligne 42 ajoutée : … »), graphiques d'usage avec leur résumé en texte ;
  tests `atelier_talkback_labels`, `atelier_font_scale_200`.
- [ ] **Step 2 : capacités** : `screens_hidden_without_capability` (faux hôte sans `hosts.v1` → commandes rapides et
  pastille masquées ; sans `ssh.v1` → « Mettre à jour » masqué ; aucune requête émise).
- [ ] **Step 3 : bout en bout (CI)** : démon du sous-module, faux `ssh` de J11i pour l'hôte géré ; l'émulateur
  parcourt les fichiers, édite et committe, ajoute une note de revue, crée un espace « Automatique », lance une
  commande rapide, ouvre un lien d'invite (brouillon non envoyé).
- [ ] **Step 4 :** `NOTICE.md` (aucune dépendance neuve ; Orca : parcours de l'atelier) ; `docs/verification-manuelle.md`
  (aperçu PDF, vidéo, EPUB sur un vrai téléphone ; mise à jour d'un démon géré avec empreinte ; TalkBack sur le diff).
- [ ] **Step 5 :** `docs/features.md` du dépôt principal (table ci-dessous) ; commit « android : atelier accessible,
  bout en bout ».

**Vérification manuelle (non vérifiée, à faire par le propriétaire)** : aperçu d'une image, d'un PDF, d'une vidéo et d'un
EPUB ; envoi d'une photo dans un dossier ; commit depuis le téléphone ; fusion d'une PR avec la biométrie ; mise à jour
du démon géré du Mac mini depuis le téléphone ; lien d'invite ouvert depuis un message.

## `docs/features.md` : lignes de J11g (dépôt principal)

Une ligne partagée avec J11h reste `[~]` « Android (J11g) ; iOS : J11h » ; **le dernier fusionné des deux** la passe à
`[x]`.

| Ligne | Après J11g | Tâche |
|---|---|---|
| 242 PR entre environnements, vues par appareil | `[~]` → `[x]` au dernier de J11g, J11h (bureau J11f) | 3, 5 |
| 563 commandes rapides vers le mobile | `[~]` → `[x]` idem | 6 |
| 609 liens d'invite | `[~]` « bureau macOS (J11f) ; téléphones (J11g, J11h) ; Linux, Windows J14 » | 8 |
| 633 fichiers | `[~]` → `[x]` idem | 1 |
| 634 git | `[~]` → `[x]` idem | 2 |
| 635 revue, diff, vérifications | `[~]` → `[x]` idem | 3 |
| 636 nouvel espace depuis le téléphone | `[~]` → `[x]` idem | 4 |
| 637 Tâches | `[~]` → `[x]` idem | 5 |
| 638 lancer un agent, confier | `[~]` → `[x]` idem (lancer J11d, J11e) | 6 |
| 639 historique et reprise | `[~]` → `[x]` idem | 6 |
| 640 lanceur de commandes rapides | `[~]` → `[x]` idem (démon J11f) | 6 |
| 641 comptes, usage, crédits Codex | `[~]` → `[x]` idem | 7 |
| 643 serveurs MCP | `[~]` → `[x]` idem | 8 |
| 650 mises à jour d'un hôte | `[~]` « démons gérés (J11g, J11h) ; CLI d'agents et app de bureau J14 » | 8 |
| 669 revue native | `[~]` → `[x]` idem | 3 |
| 670 gestion des PR | `[~]` → `[x]` idem | 3 |
| 671 tickets | `[~]` → `[x]` idem | 5 |
| 672 chronologie de flux | note « J13 (automatisations) ; vérifications de PR : l. 635 » | — |
| 674 graphiques d'usage, alertes | `[~]` → `[x]` idem | 7 |
| 677 pastille de pression | `[~]` → `[x]` au dernier de J11g, J11h (démon J11f) | 8 |
| 684 trier depuis le téléphone | `[~]` → `[x]` idem | 5 |
| 685 liens d'invite et liens profonds | `[~]` → `[x]` idem | 8 |
| 686 aperçus EPUB, audio, vidéo, CSV, Markdown | `[~]` → `[x]` idem (visionneuses du système) | 1 |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Atelier iOS, même table d'écrans et de textes | J11h |
| Délégation vers une machine, activité des autres machines (écrans déjà prêts à lire `Worker.host_id`) | J11j |
| Mise à jour des CLI d'agents et de l'app de bureau depuis le téléphone, Play Store | J14 |
| Chronologie des flux d'automatisation (l. 672) | J13 |

## Self-review

- **Couverture** : §5.25 « Atelier » → 1 (Fichiers), 2 (Git), 3 (Revue et PR), 4 (Nouvel espace), 5 (Tâches), 6
  (Historique, Commandes rapides), 7 (Comptes et usage), 8 (MCP, Machine, Liens), 9 (masquage par capacité, goldens,
  accessibilité) ; §7 : neuf tâches, une pour une.
- **Étiquettes** : départ `link-v1.2` (tâche 1, Step 0) ; aucune posée.
- **Types** : `Preview` (1), `Views` (3, 5), `HumanGesture.run` (3, 6, 8), `Outbox` (4, 7) ; table d'écrans reprise par
  J11h.
- **Review Focus** : chaque ligne a son test (8, 8, 1, 5, 9).
- **Proportion** : aucune dépendance neuve ; les visionneuses du système font les aperçus ; le graphique est dessiné
  sans bibliothèque.
