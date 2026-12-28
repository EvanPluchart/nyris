# J11l — iOS : socle et piloter : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** treizième plan de J11 dans l'ordre du §10 (**… → J11k1 → (J11k2 ∥ J11l) → (J11e ∥ J11f) → (J11m ∥ J11n)
…**), 12 tâches, **en parallèle de J11k2** (Android), chacun avec un seul agent lourd. Il vit dans le dépôt
**`nyris-ios`** (Swift, SwiftUI, MIT). **Repli (§14, Q1)** : si ce dépôt n'existe pas quand le plan part, tout ce qui
suit vit dans `mobile/ios/` du dépôt `nyris` (mêmes chemins sous ce préfixe, workflow `.github/workflows/ios.yml`),
sur une branche partie de `main` après la fusion de J11k1. Il part de l'étiquette **`link-v1.0.0`** du dépôt `nyris`
(J11k1) : paquet Swift `NyrisLinkKit` et son `NyrisLink.xcframework`, kit (`proto/`, goldens, thèmes, polices,
vecteurs de l'écho), binaires macOS du démon ; jamais du code du dépôt `nyris`. Sa **tâche 1** (faisabilité de la
signature SideStore, §15 R27) ne bloque pas les suivantes : elle décide de ce que J11n pourra livrer (extensions). Le
dépôt `nyris` ne reçoit de ce plan qu'une branche à part pour `docs/features.md` (tâche 12).

**Goal :** « piloter » (spec §5.28) sous iOS 17 et plus (iPadOS compris, disposition iPhone ; l'iPad propre vient avec
J11n) : appairer par QR, code collé ou lien avec le code à 6 chiffres ; machines (et rebonds) avec chemin et journal de
connexion ; espaces ; agents de toutes les machines (glisser pour classer ou reporter) ; terminal natif et chat ;
lancer un agent ; accès complet par Face ID ou Touch ID ; file hors ligne ; notifications par l'app **ntfy** au moyen
d'un assistant « S'abonner dans ntfy », texte générique par défaut ; publication d'une IPA non signée et d'une **source
AltStore / SideStore** sur les publications GitHub, sans compte Apple.

**Architecture :** un projet décrit par `project.yml` (XcodeGen, généré en CI, `.xcodeproj` jamais committé) ; cible
`Nyris` (app), `NyrisTests` (XCTest), `NyrisUITests` (XCUITest) ; sources sous `Nyris/` :
- `Core/` : `CoreBridge` (unique consommateur de `LinkClient.shared.events`), `HostSession` (`actor` : `Request.id`,
  requêtes en vol, générations, flux), `Outcome`, `Sessions` (premier plan) ;
- `Keys/` : `DeviceKeys` (Secure Enclave), `CoreSigner`, `BiometricGate`, `KeyHw` ; `Lock/` : `AppLock`, `LockView`,
  `PrivacyCover` ;
- `Store/` (SwiftData) : `HostRecord`, `OutboxItem`, `Draft`, `RecentItem`, `TraceEntry` ; `Keychain` (sujets ntfy) ;
- écrans : `Onboarding/`, `Pair/`, `Hosts/`, `Spaces/`, `Agents/`, `Terminal/`, `Chat/`, `Tabs/`, `Human/`,
  `Settings/`, `Notify/` (assistant ntfy) ; `Offline/Outbox` ; `Links/DeepLinks` ; `Update/UpdateCheck` ; `Theme/` ;
- `scripts/{fetch-core.sh,gen-proto.sh,build-ipa.sh,make-source.sh}`, `core.lock`, `Vendor/` (ignoré : kit décompressé),
  `.github/workflows/{ci.yml,release.yml}`, `feasibility/` (tâche 1).

**Tech Stack :** Swift 6, SwiftUI, Observation, SwiftData, XCTest, XCUITest (Xcode : dernière stable du runner
macOS) ; `apple/swift-protobuf` (Apache-2.0, bibliothèque) et `protoc-gen-swift` + `protoc` (outils de CI, Apache-2.0 et
BSD-3) ; XcodeGen (MIT, outil de CI) ; `NyrisLinkKit` (J11k1, `link-v1.0.0`) ; du système : AVFoundation (QR),
LocalAuthentication, Security (Secure Enclave, trousseau), PhotosUI, UIKit (saisie du terminal). Versions : la dernière
stable au moment de la tâche 2, écrites dans `project.yml` et le workflow, licences notées au rapport ; aucune écrite de
mémoire. Aucune dépendance ajoutée hors de cette liste.

**Spec :** `docs/superpowers/specs/2026-12-28-j11-relay-distant-mobile-design.md`. Sections utilisées : §3 (dépôts,
swift-protobuf, « Machine du propriétaire ») ; §4 « Notifications » ; §5.3 (clés du téléphone, iOS) ; §5.5 gardes 4 et
5 ; §5.8 ; §5.10 ; §5.11 ; §5.12 (rebond) ; §5.14 ; §5.16 « iOS : app ntfy », serveur, retrait, classer et reporter ;
§5.19 ; §5.28 « Socle commun » et « Piloter » ; §5.33 « Apps mobiles » ; §6 ; §7 « Téléphones », « Gestes humains » ;
§8 ; §9 « Apps mobiles » ; §10 ligne J11l ; §11 ; §14 Q1, Q2, Q4, Q6 ; §15 R2, R6, R11, R24, R27, R37, R38.

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone
`/tmp/claude-0/-home-user-nyris/3a01bde6-499f-510e-8503-14e130a67d4a/scratchpad/refs/orca` : `mobile/app/pair-scan.tsx`,
`mobile/app/h/[hostId]/{index,edit}.tsx`, `mobile/src/{agents,session,terminal,drafts,notifications}`,
`mobile/locales` (textes des autorisations iOS : caméra, réseau local) ; parcours et textes seulement. T3Code non lu
(conçu d'après `docs/features.md`). Notices dans `NOTICE.md` du dépôt (tâche 12).

**Écarts du plan avec la spec :**
1. Ruling: **le projet Xcode est généré par XcodeGen depuis `project.yml` en CI ; `.xcodeproj` n'est jamais committé**
   — pourquoi : un `project.pbxproj` se fusionne mal et l'implémenteur ne construit pas l'app sur la machine du
   propriétaire — coût si faux : un outil de plus dans la CI (MIT, non livré).
2. Ruling: **sous le simulateur seulement (`#if targetEnvironment(simulator)`), les deux clés sont des clés P-256 du
   trousseau, hors Secure Enclave, `KeyHw { storage = KEY_STORAGE_SOFTWARE }` ; une construction pour appareil n'a pas ce code** —
   pourquoi : le simulateur n'a pas de Secure Enclave et les tests XCUITest doivent appairer — coût si faux : aucun en
   production (test `device_build_has_no_software_keys`).
3. Ruling: **« S'abonner dans ntfy » ouvre `ntfy://<serveur>/<sujet>` si l'app ntfy l'accepte (vérifié par la tâche 11
   sur la version courante de l'app ntfy, à la main par le propriétaire) ; sinon, et toujours en second bouton,
   « Copier le sujet » avec les trois gestes à faire dans ntfy** — pourquoi : le schéma de lien d'abonnement de l'app
   ntfy sous iOS n'est pas garanti — coût si faux : un collage de plus.
4. La pastille de pression attend `hosts.v1` (J11e, fusionné après) : → J11n (l. 677). Widgets, Live Activities,
   feuille de partage, raccourcis, iPad propre : J11n (§10, §11). Clés partagées par tous les hôtes : J11k1 (écart 3).

## Numéros (table fixe du §10, recopiée ; J11l n'en prend aucun)

| Ressource | J11a2 | J11b | J11c | J11d | J11e | J11f | J11g | J11h | J11i | J11j | Réserve |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `Request` | 260–262, 319 (champ) | 263–272 (269 non utilisé) | 273–275 | 276–282, 312 | 283–289 | 290–299 | 300–302 | 303–305, 311 | 306–307 | 308–310 | 313–318 |
| `Response` | 130–131 | 132–136 (135 non utilisé) | 137 | 138–139, 149 | 140–141 | 142–144 | 145 | 146 | 147 | 148 | 150–154 |
| `Event` | 45 | 46–47 | — | — | 48–50 | 51 | — | — | — | — | 52–54 |
| `AppCommand` | — | 30 | — | — | 31–32 | — | — | — | — | — | 33–34 |
| Champs partagés | `Hello.delegation` 17, `HelloAck.link` 18, `Device` 17–26, `Status` 22–23, `Error` 16–17, `TerminalInfo.opened_by` 40, `ClientKind.PEER` 14, `RejectReason` 14–16, `TerminalAttach.observer` 15 | `Hello.tunnel` 18 | — | activité de J10 1010–1011 | `TerminalInfo.pilot` 38, `Checkout` 23–24 | `Hello.bridge` 19, `HelloAck.bridge_nonce` 19 | — | travailleur de J10 1010–1011 | `TerminalInfo.parked` 39, lancement du pty-host (§3) | `Workspace` 64–65, `WorkspaceCreate` 33 | voir §3 |
| Migration | `0016_link_hosts.sql` | — | — | — | — | — | — | — | — | — | — |
| Capacité | `link.v1` | `link.v1` | `link.relay.v1` | `notify.v1` | `hosts.v1` | `ssh.v1` | `wsl.v1` | `federation.v1` | `load.v1` | `environments.v1` | — |

**Règles** (§10) : les plans mobiles n'ajoutent aucun numéro ; un manque s'écrit comme amendement au plan du dépôt
`nyris` qui possède la capacité, dans son bloc ou la réserve ; jamais de débordement. **Ce que J11l consomme**
(swift-protobuf, depuis `proto/` du kit) : `Request` 265 `pair_decision`, 268 `human_challenge`, 270 `remote_host_list`,
276 `notify_register`, 277 `notify_unregister`, 278 `notify_settings_set`, 279 `notify_test`, 281 `attention_set`,
312 `notify_resolve` ; `Response` 134 `challenge`, 136 `remote_hosts`, 138 `notify_registration`, 149 `notify_target` ;
`Event` 45 `link_changed`, 46 `pair_pending`, 47 `remote_hosts_changed` ; champs `HelloAck.link` 18,
`Request.human_proof` 319, `TerminalAttach.observer` 15, `Error.host_id` 16, `Error.retry_after_ms` 17,
`Status.machine_name` 23, activité de J10 `snoozed_until` 1010, `settled_at` 1011 ; messages de la section `// J11k1 (interface C)` de `link.proto`.

## Lignes de `docs/features.md`

Même règle que J11k2 : le premier fusionné des deux écrit `[~]` « iOS (J11l) ; Android : J11k2 » ; **le second** passe
à `[x]` si plus rien n'attend un autre plan, sinon garde `[~]` avec le renvoi.

| Ligne | Ce qui la sert | Tâche qui la coche | État visé |
|---|---|---|---|
| 577 écho prédictif | T8 | T12 | `[~]` « téléphones ; app de bureau : J11e » |
| 621 appairage LAN, Tailscale, direct | T4 | T12 | `[x]` au second de J11k2, J11l |
| 622 `[cloud]` appairage par le relais | T4 | T12 | `[x]` « remplacé : relais auto-hébergé » au second |
| 623 taille tenue par le téléphone | T8 | T12 | `[~]` « téléphones ; puce du bureau : J11e » |
| 624 plusieurs hôtes, modifier sans réappairer | T5 | T12 | `[x]` au second |
| 627 agents | T7 | T12 | `[x]` au second |
| 628 espaces | T6 | T12 | `[x]` au second |
| 629 terminal | T8 | T12 | `[x]` au second |
| 630 chat | T9 | T12 | `[x]` au second |
| 631 file hors ligne, brouillons | T10 | T12 | `[x]` au second |
| 632 onglets | T9 | T12 | `[x]` au second |
| 638 lancer un agent, confier | T9 (lancer) | T12 | `[~]` « confier : J11m, J11n » |
| 649 `[cloud]` notifications | T11 | T12 | `[x]` « remplacé : UnifiedPush, ntfy ; APNs : §14 Q2 » au second |
| 651 réglages | T11 | T12 | `[~]` « navigateur : J12 ; voix : J11m, J11n » |
| 652 accueil | T4 | T12 | `[x]` au second |
| 653 nouvelle version mobile | T11 | T12 | `[x]` au second |
| 657 modules natifs | T11 (retrait par ntfy, marges) | T12 | `[x]` « gzip remplacé par le protobuf binaire » au second |
| 658 outils de publication | T12 (CI, IPA, source SideStore) | T12 | `[~]` « fiche Play : §14 Q2 » |
| 675 file hors ligne, classer et reporter | T7, T10 | T12 | `[x]` au second (démon : J11d) |
| 676 glisser avec annulation | T7 | T12 | `[x]` au second |
| 678 demandes des sous-agents | T7 | T12 | `[x]` au second |
| 680 appareil photo | T9 | T12 | `[x]` au second |
| 682 diagnostic à traces | T5 | T12 | `[x]` au second (traces : J11c) |
| 683 approuver un appareil depuis le téléphone | T4 | T12 | `[x]` au second (démon : J11b) |
| 687 client natif à runtime partagé | T2 | T12 | `[x]` au second |

## Écrans et textes

**La table « Écrans et textes communs » du plan J11k2 (`2026-12-28-j11k2-android-piloter.md`) est reprise telle
quelle** (catalogue `Localizable.xcstrings`, français par défaut, anglais, pluriels du système). Textes propres à iOS :

| Écran | Textes |
|---|---|
| Autorisations (`Info.plist`) | `NSCameraUsageDescription` « Nyris lit le QR d'appairage affiché par votre machine. » ; `NSLocalNetworkUsageDescription` « Nyris se connecte à vos machines sur ce réseau. » ; `NSFaceIDUsageDescription` « Nyris demande Face ID pour les gestes sensibles, comme l'accès complet. » |
| Réseau local refusé | « Autorisez « Réseau local » pour Nyris dans Réglages » ; « Ouvrir Réglages » |
| Assistant ntfy | 1 « Installer ntfy » ; 2 « S'abonner dans ntfy » ; « Copier le sujet » ; 3 « Envoyer une notification d'essai » ; « Reçue ? » ; détail : « Afficher le détail des notifications » avec l'avertissement « ce texte passe en clair par le serveur ntfy et par Apple » ; serveur : « ntfy.sh » ou « Mon serveur… » (« Un serveur auto-hébergé ne réveille iOS qu'avec `upstream-base-url` ») |
| Biométrie changée | « Face ID a changé : réappairez vos machines » (Touch ID : même phrase) |

Direction « Atelier » (§5.33) : `AtelierTheme.swift` du kit ; graphite `#0e0f11`, barre `#121316`, **un seul accent
ambre `#e0a458`** ; aucune bulle de chat ; JetBrains Mono pour le terminal, Geist pour l'interface (polices du kit,
OFL, déclarées par `UIAppFonts`) ; état en icône **et** en mot.

## Fusion des fichiers partagés

| Fichier | J11l | J11k2 |
|---|---|---|
| `docs/features.md` (dépôt `nyris`, branche à part) | lignes du tableau ci-dessus | mêmes lignes ; le second fusionné passe les cases partagées à `[x]` |
| Repli (`mobile/` du dépôt `nyris`) : `.github/workflows/` | `ios.yml` | `android.yml` |
| Table « Écrans et textes communs » | reprise | source |

## Carte du parallélisme

Un seul agent lourd pour ce dépôt ; **aucune construction iOS sur la machine du propriétaire** : l'agent écrit, pousse
la branche, lit la CI (`gh run watch --exit-status`). Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10 → 11 → 12** ; la
tâche 1 attend la vérification à la main du propriétaire pour sa conclusion, pas pour que la tâche 2 démarre.

| Phase | Tâches | Fichiers touchés |
|---|---|---|
| 0 | 1 | `feasibility/**`, `.github/workflows/feasibility.yml`, `docs/sidestore.md` |
| 1 | 2, 3 | `project.yml`, `scripts/`, `core.lock`, `.github/workflows/ci.yml`, `Nyris/{App,Core,Keys,Lock,Store,Theme}/` |
| 2 | 4, 5, 6 | `Nyris/{Onboarding,Pair,Hosts,Spaces}/`, `Info.plist` |
| 3 | 7, 8, 9 | `Nyris/{Agents,Terminal,Chat,Tabs,Human}/` |
| 4 | 10, 11 | `Nyris/{Offline,Store,Notify,Links,Settings,Update}/` |
| 5 | 12 | tous les écrans (accessibilité), `NyrisTests/Contract/`, `NyrisUITests/`, `.github/workflows/release.yml`, `NOTICE.md` ; `docs/features.md` du dépôt `nyris` |

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J11l ; **les contraintes « Socle », « Clés, verrou, gestes
humains », « Piloter », « Accessibilité et apparence », « Budgets » et « Sécurité » du plan J11k2 valent ici mot pour
mot**, avec les formes iOS ci-dessous.

- « **Téléphone : deux clés non exportables.** Ruling: **la clé de lien (preuve `auth`) ne demande aucune vérification
  par usage, utilisable après le premier déverrouillage (iOS `kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`, […]) ;
  la clé humaine (preuve `human`) exige la biométrie à chaque usage (iOS `.biometryCurrentSet`, […]) ; le code du
  téléphone n'est admis pour la clé humaine que si aucune biométrie n'est enrôlée à l'appairage, ce que `key_hw` note
  et que la liste des appareils affiche** ».
- R6 : « signe en ECDSA P-256 **avec** hachage SHA-256 (Android `SHA256withECDSA`, iOS
  `.ecdsaSignatureMessageX962SHA256`), signature DER ».
- « **iOS : app ntfy.** L'utilisateur installe l'app ntfy et s'abonne au sujet que Nyris lui donne (« S'abonner dans
  ntfy », lien `ntfy://`) ; sujet dérivé du secret d'hôte et de l'appareil (26 caractères base32, 130 bits), gardé dans
  le trousseau du téléphone. Ruling: **texte envoyé à ntfy générique par défaut, sans nom de machine (« Un agent a
  fini », « Un agent attend une réponse ») ; clic = lien opaque `nyris://n/<jeton>` que l'app résout par le lien ; le
  détail est un choix explicite par appareil, avec l'avertissement « ce texte passe en clair par le serveur ntfy et par
  Apple »** ».
- « **Serveur** : `ntfy.sh` par défaut ou une URL HTTPS auto-hébergée (`notify.ntfyServer`) ; Réglages rappelle qu'un
  serveur auto-hébergé ne réveille iOS qu'avec `upstream-base-url`. » R24 : « `notify_resolve { token }` (312, réserve)
  → `notify_target` (149, réserve) résout `nyris://n/<jeton>` sous iOS. »
- « **Retrait synchronisé** : […] sous iOS il retire le message par l'API de ntfy (`DELETE`) ; si l'app ntfy ne le
  retire pas, la notification reste jusqu'à son ouverture. » (Fait par le démon : rien dans l'app.)
- « **Distribution** : […] iOS par une source AltStore / SideStore (JSON et IPA sur les publications GitHub) tant
  qu'il n'y a pas de compte Apple (§14, Q2). La CI construit l'APK, l'AAB et l'IPA non signée ».
- R27 : « J11l tâche 1 vérifie la signature d'un compte Apple gratuit avec l'app, une extension (widgets et Live
  Activities) et un App Group ; la feuille de partage est une seconde extension, abandonnée sous un compte gratuit si
  la limite de 10 App ID par semaine l'empêche (dit dans l'aide) ; l'app se re-signe tous les 7 jours par SideStore. »
- **Cache** : SwiftData dans le conteneur de l'app, protection `completeUntilFirstUserAuthentication` posée et
  vérifiée sur le fichier du magasin ; sujets ntfy et rien d'autre de secret dans le trousseau
  (`kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`, jamais synchronisé par iCloud) ; aucune sauvegarde iCloud du
  magasin (`isExcludedFromBackup`).
- **Machine et tests** : « le Mac ne construit l'app iOS que pour l'essai à la main (`nice -n 10`, `-j 3`) ». **Porte**
  (chaque tâche, en CI) : `xcodegen generate`, `scripts/fetch-core.sh --variant testing`, `scripts/gen-proto.sh`, puis
  `xcodebuild test -scheme Nyris -destination 'platform=iOS Simulator,name=iPhone 16,OS=latest'` (tests unitaires et
  XCUITest), et `xcodebuild build` de la configuration Release pour `generic/platform=iOS` avec
  `CODE_SIGNING_ALLOWED=NO`. Local, seulement : `swift format lint --strict -r Nyris NyrisTests NyrisUITests` (aucune
  construction). Commande par défaut des Steps 2 et 4 : pousser la branche, job `test` de `ci.yml` filtré par
  `-only-testing:<classes de la tâche>` (entrée `workflow_dispatch` `only`) → FAIL puis PASS.
- Tests : vues-modèles (`@Observable`, horloge injectée), file hors ligne, goldens du protocole contre le faux hôte de
  `nyris-link` (variante `testing` de `NyrisLinkKit`, `testHostStart`), XCUITest, vérifications d'accessibilité
  (`XCUIApplication.performAccessibilityAudit()`) ; attente avec échéance (`XCTestExpectation`, `waitForExistence(timeout:)`),
  jamais de `sleep` ; aucun faux hôte ni démon laissé. Actions GitHub épinglées par SHA de commit. Aucun code GPL lu.
  Aucune commande réseau par l'implémenteur hors de la CI et du script de récupération du kit (sommes vérifiées).

## Review Focus

1. **Une clé humaine utilisable sans biométrie, ou une clé logicielle dans une construction pour appareil** : signature
   refusée sans Face ID ; biométrie changée → texte « Face ID a changé » ; aucun code de clé logicielle hors du
   simulateur. → tâche 3 (`human_key_needs_biometry_flags`, `device_build_has_no_software_keys`,
   `biometry_change_reported`).
2. **Un geste humain dont le texte ou les octets diffèrent de l'action** → tâche 9
   (`human_gesture_shows_daemon_summary`, `human_proof_method_bytes_exact`).
3. **Une touche rejouée après une coupure, une requête renvoyée après une bascule** → tâche 8
   (`offline_input_disabled`, `reattach_after_generation`), tâche 10 (`terminal_input_never_queued`,
   `unknown_result_not_resent`), tâche 2 (`generation_marks_pending_unknown`).
4. **Un texte lisible qui part chez ntfy sans choix explicite** : enregistrement par défaut en texte générique ; le
   détail exige le geste et l'avertissement ; un lien `nyris://n/<jeton>` inconnu ne mène nulle part. → tâche 11
   (`ntfy_generic_by_default`, `detail_needs_warning`, `resolve_unknown_token`).
5. **Ce qu'un voleur ou le sélecteur d'apps voit** : couverture dès `.inactive`, verrou après 5 min. → tâche 3
   (`privacy_cover_on_inactive`, `lock_after_5min`, `lock_hides_content`).
6. **Une IPA livrée avec le faux hôte** : la configuration Release lie la variante `release`, sans symbole
   `nyris_link_test_host`. → tâche 12 (`release_ipa_has_no_test_host`).

---

### Task 1 : faisabilité de la signature SideStore (app, extension, App Group, seconde extension) — R27

**Files :** Create `feasibility/project.yml`, `feasibility/Probe/{ProbeApp.swift,Info.plist,Probe.entitlements}`,
`feasibility/ProbeWidget/{ProbeWidget.swift,ProbeLiveActivity.swift,Info.plist,ProbeWidget.entitlements}`,
`feasibility/ProbeShare/{ShareViewController.swift,Info.plist,ProbeShare.entitlements}`,
`.github/workflows/feasibility.yml`, `docs/sidestore.md`, `README.md`, `LICENSE` (MIT), `.gitignore` ; Test :
`feasibility/check-ipa.sh` (lancé par le workflow).

**Interfaces :**
- Consumes : rien du dépôt `nyris`.
- Produces :
  - app `NyrisProbe` (`io.nyris.probe`, iOS 17) : écrit l'instant courant dans `UserDefaults(suiteName:
    "group.io.nyris.probe")` et dans un fichier du conteneur partagé, démarre une Live Activity locale (`Activity.request`)
    et l'arrête ; extension de widgets `NyrisProbeWidget` (WidgetKit : lit l'instant du groupe ; `ActivityConfiguration`
    de la Live Activity) ; extension de partage `NyrisProbeShare` (écrit le texte reçu dans le groupe) ; chaque cible
    déclare `com.apple.security.application-groups = [group.io.nyris.probe]`.
  - `feasibility.yml` : `xcodegen generate`, `xcodebuild archive -configuration Release CODE_SIGNING_ALLOWED=NO`,
    IPA non signée (`Payload/NyrisProbe.app` zippé, avec `PlugIns/` des deux extensions) en artefact.
  - `check-ipa.sh` : vérifie, par `plutil`, les trois `Info.plist`, les deux extensions sous `PlugIns/` et l'App Group
    déclaré dans les trois fichiers d'autorisations.
  - `docs/sidestore.md` : protocole de la vérification à la main et table de décision remplie par le propriétaire :
    | Constat | Décision pour J11n |
    |---|---|
    | app, widgets, Live Activity et App Group marchent ; partage aussi | J11n livre widgets, Live Activities, partage |
    | partage refusé par la limite de 10 App ID par semaine | partage abandonné sous un compte gratuit, phrase d'aide « Sans compte Apple payant, la feuille de partage n'est pas disponible » |
    | App Group refusé ou rewrité sans accès partagé | widgets sans données (« Ouvrez Nyris pour mettre à jour ») ; Live Activity démarrée par l'app seulement |
    | extension refusée | ni widgets ni Live Activities sous SideStore ; noté à J11n et au §14 Q2 |
- [ ] **Step 1 : tests rouges** : `probe_ipa_has_extensions`, `probe_entitlements_app_group` (`check-ipa.sh` sur une IPA
  absente → échec).
- [ ] **Step 2 :** pousser ; job `feasibility` → FAIL.
- [ ] **Step 3 :** écrire le projet sonde, le workflow, le script, `docs/sidestore.md`.
- [ ] **Step 4 :** job `feasibility` → PASS, IPA en artefact.
- [ ] **Step 5 :** commit « ios : sonde de faisabilité SideStore (extensions, App Group) ».
- **Vérification manuelle (propriétaire)** : installer l'IPA par SideStore avec un compte Apple gratuit ; ouvrir
  l'app ; ajouter le widget : il montre l'instant écrit par l'app ; la Live Activity s'affiche sur l'écran verrouillé ;
  partager un texte vers « NyrisProbe » ; noter le nombre d'App ID consommés et le résultat dans `docs/sidestore.md`
  (une ligne de la table) ; la décision est reportée dans le plan J11n avant son départ.

### Task 2 : projet iOS, CI, kit à l'étiquette, swift-protobuf, thème, `CoreBridge` et `HostSession`

**Files :** Create `project.yml`, `core.lock`, `scripts/{fetch-core.sh,gen-proto.sh}`, `Nyris/App/{NyrisApp.swift,
RootView.swift}`, `Nyris/Core/{CoreBridge.swift,HostSession.swift,Outcome.swift}`, `Nyris/Theme/NyrisTheme.swift`,
`Nyris/Resources/{Info.plist,Localizable.xcstrings,Nyris.entitlements}`, `.github/workflows/ci.yml` ; Test :
`NyrisTests/Core/HostSessionTests.swift`, `NyrisTests/Theme/ThemeTests.swift`, `NyrisTests/Scripts/FetchCoreTests.swift`
(lit `core.lock` et lance le script sur une somme fausse), `NyrisUITests/LaunchTests.swift`.

**Interfaces :**
- Consumes : `LinkClient`, `LinkEvent`, `SignPurpose`, `SignResult`, `LinkCoreError` (J11k1 T4, paquet `NyrisLinkKit`,
  variantes `release` / `testing`) ; `Nyris_V1_{KnownHost,ClientInfo,CoreStatus,LinkStatus,PairStatus,PairDevice,HumanMessageInput}`
  (J11k1 T1, section `// J11k1` de `link.proto`, swift-protobuf) ; kit (`proto/`, `themes/AtelierTheme.swift`, `fonts/`, `goldens/`, `predict_vectors.json`) ;
  `Nyris_V1_{Envelope,Request,Response,Event,StreamData,HelloAck,Error}`.
- Produces :
  - `core.lock` (étiquette, sommes) ; `fetch-core.sh [--variant release|testing]` (sommes vérifiées, écart → sortie 1,
    décompression dans `Vendor/`) ; `gen-proto.sh` (`protoc --swift_out=Generated/` sur `Vendor/kit/proto`, options
    `Visibility=Internal`).
  - `project.yml` : cible `Nyris` (`io.nyris.ios`, iOS 17, paquets : `Vendor/NyrisLinkKit` local, `swift-protobuf`),
    `NyrisTests`, `NyrisUITests` ; configuration Debug → variante `testing` (`SWIFT_ACTIVE_COMPILATION_CONDITIONS`
    `NYRIS_LINK_TESTING`), Release → `release` ; `UIAppFonts` ; `CFBundleURLTypes` `nyris` ; autorisations de la table
    « Écrans et textes » ; `RELEASES_REPO` en réglage de construction (jamais un nom de compte écrit dans le code).
  - `Outcome.swift` : `enum Outcome: Sendable { case ok(Nyris_V1_Response), err(Nyris_V1_Error), unknown, offline }`.
  - `CoreBridge.swift` : `@MainActor @Observable final class CoreBridge` : `func open(_ host: Nyris_V1_KnownHost,
    info: Nyris_V1_ClientInfo) throws -> HostSession` ; `func pair(url: Data, device: Nyris_V1_PairDevice) ->
    AsyncStream<Nyris_V1_PairStatus>` ; une `Task` lit `LinkClient.shared.events` et aiguille par poignée (`frame`
    → session, `status` → session ou appairage, `sign` → `CoreSigner`, `log` → `Logger` (`os`), niveau ≥ avertissement
    en Release, identifiants tronqués).
  - `HostSession.swift` : `actor HostSession` : `nonisolated let hostId: String` ; `var state: SessionState`
    (`.connecting`, `.connected(ack: Nyris_V1_HelloAck, path: String, rttMs: UInt32)`, `.reconnecting`, `.suspended`,
    `.closed(code: String)`) et `stateStream: AsyncStream<SessionState>` ; `var generation: UInt64` ; `func events() ->
    AsyncStream<Nyris_V1_Event>` ; `func stream(_ id: UInt64) -> AsyncStream<Nyris_V1_StreamData>` ; `func request(_
    req: Nyris_V1_Request) async -> Outcome` (`id` croissant ; `LinkCoreError.code(-5)` → `.offline` ; génération
    changée pendant l'attente → `.unknown`) ; `func requestProved(method: Data, proof: Nyris_V1_HumanProof) async ->
    Outcome` (`Request { id, human_proof }`, `method` vide, R2) ; `var capabilities: Set<String>` ; `var scope:
    Nyris_V1_LinkScope` (`HelloAck.link.scope`) ; `func close()`.
  - `NyrisTheme.swift` : `struct NyrisTheme` sur `AtelierDark` / `AtelierLight` ; `.preferredColorScheme` selon le
    réglage ; tailles en points, Dynamic Type pour tout texte hors grille du terminal.
  - `ci.yml` : déclenché sur `push`, `pull_request`, `workflow_dispatch` (entrées `core_tag`, `only`) ; macOS ; porte
    de la section Global Constraints.
- [ ] **Step 0 :** relever la version stable de swift-protobuf, XcodeGen, `protoc` et leurs licences ; noter au rapport.
- [ ] **Step 1 : tests rouges** : `wrong_sum_refused` ; `connects_and_reads_link_info` ; `request_ids_unique` ;
  `generation_marks_pending_unknown` ; `offline_send_is_offline` ; `golden_status_replays` (clé de test CryptoKit dans
  le test seulement) ; `single_amber` ; `fonts_registered` ; XCUITest `app_launches`.
- [ ] **Step 2 :** pousser ; job `test` → FAIL.
- [ ] **Step 3 :** écrire le projet, les scripts, le pont, la session, le thème, la CI.
- [ ] **Step 4 :** job `test` → PASS ; construction Release non signée → PASS.
- [ ] **Step 5 :** commit « ios : projet, CI, cœur à link-v1.0.0, swift-protobuf, thème Atelier, sessions ».

### Task 3 : clés du Secure Enclave, biométrie, `CoreSigner`, Verrou

**Files :** Create `Nyris/Keys/{DeviceKeys.swift,CoreSigner.swift,BiometricGate.swift,KeyHw.swift}`,
`Nyris/Lock/{AppLock.swift,LockView.swift,PrivacyCover.swift}` ; Test : `NyrisTests/Keys/{DeviceKeysTests.swift,
CoreSignerTests.swift}`, `NyrisTests/Lock/AppLockTests.swift`, `NyrisUITests/LockUITests.swift`.

**Interfaces :**
- Consumes : `LinkEvent.sign`, `LinkClient.signComplete` (J11k1 T4) ; Security, LocalAuthentication.
- Produces :
  - `DeviceKeys` : `func ensure() throws` ; clé de lien (étiquette `io.nyris.link`, `kSecAttrTokenIDSecureEnclave`,
    `kSecAttrKeyTypeECSECPrimeRandom` 256, contrôle `SecAccessControlCreateWithFlags(…,
    kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly, .privateKeyUsage)`) ; clé humaine (`io.nyris.human`, mêmes
    attributs, drapeaux `[.privateKeyUsage, .biometryCurrentSet]` ; aucune biométrie enrôlée →
    `[.privateKeyUsage, .devicePasscode]`) ; `func linkPublicSec1() throws -> Data` et `humanPublicSec1()`
    (`SecKeyCopyExternalRepresentation`, 65 octets, `04` en tête vérifié) ; `func keyHw() -> Nyris_V1_KeyHw`
    (`KEY_STORAGE_SECURE_ENCLAVE` ou, sous le simulateur, `KEY_STORAGE_SOFTWARE` ; `HUMAN_VERIFICATION_BIOMETRY` ou
    `HUMAN_VERIFICATION_DEVICE_CREDENTIAL`) ; `func reset()` ; écart 2 pour le
    simulateur.
  - `BiometricGate` : `func signHuman(_ message: Data, reason: String) async throws -> Data` (`LAContext` avec
    `localizedReason = reason` (le résumé du démon), clé trouvée avec `kSecUseAuthenticationContext`,
    `SecKeyCreateSignature(key, .ecdsaSignatureMessageX962SHA256, message)` → DER ; annulation → `.cancelled` ; clé
    introuvable ou invalidée par un changement de biométrie → `.keyInvalidated`) ; aucun appel sur le fil principal
    bloqué (`Task.detached`).
  - `CoreSigner` : `AUTH`, `REGISTER` → clé de lien, sans invite ; `REGISTER_HUMAN` → `signHuman(message, "Créer la clé
    de confirmation de ce téléphone")` ; résultat → `LinkClient.shared.signComplete(id, signature, result)`.
  - `AppLock` : `@Observable` ; `scenePhase` `.background` → instant noté ; retour après 5 min → `locked` ;
    `LockView` couvre tout (aucune vue de contenu dans la hiérarchie) jusqu'à
    `LAContext.evaluatePolicy(.deviceOwnerAuthentication)` ; `PrivacyCover` posée dès `.inactive` (aperçu du sélecteur
    d'apps vide) ; réglage « Verrou » actif par défaut.
- [ ] **Step 1 : tests rouges** : `key_hw_labels` ; `sec1_public_key_65_bytes` ; `human_key_needs_biometry_flags`
  (attributs de création inspectés par un `KeyFactory` injecté : `.biometryCurrentSet` présent, jamais `.userPresence`
  seul) ; `link_key_no_user_auth` ; `device_build_has_no_software_keys` (test de construction : le symbole de la
  fabrique logicielle n'existe que sous `targetEnvironment(simulator)`, vérifié par `nm` sur la construction Release
  pour appareil dans la CI) ; `signer_routes_by_purpose` ; `cancel_reported_cancelled` ; `biometry_change_reported` ;
  `lock_after_5min` (horloge injectée) ; `lock_disabled_by_setting` ; XCUITest `privacy_cover_on_inactive`,
  `lock_hides_content`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « ios : clés du Secure Enclave, Face ID pour la clé humaine, verrou ».

### Task 4 : accueil, appairage (QR, collage, lien), confirmation à code, carte « Nouvel appareil »

**Files :** Create `Nyris/Onboarding/OnboardingView.swift`, `Nyris/Pair/{PairView.swift,QrScannerView.swift,
ConfirmView.swift,PairModel.swift,OfferDecoder.swift}`, `Nyris/Human/NewDeviceCard.swift`, `Nyris/Store/{Store.swift,
HostRecord.swift}` ; Test : `NyrisTests/Pair/{OfferDecoderTests.swift,PairModelTests.swift}`,
`NyrisTests/Onboarding/OnboardingTests.swift`, `NyrisUITests/PairUITests.swift`.

**Interfaces :**
- Consumes : `CoreBridge.pair` (T2), `DeviceKeys`, `CoreSigner` (T3) ; `Nyris_V1_PairOfferPayload` (J11a1, champs à
  J11a1 T1) ; `PairStatus`, `PairDevice` (J11k1) ; `Event.pair_pending` (46, `PairPending { pending_id, sas, name,
  kind, scope, key_hw, os, … }`), `PairDecision { pending_id, accept }` (265) (J11b T1) ;
  `HumanGesture` (T9, interface posée ici).
- Produces : mêmes règles que J11k2 T3, en Swift :
  - `OfferDecoder.decode(_ input: String) -> OfferPreview?` (lien ou valeur `c`, jamais un fragment ; `psk` ni gardé
    ni journalisé ; offre « ordinateur » → `.kindMismatch` avant toute connexion) ;
  - `QrScannerView` (`UIViewControllerRepresentable`, `AVCaptureSession` + `AVCaptureMetadataOutput` limité à `.qr`) ;
    « Coller un code » par `PasteButton` (aucune invite de collage du système) ; `.onOpenURL` pour `nyris://pair` ;
  - `PairModel` (`@Observable`, `@MainActor`) : `ui` (`.preview`, `.sas(String)`, `.waiting`, `.done(hostId)`,
    `.failed(String)`), `pair(deviceName:)`, `confirm(same:)` ; `DONE` → `HostRecord` ; réseau local refusé (erreur
    du système à la connexion) → texte « Autorisez « Réseau local »… » ;
  - `HostRecord` (`@Model`) : `hostId` (unique), `name`, `nickname`, `os`, `knownHost: Data`, `deviceId`, `scope`,
    `lastPath`, `addedAt`, `viaHostId` ; `Store` : `ModelContainer` dont le fichier porte
    `FileProtectionType.completeUntilFirstUserAuthentication` et `isExcludedFromBackup` ;
  - `ConfirmView` : code 3 + 3 en chasse fixe, lu chiffre par chiffre (`accessibilityLabel` « 4 8 2 9 1 3 ») ; nom du
    téléphone modifiable (défaut : `UIDevice.current.name`, qui vaut « iPhone » sous iOS 16 et plus) ;
  - `OnboardingView` (une fois, `@AppStorage`) ; `NewDeviceCard` (« Accepter » par `HumanGesture`, « Refuser » sans).
- [ ] **Step 1 : tests rouges** : `offer_from_paste`, `offer_from_deep_link`, `offer_fragment_refused`,
  `offer_kind_mismatch_before_connect`, `errors_mapped`, `pair_against_test_host`, `confirm_false_cancels`,
  `onboarding_once`, `store_file_protection` ; XCUITest `pair_flow_simulated_qr` (QR injecté par argument de lancement
  de test à la place de la caméra), `new_device_card_requires_biometric` (simulateur : `simctl` « Enrolled » et
  « Matching Face » par le workflow).
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « ios : accueil, appairage par QR, code ou lien, confirmation à code ».

### Task 5 : machines, rebond, modifier sans réappairer, retirer, journal de connexion ; vie des liens

**Files :** Create `Nyris/Hosts/{HostsView.swift,EditHostView.swift,ConnectionLogView.swift,HostsModel.swift,
PathLabel.swift}`, `Nyris/Core/Sessions.swift`, `Nyris/Store/TraceEntry.swift` ; Test : `NyrisTests/Hosts/
{HostsModelTests.swift,PathLabelTests.swift}`, `NyrisTests/Core/SessionsTests.swift`, `NyrisUITests/HostsUITests.swift`.

**Interfaces :**
- Consumes : `HostSession`, `CoreBridge.open` (T2) ; `HostRecord` (T4) ; `ClientInfo.tunnel_host_id` ; `RemoteHostList`
  (270) → `RemoteHosts` (136), `Event.remote_hosts_changed` (47) ; `LinkStatus.trace`, `path` ; `HelloRejected`.
- Produces : comme J11k2 T4, avec la vie des liens iOS : `Sessions` suit `scenePhase` : `.background` →
  `LinkClient.shared.foreground(false)` et `UIApplication.beginBackgroundTask` (fini à 30 s ou à l'expiration du
  système) ; `.active` → `foreground(true)` ; aucune tâche de fond ; `PathLabel` (règle de J11k2 T4 : `lan`,
  `tailscale`/`magicdns`, `private`, `relay`) ;
  `EditHostView` (surnom, chemins, clé épinglée inchangée, « Connecter », « Retirer » avec la phrase de la table) ;
  `ConnectionLogView` (`TraceEntry` : `traceId`, `hostId`, `path`, `step`, `durationMs`, `error`, `at` ; 500 par hôte ;
  « Copier ») ; états « trop ancienne » et « révoqué ».
- [ ] **Step 1 : tests rouges** : `path_label_rules`, `sessions_follow_scene_phase`, `edit_routes_keeps_pin`,
  `remove_clears_host_data`, `revoked_shows_text`, `old_daemon_shows_too_old`, `bounce_hosts_listed_under_parent`
  (golden `remote_host_list`), `trace_log_capped_500` ; XCUITest `hosts_list_states`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « ios : machines, rebond, chemins, journal de connexion ».

### Task 6 : accueil d'une machine — espaces par projet et groupe

**Files :** Create `Nyris/Spaces/{HostHomeView.swift,HostHomeModel.swift,AgentBadge.swift}` ; Test :
`NyrisTests/Spaces/HostHomeModelTests.swift`, `NyrisUITests/HostHomeUITests.swift`.

**Interfaces :**
- Consumes : `ProjectList` et `Event.projects_changed` (J3) ; état des agents par espace (J6, à relire sur le kit) ;
  `RecentItem` (T10, interface posée ici).
- Produces : comme J11k2 T5 : projets dans l'ordre de la barre de gauche du bureau, groupes repliables (`DisclosureGroup`),
  `AgentBadge` (icône + mot), `.refreshable`, hors ligne grisé depuis le cache.
- [ ] **Step 1 : tests rouges** : `projects_grouped_like_sidebar` (golden `projects`), `projects_changed_refreshes`,
  `agent_badges_text_and_icon`, `offline_shows_cached_grey`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « ios : accueil d'une machine, espaces par projet et groupe ».

### Task 7 : agents de toutes les machines, glisser avec annulation, « Besoin de vous », sous-agents

**Files :** Create `Nyris/Agents/{AgentsView.swift,AgentsModel.swift,NeedsYouCard.swift,SnoozeSheet.swift,
UndoBanner.swift}` ; Test : `NyrisTests/Agents/AgentsModelTests.swift`, `NyrisUITests/AgentsUITests.swift`.

**Interfaces :**
- Consumes : activité de J10 (version du 2026-12-24 ; `ActivityList`, `ActivityChanged`, `ApprovalAnswer`, porte
  `--human` ; noms à relire) avec `snoozed_until` (1010), `settled_at` (1011) ; `AttentionSet` (281, R37) ;
  `ChatRespond` (J7) ; `Outbox.enqueue` (T10) ; `HumanGesture` (T9).
- Produces : comme J11k2 T6 : sections, non lus en ambre ; `.swipeActions` « Classer », « Plus tard » (`SnoozeSheet` :
  1 h, ce soir 19 h, demain 9 h, fuseau du téléphone), « Archiver » ; `UndoBanner` 5 s **avant tout envoi** puis
  `Outbox.enqueue(AttentionSet { client_op_id = UUID })` ; mêmes actions par `.accessibilityAction(named:)` ;
  `NeedsYouCard` (« Oui », « Non » sans preuve ; « Oui, et ne plus demander » → `HumanGesture` ; propositions
  d'`approve`, portes `--human`, demandes des sous-agents dans la carte du fil parent).
- [ ] **Step 1 : tests rouges** : `agents_sorted_needs_you_first`, `snoozed_hidden_until_due`,
  `swipe_undo_sends_nothing`, `swipe_settle_sends_client_op_id`, `snooze_times`, `yes_once_no_biometric`,
  `widen_permission_needs_human`, `subagent_request_in_parent_card`, contrats `golden_activity_list_replays`,
  `golden_approval_answer_replays`, `golden_attention_set_replays` ; XCUITest `swipe_actions_in_accessibility_rotor`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « ios : agents de toutes les machines, glisser avec annulation, besoin de vous ».

### Task 8 : session terminal native — grille, historique, sélection, touches, rail, en direct, écho prédictif, taille

**Files :** Create `Nyris/Terminal/{TerminalView.swift,GridView.swift,GridModel.swift,TerminalInputView.swift,
KeyRow.swift,SmartRail.swift,Predictor.swift,TerminalModel.swift}` ; Test : `NyrisTests/Terminal/{GridModelTests.swift,
PredictorVectorsTests.swift,TerminalModelTests.swift,KeyRowTests.swift}`, `NyrisUITests/TerminalUITests.swift`.

**Interfaces :**
- Consumes : messages du terminal de J2 (`TerminalAttach` avec `observer` 15, `TerminalStreamItem`,
  `TerminalSnapshot`, `SnapshotChunk`, `FrameRow`, `Row`, `StyleRun`, `TerminalCursor`, `TerminalInput`,
  `TerminalResize`, `TerminalScrollback` → `Rows`, `TerminalDetach`, `TerminalExited`) ; `HostSession.stream`,
  `generation` ; `predict_vectors.json` (J11k1 T6) ; portée `read`.
- Produces : mêmes règles que J11k2 T7, formes iOS :
  - `GridView` (`UIViewRepresentable` sur une `UIView` qui dessine chaque ligne par Core Text, lignes mises en cache,
    JetBrains Mono du kit) ; pincer de 50 % à 200 % ; sélection à l'appui long, « Copier » (`UIEditMenuInteraction`) ;
  - `TerminalInputView: UIView, UIKeyInput` (`autocorrectionType = .no`, `autocapitalizationType = .none`,
    `spellCheckingType = .no`, `smartQuotesType = .no`, `smartDashesType = .no`, `smartInsertDeleteType = .no`) ; clavier
    matériel par `pressesBegan` (flèches, Échap, Ctrl) ; `KeyRow` en `inputAccessoryView` (mêmes séquences que J11k2 :
    `\x1b`, `\t`, `\x1b[Z`, `\x1b[A`…, Ctrl, Alt, ⇧ verrouillables, lus « Contrôle, verrouillé ») ; `SmartRail` ;
  - `Predictor.swift` : réécriture de `nyris_term::predict` (mêmes types, mêmes règles, 30 ms) ;
  - taille tenue (« Adapter le terminal au téléphone ») ; `read` → `observer`, ni saisie ni taille ; hors ligne grisé ;
    nouvelle génération → nouvelle attache, instantané (R11).
- [ ] **Step 1 : tests rouges** : `grid_applies_snapshot_and_rows`, `scrollback_2000_then_more`, `predict_vectors`,
  `predict_within_one_frame`, `key_row_sequences`, `ctrl_latch_combines`, `live_vs_line_mode`,
  `read_scope_observer_no_input`, `offline_input_disabled`, `reattach_after_generation`, `fit_sends_resize`,
  `no_fit_keeps_size`, `input_traits_no_autocorrect` ; XCUITest `terminal_zoom_bounds`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « ios : terminal natif, touches, rail, écho prédictif, taille tenue ».

### Task 9 : chat, onglets d'un espace, nouvel onglet, lancer un agent ; gestes humains par Face ID

**Files :** Create `Nyris/Chat/{ChatView.swift,ComposerView.swift,PermissionCard.swift,ModelChip.swift,ChatModel.swift,
CameraPicker.swift}`, `Nyris/Tabs/{TabsSheet.swift,NewTabSheet.swift,WorkspaceModel.swift}`,
`Nyris/Human/{HumanGesture.swift,HumanGestureSheet.swift}` ; Test : `NyrisTests/{Chat/ChatModelTests.swift,
Tabs/WorkspaceModelTests.swift,Human/HumanGestureTests.swift}`, `NyrisUITests/{ChatUITests.swift,TabsUITests.swift}`.

**Interfaces :**
- Consumes : flux du chat de J7 (`ChatAttach` avec `after_seq`, `ChatItem`, `ChatSend { message_id }`, `ChatRespond`,
  `ChatSetOptions`, commandes de l'agent, pièces jointes d'image ; noms à relire) ; `ChatMentionSearch` (J7d) ;
  `LayoutGet` (J4) ; `TerminalCreate` (J2) ; lancement d'agent (J6/J8, à relire) ; `HumanChallenge { method }` (268) →
  `Challenge { challenge, summary, expires_at_ms }` (134, J11b T1) ; `HumanProof` (R2) ; `LinkClient.humanMessage` (J11k1) ;
  `BiometricGate.signHuman` (T3) ; `Outbox`, `Draft` (T10).
- Produces : comme J11k2 T8 :
  - `ChatModel` (`send` → `Outbox.enqueue(ChatSend { message_id = UUID })`, un seul `message_id` par envoi ; `@`, `/` ;
    « Photo » par `PhotosPicker`, « Appareil photo » par `CameraPicker` (`UIImagePickerController`, `.camera`), image
    écrite dans le cache temporaire et effacée après envoi ; puce du modèle ; vue par défaut par appareil et par onglet) ;
  - `WorkspaceModel` + `TabsSheet` (groupes, sélection, « Fermer la sélection » confirmé, épinglés exclus) ;
    `NewTabSheet` (terminal ou agent, sans focus sur le bureau) ;
  - `HumanGesture.run(session:method:) async -> Outcome` : `method` encodé une fois (`serializedData()` d'un
    `Request` sans `id` ni `human_proof`) ; `HumanChallenge` → `Challenge` ; `HumanGestureSheet` montre `summary` tel
    quel, annoncé par VoiceOver (`AccessibilityNotification.Announcement`) avant l'invite ;
    `LinkClient.humanMessage(HumanMessageInput)` ; `BiometricGate.signHuman(message, reason: summary)` ;
    `session.requestProved(method:proof:)` ; annulation → rien d'envoyé ; `challenge_expired` → « Délai dépassé —
    Recommencer ».
- [ ] **Step 1 : tests rouges** : `transcript_from_after_seq`, `send_has_one_message_id`, `at_opens_mentions`,
  `slash_lists_agent_commands`, `photo_attached_as_image`, `view_default_per_tab`, `tabs_grouped`,
  `bulk_close_skips_pinned`, `launch_agent_request_shape`, `human_gesture_shows_daemon_summary`,
  `human_proof_method_bytes_exact`, `human_gesture_cancel_sends_nothing`, `challenge_expired_text`, contrats
  `golden_human_challenge_full_access_replays`, `golden_chat_send_replays`, `golden_chat_respond_replays`,
  `golden_layout_get_replays`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « ios : chat, onglets, lancer un agent, gestes humains par Face ID ».

### Task 10 : hors ligne — file du chat et des marques, brouillons, derniers messages (SwiftData)

**Files :** Create `Nyris/Offline/Outbox.swift`, `Nyris/Store/{OutboxItem.swift,Draft.swift,RecentItem.swift,
Schema.swift}` ; Modify `Nyris/Chat/ChatModel.swift`, `Nyris/Agents/AgentsModel.swift` ; Test :
`NyrisTests/Offline/OutboxTests.swift`, `NyrisTests/Store/{DraftTests.swift,RecentTests.swift,SchemaMigrationTests.swift}`.

**Interfaces :**
- Consumes : `HostSession` (T2) ; `ChatSend.message_id` (J7) ; `AttentionSet.client_op_id` (J11d).
- Produces : comme J11k2 T9 : `OutboxItem` (`@Model` : `seq` croissant, `hostId`, `kind` (`chat`, `attention`),
  `request: Data` (sans `id`), `clientId`, `createdAt`, `state`) ; `Outbox.enqueue(hostId:_:) throws` (seuls `ChatSend`
  et `AttentionSet`) ; envoi dans l'ordre de `seq` à chaque `.connected`, mêmes octets ; `Draft` ; `RecentItem` (200 par
  chat) ; `Schema.swift` : `VersionedSchema` v1 → v2 et `SchemaMigrationPlan` (v2 ajoute la file et les brouillons) ;
  saisie de terminal jamais en file.
- [ ] **Step 1 : tests rouges** : `chat_queue_in_order`, `chat_queue_dedup`, `marks_queued_with_op_id`,
  `terminal_input_never_queued`, `unknown_result_not_resent`, `drafts_survive_restart`,
  `recent_shown_while_reconnecting`, `schema_migration_v1_v2`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « ios : file hors ligne, brouillons, derniers messages ».

### Task 11 : notifications par l'assistant ntfy, liens profonds, réglages, nouvelle version

**Files :** Create `Nyris/Notify/{NtfyAssistantView.swift,NtfyModel.swift,NtfyKeychain.swift}`,
`Nyris/Links/DeepLinks.swift`, `Nyris/Settings/{SettingsView.swift,SettingsModel.swift,TroubleshootView.swift,
AboutView.swift}`, `Nyris/Update/UpdateCheck.swift` ; Test : `NyrisTests/Notify/{NtfyModelTests.swift,
NtfyKeychainTests.swift}`, `NyrisTests/Links/DeepLinksTests.swift`, `NyrisTests/Settings/SettingsModelTests.swift`,
`NyrisTests/Update/UpdateCheckTests.swift`, `NyrisUITests/NtfyAssistantUITests.swift`.

**Interfaces :**
- Consumes (J11d T1, T4) : `NotifyRegister { ntfy = NtfyTarget {} }` (276) → `NotifyRegistration { kind,
  ntfy_server, ntfy_topic, ntfy_subscribe_link }` (138, `ntfy_subscribe_link` = `ntfy://<hôte>/<sujet>`) ;
  `NotifyUnregister {}` (277) ; `NotifySettingsSet { optional NotifyPresence presence; bool hosts_set; repeated string
  hosts; optional bool detailed; optional string ntfy_server }` (278) ; `NotifyTest { device_id }` (279) ;
  `NotifyResolve { token }` (312) → `NotifyTarget { activity_event_id, workspace_id, terminal_id, chat_id, kind, expired
  }` (149) ; jeton `nyris://n/<26 caractères base32>` (J11d T4, 7 jours).
- Produces :
  - `NtfyModel` : par hôte connecté avec `notify.v1` : `NotifyRegister { ntfy }` → sujet et serveur ; sujet gardé par
    `NtfyKeychain` (`kSecClassGenericPassword`, service `io.nyris.ntfy`, compte `host_id`,
    `kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`, `kSecAttrSynchronizable = false`), jamais en SwiftData ni dans
    un journal ; étapes de l'assistant (table « Écrans et textes ») : « Installer ntfy » (lien de l'App Store relevé par
    la tâche), « S'abonner dans ntfy » (`ntfy_subscribe_link` selon l'écart 3) et « Copier le sujet » (presse-papiers
    local, expiration 2 min : `UIPasteboard.setItems(_:options: [.expirationDate, .localOnly])`), « Envoyer une
    notification d'essai » (`NotifyTest`) ; détail : désactivé par défaut, l'activer montre l'avertissement de la spec
    et demande « Activer quand même », puis `NotifySettingsSet { detailed = true }` ; serveur : `ntfy.sh` ou URL HTTPS
    (refus de `http://`) par `NotifySettingsSet { ntfy_server }`, puis réenregistrement, avec le rappel `upstream-base-url` ; « Retirer » une machine → `NotifyUnregister`, sujet
    effacé du trousseau.
  - `DeepLinks` : `nyris://pair?c=…` (T4) ; `nyris://n/<jeton>` → `NotifyResolve` sur chaque session connectée
    jusqu'à une réponse sans `expired` (`NotifyTarget` → agent, terminal, chat ou espace) ; `expired` partout → liste
    des agents, sans erreur bruyante ; `nyris://h/<host>/w/<espace>` ; hôte inconnu → machines.
  - Réglages (table commune) : apparence, langue (Réglages du système, lien `UIApplication.openSettingsURLString`),
    vue par défaut, terminal, notifications (par machine : `NotifySettingsSet { hosts_set, hosts, presence }`,
    défaut « Seulement quand je suis absent » ; assistant ntfy), Verrou, à propos (`CFBundleShortVersionString`,
    `LinkClient.shared.version()`), journal de connexion (T5), dépannage (réseau local, Tailscale, relais).
  - `UpdateCheck` : une fois par jour au premier plan, `GET https://api.github.com/repos/<RELEASES_REPO>/releases/latest`
    (`URLSession`, sans jeton, 10 s) ; `tag_name` plus récent → « Nouvelle version disponible — Mettre à jour » (ouvre la
    page de la publication ; SideStore se met aussi à jour par sa source) ; erreur → rien.
- [ ] **Step 1 : tests rouges** : `ntfy_generic_by_default` (premier enregistrement : `detailed` absent ou faux) ;
  `detail_needs_warning` (sans « Activer quand même », aucun `NotifySettingsSet`) ; `topic_in_keychain_only` (après
  enregistrement : sujet dans le trousseau, absent de SwiftData, de `UserDefaults` et du journal) ;
  `https_server_only` ; `unregister_on_remove` ; `resolve_unknown_token` ; `deep_link_routes` (golden
  `notify_resolve`) ; `settings_presence_sent` ; `update_compares_semver` ; `update_network_error_silent` ; contrat
  `golden_notify_register_ntfy_replays` ; XCUITest `ntfy_assistant_steps`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS (réception réelle : vérification manuelle).
- [ ] **Step 5 :** commit « ios : assistant ntfy, liens profonds, réglages, nouvelle version ».

### Task 12 : accessibilité, goldens, publication (IPA, source SideStore), bout en bout, `features.md`

**Files :** Create `NyrisTests/Contract/GoldenContractTests.swift`, `NyrisUITests/{AccessibilityUITests.swift,
EndToEndUITests.swift}`, `scripts/{build-ipa.sh,make-source.sh,e2e-host.sh}`, `.github/workflows/release.yml`,
`NOTICE.md` ; Modify les vues (libellés, actions, traits), `.github/workflows/ci.yml` (job `e2e`) ; dépôt `nyris` :
`docs/features.md` (branche à part).

**Interfaces :**
- Consumes : tout ce qui précède ; `goldens/` et `nyris-daemon-link-v1.0.0-macos-arm64.tar.gz` du kit (J11k1 T5) ;
  conclusion de la tâche 1 (`docs/sidestore.md`).
- Produces :
  - `GoldenContractTests` : un test par golden consommé ; `every_golden_has_a_test` ;
  - `AccessibilityUITests` : chaque écran → `try app.performAccessibilityAudit()` ; Dynamic Type
    `accessibilityExtraExtraExtraLarge` sans action tronquée ; « Réduire les animations » (argument de lancement de
    test qui force `UIAccessibility.isReduceMotionEnabled` côté app) respecté ; cibles ≥ 44 points ;
  - `build-ipa.sh` : `xcodebuild archive -scheme Nyris -configuration Release -destination 'generic/platform=iOS'
    CODE_SIGNING_ALLOWED=NO`, `Payload/Nyris.app` zippé en `Nyris-<version>.ipa` ;
  - `make-source.sh <version> <url de l'IPA> <taille>` : écrit `sidestore-source.json` au format de source AltStore
    (nom, identifiant, `apps[]` avec `bundleIdentifier` `io.nyris.ios`, `versions[]` : `version`, `date`,
    `downloadURL`, `size`, `minOSVersion` `17.0`, description, autorisations ; champs exacts relus sur la documentation
    d'AltStore par la tâche) ;
  - `release.yml` : sur étiquette `v*` : `fetch-core.sh --variant release`, `build-ipa.sh`, contrôle
    `release_ipa_has_no_test_host` (`nm` du binaire de l'app : aucun `nyris_link_test_host`), `make-source.sh`, IPA et
    `sidestore-source.json` attachés à la publication GitHub ; l'URL de la source (« dernière publication ») écrite dans
    `README.md` ;
  - `e2e-host.sh` + job `e2e` (macOS) : démon du kit avec `HOME`, `NYRIS_HOME`, `NYRIS_SECRET_STORE=file`
    temporaires, `nyris serve --bind 127.0.0.1 --no-pairing`, `nyris pair --mobile --address 127.0.0.1:6870 --json`
    sous `script -q` qui accepte ; URL passée au simulateur par argument de lancement de test.
- [ ] **Step 1 : accessibilité** : `audit_every_screen`, `dynamic_type_xxxl`, `reduce_motion`, `pair_code_spelled`,
  `key_row_named`, `targets_44pt` → rouges puis verts.
- [ ] **Step 2 : goldens** : `every_golden_has_a_test` et les contrats de T2 à T11 réunis ; `workflow_dispatch` avec
  `core_tag` rejoue tout contre une autre étiquette du protocole.
- [ ] **Step 3 : bout en bout** `j11l_end_to_end` (CI, `EndToEndUITests`) : le simulateur reçoit l'URL, s'appaire (code
  égal à celui de `nyris pair`), voit la machine « connectée », crée un terminal par « Nouvel onglet », tape `echo
  nyris` en « En direct », lit `nyris` ; envoie un message hors ligne (démon arrêté), le relance, le message part une
  fois ; `nyris pair revoke` → « révoqué » en moins de 2 s ; `NotifyRegister { ntfy }` rend un sujet, gardé dans le
  trousseau du simulateur.
- [ ] **Step 4 : publication** : `NOTICE.md` (swift-protobuf Apache-2.0, polices OFL, Orca MIT pour parcours et textes,
  `nyris-link` MIT, outils de CI cités) ; aide « Installer par SideStore » dans `README.md` (re-signature tous les 7
  jours, limite d'App ID, conclusion de la tâche 1) ; étiquette `v0.1.0` posée par le propriétaire après la fusion.
- [ ] **Step 5 : `docs/features.md`** (dépôt `nyris`, branche `j11l-features`) : lignes du tableau du début, état
  « premier » ou « second fusionné » selon J11k2.
- [ ] **Step 6 :** CI complète verte (`test`, construction Release, `e2e`) ; `swift format lint --strict` local ; commit
  « ios : accessibilité, goldens, publication SideStore, bout en bout ».

**Vérification manuelle (propriétaire, non faite par les agents) :** ajouter la source `sidestore-source.json` dans
SideStore, installer Nyris ; appairer par QR (même code sur le Mac) ; ouvrir un Claude, taper ; la taille du Mac
revient 5 s après la sortie ; accès complet : Face ID demandé, texte du démon lu par VoiceOver ; couper le Wi-Fi : la
session passe par Tailscale ou le relais ; assistant ntfy : s'abonner, notification d'essai reçue ; quitter l'app de
bureau : « Un agent a fini » arrive par ntfy, le toucher ouvre l'agent dans Nyris (`nyris://n/<jeton>`) ; révoquer le
téléphone depuis le Mac : coupé dans la seconde ; VoiceOver sur l'appairage et un terminal ; budgets du §6 relevés.
Essai à la main seulement, si le propriétaire le veut : `nice -n 10 xcodebuild -jobs 3 -scheme Nyris -destination
'platform=iOS Simulator,name=iPhone 16' build` sur son Mac.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Atelier iOS (fichiers, git, revue et PR, nouvel espace, Tâches, historique, confier, poursuivre, commandes rapides, comptes et usage, MCP, machine, liens d'invite) | J11n |
| Widgets WidgetKit, Live Activities locales, feuille de partage, raccourcis, dictée, lecture à voix haute, iPad (`NavigationSplitView`, clavier matériel) ; selon la conclusion de la tâche 1 (`docs/sidestore.md`) | J11n |
| APNs et mises à jour à distance des Live Activities si un compte Apple est pris | §14, Q2 ; J11n |
| Puce « Taille tenue » sur le bureau, écho prédictif de l'app de bureau | J11e |

## Self-review

- **Couverture de la spec** : R27 → 1 (sonde, table de décision, vérification à la main) ; §5.28 « Socle commun » :
  cœur, swift-protobuf → 2 ; clés et Verrou → 3 ; vie de l'app → 5 ; cache local et protection → 4, 10 ; plateformes et
  langues → 2, 11 ; distribution par une source AltStore / SideStore → 12 ; nouvelle version → 11 ; tests de contrat →
  2, 12. « Piloter » : appairage et « Nouvel appareil » → 4 ; machines, rebond, journal → 5 ; espaces → 6 ; agents →
  7 ; terminal → 8 ; chat, onglets, lancer, gestes humains → 9 ; hors ligne → 10 ; notifications (assistant ntfy, détail
  explicite, `nyris://n/<jeton>` par R24) et réglages → 11. §7 → 3, 9, 12 ; §6 → 8 (écho, test), 12 (relevés) ; §9
  « Apps mobiles » → 2 à 12.
- **Types** : `HostSession`, `Outcome`, `CoreBridge` (2) repris de 3 à 12 ; `DeviceKeys`, `BiometricGate`, `CoreSigner`
  (3) en 4 et 9 ; `HostRecord` (4) en 5, 10 ; `HumanGesture` (9) en 4, 7 ; `Outbox` (10) en 7, 9 ; noms de J11k1
  (`LinkClient`, `LinkEvent`, `SignPurpose`, `SignResult`, `LinkCoreError`, messages de la section `// J11k1` de `link.proto`) identiques à son
  plan ; tests nommés comme ceux de J11k2 pour une même règle (une règle, un nom, deux apps).
- **Review Focus** : six scénarios, chacun relié à son test.
- **Proportion** : signatures, valeurs, textes et assertions ; aucun corps de fonction.
