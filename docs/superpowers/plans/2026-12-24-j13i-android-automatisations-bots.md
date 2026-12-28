# J13i — Android : automatisations, bots, salles, workflows, triage : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j13*.md` et la spec
> `2026-12-28-j13-bots-automatisations-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** neuvième plan de J13 (spec §7), **en parallèle de J13j** (iOS), mêmes tâches. Il vit dans le dépôt
**`nyris-android`**, part de sa branche principale **après la fusion de J12m**, et de l'étiquette **`link-v1.4`** du
dépôt principal (posée par le second fusionné de J13g et J13h : `proto/` de J13 et ses goldens, `card_texts.json` des
cartes de J13). Il ajoute à l'app les écrans de J13 : « Automatisations » et l'éditeur de tâches planifiées, « Besoin
de vous » et l'accord par preuve humaine, les bots, les salles, la chronologie d'un workflow avec ses validations, le
triage. Dernier plan de J13 avec J13j.

**Goal :** depuis un téléphone Android, on voit, crée et modifie une automatisation (sans accord), on l'accorde par la
biométrie, on répond à « Besoin de vous », on suit un bot (accueil, éléments, caractère, mémoire, skills, qui peut
demander, suggestions, import), on écrit dans une salle de bots, on suit l'exécution d'un workflow et valide ses étapes,
et on signale un problème de Nyris dont on relit le brouillon avant de créer l'issue.

**Architecture :**
- **Dépôt `nyris-android`** seulement ; aucun changement du dépôt principal hors de `docs/features.md` (tâche 7, branche
  à part) ; un manque de contrat s'ajoute par un amendement au plan propriétaire de la capacité (J13a à J13h), avant
  l'étiquette suivante (règle de J11a1).
- `app/src/main/kotlin/dev/nyris/android/ui/{automations,needsyou,bots,groups,workflows,triage}/` (écrans Compose) ;
  `model/{automations,needsyou,bots,groups,workflows,triage}/` (vues-modèles).
- Requêtes par `LinkClient.request` (J11d T1) en octets Wire ; accorder, ajouter à « qui peut demander », connecter,
  valider une étape humaine, créer l'issue de triage, « Exécuter maintenant » une version en accès complet : par
  `HumanGesture.run` (J11d T9 : résumé composé par le démon, biométrie) ; envois hors ligne par `Outbox` (J11d T10)
  seulement pour les requêtes à `client_op_id`.
- Un écran dont la capacité manque (`automations.v1`, `bots.v1`, `bots.routines.v1`, `connectors.v1`, `workflows.v1`,
  `triage.v1`) reste **masqué** ; ses tests rejouent les goldens de `core/crates/nyris-link/goldens/`.
- **Amendement (pré-vol J13, C17)** : `Capabilities` gagne aussi `automationTriggers` (`automations.triggers.v1`,
  J13c) : sans elle, l'éditeur (tâche 2) masque « Déclencheurs » et n'envoie pas `TriggerOptions` ; « Connecter »
  Slack (tâche 4) exige `connectors.slack.v1` (J13g). `j13_screens_hidden_without_capability` couvre ces deux cas.

**Tech Stack :** celle de J11d et J12m (Kotlin, Jetpack Compose, Wire, `androidx.biometric`). **Aucune dépendance
neuve.**

**Spec :** `docs/superpowers/specs/2026-12-24-j13-bots-automatisations-design.md` : §5.2 (accord, version accordée) ;
§5.12 (cartes) ; §5.13 (qui peut demander, carte d'accès) ; §5.14 (suggestions, mémoire) ; §5.15 (salles) ; §5.16
(import : plan) ; §5.25 (vue d'un workflow) ; §5.26 (triage) ; §5.29 en entier ; §5.30 (gestes humains et preuve) ;
§5.35, §5.37 ; §6 « Mobile » ; §7 « J13i » ; §8 l. 642, 644, 645, 672, 673, 684 (J11 §8), 765. Plans amont :
`2026-12-24-j11d-android-piloter.md` (`LinkClient`, `HumanGesture`, `Outbox`, `ContractTest`),
`2026-12-24-j11g-android-atelier.md` (forme des écrans, fichiers de J9), `2026-12-24-j12m-android-telephone.md`
(dernier état du dépôt), J13a (`Automation*`, `NeedsYou*`, `OutboundHoldAnswer`), J13d (`Bot*`, `BotItem*`,
`AvatarGet`), J13e (`BotSuggestions`, `BotMemory*`, `BotGroup*`, `BotImport*`), J13f (`Connector*`, `BotAccess*`,
`ConnectorPairCode`), J13h (`Workflow*`, `Triage*`, `SchedulePreview`), J10a (`OrchTaskList`, `OrchGateResolve`).

**Sources (MIT) :** Orca (`aa011193`) : `mobile/app/h/[hostId]/automations.tsx`, `mobile/src/bots/*`,
`mobile/app/h/[hostId]/group/[groupId].tsx` (parcours et textes, aucun code React repris). T3Code (MIT, d'après le texte
de `docs/features.md` seulement) : chronologie de workflow, éditeur de tâches planifiées, triage.

**Écart avec la spec §7 :** aucun dans l'ordre (sept tâches). Précisions :
- **Aperçu des occurrences** : par `SchedulePreview` (J13h, capacité `workflows.v1`) ; sans elle, l'éditeur montre le
  préréglage choisi sans aperçu (« Aperçu indisponible sur cet hôte »).
- **Caractère et skills** : lus et modifiés par les requêtes de fichiers de J9 (dossier du bot, `Bot.folder`) ; une
  modification fait tomber l'accord du bot (J13d) et apparaît comme une carte « Caractère » à accorder par preuve.
- **Connecteurs** : état, « Vérifier », code `pair`, qui peut demander ; « Connecter » Telegram, GitHub, Linear et Slack
  par preuve humaine avec le **chemin** du fichier de jeton sur la machine (le téléphone n'envoie jamais de jeton) ;
  iMessage seulement depuis le Mac (assistant d'autorisations de J13g).
- **l. 684** : J11g l'a marquée pour « Trier avec un agent » (tickets) ; la ligne de T3Code désigne le triage d'un
  problème de l'app : J13i réécrit sa note (tâche 7).

## Numéros

**Aucun numéro** (table de J13a, colonne J13i, J13j) : l'app lit `proto/` à l'étiquette.

## Étiquettes et dépôts

| Quoi | Valeur |
|---|---|
| Dépôt | `nyris-android` |
| Étiquette de départ | `link-v1.4` (dépôt principal, posée par le second fusionné de J13g et J13h) |
| Sous-module | `core/` passé de `link-v1.3` à `link-v1.4` par la tâche 1 ; Wire régénéré ; jamais modifié depuis l'app |
| Étiquette posée | aucune |

## Écrans et textes de J13 (contrat partagé avec J13j)

Cette table est la source ; J13j la reprend telle quelle. Français ; anglais par les fichiers de langue.

| Écran | Textes et éléments |
|---|---|
| Automatisations | liste (« Résumé du matin · chaque jour ouvré à 9 h · dernière exécution réussie il y a 2 h · accordée »), filtres « Toutes », « En attente d'accord », « En pause », « Bots » ; détail : consigne, cible, planning, déclencheurs, accord (« Accordée », « En attente de votre accord », « Modifiée : accord requis »), « Exécuter maintenant », « Mettre en pause », « Reprendre », « Supprimer… » ; exécutions : état en icône et mot, « Annuler l'exécution », « Ouvrir le chat » |
| Éditeur | « Consigne », « Agent », « Cible » (espace, projet, « nouvel espace par exécution »), « Planning » (« Chaque jour », « Jours ouvrés », « Chaque semaine », « Toutes les heures », « Cron… »), « Fuseau », « Prochaines exécutions », « Aperçu indisponible sur cet hôte », « Déclencheurs », « Accès complet » grisé avec sa raison ; « Enregistrer » → « Enregistrée : en attente de votre accord » |
| Accord | « <résumé du démon> » (consigne, niveau, différence par fichier), « Autoriser cette version » (biométrie), « Annuler » par défaut |
| Besoin de vous | cartes « Accord », « Permission », « Question », « Confiance », « Message retenu », « Accès », « Caractère », « Mémoire rangée » ; chaque carte dit son type, le bot et l'action ; « Non » par défaut pour une permission ; « Envoyer la version masquée », « Jeter » ; « Répondre une fois », « Ajouter à qui peut demander », « Ignorer » ; « Annuler » (mémoire) |
| Bots | liste (avatar rond, pastille ambre « Besoin de vous »), accueil (« Besoin de vous », « En cours », « Prévu », « Fermé », « Suggestions », « Prochain tour d'horizon »), éléments (états en icône et mot, raison d'attente, commentaires), « Caractère » (texte, « Modifier »), « Mémoire » (« Modifier », « Versions », « Restaurer »), « Skills », « Qui peut demander » (texte d'Orca adapté, « Retirer »), « Connecteurs » (état, « Vérifier », code `pair`, « Connecter » : « Chemin du fichier de jeton sur <machine> »), « Importer » (sources de la machine, plan coché, « Importer ») ; « Connexion des outils et partage : bientôt » |
| Salles | liste, salle (posts, réponses sous le post, auteur avec avatar), compositeur avec complétion `@`, bandeau « La salle attend votre message » |
| Workflows | liste (nom, accord, dernière exécution), chronologie d'une exécution (étapes « Commande », « Agent », « Validation », « Attente » en icône et mot, durée, sortie gardée), validation ouverte : question, « Valider » (biométrie), « Refuser » par défaut |
| Triage | « Signaler un problème de Nyris », « Ce que vous avez vu », « Enquête en cours », brouillon modifiable (titre, corps), « Créer l'issue » (biométrie, nomme le dépôt), « Copier » |

Direction « Atelier » : graphite `#0e0f11`, un seul accent ambre `#e0a458` (focus, pastille « Besoin de vous », cartes
d'accord, « Accès complet ») ; états en icône **et** en mot ; avatars ronds, initiales sur teinte tirée du nom.

## Règles du coordinateur

0. **Un geste humain n'est composé que par le démon** : accorder (automatisation, bot, workflow, caractère), ajouter à
   « qui peut demander », connecter, valider une étape humaine, créer l'issue de triage passent par
   `HumanGesture.run`, qui montre le résumé rendu par le démon pour les octets exacts envoyés. Propriétaire : **tâches
   3, 4, 6**.
1. **Rien n'est accordé par la création** : créer ou modifier une automatisation depuis le téléphone rend « en attente
   de votre accord ». Propriétaire : **tâche 2**.
2. **Écran masqué sans sa capacité.** Propriétaire : **tâche 7** (test transverse), chaque tâche pour ses écrans.

## Carte du parallélisme

Un agent pour ce dépôt. Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7**. Construction et émulateur en CI ; sur le Mac, seuls
les tests JVM.

## Global Constraints

- Celles de J11d et J11g valent sans changement : commande des Steps 2 et 4 : `nice -n 10 ./gradlew --max-workers=3
  :app:testDebugUnitTest --tests '<classe de test de la tâche>'` (FAIL puis PASS) ; tests d'interface sur émulateur
  **en CI seulement** ; licences Apache-2.0, MIT, BSD, OFL ; Android 11 et plus ; aucun Google Play Services ; actions
  GitHub épinglées par SHA.
- Contrats : chaque écran a un test de contrat qui rejoue le golden de sa requête contre le faux hôte `test-host`
  (`ContractTest`) ; aucune requête construite à la main hors de Wire.
- Contenu non fiable : sortie d'un tour, post d'un bot, message d'un connecteur, brouillon de triage sont montrés sous
  le bandeau « Contenu non fiable » ; aucun lien `nyris://` d'un tel contenu n'envoie quoi que ce soit (règle de J11g).
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, messages en français.

## Review Focus

1. **Un accord sans preuve** : « Autoriser cette version », « Ajouter à qui peut demander », « Connecter », « Valider »
   d'une validation humaine, « Créer l'issue » sans biométrie ; texte montré qui ne vient pas du démon. → tâche 3
   (`grant_uses_human_gesture`, `access_add_uses_human_gesture`), tâche 6 (`approval_uses_human_gesture`,
   `triage_file_uses_human_gesture`).
2. **Une création qui accorde** : l'éditeur envoie-t-il `AutomationGrant` après `AutomationCreate` ? → tâche 2
   (`editor_save_never_grants`).
3. **Un jeton qui transite par le téléphone** : le champ « Connecter » n'accepte qu'un chemin ou un nom de variable,
   jamais une valeur (`xoxb-…`, forme de jeton Telegram refusées dans le champ). → tâche 4
   (`connect_takes_path_not_token`).
4. **Un contenu de tiers pris pour de l'interface** : post de bot, réponse de connecteur, brouillon de triage avec un
   lien `nyris://` ou un faux bouton en Markdown. → tâche 5 (`room_posts_untrusted`), tâche 6
   (`triage_draft_untrusted`).
5. **Un écran qui appelle une capacité absente** : hôte sans `workflows.v1` → workflows, triage et aperçu masqués ; sans
   `bots.v1` → bots et salles masqués ; aucune requête émise. → tâche 7 (`j13_screens_hidden_without_capability`).

---

### Task 1 : contrats (goldens de J13), capacités par hôte

**Files :** Modify `.gitmodules`/`core` (→ `link-v1.4`), `link/build.gradle.kts` (Wire régénéré),
`app/src/main/kotlin/dev/nyris/android/model/Capabilities.kt`, `ui/host/HostHomeScreen.kt` (entrées
« Automatisations », « Bots », « Besoin de vous ») ; Create `app/src/test/…/J13ContractTest.kt` ; Test :
`J13ContractTest.kt`, `CapabilitiesTest.kt`.

**Interfaces :**
- Consumes : goldens de J13 (`core/crates/nyris-link/goldens/*.json`, liste de J13g T10 et J13h T9) ;
  `card_texts.json` ; `HelloAck.capabilities`.
- Produces : `Capabilities` gagne `automations`, `bots`, `botRoutines`, `connectors`, `workflows`, `triage` ; entrées de
  l'accueil d'un hôte montrées selon elles ; `J13ContractTest` rejoue chaque golden de J13 contre `test-host` (requête
  encodée par Wire identique octet pour octet, réponse décodée).
- [ ] **Step 0 :** `git -C core fetch --tags && git -C core tag -l 'link-v1.4'` : **absente → arrêt et signalement** au
  coordinateur (J13g ou J13h n'a pas posé l'étiquette) ; sinon `git -C core checkout link-v1.4`, régénérer Wire, `nice
  -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest` → tests de J11d à J12m verts.
- [ ] **Step 1 : tests rouges** : `capabilities_j13_parsed` ; contrats `automations_against_test_host`,
  `needs_you_against_test_host`, `bots_against_test_host`, `groups_against_test_host`,
  `connectors_against_test_host`, `workflows_against_test_host`, `triage_against_test_host` ;
  `card_texts_match_golden`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : contrats de J13 (link-v1.4), capacités ».

### Task 2 : « Automatisations » et l'éditeur de tâches planifiées

**Files :** Create `ui/automations/{AutomationsScreen.kt,AutomationDetailScreen.kt,RunsScreen.kt,EditorScreen.kt,
ScheduleField.kt}`, `model/automations/{AutomationsViewModel.kt,EditorViewModel.kt}` ; Test :
`AutomationsViewModelTest.kt`, `EditorViewModelTest.kt`, `AutomationsScreenTest.kt` (CI).

**Interfaces :**
- Consumes : `AutomationList`, `AutomationGet`, `AutomationCreate`, `AutomationUpdate`, `AutomationRemove`,
  `AutomationPause`, `AutomationRunNow`, `AutomationRunCancel`, `AutomationRunsList`, `AutomationsChanged` (J13a) ;
  `SchedulePreview` (J13h) ; `TriggerOptions` (J13c) ; `HumanGesture.run`.
- Produces :
  - liste (ligne lue de la table, filtres), détail, exécutions ; « Exécuter maintenant » : version accordée seulement ;
    accordée en accès complet → `HumanGesture.run` ; « Supprimer… » confirmé ;
  - éditeur : champs de la table ; planning par préréglages ou cron ; aperçu par `SchedulePreview` (10 occurrences,
    erreurs `schedule_invalid` et `schedule_too_frequent` en français sous le champ) ; déclencheurs proposés par
    `TriggerOptions` ; « Accès complet » grisé avec la raison du démon ; « Enregistrer » → `AutomationCreate` ou
    `Update`, puis l'état « en attente de votre accord » (rien d'autre envoyé).
- [ ] **Step 1 : tests rouges** : `list_row_text` ; `run_now_full_access_needs_gesture` ; `editor_preview_from_daemon` ;
  `editor_preview_hidden_without_workflows_cap` ; `editor_save_never_grants` (aucun `AutomationGrant` émis) ;
  `editor_errors_in_french` ; Compose `automations_screen_filters`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : automatisations, éditeur de tâches planifiées ».

### Task 3 : accord par preuve humaine, « Besoin de vous »

**Files :** Create `ui/needsyou/{NeedsYouScreen.kt,CardView.kt,GrantSheet.kt}`, `model/needsyou/NeedsYouViewModel.kt` ;
Modify `ui/host/HostHomeScreen.kt` (pastille ambre) ; Test : `NeedsYouViewModelTest.kt`, `GrantSheetTest.kt`,
`NeedsYouScreenTest.kt` (CI).

**Interfaces :**
- Consumes : `NeedsYouList`, `NeedsYouAnswer`, `NeedsYouChanged`, `OutboundHoldAnswer`, `AutomationGrantReview`,
  `AutomationGrant` (J13a) ; `BotGrantReview`, `BotGrant` (J13d) ; `WorkflowGrant` (J13h) ; `BotAccessAdd` (J13f) ;
  `BotMemoryUndo` (J13e) ; `card_text` (textes du golden) ; `HumanGesture.run`.
- Produces : liste des cartes (type, bot, action ; textes de `card_texts.json`) ; « Accord » → feuille avec le résumé et
  la différence rendus par le démon, « Annuler » par défaut, « Autoriser cette version » → `HumanGesture.run` ;
  « Permission » : « Non » par défaut ; « Message retenu » : texte masqué en police mono, « Envoyer la version masquée »
  / « Jeter » ; « Accès » : « Répondre une fois », « Ajouter à qui peut demander » (geste), « Ignorer » ; « Mémoire
  rangée » : différence, « Annuler » ; pastille ambre au compte des cartes.
- [ ] **Step 1 : tests rouges** : `grant_uses_human_gesture` (sans biométrie, rien ne part ; texte = résumé du démon) ;
  `access_add_uses_human_gesture` ; `permission_default_no` ; `held_message_masked_mono` ;
  `memory_undo_card` ; Compose `needs_you_card_types`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : Besoin de vous, accord par preuve ».

### Task 4 : bots — accueil, éléments, caractère, mémoire, skills, qui peut demander, import

**Files :** Create `ui/bots/{BotsScreen.kt,BotHomeScreen.kt,ItemsScreen.kt,ItemDetailScreen.kt,CharacterScreen.kt,
MemoryScreen.kt,SkillsScreen.kt,AccessScreen.kt,ConnectorsScreen.kt,ImportScreen.kt,Avatar.kt}`,
`model/bots/{BotsViewModel.kt,BotHomeViewModel.kt,MemoryViewModel.kt,ConnectorsViewModel.kt,ImportViewModel.kt}` ;
Test : `BotsViewModelTest.kt`, `MemoryViewModelTest.kt`, `ConnectorsViewModelTest.kt`, `ImportViewModelTest.kt`,
`BotsScreenTest.kt` (CI).

**Interfaces :**
- Consumes : `BotList`, `BotGet`, `BotsChanged`, `BotItem{Add,List,Get,Update,Comment,Link,Reassign}`,
  `BotItemsChanged`, `AvatarGet`, `BotPause` (J13d) ; `BotSuggestions`, `BotSuggestionTake`, `BotMemoryGet`,
  `BotMemorySet`, `BotMemoryForget`, `BotImportSources`, `BotImportApply`, `BotRoutinesChanged` (J13e) ;
  `ConnectorList`, `ConnectorSet`, `ConnectorTest`, `ConnectorPairCode`, `BotAccessAdd`, `BotAccessRemove`,
  `ConnectorsChanged` (J13f) ; `FileRead`, `FileWrite`, `DirList` (J9) ; `HumanGesture.run`.
- Produces :
  - liste et accueil (sections de la table ; suggestions : 3 montrées, « En faire un élément », « Écarter ») ; éléments
    (liste, détail, état, commentaire, réassigner) ; avatar par `AvatarGet`, sinon initiales ;
  - « Caractère » : `SOUL.md` du dossier du bot par `FileRead`, « Modifier » par `FileWrite` (version lue), puis « Le
    bot attend votre accord pour ce caractère » (carte de la tâche 3) ; « Skills » : `DirList` de `skills/`, lecture et
    modification des `SKILL.md` de même ;
  - « Mémoire » : `BotMemoryGet`, « Modifier » → `BotMemorySet` (base lue ; conflit → « La mémoire a changé —
    Recharger »), versions, « Restaurer » ;
  - « Qui peut demander » et « Connecteurs » : liste par connecteur, « Retirer » (`BotAccessRemove`), « Vérifier »,
    code `pair` (`ConnectorPairCode`) ; « Connecter » (Telegram, GitHub, Linear, Slack) : champ « Chemin du fichier de
    jeton sur <machine> » ou « Nom de variable », valeur à forme de jeton refusée dans le champ, puis `ConnectorSet` par
    `HumanGesture.run` ; iMessage : « À connecter depuis le Mac » ;
  - « Importer » : sources trouvées sur la machine (`BotImportSources`) ; plan reçu en carte (cases) ; « Importer » →
    `BotImportApply` avec l'empreinte du plan ; « Autre application… » : « Choisissez le dossier depuis l'ordinateur ».
- [ ] **Step 1 : tests rouges** : `home_sections_order` ; `suggestion_take_makes_item` ; `character_edit_writes_soul` ;
  `memory_conflict_reload` ; `connect_takes_path_not_token` (saisie `xoxb-…` ou `123456:AA…` → refusée, rien envoyé) ;
  `connect_uses_human_gesture` ; `import_apply_sends_digest` ; contrat `bots_against_test_host` étendu ; Compose
  `bot_home_screen`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : bots (accueil, éléments, caractère, mémoire, skills, accès, import) ».

### Task 5 : salles

**Files :** Create `ui/groups/{GroupsScreen.kt,RoomScreen.kt,MentionField.kt}`, `model/groups/RoomViewModel.kt` ;
Test : `RoomViewModelTest.kt`, `RoomScreenTest.kt` (CI).

**Interfaces :**
- Consumes : `BotGroupList`, `BotGroupRead`, `BotGroupPost`, `BotGroupCreate`, `BotGroupAdd`, `BotGroupRemove`,
  `BotGroupChanged` (J13e) ; `AvatarGet`.
- Produces : liste des salles ; salle (posts par page de 50, réponses sous leur post, avatar 20 dp, bandeau « La salle
  attend votre message » quand `waiting_for_human`) ; compositeur avec complétion `@` des membres ; posts des bots sous
  le bandeau « Contenu non fiable », liens non actifs.
- [ ] **Step 1 : tests rouges** : `room_replies_under_post` ; `mention_completion_members_only` ;
  `room_waiting_banner` ; `room_posts_untrusted` ; Compose `room_screen`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : salles de bots ».

### Task 6 : workflows (chronologie, validations) et triage

**Files :** Create `ui/workflows/{WorkflowsScreen.kt,RunTimelineScreen.kt}`, `ui/triage/{TriageScreen.kt,
DraftScreen.kt}`, `model/workflows/WorkflowsViewModel.kt`, `model/triage/TriageViewModel.kt` ; Test :
`WorkflowsViewModelTest.kt`, `TriageViewModelTest.kt`, `WorkflowsScreenTest.kt` (CI).

**Interfaces :**
- Consumes : `WorkflowList`, `WorkflowGet`, `WorkflowRuns`, `WorkflowRun`, `WorkflowRunCancel`, `WorkflowsChanged`,
  `TriageStart`, `TriageList`, `TriageGet`, `TriageUpdate`, `TriageFile`, `TriageChanged` (J13h) ; `OrchTaskList`,
  `OrchGateResolve`, `OrchChanged` (J10a) ; `HumanGesture.run`.
- Produces :
  - workflows : liste ; chronologie d'une exécution (étapes dans l'ordre des colonnes, genre en icône et mot, durée,
    sortie gardée d'une commande, attente « Attend <événement> jusqu'à <heure> ») ; validation ouverte : question,
    « Refuser » par défaut, « Valider » → `OrchGateResolve` par `HumanGesture.run` ; « Annuler l'exécution » ;
  - triage : « Signaler un problème de Nyris » (`TriageStart` avec la description), « Enquête en cours », brouillon
    modifiable (`TriageUpdate`) sous « Contenu non fiable », « Créer l'issue » (`TriageFile` par `HumanGesture.run`,
    le résumé nomme le dépôt), « Copier » (presse-papiers du téléphone).
- [ ] **Step 1 : tests rouges** : `timeline_step_kinds` ; `approval_uses_human_gesture` ; `approval_default_refuse` ;
  `triage_start_sends_description` ; `triage_file_uses_human_gesture` ; `triage_draft_untrusted` ; Compose
  `run_timeline_screen`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : chronologie des workflows, validations, triage ».

### Task 7 : accessibilité, bout en bout, `features.md`

**Files :** Create `app/src/androidTest/…/J13EndToEndTest.kt`, `J13CapabilitiesTest.kt` ; Modify les écrans de J13
(descriptions TalkBack), `NOTICE.md`, `docs/verification-manuelle.md` ; dépôt principal : `docs/features.md` (branche et
fusion à part).

- [ ] **Step 1 : accessibilité** (spec §5.37) : listes lues (« Résumé du matin, chaque jour ouvré à 9 h, dernière
  exécution réussie il y a 2 h, accordée »), chaque carte dit son type, le bot et l'action, avatars avec nom, clavier
  matériel (flèches, Entrée, Échap ferme une feuille), cibles de 48 dp, texte à 200 % ; tests `j13_talkback_labels`,
  `j13_hardware_keyboard`, `j13_font_scale_200`.
- [ ] **Step 2 : capacités** : `j13_screens_hidden_without_capability` (faux hôte sans `workflows.v1` → workflows,
  triage et aperçu masqués ; sans `bots.v1` → bots et salles masqués ; sans `connectors.v1` → « Connecteurs » masqué ;
  aucune requête émise).
- [ ] **Step 3 : bout en bout (CI)** : démon du sous-module ; l'émulateur crée une automatisation (en attente), l'accorde
  par la biométrie simulée, voit une exécution, répond à une carte, ouvre un bot et modifie sa mémoire, poste dans une
  salle, valide une étape d'un workflow, lance un triage et copie le brouillon.
- [ ] **Step 4 :** `NOTICE.md` (aucune dépendance neuve ; Orca : parcours mobiles des automatisations et des bots) ;
  `docs/verification-manuelle.md` (accord par empreinte sur un vrai téléphone ; TalkBack sur « Besoin de vous » ;
  clavier Bluetooth dans l'éditeur).
- [ ] **Step 5 :** `docs/features.md` du dépôt principal (table ci-dessous) ; commit « android : J13 accessible, bout
  en bout ».

**Vérification manuelle (non vérifiée, à faire par le propriétaire)** : créer « Résumé du matin » depuis le téléphone,
l'accorder avec l'empreinte, la voir tourner ; répondre à une carte d'accès Telegram ; valider la porte « Publier ? »
d'un workflow ; signaler un problème et relire le brouillon ; TalkBack sur la liste des automatisations.

## `docs/features.md` : lignes de J13i (dépôt principal)

Une ligne partagée avec J13j reste `[~]` « Android (J13i) ; iOS : J13j » ; **le dernier fusionné des deux** la passe à
`[x]`.

| Ligne | Après J13i | Tâche |
|---|---|---|
| 642 écran Automatisations | `[~]` → `[x]` au dernier de J13i, J13j | 2 |
| 673 éditeur de tâches planifiées | `[~]` → `[x]` idem (aperçu par `SchedulePreview`) | 2 |
| 644 bots sur le téléphone | `[~]` « accueil, Besoin de vous, éléments, caractère, mémoire, skills, qui peut demander, import (J13i, J13j) ; connexion des outils et partage d'un bot → J14 » | 3, 4 |
| 645 salles | `[~]` → `[x]` idem | 5 |
| 672 chronologie d'un workflow, validations | `[~]` → `[x]` idem (bureau : J13h) | 6 |
| 684 triage depuis le téléphone | note réécrite « triage d'un problème de Nyris (J13i, J13j) ; « Trier avec un agent » des tickets : J11g, J11h » ; `[x]` au dernier de J13i, J13j | 6 |
| 765 triage | `[x]` au dernier de J13i, J13j (« depuis le téléphone ») | 6 |

> **Amendement (pré-vol J13, C17)** : la note de la l. 684 n'est réécrite que si J13j ne l'a pas déjà fait (même règle
> que J13j).

## Reports

| Sujet | Plan |
|---|---|
| Écrans iOS, même table d'écrans et de textes | J13j |
| Connexion des outils d'un bot, partage d'un bot, connexion d'iMessage depuis le téléphone | J14 |

## Self-review

- **Couverture** : §5.29 « Automatisations » → 2 ; éditeur → 2 ; bots → 3, 4 ; salles → 5 ; workflows → 6 ; triage →
  6 ; téléphone (`control` humain, preuve) → 3, 4, 6 ; §5.37 → 7 ; §6 « Mobile » (goldens, clavier, lecteur d'écran,
  preuve) → 1, 3, 7 ; §7 : sept tâches, une pour une.
- **Scan des étapes** : Step 0 de la tâche 1 vérifie l'étiquette et s'arrête sans elle ; chaque tâche a ses tests
  nommés, sa commande (Global Constraints), son commit.
- **Types** : vues-modèles nommées une fois par tâche ; `Capabilities` (1) repris par 2–7.
- **Review Focus** : 1 → `grant_uses_human_gesture`, `access_add_uses_human_gesture` (3), `approval_uses_human_gesture`,
  `triage_file_uses_human_gesture` (6) ; 2 → `editor_save_never_grants` (2) ; 3 → `connect_takes_path_not_token` (4) ;
  4 → `room_posts_untrusted` (5), `triage_draft_untrusted` (6) ; 5 → `j13_screens_hidden_without_capability` (7).
- **Proportion** : sept tâches, aucune dépendance neuve, aucun numéro.
