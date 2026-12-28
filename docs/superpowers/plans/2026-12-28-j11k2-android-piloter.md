# J11k2 — Android : socle et piloter : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** treizième plan de J11 dans l'ordre du §10 (**… → J11k1 → (J11k2 ∥ J11l) → (J11e ∥ J11f) → (J11m ∥ J11n)
…**), 11 tâches, **en parallèle de J11l** (iOS), chacun avec un seul agent lourd. Il vit dans le dépôt
**`nyris-android`** (Kotlin, Jetpack Compose, MIT). **Repli (§14, Q1)** : si ce dépôt n'existe pas quand le plan part, tout
ce qui suit vit dans `mobile/android/` du dépôt `nyris` (mêmes chemins sous ce préfixe, workflow
`.github/workflows/android.yml` au lieu de `.github/workflows/ci.yml` et `release.yml`), sur une branche partie de
`main` après la fusion de J11k1 ; un `git subtree split` le sortira plus tard. Il part de l'étiquette **`link-v1.0.0`**
du dépôt `nyris` (posée à la fusion de J11k1) : il prend l'AAR `nyris-link`, le kit (`proto/`, goldens, thèmes, polices,
vecteurs de l'écho) et les binaires du démon de cette publication, jamais du code du dépôt `nyris`. Le dépôt `nyris` ne
reçoit de ce plan qu'une branche à part pour `docs/features.md` (tâche 11).

**Goal :** « piloter » (spec §5.28) : un téléphone Android 11 et plus, sans Google Play Services, s'appaire à un hôte par
QR, code collé ou lien, confirme le code à 6 chiffres, liste ses machines (et celles qu'elles joignent) avec leur chemin
et le journal de connexion, voit les espaces et tous les agents (« a besoin de vous » en tête, glisser pour classer ou
reporter), ouvre un terminal natif et un chat d'agent, lance un agent, accorde l'accès complet par biométrie, garde ses
envois de chat et ses marques hors ligne, reçoit des notifications chiffrées par UnifiedPush ; l'APK signé est publié
sur les publications GitHub.

**Architecture :** une app Gradle à un module `app/`, paquet `io.nyris.android` :
- `core/` : `CoreBridge` (unique consommateur de `LinkCore`, aiguille les rappels par poignée), `HostSession` (une
  session par hôte : `Request.id`, requêtes en vol, générations, flux), `Outcome`, `Sessions` (ouvre et ferme selon le
  premier plan) ;
- `keys/` : `DeviceKeys` (Keystore), `CoreSigner` (répond à `on_sign`), `BiometricGate`, `KeyHw` ; `lock/` : `AppLock`,
  `LockScreen` ;
- `store/` (Room) : `AppDatabase`, tables `hosts`, `outbox`, `drafts`, `recent_items`, `notify_seen`, `trace_log` ;
- écrans : `onboarding/`, `pair/`, `hosts/`, `spaces/`, `agents/`, `terminal/`, `chat/`, `tabs/`, `human/`,
  `settings/` ; `offline/Outbox` ; `push/` (UnifiedPush) ; `links/DeepLinks` ; `update/UpdateCheck` ; `theme/` ;
- `scripts/fetch-core.sh` + `core.lock` (étiquette et sommes SHA-256 des artefacts) ; `.github/workflows/{ci.yml,
  release.yml}` ; `fastlane/` (publication Play, désactivée sans secret).

**Tech Stack :** Kotlin, Jetpack Compose (BOM), Android Gradle Plugin, Gradle Kotlin DSL ; `minSdk 30`, `targetSdk` la
dernière stable ; Wire (Apache-2.0) ; Room, Lifecycle, Navigation Compose, `androidx.biometric`, CameraX (Apache-2.0) ;
ZXing `core` (Apache-2.0, décodage du QR, **sans Google Play Services ni ML Kit**) ; connecteur UnifiedPush
`org.unifiedpush.android:connector` (Apache-2.0) ; JUnit 4, Turbine (Apache-2.0), Compose UI Test, Espresso et
Accessibility Test Framework (Apache-2.0) ; fastlane (MIT, outil de CI). AAR `nyris-link` (J11k1, étiquette
`link-v1.0.0`). Chaque version : la dernière stable au moment de la tâche 1, écrite dans `gradle/libs.versions.toml`,
licence relevée sur la page de l'artefact et notée au rapport ; aucune écrite de mémoire. Kotlin, Gradle et AGP ne sont
pas livrés.

**Spec :** `docs/superpowers/specs/2026-12-28-j11-relay-distant-mobile-design.md`. Sections utilisées : §3 (dépôts,
apps : Wire, UnifiedPush ; « Machine du propriétaire ») ; §4 « Notifications », « Technique des apps » ; §5.3 (clés du
téléphone) ; §5.5 gardes 4 et 5 ; §5.8 (appairage côté appareil, `pairing_*`) ; §5.10 (portées : `read` sans saisie) ;
§5.11 (gestes humains, preuve sur les octets) ; §5.12 (rebond) ; §5.14 (chemins, traces) ; §5.16 « Android :
UnifiedPush », présence, retrait, classer et reporter ; §5.19 (taille tenue, écho prédictif) ; §5.28 « Socle commun » et
« Piloter » ; §5.33 « Apps mobiles » ; §6 (budgets des apps) ; §7 « Téléphones », « Gestes humains » ; §8 « Téléphone
volé » ; §9 « Apps mobiles » ; §10 ligne J11k2 ; §11 ; §14 Q1, Q2, Q6 ; §15 R2, R6, R11, R37, R38.

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone
`/tmp/claude-0/-home-user-nyris/3a01bde6-499f-510e-8503-14e130a67d4a/scratchpad/refs/orca` : `mobile/app/pair-scan.tsx`,
`mobile/app/h/[hostId]/index.tsx`, `mobile/app/h/[hostId]/edit.tsx`, `mobile/src/{agents,session,terminal,drafts,
notifications}` (parcours d'écrans, rangée de touches, « rail intelligent », textes : aucun code React repris).
T3Code (MIT) n'a pas été lu (spec, en-tête) : glisser avec annulation, demandes des sous-agents, appareil photo sont
conçus d'après `docs/features.md`. Notices dans `NOTICE.md` du dépôt (tâche 11).

**Écarts du plan avec la spec :**
1. Ruling: **aucune bibliothèque Play Core : installée par Google Play (`getInstallSourceInfo`), l'app propose la
   nouvelle version par la fiche Play (`market://details?id=…`) ; sinon par la publication GitHub (API publique, sans
   jeton)** — pourquoi : la bibliothèque de mises à jour dans l'app de Play n'est ni MIT, ni Apache-2.0, ni BSD (§3,
   anti-objectif de licences) ; « présence du Play Store » (l. 657) reste servie — coût si faux : une mise à jour Play
   passe par la fiche au lieu d'une feuille dans l'app.
2. Ruling: **une instance UnifiedPush par hôte (`instance = host_id`), donc un point de livraison et une clé VAPID par
   hôte** — pourquoi : le connecteur prend une clé VAPID par enregistrement et chaque hôte signe ses envois (R16) —
   coût si faux : quelques enregistrements de plus chez le distributeur.
3. Ruling: **la notification de progression d'un agent au travail est une notification en cours ordinaire ; sa
   promotion en Live Update d'Android 16 vient avec J11m (l. 662)** — pourquoi : §11 range la l. 662 en J11m ; « Piloter »
   ne demande que les canaux, le retrait et l'état de progression — coût si faux : aucun.
4. La pastille de pression d'une machine (§5.28 « Machines ») attend le contrat `hosts.v1` de J11e (`HostPressureWatch`,
   283), fusionné après ce plan : → J11m (l. 677). Les clés partagées par tous les hôtes viennent de J11k1 (écart 3).

## Numéros (table fixe du §10, recopiée ; J11k2 n'en prend aucun)

| Ressource | J11a2 | J11b | J11c | J11d | J11e | J11f | J11g | J11h | J11i | J11j | Réserve |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `Request` | 260–262, 319 (champ) | 263–272 (269 non utilisé) | 273–275 | 276–282, 312 | 283–289 | 290–299 | 300–302 | 303–305, 311 | 306–307 | 308–310 | 313–318 |
| `Response` | 130–131 | 132–136 (135 non utilisé) | 137 | 138–139, 149 | 140–141 | 142–144 | 145 | 146 | 147 | 148 | 150–154 |
| `Event` | 45 | 46–47 | — | — | 48–50 | 51 | — | — | — | — | 52–54 |
| `AppCommand` | — | 30 | — | — | 31–32 | — | — | — | — | — | 33–34 |
| Champs partagés | `Hello.delegation` 17, `HelloAck.link` 18, `Device` 17–26, `Status` 22–23, `Error` 16–17, `TerminalInfo.opened_by` 40, `ClientKind.PEER` 14, `RejectReason` 14–16, `TerminalAttach.observer` 15 | `Hello.tunnel` 18 | — | activité de J10 1010–1011 | `TerminalInfo.pilot` 38, `Checkout` 23–24 | `Hello.bridge` 19, `HelloAck.bridge_nonce` 19 | — | travailleur de J10 1010–1011 | `TerminalInfo.parked` 39, lancement du pty-host (§3) | `Workspace` 64–65, `WorkspaceCreate` 33 | voir §3 |
| Migration | `0016_link_hosts.sql` | — | — | — | — | — | — | — | — | — | — |
| Capacité | `link.v1` | `link.v1` | `link.relay.v1` | `notify.v1` | `hosts.v1` | `ssh.v1` | `wsl.v1` | `federation.v1` | `load.v1` | `environments.v1` | — |

**Règles** (§10) : les plans mobiles n'ajoutent aucun numéro ; un manque découvert ici s'écrit comme amendement au plan
du dépôt `nyris` qui possède la capacité, dans son bloc ou la réserve, avant l'étiquette suivante ; jamais de
débordement. **Ce que J11k2 consomme** (Wire, depuis `proto/` du kit) : `Request` 265 `pair_decision`, 268
`human_challenge`, 270 `remote_host_list`, 276 `notify_register`, 277 `notify_unregister`, 278 `notify_settings_set`,
279 `notify_test`, 281 `attention_set`, 312 `notify_resolve` ; `Response` 134 `challenge`, 136 `remote_hosts`, 138
`notify_registration`, 149 `notify_target` ;
`Event` 45 `link_changed`, 46 `pair_pending`, 47 `remote_hosts_changed` ; champs `HelloAck.link` 18, `Request.human_proof`
319, `TerminalAttach.observer` 15, `Error.host_id` 16, `Error.retry_after_ms` 17, `Status.machine_name` 23, activité de
J10 `snoozed_until` 1010, `settled_at` 1011 ; messages de la section `// J11k1 (interface C)` de `link.proto` (sans numéro du coordinateur) ; requêtes de
J0 à J10 nommées dans chaque tâche.

## Lignes de `docs/features.md`

Règle de J11 pour les lignes partagées avec J11l : le premier fusionné des deux écrit `[~]` « Android (J11k2) ; iOS :
J11l » ; **le second** passe à `[x]` si plus rien n'attend un autre plan, sinon garde `[~]` avec le renvoi.

| Ligne | Ce qui la sert | Tâche qui la coche | État visé |
|---|---|---|---|
| 577 écho prédictif | T7 (vecteurs de J11k1) | T11 | `[~]` « téléphones ; app de bureau : J11e » (J11e coche) |
| 621 appairage LAN, Tailscale, direct | T3 | T11 | `[x]` au second de J11k2, J11l |
| 622 `[cloud]` appairage par le relais | T3 (chemin relais de l'offre) | T11 | `[x]` « remplacé : relais auto-hébergé » au second |
| 623 taille tenue par le téléphone | T7 | T11 | `[~]` « téléphones ; puce du bureau : J11e » |
| 624 plusieurs hôtes, modifier sans réappairer | T4 | T11 | `[x]` au second |
| 627 agents de toutes les machines | T6 | T11 | `[x]` au second |
| 628 espaces, accueil d'une machine | T5 | T11 | `[x]` au second |
| 629 terminal | T7 | T11 | `[x]` au second |
| 630 chat | T8 | T11 | `[x]` au second |
| 631 file hors ligne, brouillons | T9 | T11 | `[x]` au second |
| 632 onglets | T8 | T11 | `[x]` au second |
| 638 lancer un agent, confier | T8 (lancer) | T11 | `[~]` « confier : J11m, J11n » |
| 649 `[cloud]` notifications | T10 | T11 | `[x]` « remplacé : UnifiedPush, ntfy ; APNs : §14 Q2 » au second |
| 651 réglages | T10 | T11 | `[~]` « navigateur : J12 ; voix : J11m, J11n » |
| 652 accueil | T3 | T11 | `[x]` au second |
| 653 nouvelle version mobile | T10 | T11 | `[x]` au second |
| 657 modules natifs | T10 (retrait, marges, présence de Play) | T11 | `[x]` « gzip remplacé par le protobuf binaire » au second |
| 658 outils de publication | T11 (CI, APK, AAB, `fastlane`) | T11 | `[~]` « fiche Play : §14 Q2 » |
| 675 file hors ligne, classer et reporter | T6, T9 | T11 | `[x]` au second (démon : J11d) |
| 676 glisser avec annulation | T6 | T11 | `[x]` au second |
| 678 demandes des sous-agents | T6 | T11 | `[x]` au second |
| 680 appareil photo | T8 | T11 | `[x]` au second |
| 682 environnements, diagnostic à traces | T4 | T11 | `[x]` au second (traces : J11c) |
| 683 approuver un appareil depuis le téléphone | T3 | T11 | `[x]` au second (démon : J11b) |
| 687 client natif à runtime partagé | T1 | T11 | `[x]` au second |

## Écrans et textes communs (contrat partagé avec J11l)

Les deux apps montrent les mêmes écrans et les mêmes textes (français par défaut, anglais dans `values-en/` ;
pluriels du système). J11l reprend cette table telle quelle ; un texte changé ici est changé là-bas dans la même
semaine (relu à la fusion du second).

| Écran | Textes et éléments |
|---|---|
| Accueil (premier lancement) | 1 « Pilotez vos agents depuis ce téléphone » ; 2 « Appairer une machine » ; 3 « Notifications » ; « Passer », « Continuer » |
| Verrou | « Nyris est verrouillé », « Déverrouiller » |
| Appairer | « Scanner le QR », « Coller un code », « Ce QR n'est pas un code Nyris » ; confirmation : « <machine> (<OS>) », chemins (« Wi-Fi », « Tailscale », « relais »), portée (« Lecture seule », « Contrôle »), champ « Nom de ce téléphone », « Appairer » ; puis « Code 482 913 — vérifiez qu'il s'affiche sur la machine », « Le code est le même », « Annuler », « En attente de l'acceptation… » |
| Erreurs d'appairage | `pairing_expired` « Ce code a expiré » ; `pairing_used` « Ce code a déjà servi » ; `pairing_refused` « Appairage refusé » ; `pairing_burned` « Trop d'essais : demandez un nouveau code » ; `pairing_contested` « Deux appareils ont utilisé ce code : appairage annulé » ; `pairing_kind_mismatch` « Ce code est pour un ordinateur » ; `pairing_suspended` « Appairage suspendu sur cette machine pendant une heure » ; injoignable « Machine injoignable — vérifiez le réseau, Tailscale ou le relais » |
| Machines | nom ou surnom, OS, état (« connectée », « connexion… », « hors ligne — Reconnecter », « trop ancienne »), chemin (« Wi-Fi », « Tailscale », « relais »), « par <machine> » pour un rebond ; « ⋯ » : « Modifier », « Connecter », « Retirer » (« Retirer ici ne révoque pas ce téléphone sur la machine ») ; « Journal de connexion » |
| Journal de connexion | une ligne par étape : identifiant de trace, chemin, étape, durée, erreur ; « Copier » |
| Accueil d'une machine | projets, groupes, espaces ; pastilles d'agents en icône **et** mot (« au travail », « attend », « fini ») |
| Agents | sections « Besoin de vous », « Au travail », « Finis » ; « Marquer comme lu » ; glisser : « Classer », « Plus tard » (« Dans 1 heure », « Ce soir », « Demain »), « Archiver » ; barre « Classé — Annuler » |
| Besoin de vous | question ou permission : « Oui », « Non », « Oui, et ne plus demander » ; proposition : « Approuver », « Refuser » ; porte : « Valider » ; demande d'un sous-agent : « Demande de <sous-agent> » dans la carte du fil parent |
| Terminal | rangée : « Échap », « Tab », « ⇧Tab », « ← », « ↑ », « ↓ », « → », « Ctrl », « Alt », « ⇧ » ; rail : « 1 », « 2 », « y », « continue » ; « En direct » / « Ligne » ; hors ligne : « Hors ligne — la saisie reprendra à la reconnexion » ; lecture seule : « Lecture seule » |
| Chat | transcription sans bulles, outils repliés ; composer : « Message », `@`, `/`, « Photo », « Appareil photo », puce du modèle ; envoi en file : « En attente du réseau » |
| Onglets | « Besoin de vous », « Au travail », « Au repos » ; « Fermer la sélection » (« Fermer 3 onglets ? », épinglés exclus) ; « Nouvel onglet » : « Terminal », « Agent » (agent, modèle, invite), « Lancer » |
| Geste humain | le résumé rendu par le démon, tel quel ; « Confirmer avec la biométrie » ; « Annuler » |
| Nouvel appareil | « Nouvel appareil : <nom> (<genre>) — code 482 913 » ; « Accepter » (biométrie), « Refuser » |
| Résultat inconnu | « Résultat inconnu : la connexion a changé pendant l'envoi » |
| Réglages | « Apparence » (« Clair », « Sombre », « Système ») ; « Langue » ; « Vue par défaut » (« Chat », « Terminal ») ; « Terminal » (taille, police, touches, « Écho prédictif » : « Désactivé », « Automatique », « Toujours » ; « Adapter le terminal au téléphone ») ; « Notifications » (par machine ; « Toujours », « Seulement quand je suis absent », « Jamais ») ; « Verrou » ; « À propos » (versions de l'app, du cœur, du protocole) ; « Journal de connexion » ; « Dépannage » ; « Nouvelle version disponible — Mettre à jour » |

Direction « Atelier » (§5.33) : thème `AtelierTheme.kt` du kit ; graphite `#0e0f11`, barre `#121316`, **un seul accent
ambre `#e0a458`** (focus, « Besoin de vous » non lu, setup en cours) ; aucune bulle de chat ; police du terminal
JetBrains Mono, interface Geist (polices du kit, OFL) ; état en icône **et** en mot.

## Fusion des fichiers partagés

| Fichier | J11k2 | J11l |
|---|---|---|
| `docs/features.md` (dépôt `nyris`, branche à part) | lignes du tableau ci-dessus | mêmes lignes ; le second fusionné passe les cases partagées à `[x]` |
| Repli (`mobile/` du dépôt `nyris`) : `.github/workflows/` | `android.yml` | `ios.yml` |
| Table « Écrans et textes communs » | source | reprise |

## Carte du parallélisme

Un seul agent lourd pour ce dépôt. Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10 → 11**, en série. Les tests JVM
(`testDebugUnitTest`, avec la bibliothèque du cœur pour l'hôte et le faux hôte) tournent sur la machine si le SDK est
installé ; les tests d'émulateur (`connectedDebugAndroidTest`) tournent **en CI seulement**.

| Phase | Tâches | Fichiers touchés |
|---|---|---|
| 1 | 1, 2 | racine Gradle, `scripts/`, `core.lock`, `.github/workflows/`, `app/src/main/kotlin/io/nyris/android/{core,keys,lock,store,theme}/` |
| 2 | 3, 4, 5 | `onboarding/`, `pair/`, `hosts/`, `spaces/`, `AndroidManifest.xml` |
| 3 | 6, 7, 8 | `agents/`, `terminal/`, `chat/`, `tabs/`, `human/` |
| 4 | 9, 10 | `offline/`, `store/`, `push/`, `links/`, `settings/`, `update/` |
| 5 | 11 | tous les écrans (accessibilité), `app/src/test/…/contract/`, `app/src/androidTest/…/EndToEndTest.kt`, `fastlane/`, `NOTICE.md` ; `docs/features.md` du dépôt `nyris` |

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J11k2.

**Socle**
- « **Plateformes** : Android 11 (API 30) et plus, sans Google Play Services requis ; iOS 17 et plus (iPadOS compris).
  Kotlin + Jetpack Compose ; Swift + SwiftUI. Français et anglais, textes à part, pluriels du système. »
- « **Ce que les apps ne font jamais** : aucune cryptographie à elles ; le cœur leur demande seulement une **signature**
  d'empreinte avec la clé du Keystore ou du Secure Enclave. Le protobuf est décodé nativement (Wire, swift-protobuf)
  depuis `proto/` à l'étiquette. »
- « **Vie de l'app** : liens ouverts au premier plan seulement ; 30 s de grâce en arrière-plan ; reprise immédiate au
  retour ; les notifications arrivent sans lien (§5.16). »
- « **Cache local** : SQLite du système (Room sous Android, SwiftData sous iOS) pour les derniers messages, la liste des
  machines et des agents, les brouillons et la file hors ligne ; protégé par le chiffrement du système (iOS
  `completeUntilFirstUserAuthentication`, Android FBE) et caché par le Verrou. »
- « **Distribution** : Android sur Google Play (§14, Q2) et APK signé sur les publications GitHub […]. La CI construit
  l'APK, l'AAB et l'IPA non signée ; les clés de signature sont des secrets de la CI (§14, Q6), jamais dans un dépôt.
  `fastlane` (MIT) pour la publication Play (l. 658). »

**Clés, verrou, gestes humains**
- « **Téléphone : deux clés non exportables.** Ruling: **la clé de lien (preuve `auth`) ne demande aucune vérification
  par usage, utilisable après le premier déverrouillage ([…] Android sans authentification de l'utilisateur, StrongBox
  s'il existe) ; la clé humaine (preuve `human`) exige la biométrie à chaque usage ([…] Android `BIOMETRIC_STRONG` à
  délai 0 lié à l'objet cryptographique) ; le code du téléphone n'est admis pour la clé humaine que si aucune
  biométrie n'est enrôlée à l'appairage, ce que `key_hw` note et que la liste des appareils affiche** ». « Clé publique
  enregistrée en SEC1 non compressée (`04‖X‖Y`) ; l'app Android convertit le SubjectPublicKeyInfo du Keystore. »
- « Ruling: **« Verrou » est l'écran de verrouillage de l'app, actif par défaut : après 5 minutes en arrière-plan,
  l'app se cache (cache des messages et brouillons compris) jusqu'à une biométrie ; la clé de lien ne demande rien par
  usage ; la clé humaine demande la biométrie à chaque geste humain** ».
- R2 : « une requête prouvée laisse `Request.method` vide et met dans `human_proof.method` l'encodage d'un `Request`
  qui n'a que son `oneof` (ni `id`, ni `human_proof`) ». « Réponses ordinaires (« Oui » une fois, « Non », courrier,
  portes `--human`, `ApprovalAnswer` de J10) : `control` de genre humain, sans preuve ».
- « **Gestes humains** : l'invite biométrique dit l'action en clair (« Lancer Claude en accès complet dans api-fix, sur
  mac-mini »), lue par le lecteur d'écran avant la biométrie. »

**Piloter**
- « Ruling: **messages de chat et marques d'attention en file, envoyés dans l'ordre à la reconnexion et dédoublonnés
  (`message_id`, `client_op_id`) ; brouillons gardés sur l'appareil ; derniers messages montrés au relancement ; la
  saisie de terminal ne se met jamais en file (rangée grisée « hors ligne »)** ».
- « Ruling: **une requête en vol sur l'ancien chemin n'est jamais renvoyée : son résultat est « inconnu », montré tel
  quel, sauf les envois dédoublonnés (§5.5)** ».
- R11 : « une bascule ouvre une nouvelle session du protocole ; le client se rattache à chaque terminal par
  `TerminalAttach` et reçoit un instantané (pas de reprise par numéro de séquence) ; chat par `after_seq` de J7 ».
- « Un appareil `read` n'est jamais pilote. » « Réglage du téléphone « Adapter le terminal au téléphone » (oui par
  défaut) ; non : grille rognée avec zoom. »
- « Ruling: **chaque notification est chiffrée par le chiffrement Web Push (RFC 8291, `aes128gcm`) vers la clé que
  l'app fournit à l'enregistrement, comme UnifiedPush le recommande ; le clair porte `{host_id, compteur, instant, type,
  titre, corps, lien profond}` ; l'app rejette un compteur déjà vu** ». (Le déchiffrement est fait par le connecteur
  UnifiedPush : aucune primitive dans le code de l'app.)

**Accessibilité et apparence**
- « **Téléphones** : VoiceOver et TalkBack sur tous les écrans ; tailles de texte du système (Dynamic Type, échelle de
  police Android) hors de la grille du terminal, qui a son zoom ; cibles de 44 points (48 dp) au moins ; état des
  agents en mot ; rangée de touches du terminal nommée (« Contrôle, verrouillé ») ; actions de glisser aussi dans le
  menu d'accessibilité (actions personnalisées) ; « Réduire les animations » respecté ».
- Direction « Atelier » (§5.33) : graphite `#0e0f11`, barre de gauche `#121316`, un seul accent ambre `#e0a458` réservé
  au focus, au non-lu, à un setup en cours et à la ligne de dépôt. La règle « toute taille fixe par
  `nyris_ui::zoom::scaled` » vaut pour l'app de bureau ; ici, toute taille est en `dp`/`sp` (mise à l'échelle par le
  système), jamais en pixels.

**Budgets** (§6, relevés, notés au rapport de la tâche 11) : « App mobile, démarrage à froid jusqu'à la liste des
machines ≤ 1 s » ; « Reconnexion d'un téléphone revenu au premier plan jusqu'à l'état à jour ≤ 1 s sur Wi-Fi ou
Tailscale » ; « Première image d'un terminal ouvert sur le téléphone ≤ 300 ms sur Tailscale » ; « Écho prédictif, frappe
jusqu'à l'affichage ≤ 16 ms (une image) » (test).

**Sécurité** : aucun secret en base Room, journal (`Log`, `on_log`), argument d'intent ou variable d'environnement ;
le `psk` d'une offre ne vit qu'en mémoire le temps de l'appel au cœur ; aucun point UnifiedPush complet ni identifiant
d'appareil entier dans un journal (8 caractères) ; `android:allowBackup="false"` et règles d'extraction de données
vides (une sauvegarde ne copie ni base ni réglages).

**Machine et tests**
- « Au plus deux agents lourds pendant la construction ; les apps mobiles se construisent en CI (runners GitHub). »
  Avant toute construction locale : `uptime` ; si la charge dépasse `sysctl -n hw.ncpu`, attendre et prévenir.
- **Portes** (chaque tâche) : local, si le SDK est installé, `nice -n 10 ./gradlew --max-workers=3 lint
  testDebugUnitTest` ; CI : `./gradlew lint testDebugUnitTest connectedDebugAndroidTest` (émulateur API 30 et dernière
  API, `x86_64`). Commande par défaut des Steps 2 et 4 quand une tâche n'en écrit pas : `nice -n 10 ./gradlew
  --max-workers=3 :app:testDebugUnitTest --tests '<classes de la tâche>'` (FAIL puis PASS), puis la CI de la branche
  (lue par `gh run watch --exit-status`) pour les tests d'émulateur. Aucun émulateur ni appareil lancé sur la machine
  du propriétaire par un implémenteur.
- Tests : vues-modèles (JUnit, `kotlinx-coroutines-test`, temps virtuel), file hors ligne, goldens du protocole contre
  le faux hôte de `nyris-link` (feature `test-host`, bibliothèque de l'hôte du kit), Compose UI Test, vérifications
  d'accessibilité (`enableAccessibilityChecks()`, Accessibility Test Framework). Attente d'un état réel avec échéance
  (`withTimeout`, `waitUntil`), jamais de `Thread.sleep` ni de `delay` fixe hors du temps virtuel ; aucun faux hôte ni
  processus laissé.
- Actions GitHub épinglées par SHA de commit ; dépendances Apache-2.0, MIT, BSD, ISC ou OFL (polices) seulement ;
  GPL, LGPL, AGPL, MPL interdites. Aucun code GPL lu. Aucune commande réseau par l'implémenteur hors de la CI et du
  script de récupération du kit (sommes vérifiées).

## Review Focus

1. **Une clé humaine utilisable sans biométrie** (ou après un changement d'empreintes) : signature refusée sans
   `BiometricPrompt` lié ; biométrie changée → « La biométrie a changé : réappairez vos machines ». → tâche 2
   (`human_key_requires_strong_biometric`, `human_key_invalidated_on_enrollment`).
2. **Un geste humain dont le texte ou les octets diffèrent de l'action** : l'écran montre le résumé du démon pour les
   octets de `HumanChallenge.method`, et la requête prouvée envoie exactement ces octets. → tâche 8
   (`human_gesture_shows_daemon_summary`, `human_proof_method_bytes_exact`).
3. **Une touche rejouée après une coupure** : aucune saisie de terminal en file ; chat et marques dédoublonnés. →
   tâche 7 (`offline_input_disabled`), tâche 9 (`terminal_input_never_queued`, `chat_queue_dedup`).
4. **Une requête renvoyée après une bascule** : génération nouvelle → requêtes en vol « résultat inconnu », jamais
   renvoyées ; flux rattachés par instantané. → tâche 1 (`generation_marks_pending_unknown`), tâche 9
   (`unknown_result_not_resent`), tâche 7 (`reattach_after_generation`).
5. **Une notification rejouée ou d'un autre hôte** : compteur déjà vu rejeté ; `host_id` inconnu ignoré. → tâche 10
   (`notify_replay_rejected`, `notify_unknown_host_ignored`).
6. **Ce qu'un voleur voit** : après 5 min en arrière-plan, rien (ni cache, ni brouillons, ni aperçu des applications
   récentes) jusqu'à une biométrie. → tâche 2 (`lock_after_5min`, `lock_hides_content`, `recents_preview_hidden`).

---

### Task 1 : projet Android, CI, kit à l'étiquette, Wire, thème, `CoreBridge` et `HostSession`

**Files :** Create `settings.gradle.kts`, `build.gradle.kts`, `gradle/libs.versions.toml`, `gradle/wrapper/*`,
`core.lock`, `scripts/fetch-core.sh`, `app/build.gradle.kts`, `app/src/main/AndroidManifest.xml`,
`app/src/main/kotlin/io/nyris/android/{MainActivity.kt,NyrisApp.kt,core/{CoreBridge.kt,HostSession.kt,Outcome.kt},
theme/NyrisTheme.kt}`, `app/src/main/res/{values,values-en}/strings.xml`, `app/src/main/res/xml/
{data_extraction_rules.xml,backup_rules.xml}`, `.github/workflows/{ci.yml,release.yml}`, `README.md`, `LICENSE` (MIT),
`.gitignore` ; Test : `app/src/test/kotlin/io/nyris/android/core/{HostSessionTest.kt,FetchCoreTest.kt}`,
`theme/ThemeTest.kt`.

**Interfaces :**
- Consumes : `LinkCore`, `NativeLink`, `Codes`, `SignPurpose` (J11k1 T3, AAR `nyris-link` / `nyris-link-testing`) ;
  `nyris.v1.{KnownHost,ClientInfo,CoreStatus,LinkStatus,PairStatus,PairDevice,HumanMessageInput}` (J11k1 T1, section `// J11k1` de `link.proto`) ; kit `nyris-mobile-kit-link-v1.0.0.zip`
  (`proto/`, `themes/AtelierTheme.kt`, `fonts/`, `goldens/`, `predict_vectors.json`) ; bibliothèque de l'hôte
  `nyris-link-host-testing-*.zip` (J11k1 T5) ; `Envelope`, `Request`, `Response`, `Event`, `StreamData`, `HelloAck`,
  `Error` (J0, `worktree.proto`).
- Produces :
  - `core.lock` : `tag=link-v1.0.0` puis une ligne `<sha256>  <artefact>` par artefact utilisé ; `fetch-core.sh
    [--variant release|testing]` télécharge depuis la publication de l'étiquette, vérifie chaque somme (écart → sortie
    1, fichier effacé), décompresse dans `build/core/` (ignoré par git) ; Gradle : tâche `fetchCore` dont dépendent
    `preBuild` et les tests.
  - `app/build.gradle.kts` : `namespace = "io.nyris.android"`, `minSdk = 30`, Wire (`sourcePath("build/core/kit/proto")`,
    Kotlin, paquet `nyris.v1`), `debugImplementation(files(…nyris-link-testing.aar))`,
    `releaseImplementation(files(…nyris-link.aar))`, `AtelierTheme.kt` copié du kit dans les sources générées,
    polices du kit dans `res/font/`, `BuildConfig.RELEASES_REPO` lu d'une propriété Gradle (jamais un nom de compte
    écrit dans le code), tests JVM avec `-Djava.library.path=build/core/host`.
  - `Outcome.kt` : `sealed interface Outcome { data class Ok(val response: Response) : Outcome; data class Err(val
    error: Error) : Outcome; data object Unknown : Outcome; data object Offline : Outcome }`.
  - `CoreBridge.kt` : `class CoreBridge(scope: CoroutineScope, signer: CoreSigner)` (unique, dans `NyrisApp`) : `fun
    open(host: KnownHost, info: ClientInfo): HostSession` ; `fun pair(url: ByteArray, device: PairDevice):
    Flow<PairStatus>` ; consomme le canal de `LinkCore.start()` et aiguille : `Frame` → session, `Status` → session ou
    opération d'appairage, `Sign` → `signer`, `Log` → `Log.println` (niveau ≥ avertissement en release).
  - `HostSession.kt` : `class HostSession(val hostId: String, …)` : `val state: StateFlow<SessionState>`
    (`Connecting`, `Connected(ack: HelloAck, path: String, rttMs: Int)`, `Reconnecting`, `Suspended`, `Closed(code:
    String)`) ; `val generation: StateFlow<Long>` ; `val events: SharedFlow<Event>` ; `fun stream(streamId: Long):
    Flow<StreamData>` ; `suspend fun request(req: Request): Outcome` (pose `Request.id` croissant, attend la `Response`
    du même `id` ; `send` rend `E_CLOSED` → `Offline` ; génération changée pendant l'attente → `Unknown`) ; `suspend
    fun requestProved(method: ByteArray, proof: HumanProof): Outcome` (envoie `Request { id, human_proof }`, `method`
    vide, R2) ; `val capabilities: Set<String>` et `val scope: LinkScope` (depuis `HelloAck.link`, `LinkInfo.scope`) ; `fun close()`.
  - `NyrisTheme.kt` : `@Composable fun NyrisTheme(dark: Boolean, content: @Composable () -> Unit)` sur
    `AtelierDark`/`AtelierLight` ; marges du système (`enableEdgeToEdge`, `WindowInsets`) appliquées par l'échafaudage
    commun.
  - `ci.yml` : `fetch-core.sh --variant testing`, `./gradlew lint testDebugUnitTest assembleDebug`, puis
    `connectedDebugAndroidTest` sur émulateur API 30 et dernière API (action épinglée), `--max-workers=3` ; déclenché
    sur `push`, `pull_request` et `workflow_dispatch` (entrée `core_tag` : rejoue la CI contre une autre étiquette du
    protocole). `release.yml` : écrit en tâche 11.
- [ ] **Step 0 :** relever les dernières versions stables (AGP, Kotlin, Compose BOM, Wire, Room, CameraX, ZXing,
  biometric, UnifiedPush connector, Turbine, ATF) et leurs licences ; les écrire dans `libs.versions.toml` et au
  rapport.
- [ ] **Step 1 : tests rouges** :
  - `FetchCoreTest` : `wrong_sum_refused` (somme fausse → sortie 1, aucun fichier gardé) ; `lock_lists_every_artifact`.
  - `HostSessionTest` (faux hôte par `NativeLink.testHostStart`, golden `status`, clé de test `KeyPairGenerator("EC")`
    répondant aux `onSign`) : `connects_and_reads_link_info` (`state` → `Connected`, `scope == LINK_SCOPE_CONTROL`) ;
    `request_ids_unique` (100 requêtes concurrentes → 100 `id` distincts, réponses rendues à la bonne requête) ;
    `generation_marks_pending_unknown` (requête en vol, faux hôte coupé puis relancé → `Outcome.Unknown`, le faux hôte
    l'a reçue une fois) ; `offline_send_is_offline` ; `golden_status_replays` (`GetStatus` → `Status.host_id` du
    golden).
  - `ThemeTest` : `single_amber` (seules les couleurs de focus et de non-lu valent `#e0a458`) ; `fonts_present`.
- [ ] **Step 2 :** `nice -n 10 ./gradlew --max-workers=3 :app:testDebugUnitTest --tests '*FetchCoreTest' --tests
  '*HostSessionTest' --tests '*ThemeTest'` → FAIL.
- [ ] **Step 3 :** écrire le projet, le script, le pont, la session, le thème, la CI.
- [ ] **Step 4 :** → PASS ; `lint` ; CI verte (émulateur : `app_starts`, test Compose qui monte `MainActivity`).
- [ ] **Step 5 :** commit « android : projet, CI, cœur à link-v1.0.0, Wire, thème Atelier, sessions ».

### Task 2 : clés du Keystore, biométrie, `CoreSigner`, Verrou

**Files :** Create `app/src/main/kotlin/io/nyris/android/keys/{DeviceKeys.kt,CoreSigner.kt,BiometricGate.kt,KeyHw.kt}`,
`lock/{AppLock.kt,LockScreen.kt}` ; Test : `app/src/test/…/keys/{KeyHwTest.kt,CoreSignerTest.kt}`,
`lock/AppLockTest.kt`, `app/src/androidTest/…/keys/DeviceKeysTest.kt`, `lock/LockScreenTest.kt` (CI).

**Interfaces :**
- Consumes : `LinkEvent.Sign`, `NativeLink.signComplete`, `SignPurpose`, `SignResult` (J11k1 T3) ; `androidx.biometric`.
- Produces :
  - `DeviceKeys` : alias `nyris.link` (EC `secp256r1`, `PURPOSE_SIGN`, `DIGEST_SHA256`,
    `setUserAuthenticationRequired(false)`, `setIsStrongBoxBacked(true)` si `FEATURE_STRONGBOX_KEYSTORE`, sinon TEE) et
    `nyris.human` (`setUserAuthenticationRequired(true)`, `setUserAuthenticationParameters(0,
    AUTH_BIOMETRIC_STRONG)`, `setInvalidatedByBiometricEnrollment(true)` ; aucune biométrie forte enrôlée →
    `AUTH_BIOMETRIC_STRONG or AUTH_DEVICE_CREDENTIAL`) ; `fun ensure(): Unit` (crée les clés au premier appairage) ;
    `fun linkPublicSec1(): ByteArray` et `fun humanPublicSec1(): ByteArray` (SubjectPublicKeyInfo → `04‖X‖Y`, 65
    octets, préfixe DER P-256 fixe retiré, refus de toute autre forme) ; `fun keyHw(): String` ; `fun reset()` (après
    invalidation).
  - `KeyHw` : rend le message `KeyHw { storage, human }` de J11a1 (`KEY_STORAGE_STRONGBOX` ou `KEY_STORAGE_TEE` ;
    `HUMAN_VERIFICATION_BIOMETRY` ou `HUMAN_VERIFICATION_DEVICE_CREDENTIAL`) ; libellés « StrongBox, biométrie », « TEE,
    biométrie », « TEE, code ».
  - `BiometricGate` : `suspend fun signHuman(message: ByteArray, reason: String): ByteArray` (`Signature
    SHA256withECDSA` initialisée sur `nyris.human`, `BiometricPrompt` lié par `CryptoObject`, titre = `reason` (le
    résumé du démon), sous-titre « Confirmer avec la biométrie » ; annulation → `HumanCancelled` ;
    `KeyPermanentlyInvalidatedException` → `HumanKeyInvalidated`) ; activité courante suivie par
    `ActivityLifecycleCallbacks` (app en arrière-plan → `HumanCancelled`).
  - `CoreSigner` : `fun onSign(e: LinkEvent.Sign)` : `AUTH`, `REGISTER` → `nyris.link` sans invite (sur
    `Dispatchers.IO`) ; `REGISTER_HUMAN` → `BiometricGate.signHuman(message, "Créer la clé de confirmation de ce
    téléphone")` ; résultat → `NativeLink.signComplete(id, der, DONE | CANCELLED | KEY_INVALIDATED | FAILED)`.
  - `AppLock` : instant du passage en arrière-plan (`ProcessLifecycleOwner`) ; au retour après 5 min →
    `locked = true` ; `LockScreen` couvre tout (aucun contenu composé dessous) jusqu'à `BiometricPrompt`
    (`BIOMETRIC_STRONG or DEVICE_CREDENTIAL`, verrou seul) ; aperçu des applications récentes masqué
    (`setRecentsScreenshotEnabled(false)` à partir de l'API 33, `FLAG_SECURE` posé au passage en arrière-plan avant) ;
    réglage « Verrou » (actif par défaut).
- [ ] **Step 1 : tests rouges** : JVM `key_hw_labels` ; `spki_to_sec1_65_bytes` (vecteur DER fixe → 65 octets, autre
  courbe refusée) ; `signer_routes_by_purpose` (faux Keystore injecté : `AUTH` sans invite, `REGISTER_HUMAN` par la
  porte biométrique) ; `cancel_reported_cancelled` ; `lock_after_5min` (horloge virtuelle : 4 min 59 → ouvert, 5 min →
  verrouillé) ; `lock_disabled_by_setting`. Émulateur : `human_key_requires_strong_biometric` (signature sans
  authentification → `UserNotAuthenticatedException`) ; `human_key_invalidated_on_enrollment` (clé marquée
  invalidable) ; `link_key_signs_without_prompt` ; `lock_hides_content` (Compose : verrouillé → aucun nœud de liste,
  de chat ou de brouillon dans l'arbre sémantique) ; `recents_preview_hidden`.
- [ ] **Step 2 :** commande par défaut → FAIL (tests d'émulateur : CI).
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : clés du Keystore, biométrie pour la clé humaine, verrou ».

### Task 3 : accueil, appairage (QR, collage, lien), confirmation à code, carte « Nouvel appareil »

**Files :** Create `onboarding/OnboardingScreen.kt`, `pair/{PairScreen.kt,QrScanner.kt,ConfirmScreen.kt,
PairViewModel.kt,OfferDecoder.kt}`, `human/NewDeviceCard.kt`, `store/{AppDatabase.kt,HostDao.kt,HostRow.kt}` ; Modify
`AndroidManifest.xml` (filtre `nyris://pair`, permissions `CAMERA`, `POST_NOTIFICATIONS`), `MainActivity.kt` ; Test :
`pair/{OfferDecoderTest.kt,PairViewModelTest.kt}`, `onboarding/OnboardingTest.kt`, `app/src/androidTest/…/pair/
PairFlowTest.kt` (CI).

**Interfaces :**
- Consumes : `CoreBridge.pair` (T1), `DeviceKeys`, `CoreSigner` (T2) ; `PairOfferPayload` (`link.proto`, J11a1 ;
  champs : version, `host_id`, clé statique, `offer_id`, `psk`, chemins, nom, OS, genre et portée offerts, échéance —
  J11a1 T1 : `host_name`, `os`, `kind` (`PairKind`), `scope` (`LinkScope`), `routes` (`LinkRoute.label`),
  `expires_at_ms`) ; `PairStatus`, `PairDevice` (J11k1) ; `Event.pair_pending` (46, `PairPending { pending_id, sas,
  name, kind, scope, key_hw, os, … }`), `PairDecision { pending_id, accept }` (265) (J11b T1) ; geste humain `HumanGesture` (T8, écrit avant sa tâche comme interface seule).
- Produces :
  - `OfferDecoder` : `fun decode(input: String): OfferPreview?` (`nyris://pair?c=<base64url>` ou la seule valeur `c` ;
    paramètre de requête, jamais un fragment ; décodage Wire de `PairOfferPayload` pour l'écran seulement ; le `psk`
    n'est ni gardé ni journalisé ; offre « ordinateur » → `KindMismatch` avant toute connexion ; échéance passée à
    l'horloge du téléphone → avertissement, l'hôte reste juge) ; `OfferPreview { hostName, os, routes: List<String>,
    scope, expiresAtMs }`.
  - `QrScanner` : CameraX `ImageAnalysis` + ZXing `QRCodeReader` (`MultiFormatReader` limité à `QR_CODE`) ; texte
    commençant par `nyris://pair?c=` → confirmation ; autre → « Ce QR n'est pas un code Nyris ».
  - `PairViewModel` : `uiState: StateFlow<PairUi>` (`Preview`, `Sas(code)`, `Waiting`, `Done(hostId)`, `Failed(text)`)
    ; `fun pair(deviceName: String)` → `PairDevice { name, public_key, human_key, key_hw }` → `CoreBridge.pair` ;
    `fun confirm(same: Boolean)` → `NativeLink.pairConfirm` ; `DONE` → ligne `hosts` (`host_id`, nom, OS, `KnownHost`
    encodé, `device_id`, portée, `added_at_ms`) ; codes d'erreur → textes de la table commune.
  - `HostRow` (Room `hosts`) : `hostId` (clé), `name`, `nickname`, `os`, `knownHost: ByteArray`, `deviceId`, `scope`,
    `lastPath`, `addedAtMs`, `viaHostId` (rebond, vide sinon).
  - `ConfirmScreen` : code groupé 3 + 3 en chasse fixe, lu chiffre par chiffre (`contentDescription` « 4 8 2 9 1 3 ») ;
    nom du téléphone modifiable (défaut : `Build.MODEL`).
  - `OnboardingScreen` : trois pages de la table, montrées une fois (`DataStore`), permission de notification demandée
    à la page 3.
  - `NewDeviceCard` : sur `pair_pending` d'un hôte où ce téléphone est `control` : carte de la table ; « Accepter » →
    `HumanGesture.run(PairDecision { pending_id, accept = true })` ; « Refuser » → `PairDecision { pending_id, accept =
    false }` (refuser n'est pas un geste humain : envoyé sans preuve ; si l'hôte l'exige, le refus passe aussi par
    `HumanGesture`).
- [ ] **Step 1 : tests rouges** : `offer_from_paste`, `offer_from_deep_link`, `offer_fragment_refused`,
  `offer_kind_mismatch_before_connect` ; `errors_mapped` (chaque code `pairing_*` → texte de la table) ;
  `pair_against_test_host` (faux hôte avec offre acceptée : `Sas` puis `Done`, ligne `hosts` écrite, code égal
  à celui du faux hôte) ; `confirm_false_cancels` ; `onboarding_once` ; Compose (CI) `pair_flow_simulated_qr` (image de QR
  injectée dans l'analyseur → confirmation → code → machine dans la liste) ; `new_device_card_requires_biometric`
  (« Accepter » ouvre la porte biométrique ; « Refuser » non).
- [ ] **Step 2 :** commande par défaut → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : accueil, appairage par QR, code ou lien, confirmation à code ».

### Task 4 : machines, rebond, modifier sans réappairer, retirer, journal de connexion ; vie des liens

**Files :** Create `hosts/{HostsScreen.kt,EditHostSheet.kt,ConnectionLogScreen.kt,HostsViewModel.kt,PathLabel.kt}`,
`core/Sessions.kt`, `store/{TraceDao.kt,TraceRow.kt}` ; Test : `hosts/{HostsViewModelTest.kt,PathLabelTest.kt}`,
`core/SessionsTest.kt`, `app/src/androidTest/…/hosts/HostsScreenTest.kt` (CI).

**Interfaces :**
- Consumes : `HostSession`, `CoreBridge.open` (T1) ; `HostRow` (T3) ; `ClientInfo.tunnel_host_id` (J11k1) ;
  `RemoteHostList` (270) → `RemoteHosts` (136), `Event.remote_hosts_changed` (47) (J11b) ; `LinkStatus.trace`,
  `path`, `HelloRejected` (`UNSUPPORTED_VERSION`, `DEVICE_REVOKED`) ; `Status.machine_name` (23).
- Produces :
  - `Sessions` : une `HostSession` par ligne `hosts`, ouverte au premier plan (`ClientInfo { version, capabilities,
    kind = MOBILE, tunnel_host_id = viaHostId }`) ; `ProcessLifecycleOwner` `ON_STOP` → `NativeLink.foreground(false)`
    (le cœur ferme après 30 s), `ON_START` → `foreground(true)` ; aucune tâche de fond, aucun service au premier plan.
  - `PathLabel.of(path)` (`label` de `LinkRoute`, J11a1) : `lan` → « Wi-Fi », `tailscale` et `magicdns` →
    « Tailscale », `private` → « réseau privé », `relay` → « relais ».
  - `HostsScreen` : machines appairées puis celles qu'elles joignent (`RemoteHostList` de chaque machine connectée,
    sous « par <machine> », ouvertes par rebond : `tunnel_host_id`) ; état en icône et en mot ; `HelloRejected`
    `UNSUPPORTED_VERSION` → « trop ancienne » ; `DEVICE_REVOKED` → « Ce téléphone a été révoqué sur <machine> —
    Retirer » ; capacités absentes (`link.v1`) → écran masqué pour l'hôte (§3).
  - `EditHostSheet` : surnom ; chemins (ajouter, retirer une adresse ; la clé épinglée `host_static` ne change pas ; un
    chemin faux échoue à la poignée de main, le journal le montre) ; « Connecter » ; « Retirer » : ligne, cache,
    brouillons, file et journal de cet hôte effacés, texte de la table (aucune révocation).
  - `ConnectionLogScreen` : `TraceRow` (`traceId`, `hostId`, `path`, `step`, `durationMs`, `error`, `atMs`), 500 lignes
    par hôte au plus, « Copier » (texte brut).
- [ ] **Step 1 : tests rouges** : `path_label_rules` ; `sessions_follow_foreground` (temps virtuel : `ON_STOP` →
  `foreground(false)` une fois ; `ON_START` → `true`) ; `edit_routes_keeps_pin` (`KnownHost.host_static` inchangé
  après édition) ; `remove_clears_host_data` ; `revoked_shows_text` ; `old_daemon_shows_too_old` ;
  `bounce_hosts_listed_under_parent` (golden `remote_host_list`) ; `trace_log_capped_500` ; Compose (CI)
  `hosts_list_states` (quatre états, mot et icône).
- [ ] **Step 2 :** commande par défaut → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; CI verte ; budget « reconnexion ≤ 1 s » relevé à la main par le propriétaire.
- [ ] **Step 5 :** commit « android : machines, rebond, chemins, journal de connexion ».

### Task 5 : accueil d'une machine — espaces par projet et groupe

**Files :** Create `spaces/{HostHomeScreen.kt,HostHomeViewModel.kt,AgentBadge.kt}` ; Test :
`spaces/HostHomeViewModelTest.kt`, `app/src/androidTest/…/spaces/HostHomeScreenTest.kt` (CI).

**Interfaces :**
- Consumes : `ProjectList` → projets, groupes, espaces et rangs (J3, `project.v1`) ; `Event.projects_changed` (9) ;
  état des agents par espace (J6, champ exact à relire sur le kit) ; `HostSession`.
- Produces : `HostHomeViewModel.ui: StateFlow<HostHomeUi>` (projets triés comme la barre de gauche du bureau : rang
  de J3, groupes repliables, espaces) ; `AgentBadge(state)` (icône + mot « au travail », « attend », « fini ») ; tirer
  pour rafraîchir ; toucher un espace → onglets (T8) ; hôte hors ligne → derniers projets du cache (`recent_items`,
  T9) grisés.
- [ ] **Step 1 : tests rouges** : `projects_grouped_like_sidebar` (golden `projects`) ; `projects_changed_refreshes` ;
  `agent_badges_text_and_icon` ; `offline_shows_cached_grey`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : accueil d'une machine, espaces par projet et groupe ».

### Task 6 : agents de toutes les machines, glisser avec annulation, « Besoin de vous », sous-agents

**Files :** Create `agents/{AgentsScreen.kt,AgentsViewModel.kt,SwipeRow.kt,NeedsYouCard.kt,SnoozeSheet.kt}` ; Test :
`agents/AgentsViewModelTest.kt`, `app/src/androidTest/…/agents/AgentsScreenTest.kt` (CI).

**Interfaces :**
- Consumes : activité de J10 (version du 2026-12-24 : `ActivityList`, `ActivityChanged`, `ApprovalAnswer`, porte
  `--human` `OrchGateResolve` ; noms à relire sur le kit) avec `snoozed_until` (1010) et `settled_at` (1011) ;
  `AttentionSet { client_op_id, oneof target { activity_event_id, terminal_id }, oneof action { read, settle,
  snooze_until_ms, reopen } }` (281, R37, J11d T1) ; cartes de permission du chat (`ChatRespond`, J7) ; `Outbox` (T9, interface : `enqueue`) ;
  `HumanGesture` (T8).
- Produces :
  - `AgentsViewModel.ui` : agents de toutes les sessions connectées (et du cache hors ligne), sections « Besoin de
    vous » (non lus en ambre), « Au travail », « Finis » ; reportés (`snoozed_until` futur) et classés (`settled_at`)
    cachés ; « Marquer comme lu » → `AttentionSet read`.
  - `SwipeRow` : « Classer » (`settle`), « Plus tard » (`SnoozeSheet` : dans 1 h ; ce soir = 19 h locale, ou +1 h si
    passé ; demain = 9 h locale), « Archiver » (`settle` puis masqué) ; barre « Annuler » 5 s **avant tout envoi** ; puis
    `Outbox.enqueue(AttentionSet)` avec un `client_op_id` neuf (UUID) ; mêmes actions dans les actions personnalisées
    d'accessibilité.
  - `NeedsYouCard` : question ou permission (« Oui », « Non » : réponses ordinaires sans preuve ; « Oui, et ne plus
    demander » → `HumanGesture`) ; proposition d'`approve` (`ApprovalAnswer`) ; porte `--human` ; demande d'un
    sous-agent montrée dans la carte du fil parent (l. 678).
- [ ] **Step 1 : tests rouges** : `agents_sorted_needs_you_first` ; `snoozed_hidden_until_due` ;
  `swipe_undo_sends_nothing` (temps virtuel : « Annuler » à 4 s → aucune requête) ; `swipe_settle_sends_client_op_id`
  (à 5 s → une `AttentionSet` en file avec un `client_op_id`) ; `snooze_times` (ce soir, demain, fuseau du téléphone) ;
  `yes_once_no_biometric` ; `widen_permission_needs_human` ; `subagent_request_in_parent_card` ; contrats
  `golden_activity_list_replays`, `golden_approval_answer_replays`, `golden_attention_set_replays` ; Compose (CI)
  `swipe_actions_in_accessibility_menu`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : agents de toutes les machines, glisser avec annulation, besoin de vous ».

### Task 7 : session terminal native — grille, historique, sélection, touches, rail, en direct, écho prédictif, taille

**Files :** Create `terminal/{TerminalScreen.kt,GridCanvas.kt,GridModel.kt,KeyRow.kt,SmartRail.kt,Selection.kt,
Predictor.kt,TerminalViewModel.kt}` ; Test : `terminal/{GridModelTest.kt,PredictorVectorsTest.kt,
TerminalViewModelTest.kt,KeyRowTest.kt}`, `app/src/androidTest/…/terminal/TerminalScreenTest.kt` (CI).

**Interfaces :**
- Consumes : `TerminalAttach { terminal_id, cols, rows, stream_id, observer (15) }`, `TerminalAttached`,
  `TerminalStreamItem`, `TerminalSnapshot`, `SnapshotChunk`, `FrameRow`, `Row`, `StyleRun`, `TerminalCursor`,
  `TerminalInput`, `TerminalResize`, `TerminalScrollback` → `Rows`, `TerminalDetach`, `TerminalExited`
  (`terminal.proto`, J2) ; `HostSession.stream`, `generation` (T1) ; `predict_vectors.json` du kit (J11k1 T6) ; portée
  `read` (`HelloAck.link`).
- Produces :
  - `GridModel` : applique instantané et lignes (`apply(item: TerminalStreamItem)`), curseur, écran alternatif ;
    historique : 2 000 lignes à l'ouverture (`TerminalScrollback`), puis par pages de 2 000 au défilement.
  - `GridCanvas` : Compose `Canvas`, JetBrains Mono du kit, couleurs et attributs des `StyleRun` ; zoom au pincement de
    50 % à 200 % ; sélection à l'appui long avec poignées et « Copier ».
  - `KeyRow` : Échap `\x1b`, Tab `\t`, ⇧Tab `\x1b[Z`, flèches `\x1b[A` `\x1b[B` `\x1b[C` `\x1b[D`, Ctrl, Alt, ⇧
    verrouillables (double appui ; lus « Contrôle, verrouillé ») ; `SmartRail` : `1`, `2`, `y`, `continue` (chacun suivi
    de `\r`).
  - Modes « En direct » (chaque touche part en `TerminalInput`) et « Ligne » (envoi à Entrée) ; champ sans
    autocorrection ni suggestions (`KeyboardOptions(autoCorrectEnabled = false, capitalization = None, keyboardType =
    Ascii)` ; forme exacte à relire sur la version de Compose).
  - `Predictor.kt` : réécriture de `nyris_term::predict` (J11k1 T6) : `EchoMode`, `Screen`, `Overlay`,
    `typed(input, screen)`, `frame(screen, rowText)`, `active` ; caractère prédit souligné et atténué ; mode
    automatique au-delà de 30 ms (`LinkStatus.rtt_ms`).
  - Taille : « Adapter le terminal au téléphone » (oui par défaut) → `TerminalAttach` en pilote avec la grille du
    téléphone, `TerminalResize` à la rotation ; non → attache sans changer la taille, grille rognée avec zoom ; portée
    `read` → `observer = true`, ni saisie, ni taille, rangée « Lecture seule ».
  - Hors ligne : rangée grisée « Hors ligne — la saisie reprendra à la reconnexion », aucune frappe gardée ; nouvelle
    génération → `TerminalAttach` de nouveau, instantané neuf (R11).
- [ ] **Step 1 : tests rouges** : `grid_applies_snapshot_and_rows` (golden `terminal_attach`) ;
  `scrollback_2000_then_more` (golden `terminal_scrollback`) ; `predict_vectors` (chaque cas de `predict_vectors.json`
  rejoué par `Predictor.kt` → mêmes overlays) ; `predict_within_one_frame` (frappe → overlay en moins de 16 ms, horloge
  du test) ; `key_row_sequences` ; `ctrl_latch_combines` (Ctrl verrouillé + `c` → `\x03`) ; `live_vs_line_mode` ;
  `read_scope_observer_no_input` ; `offline_input_disabled` ; `reattach_after_generation` ; `fit_sends_resize` ;
  `no_fit_keeps_size` ; Compose (CI) `terminal_zoom_bounds` (50 % et 200 %).
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte ; « première image ≤ 300 ms »
  relevée à la main par le propriétaire.
- [ ] **Step 5 :** commit « android : terminal natif, touches, rail, écho prédictif, taille tenue ».

### Task 8 : chat, onglets d'un espace, nouvel onglet, lancer un agent ; gestes humains par biométrie

**Files :** Create `chat/{ChatScreen.kt,Composer.kt,PermissionCard.kt,ModelChip.kt,ChatViewModel.kt}`,
`tabs/{TabsSheet.kt,NewTabSheet.kt,WorkspaceViewModel.kt}`, `human/{HumanGesture.kt,HumanGestureSheet.kt}` ; Test :
`chat/ChatViewModelTest.kt`, `tabs/WorkspaceViewModelTest.kt`, `human/HumanGestureTest.kt`,
`app/src/androidTest/…/{chat/ChatScreenTest.kt,tabs/TabsSheetTest.kt}` (CI).

**Interfaces :**
- Consumes : flux du chat de J7 (`ChatAttach` avec `after_seq`, `ChatItem`, `ChatSend { message_id }`, `ChatRespond`,
  `ChatSetOptions`, commandes de l'agent ; pièces jointes d'image ; noms à relire sur le kit) ; `ChatMentionSearch`
  (J7d) ; `LayoutGet` (J4 : onglets de `ws:<id>`) ; `TerminalCreate` (J2) ; lancement d'agent (J6/J8, `AgentLaunch`,
  nom à relire) ; `HumanChallenge { method }` (268) → `Challenge { challenge, summary, expires_at_ms }` (134, J11b
  T1) ; `HumanProof { challenge = 1, signature = 2, method = 3 }` (R2) ; `NativeLink.humanMessage` (J11k1) ;
  `BiometricGate.signHuman` (T2) ; `Outbox` (T9) ; `Drafts` (T9).
- Produces :
  - `ChatViewModel` : attache avec `after_seq` du dernier élément connu (cache T9), transcription sans bulles, outils
    repliés ; `send(text, images)` → `Outbox.enqueue(ChatSend { message_id = UUID neuf })` (jamais deux `message_id`
    pour un même envoi) ; cartes de permission (règles de T6) ; `@` → `ChatMentionSearch` ; `/` → commandes de
    l'agent ; « Photo » (`PickVisualMedia`, sans permission) et « Appareil photo » (`TakePicture` vers un fichier
    du cache privé, effacé après envoi) (l. 680) ; puce du modèle et options (`ChatSetOptions`) ; vue par défaut
    « chat » ou « terminal » par appareil, et par onglet (appui long sur l'onglet).
  - `WorkspaceViewModel` + `TabsSheet` : onglets groupés « Besoin de vous », « Au travail », « Au repos » ; sélection
    multiple ; « Fermer la sélection » (épinglés exclus, confirmation « Fermer 3 onglets ? ») ; `NewTabSheet` :
    terminal (`TerminalCreate`) ou agent (agent, modèle, invite) lancé sur l'espace **sans focus sur le bureau**
    (l. 638 ; champ de focus du lancement à relire).
  - `HumanGesture` : `suspend fun run(session: HostSession, method: Request): Outcome` dans cet ordre : `method`
    encodé **une fois** (`Request` sans `id` ni `human_proof`) ; `HumanChallenge { method }` → `Challenge` ; feuille
    `HumanGestureSheet` avec `summary` tel quel (aucun texte composé par l'app) lu par TalkBack avant l'invite ;
    `NativeLink.humanMessage(HumanMessageInput { host_id, device_id, challenge, method })` ;
    `BiometricGate.signHuman(message, summary)` ; `session.requestProved(method, HumanProof { challenge, signature,
    method })` ; annulation ou échec → rien d'envoyé ; défi périmé (`challenge_expired`) → « Délai dépassé —
    Recommencer ». Servi à : accès complet, « Oui, et ne plus demander », accepter un appareil (T3).
- [ ] **Step 1 : tests rouges** : `transcript_from_after_seq` (golden `chat_attach`) ; `send_has_one_message_id` ;
  `at_opens_mentions` ; `slash_lists_agent_commands` ; `photo_attached_as_image` ; `view_default_per_tab` ;
  `tabs_grouped` ; `bulk_close_skips_pinned` ; `launch_agent_request_shape` (golden `agent_launch`) ;
  `human_gesture_shows_daemon_summary` (le texte affiché est `Challenge.summary`, rien d'autre) ;
  `human_proof_method_bytes_exact` (octets de `HumanChallenge.method` = octets de `HumanProof.method` ; `Request.method`
  vide) ; `human_gesture_cancel_sends_nothing` ; `challenge_expired_text` ; contrats
  `golden_human_challenge_full_access_replays`, `golden_chat_send_replays`, `golden_chat_respond_replays`, `golden_layout_get_replays`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte.
- [ ] **Step 5 :** commit « android : chat, onglets, lancer un agent, gestes humains par biométrie ».

### Task 9 : hors ligne — file du chat et des marques, brouillons, derniers messages

**Files :** Create `offline/Outbox.kt`, `store/{OutboxDao.kt,OutboxRow.kt,DraftsDao.kt,DraftRow.kt,RecentDao.kt,
RecentRow.kt}` ; Modify `store/AppDatabase.kt` (version 2, migration `1 → 2` testée), `chat/ChatViewModel.kt`,
`agents/AgentsViewModel.kt` ; Test : `offline/OutboxTest.kt`, `store/{DraftsTest.kt,RecentTest.kt,MigrationTest.kt}`.

**Interfaces :**
- Consumes : `HostSession.request`, `state`, `generation`, `Outcome` (T1) ; `ChatSend.message_id` (J7) ;
  `AttentionSet.client_op_id` (J11d).
- Produces :
  - `OutboxRow` (Room `outbox`) : `id` (auto), `hostId`, `kind` (`chat`, `attention`), `request: ByteArray` (`Request`
    encodé sans `id`, identifiant client compris), `clientId`, `createdAtMs`, `state` (`queued`, `sent`, `failed`).
  - `Outbox` : `suspend fun enqueue(hostId, req: Request)` (seuls `ChatSend` et `AttentionSet` sont admis ; tout autre
    → `IllegalArgumentException`) ; à chaque `Connected` de l'hôte, envoi **dans l'ordre de `id`**, un à la fois, avec
    les mêmes octets (le démon dédoublonne) ; réponse → `sent` ; `Err` → `failed` montré ; `Unknown` → renvoyé à la
    reconnexion suivante (seul cas de renvoi : identifiant dédoublonné, §5.5 garde 4).
  - `DraftRow` (`drafts`) : clé (`chat:<host>:<chat>`, `prompt:<host>:<ws>`), texte, `updatedAtMs` ; gardés jusqu'à
    l'envoi.
  - `RecentRow` (`recent_items`) : derniers éléments de chaque chat ouvert (200 par chat), projets et agents de chaque
    hôte ; montrés au relancement pendant la reconnexion ; effacés par « Retirer » ; cachés par le Verrou (T2).
  - Saisie de terminal : jamais dans `Outbox` (refus par type, test).
- [ ] **Step 1 : tests rouges** : `chat_queue_in_order` ; `chat_queue_dedup` (deux reconnexions → mêmes octets, même
  `message_id`, golden `chat_send` : une seule réponse effective) ; `marks_queued_with_op_id` (golden `attention_set`) ;
  `terminal_input_never_queued` ; `unknown_result_not_resent` (requête ordinaire en vol, nouvelle génération → montrée
  « Résultat inconnu », jamais renvoyée) ; `drafts_survive_restart` ; `recent_shown_while_reconnecting` ;
  `room_migration_1_2`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « android : file hors ligne, brouillons, derniers messages ».

### Task 10 : notifications UnifiedPush, liens profonds, réglages, nouvelle version

**Files :** Create `push/{NyrisPushService.kt,PushPayload.kt,Channels.kt,NotifyRegistrar.kt}`, `store/{SeenDao.kt,
SeenRow.kt}`, `links/DeepLinks.kt`, `settings/{SettingsScreen.kt,SettingsViewModel.kt,TroubleshootScreen.kt,
AboutScreen.kt}`, `update/UpdateCheck.kt` ; Modify `AndroidManifest.xml` (service UnifiedPush, filtre `nyris://`),
`store/AppDatabase.kt` (table `notify_seen`) ; Test : `push/{PushPayloadTest.kt,NotifyRegistrarTest.kt,
NyrisPushServiceTest.kt}`, `links/DeepLinksTest.kt`, `settings/SettingsViewModelTest.kt`, `update/UpdateCheckTest.kt`,
`app/src/androidTest/…/push/ChannelsTest.kt` (CI).

**Interfaces :**
- Consumes (J11d T1, T3) : `NotifyRegister { oneof target { bool prepare = 1; UnifiedPushTarget unifiedpush = 2;
  NtfyTarget ntfy = 3; } }` (276) avec `UnifiedPushTarget { endpoint, p256dh (65 octets), auth (16 octets) }` ;
  `NotifyRegistration { kind, vapid_public_key, … }` (138) ; `NotifyUnregister {}` (277) ; `NotifySettingsSet {
  optional NotifyPresence presence; bool hosts_set; repeated string hosts; optional bool detailed; … }` (278,
  `NOTIFY_PRESENCE_AWAY` par défaut) ; `NotifyTest { device_id }` (279) ; clair JSON de J11d T3 :
  `{"v":1,"host_id","counter","at","type","title","body","link","tag","agent_state"}`, `type` ∈ `agent_done`,
  `agent_blocked`, `question`, `approval`, `gate`, `mail`, `test`, `summary`, `clear` ; connecteur UnifiedPush
  (`UnifiedPush.register`, `PushService` : `onNewEndpoint`, `onMessage`, `onUnregistered`, `onRegistrationFailed` ;
  API de la version retenue à relire au Step 0 de la tâche 1).
- Produces :
  - `NotifyRegistrar` : pour chaque hôte connecté avec `notify.v1` : `NotifyRegister { prepare = true }` →
    `vapid_public_key` (rien n'est enregistré par l'hôte, J11d écart 2) ; `UnifiedPush.register(context, instance =
    host_id, vapid = base64url(vapid_public_key))` ; `onNewEndpoint(endpoint, instance)` → `NotifyRegister {
    unifiedpush { endpoint.url, endpoint.pubKeySet.pubKey, endpoint.pubKeySet.auth } }` (clés tirées et gardées par le
    connecteur, qui déchiffre RFC 8291 : aucune primitive dans le code de l'app) ; « Retirer » une machine →
    `NotifyUnregister` et `UnifiedPush.unregister(instance)` ; aucun distributeur → Réglages : « Installez ntfy (ou un
    autre distributeur UnifiedPush) pour recevoir les notifications ».
  - `PushPayload.parse(bytes): PushPayload?` (JSON déjà déchiffré par le connecteur ; `v != 1` ou champ manquant →
    `null`).
  - `NyrisPushService.onMessage` : `host_id` inconnu → ignoré ; compteur ≤ dernier vu (`notify_seen`) → rejeté ; sinon
    compteur noté ; `type = clear` → `NotificationManager.cancel` de la notification de même `tag` ;
    `agent_state = working` → notification en cours mise à jour (écart 3), `done` ou `blocked` → retirée ; `summary`
    → une notification de résumé ; autre → notification du canal du type, `tag` comme identifiant (regroupement),
    `contentIntent` = `link` ; texte lisible écran verrouillé seulement pour le titre (`VISIBILITY_PRIVATE`, version publique
    « Nyris — un agent vous attend »).
  - `Channels` : `agent_done` « Agent fini », `agent_blocked` « Agent bloqué », `question` « Question », `approval`
    « Approbation », `gate` « Porte humaine », `mail` « Courrier », `summary` et `test` « Divers », « Au travail »
    (silencieux, `agent_state`).
  - `DeepLinks` : `nyris://pair?c=…` (T3) ; `nyris://n/<jeton>` (le `link` du clair, J11d T4) → `NotifyResolve {
    token }` (312) sur l'hôte `host_id` de la notification → `NotifyTarget { activity_event_id, workspace_id,
    terminal_id, chat_id, kind, expired }` (149) → agent, terminal, chat ou espace ; `expired` → liste des agents ;
    hôte inconnu → liste des machines.
  - Réglages (table commune) : apparence ; langue par app (`AppCompatDelegate.setApplicationLocales`) ; vue par défaut ;
    terminal ; notifications (par machine : `NotifySettingsSet { hosts_set, hosts, presence }`,
    `ALWAYS`, `AWAY`, `NEVER`, défaut « Seulement quand je suis absent », « Envoyer une notification d'essai » → `NotifyTest`) ; Verrou ; à propos
    (`versionName`, `NativeLink.version()`) ; journal de connexion (T4) ; dépannage (pare-feu « Privé » sous Windows,
    Tailscale actif sur les deux appareils, relais) ; marges du système (l. 657).
  - `UpdateCheck` : au plus une fois par jour au premier plan : installé par Play (`getInstallSourceInfo(…)
    .installingPackageName == "com.android.vending"`) → bannière qui ouvre la fiche Play ; sinon
    `GET https://api.github.com/repos/<RELEASES_REPO>/releases/latest` (`HttpURLConnection`, sans jeton, 10 s) ;
    `tag_name` plus récent que `versionName` → « Nouvelle version disponible — Mettre à jour » (ouvre la page de la
    publication) ; erreur réseau → rien.
- [ ] **Step 1 : tests rouges** : `payload_parse` ; `notify_replay_rejected` ; `notify_unknown_host_ignored` ; `notify_link_resolves` (golden `notify_resolve`) ; `clear_by_tag` ;
  `clear_cancels_notification` ; `registrar_vapid_then_endpoint` (faux connecteur : ordre `NotifyRegister { prepare }`,
  `register(instance = host_id, vapid)`, puis `NotifyRegister { unifiedpush }` ; golden `notify_register_unifiedpush`) ;
  `unregister_on_remove` ; `deep_link_routes` ; `settings_presence_sent` ; `update_from_play_opens_listing` ;
  `update_from_github_compares_semver` ; `update_network_error_silent` ; émulateur `channels_created`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** implémenter. **Step 4 :** → PASS ; CI verte (réception réelle : vérification
  manuelle).
- [ ] **Step 5 :** commit « android : notifications UnifiedPush, liens profonds, réglages, nouvelle version ».

### Task 11 : accessibilité, goldens, publication (APK, AAB, fastlane), bout en bout, `features.md`

**Files :** Create `app/src/test/kotlin/io/nyris/android/contract/GoldenContractTest.kt`,
`app/src/androidTest/kotlin/io/nyris/android/{AccessibilityTest.kt,EndToEndTest.kt}`, `.github/workflows/release.yml`,
`fastlane/{Fastfile,Appfile}`, `scripts/e2e-host.sh`, `NOTICE.md` ; Modify les écrans (descriptions, actions
personnalisées), `.github/workflows/ci.yml` (job `e2e`) ; dépôt `nyris` : `docs/features.md` (branche à part).

**Interfaces :**
- Consumes : tout ce qui précède ; `goldens/` et `nyris-daemon-link-v1.0.0-linux-x86_64.tar.gz` du kit (J11k1 T5).
- Produces :
  - `GoldenContractTest` (JVM) : un test par fichier de `goldens/` qu'une tâche de ce plan consomme, rejoué contre le
    faux hôte par la vue-modèle concernée ; un golden du kit sans test → échec (`every_golden_has_a_test`) ;
  - `AccessibilityTest` (CI) : chaque écran monté avec `enableAccessibilityChecks()` ; `onAllNodes(hasClickAction())`
    → chacun a un texte ou une description, une cible ≥ 48 dp ; échelle de police 2,0 sans action tronquée ; animations
    désactivées respectées ; aucun état par la couleur seule ;
  - `release.yml` : sur étiquette `v*` : `fetch-core.sh --variant release`, `assembleRelease` et `bundleRelease` signés
    par les secrets (`ANDROID_KEYSTORE_B64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD`),
    APK attaché à la publication GitHub, AAB en artefact ; `fastlane supply --track internal` seulement si le secret
    `PLAY_SERVICE_ACCOUNT_JSON` existe (§14, Q2) ; contrôle `release_has_no_test_host` sur les `.so` de l'APK ;
  - `e2e-host.sh` + job `e2e` : démon du kit lancé avec `HOME`, `NYRIS_HOME` et `NYRIS_SECRET_STORE=file` temporaires,
    `nyris serve --bind 127.0.0.1 --no-pairing`, puis `nyris pair --mobile --address 10.0.2.2:6870 --json` sous un
    pseudo-terminal (`script -q`) qui accepte quand le code est demandé ; l'URL d'offre passée à l'émulateur par argument
    d'instrumentation.
- [ ] **Step 1 : accessibilité** : `talkback_labels_present`, `targets_48dp`, `font_scale_200`, `reduce_motion`,
  `pair_code_spelled`, `key_row_named` → rouges puis verts.
- [ ] **Step 2 : goldens** : `every_golden_has_a_test` et les contrats de T1 à T10 réunis dans `GoldenContractTest` ;
  `workflow_dispatch` avec `core_tag` rejoue tout contre une autre étiquette.
- [ ] **Step 3 : bout en bout** `j11k2_end_to_end` (CI, `EndToEndTest`) : l'émulateur colle l'URL, s'appaire (code égal
  à celui que `nyris pair` imprime), voit la machine « connectée » par « Wi-Fi », crée un terminal par « Nouvel onglet »,
  tape `echo nyris` en mode « En direct », lit `nyris` dans la grille ; envoie un message de chat hors ligne (démon
  arrêté), le relance, le message part une fois ; `nyris pair revoke` sur l'hôte → « révoqué » en moins de 2 s.
- [ ] **Step 4 : publication** : `NOTICE.md` (licence de chaque dépendance relevée en tâche 1, polices OFL, Orca MIT
  pour les parcours et textes, `nyris-link` MIT) ; étiquette `v0.1.0` posée par le propriétaire après la fusion.
- [ ] **Step 5 : `docs/features.md`** (dépôt `nyris`, branche `j11k2-features`) : lignes du tableau du début de ce plan,
  état « premier fusionné » ou « second fusionné » selon que J11l est déjà fusionné ; budgets relevés notés dans le
  rapport.
- [ ] **Step 6 :** suite complète : `nice -n 10 ./gradlew --max-workers=3 lint testDebugUnitTest` local, CI `lint
  testDebugUnitTest connectedDebugAndroidTest` et `e2e` vertes ; commit « android : accessibilité, goldens,
  publication, bout en bout ».

**Vérification manuelle (propriétaire, non faite par les agents) :** sur un vrai téléphone Android : appairage par QR
avec le même code sur le Mac ; ouvrir un Claude, taper, la puce n'existe pas encore sur le bureau (J11e) mais la taille
du Mac revient 5 s après la sortie du terminal ; « accès complet » demande l'empreinte, le texte est celui du démon ;
couper le Wi-Fi : la session passe par Tailscale ou le relais, le terminal revient sans trou ; quitter l'app de bureau :
notification de fin d'agent par l'app ntfy (distributeur UnifiedPush), effacée quand l'agent est vu sur le Mac ;
révoquer le téléphone depuis le Mac : coupé dans la seconde ; TalkBack sur l'appairage et un terminal ; budgets du §6
(démarrage à froid, reconnexion, première image) relevés.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Atelier Android : fichiers, git, revue et PR, nouvel espace et ajout de projet, Tâches, historique, confier, poursuivre, commandes rapides, comptes et usage, MCP, machine (pastille de pression, mises à jour), liens d'invite | J11m |
| Dictée et lecture à voix haute ; réglages « Voix » | J11m |
| Live Updates promus d'Android 16, widgets Glance, partage, raccourcis d'écran d'accueil | J11m |
| Table « Écrans et textes communs » | J11l (reprise), J11m et J11n (ajouts dans une table à eux) |
| Puce « Taille tenue » et « Reprendre » sur le bureau ; écho prédictif de l'app de bureau | J11e |
| Fiche Play (compte, politique de confidentialité) | §14, Q2 (propriétaire) |

## Self-review

- **Couverture de la spec** : §5.28 « Socle commun » : cœur et protobuf à l'étiquette → 1 ; clés et Verrou → 2 ; vie de
  l'app → 4 ; cache local → 9 ; plateformes, langues → 1, 10 ; distribution et `fastlane` → 11 ; nouvelle version → 10 ;
  tests de contrat → 1, 11. « Piloter » : accueil et appairage, carte « Nouvel appareil » → 3 ; machines, rebond,
  journal → 4 ; espaces → 5 ; agents, glisser, besoin de vous, sous-agents → 6 ; terminal → 7 ; chat, onglets, lancer,
  gestes humains → 8 ; hors ligne → 9 ; notifications et réglages → 10. §5.19 taille et écho → 7 ; §5.16 Android → 10 ;
  §7 téléphones et gestes humains → 2, 8, 11 ; §6 budgets → 7 (test), 11 (relevés) ; §9 « Apps mobiles » (vues-modèles,
  file hors ligne, dédoublonnage, écho par les vecteurs, goldens, Compose UI Test, accessibilité, CI sur émulateur) →
  1 à 11.
- **Types** : `HostSession`, `Outcome`, `CoreBridge` (1) repris de 3 à 11 ; `DeviceKeys`, `BiometricGate`, `CoreSigner`
  (2) repris en 3 et 8 ; `HostRow` (3) en 4, 9 ; `HumanGesture` (8) en 3 et 6 (interface posée avant sa tâche) ;
  `Outbox` (9) en 6 et 8 (interface `enqueue` posée avant) ; noms de J11k1 (`NativeLink`, `LinkCore`, `KnownHost`,
  `ClientInfo`, `PairDevice`, `HumanMessageInput`, `LinkStatus`, `PairStatus`) identiques à son plan ; requêtes de
  J11b et J11d aux numéros du §5.31.
- **Review Focus** : six scénarios, chacun avec son test dans la tâche propriétaire.
- **Proportion** : signatures, colonnes, valeurs, textes et assertions ; aucun corps de fonction.
