# J11h — iOS : atelier : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j11*.md` et la spec
> `2026-12-28-j11-relay-distant-mobile-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** dixième plan de J11 (spec §7), **en parallèle de J11g** (Android), mêmes tâches, **après la fusion de
J11f et de J11i**. Il vit dans le dépôt **`nyris-ios`** (créé par J11e T1) et part de l'étiquette **`link-v1.2`** du
dépôt principal (posée par le second fusionné de J11f et J11i : contrats `hosts.v1` et `ssh.v1`, leurs goldens, ceux
des écrans d'avant J11 et les vecteurs `prompt_links.json` enregistrés par J11f T12). Il ajoute à l'app « Piloter » de
J11e l'atelier, avec les écrans et les textes de **J11g** (section « Écrans et textes de l'atelier », reprise telle
quelle). Ensuite : J11j ∥ J11k.

**Goal :** à la fin de J11h, depuis un iPhone, on parcourt et modifie les fichiers d'un espace (aperçu par Quick Look),
on indexe et committe, on relit un diff ligne à ligne avec des notes, on gère une PR, on crée un espace sur une machine
choisie ou ajoute un projet, on trie les Tâches, on reprend une session ou confie un espace, on lance une commande
rapide, on change de compte d'agent, on gère les serveurs MCP, on met à jour un démon géré avec Face ID et on ouvre un
lien d'invite en brouillon jamais envoyé.

**Architecture :**
- **Dépôt `nyris-ios`** seulement ; aucun changement du dépôt principal.
- `Nyris/UI/Atelier/{Files,Git,Review,Create,Tasks,History,Quick,Accounts,MCP,Machine,Links}/` (SwiftUI) ;
  `Nyris/Model/Atelier/` (modèles Observation) ; `Nyris/Store/Views.swift` (vues enregistrées par appareil) ;
  `Nyris/Share/Preview.swift` (Quick Look).
- Toutes les requêtes par `LinkClient.request` (J11e) en octets swift-protobuf ; gestes humains par
  `HumanGesture.run` (J11e) ; envois hors ligne par `Outbox` (J11e), seulement à `client_op_id` ; saisie de terminal
  jamais en file.
- Écran masqué quand l'hôte n'annonce pas sa capacité ; tests de contrat qui rejouent les goldens de
  `core/crates/nyris-link/goldens/` dans `NyrisLink/Tests/NyrisLinkTests/ContractTests.swift`.

**Tech Stack :** celle de J11e (Swift, SwiftUI, Observation, iOS 17, swift-protobuf, XcodeGen, LocalAuthentication) ;
`QuickLook` (`QLPreviewController`), `UniformTypeIdentifiers`, `fileImporter` / `fileExporter` de SwiftUI, Swift Charts
(graphique d'usage). **Aucune dépendance neuve.**

**Spec :** `docs/superpowers/specs/2026-12-24-j11-relay-distant-mobile-design.md` : §5.9 ; §5.10 ; §5.17 ; §5.18 ;
§5.20 ; §5.25 « Atelier » (Quick Look) ; §5.30 ; §5.32 ; §6 « Apps mobiles » ; §7 « J11h » ; §8 l. 242, 563, 609,
633–641, 643, 650, 669–672, 674, 677, 684–686. Plans amont : **`2026-12-24-j11g-android-atelier.md`** (table
« Écrans et textes de l'atelier », règles, Review Focus : contrat partagé), `2026-12-24-j11e-ios-piloter.md` (dépôt,
`LinkClient`, `HumanGesture`, `Outbox`, `Drafts`, `Links`), `2026-12-24-j11f-plusieurs-machines.md`,
`2026-12-24-j11i-hotes-ssh.md`, et les plans de J5, J6, J7f, J8d, J9, J10 nommés par J11g (mêmes requêtes).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local
`/Users/e-pluchart/projects/perso/.refs/orca` : `mobile/app/h/[hostId]/*`, `mobile/src/host-update-notice`,
`mobile/src/worktree` (parcours et textes, aucun code repris). T3Code d'après `docs/features.md` seulement.

**Écart avec la spec §7 :** aucun dans l'ordre (neuf tâches). l. 672 : même décision que J11g (J13 ; vérifications de
PR à l'écran PR). Précision iOS : les aperçus passent par Quick Look, qui lit images, PDF, audio, vidéo, documents
Office, CSV et texte ; EPUB n'y est pas lu → « Ouvrir avec… » (feuille de partage du système vers Livres) au lieu de
l'aperçu.

## Numéros

**Aucun numéro** (table de J11a1, ligne J11h).

## Étiquettes et dépôts

| Quoi | Valeur |
|---|---|
| Dépôt | `nyris-ios` (J11e T1) |
| Étiquette de départ | `link-v1.2` |
| Sous-module | `core/` passé de `link-v1.1` à `link-v1.2` par la tâche 1 ; `scripts/gen-proto.sh` et `scripts/build-core.sh` relancés |
| Étiquette posée | aucune |

## Écrans et textes

**Ceux de J11g**, section « Écrans et textes de l'atelier », sans écart. Équivalents iOS : « Ouvrir avec… » = feuille de
partage ; « Télécharger sur le téléphone » = `fileExporter` (Fichiers) ; « Envoyer un fichier ici » = `fileImporter` ;
« Confirmer avec la biométrie » = « Confirmer avec Face ID » ou « Touch ID » selon l'appareil.

## Règles du coordinateur

Celles de J11g, numéros et propriétaires compris (0 : geste humain composé par le démon, tâches 3, 8 ; 1 : lien
d'invite jamais envoyé, tâche 8 ; 2 : rien hors du bac à sable sans geste, tâche 1 ; 3 : écran masqué sans sa capacité,
tâche 9). Pour iOS, la règle 2 se lit : un aperçu lit un fichier de `FileManager.temporaryDirectory/atelier/`
(protection `completeUntilFirstUserAuthentication`), vidé au verrou ; un téléchargement passe par `fileExporter`.

## Carte du parallélisme

Un agent pour ce dépôt. Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9**. Construction et simulateur en CI ; sur le Mac,
`swift test` du paquet `NyrisLink` et une construction pour le test manuel, jamais en boucle.

## Global Constraints

- Celles de J11e valent sans changement : commande des Steps 2 et 4 quand la tâche n'en écrit pas : en CI, `nice -n 10
  xcodebuild test -jobs 3 -scheme Nyris -destination 'platform=iOS Simulator,name=<iPhone de la CI>'
  -only-testing:NyrisTests/<classe de la tâche>` (FAIL puis PASS) ; en local, `cd NyrisLink && nice -n 10 swift
  test` pour les tests de contrat ; un seul simulateur à la fois ; licences Apache-2.0, MIT, BSD, OFL ; iOS 17 et
  plus ; actions GitHub épinglées par SHA.
- Bornes de J11g : aperçu ≤ 50 Mio, envoi ≤ 50 Mio, édition ≤ 2 Mio.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, messages en français.

## Review Focus

Les cinq lignes de J11g, avec leurs tests iOS :
1. **Mise à jour de démon sans preuve** → tâche 8 (`testManagedUpdateUsesHumanGesture`).
2. **Lien d'invite qui envoie** → tâche 8 (`testPromptLinkNeverSends`, vecteurs `prompt_links.json`).
3. **Fichier qui fuit du bac à sable** : aperçu depuis le dossier temporaire protégé, vidé au verrou ; aucun fichier
   écrit dans `Documents` sans `fileExporter`. → tâche 1 (`testPreviewFromProtectedTemp`, `testAtelierCacheClearedOnLock`).
4. **Tri qui fait confiance au ticket** → tâche 5 (`testTriageMarksUntrusted`).
5. **Écran qui appelle une capacité absente** → tâche 9 (`testScreensHiddenWithoutCapability`).

---

### Task 1 : fichiers (arbre, recherche, Quick Look, édition, envoi, téléchargement)

**Files :** Modify `.gitmodules`/`core` (→ `link-v1.2`), `NyrisLink/Sources/Proto/*` (régénérés) ; Create
`Nyris/UI/Atelier/Files/{FilesView.swift,FileEditorView.swift,FileSearchView.swift}`,
`Nyris/Model/Atelier/FilesModel.swift`, `Nyris/Share/Preview.swift` ; Modify `Nyris/UI/Host/HostHomeView.swift` ;
Test : `NyrisTests/{FilesModelTests.swift,PreviewTests.swift}`, `ContractTests.swift` (`files_against_test_host`).

**Interfaces :**
- Consumes : `DirList`, `FileRead`, `FileWrite` (garde de conflit), `FileOp`, `FileSearch`, `TextSearch` (J9) ; verrou
  de J11e.
- Produces : `FilesModel` (mêmes règles que `FilesViewModel` de J11g) ; `Preview` : `QLPreviewController` sur un
  fichier du dossier temporaire protégé, `clear()` au verrou ; EPUB → feuille de partage ; envoi par `fileImporter`,
  téléchargement par `fileExporter`.
- [ ] **Step 0 :** `git -C core fetch --tags && git -C core checkout link-v1.2`, `nice -n 10 scripts/gen-proto.sh`,
  `nice -n 10 scripts/build-core.sh`, `cd NyrisLink && nice -n 10 swift test` → tests de J11e verts.
- [ ] **Step 1 : tests rouges** : `testTreeLazyDirsFirst` ; `testEditConflictGuard` ; `testDeleteNeedsConfirmation` ;
  `testPreviewFromProtectedTemp` ; `testAtelierCacheClearedOnLock` ; `testPreviewSizeCap` ; `testEpubOpensShareSheet` ;
  contrat `files_against_test_host`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : fichiers, Quick Look, édition, envoi et téléchargement ».

### Task 2 : git (changements, indexer, committer, commits)

**Files :** Create `Nyris/UI/Atelier/Git/{GitView.swift,CommitSheet.swift,CommitsView.swift}`,
`Nyris/Model/Atelier/GitModel.swift` ; Test : `NyrisTests/GitModelTests.swift`, contrat `git_against_test_host`.

**Interfaces :** comme J11g T2 (`GitStatusGet`, `GitStage`, `GitCommit`, `GitGraphRows`, `GitCommitGet`, `GitChanged`).
- [ ] **Step 1 : tests rouges** : `testStageUnstageRoundtrip` ; `testCommitDisabledWithoutMessage` ;
  `testBranchCommitsListed` ; contrat.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : git, indexer, committer, commits ».

### Task 3 : revue et PR (diff, notes, commentaires, vérifications, fusion)

**Files :** Create `Nyris/UI/Atelier/Review/{DiffView.swift,NoteSheet.swift,PrView.swift,ChecksView.swift}`,
`Nyris/Model/Atelier/{ReviewModel.swift,PrModel.swift}`, `Nyris/Store/Views.swift` ; Test :
`NyrisTests/{ReviewModelTests.swift,PrModelTests.swift}`, contrat `review_against_test_host`.

**Interfaces :** comme J11g T3 (`GitDiffFile`, `ReviewNoteSet`, `ReviewNotes`, `ReviewGet`, `ReviewAction`, `ChecksGet`,
`CheckLogGet`, `HumanGesture.run`) ; diff en `LazyVStack` de lignes, sélection par glissement sur la gouttière ; vues de
PR dans `Views` (local au téléphone).
- [ ] **Step 1 : tests rouges** : `testLineSelectionToNote` ; `testContextFolding` ; `testMergeThroughHumanGesture` ;
  `testChecksStatesAndLog` ; `testPrViewsLocalOnly` ; `testPrsGroupedAcrossHosts` ; contrat.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : revue native, notes, PR, vérifications, fusion ».

### Task 4 : nouvel espace et ajout de projet, choix de machine

**Files :** Create `Nyris/UI/Atelier/Create/{CreateWorkspaceSheet.swift,AddProjectSheet.swift}`,
`Nyris/Model/Atelier/CreateModel.swift` ; Test : `NyrisTests/CreateModelTests.swift`, contrat
`create_against_test_host`.

**Interfaces :** comme J11g T4 (modes, « Exécuter sur », « Automatique » par la table de cas de J11f, `ProjectAdd`,
`ProjectClone`, `ProjectCreate`, `ProjectSetupCreate`, `client_op_id`, `OperationProgress`).
- [ ] **Step 1 : tests rouges** : `testRunOnListsHostsWithCheckout` ; `testAutoPicksLowestPressure` ;
  `testCreateHasClientOpId` ; `testAddProjectThreeWays` ; contrat.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : nouvel espace, ajout de projet, choix de machine ».

### Task 5 : Tâches (détail, édition, vues par appareil, cloner vers, trier avec un agent)

**Files :** Create `Nyris/UI/Atelier/Tasks/{TasksView.swift,TaskDetailView.swift,TriageSheet.swift}`,
`Nyris/Model/Atelier/TasksModel.swift` ; Modify `Nyris/Store/Views.swift` ; Test : `NyrisTests/TasksModelTests.swift`,
contrat `tasks_against_test_host`.

**Interfaces :** comme J11g T5 (`TaskItemsList`, `TaskItemGet`, `TaskItemUpdate`, `ItemComment`, « Cloner vers »,
tri ; bandeau « Contenu non fiable »).
- [ ] **Step 1 : tests rouges** : `testFiltersAndSources` ; `testEditStateAssigneeLabels` ; `testTaskViewsLocalOnly` ;
  `testTriageMarksUntrusted` ; `testCloneToProjectV2` ; contrat.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : Tâches, vues du téléphone, tri par un agent ».

### Task 6 : historique des sessions, reprendre, confier l'espace ; commandes rapides

**Files :** Create `Nyris/UI/Atelier/History/{HistoryView.swift,HandoffSheet.swift}`,
`Nyris/UI/Atelier/Quick/{QuickCommandsView.swift,QuickCommandEditor.swift}`,
`Nyris/Model/Atelier/{HistoryModel.swift,QuickCommandsModel.swift}` ; Modify `Nyris/UI/Terminal/TerminalView.swift`
(J11e : menu « Commandes rapides ») ; Test : `NyrisTests/{HistoryModelTests.swift,QuickCommandsModelTests.swift}`,
contrats `history_against_test_host`, `quick_against_test_host`.

**Interfaces :** comme J11g T6 (`AgentSessionList`, `AgentSessionOpen`, reprise de J6b, `ChatHandoff`, lancement avec
objectif ; `QuickCommandList`, `QuickCommandSet`, `QuickCommandDelete`, `QuickCommandsChanged`).
- [ ] **Step 1 : tests rouges** : `testResumeSession` ; `testHandoffWithGoal` ; `testQuickListFromTerminalHost` ;
  `testQuickAgentPromptFillsComposer` ; `testQuickTerminalNeverQueued` ; `testQuickChangedRefreshes` ; contrats.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : historique, reprise, confier l'espace, commandes rapides ».

### Task 7 : comptes, usage, crédits de Codex, avertissements du composer

**Files :** Create `Nyris/UI/Atelier/Accounts/{AccountsView.swift,UsageChart.swift}`,
`Nyris/Model/Atelier/AccountsModel.swift` ; Modify `Nyris/UI/Chat/Composer.swift` (J11e) ; Test :
`NyrisTests/AccountsModelTests.swift`, contrat `accounts_against_test_host`.

**Interfaces :** comme J11g T7 (`AccountList`, `AccountAction`, `UsageGet`, `UsageChanged` ; crédit Codex idempotent par
`client_op_id` ; avertissement au-delà de 90 %) ; graphique par Swift Charts.
- [ ] **Step 1 : tests rouges** : `testSwitchAccount` ; `testCodexCreditIdempotent` ; `testResetCountdownText` ;
  `testComposerWarnsAbove90` ; contrat.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : comptes, usage, crédits Codex, alerte du composer ».

### Task 8 : MCP, machine (pression, mise à jour d'un démon géré), liens d'invite

**Files :** Create `Nyris/UI/Atelier/MCP/McpView.swift`, `Nyris/UI/Atelier/Machine/{MachineView.swift,
SshPromptSheet.swift}`, `Nyris/UI/Atelier/Links/PromptLinks.swift`, `Nyris/Model/Atelier/{McpModel.swift,
MachineModel.swift}` ; Modify `Nyris/App.swift` (`onOpenURL` : `nyris://prompt`, liens profonds), `project.yml`
(schéma `nyris` déjà déclaré par J11e, vérifié) ; Test : `NyrisTests/{McpModelTests.swift,MachineModelTests.swift,
PromptLinksTests.swift}`, contrats `mcp_against_test_host`, `machine_against_test_host`.

**Interfaces :** comme J11g T8 (`McpList`, `McpCheck`, `McpApply` ; `HostPressureSubscribe` ; `ManagedServerGet`,
`ManagedServerAction { UPDATE }` par `HumanGesture.run` vers le démon qui gère l'hôte ; `SshPrompt`,
`SshPromptAnswer` ; vecteurs `prompt_links.json` ; brouillon dans `Drafts`, jamais envoyé).
- [ ] **Step 1 : tests rouges** : `testMcpCheckAndEnable` ; `testPressureSubscribedWhileVisible` ;
  `testManagedUpdateUsesHumanGesture` ; `testSshPromptAnswerNotStored` ; `testPromptLinkNeverSends` ;
  `testPromptLinkVectors` ; `testDeepLinksRoute` ; contrats (goldens `ssh.v1`, `hosts.v1`).
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : MCP, machine et mise à jour par Face ID, liens d'invite ».

### Task 9 : accessibilité, bout en bout

**Files :** Create `NyrisUITests/AtelierEndToEndUITests.swift`, `NyrisTests/CapabilitiesTests.swift` ; Modify les vues de
l'atelier (libellés VoiceOver), `NOTICE.md`, `docs/verification-manuelle.md` ; dépôt principal : `docs/features.md`
(branche et fusion à part).

- [ ] **Step 1 : accessibilité** (spec §5.32) : libellés VoiceOver sur chaque contrôle, cibles de 44 pt, Dynamic Type
  jusqu'à `accessibility3` sans action tronquée, diff lu ligne à ligne, graphique d'usage avec son résumé
  (`accessibilityChartDescriptor`) ; tests `testAtelierVoiceOverLabels`, `testAtelierDynamicType`.
- [ ] **Step 2 : capacités** : `testScreensHiddenWithoutCapability` (faux hôte sans `hosts.v1` → commandes rapides et
  pastille masquées ; sans `ssh.v1` → « Mettre à jour » masqué ; aucune requête émise).
- [ ] **Step 3 : bout en bout (CI, simulateur)** : démon du sous-module sur l'exécuteur macOS, faux `ssh` de J11i ;
  parcours de J11g T9 Step 3.
- [ ] **Step 4 :** `NOTICE.md` (aucune dépendance neuve) ; `docs/verification-manuelle.md` (Quick Look d'un PDF et
  d'une vidéo sur un vrai iPhone, EPUB vers Livres, mise à jour d'un démon géré avec Face ID, VoiceOver sur le diff).
- [ ] **Step 5 :** `docs/features.md` du dépôt principal (table ci-dessous) ; commit « ios : atelier accessible, bout
  en bout ».

**Vérification manuelle (non vérifiée, à faire par le propriétaire)** : celle de J11g, sur un iPhone installé par
AltStore ou SideStore.

## `docs/features.md` : lignes de J11h (dépôt principal)

Mêmes lignes que J11g (242, 563, 609, 633–641, 643, 650, 669–672, 674, 677, 684–686). Règle : une ligne partagée reste
`[~]` « Android : J11g ; iOS (J11h) » tant que J11g n'est pas fusionné ; **le dernier fusionné des deux** la passe à
`[x]` (sauf 609 : Linux et Windows en J14 ; 650 : CLI d'agents et app de bureau en J14 ; 672 : note « J13 »).

| Ligne | Après J11h | Tâche |
|---|---|---|
| 242, 563, 633–641, 643, 669–671, 674, 677, 684, 685 | `[x]` si J11g est fusionné, sinon `[~]` | 1–8 |
| 686 aperçus | `[x]` si J11g est fusionné (EPUB par la feuille de partage sous iOS, dit dans la note) | 1 |
| 609 liens d'invite | `[~]` « bureau macOS (J11f) ; téléphones (J11g, J11h) ; Linux, Windows J14 » | 8 |
| 650 mises à jour d'un hôte | `[~]` « démons gérés (J11g, J11h) ; CLI d'agents et app de bureau J14 » | 8 |
| 672 chronologie de flux | note « J13 » | — |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Délégation vers une machine, activité des autres machines (`Worker.host_id`) | J11j |
| iPad, mise à jour des CLI d'agents et de l'app de bureau, App Store | J14 |
| Chronologie des flux d'automatisation (l. 672) | J13 |

## Self-review

- **Couverture** : §5.25 « Atelier » → mêmes tâches que J11g, une pour une (Quick Look en 1) ; §7 : neuf tâches.
- **Étiquettes** : départ `link-v1.2` (tâche 1, Step 0) ; aucune posée.
- **Types** : `Preview` (1), `Views` (3, 5), `HumanGesture.run` (3, 6, 8), `Outbox` (4, 7) ; textes de J11g sans écart.
- **Review Focus** : les cinq lignes de J11g, chacune avec son test iOS.
- **Proportion** : aucune dépendance neuve (Quick Look, Swift Charts et les sélecteurs du système suffisent).
