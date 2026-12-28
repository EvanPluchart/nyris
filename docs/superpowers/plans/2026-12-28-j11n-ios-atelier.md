# J11n — iOS : atelier, intégrations du système, iPad : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J11 compte seize plans (spec §10), dans l'ordre **J11a1 → J11a2 → J11b → (J11c ∥ J11d) → J11k1 →
(J11k2 ∥ J11l) → (J11e ∥ J11f) → (J11m ∥ J11n) → (J11g ∥ J11i) → (J11h ∥ J11j)**. **J11n** (ce plan, 13 tâches) vit
dans le dépôt **`nyris-ios`** (créé par J11l ; repli de la spec §14 Q1 : `mobile/ios` du dépôt principal, même
contenu). Il part de la branche principale de `nyris-ios` **après la fusion de J11l**, et prend `proto/` et le cœur
par le kit de **l'étiquette `link-v*` du dépôt principal posée après la fusion de J11e et de J11f** (`hosts.v1`,
`ssh.v1` ; forme de J11k1 T5, numéro relu à la tâche 1) : paquet `NyrisLinkKit` (`NyrisLink.xcframework`, `actor
LinkClient` ; variante `testing` en Debug, avec `testHostStart`) et `nyris-mobile-kit-<tag>.zip` (`proto/`, `goldens/`,
`AtelierTheme.swift`). Il tourne en parallèle de **J11m** (Android), dont il reprend telles quelles la table « Écrans
et textes de l'atelier », les vecteurs (`prompt_links.json`, `triage_vectors.json`) et la branche de goldens
`j11mn-goldens` du dépôt principal. Ensuite : J11g ∥ J11i.

**Goal :** « l'atelier (fichiers, git, revue, PR, tâches, nouvel espace, historique, comptes, MCP, commandes rapides) et
les intégrations du système (widgets, Live Activities […], feuille de partage, raccourcis, dictée, lecture à voix
haute, iPad) » (spec §2, objectif 11) sous iOS 17 et plus : depuis un iPhone, on parcourt, prévisualise par Quick Look,
modifie, envoie et télécharge les fichiers d'un espace ; on indexe et committe ; on relit un diff avec des notes ; on
gère une PR ; on crée un espace sur la machine choisie ou on ajoute un projet ; on trie les Tâches ; on reprend une
session, confie un espace ou poursuit un fil ailleurs ; on lance et édite les commandes rapides ; on voit comptes,
usage et coûts ; on gère les serveurs MCP ; on met à jour un démon géré avec Face ID ; un lien d'invite, un partage ou
un raccourci n'ouvrent qu'un **brouillon** ; on dicte (Speech) et on écoute (`AVSpeechSynthesizer`) ; widgets
WidgetKit et Live Activity locale suivent les agents ; sur iPad, trois colonnes et clavier matériel.

**Architecture :**
- **Dépôt `nyris-ios` seulement**, plus deux petites branches du dépôt principal : `j11mn-goldens` (consommée ; faite
  ici seulement si J11n démarre avant J11m) et `j11n-features` (tâche 13, `docs/features.md`). Aucun numéro de
  protocole.
- App (projet `project.yml` de J11l T2, XcodeGen, cible `Nyris`, `io.nyris.ios`) : un dossier par sujet, vue et modèle
  ensemble comme dans J11l (`Nyris/Chat/{ChatView,ChatModel}.swift`) : `Nyris/Atelier/{Files,Git,Review,Create,Tasks,
  History,Quick,Accounts,MCP,Machine}/` (SwiftUI, modèles `@Observable`), `Nyris/System/{Voice,Shortcuts,Widgets,
  Live}/`, `Nyris/Links/PromptLinks.swift`, `Nyris/Store/SavedView.swift` (SwiftData, ajouté au schéma du
  `ModelContainer` de J11l T10), `Nyris/Atelier/Files/Preview.swift` (Quick Look), `Nyris/Layout/` (iPad). Extensions
  (cibles ajoutées à `project.yml`) : `NyrisWidgets` (WidgetKit et `ActivityConfiguration` de la Live Activity, une seule
  extension) et `NyrisShare` (extension de partage, seconde extension, selon R27 et la décision de `docs/sidestore.md`
  de J11l T1). Code partagé app ↔ extensions : `Shared/{WidgetSnapshot.swift,ShareDraft.swift,
  LiveAgentsAttributes.swift}` dans l'App Group `group.io.nyris.ios` (la sonde de J11l T1 a vérifié
  `group.io.nyris.probe` ; ce plan pose le groupe réel dans `Nyris.entitlements` et ceux des extensions).
- Requêtes par `HostSession.request(_:) async -> Outcome` (J11l T2 : `actor` par hôte, `Outcome` = `.ok`, `.err`,
  `.unknown`, `.offline`) en octets swift-protobuf, au-dessus de `LinkClient.shared` (J11k1 T4) ; gestes humains par
  `HumanGesture.run(session:method:)` (J11l T9) ; file hors ligne `Outbox` et brouillons `Draft` (J11l T10)
  **seulement** pour `ChatSend.message_id` et `AttentionSet.client_op_id` ; liens par `DeepLinks` (J11l T11).
- Écran ou action masqué quand l'hôte n'annonce pas la capacité (`HelloAck.capabilities`).

**Tech Stack :** celle de J11l (Swift, SwiftUI, Observation, SwiftData, iOS 17 et plus, iPadOS compris,
swift-protobuf, LocalAuthentication, Secure Enclave) ; ajouts, tous du système, **disponibilité et licences vérifiées
par la tâche qui les ajoute** : QuickLook, UniformTypeIdentifiers, Swift Charts, Speech (`SpeechAnalyzer` et
`SpeechTranscriber` sous iOS 26, `SFSpeechRecognizer` avant), AVFAudio (`AVAudioEngine`, `AVAudioConverter`,
`AVSpeechSynthesizer`), WidgetKit, ActivityKit, BackgroundTasks (`BGAppRefreshTask`), UIKit
(`UIApplicationShortcutItem`). **Aucune dépendance tierce neuve.**

**Spec :** `docs/superpowers/specs/2026-12-28-j11-relay-distant-mobile-design.md`, mêmes sections que J11m (§2
objectif 11 ; §3 ; §5.5 garde 4 ; §5.10 ; §5.11 ; §5.17 ; §5.18 ; §5.20 ; §5.21 ; §5.23 ; §5.25 ; §5.28 « Socle commun »
et « Atelier et système », dont « **iPad** » ; §5.33 ; §7 ; §9 « Apps mobiles » ; §10 ligne J11n ; §11 ; §15 R5, R18,
R22, R24, R27), plus §4 « Notifications » (pas d'APNs sans compte Apple) et §14 Q2. Plan voisin :
`2026-12-28-j11m-android-atelier.md` (écarts 1 à 9, table d'écrans, vecteurs).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone en lecture
`/tmp/claude-0/-home-user-nyris/3a01bde6-499f-510e-8503-14e130a67d4a/scratchpad/refs/orca` : celles de J11m (parcours
de `mobile/app/h/[hostId]/*`, règle de modifiabilité de `mobile/src/files/preview/mobile-file-preview-editability.ts`,
24 caractères de `mobile/src/host-update-notice/toast-host-name.ts`) ; pour l'iPad, seuils de
`mobile/src/layout/responsive-layout-metrics.ts` (`WIDE_LAYOUT_MIN_WIDTH = 700`, `TABLET_LAYOUT_MIN_SHORT_SIDE = 600`)
et parcours de `mobile/src/layout/side-rail.tsx`. T3Code d'après le texte de `docs/features.md` (l. 662–666, 669–671,
674, 679, 684–686).

**Écarts du plan avec la spec :**
- **Écarts 1 à 9 de J11m, repris sans changement** (envoi par `HostTransfer { write }` en morceaux de 1 Mio, texte seul
  par `FileWrite` sans `ssh.v1` ; aperçu de 50 Mio et téléchargement de 2 Gio par `HostTransfer { read }`, 10 Mio par
  `FileRead { raw }` sans `ssh.v1` ; commandes de projet par le fichier du dépôt et `HookTrust` ; « Poursuivre sur » par
  l'hôte source, masqué sans `federation.v1` ; dictée par l'ordinateur masquée après `speech_unavailable` ; écran
  verrouillé générique ; CLI d'agents selon J6 réécrit ; « Cloner vers » = `ProjectClone` ; crédit Codex jamais en
  file).
10. Ruling: **EPUB et formats que Quick Look ne lit pas : « Ouvrir avec… » (feuille de partage du système, vers Livres
    ou une autre app) au lieu de l'aperçu ; CSV et Markdown rendus par l'app, comme sous Android** — pourquoi : Quick
    Look ne lit pas l'EPUB ; même rendu des deux apps — coût si faux : un toucher de plus pour un EPUB.
11. Ruling: **une seule Live Activity « Agents au travail » (jusqu'à 4 agents nommés et le compte des autres), démarrée
    par l'app au premier agent au travail, mise à jour au premier plan et pendant le temps d'arrière-plan accordé,
    finie quand plus aucun agent ne travaille ou après 8 h ; aucune mise à jour à distance (pas d'APNs)** — pourquoi :
    la spec dit « Live Activity démarrée par l'app pour les agents au travail » ; ActivityKit borne le nombre
    d'activités simultanées par app ; une activité par agent épuiserait la borne — coût si faux : moins de détail par
    agent que sous Android (une Live Update par agent).
12. Ruling: **l'extension de partage n'ouvre aucun lien : elle lit l'instantané de l'App Group (machines, projets,
    agents), écrit le brouillon et ses pièces jointes dans l'App Group (`Drafts/<uuid>/`) et dit « Brouillon enregistré.
    Ouvrez Nyris pour le relire et l'envoyer. » ; l'app l'importe à son prochain passage au premier plan ; si la
    signature gratuite refuse la seconde extension (R27), la feuille de partage est absente et l'aide le dit** —
    pourquoi : une extension a peu de mémoire et de temps et n'a pas la clé de lien ; R27 — coût si faux : un passage
    par l'app pour finir le brouillon.
13. Ruling: **⌘. interrompt selon la session : chat → `ChatInterrupt` (J7a) ; terminal d'un agent → Échap (`\u{1b}`) par
    `TerminalInput` ; terminal sans agent → Ctrl-C (`\u{03}`)** — pourquoi : Claude Code et Codex s'interrompent à
    Échap ; un shell à Ctrl-C ; la spec dit « ⌘. interrompre » sans le détail — coût si faux : un ⌘. à retaper par la
    rangée de touches.
14. Ruling: **la disposition iPad à trois colonnes s'applique en classe de taille horizontale `regular` ; en `compact`
    (Split View étroit, Slide Over), l'app reprend la pile de l'iPhone** — pourquoi : `NavigationSplitView` replie déjà
    ses colonnes ; seuil d'Orca (700 points) rendu par la classe de taille — coût si faux : aucun.

## Numéros

**Aucun numéro ajouté.** Table du §10 et règles : celles recopiées dans J11m (section « Numéros »), identiques ;
requêtes consommées : les mêmes que J11m (`Request` 268, 270, 282, 283, 284, 286, 287, 294, 295, 299, 305, 311,
champ 319 ; `Response` 134, 136, 139, 140, 141 ; `Event` 48, 49, 51 ; et celles de J3 à J10 listées par J11m), plus
`ChatInterrupt` (J7a) pour ⌘. et `TerminalInput` (J0). Un manque de contrat ne se comble jamais ici : amendement au plan
propriétaire de la capacité, avant l'étiquette suivante.

## Lignes de `docs/features.md` (numéros de `main`)

Lignes partagées avec J11m : `[~]` « iOS (J11n) ; Android : J11m » au premier fusionné, `[x]` au second. Propres à
J11n : 654 et 679.

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 242 PR entre machines, vues par appareil | T3, T5 | T13 |
| 563 commandes rapides vers le mobile | T7 | T13 |
| 609 liens d'invite | T9 | T13 |
| 633 fichiers | T1 (binaire selon l'écart 1) | T13 |
| 634 git | T2 | T13 |
| 635 revue et vérifications | T3 | T13 |
| 636 nouvel espace | T4 | T13 |
| 637 Tâches | T5 | T13 |
| 638 confier un espace | T6 (lancer : J11l) | T13 |
| 639 historique et reprise | T6 | T13 |
| 640 lanceur de commandes rapides | T7 | T13 |
| 641 comptes et crédits Codex | T8 | T13 |
| 643 serveurs MCP | T9 | T13 |
| 647 dictée (iOS 26 sur l'appareil) | T10 | T13 |
| 648 audio | T10 (capture PCM pour l'hôte ; bidirectionnel : non construit) | T13 `[~]` |
| 650 mises à jour depuis le téléphone | T9 (démons gérés) ; CLI d'agents selon J6 ; app de bureau → J14 | T13 `[~]` |
| 654 iPad | T13 | T13 `[x]` |
| 662 Live Activities | T11 (locales ; à distance : §14 Q2) | T13 `[~]` « locales sans APNs » ou `[x]` si l'Android est fusionné et Q2 tranchée |
| 663 widgets | T11 | T13 |
| 664 lecture à voix haute | T10 | T13 |
| 665 feuille de partage | T11 (sous réserve de R27) | T13 |
| 666 raccourcis | T11 | T13 |
| 669 revue native | T3 | T13 |
| 670 PR | T3 | T13 |
| 671 tickets | T5 | T13 |
| 674 usage et alertes | T8 | T13 |
| 677 pastille de pression | T9 | T13 |
| 679 iPad, palette au clavier | T13 | T13 `[x]` |
| 681 transcription sur l'appareil (SpeechTranscriber) | T10 | T13 |
| 684 trier depuis le téléphone | T5 | T13 |
| 685 liens profonds | T9 | T13 |
| 686 aperçus | T1 (EPUB par « Ouvrir avec… », écart 10) | T13 |

## Écrans et textes

**Ceux de J11m**, section « Écrans et textes de l'atelier », sans écart. Équivalents iOS : « Ouvrir avec… » = feuille de
partage du système ; « Télécharger sur le téléphone » = `fileExporter` (app Fichiers) ; « Envoyer un fichier ici » =
`fileImporter` ; « Confirmer avec Face ID » ou « Touch ID » selon l'appareil ; Live Activity : « <n> agents au travail »,
« <agent> · <espace> » (déverrouillé), version générique sur l'écran verrouillé (écart 6). iPad : palette « Rechercher
une machine, un espace, un agent ou une action » ; raccourcis (titres montrés quand ⌘ est maintenu) : « Palette (⌘K) »,
« Machine 1 à 9 (⌘1 à ⌘9) », « Nouvel agent (⌘N) », « Envoyer (⌘↩) », « Interrompre (⌘.) ».

## Fusion des fichiers partagés

| Fichier | J11n ajoute | J11m ajoute |
|---|---|---|
| `crates/nyris-daemon/tests/mobile_goldens.rs` et `proto/goldens/mobile/*.json` (J11k1 T5), branche `j11mn-goldens` | rien (consomme) ; la fait si J11n démarre le premier | toute la branche |
| `docs/features.md` (dépôt principal) | lignes partagées (symétrique de J11m), l. 654, 679 | lignes partagées |
| `prompt_links.json` (source : `crates/nyris-runtime/tests/prompt_links.json`, J11e T12) | copie identique dans `NyrisTests/Resources/` | copie identique dans `app/src/test/resources/` |
| `triage_vectors.json` | copie identique | source (J11m T5) |

## Carte du parallélisme

Un agent lourd pour ce dépôt, tâches en série : **1 → … → 13**. Construction et simulateur en CI (runner macOS) ; le
Mac du propriétaire ne construit l'app iOS que pour l'essai à la main (spec §3).

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `core.lock`, `Nyris/Atelier/Files/` |
| 2 | atelier | 2–9 | `Nyris/Atelier/*`, `Nyris/Store/SavedView.swift`, `Nyris/Links/`, `Nyris/Hosts/`, `Nyris/Chat/`, `Nyris/Terminal/` (J11l) |
| 3 | système | 10, 11 | `Nyris/System/*`, `Shared/*`, `NyrisWidgets/`, `NyrisShare/`, `project.yml`, `Info.plist`, autorisations (App Group) |
| 4 | seule | 12, 13 | `NyrisUITests/*`, `Nyris/Layout/*`, notices, dépôt principal `j11n-features` |

## Global Constraints

Les contraintes de J11m (sections « Contrat et portées », « Atelier et système », « Interface », « Sécurité »),
citations de la spec comprises, valent ici sans changement. En plus, pour iOS, mot pour mot :
- « **Widgets** (l. 663). Ruling: […] iOS : widgets WidgetKit qui montrent le dernier instantané écrit par l'app (au
  premier plan, et par une tâche `BGAppRefreshTask` qui ouvre le lien quelques secondes quand iOS l'accorde) ».
- « **Live Activities et Live Updates** (l. 662). Ruling: […] iOS : Live Activity démarrée par l'app pour les agents au
  travail, mise à jour tant que l'app tourne ou reçoit du temps d'arrière-plan, terminée quand l'agent finit ou après
  8 h ; mises à jour à distance seulement avec APNs ».
- « **Dictée** […] iOS `SpeechAnalyzer` sous iOS 26, `SFSpeechRecognizer` hors ligne avant » ; « **Lecture à voix
  haute** […] `AVSpeechSynthesizer`, le mot lu surligné (rappels de plage du système). »
- « **iPad** (l. 654, 679, J11n) : disposition `NavigationSplitView` à trois colonnes (machines, espaces, session) ;
  clavier matériel : palette ⌘K, ⌘1 à ⌘9 pour les machines, ⌘N nouvel agent, ⌘↩ envoyer, ⌘. interrompre, liste des
  raccourcis à ⌘ maintenu. »
- R27 : « la feuille de partage est une seconde extension, abandonnée sous un compte gratuit si la limite de 10 App ID
  par semaine l'empêche (dit dans l'aide) ; l'app se re-signe tous les 7 jours par SideStore. »
- « **Cache local** : SQLite du système (Room sous Android, SwiftData sous iOS) […] protégé par le chiffrement du
  système (iOS `completeUntilFirstUserAuthentication` […]) et caché par le Verrou » : aperçus sous
  `FileManager.default.temporaryDirectory/atelier/` et contenu de l'App Group à la même protection, vidés au Verrou
  (aperçus) ou à la lecture (brouillons partagés importés).
- Accessibilité : VoiceOver, Dynamic Type hors de la grille du terminal, cibles de 44 points, « Réduire les animations »
  (`accessibilityReduceMotion`) ; « Live Activities et widgets lisibles par VoiceOver ».

**Machine et tests**
- Porte de la plateforme : `xcodebuild test -scheme Nyris -destination 'platform=iOS Simulator,name=iPhone 16'` (et
  `name=iPad Pro 13-inch (M4)` pour la tâche 13 ; schéma et simulateurs du `project.yml` de J11l T2), en CI.
- Steps 2 et 4 de chaque tâche : `nice -n 10 xcodebuild test -scheme Nyris -destination 'platform=iOS
  Simulator,name=iPhone 16' -jobs 3 -only-testing:NyrisTests/<classes de la tâche>` (FAIL puis PASS), lancée par la CI
  sur la branche poussée (l'implémenteur pousse et lit le résultat ; aucune autre commande réseau) ; tests XCUITest de
  la tâche dans le même job. Attentes à échéance (`XCTestExpectation`, `waitForExistence(timeout:)`), jamais de
  `sleep` ; aucun simulateur laissé démarré.
- Tests de contrat : `goldens/` du kit (dont ceux de `j11mn-goldens`) rejoués contre le faux hôte `test-host` (J11a1
  T7) démarré par `LinkClient.testHostStart` (variante `testing` de `NyrisLinkKit`, J11k1 T4), par
  `GoldenContractTests` de J11l T12, dont `every_golden_has_a_test` impose un test à chaque golden neuf du kit
  (la tâche 1 y pose une liste `pendingAtelier` des goldens de l'atelier pas encore servis, vidée tâche par tâche, vide
  et retirée à la tâche 12).
- Licences : aucune dépendance tierce neuve ; aucun code GPL lu. Commits en français.

## Review Focus

1. **Un lien, un partage ou un raccourci qui envoie** : `nyris://prompt?…`, l'extension de partage, le raccourci
   « Nouvel agent » n'émettent aucun `ChatSend`, `TerminalInput`, `TerminalCreate` ni lancement d'agent ; l'extension
   n'ouvre aucun lien. → tâche 9 (`test_prompt_link_never_sends`), tâche 11 (`test_share_extension_writes_draft_only`,
   `test_shortcut_new_agent_opens_sheet`).
2. **Un fichier qui sort du bac à sable** : aperçu Quick Look d'une copie sous `temporaryDirectory/atelier/` protégée
   `completeUntilFirstUserAuthentication`, vidée au Verrou ; téléchargement par `fileExporter` seulement. → tâche 1
   (`test_preview_file_protected_and_cleared_on_lock`).
3. **Une mise à jour de démon géré sans Face ID, ou dont l'action signée diffère de l'action montrée** → tâche 9
   (`test_managed_update_needs_human_proof`).
4. **Un ticket piégé** : « Trier avec un agent » encadre le contenu « Contenu non fiable », permission par défaut. →
   tâche 5 (`test_triage_wraps_untrusted_default_permission`).
5. **L'écran verrouillé qui montre le travail** : Live Activity générique sur l'écran verrouillé, noms des widgets en
   `.privacySensitive()`. → tâche 11 (`test_live_activity_locked_content_generic`,
   `test_widget_names_privacy_sensitive`).
6. **Un raccourci clavier de l'iPad qui agit hors de son contexte** : ⌘↩ n'envoie que depuis un composer qui a le focus
   et un texte non vide ; ⌘. ne touche que la session visible ; ⌘1 à ⌘9 ne font que sélectionner. → tâche 13
   (`test_cmd_return_sends_only_focused_composer`, `test_cmd_period_targets_visible_session`).

---

### Task 1 : fichiers (arbre, recherche, Quick Look, édition gardée, envoi, téléchargement)

**Files :** Modify `core.lock` (J11l T2 : étiquette et sommes des artefacts) à l'étiquette `link-v*` qui porte les
goldens de l'atelier, l'accueil d'un espace de J11l T6 (`Nyris/Spaces/`, entrée « Fichiers ») ; Create
`Nyris/Atelier/Files/{FilesView.swift,FileEditorView.swift, FileSearchSheet.swift,CsvView.swift,MarkdownView.swift}`,
`Nyris/Atelier/Files/FilesModel.swift`, `Nyris/Atelier/Files/Preview.swift` ; Test :
`NyrisTests/Atelier/{FilesModelTests.swift,PreviewTests.swift, FilesContractTests.swift}`,
`NyrisUITests/FilesUITests.swift`.

**Interfaces :**
- Consumes : celles de J11m T1 (J9a ; `HostTransfer { read: TransferRead, write: TransferWrite }` de J11f T1 et T10,
  morceaux de 1 Mio) ; `HostSession`, Verrou (`AppLock`, J11l T3).
- Produces :
  - `@Observable final class FilesModel` : mêmes règles que `FilesViewModel` de J11m (arbre paresseux, recherche noms
    puis texte, édition si lu en entier, sans U+FFFD, hors lecture seule, ≤ 2 Mio ; `FileWrite { expected_base }` ;
    conflit « Recharger » / « Garder le mien » ; suppression confirmée ; appareil `read` sans mutation) ;
  - `enum Preview { static let previewMax = 50 << 20 ; static let downloadMax = 2 << 30 ; static let legacyMax = 10 <<
    20 ; static let chunk = 1 << 20 ; static func file(for: FileRef, session: HostSession) async throws -> PreviewItem ;
    static func clear() }` : lecture par `TransferRead` en morceaux (ou `FileRead { raw }` sans `ssh.v1`), copie sous
    `temporaryDirectory/atelier/<hôte>/<8 hex>/<nom>` avec `FileProtectionType.completeUntilFirstUserAuthentication` ;
    `QLPreviewController.canPreview` faux (EPUB) → `.openWith` (feuille de partage, écart 10) ; `csv`, `tsv`, `md` →
    vues de l'app ; `too_large` → message ;
  - envoi par `fileImporter` (`TransferWrite` en morceaux de 1 Mio, ≤ 2 Gio ; sans `ssh.v1`, texte ≤ 2 Mio par
    `FileWrite { create_only }`) ; téléchargement par `fileExporter` (fichier temporaire rempli par morceaux de
    `TransferRead`, progression et « Annuler »).
- [ ] **Step 0 :** si `j11mn-goldens` n'est pas encore étiquetée, faire la branche comme J11m T1 Step 0 (J11m la
  consommera) ; sinon pointer l'étiquette. Relever les noms du contrat consommé ; écarts écrits dans J11m et ce plan.
- [ ] **Step 1 : tests rouges** : `FilesModelTests` : `test_tree_lazy_dirs_first`, `test_edit_allowed_only_when_whole`,
  `test_save_conflict_keeps_both`, `test_delete_needs_confirmation`, `test_read_scope_hides_mutations`,
  `test_upload_chunks_1mib_by_transfer_write`, `test_upload_text_only_without_ssh_v1`, `test_download_streams_chunks` ;
  `PreviewTests` : `test_preview_file_protected_and_cleared_on_lock` (attribut de protection lu sur le fichier ;
  Verrou → dossier vide), `test_preview_cap_50_mib_legacy_10`, `test_epub_goes_to_open_with`,
  `test_csv_md_rendered_in_app` ; `FilesContractTests` : `test_files_against_test_host` ; `FilesUITests` :
  `test_files_actions`.
- [ ] **Step 2 :** `nice -n 10 xcodebuild test … -only-testing:NyrisTests/FilesModelTests
  -only-testing:NyrisTests/PreviewTests -only-testing:NyrisTests/FilesContractTests` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; job CI vert (XCUITest compris).
- [ ] **Step 5 :** commit « ios : fichiers, Quick Look, édition gardée, envoi et téléchargement ».

### Task 2 : git (changements, indexer, désindexer, committer, commits de la branche)

**Files :** Create `Nyris/Atelier/Git/{GitView.swift,CommitSheet.swift,BranchCommitsView.swift}`,
`Nyris/Atelier/Git/GitModel.swift` ; Test : `GitModelTests.swift`, `GitContractTests.swift`, `GitUITests.swift`.

**Interfaces :**
- Consumes : celles de J11m T2 (`GitWatch`, `GitStatusGet`, `GitStage { unstage }`, `GitCommit`, `GitGraphOpen`,
  `GitGraphRows`, `GitCommitGet`, `GitChanged`).
- Produces : `@Observable final class GitModel`, mêmes règles que `GitViewModel` de J11m (relecture unique par rafale
  de `GitChanged`, bouton « Committer » inactif sans message ou sans fichier indexé, commits de la branche par 50, rien
  en file).
- [ ] **Step 1 : tests rouges** : `test_stage_unstage_roundtrip`, `test_commit_disabled_without_message_or_staged`,
  `test_git_changed_refreshes_once`, `test_branch_commits_paged`, `test_offline_commit_unknown_not_resent`,
  `test_git_against_test_host`, UI `test_git_screen_states`.
- [ ] **Step 2 :** `… -only-testing:NyrisTests/GitModelTests -only-testing:NyrisTests/GitContractTests` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : git, indexer, committer, commits de la branche ».

### Task 3 : revue et PR (diff natif, sélection de lignes, notes, commentaires ; PR, vérifications, fusion)

**Files :** Create `Nyris/Atelier/Review/{DiffView.swift,NoteSheet.swift,PrListView.swift,PrView.swift,
ChecksView.swift}`, `Nyris/Atelier/Review/{ReviewModel.swift,PrModel.swift}`, `Nyris/Store/SavedView.swift`
(`@Model final class SavedView { id, kind, name, filters }`) ; Test : `ReviewModelTests.swift`, `PrModelTests.swift`,
`SavedViewsTests.swift`, `ReviewContractTests.swift`, `PrUITests.swift`.

**Interfaces :**
- Consumes : celles de J11m T3 (J5b, J5d ; machines de J11l T5).
- Produces : `ReviewModel`, `PrModel`, `SavedViews` aux règles de J11m T3 (sélection de lignes par glisser après appui
  long, PR de toutes les machines regroupées par `ForgeRef`, fusion confirmée avec `expected_head`, journal des
  vérifications à 400 lignes, vues jamais envoyées) ; diff en `LazyVStack` de lignes, police du terminal.
- [ ] **Step 1 : tests rouges** : `test_line_selection_to_note`, `test_context_expand`, `test_prs_grouped_across_hosts`,
  `test_merge_confirms_with_expected_head`, `test_checks_states_and_log`, `test_pr_views_local_only`,
  `test_read_scope_hides_actions`, `test_review_against_test_host`, UI `test_pr_screen_actions`.
- [ ] **Step 2 :** `… -only-testing:NyrisTests/ReviewModelTests -only-testing:NyrisTests/PrModelTests
  -only-testing:NyrisTests/SavedViewsTests -only-testing:NyrisTests/ReviewContractTests` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : revue native, notes, PR de toutes les machines, vérifications, fusion ».

### Task 4 : nouvel espace (modes, machine, « Automatique », « Mettre en place sur… ») et « Ajouter un projet »

**Files :** Create `Nyris/Atelier/Create/{NewWorkspaceSheet.swift,AddProjectSheet.swift,HostPicker.swift}`,
`Nyris/Atelier/Create/{NewWorkspaceModel.swift,AutoPlacement.swift}` ; Test : `NewWorkspaceModelTests.swift`,
`AutoPlacementTests.swift`, `CreateContractTests.swift`.

**Interfaces :**
- Consumes : celles de J11m T4 (J3, J5d, J10e ; `project_setup_create` 284 vers le bureau qui tient les
  emplacements ; `host_pressure_watch` 283, `host_pressure_changed` 48 ; opérations longues).
- Produces : `NewWorkspaceModel` et `enum AutoPlacement { static func score(_ p: HostPressure) -> Double ; static
  func pick(_ c: [Candidate]) -> String? }`, portage de `pick_auto` de J11e T5 comme J11m T4 (score = plus grand de
  `load_per_core / 1.5` et `mem_used / mem_total / 0.9` ; égalité ou pression inconnue → `local` ; aucun candidat →
  `nil`) ; `AddProjectSheet` (dossier existant, cloner sur la machine, créer).
- [ ] **Step 1 : tests rouges** : `test_run_on_lists_hosts_with_checkout`, `test_pick_lowest_pressure`,
  `test_tie_goes_local`, `test_skips_offline_or_without_checkout` (mêmes cas que J11e T5),
  `test_auto_disabled_without_candidates`, `test_setup_on_uses_project_setup_create`,
  `test_trackers_modes_hidden_without_cap`, `test_add_project_three_ways`, `test_create_progress_followed`,
  `test_create_against_test_host`.
- [ ] **Step 2 :** `… -only-testing:NyrisTests/NewWorkspaceModelTests -only-testing:NyrisTests/AutoPlacementTests
  -only-testing:NyrisTests/CreateContractTests` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : nouvel espace, choix de machine, ajout de projet ».

### Task 5 : Tâches (sources, filtres, détail, édition, vues par appareil, « Cloner vers », « Trier avec un agent »)

**Files :** Create `Nyris/Atelier/Tasks/{TasksView.swift,TaskDetailView.swift,TriageSheet.swift}`,
`Nyris/Atelier/Tasks/{TasksModel.swift,Triage.swift}` ; Modify `Nyris/Store/SavedView.swift` (sorte `tasks`) ;
Test : `TasksModelTests.swift`, `TriageTests.swift`, `TasksContractTests.swift`, `TasksUITests.swift`.

**Interfaces :**
- Consumes : celles de J11m T5 (J10d, J10e, `ProjectClone`, feuille de la tâche 4, `TerminalCreate.agent`, encadré
  « Contenu non fiable » de J8).
- Produces : `TasksModel` ; `enum Triage { static func prompt(_ items: [TaskItem]) -> String }` (même consigne et même
  encadré que J11m, octet pour octet : test croisé sur un vecteur partagé `triage_vectors.json` copié de J11m) ;
  lancement `PERMISSION_DEFAULT`.
- [ ] **Step 1 : tests rouges** : `test_filters_and_sources`, `test_edit_state_assignees_labels`,
  `test_task_views_local_only`, `test_start_workspace_prefilled`, `test_clone_to_uses_project_clone_on_host`,
  `test_triage_wraps_untrusted_default_permission`, `test_triage_vectors_match_android`, `test_tasks_hidden_without_cap`,
  `test_tasks_against_test_host` (goldens J10 absents → `XCTSkip`, dit dans le rapport), UI `test_tasks_filters`.
- [ ] **Step 2 :** `… -only-testing:NyrisTests/TasksModelTests -only-testing:NyrisTests/TriageTests
  -only-testing:NyrisTests/TasksContractTests` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : Tâches, vues du téléphone, cloner vers, tri par un agent ».

### Task 6 : historique, reprendre, passer à un autre agent, confier l'espace, poursuivre sur une machine

**Files :** Create `Nyris/Atelier/History/{HistoryView.swift,HandoffSheet.swift,ContinueOnSheet.swift}`,
`Nyris/Atelier/History/{HistoryModel.swift,ContinueOn.swift}` ; Test : `HistoryModelTests.swift`,
`ContinueOnTests.swift`, `HistoryContractTests.swift`.

**Interfaces :**
- Consumes : celles de J11m T6 (J6e, J7f, J6b, `HumanGesture` de J11l T9, 311, 299, 305, 270, `federation.v1`).
- Produces : `HistoryModel` ; `actor ContinueOn` (sur `Sessions`, J11l T5) `{ func targets(source:) -> [HostID] ; func
  run(source:target:agent:sessionID:) async throws }` (export → transfert → import, écart 4) ; « Confier l'espace »
  avec « Objectif » obligatoire ; accès complet → Face ID avec l'action en clair.
- [ ] **Step 1 : tests rouges** : `test_resume_opens_tab`, `test_handoff_switches_agent`, `test_confier_requires_goal`,
  `test_confier_full_access_needs_human_proof`, `test_continue_on_targets_from_source_registry`,
  `test_continue_on_three_steps_in_order`, `test_continue_on_hidden_without_federation`,
  `test_history_against_test_host`, `test_continue_on_against_test_host` (`XCTSkip` sans goldens de J11h).
- [ ] **Step 2 :** `… -only-testing:NyrisTests/HistoryModelTests -only-testing:NyrisTests/ContinueOnTests
  -only-testing:NyrisTests/HistoryContractTests` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : historique, reprise, confier l'espace, poursuivre sur une machine ».

### Task 7 : commandes rapides (lanceur, ajout, édition, suppression, portée)

**Files :** Create `Nyris/Atelier/Quick/{QuickCommandsSheet.swift,QuickCommandEditor.swift}`,
`Nyris/Atelier/Quick/QuickCommandsModel.swift` ; Modify `Nyris/Terminal/` (J11l T9) et `Nyris/Chat/ComposerView.swift`
(J11l T9) (bouton « Commandes rapides ») ; Test : `QuickCommandsModelTests.swift`, `QuickContractTests.swift`.

**Interfaces :**
- Consumes : celles de J11m T7 (286, 141, 287, 49 ; `ProjectSettings.commands`, `HookTrust` ; `TerminalInput` ;
  `Draft`).
- Produces : `QuickCommandsModel`, mêmes règles que J11m T7 (machine du terminal courant ; terminal jamais en file ;
  invite d'agent dans le composer, jamais envoyée ; 200 au plus ; masqué pour `read` et sans `hosts.v1`).
- [ ] **Step 1 : tests rouges** : `test_quick_list_from_current_host`, `test_quick_terminal_with_and_without_enter`,
  `test_quick_terminal_never_queued`, `test_quick_agent_fills_composer_not_sent`, `test_quick_changed_refreshes`,
  `test_quick_project_scope_trusted_only`, `test_quick_project_edit_opens_file`, `test_quick_hidden_for_read_scope`,
  `test_quick_cap_200`, `test_quick_against_test_host`.
- [ ] **Step 2 :** `… -only-testing:NyrisTests/QuickCommandsModelTests -only-testing:NyrisTests/QuickContractTests` →
  FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : commandes rapides synchronisées ».

### Task 8 : comptes et usage (compte actif, fenêtres, décomptes, crédits Codex, coût par jour, alerte du composer)

**Files :** Create `Nyris/Atelier/Accounts/{AccountsView.swift,UsageChart.swift}`,
`Nyris/Atelier/Accounts/{AccountsModel.swift,UsageWarning.swift}` ; Modify `Nyris/Chat/ComposerView.swift` (J11l T9) ;
Test : `AccountsModelTests.swift`, `UsageWarningTests.swift`, `AccountsContractTests.swift`.

**Interfaces :**
- Consumes : celles de J11m T8 (J6d, `agent.usage.v1`).
- Produces : `AccountsModel` ; `enum UsageWarning { static func of(_ windows: [UsageWindow]) -> Warning? }` (> 80 % →
  `.warn(pct)`, ≥ 100 % → `.full`) ; graphique « Coût par jour » par Swift Charts (`BarMark`, 30 jours) avec
  `accessibilityChartDescriptor` (résumé lu par VoiceOver) ; crédit Codex selon l'écart 9.
- [ ] **Step 1 : tests rouges** : `test_switch_account_set_default`, `test_reset_countdown_text`,
  `test_codex_credit_never_queued_button_disabled`, `test_codex_credit_unknown_rereads_accounts`,
  `test_usage_warning_thresholds`, `test_usage_chart_points`, `test_usage_chart_accessibility_summary`,
  `test_pooled_limits_dedup_accounts`, `test_accounts_against_test_host`.
- [ ] **Step 2 :** `… -only-testing:NyrisTests/AccountsModelTests -only-testing:NyrisTests/UsageWarningTests
  -only-testing:NyrisTests/AccountsContractTests` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : comptes, usage, crédits Codex, alerte du composer ».

### Task 9 : MCP, machine (pression, version, démon géré, invites SSH), liens d'invite et profonds

**Files :** Create `Nyris/Atelier/MCP/McpView.swift`, `Nyris/Atelier/Machine/{MachineView.swift,SshPromptSheet.swift}`,
`Nyris/Atelier/MCP/McpModel.swift`, `Nyris/Atelier/Machine/MachineModel.swift`, `Nyris/Links/PromptLinks.swift`,
`NyrisTests/Resources/prompt_links.json` (copie de J11m) ; Modify `Nyris/Links/DeepLinks.swift` (J11l T11 : forme
`nyris://h/<host>/a/<activité>`, `nyris://h/<host>/w/<espace>` ; ce plan ajoute `nyris://prompt?…`, `nyris://h/<host>`,
`nyris://h/<host>/pr/<project_id>/<n>`, `nyris://agents?filter=needs`), `Nyris/Hosts/` (J11l T5 : pastille de pression
dans la liste des machines, report de J11l écart 4) ; Test : `McpModelTests.swift`, `MachineModelTests.swift`,
`PromptLinksTests.swift`, `DeepLinksAtelierTests.swift`, `MachineContractTests.swift`.

**Interfaces :**
- Consumes : celles de J11m T9 (J8d ; `HostPressureWatch { on }`, `HostPressure.loaded`, 48, `Status` ; 270 ;
  `ManagedServerAction { host_id, MANAGED_ACTION_UPDATE }` 295, `SshPrompt` 51, `SshPromptAnswer { prompt_id, answer,
  cancel }` 294 ; 268, 319 ; `HumanGesture` de J11l T9 ; `LinkClient.humanMessage` (J11k1 T4 : octets du message
  humain de R2, signés par la clé humaine du Secure Enclave) ; `Draft`, `DeepLinks`).
- Produces : `McpModel`, `MachineModel` (pression tant que la vue est visible : `.task` annulée à la disparition ;
  « Mettre à jour » vers le démon qui gère l'hôte, par Face ID sur les octets exacts de `method`) ;
  `enum PromptLinks { static let textMax = 16 * 1024 ; static func parse(_ url: String) -> Result<PromptLink,
  PromptLinkError> }` (portage de `runtime/prompt_link.rs` de J11e T12, mêmes règles, mêmes champs dont `workspace`, et mêmes vecteurs que J11m T9) ;
  liens profonds de J11m T9.
- [ ] **Step 1 : tests rouges** : `test_mcp_check_and_enable`, `test_mcp_hidden_without_cap`,
  `test_pressure_subscribed_while_visible`, `test_managed_update_needs_human_proof`,
  `test_ssh_prompt_answer_not_stored`, `test_prompt_link_never_sends`, `test_prompt_link_parse_limits`,
  `test_prompt_link_vectors` (SHA-256 du fichier égal à celui de l'étiquette), `test_deep_links_route`,
  `test_machine_against_test_host`.
- [ ] **Step 2 :** `… -only-testing:NyrisTests/McpModelTests -only-testing:NyrisTests/MachineModelTests
  -only-testing:NyrisTests/PromptLinksTests -only-testing:NyrisTests/DeepLinksAtelierTests
  -only-testing:NyrisTests/MachineContractTests` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : MCP, machine et mise à jour par Face ID, liens d'invite et profonds ».

### Task 10 : dictée (Speech sur l'appareil, par l'ordinateur) et lecture à voix haute (`AVSpeechSynthesizer`)

**Files :** Create `Nyris/System/Voice/{DictationPill.swift,OnDeviceDictation.swift,HostDictation.swift,Pcm16k.swift,
ReadAloud.swift}`, `Nyris/System/Voice/VoiceModel.swift` ; Modify `Nyris/Chat/{ComposerView,ChatView}.swift` (J11l T9 :
pastille, « Lire à voix haute »), les réglages « Voix » de J11l T11, `Info.plist` (`NSMicrophoneUsageDescription`,
`NSSpeechRecognitionUsageDescription`, textes français) ; Test : `Pcm16kTests.swift`, `HostDictationTests.swift`,
`OnDeviceDictationTests.swift`, `ReadAloudTests.swift`, `DictationUITests.swift`.

**Interfaces :**
- Consumes : iOS 26 : `SpeechAnalyzer`, `SpeechTranscriber` (modèle sur l'appareil, `AssetInventory` pour la langue) ;
  iOS 17 à 25 : `SFSpeechRecognizer` avec `requiresOnDeviceRecognition = true` quand `supportsOnDeviceRecognition` ;
  `AVAudioEngine`, `AVAudioConverter` ; `SpeechTranscribe { pcm, language }` (282) → `Transcript { text, language }`
  (139) (J11d T1), `speech_unavailable` ; `AVSpeechSynthesizer`,
  `AVSpeechSynthesizerDelegate.speechSynthesizer(_:willSpeakRangeOfSpeechString:utterance:)`.
- Produces :
  - `DictationPill` : appui long pour parler, relâcher pour insérer ; jamais d'envoi ; annonce VoiceOver
    (`AccessibilityNotification.Announcement`) ;
  - `OnDeviceDictation` : moteur choisi par `#available(iOS 26, *)` ; sans reconnaissance sur l'appareil, « Par
    l'ordinateur » proposé si l'hôte le permet ;
  - `enum Pcm16k { static let rate = 16_000 ; static let maxSeconds = 60 ; static let maxBytes = 1_920_000 }` ;
    `HostDictation` : conversion en Int16 mono 16 kHz, arrêt à 60 s, un seul `speech_transcribe` ; écart 5 ; aucun
    fichier audio écrit ;
  - `ReadAloud` : surlignage de la plage rendue par le délégué ; « Arrêter la lecture » ; session audio `.playback`
    rendue à la fin ; « Réduire les animations » respecté.
- [ ] **Step 1 : tests rouges** : `test_pcm_cap_60s_1_92mb`, `test_pcm_converter_16k_mono_int16` (48 kHz stéréo
  float en entrée → 16 kHz mono Int16, durée gardée à 1 % près), `test_host_dictation_single_request`,
  `test_speech_unavailable_hides_host_option`, `test_dictation_inserts_never_sends`,
  `test_on_device_engine_by_os_version`, `test_read_aloud_highlights_ranges`, `test_read_aloud_stops`, UI
  `test_dictation_pill_long_press`.
- [ ] **Step 2 :** `… -only-testing:NyrisTests/Pcm16kTests -only-testing:NyrisTests/HostDictationTests
  -only-testing:NyrisTests/OnDeviceDictationTests -only-testing:NyrisTests/ReadAloudTests` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « ios : dictée sur l'appareil et par l'ordinateur, lecture à voix haute ».

### Task 11 : extension de partage, raccourcis, widgets WidgetKit, Live Activity (ActivityKit, locale)

**Files :** Create `Shared/{WidgetSnapshot.swift,ShareDraft.swift,LiveAgentsAttributes.swift}`,
`NyrisWidgets/{NyrisWidgetsBundle.swift,NeedsYouWidget.swift,UsageWidget.swift,LiveAgentsActivity.swift}`,
`NyrisShare/{ShareViewController.swift,ShareDraftForm.swift}`, `Nyris/System/Shortcuts/Shortcuts.swift`,
`Nyris/System/Widgets/{SnapshotWriter.swift,BackgroundRefresh.swift}`, `Nyris/System/Live/LiveAgents.swift` ; Modify
`project.yml` (J11l T2 : cibles `NyrisWidgets` et `NyrisShare`, App Group `group.io.nyris.ios`), `Info.plist`
(`NSSupportsLiveActivities`, `UIApplicationShortcutItems` statiques, `BGTaskSchedulerPermittedIdentifiers`,
`UIBackgroundModes` `fetch`), l'aide de J11l (texte R27) ; Test : `ShareDraftTests.swift`, `ShortcutsTests.swift`,
`WidgetSnapshotTests.swift`, `LiveAgentsTests.swift`, `BackgroundRefreshTests.swift`, `SystemUITests.swift`.

**Interfaces :**
- Consumes : décision de `docs/sidestore.md` (J11l T1, R27 : table « Constat → Décision pour J11n ») ; `Draft`, cache
  SwiftData des machines, projets et agents (`HostRecord`, `RecentItem`, J11l T10) ; état des agents par le lien (J11l
  T7) ; `HostSession` ; `WidgetCenter.shared.reloadAllTimelines()` ;
  `Activity<LiveAgentsAttributes>.request(attributes:content:pushType: nil)`, `update`, `end` ;
  `BGTaskScheduler`.
- Produces :
  - `struct WidgetSnapshot: Codable { needsYou: Int ; working: Int ; rows: [Row] /* 5 au plus, « <agent> · <espace> »
    */ ; usage: [UsageRow] ; at: Date }` écrit dans l'App Group (protection `completeUntilFirstUserAuthentication`) au
    premier plan à chaque changement d'agents (au plus une fois par 5 s) et par `BackgroundRefresh` ;
  - `BackgroundRefresh` : identifiant `io.nyris.ios.refresh` ; ouvre le lien 10 s au plus, lit l'état des agents
    et l'usage, écrit l'instantané, recharge les widgets, se reprogramme (`earliestBeginDate` 15 min) ; aucun envoi ;
  - widgets « Besoin de vous » et « Usage des abonnements » (`systemSmall`, `systemMedium`, `accessoryRectangular`) ;
    noms d'agents et d'espaces en `.privacySensitive()` ; clic → lien profond ; heure de l'instantané affichée
    (« il y a 12 min ») ;
  - `LiveAgents` : écart 11 ; `LiveAgentsAttributes.ContentState { working: Int ; needsYou: Int ; rows: [Row] }` ;
    contenu de l'écran verrouillé générique (« <n> agents au travail »), détail dans l'app seulement ; `staleDate` à
    15 min de la dernière mise à jour ; fin à 8 h ;
  - `NyrisShare` : écart 12 ; `struct ShareDraft: Codable { id ; hostID? ; projectID? ; agent? ; text ; attachments:
    [String] /* chemins relatifs à l'App Group */ }` ; l'app importe les brouillons au passage au premier plan
    (`SharedDraftImporter.importAll()`, vers `Draft` de J11l T10), puis efface leurs fichiers ; Verrou actif → l'import attend la biométrie ;
  - `Shortcuts` : « Besoin de vous », « Nouvel agent » (statiques), « Dernier espace » (dynamique,
    `UIApplication.shared.shortcutItems`), traités au lancement (`connectionOptions.shortcutItem`) et en cours de vie
    (`windowScene(_:performActionFor:)`).
- [ ] **Step 0 : décision R27.** Lire la ligne remplie par le propriétaire dans `docs/sidestore.md` (J11l T1) et
  l'appliquer avant le code : tout marche → les deux extensions ; partage refusé → pas de `NyrisShare`, phrase d'aide de
  J11l ; App Group refusé → widgets sans données (« Ouvrez Nyris pour mettre à jour »), Live Activity par l'app
  seulement ; extension refusée → ni widgets ni Live Activity sous SideStore, l. 662, 663, 665 laissées `[~]` avec ce
  renvoi (tâche 13). Ligne absente → s'arrêter et demander.
- [ ] **Step 1 : tests rouges** : `test_share_extension_writes_draft_only` (texte, image, deux fichiers → un
  `ShareDraft`, aucun `LinkClient` ni `HostSession` créé dans l'extension) ; `test_shared_draft_imported_never_sent` ;
  `test_shared_draft_waits_for_unlock` ; `test_shortcut_new_agent_opens_sheet` ; `test_shortcut_last_workspace_updated` ;
  `test_widget_snapshot_written_throttled_5s` ; `test_widget_names_privacy_sensitive` ;
  `test_background_refresh_bounded_10s_no_send` ; `test_live_activity_starts_updates_ends` (premier agent au travail →
  `request` ; dernier fini → `end`) ; `test_live_activity_ends_after_8h` ; `test_live_activity_locked_content_generic` ;
  UI `test_widgets_voiceover_labels`.
- [ ] **Step 2 :** `… -only-testing:NyrisTests/ShareDraftTests -only-testing:NyrisTests/ShortcutsTests
  -only-testing:NyrisTests/WidgetSnapshotTests -only-testing:NyrisTests/LiveAgentsTests
  -only-testing:NyrisTests/BackgroundRefreshTests` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte (les trois cibles se construisent).
- [ ] **Step 5 :** commit « ios : partage en brouillon, raccourcis, widgets, Live Activity locale ».

### Task 12 : accessibilité, masquage par capacité, bout en bout sur iPhone

**Files :** Create `NyrisUITests/{AtelierEndToEndUITests.swift,AtelierAccessibilityUITests.swift}`,
`NyrisTests/Atelier/CapabilitiesTests.swift` ; Modify `NyrisTests/Contract/GoldenContractTests.swift` (J11l T12 :
`pendingAtelier` vide et retirée) et `scripts/e2e-host.sh` (J11l T12 : scénario de l'atelier), les vues de l'atelier
(libellés, `accessibilityAction` personnalisées, `accessibilityChartDescriptor`).

**Interfaces :**
- Consumes : tout ce qui précède ; démon de l'étiquette lancé par `scripts/e2e-host.sh` du job `e2e` (macOS) de J11l
  T12 (binaires macOS du démon pris au kit ; si la publication n'en porte pas, J11k1 T5 `daemon-bin` ne livrant que
  Linux, le job les construit depuis le dépôt principal à l'étiquette, `nice -n 10 cargo build -j 3 --release -p
  nyris-daemon -p nyris-pty-host`) ; faux hôte (`GoldenContractTests`, J11l T12) ; faux `ssh` de J11f ;
  `XCUIApplication.performAccessibilityAudit()` (Xcode 15 et plus).
- Produces : le scénario du « Livré » sur iPhone.
- [ ] **Step 1 : accessibilité** (§7) : chaque contrôle nommé ; diff lu ligne à ligne ; graphique résumé ; glisser
  doublé d'actions personnalisées ; cibles de 44 points ; Dynamic Type jusqu'à `accessibility5` sans troncature hors de
  la grille du terminal ; « Réduire les animations ». Tests `test_atelier_accessibility_audit` (audit sur chaque écran
  de l'atelier, aucun problème), `test_atelier_dynamic_type_ax5`, `test_atelier_reduce_motion`.
- [ ] **Step 2 : capacités** : `test_screens_hidden_without_capability` (mêmes cas que J11m T12 Step 2 ; aucune requête
  émise).
- [ ] **Step 3 : bout en bout** `test_j11n_end_to_end` (CI, simulateur iPhone, démon de l'étiquette) : le scénario de
  J11m `j11m_end_to_end` (fichiers et Quick Look, conflit, commit, note, PR, espace « Automatique », commande rapide,
  lien d'invite en brouillon, partage en brouillon, mise à jour d'un démon géré avec Face ID simulé par
  `LAContext` de test), plus : Live Activity démarrée au premier agent au travail et finie à sa fin ; instantané des
  widgets écrit.
- [ ] **Step 4 :** → PASS en CI (sinon corriger la tâche en cause, pas le test).
- [ ] **Step 5 :** commit « ios : atelier accessible, bout en bout sur iPhone ».

### Task 13 : iPad (`NavigationSplitView` à trois colonnes, clavier matériel) ; notices, `docs/features.md`, suite complète

**Files :** Create `Nyris/Layout/{RootSplitView.swift,Palette.swift,KeyboardCommands.swift}`,
`NyrisTests/Layout/{KeyboardCommandsTests.swift,PaletteTests.swift}`, `NyrisUITests/IPadUITests.swift` ; Modify
`Nyris/App/RootView.swift` (J11l T2 : choix iPhone / iPad par classe de taille), `NOTICE.md` (J11l T12) ; dépôt
principal, branche `j11n-features` : `docs/features.md`.

**Interfaces :**
- Consumes : écrans de J11l (machines, espaces, sessions) et de l'atelier ; `ChatInterrupt` (J7a), `TerminalInput`
  (J0) ; état du composer (J11l T9).
- Produces :
  - `RootSplitView` : `NavigationSplitView { machines } content: { espaces de la machine } detail: { session }` en
    classe horizontale `regular` (écart 14) ; sélection gardée au passage `compact` ↔ `regular` ; l'atelier s'ouvre
    dans la colonne de détail ;
  - `enum KeyboardCommand: CaseIterable { palette, machine(Int) /* 1…9 */, newAgent, send, interrupt }` avec titre
    français et `KeyEquivalent` (⌘K, ⌘1 à ⌘9, ⌘N, ⌘↩, ⌘.) ; déclarés par `.commands { CommandMenu("Nyris") … }` et
    `.keyboardShortcut` pour que la liste paraisse à ⌘ maintenu (iPadOS 17–18) et dans la barre de menus (iPadOS 26) ;
    règles : ⌘1 à ⌘9 sélectionnent la n-ième machine (absente → rien) ; ⌘N ouvre la feuille « Nouvel agent » (rien de
    lancé) ; ⌘↩ envoie seulement si un composer a le focus et un texte non vide ; ⌘. selon l'écart 13, seulement la
    session visible ;
  - `Palette` (⌘K) : recherche floue sur machines, espaces, agents (cache) et actions (« Nouvel agent », « Fichiers »,
    « Git », « Tâches », « Commandes rapides ») ; Entrée ouvre, Échap ferme ; lue par VoiceOver.
- [ ] **Step 1 : tests rouges** : `KeyboardCommandsTests` : `test_commands_have_french_titles_and_keys` (13 entrées) ;
  `test_cmd_digit_selects_machine` (⌘4 avec 3 machines → rien) ; `test_cmd_n_opens_sheet_only` ;
  `test_cmd_return_sends_only_focused_composer` ; `test_cmd_period_targets_visible_session` (chat → `ChatInterrupt` ;
  terminal d'agent → `\u{1b}` ; shell → `\u{03}`) ; `PaletteTests` : `test_palette_fuzzy_across_kinds`,
  `test_palette_escape_closes` ; `IPadUITests` (simulateur iPad) : `test_three_columns_regular`,
  `test_compact_falls_back_to_stack`, `test_hardware_keyboard_shortcuts` (frappes simulées par `XCUIElement.typeKey`),
  `test_j11n_ipad_end_to_end` (machine choisie par ⌘2, espace, session chat, texte puis ⌘↩ → `ChatSend` unique ;
  ⌘K « Fichiers » ; ⌘. → `ChatInterrupt`).
- [ ] **Step 2 :** `nice -n 10 xcodebuild test -scheme Nyris -destination 'platform=iOS Simulator,name=iPad Pro 13-inch
  (M4)' -jobs 3 -only-testing:NyrisTests/KeyboardCommandsTests -only-testing:NyrisTests/PaletteTests
  -only-testing:NyrisUITests/IPadUITests` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; suite complète en CI : `xcodebuild test -scheme Nyris
  -destination 'platform=iOS Simulator,name=iPhone 16'` et la même sur l'iPad → verts.
- [ ] **Step 5 : notices** : `NOTICE.md` : Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », `aa011193`) :
  règle de modifiabilité, 24 caractères, seuils 700 et 600 de `responsive-layout-metrics.ts`, parcours des écrans ;
  aucune dépendance tierce neuve.
- [ ] **Step 6 : `docs/features.md`** (branche `j11n-features`, ce fichier seulement) : lignes de la table du haut ;
  l. 654 et 679 `[x]` ; partagées `[~]` « iOS (J11n) ; Android : J11m » ou `[x]` si J11m est fusionné ; l. 662 `[~]`
  « Live Activity locale ; mises à jour à distance avec APNs (§14 Q2) » ; l. 665 `[~]` si R27 a fait abandonner
  l'extension ; l. 633, 648, 650 comme J11m.
- [ ] **Step 7 :** commits « ios : iPad, clavier matériel, notices » (`nyris-ios`) et « features : atelier iOS et iPad
  (J11n) » (dépôt principal).

**Vérification manuelle (propriétaire, non faite par les agents) :** sur un iPhone installé par SideStore : aperçu
Quick Look d'une image, d'un PDF, d'une vidéo ; EPUB par « Ouvrir avec… » vers Livres ; envoi d'une photo par
« Envoyer un fichier ici » ; commit et fusion d'une PR ; mise à jour du démon géré d'un hôte SSH avec Face ID ; lien
d'invite ouvert depuis Notes (brouillon non envoyé) ; partage d'une capture vers Nyris (si l'extension est signée) ;
widget « Besoin de vous » sur l'écran d'accueil et Live Activity sur l'écran verrouillé (version générique), figée
quand l'app dort (attendu sans APNs) ; dictée en français sous iOS 26 sans réseau ; lecture à voix haute avec
surlignage ; VoiceOver sur le diff, les widgets et la Live Activity. Sur un iPad avec clavier AZERTY : trois colonnes,
⌘K, ⌘1 à ⌘9 atteints par la rangée des chiffres (localisation automatique des raccourcis d'UIKit), liste à ⌘ maintenu,
⌘↩ et ⌘. dans un chat et un terminal d'agent.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Goldens `federation.v1` à l'étiquette : la CI de `nyris-ios` rejoue `test_continue_on_against_test_host` | J11h |
| Écriture binaire servie au téléphone (amendement de J11f) ; l. 633 `[x]` ensuite | J11f (amendement) ou J14 |
| APNs : mises à jour à distance de la Live Activity, notifications détaillées (nouveau `notify_kind`) | J11d / J11l par amendement si le propriétaire prend un compte Apple (§14 Q2) |
| Mise à jour des CLI d'agents (J6 réécrit), de l'app de bureau | J6 réécrit, J14 |
| Navigateur et aperçus par tunnel, simulateur diffusé | J12 |
| Automatisations, bots, groupes, flux, tâches planifiées | J13 |

## Self-review

- **Couverture de la spec** : §5.28 « Atelier et système » sous iOS : Fichiers (Quick Look) → 1 ; Git → 2 ; Revue et PR
  → 3 ; Nouvel espace → 4 ; Tâches → 5 ; Historique → 6 ; Commandes rapides → 7 ; Comptes et usage → 8 ; MCP, Machine,
  Liens → 9 ; Dictée (Speech), Lecture (`AVSpeechSynthesizer`) → 10 ; Feuille de partage (R27), Raccourcis, Widgets
  (WidgetKit, `BGAppRefreshTask`), Live Activities (ActivityKit locale) → 11 ; accessibilité, capacités, bout en bout →
  12 ; « **iPad** » (`NavigationSplitView`, clavier matériel) → 13. §5.11, §5.17, §5.18, §5.20, §5.21, §5.23, §5.25 :
  mêmes tâches que J11m. §9 « Apps mobiles » (vues-modèles, goldens, XCUITest, audit d'accessibilité) → chaque tâche,
  12, 13.
- **Numéros** : aucun ajouté ; mêmes consommés que J11m, plus `ChatInterrupt` et `TerminalInput`.
- **Types et parité avec J11m** : `AutoPlacement`, `Triage` (vecteur croisé), `PromptLinks` (mêmes vecteurs),
  `UsageWarning` (mêmes seuils), `Pcm16k` (mêmes bornes) reprennent les règles de J11m ; noms de J11l relus
  (`HostSession`, `Outcome`, `Sessions`, `HumanGesture.run`, `Outbox`, `Draft`, `DeepLinks`, `AppLock`, `project.yml`,
  `NOTICE.md`, `GoldenContractTests`) ; App Group réel `group.io.nyris.ios` posé ici.
- **Review Focus** : six scénarios, chacun avec son test (9, 11 ; 1 ; 9 ; 5 ; 11 ; 13).
- **Proportion** : signatures, valeurs et assertions ; aucun corps de fonction ; aucune dépendance tierce.
