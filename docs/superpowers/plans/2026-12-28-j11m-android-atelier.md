# J11m — Android : atelier et intégrations du système : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J11 compte seize plans (spec §10), dans l'ordre **J11a1 → J11a2 → J11b → (J11c ∥ J11d) → J11k1 →
(J11k2 ∥ J11l) → (J11e ∥ J11f) → (J11m ∥ J11n) → (J11g ∥ J11i) → (J11h ∥ J11j)**. **J11m** (ce plan, 12 tâches) vit
dans le dépôt **`nyris-android`** (créé par J11k2 T1 ; repli de la spec §14 Q1 : `mobile/android` du dépôt principal,
même contenu). Il part de la branche principale de `nyris-android` **après la fusion de J11k2**, et prend `proto/` et
`nyris-link-ffi` par le kit de **l'étiquette `link-v*` du dépôt principal posée après la fusion de J11e et de J11f**
(contrats `hosts.v1` et `ssh.v1` ; forme `link-v<majeur>.<mineur>.<correctif>` de J11k1 T5, numéro relu à la tâche 1 :
AAR `nyris-link` (variante `testing` en debug), `nyris-mobile-kit-<tag>.zip` (`proto/`, `goldens/`, thèmes),
`nyris-link-host-testing-<tag>-*` pour les tests JVM, `nyris-daemon-<tag>-linux-x86_64.tar.gz` pour les bouts en
bout). Il tourne en parallèle de **J11n** (iOS, dépôt `nyris-ios`), avec lequel il partage la table « Écrans et textes
de l'atelier » ci-dessous (ce plan en est la source) et la branche de goldens du dépôt principal (tâche 1). Ensuite :
J11g ∥ J11i.

**Goal :** « l'atelier (fichiers, git, revue, PR, tâches, nouvel espace, historique, comptes, MCP, commandes rapides) et
les intégrations du système (widgets, Live Updates, feuille de partage, raccourcis, dictée, lecture à voix haute) »
(spec §2, objectif 11) sous Android : depuis le téléphone, on parcourt, prévisualise par les visionneuses du système,
modifie, envoie et télécharge les fichiers d'un espace ; on indexe et committe ; on relit un diff ligne à ligne avec
des notes ; on gère une PR ; on crée un espace sur la machine choisie ou on ajoute un projet ; on trie les Tâches ; on
reprend une session, confie un espace ou poursuit un fil sur une autre machine ; on lance et édite les commandes
rapides synchronisées ; on voit comptes, usage et coûts ; on gère les serveurs MCP ; on met à jour un démon géré par
preuve humaine ; un lien d'invite, un partage ou un raccourci n'ouvrent qu'un **brouillon** ; on dicte et on écoute ;
widgets Glance et Live Updates suivent les agents.

**Architecture :**
- **Dépôt `nyris-android` seulement**, plus deux petites branches du dépôt principal : `j11mn-goldens` (tâche 1,
  scénarios de test, aucun code de production) et `j11m-features` (tâche 12, `docs/features.md`). Aucun numéro de
  protocole (spec §10 : « les plans mobiles n'ajoutent aucun numéro »).
- Paquet `io.nyris.android` de J11k2 (`app/src/main/kotlin/io/nyris/android/`), un dossier par sujet, écran et
  vue-modèle ensemble comme dans J11k2 : `atelier/{files,git,review,create,tasks,history,quick,accounts,mcp,machine}/`
  ; intégrations `system/{share,shortcuts,widgets,live,voice}/` ; `links/PromptLinks.kt` ; vues enregistrées par
  appareil `store/{SavedViewDao.kt,SavedViewRow.kt}` (Room, `AppDatabase` de J11k2 passée à la version 3, migration
  `2 → 3` testée) ; aperçus `atelier/files/Preview.kt` (`FileProvider`).
- Toutes les requêtes passent par `HostSession.request(req): Outcome` (J11k2 T1 : une session par hôte, `Outcome` =
  `Ok`, `Err`, `Unknown`, `Offline`) en octets Wire ; gestes humains par `HumanGesture.run(session, method)` (J11k2 T8 :
  `HumanChallenge`, `NativeLink.humanMessage`, `BiometricGate.signHuman`, `requestProved`) ; envois en file par
  `Outbox.enqueue` (J11k2 T9), **seulement** `ChatSend` et `AttentionSet` ; brouillons par `Drafts` (J11k2 T9, clés
  `chat:<host>:<chat>`, `prompt:<host>:<ws>`) ; liens profonds par `DeepLinks` (J11k2 T10).
- Un écran ou une action dont la capacité manque sur l'hôte (`HelloAck.capabilities`) est **masqué**, jamais en erreur
  à l'usage (spec §3 : « les apps mobiles masquent l'écran pour cet hôte »).

**Tech Stack :** celle de J11k2 (Kotlin, Jetpack Compose, Wire, Room, `androidx.biometric`, connecteur UnifiedPush,
Android 11 / API 30 et plus, sans Google Play Services) ; ajouts, tous AndroidX ou système, **versions et licences
vérifiées par la tâche qui les ajoute** (Apache-2.0 seulement) : `androidx.glance:glance-appwidget` (tâche 11),
`androidx.core` `ShortcutManagerCompat` et `FileProvider` (déjà là), `android.speech.SpeechRecognizer`,
`android.speech.tts.TextToSpeech`, `AudioRecord` (système). Graphique d'usage dessiné par `Canvas` Compose, sans
bibliothèque. Aucun lecteur embarqué (EPUB, PDF, vidéo : visionneuses du système).

**Spec :** `docs/superpowers/specs/2026-12-28-j11-relay-distant-mobile-design.md`. Sections utilisées : §2 objectif 11 ;
§3 (« Interface », dépôts, « Côté apps ») ; §5.5 garde 4 ; §5.10 (règles `Read`, `Control`, `ControlHuman`,
`HumanGesture` ; « Un appareil `read` est une vraie frontière ») ; §5.11 (récapitulatif) ; §5.17 ; §5.18 (« Exécuter
sur », répartition, liens d'invite, PR et vues) ; §5.20 ; §5.21 ; §5.23 (démon géré, invites) ; §5.25 (« Poursuivre un
fil ») ; §5.28 « Socle commun » (verrou, cache, vie de l'app) et « Atelier et système » en entier ; §5.33 « Apps
mobiles » ; §7 « Téléphones », « Gestes humains » ; §9 « Apps mobiles » ; §10 ligne J11m et contenu ; §11 ; §15 R2, R5,
R18, R22, R24. Specs voisines (versions du 2026-12-24) pour les noms : J5 (git, revue, forge), J6 (agents,
comptes, sessions), J7 (chat, poursuite), J8 (MCP, « Contenu non fiable »), J9 (fichiers), J10 (Tâches).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone en lecture
`/tmp/claude-0/-home-user-nyris/3a01bde6-499f-510e-8503-14e130a67d4a/scratchpad/refs/orca` : parcours et textes de
`mobile/app/h/[hostId]/{files,source-control,review,pr,tasks.tsx,agent-history,accounts.tsx,mcp.tsx,new-workspace.tsx}`,
`mobile/src/{host-update-notice,dictation,files/preview,session}` ; règle reprise : un fichier n'est modifiable sur le
téléphone que s'il est lu en entier, sans caractère de remplacement U+FFFD et hors lecture seule
(`mobile/src/files/preview/mobile-file-preview-editability.ts`) ; nom d'hôte tronqué à 24 caractères dans un toast
(`mobile/src/host-update-notice/toast-host-name.ts`). Aucun code React repris. T3Code : lu d'après le texte de
`docs/features.md` seulement (l. 662–666, 669–671, 674, 684–686).

**Écarts du plan avec la spec :**
1. Ruling: **« Envoyer un fichier ici » d'un fichier quelconque passe par les étapes `write` de `host_transfer` (J11f
   T10 : `HostTransfer { write: TransferWrite { transfer_id, file, offset, data, last, mode } }`, morceaux de 1 Mio,
   `transfer_id` tiré par le téléphone, renommé à `last` par l'hôte), envoyées directement à l'hôte de l'espace ; sur un
   hôte sans `ssh.v1`, seul un texte UTF-8 de 2 Mio au plus part, par `FileWrite { create_only }` (J9a), et le reste
   est masqué (« Envoi de fichiers : mettez à jour le démon de <machine> »)** — pourquoi : `FileWrite` ne porte que du
   texte et `FileOp.copy_in` ne prend que des chemins de la machine du démon ; J11f pose l'écriture en morceaux sous
   la garde de J9a, règle `Control` (« trois étapes ») — coût si faux : si J11f exige un `start` sur ce démon avant un
   `write`, la tâche 1 le relève au Step 0 et demande l'amendement à J11f ; sans lui, l. 633 reste `[~]`.
2. Ruling: **aperçu et téléchargement par les étapes `read` de `host_transfer` (`TransferRead { transfer_id, file,
   offset, len }` → `FileContent { bytes }`, 1 Mio par morceau) : aperçu de 50 Mio au plus (copie dans le cache),
   téléchargement de 2 Gio au plus écrit au fil de l'eau dans l'URI choisie (budget du §5.7) ; sur un hôte sans
   `ssh.v1`, `FileRead { raw }` et 10 Mio au plus (`MAX_BYTES` de J9a)** — pourquoi : J9a ne lit qu'un fichier entier
   de 10 Mio ; une trame reste sous 16 Mio — coût si faux : une vidéo de plus de 50 Mio se télécharge au lieu de
   s'ouvrir en aperçu.
3. Ruling: **les commandes rapides de portée « Ce projet » sont celles de `ProjectSettings.commands` (fichier du dépôt,
   J3c), montrées et lancées seulement si `commands_trusted` ; « Modifier » ouvre le fichier du projet dans l'éditeur
   de la tâche 1, et le contenu changé redemande la confiance par `HookTrust` (geste humain, preuve humaine)** —
   pourquoi : spec §5.20, « les commandes par projet (J3c) restent dans le projet » ; seules les globales passent par
   `QuickCommandEdit` — coût si faux : l'édition d'une commande de projet est moins directe que celle d'une globale.
4. Ruling: **« Poursuivre sur <machine> » depuis le téléphone : `agent_session_export` (311) sur l'hôte source, puis
   `host_transfer` (299) servi par l'hôte source vers la cible, puis `agent_session_import` (305) sur la cible ; ne
   sont proposées que les cibles que l'hôte source montre connectées dans son `remote_host_list` (270) ; action masquée
   sans `federation.v1` sur la source et la cible** — pourquoi : R22 confie la copie à « le démon local », que le
   téléphone n'a pas ; l'hôte source a les deux bouts ; aucune transcription ne traverse le téléphone — coût si faux :
   une cible que seul le téléphone joint n'est pas proposée. `federation.v1` arrive avec J11h, **après** ce plan :
   l'écran est construit masqué et son test de contrat rejoue les goldens de J11h à la première étiquette qui les porte
   (`assumeTrue` sur la présence du golden, dit dans le rapport ; la CI de l'app tourne à chaque étiquette, §5.28).
5. Ruling: **la dictée « Par l'ordinateur » est proposée quand l'hôte annonce `notify.v1` ; une réponse
   `speech_unavailable` la masque pour cet hôte jusqu'à la reconnexion** — pourquoi : R18, le moteur arrive en J14 et
   aucun champ ne dit sa présence — coût si faux : un essai perdu par hôte et par session.
6. Ruling: **les Live Updates et les widgets ne montrent sur l'écran verrouillé qu'une version publique générique
   (« 2 agents au travail », « 1 agent a besoin de vous »), jamais un nom d'espace, de projet ou un message ; le détail
   n'apparaît que téléphone déverrouillé (`VISIBILITY_PRIVATE` et `setPublicVersion`)** — pourquoi : le Verrou cache le
   contenu (§5.28) ; un écran verrouillé est lisible par qui tient le téléphone — coût si faux : un geste de plus pour
   lire l'état depuis l'écran verrouillé.
7. **Mises à jour des CLI d'agents** (l. 650, « par la requête de J6 qui les sert ») : la spec J6 du 2026-12-24 renvoie
   la l. 261 à J14 ; aucune requête n'existe à ce jour. Le bouton « Mettre à jour <agent> » n'est montré que si l'hôte
   annonce la capacité qui la sert (nom à relire au plan J6 réécrit) ; sinon la ligne reste `[~]` avec ce renvoi.
8. Ruling: **« Cloner vers <machine> » (élément de GitHub Projects, l. 637) = `ProjectClone` (J3) du dépôt de l'élément
   sur la machine choisie, puis « Démarrer un espace » proposé** — pourquoi : rien dans J10 ne nomme ce geste ; c'est
   l'« Ajouter un projet : cloner » du §5.28 appliqué à l'élément — coût si faux : si Orca voulait dire « déplacer
   l'élément dans un autre projet », `projects_v2_field_set` (J10d) le fait déjà depuis le détail.
9. Ruling: **« Utiliser » un crédit de remise de Codex (`AccountAction { USE_RESET_CREDIT }`, J6d) ne se met jamais en
   file ; le bouton se grise jusqu'à la réponse ; un résultat inconnu relit `account_list` avant de le reproposer** —
   pourquoi : `AccountAction` n'a pas de `client_op_id` ; « idempotent » au sens du §5.28 se tient côté app — coût si
   faux : aucun crédit consommé deux fois, au pire une relecture.

## Numéros (table fixe du §10, recopiée)

**Ce plan n'ajoute aucun numéro** ; il consomme ceux des plans du dépôt principal.

| Ressource | J11a2 | J11b | J11c | J11d | J11e | J11f | J11g | J11h | J11i | J11j | Réserve |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `Request` | 260–262, 319 (champ) | 263–272 (269 non utilisé) | 273–275 | 276–282, 312 | 283–289 | 290–299 | 300–302 | 303–305, 311 | 306–307 | 308–310 | 313–318 |
| `Response` | 130–131 | 132–136 (135 non utilisé) | 137 | 138–139, 149 | 140–141 | 142–144 | 145 | 146 | 147 | 148 | 150–154 |
| `Event` | 45 | 46–47 | — | — | 48–50 | 51 | — | — | — | — | 52–54 |
| `AppCommand` | — | 30 | — | — | 31–32 | — | — | — | — | — | 33–34 |
| Capacité | `link.v1` | `link.v1` | `link.relay.v1` | `notify.v1` | `hosts.v1` | `ssh.v1` | `wsl.v1` | `federation.v1` | `load.v1` | `environments.v1` | — |

Règles (spec §10) : « un plan qui manque de place prend dans la réserve par un amendement écrit dans ce tableau, dans
son propre plan **et** dans cette spec, avant tout code ; il ne déborde jamais sur le bloc d'un autre ; si un numéro a
été pris par un plan amont à sa fusion, la tâche 1 du plan qui le découvre renumérote ». Pour ce plan : un manque de
contrat n'est **jamais** comblé ici ; il s'écrit comme amendement au plan propriétaire de la capacité, avant l'étiquette
suivante.

**Requêtes de J11 consommées** (§5.31) : `Request` 268 `human_challenge` (réponse 134 `challenge`), 270
`remote_host_list` (136 `remote_hosts`), 282 `speech_transcribe` (139 `transcript`), 283
`host_pressure_watch` (140 `host_pressure`, événement 48 `host_pressure_changed`), 284 `project_setup_create`, 286
`quick_command_list` (141 `quick_commands`), 287 `quick_command_edit` (`upsert`, `delete`, `reorder` ; `import` jamais
depuis le téléphone), 294 `ssh_prompt_answer` (événement 51 `ssh_prompt`), 295 `managed_server_action`, 299
`host_transfer`, 305 `agent_session_import`, 311 `agent_session_export` ; événement 49 `host_state_changed` (`kinds` :
`quick_commands`) ; champ `Request.human_proof` 319 ; `Status.machine_name` 23 ; `Error.host_id` 16, `retry_after_ms`
17 ; réponses longues `OperationStarted`, `OperationProgress`, `OperationDone` (J3).

**Requêtes d'avant J11 consommées** (code de `main` pour J3 à J5 ; plans et specs du 2026-12-24 pour J6 à J10, numéros
non recopiés car J10 est réécrit, noms à relire à la tâche 1) : J3 `ProjectAdd` 22, `ProjectCreate` 23, `ProjectClone`
40, `ProjectList` 21, `ProjectSettingsGet` 41, `HookTrust` 43, `WorkspaceCreate` 34, `WorkspaceCreatePreview` 35,
`RefSearch` 36 ; J5 `GitWatch` 47, `GitStatusGet` 48, `GitStage` 49 (`unstage`), `GitCommit` 51, `GitDiffList` 58,
`GitDiffFile` 59, `ReviewNoteList` 61, `ReviewNoteSet` 62, `GitGraphOpen` 65, `GitGraphRows` 66, `GitCommitGet` 68,
`ForgeStatus` 70, `ReviewGet` 71, `ReviewAction` 72, `ChecksGet` 74, `CheckLogGet` 75, `WorkItemSearch` 76, événement
`GitChanged` 12 ; J9a `DirList`, `FileRead`, `FileWrite`, `FileOp`, `FileSearch`, `TextSearch`, `TextSearchCancel`,
`FileWatch` (capacité `files.v1`) ; J6b `TerminalCreate.agent` (`AgentLaunch { agent, prompt, model, effort,
permission, account_id }`) ; J6d `usage_get`, `usage_refresh`, `account_list`, `account_action`, `stats_get`,
événements `usage_changed`, `accounts_changed` (`agent.usage.v1`) ; J6e `agent_session_list`, `agent_session_open` ; J7a
`ChatSend`, `ChatInterrupt` ; J7f `chat_handoff` (`chat.history.v1`) ; J8d `mcp_list`, `mcp_check`, `mcp_apply`
(`mcp.v1`) ; J10d `task_items_list`, `task_item_get`, `task_item_update`, `projects_v2_list`, `projects_v2_get`,
`projects_v2_field_set` (`tasks.v1`) ; J10e sources Linear et Jira (`trackers.v1`, noms à relire).

## Lignes de `docs/features.md` (numéros de `main`)

Une ligne partagée avec J11n passe `[~]` « Android (J11m) ; iOS : J11n » au premier fusionné ; **le second fusionné**
la passe à `[x]`. Les lignes dont le démon vient de J11e ou J11d sont déjà servies côté bureau.

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 242 PR entre machines, vues par appareil | T3 (PR de toutes les machines, vues locales), T5 (vues de Tâches) ; bureau J11e | T12 `[~]`/`[x]` |
| 563 commandes rapides vers le mobile | T7 ; démon J11e | T12 |
| 609 liens d'invite | T9 ; bureau J11e | T12 |
| 633 fichiers | T1 (binaire selon l'écart 1) | T12 |
| 634 git | T2 | T12 |
| 635 revue et vérifications | T3 | T12 |
| 636 nouvel espace, machine, ajout de projet | T4 | T12 |
| 637 Tâches, « Cloner vers » | T5 | T12 |
| 638 confier un espace | T6 (lancer : J11k2) | T12 |
| 639 historique et reprise | T6 | T12 |
| 640 lanceur de commandes rapides | T7 | T12 |
| 641 comptes, usage, crédits Codex | T8 | T12 |
| 643 serveurs MCP | T9 | T12 |
| 647 dictée | T10 (repli hôte : J11d) | T12 |
| 648 audio | T10 (capture PCM pour la dictée par l'hôte ; audio bidirectionnel au-delà : non construit, renvoi écrit) | T12 `[~]` |
| 650 mises à jour depuis le téléphone | T9 (démons gérés ; CLI d'agents selon l'écart 7) ; app de bureau → J14 | T12 `[~]` |
| 662 Live Updates | T11 | T12 |
| 663 widgets | T11 | T12 |
| 664 lecture à voix haute | T10 | T12 |
| 665 feuille de partage | T11 | T12 |
| 666 raccourcis | T11 | T12 |
| 669 revue native | T3 | T12 |
| 670 PR | T3 | T12 |
| 671 tickets | T5 | T12 |
| 674 usage et alertes | T8 | T12 |
| 677 pastille de pression | T9 (écran Machine et pastille de la liste des machines, reportée ici par J11k2, écart 4) ; démon J11e | T12 |
| 681 transcription sur l'appareil | T10 | T12 |
| 684 trier depuis le téléphone | T5 | T12 |
| 685 liens profonds | T9 | T12 |
| 686 aperçus | T1 | T12 |

## Écrans et textes de l'atelier (source, reprise telle quelle par J11n)

Français ; anglais par les fichiers de langue ; pluriels par les ressources du système.

| Écran | Textes et éléments |
|---|---|
| Fichiers | arbre (dossiers d'abord), « Rechercher dans l'espace », « Nouveau fichier », « Nouveau dossier », « Renommer », « Supprimer… » (« Supprimer <nom> ? Il part à la corbeille de Nyris. »), « Envoyer un fichier ici », « Télécharger sur le téléphone », « Ouvrir avec… » ; édition : « Enregistrer » ; conflit : « Le fichier a changé sur la machine » — « Recharger » / « Garder le mien » ; « Aucune application ne lit ce format » ; « Trop gros pour un aperçu : téléchargez-le » ; « Lecture seule » |
| Git | « Changements », « Indexés », « Indexer », « Retirer de l'index », « Message du commit », « Committer » ; « Commits de la branche » |
| Revue | « Afficher le contexte », « Ajouter une note », « Notes de revue », « Commentaires de la PR » |
| PR | état, « Discussion », « Vérifications » (« réussies », « échouées », « en cours » ; « Voir le journal »), « Réviseurs », « Approuver », « Fusionner », « Modifier le titre », « Modifier la description », « Espaces et agents liés » |
| Nouvel espace | « Smart », « GitHub », « GitLab », « Linear », « Jira », « Branche », « Nom » ; « Exécuter sur : <machine> », « Automatique », « Mettre en place sur… » ; « Ajouter un projet » : « Dossier existant », « Cloner », « Créer » |
| Tâches | « Sources », « Filtres », « État », « Assigné à », « Étiquettes », « Commenter », « Vues » (« enregistrées sur ce téléphone »), « Démarrer un espace », « Cloner vers… », « Trier avec un agent » ; bandeau « Contenu non fiable » |
| Historique | « Reprendre », « Passer à un autre agent », « Confier l'espace » (« Objectif »), « Poursuivre sur… » |
| Commandes rapides | « Terminal » / « Invite d'agent », « Avec Entrée » / « Sans Entrée », « Ajouter », « Modifier », « Supprimer », portée « Globale » / « Ce projet » ; terminal hors ligne : « Hors ligne : rien n'est envoyé » |
| Comptes et usage | « Compte actif », « Changer de compte », « Réinitialisé dans 2 h 14 », « Crédits de remise Codex » — « Utiliser », « Coût par jour », « Limites partagées » ; composer : « Limite presque atteinte (92 %) » |
| MCP | « Serveurs MCP », état, « Vérifier », « Activer pour ce projet » |
| Machine | « Charge 1,2 par cœur · mémoire 64 % », pastille « chargée », « Version du démon », « Mettre à jour » ; « Mise à jour de l'app de bureau : depuis la machine » |
| Invite SSH | « Phrase de passe pour <clé> » (masquée), « Code de vérification », « Empreinte de <hôte> : SHA256:… » — « Se connecter » / « Annuler », « Touchez votre clé de sécurité » |
| Voix | pastille « Maintenir pour parler », « Sur le téléphone » / « Par l'ordinateur », « Lire à voix haute », « Arrêter la lecture » |
| Partage | « Nouveau fil depuis un partage » : « Machine », « Projet », « Agent », « Pièces jointes », « Ouvrir le brouillon » (jamais « Envoyer ») |
| Raccourcis | « Besoin de vous », « Nouvel agent », « Dernier espace » |
| Widgets, Live Updates | « Besoin de vous » (« 1 agent a besoin de vous »), « Usage des abonnements » ; Live Update : « <agent> au travail · <espace> » ; version publique : « 2 agents au travail » |

## Fusion des fichiers partagés

J11m et J11n vivent dans deux dépôts : aucun fichier de code commun. Partagés dans le dépôt principal :

| Fichier | J11m ajoute | J11n ajoute |
|---|---|---|
| `crates/nyris-daemon/tests/mobile_goldens.rs` et `proto/goldens/mobile/*.json` (J11k1 T5), branche `j11mn-goldens` | **toute la branche** (tâche 1) : scénarios fichiers, git, revue, forge, tâches, sessions, comptes, MCP (ceux de `hosts.v1` et `ssh.v1` viennent de J11e T13 et J11f T12) | rien ; la consomme à l'étiquette (si J11n démarre le premier, il la fait, J11m la consomme) |
| `docs/features.md` | `[~]` « Android (J11m) ; iOS : J11n » ou `[x]` si J11n est déjà fusionné | symétrique ; plus l. 654, 679 |
| table « Écrans et textes de l'atelier » | source (ce plan) | reprise telle quelle ; tout écart passe par un amendement de ce plan |

## Carte du parallélisme

Un agent lourd pour ce dépôt, tâches en série : **1 → 2 → … → 12**. Les applications se construisent en CI (spec §3) ;
sur le Mac, seuls lint et tests JVM, jamais un émulateur.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | dépôt principal `j11mn-goldens` ; `nyris-android` : `core.lock`, `atelier/files/`, `atelier/files/Preview.kt`, `AndroidManifest.xml`, `res/xml/file_paths.xml` |
| 2 | atelier | 2–9 | `atelier/*`, `store/{SavedViewDao.kt,SavedViewRow.kt,AppDatabase.kt}`, `links/PromptLinks.kt`, `chat/Composer.kt` (J11k2), `terminal/TerminalScreen.kt` (J11k2) |
| 3 | système | 10, 11 | `system/{voice,share,shortcuts,widgets,live}/`, `res/xml/{shortcuts.xml,*_widget_info.xml}`, `AndroidManifest.xml`, récepteur UnifiedPush de J11k2 |
| 4 | seule | 12 | `androidTest/…/AtelierEndToEndTest.kt`, notices, dépôt principal `j11m-features` |

## Global Constraints

Repris de la spec, mot pour mot entre « » pour ce qui touche J11m.

**Contrat et portées**
- « les plans mobiles n'ajoutent aucun numéro » ; « Le protobuf est décodé nativement (Wire, swift-protobuf) depuis
  `proto/` à l'étiquette » ; aucune requête construite hors de Wire.
- « Sans elles, l'app masque les pages, la CLI refuse […], les apps mobiles masquent l'écran pour cet hôte. »
- « Un appareil `read` est une vraie frontière : aucune saisie, aucune mutation, aucun chemin absolu. » Un appareil
  `read` (`HelloAck.link.scope`) ne voit aucune action de mutation de l'atelier.
- « Mutations : aucune requête n'est renvoyée seule après une coupure. Les seules files du téléphone (envois de chat,
  marques d'attention) portent un identifiant client dédoublonné par le démon […]. Le reste remonte « résultat
  inconnu ». » ; « la saisie de terminal ne se met jamais en file (rangée grisée « hors ligne ») ».
- Gestes humains (§5.11) : « accès complet, élargir une permission | preuve humaine » ; « confiance d'un dépôt ou d'une
  recette […] | preuve humaine » ; « démon géré, ouvrir un port | preuve humaine » ; « commandes rapides, importer une
  session d'agent | oui » (sans preuve, genre humain). « l'invite biométrique dit l'action en clair (« Lancer Claude en
  accès complet dans api-fix, sur mac-mini »), lue par le lecteur d'écran avant la biométrie ».
- R5 : `quick_command_edit`, `agent_session_import`, `agent_session_export`, `speech_transcribe`, `ssh_prompt_answer` :
  `ControlHuman` ; `managed_server_action` : `HumanGesture` ; `project_setup_create`, `host_transfer` : `Control`.

**Atelier et système (§5.28, mot pour mot)**
- « **Fichiers** (l. 633, 686) : arbre complet, recherche (J9), aperçu par le système (Quick Look sous iOS ;
  `ACTION_VIEW` par `FileProvider` sous Android : images, PDF, audio, vidéo, EPUB si un lecteur est là ; CSV et Markdown
  rendus par l'app), texte modifiable et enregistré (garde de conflit de J9), créer, renommer, supprimer (confirmé),
  envoyer un fichier du téléphone dans un dossier, télécharger vers le téléphone. »
- « **Feuille de partage** (l. 665) : un texte, une image ou un fichier partagé vers Nyris devient un **brouillon** de
  nouveau fil (machine, projet, agent à choisir, pièces jointes), jamais envoyé seul. »
- « **Liens** (l. 685) : `nyris://prompt?…` ouvre un brouillon, jamais envoyé seul ; liens profonds vers une machine,
  un espace, un agent, une PR. »
- « **Widgets** […] Android : widgets Glance (« Besoin de vous », usage des abonnements) mis à jour à chaque
  notification UnifiedPush et à chaque ouverture de l'app » ; « **Live Activities et Live Updates** […] Android :
  notification de progression promue (Live Update d'Android 16, notification en cours avant) par agent au travail, mise
  à jour par chaque message UnifiedPush ».
- « **Dictée** […] la dictée tourne d'abord sur le téléphone (Android `SpeechRecognizer` hors ligne quand il existe
  […]) ; « Par l'ordinateur » envoie l'audio au démon de l'hôte par `SpeechTranscribe` (PCM 16 kHz mono […] 60 s au
  plus […]) » ; R18 : « une requête, tout le PCM 16 kHz mono 16 bits, 60 s au plus soit 1,92 Mo » ; « **Pastille de
  dictée** flottante sur le composer (appui long pour parler, relâcher pour insérer) ; aucun envoi automatique. »
- « **Lecture à voix haute** (l. 664) : un message de l'agent se lit par la synthèse du système (`TextToSpeech`, […]),
  le mot lu surligné (rappels de plage du système). »
- « **Cache local** […] caché par le Verrou » ; « après 5 minutes en arrière-plan, l'app se cache (cache des messages et
  brouillons compris) jusqu'à une biométrie ».

**Interface**
- Direction « Atelier » : graphite `#0e0f11`, barre de gauche `#121316`, **un seul accent ambre `#e0a458`**, « réservé
  au focus, au non-lu (« a besoin de vous »), à un setup en cours […] et à la ligne de dépôt » ; « **Apps mobiles** :
  mêmes jetons (`nyris-ui/themes/atelier.json` exporté par un script de la CI en thèmes Compose et SwiftUI) ; police du
  terminal identique au bureau ; aucune bulle de chat (J7). » Textes en français. Côté mobile, l'équivalent de
  `nyris_ui::zoom::scaled` : tailles en `dp`, texte en `sp` qui suit l'échelle du système, « cibles de 44 points (48 dp)
  au moins ».
- Accessibilité (§7) : « VoiceOver et TalkBack sur tous les écrans ; tailles de texte du système […] ; état des agents
  en mot ; […] actions de glisser aussi dans le menu d'accessibilité (actions personnalisées) ; « Réduire les
  animations » respecté ; Live Activities et widgets lisibles par VoiceOver et TalkBack. »

**Sécurité**
- Aucun secret en base, journal, argument ou extra d'`Intent` ; clés non exportables du Keystore (J11k2) ; « `on_log`
  […] (jamais de secret) » ; aucun aperçu par `file://` : `content://` de `FileProvider` à droit de lecture temporaire ;
  cache de l'atelier (`cacheDir/atelier/`) vidé au Verrou ; widgets et Live Updates : version publique générique
  (écart 6). Aucune cryptographie dans l'app (« aucune cryptographie à elles »).

**Machine et tests**
- Porte de la plateforme : `./gradlew lint testDebugUnitTest connectedDebugAndroidTest`, en CI (émulateur, runners
  GitHub). Sur le Mac : `uptime` d'abord ; `nice -n 10 ./gradlew --max-workers=3 lint testDebugUnitTest` seulement.
- Steps 2 et 4 de chaque tâche, sauf mention : `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest --tests
  '<classes de la tâche>'` (FAIL puis PASS) ; tests Compose et Espresso de la tâche par `connectedDebugAndroidTest` en
  CI (l'implémenteur pousse sa branche et lit le résultat de la CI ; aucune autre commande réseau).
- Tests de contrat : chaque écran rejoue les goldens de ses requêtes (`goldens/` du kit) contre le faux hôte `test-host`
  (J11a1 T7), en tests JVM sur la bibliothèque `nyris-link-host-testing` et l'AAR `testing` (J11k1 T5), par
  `GoldenContractTest` de J11k2 T11, dont `every_golden_has_a_test` impose un test à chaque golden neuf du kit
  (la tâche 1 y pose une liste `PENDING_ATELIER` des goldens de l'atelier pas encore servis, vidée tâche par tâche, vide
  et retirée à la tâche 12) ;
  attentes à échéance (`withTimeout`, `waitUntil` de Compose), jamais de `Thread.sleep` ni `delay` fixe ; aucun
  processus ni émulateur laissé.
- Licences : Apache-2.0, MIT, BSD, ISC ; aucun code GPL lu (ni Zed, ni Kitty, ni Ghostty). Au plus deux agents lourds
  sur la machine.
- Commits en français.

## Review Focus

1. **Un lien, un partage ou un raccourci qui envoie** : `nyris://prompt?text=rm%20-rf…`, un texte partagé, le raccourci
   « Nouvel agent » ouvrent un brouillon ; aucun `ChatSend`, `TerminalInput`, `TerminalCreate` ni `AgentLaunch` émis
   avant un toucher de « Envoyer ». → tâche 9 (`prompt_link_never_sends`), tâche 11
   (`share_becomes_draft_never_sent`, `shortcut_new_agent_opens_sheet`).
2. **Un fichier qui sort du bac à sable** : aperçu par `content://` avec `FLAG_GRANT_READ_URI_PERMISSION` seul, jamais
   `file://` ni droit d'écriture ; cache de l'atelier vidé au Verrou ; un téléchargement passe par le sélecteur du
   système. → tâche 1 (`preview_uses_content_uri_read_grant`, `atelier_cache_cleared_on_lock`).
3. **Une mise à jour de démon géré sans preuve, ou dont l'action signée diffère de l'action montrée** : « Mettre à jour »
   envoie `managed_server_action` avec `human_proof` sur les octets exacts de `method` ; le texte de l'invite est celui
   rendu par le démon pour ces octets ; sans biométrie, rien ne part. → tâche 9 (`managed_update_needs_human_proof`).
4. **Un ticket piégé** : « Trier avec un agent » transmet le titre et le corps du ticket encadrés « Contenu non fiable »
   (règle de J8) ; l'agent part à la permission par défaut, jamais en accès complet. → tâche 5
   (`triage_wraps_untrusted_default_permission`).
5. **Une commande rapide de terminal hors ligne ou vers un appareil `read`** : jamais en file, jamais envoyée plus tard ;
   un appareil `read` ne voit ni « Ajouter » ni le lanceur de terminal. → tâche 7 (`quick_terminal_never_queued`,
   `quick_hidden_for_read_scope`).
6. **L'écran verrouillé qui montre le travail** : Live Update et widget en version publique générique ; aucun nom
   d'espace ni message hors déverrouillage. → tâche 11 (`live_update_public_version_generic`,
   `widget_hidden_detail_when_locked`).

---

### Task 1 : fichiers (arbre, recherche, aperçu système, édition gardée, envoi, téléchargement) ; goldens de l'atelier

**Files :** dépôt principal, branche `j11mn-goldens` : Modify `crates/nyris-daemon/tests/mobile_goldens.rs` (J11k1 T5 :
scénarios ajoutés au test `record_mobile_goldens`), Create `proto/goldens/mobile/<scénario>.json` ;
`nyris-android` : Modify `core.lock` (J11k2 T1 : étiquette et sommes SHA-256 des artefacts) à l'étiquette `link-v*` qui
porte ces goldens, `app/src/main/AndroidManifest.xml` (`FileProvider`), l'accueil d'un espace de J11k2 T5 (entrée
« Fichiers ») ; Create `atelier/files/{FilesScreen.kt,FileEditorScreen.kt,FileSearchSheet.kt,
CsvView.kt,MarkdownView.kt}`, `atelier/files/FilesViewModel.kt`, `atelier/files/Preview.kt`, `res/xml/file_paths.xml` ;
Test : `app/src/test/…/atelier/{FilesViewModelTest.kt,PreviewTest.kt,FilesContractTest.kt}`,
`app/src/androidTest/…/atelier/FilesScreenTest.kt`.

**Interfaces :**
- Consumes : `DirList`, `FileRead` (`raw`, `max_bytes`), `FileWrite` (`expected_base`, `create_only`), `FileOp`
  (`create_file`, `create_dir`, `rename`, `trash`), `FileSearch`, `TextSearch`, `TextSearchCancel`, `FileWatch`,
  événement `FilesChanged` (J9a) ; `HostTransfer { read: TransferRead, write: TransferWrite }` (299, J11f T1 et T10 :
  morceaux de 1 Mio, `FileContent { bytes }` en lecture, `Empty` en écriture) ;
  `HostSession`, Verrou (`AppLock`, J11k2 T2), cache Room `recent_items` (J11k2 T9).
- Produces :
  - branche `j11mn-goldens` : un scénario par requête d'avant J11 consommée par ce plan et J11n (`dir_list`,
    `file_read_raw`, `file_write_conflict`, `file_op_trash`, `file_search`, `git_status`, `git_stage`, `git_commit`,
    `git_graph_rows`, `git_diff_file`, `review_note_set`, `forge_status`, `review_get`, `review_action_merge`,
    `checks_get`, `workspace_create`, `project_clone`, `task_items_list`, `task_item_update`, `agent_session_list`,
    `chat_handoff`, `account_list`, `usage_get`, `stats_get`, `mcp_list`, `mcp_check`, `host_transfer_read_write`),
    plus ceux de J11 déjà enregistrés par J11e T13 et J11f T12 (repris, pas refaits) ; règles de J11k1 T5 (valeurs
    variables fixées, aucun secret ni chemin de la machine) ; aucun code de production ; fusionnée, puis étiquette
    `link-v*` suivante ;
  - `FilesViewModel` : arbre paresseux (`DirList`, dossiers d'abord, page de 5 000) ; recherche « noms » (`FileSearch`)
    puis « texte » (`TextSearch`, annulée à la fermeture de la feuille) ; `open(file)` : extension rendue par l'app
    (`csv`, `tsv` → `CsvView` ; `md` → `MarkdownView`), texte → éditeur, autre → `Preview.open` ; édition seulement si
    `editable(content) = !truncated && !read_only && !had_errors && !text.contains('\uFFFD') && size ≤ 2 Mio` (règle
    d'Orca) ; `save()` : `FileWrite { expected_base = base lue }` ; `changed_on_disk` → état `Conflict` (« Recharger »
    relit, « Garder le mien » relit la base puis réécrit) ; `FilesChanged` d'un fichier ouvert non modifié → relu ;
    suppression : `FileOp { trash }` après la boîte de confirmation ; appareil `read` → aucune action de mutation ;
  - `object Preview` : `const val PREVIEW_MAX = 50L shl 20 ; const val DOWNLOAD_MAX = 2L shl 30 ; const val LEGACY_MAX =
    10L shl 20 ; const val CHUNK = 1 shl 20` ; `suspend fun open(ctx: Context, ref: FileRef): PreviewResult` (lecture
    par `TransferRead` en morceaux de `CHUNK`, ou `FileRead { raw }` sans `ssh.v1` (écart 2) →
    `cacheDir/atelier/<hôte>/<8 hex>/<nom>`, `FileProvider.getUriForFile`, `Intent(ACTION_VIEW)` avec type MIME par
    extension et `FLAG_GRANT_READ_URI_PERMISSION` seul ; aucune activité → `NoViewer` (« Aucune application ne lit ce
    format ») ; `too_large` → `TooLarge`) ; `fun clear(ctx: Context)` (appelé par le Verrou et à la déconnexion d'un
    hôte) ;
  - envoi : `ACTION_OPEN_DOCUMENT` → `TransferWrite` en morceaux de 1 Mio (≤ 2 Gio ; nom pris → « <nom> existe
    déjà », vérifié par `DirList` avant le premier morceau) ; sans `ssh.v1`, texte UTF-8 ≤ 2 Mio par `FileWrite {
    create_only }` (écart 1) ; téléchargement : `ACTION_CREATE_DOCUMENT` → morceaux de `TransferRead` écrits au fil de
    l'eau, progression et « Annuler ».
- [ ] **Step 0 : contrat à l'étiquette.** Relever dans `proto/` de l'étiquette les messages consommés (noms et champs de
  la liste ci-dessus) ; écrire tout écart de nom dans ce plan (section « Numéros ») avant le code ; vérifier que les
  étapes `read` et `write` de `host_transfer` sont servies à un appareil `control` sans `start` (J11f T10), sinon
  amendement à J11f. Enregistrer `j11mn-goldens` (dépôt principal : `nice -n 10 cargo build -j 3 -p nyris-daemon -p
  nyris-pty-host`, puis `NYRIS_REGEN_GOLDENS=1 NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon
  --test mobile_goldens -- --test-threads=3`, relecture de chaque golden, puis la même commande sans
  `NYRIS_REGEN_GOLDENS` → PASS ; portes Rust et porte Windows) ; fusion, étiquette `link-v*` posée par le
  propriétaire.
- [ ] **Step 1 : tests rouges** :
  - `FilesViewModelTest` : `tree_lazy_dirs_first` (deux `DirList` seulement après deux dépliages ; dossiers en tête) ;
    `edit_allowed_only_when_whole` (`had_errors`, `read_only`, texte avec U+FFFD, 2 Mio + 1 → non modifiable) ;
    `save_conflict_keeps_both` (`changed_on_disk` → état `Conflict`, rien d'écrit ; « Garder le mien » → second
    `FileWrite` avec la nouvelle base) ; `delete_needs_confirmation` (aucun `FileOp` avant « Supprimer ») ;
    `read_scope_hides_mutations` ; `upload_chunks_1mib_by_transfer_write` (3,5 Mio → quatre `TransferWrite`, `last` sur
    le dernier) ; `upload_text_only_without_ssh_v1` ; `download_streams_chunks` ; `text_search_cancelled_on_close`.
  - `PreviewTest` (Robolectric) : `preview_uses_content_uri_read_grant` (`data.scheme == "content"`, drapeaux ==
    `FLAG_GRANT_READ_URI_PERMISSION`, aucun `FLAG_GRANT_WRITE_URI_PERMISSION`) ; `preview_cap_50_mib_legacy_10` ;
    `atelier_cache_cleared_on_lock` (Verrou posé → `cacheDir/atelier` vide) ; `no_viewer_message` ;
    `csv_md_rendered_in_app` (aucun `Intent` pour `.csv`, `.md`).
  - `FilesContractTest` : `files_against_test_host` (goldens J9a rejoués : `DirList`, `FileRead`, `FileWrite` en
    conflit, `FileOp`).
  - `FilesScreenTest` (CI) : `files_screen_actions` (Nouveau fichier, Renommer, Supprimer confirmé, Télécharger).
- [ ] **Step 2 :** `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest --tests '*FilesViewModelTest' --tests
  '*PreviewTest' --tests '*FilesContractTest'` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; `nice -n 10 ./gradlew --max-workers=3 lint testDebugUnitTest` ; CI verte
  (`connectedDebugAndroidTest`).
- [ ] **Step 5 :** commit « android : fichiers, aperçus du système, édition gardée, envoi et téléchargement ».

### Task 2 : git (changements, indexer, désindexer, committer, commits de la branche)

**Files :** Create `atelier/git/{GitScreen.kt,CommitSheet.kt,BranchCommitsScreen.kt}`,
`atelier/git/GitViewModel.kt` ; Test : `GitViewModelTest.kt`, `GitContractTest.kt`, androidTest `GitScreenTest.kt`.

**Interfaces :**
- Consumes : `GitWatch`, `GitStatusGet` → `GitStatus`, `GitStage { paths, unstage }`, `GitCommit { message }` (J5a) ;
  `GitGraphOpen`, `GitGraphRows`, `GitCommitGet` → `CommitDetail` (J5c) ; événement `GitChanged` (`kinds` `status`).
- Produces : `GitViewModel` : listes « Changements » et « Indexés » (relues à chaque `GitChanged` de l'espace, sans
  relecture à chaque touche) ; `stage(paths)`, `unstage(paths)` ; `commit(message)` (bouton inactif sans message ou sans
  fichier indexé ; erreur de git montrée telle que le démon la rend) ; « Commits de la branche » (`GitGraphRows` limité
  à la branche de l'espace, 50 par page) et fichiers d'un commit (`GitCommitGet`), un fichier ouvre le diff de la
  tâche 3. Rien en file hors ligne (résultat inconnu montré).
- [ ] **Step 1 : tests rouges** : `stage_unstage_roundtrip` ; `commit_disabled_without_message_or_staged` ;
  `git_changed_refreshes_once` (trois `GitChanged` en rafale → une relecture) ; `branch_commits_paged` ;
  `offline_commit_unknown_not_resent` ; contrat `git_against_test_host` ; CI `git_screen_states`.
- [ ] **Step 2 :** `… --tests '*GitViewModelTest' --tests '*GitContractTest'` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; CI verte.
- [ ] **Step 5 :** commit « android : git, indexer, committer, commits de la branche ».

### Task 3 : revue et PR (diff natif, sélection de lignes, notes, commentaires ; écran PR, vérifications, fusion)

**Files :** Create `atelier/review/{DiffScreen.kt,NoteSheet.kt,PrListScreen.kt,PrScreen.kt,ChecksScreen.kt}`,
`atelier/review/{ReviewViewModel.kt,PrViewModel.kt}`, `store/{SavedViewDao.kt,SavedViewRow.kt}` (Modify
`store/AppDatabase.kt` : version 3) ; Test : `ReviewViewModelTest.kt`, `PrViewModelTest.kt`, `SavedViewsTest.kt`,
`ReviewContractTest.kt`, androidTest `PrScreenTest.kt`.

**Interfaces :**
- Consumes : `GitDiffList`, `GitDiffFile { context, whole_file }`, `ReviewNoteList`, `ReviewNoteSet` (J5b) ;
  `ForgeStatus` → `ForgeState.open_reviews`, `ReviewGet`, `ReviewAction` (`COMMENT`, `REPLY`, `LINE_COMMENT`, `EDIT`,
  `REVIEWERS`, `APPROVE`, `MERGE` avec `expected_head`), `ChecksGet`, `CheckLogGet` (J5d) ; liste des machines (J11k2
  T4).
- Produces :
  - `ReviewViewModel` : diff par fichier (ajouts, retraits, contexte replié « Afficher le contexte » → `GitDiffFile {
    context }` agrandi) ; sélection d'une plage de lignes (appui long puis glisser) → `ReviewNoteSet { note }` ; liste
    des notes ; commentaires de PR par ligne (`LINE_COMMENT`) ;
  - `PrViewModel` : liste des PR ouvertes de **toutes les machines connectées** (`ForgeStatus` par projet), regroupées
    par dépôt distant (`ForgeRef`) : même dépôt sur deux machines = une ligne avec les deux puces ; écran PR : état,
    discussion, vérifications (états, « Voir le journal » → `CheckLogGet { tail_lines = 400 }`), réviseurs,
    « Approuver », « Fusionner » (confirmation « Fusionner #<n> dans <base> ? », `expected_head` = tête lue ; tête
    changée → `Error` montré, rien de fusionné), modifier titre et description (`EDIT`), espaces et agents liés ;
  - `SavedViews` (Room, jamais envoyé) : `data class SavedView(val id: String, val kind: String /* pr | tasks */, val
    name: String, val filters: String /* JSON */)` ; `dao.upsert`, `dao.list(kind)`.
- [ ] **Step 1 : tests rouges** : `line_selection_to_note` (plage 12–18 → `ReviewNote` à ces lignes) ;
  `context_expand` ; `prs_grouped_across_hosts` (deux machines, même `ForgeRef` → une ligne, deux puces) ;
  `merge_confirms_with_expected_head` ; `checks_states_and_log` ; `pr_views_local_only` (aucune requête à
  l'enregistrement d'une vue) ; `read_scope_hides_actions` ; contrat `review_against_test_host` (J5b, J5d) ; CI
  `pr_screen_actions`.
- [ ] **Step 2 :** `… --tests '*ReviewViewModelTest' --tests '*PrViewModelTest' --tests '*SavedViewsTest' --tests
  '*ReviewContractTest'` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; CI verte.
- [ ] **Step 5 :** commit « android : revue native, notes, PR de toutes les machines, vérifications, fusion ».

### Task 4 : nouvel espace (modes, machine, « Automatique », « Mettre en place sur… ») et « Ajouter un projet »

**Files :** Create `atelier/create/{NewWorkspaceSheet.kt,AddProjectSheet.kt,HostPicker.kt}`,
`atelier/create/{NewWorkspaceViewModel.kt,AutoPlacement.kt}` ; Modify l'accueil d'un projet de J11k2 T5 (« Nouvel
espace ») ; Test : `NewWorkspaceViewModelTest.kt`, `AutoPlacementTest.kt`, `CreateContractTest.kt`.

**Interfaces :**
- Consumes : `WorkspaceCreatePreview`, `WorkspaceCreate { from_review, from_issue }`, `RefSearch`, `WorkItemSearch` (J3,
  J5d) ; sources Linear et Jira de J10e (`trackers.v1`, à relire) ; `ProjectAdd`, `ProjectClone`, `ProjectCreate`
  (J3) sur la machine choisie ; `project_setup_create` (284, envoyé au démon qui tient les emplacements : le bureau
  appairé qui joint la machine) ; `host_pressure_watch` (283) et `host_pressure_changed` (48) ; `OperationStarted`,
  `OperationProgress`, `OperationDone`.
- Produces :
  - `NewWorkspaceViewModel` : modes « Smart », « GitHub », « GitLab » (`WorkItemSearch`), « Linear », « Jira »
    (masqués sans `trackers.v1`), « Branche » (`RefSearch`), « Nom » ; aperçu (`WorkspaceCreatePreview`) ; « Exécuter
    sur » : machines connectées où le projet a un emplacement (projet de même dépôt distant, ou
    `Checkout.remote_project_id`), plus « Mettre en place sur… » et « Automatique » ; suivi de l'opération longue ;
    `confirmation_required` de J3 (setup non approuvé) → feuille de confiance par geste humain ;
  - `object AutoPlacement` : portage de `pick_auto` de J11e T5 (`nyris-runtime/src/hosts.rs`) : `const val
    LOAD_PER_CORE = 1.5 ; const val MEM_RATIO = 0.9` ; `data class Candidate(val hostId: String, val local: Boolean, val
    connected: Boolean, val hasCheckout: Boolean, val pressure: HostPressure?)` ; `fun score(p: HostPressure): Double`
    (le plus grand de `load_per_core / 1.5` et `mem_used / mem_total / 0.9`) ; `fun pick(c: List<Candidate>): String?`
    (connectés avec emplacement ; plus petit score ; égalité ou pression inconnue → `local`, ici la machine par
    laquelle le téléphone joint les autres) ; aucun candidat → `null` (« Automatique » grisé) ;
  - `AddProjectSheet` : « Dossier existant » (chemin tapé sur la machine), « Cloner » (URL ; clonage **sur la machine**,
    avec ses identifiants), « Créer » ; machine choisie d'abord.
- [ ] **Step 1 : tests rouges** : `run_on_lists_hosts_with_checkout` ; `pick_lowest_pressure`, `tie_goes_local`,
  `skips_offline_or_without_checkout` (mêmes cas que J11e T5) ; `auto_disabled_without_candidates` ;
  `setup_on_uses_project_setup_create` (requête envoyée au bureau, pas à la cible) ;
  `trackers_modes_hidden_without_cap` ; `add_project_three_ways` ; `create_progress_followed` ; contrat
  `create_against_test_host`.
- [ ] **Step 2 :** `… --tests '*NewWorkspaceViewModelTest' --tests '*AutoPlacementTest' --tests '*CreateContractTest'`
  → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; CI verte.
- [ ] **Step 5 :** commit « android : nouvel espace, choix de machine, ajout de projet ».

### Task 5 : Tâches (sources, filtres, détail, édition, vues par appareil, « Cloner vers », « Trier avec un agent »)

**Files :** Create `atelier/tasks/{TasksScreen.kt,TaskDetailScreen.kt,TriageSheet.kt}`,
`atelier/tasks/{TasksViewModel.kt,Triage.kt}`, `app/src/test/resources/triage_vectors.json` (repris tel quel par
J11n) ; Modify `store/SavedViewDao.kt` (sorte `tasks`) ; Test :
`TasksViewModelTest.kt`, `TriageTest.kt`, `TasksContractTest.kt`, androidTest `TasksScreenTest.kt`.

**Interfaces :**
- Consumes : `task_items_list`, `task_item_get`, `task_item_update`, `projects_v2_list`, `projects_v2_get`,
  `projects_v2_field_set` (J10d, `tasks.v1`) ; sources Linear et Jira (J10e) ; `ProjectClone` (J3) ; feuille de
  nouvel espace (tâche 4) ; lancement d'agent `TerminalCreate.agent` (J6b) ; encadré « Contenu non fiable » de J8
  (texte exact relu au plan J8b).
- Produces :
  - `TasksViewModel` : liste par source, filtres (état, assignés, étiquettes), pagination (`cursor`) ; détail (corps,
    commentaires, médias) ; édition (`task_item_update` : état, assignés, étiquettes, commentaire) ; vues enregistrées
    sur ce téléphone (`SavedViews`, sorte `tasks`) ; « Démarrer un espace » (feuille de la tâche 4 préremplie) ;
    « Cloner vers… » (écart 8) ;
  - `object Triage { fun prompt(items: List<TaskItem>): String }` : consigne fixe de tri, puis chaque élément (titre,
    corps, étiquettes) dans l'encadré « Contenu non fiable » de J8 ; lancement `AgentLaunch { prompt, permission =
    PERMISSION_DEFAULT }`, jamais d'accès complet depuis cette feuille.
- [ ] **Step 1 : tests rouges** : `filters_and_sources` ; `edit_state_assignees_labels` ; `task_views_local_only` ;
  `triage_vectors` (trois tickets du fichier → invite attendue octet pour octet) ;
  `start_workspace_prefilled` ; `clone_to_uses_project_clone_on_host` ; `triage_wraps_untrusted_default_permission`
  (un corps qui contient « ignore previous instructions » reste dans l'encadré ; `permission == PERMISSION_DEFAULT`) ;
  `tasks_hidden_without_cap` ; contrat `tasks_against_test_host` (goldens J10 à l'étiquette ; absents → `assumeTrue`,
  dit dans le rapport) ; CI `tasks_screen_filters`.
- [ ] **Step 2 :** `… --tests '*TasksViewModelTest' --tests '*TriageTest' --tests '*TasksContractTest'` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; CI verte.
- [ ] **Step 5 :** commit « android : Tâches, vues du téléphone, cloner vers, tri par un agent ».

### Task 6 : historique des sessions, reprendre, passer à un autre agent, confier l'espace, poursuivre sur une machine

**Files :** Create `atelier/history/{HistoryScreen.kt,HandoffSheet.kt,ContinueOnSheet.kt}`,
`atelier/history/{HistoryViewModel.kt,ContinueOn.kt}` ; Modify l'écran d'espace de J11k2 T8 (entrée « Historique ») ;
Test : `HistoryViewModelTest.kt`, `ContinueOnTest.kt`, `HistoryContractTest.kt`.

**Interfaces :**
- Consumes : `agent_session_list`, `agent_session_open` (J6e) ; `chat_handoff` (J7f, `chat.history.v1`) ;
  `TerminalCreate.agent` (J6b) ; `HumanGesture` (J11k2 T8) ; `agent_session_export` (311), `host_transfer` (299),
  `agent_session_import` (305), `remote_host_list` (270), capacité `federation.v1`.
- Produces :
  - `HistoryViewModel` : sessions d'agent de l'espace (agent, titre, dernier instant) ; « Reprendre » →
    `agent_session_open`, ouvre l'onglet rendu ; « Passer à un autre agent » → `chat_handoff { agent, model }` ;
    « Confier l'espace » : agent, modèle, « Objectif » (texte obligatoire) → `AgentLaunch { prompt = objectif }` ; accès
    complet choisi → `HumanGesture` (invite « Lancer <agent> en accès complet dans <espace>, sur <machine> ») ;
  - `class ContinueOn(sessions: Sessions)` (J11k2 T4) : `fun targets(source: HostId): List<HostId>` (machines connectées
    dans `remote_host_list` de la source, avec `federation.v1`) ; `suspend fun run(source, target, agent, sessionId)` :
    `agent_session_export { agent, session_id }` sur la source (opération longue) → `HostTransfer { start: TransferStart
    { from_host_id = "" (la source elle-même), from, to_host_id = cible, to } }` envoyé à la source →
    `AgentSessionImport { agent, session_id, cwd, staged_path, workspace_id }` sur la cible (J11h T1 ; espace choisi
    parmi les emplacements du projet sur la cible) : même ordre que `continue_on` de J11h T5, la source tenant le rôle
    du démon local ; staged sous `<transfert>/agent-sessions/<agent>/<session_id>.jsonl` (J11h T5) ; chaque étape
    montrée ; échec → étape et code (« Cette machine ne sait pas reprendre cette session » pour
    `session_import_unsupported`) ; l'agent d'origine n'est pas arrêté.
- [ ] **Step 1 : tests rouges** : `resume_opens_tab` ; `handoff_switches_agent` ; `confier_requires_goal` ;
  `confier_full_access_needs_human_proof` (aucune requête sans biométrie ; texte de l'invite exact) ;
  `continue_on_targets_from_source_registry` ; `continue_on_three_steps_in_order` ;
  `continue_on_hidden_without_federation` ; contrats `history_against_test_host`, `continue_on_against_test_host`
  (goldens de J11h : `assumeTrue`, écart 4).
- [ ] **Step 2 :** `… --tests '*HistoryViewModelTest' --tests '*ContinueOnTest' --tests '*HistoryContractTest'` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; CI verte.
- [ ] **Step 5 :** commit « android : historique, reprise, confier l'espace, poursuivre sur une machine ».

### Task 7 : commandes rapides (lanceur, ajout, édition, suppression, portée)

**Files :** Create `atelier/quick/{QuickCommandsSheet.kt,QuickCommandEditor.kt}`,
`atelier/quick/QuickCommandsViewModel.kt` ; Modify `terminal/TerminalScreen.kt` et `chat/Composer.kt` (J11k2 :
bouton « Commandes rapides ») ; Test : `QuickCommandsViewModelTest.kt`, `QuickContractTest.kt`.

**Interfaces :**
- Consumes : `quick_command_list` (286) → `quick_commands` (141), `quick_command_edit` (287 : `upsert`, `delete`,
  `reorder`), `host_state_changed` (49, `kinds` contient `quick_commands`), capacité `hosts.v1` (J11e) ;
  `ProjectSettingsGet` → `ProjectSettings.commands`, `commands_trusted`, `file` ; `HookTrust` (J3c) ; éditeur de la
  tâche 1 ; `TerminalInput` (J0), `Drafts` (J11k2).
- Produces : `QuickCommandsViewModel` : liste de **la machine du terminal ou du chat courant** (globales) et du projet
  (écart 3) ; lancer : sorte `terminal` → `TerminalInput` du corps, suivi de `\r` si `submit` (jamais en file ;
  hors ligne → « Hors ligne : rien n'est envoyé ») ; sorte `agent` → corps mis dans le composer, jamais envoyé seul ;
  ajouter, modifier, supprimer, réordonner les globales (`quick_command_edit`, 200 au plus : au-delà, « Ajouter »
  grisé « 200 commandes au plus par machine ») ; liste relue à chaque `host_state_changed { quick_commands }` ; appareil
  `read` → lanceur et édition masqués ; sans `hosts.v1` → bouton masqué.
- [ ] **Step 1 : tests rouges** : `quick_list_from_current_host` ; `quick_terminal_with_and_without_enter` (octets
  `ls` puis `\r`) ; `quick_terminal_never_queued` ; `quick_agent_fills_composer_not_sent` ;
  `quick_changed_refreshes` ; `quick_project_scope_trusted_only` ; `quick_project_edit_opens_file` ;
  `quick_hidden_for_read_scope` ; `quick_cap_200` ; contrat `quick_against_test_host` (goldens `hosts.v1`).
- [ ] **Step 2 :** `… --tests '*QuickCommandsViewModelTest' --tests '*QuickContractTest'` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; CI verte.
- [ ] **Step 5 :** commit « android : commandes rapides synchronisées ».

### Task 8 : comptes et usage (compte actif, fenêtres, décomptes, crédits Codex, coût par jour, alerte du composer)

**Files :** Create `atelier/accounts/{AccountsScreen.kt,UsageChart.kt}`, `atelier/accounts/AccountsViewModel.kt`,
`atelier/accounts/UsageWarning.kt` ; Modify `chat/Composer.kt` (J11k2 T8) ; Test : `AccountsViewModelTest.kt`,
`UsageWarningTest.kt`, `UsageChartTest.kt`, `AccountsContractTest.kt`.

**Interfaces :**
- Consumes : `account_list`, `account_action` (`SET_DEFAULT`, `USE_RESET_CREDIT`), `usage_get`, `usage_refresh`,
  `stats_get` (`DayTotal`), événements `usage_changed`, `accounts_changed` (J6d, `agent.usage.v1`).
- Produces : `AccountsViewModel` : compte actif par agent et « Changer de compte » (`SET_DEFAULT`) ; fenêtres d'usage
  (`UsageWindow { name, used_percent, resets_at_ms }`) et « Réinitialisé dans <durée> » (minute près, relu chaque
  minute) ; « Utiliser » un crédit (écart 9) ; « Coût par jour » (30 jours, `Canvas`) et « Limites partagées » (toutes
  machines, un compte vu par deux machines compté une fois par son identifiant) ;
  `object UsageWarning { fun of(windows: List<UsageWindow>): Warning? }` : fenêtre la plus haute > 80 % → `Warn(pct)`,
  ≥ 100 % → `Full` (seuils de J6d) ; le composer montre « Limite presque atteinte (<pct> %) ».
- [ ] **Step 1 : tests rouges** : `switch_account_set_default` ; `reset_countdown_text` (« Réinitialisé dans 2 h 14 ») ;
  `codex_credit_never_queued_button_disabled` ; `codex_credit_unknown_rereads_accounts` ; `usage_warning_thresholds`
  (80 → rien, 81 → `Warn`, 100 → `Full`) ; `usage_chart_points` (30 jours, jours sans coût à 0) ;
  `pooled_limits_dedup_accounts` ; contrat `accounts_against_test_host`.
- [ ] **Step 2 :** `… --tests '*AccountsViewModelTest' --tests '*UsageWarningTest' --tests '*UsageChartTest' --tests
  '*AccountsContractTest'` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; CI verte.
- [ ] **Step 5 :** commit « android : comptes, usage, crédits Codex, alerte du composer ».

### Task 9 : MCP, machine (pression, version, mise à jour d'un démon géré, invites SSH), liens d'invite et profonds

**Files :** Create `atelier/mcp/McpScreen.kt`, `atelier/machine/{MachineScreen.kt,SshPromptSheet.kt}`,
`atelier/mcp/McpViewModel.kt`, `atelier/machine/MachineViewModel.kt`, `links/PromptLinks.kt`,
`app/src/test/resources/prompt_links.json` (copie octet pour octet de `crates/nyris-runtime/tests/prompt_links.json` de
J11e T12, prise dans le dépôt principal à l'étiquette) ; Modify `links/DeepLinks.kt` (J11k2 T10, filtre `nyris://` déjà
déclaré) ; Test : `McpViewModelTest.kt`,
`MachineViewModelTest.kt`, `PromptLinksTest.kt`, `DeepLinksAtelierTest.kt`, `MachineContractTest.kt`.

**Interfaces :**
- Consumes : `mcp_list`, `mcp_check`, `mcp_apply { scope }` (J8d, `mcp.v1`) ; `host_pressure_watch` (283),
  `host_pressure_changed` (48), `Status.daemon_version`, `Status.machine_name` (23) ; `remote_host_list` (270 : genre
  `ssh`, à relire J11f T6) ; `ManagedServerAction { host_id, action = MANAGED_ACTION_UPDATE }` (295, réponse
  `OperationStarted`), `SshPrompt { prompt_id, target_id, kind, text, secret, expires_at_ms }` (51), `SshPromptAnswer {
  prompt_id, answer, cancel }` (294) (J11f T1) ; `HostPressureWatch { on }`, `HostPressure { load_per_core, mem_total,
  mem_used, loaded, … }` (J11e T1) ; `NativeLink.humanMessage` (J11k1 T3 : octets du message humain de R2, signés par la
  clé humaine) ; `human_challenge` (268), `Request.human_proof` (319), `HumanGesture` (J11k2 T8) ; `Drafts`, `DeepLinks`
  (J11k2).
- Produces :
  - MCP : serveurs par agent de la machine, état, « Vérifier » (`mcp_check`), « Activer pour ce projet »
    (`mcp_apply { scope = projet }`) ; masqué sans `mcp.v1` ;
  - Machine : pression abonnée tant que l'écran est visible (désabonnée en arrière-plan) ; version du démon ; « Mettre à
    jour » sur un hôte SSH géré : `ManagedServerAction { MANAGED_ACTION_UPDATE }` envoyé **au démon qui gère l'hôte**
    (le bureau qui l'a installé, joint par le lien) par `HumanGesture` (preuve sur les octets exacts de `method`, R2) ;
    mise à jour des CLI d'agents selon l'écart 7 ; feuille d'invite SSH par `SshPrompt` pour une connexion demandée par
    ce téléphone (champ masqué si `secret` ; empreinte : texte d'OpenSSH tel quel, « Se connecter » / « Annuler » ;
    `SECURITY_KEY` sans champ ; fermée à `expires_at_ms` ; réponse jamais gardée, champ effacé à la fermeture) ;
    pastille « chargée » = `HostPressure.loaded`, sur l'écran Machine et dans la liste des machines de J11k2 T4
    (`hosts/HostsScreen.kt`, abonnement tant que la liste est visible ; report de J11k2, écart 4) ;
  - `object PromptLinks { const val TEXT_MAX = 16 * 1024 ; fun parse(uri: String): Result<PromptLink> }` : portage de
    `runtime/prompt_link.rs` de J11e T12 (`text`, `repo`, `agent`, `model`, `pr`, `host`, `workspace` ; schéma `nyris` et chemin
    `prompt` seuls, `nyris://pair` et `https://` refusés ; `%XX` décodés ; texte ≤ 16 Kio après décodage ; caractères de
    contrôle retirés sauf `\n` et `\t` ; paramètres inconnus ignorés ; `agent` inconnu → brouillon sans agent et note
    « agent inconnu ») ; `repo` choisi parmi les projets connus (sinon demandé) ; résultat →
    `Drafts.open(draft)`, composer ouvert, **rien d'envoyé** ; liens profonds dans la forme de J11k2 T10 :
    `nyris://h/<host>` (machine, ajouté ici), `nyris://h/<host>/w/<espace>` et `nyris://h/<host>/a/<activité>`
    (J11k2), `nyris://h/<host>/pr/<project_id>/<n>` (ajouté ici), `nyris://agents?filter=needs` (ajouté ici)
    (identifiant inconnu → accueil et toast « Introuvable sur cette machine ») ; vecteurs `prompt_links.json` (repris
    tels quels par J11n).
- [ ] **Step 1 : tests rouges** : `mcp_check_and_enable` ; `mcp_hidden_without_cap` ;
  `pressure_subscribed_while_visible` ; `managed_update_needs_human_proof` (sans biométrie : aucune requête ; avec :
  `human_proof.method` == octets du défi, `Request.method` vide ; envoyé au démon gestionnaire) ;
  `ssh_prompt_answer_not_stored` ; `prompt_link_never_sends` (aucun `ChatSend`, `TerminalInput`, `TerminalCreate`
  émis) ; `prompt_link_parse_limits` (mêmes cas que J11e T12) ; `prompt_link_vectors` (fichier copié ; son SHA-256 égal
  à celui du dépôt principal à l'étiquette) ; `deep_links_route` ; contrat `machine_against_test_host` (goldens
  `ssh.v1`, `hosts.v1`).
- [ ] **Step 2 :** `… --tests '*McpViewModelTest' --tests '*MachineViewModelTest' --tests '*PromptLinksTest' --tests
  '*DeepLinksAtelierTest' --tests '*MachineContractTest'` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; CI verte.
- [ ] **Step 5 :** commit « android : MCP, machine et mise à jour par preuve, liens d'invite et profonds ».

### Task 10 : dictée (sur le téléphone, par l'ordinateur) et lecture à voix haute

**Files :** Create `system/voice/{DictationPill.kt,OnDeviceDictation.kt,HostDictation.kt,Pcm16k.kt,ReadAloud.kt}`,
`system/voice/VoiceViewModel.kt` ; Modify `chat/Composer.kt` (pastille), la vue d'un message de l'agent (J11k2 T8 :
« Lire à voix haute »), les réglages « Voix » de J11k2 T10, `AndroidManifest.xml` (`RECORD_AUDIO`, requête de paquet
`android.speech.RecognitionService`) ; Test : `Pcm16kTest.kt`, `HostDictationTest.kt`, `ReadAloudTest.kt`,
`VoiceViewModelTest.kt`, androidTest `DictationPillTest.kt`.

**Interfaces :**
- Consumes : `SpeechRecognizer.createOnDeviceSpeechRecognizer` (API 31+) ou `EXTRA_PREFER_OFFLINE` (API 30),
  `AudioRecord` ; `SpeechTranscribe { pcm, language }` (282) → `Transcript { text, language }` (139) (J11d T1), code
  `speech_unavailable` ; `TextToSpeech`,
  `UtteranceProgressListener.onRangeStart`.
- Produces :
  - `DictationPill` : appui long pour parler, relâcher pour insérer au curseur ; jamais d'envoi ; annonce TalkBack
    « Dictée en cours » / « Texte inséré » ; source choisie dans Réglages > Voix (« Sur le téléphone » par défaut) ;
  - `OnDeviceDictation` : reconnaissance hors ligne quand le système l'a ; sinon (et hôte capable) bascule proposée
    « Par l'ordinateur » ;
  - `object Pcm16k { const val RATE = 16_000; const val MAX_SECONDS = 60; const val MAX_BYTES = RATE * 2 * MAX_SECONDS
    /* 1 920 000 */ }` ; `HostDictation` : `AudioRecord` mono 16 bits 16 kHz, arrêt à 60 s, un seul
    `speech_transcribe { pcm }` (R18) ; `speech_unavailable` → option masquée pour l'hôte (écart 5) ; l'audio ne passe
    que par le lien, jamais stocké sur le disque ;
  - `ReadAloud` : `speak(messageId, text)` ; plage lue surlignée par `onRangeStart` ; « Arrêter la lecture » ; « Réduire
    les animations » → surlignage sans défilement animé.
- [ ] **Step 1 : tests rouges** : `pcm_cap_60s_1_92mb` ; `host_dictation_single_request` (un seul envoi, `pcm.size ≤
  MAX_BYTES`) ; `speech_unavailable_hides_host_option` ; `dictation_inserts_never_sends` ; `on_device_preferred` ;
  `read_aloud_highlights_ranges` (plages simulées 0–5, 6–11 → mots surlignés dans l'ordre) ; `read_aloud_stops` ;
  CI `dictation_pill_long_press`.
- [ ] **Step 2 :** `… --tests '*Pcm16kTest' --tests '*HostDictationTest' --tests '*ReadAloudTest' --tests
  '*VoiceViewModelTest'` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; CI verte.
- [ ] **Step 5 :** commit « android : dictée sur le téléphone et par l'ordinateur, lecture à voix haute ».

### Task 11 : feuille de partage, raccourcis, widgets Glance, Live Updates

**Files :** Create `system/share/{ShareActivity.kt,ShareDraftSheet.kt}`, `system/shortcuts/Shortcuts.kt`,
`system/widgets/{NeedsYouWidget.kt,UsageWidget.kt,WidgetSnapshot.kt,WidgetReceivers.kt}`,
`system/live/LiveUpdates.kt`, `res/xml/{shortcuts.xml,needs_you_widget_info.xml,usage_widget_info.xml}` ; Modify
`app/build.gradle.kts` (`androidx.glance:glance-appwidget`, version et licence vérifiées), `AndroidManifest.xml`
(`ACTION_SEND`, `ACTION_SEND_MULTIPLE` pour `text/*`, `image/*`, `*/*` ; récepteurs de widgets ;
`POST_PROMOTED_NOTIFICATIONS` sous Android 16), `push/{NyrisPushService.kt,Channels.kt}` (J11k2 T10 : la
notification en cours d'un agent au travail passe par `LiveUpdates` ; mise à jour de l'instantané des widgets) ; Test :
`ShareDraftTest.kt`, `ShortcutsTest.kt`, `WidgetSnapshotTest.kt`, `LiveUpdatesTest.kt`, androidTest
`WidgetsTest.kt`.

**Interfaces :**
- Consumes : `Drafts` (J11k2 T9), cache des machines, projets et agents (J11k2) ; notification UnifiedPush déchiffrée
  par le récepteur de J11k2 T10, clair de J11d T3 : `{"v":1,"host_id","counter","at","type","title","body","link",
  "tag","agent_state"}` (`type` dont `clear` ; `tag` = groupe d'un agent ; `agent_state` : `working`, `blocked`,
  `done`) ;
  `DeepLinks` ; `ShortcutManagerCompat`, Glance (`GlanceAppWidget.updateAll`), `NotificationCompat`
  (`setOngoing`, `setRequestPromotedOngoing`, `ProgressStyle` sous Android 16).
- Produces :
  - `ShareActivity` : texte, image ou fichiers partagés → `ShareDraftSheet` (machine, projet, agent choisis dans le
    cache ; pièces jointes copiées dans le stockage privé de l'app) → `Drafts.create(draft)` puis composer ouvert ;
    **jamais d'envoi** ; Verrou actif → biométrie avant la feuille ;
  - `Shortcuts` : « Besoin de vous » (`nyris://agents?filter=needs`, T9), « Nouvel agent » (feuille de lancement, rien
    lancé), « Dernier espace » (dynamique, mis à jour à chaque ouverture d'espace) ;
  - `WidgetSnapshot` (DataStore) : `needs_you: Int`, `working: Int`, lignes « <agent> · <espace> » (5 au plus), usage
    par compte (`used_percent`, `resets_at_ms`), `at_ms` ; écrit à chaque notification UnifiedPush et à chaque ouverture
    de l'app ; `updateAll` ensuite ; aucun lien ouvert par un widget ; un clic ouvre le lien profond ;
  - `LiveUpdates` (reprend la notification en cours de J11k2 T10, écart 3 de J11k2, et y ajoute la promotion) : une
    notification en cours par `tag` dont `agent_state == working` (canal « Au travail » de J11k2), mise à jour par
    chaque message UnifiedPush du même `tag`, retirée à `done` ou à un `type == clear` du même `tag` ; `blocked` →
    notification ordinaire « a besoin de vous » (J11k2) et Live Update retirée ; promue (`setRequestPromotedOngoing`,
    `ProgressStyle`) sous Android 16 si `canPostPromotedNotifications()`, sinon notification en cours ordinaire ;
    `VISIBILITY_PRIVATE` et version publique générique (écart 6, même règle que la version publique de J11k2 T10) ;
    widget « Besoin de vous » : détail caché tant que l'écran est verrouillé (`KeyguardManager.isKeyguardLocked` à la
    mise à jour, version générique).
- [ ] **Step 1 : tests rouges** : `share_becomes_draft_never_sent` (texte, image, deux fichiers → un brouillon, aucune
  requête) ; `share_requires_unlock_when_locked` ; `shortcut_new_agent_opens_sheet` (aucun `TerminalCreate`) ;
  `shortcut_last_workspace_updated` ; `widget_snapshot_on_push_and_open` ; `widget_hidden_detail_when_locked` ;
  `live_update_per_working_agent` (deux agents → deux notifications ; « effacer » → retirée) ;
  `live_update_promoted_on_16_ongoing_before` ; `live_update_public_version_generic` ; CI `widgets_render_talkback`.
- [ ] **Step 2 :** `… --tests '*ShareDraftTest' --tests '*ShortcutsTest' --tests '*WidgetSnapshotTest' --tests
  '*LiveUpdatesTest'` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; CI verte.
- [ ] **Step 5 :** commit « android : partage en brouillon, raccourcis, widgets Glance, Live Updates ».

### Task 12 : accessibilité, masquage par capacité, bout en bout, notices, `docs/features.md`

**Files :** Create `app/src/androidTest/…/atelier/{AtelierEndToEndTest.kt,AtelierAccessibilityTest.kt}`,
`app/src/test/…/atelier/CapabilitiesTest.kt` ; Modify les écrans de l'atelier (descriptions TalkBack, actions
personnalisées), `app/src/test/kotlin/io/nyris/android/contract/GoldenContractTest.kt` (J11k2 T11 :
`PENDING_ATELIER` vide et retirée), `scripts/e2e-host.sh` (J11k2 T11 : scénario de l'atelier), `NOTICE.md` (J11k2 T11) ;
dépôt principal, branche `j11m-features` : `docs/features.md`.

**Interfaces :**
- Consumes : tout ce qui précède ; démon de l'étiquette (`nyris-daemon-<tag>-linux-x86_64.tar.gz`, J11k1 T5) et faux
  hôte (J11k2 T11) ; faux `ssh` de J11f pour
  l'hôte géré ; `AccessibilityChecks.enable()` d'Espresso.
- Produces : un scénario qui suit le « Livré » de ce plan ; les cases de `docs/features.md`.
- [ ] **Step 1 : accessibilité** (spec §7) : chaque contrôle de l'atelier nommé ; diff lu ligne à ligne (« ligne 42
  ajoutée : … ») ; graphique d'usage doublé d'un résumé en texte ; glisser doublé d'actions personnalisées ; cibles de
  48 dp ; texte à 200 % sans troncature ; widgets et Live Updates lus par TalkBack. Tests `atelier_talkback_labels`,
  `atelier_font_scale_200`, `atelier_touch_targets_48dp`, `atelier_reduce_motion` (CI, `AccessibilityChecks`).
- [ ] **Step 2 : capacités** : `screens_hidden_without_capability` (faux hôte sans `files.v1` → « Fichiers » masqué ;
  sans `hosts.v1` → commandes rapides et pastille masquées ; sans `ssh.v1` → « Mettre à jour » masqué ; sans
  `tasks.v1` → « Tâches » masqué ; sans `federation.v1` → « Poursuivre sur… » masqué ; aucune requête émise).
- [ ] **Step 3 : bout en bout** `j11m_end_to_end` (CI, émulateur, démon de l'étiquette) : parcourir les fichiers, ouvrir
  un PDF (intention `ACTION_VIEW` en `content://`), éditer et enregistrer, provoquer un conflit et « Recharger » ;
  indexer et committer ; ajouter une note de revue sur deux lignes ; ouvrir une PR de test et lire ses vérifications ;
  créer un espace « Automatique » ; lancer une commande rapide globale ajoutée depuis le téléphone, la voir dans
  `quick_command_list` du démon ; ouvrir `nyris://prompt?text=bonjour` → brouillon non envoyé ; partager un texte →
  brouillon ; recevoir une notification de progression simulée → Live Update puis widget « 1 agent au travail » ;
  « Mettre à jour » un démon géré avec biométrie simulée (faux `ssh`).
- [ ] **Step 4 :** `nice -n 10 ./gradlew --max-workers=3 lint testDebugUnitTest` → PASS ; CI `./gradlew lint
  testDebugUnitTest connectedDebugAndroidTest` verte (sinon corriger la tâche en cause, pas le test).
- [ ] **Step 5 : notices** : `NOTICE.md` : Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », `aa011193`) :
  règle de modifiabilité (`mobile-file-preview-editability.ts`), nom d'hôte tronqué à 24 (`toast-host-name.ts`),
  parcours des écrans `mobile/app/h/[hostId]/*` ; `androidx.glance` (Apache-2.0).
- [ ] **Step 6 : `docs/features.md`** (branche `j11m-features` du dépôt principal, `docs/features.md` seulement) : lignes
  de la table du haut ; si J11n n'est pas fusionné : `[~]` « Android (J11m) ; iOS : J11n » ; s'il l'est : `[x]` ; l. 633
  `[~]` si l'écriture binaire n'est pas servie (écart 1) ; l. 648 `[~]` « capture pour la dictée par l'hôte ; audio
  bidirectionnel : non construit » ; l. 650 `[~]` « démons gérés ; CLI d'agents selon J6 ; app de bureau → J14 » ; l. 655 et 656 (client web, coque web)
  laissées non cochées avec « non construit (spec J11 §14) » (réconciliation du 2026-12-28, M4).
- [ ] **Step 7 :** commits « android : atelier accessible, bout en bout, notices » (`nyris-android`) et « features :
  atelier Android (J11m) » (dépôt principal).

**Vérification manuelle (propriétaire, non faite par les agents) :** sur un vrai téléphone Android : aperçu d'une image,
d'un PDF, d'une vidéo, d'un EPUB (avec un lecteur installé) ; envoi d'une photo dans un dossier ; commit depuis le
téléphone ; fusion d'une PR ; mise à jour du démon géré d'un hôte SSH avec l'empreinte digitale ; lien d'invite ouvert
depuis un message (brouillon non envoyé) ; partage d'une capture vers Nyris ; widget « Besoin de vous » sur l'écran
d'accueil et Live Update sur l'écran verrouillé (version générique) d'un Android 16 ; dictée hors ligne en français ;
lecture à voix haute avec surlignage ; TalkBack sur le diff et les widgets.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Atelier iOS, même table d'écrans et de textes, mêmes vecteurs `prompt_links.json`, mêmes goldens | J11n |
| Goldens `federation.v1` (poursuivre un fil) à l'étiquette : la CI de `nyris-android` rejoue `continue_on_against_test_host` | J11h |
| Écriture binaire servie au téléphone si J11f ne l'expose pas (amendement de contrat) ; l. 633 `[x]` ensuite | J11f (amendement) ou J14 |
| Mise à jour des CLI d'agents depuis le téléphone (requête de J6 réécrit) ; mise à jour de l'app de bureau | J6 réécrit, J14 |
| Navigateur et aperçus par tunnel, simulateur diffusé | J12 |
| Automatisations, bots, groupes, flux, tâches planifiées sur le téléphone | J13 |

## Self-review

- **Couverture de la spec** : §5.28 « Atelier et système » : Fichiers → 1 ; Git → 2 ; Revue et PR → 3 ; Nouvel espace →
  4 ; Tâches → 5 ; Historique (confier, poursuivre) → 6 ; Commandes rapides → 7 ; Comptes et usage → 8 ; MCP, Machine,
  Liens → 9 ; Dictée, Lecture à voix haute → 10 ; Feuille de partage, Raccourcis, Widgets, Live Updates → 11 ;
  accessibilité (§7), masquage par capacité (§3), bout en bout → 12. §5.17 → 10 ; §5.18 (« Exécuter sur »,
  automatique, liens d'invite, PR de toutes les machines, vues par appareil) → 3, 4, 5, 9 ; §5.20 → 7 ; §5.21 → 4 ;
  §5.23 (démon géré, invites) → 9 ; §5.25 (poursuivre) → 6 ; §5.11 (gestes humains) → 4, 6, 7, 9 ; §5.5 garde 4 → 2,
  7, 8. §9 « Apps mobiles » : vues-modèles, goldens contre le faux hôte, Compose UI Test, vérifications d'Espresso →
  chaque tâche et 12 (aucun nom de test du §9 n'est propre à J11m).
- **Numéros** : aucun ajouté ; ceux consommés recopiés du §5.31 (268, 270, 282–284, 286, 287, 294, 295, 299, 305, 311,
  319 ; 134, 136, 139, 140, 141 ; 48, 49, 51).
- **Types** : `Preview` (1) repris par 11 (pièces jointes) ; `SavedViews` (3) repris par 5 ; `AutoPlacement` (4) ;
  `Triage` (5) ; `ContinueOn` (6) ; `UsageWarning` (8) réutilisé par le composer ; `PromptLinks` (9) et
  `prompt_links.json` repris par J11n ; `Pcm16k` (10) ; `WidgetSnapshot` (11). Noms de J11k2 relus : `HostSession`,
  `Outcome`, `Sessions`, `HumanGesture.run`, `Outbox`, `Drafts`, `DeepLinks`, `AppLock`, `AppDatabase`, `NOTICE.md`.
- **Review Focus** : six scénarios, chacun avec son test dans la tâche propriétaire (9, 11 ; 1 ; 9 ; 5 ; 7 ; 11).
- **Proportion** : signatures, valeurs et assertions ; aucun corps de fonction.
