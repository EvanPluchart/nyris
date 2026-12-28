# J13j — iOS : automatisations, bots, salles, workflows, triage : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j13*.md` et la spec
> `2026-12-28-j13-bots-automatisations-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** dixième et dernier plan de J13 (spec §7), **en parallèle de J13i** (Android), mêmes tâches. Il vit dans
le dépôt **`nyris-ios`**, part de sa branche principale **après la fusion de J12n**, et de l'étiquette **`link-v1.4`**
du dépôt principal (posée par le second fusionné de J13g et J13h). Il ajoute à l'app iOS les écrans de J13, avec les
écrans et les textes de **J13i** (section « Écrans et textes de J13 », reprise telle quelle).

**Goal :** depuis un iPhone, on voit, crée et modifie une automatisation (sans accord), on l'accorde avec Face ID, on
répond à « Besoin de vous », on suit un bot (accueil, éléments, caractère, mémoire, skills, qui peut demander,
suggestions, import), on écrit dans une salle de bots, on suit l'exécution d'un workflow et valide ses étapes, et on
signale un problème de Nyris dont on relit le brouillon avant de créer l'issue.

**Architecture :**
- **Dépôt `nyris-ios`** seulement ; aucun changement du dépôt principal hors de `docs/features.md` (tâche 7, branche à
  part) ; un manque de contrat s'ajoute par un amendement au plan propriétaire de la capacité.
- `Nyris/UI/{Automations,NeedsYou,Bots,Groups,Workflows,Triage}/` (SwiftUI) ; `Nyris/Model/{Automations,NeedsYou,
  Bots,Groups,Workflows,Triage}/` (modèles Observation).
- Requêtes par `LinkClient.request` (J11e) en octets swift-protobuf ; gestes humains par `HumanGesture.run` (J11e :
  résumé composé par le démon, Face ID ou Touch ID) ; envois hors ligne par `Outbox` (J11e) seulement à `client_op_id`.
- **Amendement (pré-vol J13, C17)** : comme J13i : `Capabilities` gagne `automationTriggers`
  (`automations.triggers.v1`, sans elle pas de « Déclencheurs » ni de `TriggerOptions`) ; « Connecter » Slack exige
  `connectors.slack.v1` ; `testJ13ScreensHiddenWithoutCapability` couvre ces deux cas.
- Écran masqué quand l'hôte n'annonce pas sa capacité ; tests de contrat qui rejouent les goldens de
  `core/crates/nyris-link/goldens/` dans `NyrisLink/Tests/NyrisLinkTests/ContractTests.swift`.

**Tech Stack :** celle de J11e et J12n (Swift, SwiftUI, Observation, iOS 17, swift-protobuf, XcodeGen,
LocalAuthentication). **Aucune dépendance neuve.**

**Spec :** comme J13i : `docs/superpowers/specs/2026-12-24-j13-bots-automatisations-design.md` §5.2, §5.12, §5.13,
§5.14, §5.15, §5.16, §5.25, §5.26, §5.29 en entier, §5.30, §5.35, §5.37 ; §6 « Mobile » ; §7 « J13j » ; §8 l. 642, 644,
645, 672, 673, 684, 765. Plans amont : `2026-12-24-j11e-ios-piloter.md` (`LinkClient`, `HumanGesture`, `Outbox`),
`2026-12-24-j11h-ios-atelier.md`, `2026-12-24-j12n-ios-telephone.md` (dernier état du dépôt),
**`2026-12-24-j13i-android-automatisations-bots.md`** (table des écrans et des textes, règles, Review Focus), J13a à
J13h, J10a.

**Sources (MIT) :** celles de J13i (Orca : `mobile/app/h/[hostId]/automations.tsx`, `mobile/src/bots/*`,
`mobile/app/h/[hostId]/group/[groupId].tsx` ; T3Code d'après `docs/features.md` seulement). Aucun code GPL lu.

**Écart avec la spec §7 :** aucun dans l'ordre (sept tâches). Les précisions de J13i valent ici (aperçu par
`SchedulePreview`, caractère et skills par les fichiers de J9, connecteurs par chemin de fichier sur la machine, note
de la l. 684 réécrite).

## Numéros

**Aucun numéro** (table de J13a, colonne J13i, J13j).

## Étiquettes et dépôts

| Quoi | Valeur |
|---|---|
| Dépôt | `nyris-ios` |
| Étiquette de départ | `link-v1.4` (dépôt principal, posée par le second fusionné de J13g et J13h) |
| Sous-module | `core/` passé de `link-v1.3` à `link-v1.4` par la tâche 1 ; swift-protobuf régénéré ; jamais modifié depuis l'app |
| Étiquette posée | aucune |

## Écrans et textes

Ceux de J13i, tels quels. Direction « Atelier » : graphite `#0e0f11`, un seul accent ambre `#e0a458` ; états en icône
**et** en mot ; avatars ronds.

## Règles du coordinateur

Celles de J13i (0 : geste humain composé par le démon, tâches 3, 4, 6 ; 1 : rien n'est accordé par la création,
tâche 2 ; 2 : écran masqué sans sa capacité, tâche 7).

## Carte du parallélisme

Un agent pour ce dépôt. Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7**. Construction et simulateur en CI ; sur le Mac,
`swift test` du paquet `NyrisLink` et une construction pour le test manuel, jamais en boucle.

## Global Constraints

- Celles de J11e et J11h valent sans changement : commande des Steps 2 et 4 : en CI, `nice -n 10 xcodebuild test -jobs
  3 -scheme Nyris -destination 'platform=iOS Simulator,name=<iPhone de la CI>' -only-testing:NyrisTests/<classe de la
  tâche>` (FAIL puis PASS) ; en local, `cd NyrisLink && nice -n 10 swift test --filter <classe>` pour les tests de
  contrat ; un seul simulateur à la fois ; licences Apache-2.0, MIT, BSD, OFL ; iOS 17 et plus ; actions GitHub
  épinglées par SHA.
- Contrats et contenu non fiable : règles de J13i.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, messages en français.

## Review Focus

Les cinq lignes de J13i, avec leurs tests iOS :
1. **Un accord sans preuve** → tâche 3 (`testGrantUsesHumanGesture`, `testAccessAddUsesHumanGesture`), tâche 6
   (`testApprovalUsesHumanGesture`, `testTriageFileUsesHumanGesture`).
2. **Une création qui accorde** → tâche 2 (`testEditorSaveNeverGrants`).
3. **Un jeton qui transite par le téléphone** → tâche 4 (`testConnectTakesPathNotToken`).
4. **Un contenu de tiers pris pour de l'interface** → tâche 5 (`testRoomPostsUntrusted`), tâche 6
   (`testTriageDraftUntrusted`).
5. **Un écran qui appelle une capacité absente** → tâche 7 (`testJ13ScreensHiddenWithoutCapability`).

---

### Task 1 : contrats (goldens de J13), capacités par hôte

**Files :** Modify `.gitmodules`/`core` (→ `link-v1.4`), génération swift-protobuf de `NyrisLink`,
`Nyris/Model/Capabilities.swift`, `Nyris/UI/Host/HostHomeView.swift` ; Create
`NyrisLink/Tests/NyrisLinkTests/J13ContractTests.swift` ; Test : `J13ContractTests.swift`,
`NyrisTests/CapabilitiesTests.swift`.

**Interfaces :**
- Consumes : goldens de J13 et `card_texts.json` ; `HelloAck.capabilities`.
- Produces : `Capabilities` gagne `automations`, `bots`, `botRoutines`, `connectors`, `workflows`, `triage` ; entrées de
  l'accueil d'un hôte selon elles ; `J13ContractTests` rejoue chaque golden de J13 contre `test-host`.
- [ ] **Step 0 :** `git -C core fetch --tags && git -C core tag -l 'link-v1.4'` : **absente → arrêt et signalement** au
  coordinateur ; sinon `git -C core checkout link-v1.4`, régénérer, `cd NyrisLink && nice -n 10 swift test` → tests de
  J11e à J12n verts.
- [ ] **Step 1 : tests rouges** : `testCapabilitiesJ13Parsed` ; contrats `automations_against_test_host`,
  `needs_you_against_test_host`, `bots_against_test_host`, `groups_against_test_host`,
  `connectors_against_test_host`, `workflows_against_test_host`, `triage_against_test_host` ;
  `testCardTextsMatchGolden`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : contrats de J13 (link-v1.4), capacités ».

### Task 2 : « Automatisations » et l'éditeur de tâches planifiées

**Files :** Create `Nyris/UI/Automations/{AutomationsView.swift,AutomationDetailView.swift,RunsView.swift,
EditorView.swift,ScheduleField.swift}`, `Nyris/Model/Automations/{AutomationsModel.swift,EditorModel.swift}` ; Test :
`NyrisTests/{AutomationsModelTests.swift,EditorModelTests.swift}`, `NyrisUITests/AutomationsUITests.swift` (CI).

**Interfaces :** celles de J13i T2 (mêmes requêtes, mêmes comportements).
- [ ] **Step 1 : tests rouges** : `testListRowText` ; `testRunNowFullAccessNeedsGesture` ;
  `testEditorPreviewFromDaemon` ; `testEditorPreviewHiddenWithoutWorkflowsCap` ; `testEditorSaveNeverGrants` ;
  `testEditorErrorsInFrench` ; UI `testAutomationsFilters`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : automatisations, éditeur de tâches planifiées ».

### Task 3 : accord par preuve humaine, « Besoin de vous »

**Files :** Create `Nyris/UI/NeedsYou/{NeedsYouView.swift,CardView.swift,GrantSheet.swift}`,
`Nyris/Model/NeedsYou/NeedsYouModel.swift` ; Modify `Nyris/UI/Host/HostHomeView.swift` (pastille ambre) ; Test :
`NyrisTests/{NeedsYouModelTests.swift,GrantSheetTests.swift}`, `NyrisUITests/NeedsYouUITests.swift` (CI).

**Interfaces :** celles de J13i T3.
- [ ] **Step 1 : tests rouges** : `testGrantUsesHumanGesture` ; `testAccessAddUsesHumanGesture` ;
  `testPermissionDefaultNo` ; `testHeldMessageMaskedMono` ; `testMemoryUndoCard` ; UI `testNeedsYouCardTypes`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : Besoin de vous, accord par preuve ».

### Task 4 : bots — accueil, éléments, caractère, mémoire, skills, qui peut demander, import

**Files :** Create `Nyris/UI/Bots/{BotsView.swift,BotHomeView.swift,ItemsView.swift,ItemDetailView.swift,
CharacterView.swift,MemoryView.swift,SkillsView.swift,AccessView.swift,ConnectorsView.swift,ImportView.swift,
AvatarView.swift}`, `Nyris/Model/Bots/{BotsModel.swift,BotHomeModel.swift,MemoryModel.swift,ConnectorsModel.swift,
ImportModel.swift}` ; Test : `NyrisTests/{BotsModelTests.swift,MemoryModelTests.swift,ConnectorsModelTests.swift,
ImportModelTests.swift}`, `NyrisUITests/BotHomeUITests.swift` (CI).

**Interfaces :** celles de J13i T4.
- [ ] **Step 1 : tests rouges** : `testHomeSectionsOrder` ; `testSuggestionTakeMakesItem` ;
  `testCharacterEditWritesSoul` ; `testMemoryConflictReload` ; `testConnectTakesPathNotToken` ;
  `testConnectUsesHumanGesture` ; `testImportApplySendsDigest` ; UI `testBotHome`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : bots (accueil, éléments, caractère, mémoire, skills, accès, import) ».

### Task 5 : salles

**Files :** Create `Nyris/UI/Groups/{GroupsView.swift,RoomView.swift,MentionField.swift}`,
`Nyris/Model/Groups/RoomModel.swift` ; Test : `NyrisTests/RoomModelTests.swift`, `NyrisUITests/RoomUITests.swift` (CI).

**Interfaces :** celles de J13i T5.
- [ ] **Step 1 : tests rouges** : `testRoomRepliesUnderPost` ; `testMentionCompletionMembersOnly` ;
  `testRoomWaitingBanner` ; `testRoomPostsUntrusted` ; UI `testRoom`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : salles de bots ».

### Task 6 : workflows (chronologie, validations) et triage

**Files :** Create `Nyris/UI/Workflows/{WorkflowsView.swift,RunTimelineView.swift}`, `Nyris/UI/Triage/
{TriageView.swift,DraftView.swift}`, `Nyris/Model/Workflows/WorkflowsModel.swift`, `Nyris/Model/Triage/
TriageModel.swift` ; Test : `NyrisTests/{WorkflowsModelTests.swift,TriageModelTests.swift}`,
`NyrisUITests/RunTimelineUITests.swift` (CI).

**Interfaces :** celles de J13i T6 ; « Copier » par `UIPasteboard`.
- [ ] **Step 1 : tests rouges** : `testTimelineStepKinds` ; `testApprovalUsesHumanGesture` ;
  `testApprovalDefaultRefuse` ; `testTriageStartSendsDescription` ; `testTriageFileUsesHumanGesture` ;
  `testTriageDraftUntrusted` ; UI `testRunTimeline`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : chronologie des workflows, validations, triage ».

### Task 7 : accessibilité, bout en bout, `features.md`

**Files :** Create `NyrisUITests/{J13EndToEndUITests.swift,J13CapabilitiesUITests.swift}` ; Modify les vues de J13
(libellés VoiceOver), `NOTICE.md`, `docs/verification-manuelle.md` ; dépôt principal : `docs/features.md` (branche et
fusion à part).

- [ ] **Step 1 : accessibilité** (spec §5.37) : listes lues (ligne de la table de J13i), chaque carte dit son type, le
  bot et l'action, avatars avec nom, clavier matériel (flèches, Entrée, Échap ferme une feuille), Dynamic Type jusqu'à
  AX5 ; tests `testJ13VoiceOverLabels`, `testJ13HardwareKeyboard`, `testJ13DynamicType`.
- [ ] **Step 2 : capacités** : `testJ13ScreensHiddenWithoutCapability` (mêmes cas que J13i).
- [ ] **Step 3 : bout en bout (CI)** : démon du sous-module ; le simulateur fait le parcours de J13i T7 Step 3.
- [ ] **Step 4 :** `NOTICE.md` (aucune dépendance neuve) ; `docs/verification-manuelle.md` (accord avec Face ID sur un
  vrai iPhone ; VoiceOver sur « Besoin de vous » ; clavier matériel dans l'éditeur).
- [ ] **Step 5 :** `docs/features.md` du dépôt principal (table ci-dessous) ; commit « ios : J13 accessible, bout en
  bout ».

**Vérification manuelle (non vérifiée, à faire par le propriétaire)** : le parcours de J13i, sur iPhone, avec Face ID
et VoiceOver.

## `docs/features.md` : lignes de J13j (dépôt principal)

Mêmes lignes que J13i (642, 644, 645, 672, 673, 684, 765). Règle : une ligne partagée reste `[~]` « Android : J13i ;
iOS (J13j) » tant que l'autre n'est pas fusionné ; **le dernier fusionné des deux** la passe à `[x]` (sauf 644 : reste
`[~]` avec la note « connexion des outils et partage d'un bot → J14 »), et réécrit la note de la l. 684 si J13i ne l'a
pas déjà fait.

| Ligne | Après J13j | Tâche |
|---|---|---|
| 642, 645, 672, 673 | `[x]` si J13i est fusionné, sinon `[~]` | 2, 5, 6 |
| 644 | `[~]` note de J13i | 3, 4 |
| 684, 765 | `[x]` si J13i est fusionné, sinon `[~]` ; note de la l. 684 de J13i | 6 |

## Reports

| Sujet | Plan |
|---|---|
| Connexion des outils d'un bot, partage d'un bot, connexion d'iMessage depuis le téléphone | J14 |

## Self-review

- **Couverture** : la même que J13i, tâche pour tâche (§5.29, §5.37, §6 « Mobile », §7 « J13j »).
- **Scan des étapes** : Step 0 de la tâche 1 vérifie l'étiquette et s'arrête sans elle ; chaque tâche a ses tests,
  sa commande, son commit.
- **Types** : modèles nommés une fois par tâche ; `Capabilities` (1) repris par 2–7.
- **Review Focus** : les cinq lignes de J13i, chacune avec son test iOS dans la tâche nommée.
- **Proportion** : sept tâches, aucune dépendance neuve, aucun numéro.
