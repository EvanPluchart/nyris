# J11d — Notifications, présence, dictée par l'hôte : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J11 compte seize plans (spec §10) : **J11a1 → J11a2 → J11b → (J11c ∥ J11d) → J11k1 → (J11k2 ∥ J11l) →
(J11e ∥ J11f) → (J11m ∥ J11n) → (J11g ∥ J11i) → (J11h ∥ J11j)**. **J11d** (ce plan, 8 tâches) part de `main` **après la
fusion de J11b** (donc de J11a1 et J11a2), en parallèle de J11c (un agent lourd chacun ; table de fusion ci-dessous).
J11k1 attend J11c et J11d. Il pose :
- le contrat `notify.v1` (section `// J11d (notify.v1)` de `link.proto`), les champs 1010–1011 de l'événement d'activité
  de J10 ;
- l'envoi de notifications par l'appel `curl` gardé de J10 : UnifiedPush chiffré RFC 8291 avec VAPID pour Android, ntfy
  au texte générique pour iOS ; file, regroupement, plafonds ; `NotifyResolve` ;
- la présence de l'app de bureau (sur chaque `Link`), les filtres par machine, le retrait synchronisé, « Classer » et
  « Plus tard » (`AttentionSet`, idempotent) ;
- `SpeechTranscribe` et le point d'accroche `trait SpeechEngine` (le moteur vient avec J14, §15 R18).

**Goal :** « Les notifications du téléphone par UnifiedPush (Android) et ntfy (iOS), la présence, les filtres par
machine, classer et reporter » (spec §2, objectif 4) : à la fin de J11d, quand un agent finit ou attend et qu'aucune app
de bureau n'est présente, le démon appelle `curl` en ≤ 5 s ; un téléphone Android reçoit un message que seule sa clé
déchiffre, un iPhone un texte générique sans nom de machine et un lien opaque ; la notification disparaît quand
l'attention est levée ailleurs ; « Classer » et « Plus tard » sont idempotents et partagés ; aucun secret de
notification n'est dans la base, un journal, un argument ou une variable d'environnement.

**Architecture :**
- **Protocole** : section `// J11d (notify.v1)` de `proto/nyris/v1/link.proto` ; bras de `Request` 276–282, 312 et de
  `Response` 138, 139, 149 dans `daemon.proto` ; `ActivityEvent` (J10c, `orchestration.proto`) gagne 1010–1011.
  Capacités `notify.v1` (`CAP_NOTIFY`) et `speech.host.v1` (`CAP_SPEECH_HOST`, Ruling 3).
- **Démon** : module neuf `crates/nyris-daemon/src/notify/{mod.rs,register.rs,queue.rs,webpush.rs,vapid.rs,ntfy.rs,
  tokens.rs,presence.rs,attention.rs,speech.rs}` ; `net/curl.rs` (J10e) gagne le mode « cible secrète » ;
  `activity_feed.rs` (J10c, chemin à relire) appelle le notificateur ; `link/devices.rs` (J11b) efface
  l'enregistrement à la révocation ; `link/scope.rs` (J11a2) classe les huit requêtes.
- **App** : `crates/nyris-app/src/presence.rs` (présence de la fenêtre, envoyée sur chaque `Link`), page Activité de
  J10c (« Classer », « Plus tard », « Rouvrir »), section « Notifications » de Réglages > Appareils (J11b T9).
- **Faux `curl`** : `crates/nyris-fake-tracker` (J10e) lit aussi sa configuration sur stdin (`-K -`).
- **Pas de nouveau client HTTP** : tout part par `net::curl::call` (J10e) (§5.16 : « aucun client HTTP neuf dans le
  démon »).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6, protox 0.10, rusqlite 0.44, gpui `=0.3.0`, gpui-kit `1.0.0` ;
`ring` 0.17.14 en dépendance directe du démon (`agreement::ECDH_P256`, `hkdf::HKDF_SHA256`, `aead::AES_128_GCM`,
`signature::ECDSA_P256_SHA256_FIXED_SIGNING`, `rand::SystemRandom` ; même version que `nyris-link`, J11a1) ; `base64`
0.22.1 (au lock, dépendance de `nyris-link` J11a1 ; base64url sans remplissage) ; **`p256` (« Apache-2.0 OR MIT ») en dépendance de test
seulement** (§15 R16), version et licence vérifiées par la tâche 3 qui l'ajoute ; commande système `curl` ≥ `net::curl::MIN_VERSION` de J10e (7.76).
Aucun autre crate.

**Spec :** `docs/superpowers/specs/2026-12-28-j11-relay-distant-mobile-design.md`. Sections utilisées : §2 objectif 4 ;
§3 (numéros, capacités, crates, « aucun client HTTP dans le démon ») ; §5.2 (magasin de secrets) ; §5.5 garde 4
(`client_op_id`) et garde 5 (compteur) ; §5.9 (révocation : notifications arrêtées et effacées) ; §5.10 et §15 R5
(portées) ; §5.16 en entier ; §5.17 en entier ; §5.28 « Notifications », « Live Updates » (forme du clair) ; §5.30
(`devices.notify_*`, `client_ops`, `activity_events` `+ snoozed_until`, `settled_at`, `notify.*`) ; §5.31 ligne J11d et
codes `notify_failed`, `speech_unavailable` ; §6 « Notification après la fin d'un agent ≤ 5 s » ; §8 (menaces ntfy,
journalisation) ; §9 (`webpush_rfc8291_vector`, `ntfy_text_generic`, `notify_unifiedpush_encrypted`,
`notify_presence_skips`, `attention_set_idempotent`, `speech_transcribe_via_engine`) ; §10 ligne J11d ; §11 l. 647,
648, 649, 675, 681, 694 et reports J6, J10 ; §15 R5, R16, R17, R18, R24, R37. J10 (version du 2026-12-24) :
`docs/superpowers/specs/2026-12-24-j10-orchestration-design.md` §5.15 (« Appel gardé ») et
`docs/superpowers/plans/2026-12-24-j10e-linear-jira.md` T2 (`net::curl::{locate, call, args, env}` dans la version du 2026-12-28 ; `Auth` est `vault::curl_stdin::Auth`), faux `curl`
`crates/nyris-fake-tracker`) ; `2026-12-24-j10c-activite-execution.md` T1 (`ActivityEvent`, `activity_feed::record`,
`ActivityChanged`, `ActivityMark`) ; `2026-12-24-j6c-attention.md` T1, T2 (`AgentSeen`, `workspaces.muted`). Plans
amont J11 : `2026-12-28-j11a1-*.md`, `2026-12-28-j11a2-*.md`, `2026-12-28-j11b-*.md` (noms relus en fin de rédaction,
voir Self-review).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone
`/tmp/claude-0/-home-user-nyris/3a01bde6-499f-510e-8503-14e130a67d4a/scratchpad/refs/orca` :
`src/shared/app-lifecycle/presence/desktop-client-presence.ts` (rapport de présence toutes les 30 s, périmé après
3 × 30 s = 90 s), `src/main/notifications/desktop-away-state.ts` (« Unknown presence must not silence a phone » : une
présence inconnue ne fait pas taire le téléphone), `src/main/runtime/push/push-burst-slots.ts` et
`mobile-push-delivery-policy.ts` (idée du regroupement en rafale ; valeurs de la spec), `mobile/src/notifications/
dismissal/` (retrait synchronisé). La passerelle d'Orca (`cloud/apps/push`, APNs, FCM) n'est pas reprise (remplacée,
l. 694). RFC 8291, RFC 8188, RFC 8292 et la documentation publique de ntfy et d'UnifiedPush (lues au Step 0 des tâches
3, 4 et 6 ; aucun code repris). Chaque fichier qui reprend une valeur le dit dans son en-tête ; notices en tâche 8.

**Écarts du plan avec la spec :**
1. Ruling: **pour les envois de notification, l'URL et les en-têtes passent à `curl` par sa configuration sur l'entrée
   standard (`-K -`, juste après `-q`), le corps (déjà chiffré, ou le texte générique) par un fichier 0600 éphémère de
   `<NYRIS_HOME>/notify/out/` nommé dans cette configuration (`data-binary = "@<chemin>"`)** — pourquoi : le point
   UnifiedPush complet et le sujet ntfy sont des secrets (§15 R17, §8 « jamais un sujet ntfy, un point UnifiedPush
   complet ») et l'argv d'un processus se lit par `ps` ; stdin ne peut pas porter à la fois la configuration et le corps
   (§5.16 dit « corps sur stdin ») — coût si faux : un fichier de chiffré ou de texte générique vit le temps de l'appel,
   effacé après, purgé au démarrage.
2. Ruling: **un `NotifyRegister { unifiedpush }` dont `endpoint` est vide rend la clé publique VAPID sans rien
   enregistrer (forme attendue par J11k2 T10 : « VAPID d'abord »)** — pourquoi : l'app
   Android doit donner la clé VAPID au distributeur UnifiedPush **avant** d'en recevoir le point de livraison — coût si
   faux : un aller-retour de plus à l'enregistrement.
3. Ruling: **capacité `speech.host.v1` (`CAP_SPEECH_HOST`) annoncée seulement quand un moteur est inscrit** — pourquoi :
   §5.17 « sans moteur de J6 sur l'hôte, l'option est masquée » et §15 R18 (le moteur vient avec J14) ; aucune requête
   ni réponse n'est libre pour le dire autrement — coût si faux : une capacité de plus que « une par sous-plan ».
4. Ruling: **`AttentionSet` a une quatrième action, `reopen`, qui efface `settled_at` et `snoozed_until`** — pourquoi :
   le glisser des apps offre « Annuler » (§5.28 « Agents ») ; §15 R37 ne nomme que `read`, `settle`, `snooze` — coût si
   faux : aucun, le champ reste inutilisé.
5. Ruling: **sur une connexion locale (jeton local), seuls `NotifyTest { device_id }`, `NotifySettingsSet {
   ntfy_server }` (serveur par défaut de l'hôte, `notify.ntfyServer`) et `PresenceReport` sont servis (un téléphone
   choisit son propre serveur ntfy dans `NtfyTarget.server`, J11l T11) ; `NotifyRegister`,
   `NotifyUnregister` et les champs d'appareil de `NotifySettingsSet` y rendent `scope_denied` ; un appareil de genre
   `machine` ne s'enregistre pas (`scope_denied`)** — pourquoi : §15 R5 « seulement pour l'appareil qui appelle » ;
   l'hôte n'a pas d'enregistrement à lui ; seuls les téléphones reçoivent des notifications — coût si faux : Réglages de
   l'hôte ne règle pas la présence d'un téléphone (le téléphone le fait).
6. Ruling: **`PresenceReport` n'est servi qu'au genre effectif `desktop` (J8a `effective_kind`, local ou tunnel) ;
   une connexion de bureau qui n'a encore rien dit compte présente ; un rapport plus vieux que 90 s compte absent** —
   pourquoi : §5.16 parle de « l'app » ; règle d'Orca (rapport toutes les 30 s, périmé à 90 s) ; une app plantée ferme
   sa connexion — coût si faux : au plus 90 s de silence de trop après un gel de l'app.
7. Ruling: **« écran verrouillé ou veille » est détecté par la règle des 2 minutes sans saisie dans l'app et par la
   perte du focus de toute fenêtre de Nyris ; aucune API du système n'est lue** — pourquoi : gpui n'expose ni l'état de
   verrouillage ni le temps d'inactivité du système ; verrouiller ou mettre en veille ôte le focus ou arrête la saisie —
   coût si faux : jusqu'à 2 minutes avant que le téléphone sonne quand la fenêtre garde le focus sous un écran verrouillé.
8. Ruling: **les jetons de `nyris://n/<jeton>` vivent en mémoire (128 bits aléatoires, 7 jours, 10 000 au plus) ; un
   jeton inconnu (démon relancé) rend `NotifyTarget { expired: true }` et l'app ouvre la liste des agents** — pourquoi :
   aucune table de J11 ne les prévoit (§5.30) et la seule migration est à J11a2 ; perdre un lien après un redémarrage est
   bénin — coût si faux : un clic sur une vieille notification ouvre la liste au lieu de l'agent.
9. Ruling: **le filtre par machine (`notify_hosts`) porte sur l'hôte d'origine de l'événement : vide = toutes ; sinon
   le démon n'envoie que si l'hôte d'origine (le sien, ou celui qu'un plan suivant écrit sur un événement relayé, J11h)
   est dans la liste** — pourquoi : chaque hôte notifie lui-même ses appareils ; le filtre reste juste quand la
   fédération relaie des événements d'ailleurs — coût si faux : aucun avant J11h.
10. Ruling: **« question » n'est pas un genre d'événement de J10c : `agent_blocked` dont l'`AgentState.kind` (J6a) est
    `QUESTION` donne le texte « Un agent attend une réponse », les autres blocages « Un agent attend votre accord »** —
    pourquoi : J10c n'a pas de genre `question` — coût si faux : un texte moins précis.

## Numéros (table du §10 de la spec, colonnes voisines)

| Ressource | J11a2 | J11b | J11c | **J11d** | J11e | Réserve |
|---|---|---|---|---|---|---|
| `Request` | 260–262, 319 (champ) | 263–272 (269 non utilisé) | 273–275 | **276–282, 312** | 283–289 | 313–318 |
| `Response` | 130–131 | 132–136 (135 non utilisé) | 137 | **138–139, 149** | 140–141 | 150–154 |
| `Event` | 45 | 46–47 | — | **—** | 48–50 | 52–54 |
| `AppCommand` | — | 30 | — | **—** | 31–32 | 33–34 |
| Champs partagés | `Hello.delegation` 17, `HelloAck.link` 18, `Device` 17–26, `Status` 22–23, `Error` 16–17, `TerminalInfo.opened_by` 40, `ClientKind.PEER` 14, `RejectReason` 14–16, `TerminalAttach.observer` 15 | `Hello.tunnel` 18 | — | **activité de J10 1010–1011** | `TerminalInfo.pilot` 38, `Checkout` 23–24 | voir §3 |
| Migration | `0016_link_hosts.sql` (tout J11) | — | — | **—** | — | — |
| Capacité | `link.v1` | `link.v1` | `link.relay.v1` | **`notify.v1`** | `hosts.v1` | — |

**Ce plan, numéro par numéro** (§5.31) : `Request` 276 `notify_register`, 277 `notify_unregister`, 278
`notify_settings_set`, 279 `notify_test`, 280 `presence_report`, 281 `attention_set`, 282 `speech_transcribe`, 312
`notify_resolve` (pris dans la réserve par la spec, §15 R24) ; `Response` 138 `notify_registration`, 139 `transcript`,
149 `notify_target` (réserve, §15 R24) ; aucun événement ; `ActivityEvent.snoozed_until` 1010, `ActivityEvent.settled_at`
1011 (Ruling du §3 : « 1000 + décalage du coordinateur »). Colonnes déjà posées par `0016_link_hosts.sql` (J11a2) :
`devices.notify_kind`, `notify_endpoint`, `notify_p256dh`, `notify_auth` (toujours NULL, §15 R17), `notify_presence`,
`notify_hosts`, `notify_detailed`, `last_notify_counter` ; `activity_events.snoozed_until`, `settled_at` (noms relus par
J11a2 T1 sur J10 fusionné) ; `client_ops`. Codes : `notify_failed`, `speech_unavailable` ; réutilisés `scope_denied`,
`invalid_argument`, `unsupported`.

**Règles de la table** (§10) : un plan qui manque de place prend dans la réserve par un amendement écrit dans ce
tableau, dans son propre plan **et** dans la spec, avant tout code ; il ne déborde jamais sur le bloc d'un autre ; si un
numéro a été pris par un plan amont à sa fusion, la tâche 1 du plan qui le découvre renumérote et met à jour les tables
avant tout le reste. J11d ne prend rien d'autre dans la réserve.

**Portées** (`link/scope.rs`, §15 R5) : `notify_register`, `notify_unregister`, `notify_settings_set`, `notify_test`,
`presence_report` → `Control` (et, dans le bras, l'appareil qui appelle seulement) ; `attention_set` → `Control` ;
`speech_transcribe` → `ControlHuman` ; `notify_resolve` → `Read`. `mutates()` : `notify_register`,
`notify_unregister`, `notify_settings_set`, `notify_test` (compteur), `attention_set`.

## Lignes de `docs/features.md` (§11)

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 647 dictée sur l'appareil ou par l'ordinateur | T7 (`SpeechTranscribe`, `SpeechEngine`) ; moteur → J14 ; pastille et dictée locale → J11m, J11n | T8 `[~]` (« par l'hôte : J11d ; moteur J14 ; apps J11m, J11n ») |
| 648 audio dans les deux sens | T7 (PCM du téléphone vers l'hôte) ; module natif → J11m, J11n | T8 `[~]` |
| 649 `[cloud]` notifications | remplacé : T2, T3, T4, T6 ; réception dans les apps → J11k2, J11l ; APNs → §14 Q2 | T8 `[~]` (« côté démon J11d ; apps J11k2, J11l ») |
| 675 file hors ligne, classer, reporter | T6 (`AttentionSet`, `client_ops`) ; file du téléphone → J11k2, J11l | T8 `[~]` |
| 681 transcription sur l'appareil, repli | T7 (repli par l'hôte) ; sur l'appareil → J11m, J11n | T8 `[~]` |
| 694 `[cloud]` passerelle de notifications | remplacée : T2, T3, T4 (ntfy et UnifiedPush, sans passerelle) | T8 `[x]` |
| 696 `[cloud]` contrats | `relay.proto` (J11c) ; push : T1 (`notify.v1`) | T8 : `[x]` si J11c est déjà fusionné (le second des deux), sinon `[~]` « push : J11d » |
| 338 (J6) présence | T5 ; reporté par J6c (« présence → J11 ») | T8 : `[x]` si le seul manque écrit est la présence, sinon renvoi complété |
| 339 (J6) filtres par machine | T5 ; reporté par J6c (« filtres par machine → J11 ») | T8 : idem |

## Fusion avec J11c (fichiers partagés)

J11c et J11d partent tous deux de J11b fusionné. Le second fusionné garde les lignes des deux (règle de J6) :

| Fichier | J11c ajoute | J11d ajoute |
|---|---|---|
| `proto/nyris/v1/link.proto` | section `// J11c (link.relay.v1)` | section `// J11d (notify.v1)` |
| `proto/nyris/v1/daemon.proto` | bras 273–275, 137 ; `import relay` non (hors `Envelope`) | bras 276–282, 312, 138, 139, 149 |
| `proto/nyris/v1/orchestration.proto` (J10c) | — | `ActivityEvent` 1010–1011 |
| `crates/nyris-protocol/src/lib.rs` | `CAP_LINK_RELAY` | `CAP_NOTIFY`, `CAP_SPEECH_HOST` |
| `crates/nyris-daemon/src/server.rs` | bras, `ClientCaps.link_relay`, `mutates` | bras, `ClientCaps.notify`, `mutates` |
| `crates/nyris-daemon/src/link/scope.rs` | règles de 273–275 | règles de 276–282, 312 |
| `crates/nyris-daemon/src/link/devices.rs` (J11b) | ligne `// J11c : route du relais` → `relay.remove_route(id)` | ligne `// J11d : notifications` → `Notifier::on_revoked(id)` |
| `crates/nyris-daemon/src/link/rekey.rs` (neuf, J11c) | accroche `// J11d : secrets à migrer` dans `migrate_secrets` | le second fusionné y ajoute `NOTIFY_VAPID` et `notify_auth(id)`, `notify_endpoint(id)` de chaque appareil enregistré |
| `crates/nyris-runtime/src/client.rs` | méthodes `serve_status`, `relay_configure`, `identity_action` | méthodes `notify_*`, `presence_report`, `attention_set`, `speech_transcribe`, `notify_resolve` |
| `crates/nyris-app/src/settings_window/devices.rs` (J11b T9) | section « Relais », « Partager cette machine » | section « Notifications », colonne « Notifications » |
| `crates/nyris-daemon/Cargo.toml` | `tokio-tungstenite`, `rustls`… | `ring` direct, `p256` (test) |
| `THIRD_PARTY_NOTICES.md`, `docs/features.md`, `docs/security-link.md` | sections du relais | sections des notifications (« ce que voit ntfy ») |

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8**, une voie, un seul agent lourd (J11c tourne à côté, dans son worktree et
son `target/`).

| Phase | Tâches | Fichiers touchés |
|---|---|---|
| 1 contrat | 1 | `proto/nyris/v1/{link.proto,daemon.proto,orchestration.proto}`, `nyris-protocol/src/lib.rs`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{notify/{mod.rs,register.rs},server.rs,lib.rs,link/scope.rs}`, `nyris-daemon/tests/notify.rs` |
| 2 envoi | 2, 3, 4 | `nyris-daemon/src/{notify/{queue.rs,webpush.rs,vapid.rs,ntfy.rs,tokens.rs},net/curl.rs,activity_feed.rs,link/{devices.rs,rekey.rs},main.rs}`, `nyris-daemon/Cargo.toml`, `crates/nyris-fake-tracker/src/main.rs` |
| 3 présence, attention, dictée | 5, 6, 7 | `nyris-daemon/src/notify/{presence.rs,attention.rs,speech.rs}`, `nyris-app/src/{presence.rs,main.rs,daemon_link.rs,settings_window/devices.rs}` et la page Activité de J10c |
| 4 fin | 8 | `nyris-daemon/tests/notify_e2e.rs`, `docs/security-link.md`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- Tests du démon sur le démon réel (`tests/notify.rs`, `HOME`, `NYRIS_HOME`, `NYRIS_SECRET_STORE=file` temporaires ;
  faux `curl` en tête du `PATH` de l'environnement de connexion simulé ; téléphone simulé par le harnais d'appareil
  appairé de J11b) ; tests de l'app sur faux démon (`test_support`).

**Fichiers que J11d crée :** `crates/nyris-daemon/src/notify/{mod.rs,register.rs,queue.rs,webpush.rs,vapid.rs,ntfy.rs,
tokens.rs,presence.rs,attention.rs,speech.rs}`, `crates/nyris-daemon/tests/{notify.rs,notify_e2e.rs}`,
`crates/nyris-app/src/presence.rs`.

## Global Constraints

Reprises de la spec, mot pour mot entre « », pour ce qui touche J11d.

**Envoi**
- « **Envoi** par l'appel `curl` gardé de J10 (une seule fonction du démon) : HTTPS seul, aucune redirection, corps sur
  stdin, 10 s, 3 essais espacés. Ruling: **aucun client HTTP neuf dans le démon** » (corps : Ruling 1 ci-dessus).
- Appel gardé de J10 (version du 2026-12-24, §5.15) : « `-q` en premier : le `.curlrc` de l'utilisateur n'est jamais
  lu » ; « **aucune redirection suivie** (pas de `-L`) » ; « environnement réduit » ; « `curl` cherché d'abord à son
  chemin système […], puis dans le `PATH` » ; « `MIN_VERSION` (7.76, J10e) au moins sinon `curl_too_old` » ; « stderr de `curl` jamais montré
  tel quel ».
- Android : « chaque notification est chiffrée par le chiffrement Web Push (RFC 8291, `aes128gcm`) vers la clé que
  l'app fournit à l'enregistrement » ; « le clair porte `{host_id, compteur, instant, type, titre, corps, lien
  profond}` ; l'app rejette un compteur déjà vu » ; « `ring` fait tout (`agreement::ECDH_P256` éphémère, `hkdf`,
  `aead::AES_128_GCM`) : aucune primitive maison » ; « si un distributeur tronque au-delà de 4 Kio, le corps se limite
  au titre et au lien (la tâche mesure la taille chiffrée). Le compteur ne sert qu'au rejeu, jamais de nonce. » R16 :
  « VAPID (RFC 8292, ES256 par `ring`, clé `notify/vapid` dans le magasin de secrets) envoyé à chaque livraison
  UnifiedPush » ; « `p256` […] en dépendance **de test** seulement ».
- iOS : « sujet dérivé du secret d'hôte et de l'appareil (26 caractères base32, 130 bits) » ; « texte envoyé à ntfy
  générique par défaut, sans nom de machine (« Un agent a fini », « Un agent attend une réponse ») ; clic = lien opaque
  `nyris://n/<jeton>` » ; « le détail est un choix explicite par appareil, avec l'avertissement « ce texte passe en clair
  par le serveur ntfy et par Apple » ».
- Serveur : « `ntfy.sh` par défaut ou une URL HTTPS auto-hébergée (`notify.ntfyServer`) ; Réglages rappelle qu'un
  serveur auto-hébergé ne réveille iOS qu'avec `upstream-base-url` ».
- Quoi : « agent fini, bloqué, question, proposition d'`approve`, porte `--human`, courrier pour l'humain (J6c, J10) ;
  regroupés par agent sur 30 s ; 20 par heure et par appareil au plus, le reste en résumé » ; « la sourdine par espace
  de J6c est respectée ».
- Budget (§6) : « Notification après la fin d'un agent | ≤ 5 s jusqu'à l'appel `curl` (test) ».

**Présence, retrait, attention**
- « l'app signale au démon local `present` ou `away` (pas de saisie depuis 2 min, fenêtre sans focus, écran verrouillé
  ou veille) ; par défaut le téléphone n'est notifié que si aucune app de bureau connectée à cet hôte n'est présente ;
  réglage par appareil « toujours / absent seulement / jamais » ». R24 : « L'app envoie `presence_report` sur **chaque**
  `Link` (local et tunnels) ».
- « **Retrait synchronisé** : quand l'attention est levée (vue sur le bureau, marquée lue sur un appareil), le démon
  envoie à Android une notification « effacer » (même chiffrement) ; sous iOS il retire le message par l'API de ntfy
  (`DELETE`) ».
- R37 : « `attention_set { target = activity_event_id | terminal_id, action = read | settle | snooze(until) }` ; une
  cible terminal s'applique à tous ses événements d'activité ouverts et appelle le « vu » de J6c ». §5.5 : « `client_op_id`
  (reçus gardés 24 h dans `client_ops`) ».
- « **Révocation** : efface l'enregistrement et arrête tout envoi vers l'appareil. »

**Dictée** (R18) : « `SpeechTranscribe { bytes pcm }` (une requête, tout le PCM 16 kHz mono 16 bits, 60 s au plus soit
1,92 Mo) rend `speech_unavailable` tant qu'aucun moteur n'est déclaré sur l'hôte ; J11d pose la requête et le point
d'accroche (`trait SpeechEngine`), J14 le moteur ; test conditionnel. » « l'audio ne sort jamais du lien chiffré ».

**Sécurité**
- « Tout secret de J11 vit dans le trousseau du système par `keyring-core` (J10e) […] ; jamais en base, dans un journal,
  un argument ou une variable d'environnement » ; accès par le magasin de `nyris_link::secrets` (J11a1, trousseau du
  système, repli fichier dit). R17 : « `notify_auth` et le point UnifiedPush complet vont dans le magasin de secrets
  (`notify/<device_id>/auth`, `notify/<device_id>/endpoint`) ; la base ne garde que l'hôte du point ».
- §8 : « jamais un secret, une clé, un `psk`, un sujet ntfy, un point UnifiedPush complet (tronqué à l'hôte) ni un
  octet de contenu » dans un journal ; identifiants d'appareil tronqués à 8 caractères.

**Interface** : direction « Atelier » (graphite `#0e0f11`, barre de gauche `#121316`, un seul accent ambre `#e0a458`
réservé au focus, au non-lu, à un setup en cours et à la ligne de dépôt) ; rien de J11d n'est ambre hors focus et
non-lu ; textes en français ; **toute taille fixe par `nyris_ui::zoom::scaled(px, cx)`**.

**Machine et tests**
- Au plus deux agents lourds sur la machine (celui-ci et celui de J11c) ; avant toute construction lourde `uptime`.
- Portes, à chaque tâche une fois au vert : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p
  nyris-fake-tracker` ; `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p <crates> -- --test-threads=3
  <filtres>` ; `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` ; `cargo fmt --all --check`.
- Porte Windows (toute tâche qui touche le démon) : faux compilateur C, puis `nice -n 10 cargo clippy -j 3 --target
  x86_64-pc-windows-msvc -p nyris-daemon --all-targets -- -D warnings` (script de J9a ; cible absente → noté dans le
  rapport, la CI Windows reste le filet).
- **Aucun envoi réel** : tout passe par le faux `curl` ; aucun test ne joint `ntfy.sh` ni un distributeur ; aucune
  commande réseau. `NYRIS_SECRET_STORE=file` dans chaque test (aucun test ne touche le vrai trousseau).
- Aucun processus laissé ; attentes d'un état réel à échéance (`test_support::until`), jamais de `sleep` fixe ; horloge
  simulée (`tokio::time::pause`) pour 30 s, 1 h, 90 s, 2 min.
- Aucun code GPL lu ; aucun implémenteur ne lance `nyris-app`.

## Review Focus

1. **Un secret de notification qui fuit** : point UnifiedPush complet, `auth`, sujet ntfy ou JWT VAPID dans l'argv de
   `curl` (`ps`), son environnement, le journal du démon, la base ou une erreur rendue. → T2
   (`curl_notify_no_secret_in_argv`), T3 (`notify_secrets_in_store_only`), T8 (`j11d_end_to_end`, recherche des valeurs
   dans argv, environnement, journal et base).
2. **Une notification iOS bavarde** : nom de machine, `host_id`, identifiant d'espace, nom d'agent ou titre d'espace dans
   le corps, les en-têtes ou l'URL envoyés à ntfy sans « détail » choisi. → T4 (`ntfy_text_generic`,
   `ntfy_headers_generic`).
3. **Rejeu et nonce** : deux envois du même clair donnent deux chiffrés différents (sel neuf) ; le compteur croît
   strictement, même après un redémarrage du démon ; il n'entre jamais dans le nonce. → T3 (`webpush_salt_fresh`,
   `counter_strictly_increasing`).
4. **Un client qui règle autre chose que lui** : l'appareil A désenregistre B ; une CLI distante se dit « présente » et
   fait taire le téléphone. → T1 (`notify_requests_self_only`), T5 (`presence_only_desktop_kind`).
5. **Un appareil révoqué qui reçoit encore** : révoqué pendant un regroupement de 30 s → rien de plus ne part, ses
   notifications sont effacées, ses secrets retirés du magasin. → T2 (`revoked_device_dropped`), T8.
6. **Un « Classer » rejoué** après une reconnexion : même `client_op_id` → même reçu, aucun second effet ; un autre
   identifiant agit. → T6 (`attention_set_idempotent`).

---

### Task 1 : contrat `notify.v1`, capacités, champs d'activité, enregistrement d'un appareil

**Files :** Create `crates/nyris-daemon/src/notify/{mod.rs,register.rs}`, `crates/nyris-daemon/tests/notify.rs` ;
Modify `proto/nyris/v1/{link.proto,daemon.proto,orchestration.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,lib.rs,link/scope.rs}` ; Test :
`#[cfg(test)]` de `nyris-protocol/src/lib.rs`, `register.rs`, `link/scope.rs`, `tests/notify.rs`.

**Interfaces :**
- Consumes : `link.proto` et sa règle des sections (J11a2 T1) ; `ConnHandle` et l'identité du lien qu'il porte
  (`device_id`, genre, portée ; J11a2 T3, nom à relire : `ConnHandle.link`) ; `effective_kind` (J8a) ;
  `link::scope::rule(&Method) -> Rule` et `Rule::{Read, Control, ControlHuman, HumanGesture, LocalOnly}` (J11a2 T4,
  noms repris par J11b T1) ; magasin `nyris_link::secrets::SecretStore { kind, get, set, delete }`, `SecretBytes` et
  `names::{NOTIFY_VAPID, notify_auth(id), notify_endpoint(id)}` (J11a1 T6), tenu par l'état du démon (J11a2 ; nom du
  champ à relire) ; section vide `// J11d (notify.v1)` de `link.proto` laissée par J11b ; table `devices` et ses colonnes `notify_*` (`0016`, J11a2 T2) ; `Db::device(id)` (J11b T4, nom à
  relire) ; `ActivityEvent` (J10c T1) ; `require` du client (J5a) ; `ClientCaps`, `CAPABILITIES`, `dispatch`,
  `mutates` (`server.rs`).
- Produces :
  - `link.proto`, section `// J11d (notify.v1)` (en-tête : capacité, règle « appareil qui appelle seulement ») :
    - `enum NotifyPresence { NOTIFY_PRESENCE_AWAY = 0; NOTIFY_PRESENCE_ALWAYS = 1; NOTIFY_PRESENCE_NEVER = 2; }`
      (défaut : « absent seulement ») ;
    - `UnifiedPushTarget { string endpoint = 1; bytes p256dh = 2; bytes auth = 3; }` (`p256dh` : clé publique P-256
      SEC1 non compressée de l'app, 65 octets ; `auth` : 16 octets ; RFC 8291 ; `endpoint` vide : demande de la clé
      VAPID seule, Ruling 2) ; `NtfyTarget { string server = 1; }` (vide : `notify.ntfyServer` de l'hôte, défaut
      `https://ntfy.sh`) ;
    - `NotifyRegister { oneof target { UnifiedPushTarget unifiedpush = 1; NtfyTarget ntfy = 2; } }` ;
    - `NotifyRegistration { string kind = 1; bytes vapid_public_key = 2; string ntfy_server = 3; string ntfy_topic = 4;
      string ntfy_subscribe_link = 5; }` (`kind` : `vapid`, `unifiedpush`, `ntfy` ; `vapid_public_key` : 65 octets ;
      `ntfy_subscribe_link` : `ntfy://<hôte>/<sujet>`) ;
    - `NotifyUnregister {}` ; `NotifyTest { string device_id = 1; }` (vide = l'appareil qui appelle) ;
    - `NotifySettingsSet { optional NotifyPresence presence = 1; bool hosts_set = 2; repeated string hosts = 3;
      optional bool detailed = 4; optional string ntfy_server = 5; }` (`hosts_set` vrai : `hosts` remplace la liste,
      vide = toutes) ;
    - `PresenceReport { bool present = 1; }` ;
    - `AttentionSet { string client_op_id = 1; oneof target { string activity_event_id = 2; string terminal_id = 3; }
      oneof action { bool read = 4; bool settle = 5; int64 snooze_until_ms = 6; bool reopen = 7; } }` ;
    - `SpeechTranscribe { bytes pcm = 1; string language = 2; }` ; `Transcript { string text = 1; string language = 2; }` ;
    - `NotifyResolve { string token = 1; }` ; `NotifyTarget { string activity_event_id = 1; string workspace_id = 2;
      string terminal_id = 3; string chat_id = 4; string kind = 5; bool expired = 6; }`.
  - `daemon.proto` : `Request` 276 `NotifyRegister notify_register`, 277 `NotifyUnregister notify_unregister`, 278
    `NotifySettingsSet notify_settings_set`, 279 `NotifyTest notify_test`, 280 `PresenceReport presence_report`, 281
    `AttentionSet attention_set`, 282 `SpeechTranscribe speech_transcribe`, 312 `NotifyResolve notify_resolve` ;
    `Response` 138 `NotifyRegistration notify_registration`, 139 `Transcript transcript`, 149 `NotifyTarget
    notify_target` ; commentaires `// J11d (notify.v1)`. Les autres réponses sont `Empty` (3).
  - `orchestration.proto` (J10c) : `ActivityEvent { … int64 snoozed_until = 1010; int64 settled_at = 1011; }` (0 =
    absent ; commentaire « J11d »).
  - `nyris-protocol` : `pub const CAP_NOTIFY: &str = "notify.v1"; pub const CAP_SPEECH_HOST: &str = "speech.host.v1";`.
  - `client.rs` (chacune `require(CAP_NOTIFY)` sauf `speech_transcribe` : `require(CAP_SPEECH_HOST)`) :
    `notify_register(&self, r: v1::NotifyRegister) -> Result<v1::NotifyRegistration, ClientError>` ;
    `notify_unregister(&self)` ; `notify_settings_set(&self, s: v1::NotifySettingsSet)` ; `notify_test(&self,
    device_id: &str)` ; `presence_report(&self, present: bool)` ; `attention_set(&self, a: v1::AttentionSet)` ;
    `speech_transcribe(&self, pcm: Vec<u8>, language: &str) -> Result<v1::Transcript, _>` ; `notify_resolve(&self,
    token: &str) -> Result<v1::NotifyTarget, _>`. `ClientKind::Desktop` annonce `notify.v1`.
  - `server.rs` : `CAPABILITIES` gagne `CAP_NOTIFY` ; `CAP_SPEECH_HOST` ajouté à `HelloAck.capabilities` seulement si
    `State.speech` est posé (T7) ; `ClientCaps { …, notify: bool }` ; bras 276–282, 312 vers `notify::dispatch`, qui
    rend `unsupported` (« not yet ») pour ce que les tâches 2 à 7 n'ont pas encore servi ; `mutates()` gagne les cinq
    requêtes listées plus haut.
  - `link/scope.rs` : les huit règles de la section « Portées » ; une ligne chacune dans le test de table de J11a2
    (`scope_rule_exhaustive`).
  - `register.rs` :
    - `pub(crate) enum Caller { Device { id: String, kind: DeviceKind }, Local }` ; `pub(crate) fn caller(conn:
      &ConnHandle) -> Caller` (`DeviceKind` : `Mobile`, `Machine`, d'après `devices.kind`) ;
    - `pub(crate) fn endpoint_host(url: &str) -> Result<String, v1::Error>` (pur : `https://` seulement, hôte non vide,
      sans identifiants `user@` ; sinon `invalid_argument` « push endpoint must be https ») ;
    - `pub(crate) async fn register(state, conn, r: v1::NotifyRegister) -> Result<v1::NotifyRegistration, v1::Error>` :
      `Caller::Local` ou appareil `Machine` → `scope_denied` ; `unifiedpush` à `endpoint` vide → clé publique VAPID
      (T3 ; avant T3 : `unsupported`), rien d'écrit ; `unifiedpush` → `endpoint_host`, `p256dh` de 65 octets
      commençant par `0x04`, `auth` de 16 octets (sinon `invalid_argument`), point complet et `auth` dans le magasin
      (`names::notify_endpoint(id)`, `names::notify_auth(id)`), base : `notify_kind = 'unifiedpush'`,
      `notify_endpoint` = hôte seul, `notify_p256dh`, `notify_auth` NULL, compteur gardé ; `ntfy` → serveur de
      `NtfyTarget.server` (HTTPS, `endpoint_host`) ou celui de l'hôte, `notify_kind = 'ntfy'`, `notify_endpoint` = URL
      du serveur (sans sujet : pas un secret), rend serveur, sujet (T4) et lien d'abonnement ; un appareil qui change de genre efface l'ancien enregistrement ;
    - `unregister(state, conn)` : base remise à NULL (hors `notify_presence`, `notify_hosts`, `notify_detailed`,
      gardés), secrets `notify/<id>/*` effacés du magasin ;
    - `settings_set(state, conn, s)` : `Local` → seul `ntfy_server` (HTTPS, `endpoint_host`, écrit dans
      `daemon_settings` `notify.ntfyServer`) ; un champ d'appareil depuis `Local` → `invalid_argument` ; un appareil →
      ses champs seulement, `ntfy_server` → `scope_denied` ; `hosts` : 64 au plus ;
    - `pub(crate) fn forget_device(state, device_id: &str)` : efface base et secrets de notification de cet appareil
      (appelé par T2 à la révocation).
- [ ] **Step 0 : numéros libres** : `grep -nE "= (27[6-9]|28[0-2]|312);" proto/nyris/v1/daemon.proto`, `grep -nE "=
  (13[89]|149);" proto/nyris/v1/daemon.proto` dans les oneofs ; `grep -nE "= 101[01];" proto/nyris/v1/orchestration.proto`
  → aucun pris. Sinon : renuméroter dans le bloc de J11d, mettre à jour les tables de ce plan et de la spec, puis
  continuer. Relire aussi sur `main` les noms réels de l'identité du lien sur `ConnHandle`, des règles de `scope.rs`, du
  magasin de secrets et de `activity_events` ; les reporter dans ce plan s'ils diffèrent.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `notify_messages_roundtrip` (`NotifyRegister { unifiedpush }`, `AttentionSet { terminal_id,
    snooze_until_ms }`, `NotifyTarget { expired }` → décodés à l'identique) ; `activity_event_without_j11d_reads` (un
    `ActivityEvent` de J10c encodé → `snoozed_until == 0`, `settled_at == 0`).
  - `register.rs` : `endpoint_host_rules` (`http://a/x`, `https:///x`, `https://u:p@a/x` → refusés ;
    `https://push.example.org/up/abc` → `push.example.org`).
  - `client.rs` : `notify_methods_need_cap` (faux démon sans `notify.v1` → les huit méthodes rendent `unsupported`,
    rien d'envoyé).
  - `scope.rs` : `scope_rule_exhaustive` étendu (les huit variantes ont la règle de la section « Portées »).
  - `tests/notify.rs` (démon réel, deux téléphones appairés par le harnais de J11b) : `notify_requests_self_only` (A
    s'enregistre en ntfy, B en UnifiedPush ; `NotifyUnregister` de A → la ligne de B intacte ; `NotifyTest {
    device_id: B }` venu de A → `scope_denied`) ; `notify_local_rules` (connexion locale : `NotifyRegister` →
    `scope_denied` ; `NotifySettingsSet { ntfy_server: "https://ntfy.example.org" }` → écrit ; `{ presence }` →
    `invalid_argument`) ; `notify_machine_device_refused` (appareil `machine` → `scope_denied`) ;
    `notify_read_scope_refused` (téléphone `read` → `scope_denied`, §15 R5) ; `unifiedpush_keys_validated` (`p256dh`
    de 64 octets, `auth` de 15 → `invalid_argument`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3 notify_
  activity_event_without endpoint_host scope_rule unifiedpush_keys` → FAIL (types absents).
- [ ] **Step 3 :** écrire le contrat, les constantes, les méthodes, les bras, `register.rs`.
- [ ] **Step 4 :** même commande → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « protocole : notify.v1, enregistrement des téléphones pour les notifications ».

### Task 2 : envoi par l'appel `curl` gardé, file, regroupement, plafonds, révocation

**Files :** Create `crates/nyris-daemon/src/notify/queue.rs` ; Modify `crates/nyris-daemon/src/{net/curl.rs,
vault/curl_stdin.rs,notify/mod.rs,activity_feed.rs,link/devices.rs,main.rs}`, `crates/nyris-fake-tracker/src/main.rs` ; Test :
`#[cfg(test)]` de `queue.rs`, `curl.rs`, `tests/notify.rs`.

**Interfaces :**
- Consumes : `net::curl::{locate, call, Call, Provider, args, env}` et `vault::curl_stdin::Auth` (J10e T3, version du
  2026-12-28 ; noms relus sur J10 fusionné) ; `activity_feed::record` et le moment où `needs_human` est levé (J10c T1) ;
  `AgentState.kind` (J6a) ; `workspaces.muted` (J6c T2) ; révocation et expiration des appareils
  (`link::devices::revoke(state, id, by: RevokedBy)`, J11b T4, et son accroche `// J11d : notifications` ;
  `RevokedBy::Expiry` par `expiry_loop`) ; `forget_device` (T1) ; `Paths` (`NYRIS_HOME`).
- Produces :
  - `net/curl.rs` (J10e) — même fonction `call`, rien de dupliqué :
    - `Provider::Notify` (sémaphore de 4 comme les autres fournisseurs) ; *(réconciliation du 2026-12-28 : un en-tête
      secret — jeton ntfy, `Authorization` VAPID — passe par `Call.auth: Auth` de J10e (`Auth::Header`), écrit par
      `curl_stdin::config` ; `Target::Secret.headers` ne porte que des en-têtes non secrets ; pas de `secret_config` : la configuration est
      rendue par `curl_stdin::config`, étendu ci-dessous)* ;
  - `vault/curl_stdin.rs` (J10e, étendu ici, premier jalon qui en a besoin) : `config(url: &str, auth: &Auth, method:
    &str, headers: &[(String, String)], body: Body<'_>) -> Result<Zeroizing<String>, v1::Error>` avec `pub(crate) enum
    Body<'a> { None, Json(&'a str), File(&'a Path) }` ; `Content-Type: application/json` seulement avec `Body::Json` ;
    `Accept: application/json` n'est plus forcé : `call` le passe dans `headers` pour `Linear` et `Jira` (configuration
    des tickets identique ; J11d adapte les appels des tests de J10e à la signature, mêmes lignes attendues) ; `Body::File` → `data-binary = "@<chemin>"` ; nom d'en-tête
    `^[A-Za-z0-9-]{1,40}$`, `\r`, `\n`, NUL refusés → `invalid_argument`. J12i (`fetch_args`), J13a (`headers`, `form`)
    et J14a l'appellent, aucun ne réécrit ces lignes ;
    - `pub(crate) enum Target<'a> { Argv(&'a str), Secret { url: &'a str, headers: Vec<(String, String)>, body_file:
      Option<&'a Path> } }` (champ `Call.target`) : `Secret` → argv `-q -K - --proto =https --tlsv1.2 -sS --max-time
      <s> --max-filesize <n> -o - -w "\n%{http_code}"` sans URL ni en-tête, et sur stdin la configuration rendue par
      `curl_stdin::config(url, &c.auth, method, &headers, body_file.map_or(Body::None, Body::File))` ;
    - `Call.max_time_s` (20 pour les tickets, **10** pour `Notify`) ; `Call.retries: &'static [Duration]` (vide pour
      les tickets ; `Notify` : `[1 s, 4 s]`, soit 3 essais) : nouvel essai sur échec réseau de `curl` (codes 6, 7, 28,
      35, 52, 56), 5xx ou 429 ; jamais sur un autre 4xx ; 3xx → refus comme J10e (aucun `-L`).
  - `notify/queue.rs` :
    - `pub(crate) enum NotifyKind { AgentDone, AgentBlocked, Question, Approval, HumanGate, MailForHuman, Test, Summary,
      Clear }` ; `pub(crate) fn kind_of(ev: &v1::ActivityEvent, block: Option<v1::BlockKind>) -> Option<NotifyKind>`
      (pur : `turn_done` → `AgentDone` ; `agent_blocked` → `Question` si `QUESTION`, sinon `AgentBlocked` ;
      `approval_proposed` → `Approval` ; `gate_human` → `HumanGate` ; `mail_for_human` → `MailForHuman` ; tout autre
      genre → `None`) ;
    - `pub(crate) struct Item { pub device_id: String, pub kind: NotifyKind, pub event_id: String, pub group: String,
      pub origin_host: String, pub title: String, pub body: String, pub progress: Option<String>, pub at_ms: i64 }`
      (`group` : `terminal_id`, sinon `chat_id`, sinon `dispatch_id`, sinon l'identifiant de l'événement) ;
    - `pub(crate) const GROUP_WINDOW: Duration = 30 s; pub(crate) const HOURLY_CAP: u32 = 20;` ;
    - `pub(crate) struct Burst` (pur, horloge passée en argument) : `offer(&mut self, item, now) -> Offer` (`Offer::Now`
      pour le premier d'un groupe ; `Offer::Held` pour les suivants dans les 30 s, fusionnés : dernier état, corps « 3
      événements ») ; `due(&mut self, now) -> Vec<Item>` (les groupes tenus à 30 s) ; `cap(&mut self, device, now) ->
      Cap` (`Send`, ou `Count` au-delà de 20 dans l'heure glissante) ; `summaries(&mut self, now) -> Vec<(String,
      u32)>` (un résumé par appareil et par heure : « N notifications de plus ») ;
    - `pub(crate) struct Notifier` (champ de l'état du démon) : `on_recorded(&self, ev: &v1::ActivityEvent)` (appelé
      par `activity_feed::record` après l'écriture) : genre retenu → espace en sourdine → rien ; pour chaque appareil
      non révoqué qui a un `notify_kind`, `route(device, present)` de T5 (avant T5 : toujours), filtre `notify_hosts`
      (Ruling 9), `Burst`, puis envoi par `send(item)` (T3, T4 ; avant eux : `unsupported` journalisé) ; un envoi en
      échec → `notify_failed` journalisé avec l'hôte du point seul, jamais remonté à l'agent ;
    - `on_revoked(&self, device_id)` (appelé à l'accroche `// J11d : notifications` de `devices::revoke`, J11b T4,
      donc aussi à l'expiration) : file et groupes de l'appareil
      vidés, `Clear` de tout ce qui lui a été montré (T6), puis `forget_device` ;
    - `NotifyTest` (bras 279) : `Item` de genre `Test` (« Test de Nyris ») hors présence et hors regroupement ; la
      réponse attend la fin de l'envoi (35 s au plus) : échec → `notify_failed` avec le code HTTP ;
    - réponse 404 ou 410 du point UnifiedPush ou de ntfy → enregistrement de l'appareil effacé (`unregister`), journal
      « push endpoint gone ».
  - `<NYRIS_HOME>/notify/out/` (0700) : fichiers de corps 0600 `<16 hex>.bin`, effacés après l'appel ; le dossier est
    vidé au démarrage du démon (`main.rs`).
  - Faux `curl` (`nyris-fake-tracker`, J10e) : lit `-K -` sur stdin, note la configuration, recopie le fichier de
    `data-binary` dans son relevé, rend la réponse du scénario.
- [ ] **Step 1 : tests rouges** :
  - `curl.rs` : `curl_config_golden` (URL et deux en-têtes → texte exact, guillemets échappés ; en-tête avec `\n` →
    `invalid_argument`) ; `curl_notify_args_golden` (`-q` en premier, `-K -` en second, `--max-time 10`, aucun `-L`,
    aucune URL dans argv).
  - `queue.rs` : `notify_kinds_mapping` (douze genres de J10c → six retenus, `QUESTION` → `Question`) ;
    `group_30s_first_immediate` (`tokio::time::pause` : trois fins du même agent en 10 s → un `Now`, puis un seul `due`
    fusionné à 30 s ; un autre agent → son propre `Now`) ; `cap_20_per_hour_then_summary` (25 en une heure → 20 envois,
    puis un résumé « 5 notifications de plus » à l'heure suivante, un seul).
  - `tests/notify.rs` : `curl_notify_no_secret_in_argv` (téléphone UnifiedPush ; un agent finit → le faux `curl` relève
    un argv sans le chemin du point ni `auth`, un environnement sans eux, la configuration sur stdin avec l'URL
    complète ; le fichier de corps n'existe plus après l'appel) ; `notify_within_5s` (fin d'agent simulée par un hook
    de J6 → appel du faux `curl` relevé en ≤ 5 s) ; `muted_workspace_skipped` ; `revoked_device_dropped` (deux fins en
    10 s, révocation pendant la fenêtre de 30 s → un seul appel d'envoi, puis l'appel « effacer », puis plus rien ;
    `notify/<id>/*` absents du magasin) ; `notify_retries_3_spaced` (scénario 503, 503, 200 → trois appels espacés de
    ≥ 1 s puis ≥ 4 s ; 400 → un seul appel) ; `notify_gone_clears_registration` (410 → `notify_kind` NULL) ;
    `notify_test_reports_failure` (scénario 500 trois fois → `NotifyTest` rend `notify_failed`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-fake-tracker` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 curl_config
  curl_notify notify_kinds group_30s cap_20 notify_within muted_workspace revoked_device notify_retries notify_gone
  notify_test_reports` → FAIL.
- [ ] **Step 3 :** implémenter (l'envoi UnifiedPush et ntfy des tests passe par un `send` provisoire qui poste le titre
  en clair vers le faux `curl` ; remplacé en T3 et T4).
- [ ] **Step 4 :** → PASS ; les tests de J10e (`tracker_curl_guarded`, `curlrc_ignored`, `args_order_and_no_token`)
  restent verts ; portes ; porte Windows.
- [ ] **Step 5 :** commit « notifications : appel curl à cible secrète, file, regroupement, plafonds ».

### Task 3 : UnifiedPush — RFC 8291 (`aes128gcm`) et VAPID (RFC 8292) par `ring`

**Files :** Create `crates/nyris-daemon/src/notify/{webpush.rs,vapid.rs}` ; Modify `crates/nyris-daemon/Cargo.toml`
(`ring = "0.17.14"` direct ; `[dev-dependencies] p256` avec la fonction `ecdh`), `Cargo.lock`,
`crates/nyris-daemon/src/notify/{queue.rs,register.rs}`, `crates/nyris-daemon/src/link/rekey.rs` (J11c T4, s'il est
déjà fusionné : accroche `// J11d : secrets à migrer` de `migrate_secrets` → `NOTIFY_VAPID`, `notify_auth(id)`,
`notify_endpoint(id)` ; sinon J11c le fait en second) ; Test : `#[cfg(test)]` de `webpush.rs`, `vapid.rs`,
`tests/notify.rs`.

**Interfaces :**
- Consumes : `Burst`, `Item`, `Notifier::send` (T2) ; magasin de secrets (`notify/vapid`, `notify/<id>/{endpoint,auth}`) ;
  `devices.notify_p256dh`, `last_notify_counter` ; `curl::call` en `Target::Secret` (T2).
- Produces (en-tête : RFC 8291, RFC 8188, RFC 8292 ; aucune primitive écrite à la main) :
  - `webpush.rs` :
    - `pub(crate) const RECORD_SIZE: u32 = 4096; pub(crate) const MAX_SEALED: usize = 4096;`
    - `pub(crate) trait Ephemeral { fn public(&self) -> [u8; 65]; fn agree(self, peer: &[u8; 65]) -> Result<[u8; 32],
      v1::Error>; }` ; implémentation de production par `ring::agreement::EphemeralPrivateKey` (`ECDH_P256`) ;
      implémentation de test par `p256` (clé de l'annexe de la RFC, dev-dependency seulement) ;
    - `pub(crate) fn seal(eph: impl Ephemeral, salt: [u8; 16], ua_public: &[u8; 65], auth: &[u8; 16], plaintext: &[u8])
      -> Result<Vec<u8>, v1::Error>` (pur hors `eph`) : `ecdh_secret` ; `PRK_key = HKDF-Extract(auth, ecdh_secret)` ;
      `IKM = HKDF-Expand(PRK_key, "WebPush: info" ‖ 0x00 ‖ ua_public ‖ as_public, 32)` ; `PRK = HKDF-Extract(salt,
      IKM)` ; `CEK = Expand(PRK, "Content-Encoding: aes128gcm" ‖ 0x00, 16)` ; `NONCE = Expand(PRK, "Content-Encoding:
      nonce" ‖ 0x00, 12)` ; un seul enregistrement : `AES-128-GCM(CEK, NONCE, plaintext ‖ 0x02)` ; en-tête `salt ‖
      rs (4 octets, gros-boutiste) ‖ idlen = 65 ‖ as_public` (`ring::hkdf`, `ring::aead`) ;
    - `pub(crate) fn plaintext(item: &Item, host_id: &str, counter: u64, link: &str, with_body: bool) -> Vec<u8>` (JSON
      compact : `{"v":1,"host_id","counter","at","type","title","body","link","tag","activity_event_id","progress"}` ;
      `link` = `nyris://h/<host_id>/a/<activity_event_id>` (lien direct : le clair est chiffré de bout en bout ; forme
      de J11k2 T10) ; `type` :
      `agent_done`, `agent_blocked`, `question`, `approval`, `gate`, `mail`, `test`, `summary`, `clear` ; `tag` = groupe
      ; `progress` : `{"state": "working" | "blocked" | "done", "since": <ms>}` pour la notification en cours et les
      Live Updates d'Android, §5.16) ;
    - `pub(crate) async fn send(state, device_id, item) -> Result<(), v1::Error>` : compteur `last_notify_counter + 1`
      écrit en base **avant** l'envoi (transaction) ; sel neuf (`SystemRandom`) ; scellé > `MAX_SEALED` → refait sans
      corps (titre et lien seuls) ; en-têtes `Content-Encoding: aes128gcm`, `TTL: 86400`, `Urgency: high` pour ce qui
      attend l'humain (`normal` sinon), `Authorization: vapid t=<jwt>, k=<base64url de la clé publique>` ; `Target::Secret`
      vers le point lu dans le magasin.
  - `vapid.rs` :
    - `pub(crate) fn key(state) -> Result<EcdsaKeyPair, v1::Error>` : PKCS#8 lu dans le magasin (`notify/vapid`), tiré
      par `EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, …)` et écrit au premier usage ;
    - `pub(crate) fn jwt(key: &EcdsaKeyPair, audience: &str, now_s: u64) -> Result<String, v1::Error>` (en-tête
      `{"typ":"JWT","alg":"ES256"}`, revendications `{"aud":"https://<hôte>[:port]","exp":now+12 h}` ; `sub` seulement
      si `daemon_settings` `notify.vapidSubject` est posé ; signature fixe r‖s ; base64url sans remplissage) ;
    - `pub(crate) fn audience(endpoint: &str) -> String` (pur : schéma, hôte, port non standard).
  - `register.rs` : `unifiedpush` à `endpoint` vide rend `NotifyRegistration { kind: "vapid", vapid_public_key }`
    (65 octets).
- [ ] **Step 0 :** relire l'annexe de la RFC 8291 (exemple « When I grow up, I want to be a watermelon » : clés, sel,
  corps attendu) et RFC 8292 §2 ; vérifier la version et la licence de `p256` (`cargo tree -e normal -i p256` vide :
  dev-dependency seulement ; licence « Apache-2.0 OR MIT ») ; noter les valeurs dans le rapport de tâche.
- [ ] **Step 1 : tests rouges** :
  - `webpush.rs` : `webpush_rfc8291_vector` (§9 : clé éphémère, `ua_public`, `auth`, sel et clair de l'annexe →
    corps scellé égal octet pour octet à celui de la RFC) ; `webpush_salt_fresh` (deux `send` du même `Item` vers le
    faux `curl` → deux corps différents, deux sels différents) ; `webpush_size_bounded` (corps de 6 000 octets → scellé
    ≤ 4 096, clair sans `body`, avec `title` et `link`) ; `plaintext_fields` (clés exactes, `type` par genre).
  - `vapid.rs` : `vapid_jwt_es256_verifies` (signature vérifiée par `ring::signature::ECDSA_P256_SHA256_FIXED` avec la
    clé publique rendue ; `aud == "https://push.example.org"`, `exp - now ≤ 86 400`) ; `vapid_audience_port`
    (`https://a.example:8443/x` → `https://a.example:8443`).
  - `tests/notify.rs` : `notify_unifiedpush_encrypted` (§9 : téléphone simulé avec une clé `p256` ; un agent finit →
    corps relevé par le faux `curl` déchiffré avec la clé privée de test et `auth` → JSON `type == "agent_done"`,
    `counter == 1`, `host_id` juste ; en-tête `Authorization: vapid` présent dans la configuration) ;
    `counter_strictly_increasing` (trois envois → 1, 2, 3 ; démon relancé → 4) ; `notify_secrets_in_store_only`
    (`devices.notify_endpoint` = hôte seul, `notify_auth` NULL ; `notify/<id>/auth`, `notify/<id>/endpoint` et
    `notify/vapid` dans le fichier du magasin ; ni le chemin du point ni `auth` dans `nyris.db`, le journal du démon,
    `ps` du faux `curl`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  webpush_ plaintext_fields vapid_ notify_unifiedpush counter_strictly notify_secrets` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « notifications : UnifiedPush chiffré (RFC 8291) et VAPID par ring ».

### Task 4 : ntfy (sujet dérivé, texte générique, détail choisi) et `NotifyResolve`

**Files :** Create `crates/nyris-daemon/src/notify/{ntfy.rs,tokens.rs}` ; Modify
`crates/nyris-daemon/src/notify/{mod.rs,queue.rs,register.rs}` ; Test : `#[cfg(test)]` de `ntfy.rs`, `tokens.rs`,
`tests/notify.rs`.

**Interfaces :**
- Consumes : secret d'hôte (`names::HOST_SECRET`, J11a1 T6) et `nyris_link::kdf::{derive, Label::NotifyTopic}`
  (J11a1 : HKDF-SHA256, sel vide, `info` = `nyris-notify-topic/v1` ‖ 0x00 ‖ `id`) ; `daemon_settings` `notify.ntfyServer` (T1) ; `devices.notify_detailed`, nom de
  machine (`LinkSettings.machine_name`, J11a2) ; `Item` (T2) ; `curl::call` (T2).
- Produces :
  - `ntfy.rs` :
    - `pub(crate) const DEFAULT_SERVER: &str = "https://ntfy.sh";`
    - `pub(crate) fn topic(host_secret: &[u8; 32], device_id: &str) -> String` (`derive(host_secret,
      Label::NotifyTopic, device_id.as_bytes())`, 17 premiers octets → base32 RFC 4648 minuscule sans remplissage, 26
      premiers caractères = 130 bits ; encodeur base32 de quelques lignes, sans crate) ;
    - `pub(crate) fn generic_text(kind: NotifyKind) -> (&'static str, &'static str)` (pur, titre et corps) :
      `AgentDone` « Un agent a fini » ; `AgentBlocked` « Un agent attend votre accord » ; `Question` « Un agent attend
      une réponse » ; `Approval` « Une approbation est demandée » ; `HumanGate` « Une étape attend votre feu vert » ;
      `MailForHuman` « Un message vous attend » ; `Summary` « Des agents ont besoin de vous » ; `Test` « Test de Nyris » ;
      corps vide ;
    - `pub(crate) fn detailed_text(item: &Item, machine: &str) -> (String, String)` (titre « <agent> — <espace> sur
      <machine> », corps = titre d'activité de J10c, 120 signes) ;
    - `pub(crate) fn headers(item: &Item, link: &str, detailed: bool) -> Vec<(String, String)>` : `Title`, `Click:
      <link>`, `Priority: high` pour ce qui attend l'humain, `Tags` jamais en générique ;
    - `pub(crate) async fn send(state, device_id, item) -> Result<String /* id du message */, v1::Error>` : POST
      `<serveur>/<sujet>` en `Target::Secret`, corps = texte dans un fichier de `notify/out/` ; l'`id` lu dans la
      réponse JSON est gardé en mémoire avec le groupe (retrait, T6).
  - `tokens.rs` (Ruling 8) : `pub(crate) struct LinkTokens` (champ de l'état) : `issue(&self, ev: &v1::ActivityEvent) ->
    String` (`nyris://n/<26 caractères base32 de 128 bits aléatoires>`, 7 jours, 10 000 au plus, les plus anciens
    d'abord sortis) ; `resolve(&self, token) -> v1::NotifyTarget` (inconnu ou périmé → `expired: true`) ; bras 312.
    Seul iOS s'en sert (`Click`) ; Android reçoit le lien direct dans son clair chiffré (T3).
  - `register.rs` : `ntfy` rend `ntfy_server`, `ntfy_topic`, `ntfy_subscribe_link = "ntfy://<hôte>/<sujet>"`.
- [ ] **Step 0 :** relire la documentation publique de ntfy (publication par POST, en-têtes `Title`, `Click`,
  `Priority`, réponse JSON et son `id`) ; noter les formes dans le rapport.
- [ ] **Step 1 : tests rouges** :
  - `ntfy.rs` : `ntfy_text_generic` (§9 : pour chaque genre, titre et corps sans nom de machine, `host_id`, identifiant
    d'espace, nom d'agent ni titre d'espace ; `detailed` → le titre porte agent, espace et machine) ;
    `ntfy_headers_generic` (en générique : aucun `Tags`, `Click` = `nyris://n/…`, rien d'autre que `Title`, `Click`,
    `Priority`) ; `ntfy_topic_26_base32` (26 caractères `[a-z2-7]`, stable pour un couple, différent entre deux
    appareils et entre deux secrets d'hôte).
  - `tokens.rs` : `tokens_expire_and_cap` (horloge simulée : 7 jours + 1 s → `expired` ; 10 001 jetons → le premier
    sorti).
  - `tests/notify.rs` : `ntfy_send_generic_by_default` (iPhone simulé ; un agent finit → configuration relevée :
    URL `<serveur>/<sujet>`, `Title: Un agent a fini`, corps sans nom de machine ; réglage `detailed` → titre détaillé) ;
    `notify_resolve_token` (le jeton relevé dans `Click` → `NotifyResolve` rend l'événement, l'espace et le terminal ;
    jeton inventé → `expired`) ; `ntfy_server_https_only` (`NotifySettingsSet { ntfy_server: "http://x" }` →
    `invalid_argument`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  ntfy_ tokens_expire notify_resolve` → FAIL.
- [ ] **Step 3 :** implémenter (le `send` provisoire de T2 disparaît).
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « notifications : ntfy générique, sujet dérivé, liens opaques résolus par le lien ».

### Task 5 : présence (démon et app, sur chaque `Link`), filtres par machine, Réglages

**Files :** Create `crates/nyris-daemon/src/notify/presence.rs`, `crates/nyris-app/src/presence.rs` ; Modify
`crates/nyris-daemon/src/{notify/{mod.rs,queue.rs},server.rs}` (connexion fermée → présence retirée),
`crates/nyris-app/src/{main.rs,daemon_link.rs,settings_window/devices.rs}` ; Test : `#[cfg(test)]` de `presence.rs`
(démon et app), `settings_window/devices.rs`, `tests/notify.rs`.

**Interfaces :**
- Consumes : `effective_kind` (J8a) et genre délégué d'un tunnel (J11b T7) ; `ConnHandle.id` ; `Link` et
  `Link::connection()` (`daemon_link.rs`) ; Réglages > Appareils (`settings_window/devices.rs`, J11b T9 : fonction vide
  `section_notifications` laissée pour J11d) et la liste `DeviceList` ; `Device.notify_kind` (26, rempli par
  `devices::list`, J11b T4).
- Produces (en-tête : Orca `desktop-client-presence.ts`, `desktop-away-state.ts`) :
  - démon, `presence.rs` :
    - `pub(crate) const REPORT_TTL: Duration = 90 s;` ;
    - `pub(crate) struct Presence` (champ de l'état) : `report(&self, conn: u64, present: bool, now)` ;
      `connected(&self, conn: u64, now)` (connexion de genre `desktop` : présente par défaut, Ruling 6) ;
      `closed(&self, conn: u64)` ; `any_present(&self, now) -> bool` (un rapport de plus de 90 s compte absent) ;
    - `pub(crate) fn route(mode: v1::NotifyPresence, any_desktop_present: bool) -> bool` (pur : `ALWAYS` → vrai ;
      `NEVER` → faux ; `AWAY` → `!any_desktop_present`) ; `Notify::Test` passe toujours ;
    - `pub(crate) fn host_allowed(hosts: &[String], origin_host: &str) -> bool` (pur : liste vide → vrai) ;
    - bras 280 : genre effectif autre que `desktop` → `scope_denied` ; sinon `report`.
  - app, `presence.rs` :
    - `pub(crate) const AWAY_AFTER: Duration = 2 min; pub(crate) const HEARTBEAT: Duration = 30 s;` ;
    - `pub(crate) struct PresenceState { last_input: Instant, focused_windows: usize }` ; `pub(crate) fn present(&self,
      now) -> bool` (pur : au moins une fenêtre de Nyris au focus **et** une saisie clavier ou souris depuis moins de
      2 min) ;
    - `pub(crate) struct Presence` (entité globale) : saisie notée par un observateur de clavier et de souris sur
      chaque fenêtre ; focus par `observe_window_activation` ; envoi de `presence_report` à chaque changement, toutes
      les 30 s, et à chaque connexion ; `pub(crate) fn subscribe_link(&mut self, link: Entity<Link>, cx)` : le `Link`
      local est inscrit au démarrage ; J11e T2 inscrit chaque `Link` d'un hôte distant (§15 R24) ; un `Link` sans
      `notify.v1` est sauté ; une erreur est journalisée, jamais montrée.
  - `queue.rs` : `Notifier::on_recorded` consulte `route` et `host_allowed` pour chaque appareil.
  - Réglages > Appareils (`settings_window/devices.rs`, `section_notifications` remplie) : colonne « Notifications » (« Android », « iPhone (ntfy) », «
    — ») ; action de ligne « Envoyer une notification de test » (`NotifyTest { device_id }`, toast « Notification
    envoyée » ou l'erreur) ; section « Notifications » : champ « Serveur ntfy » (`https://ntfy.sh` par défaut,
    `NotifySettingsSet { ntfy_server }`) et le rappel « Un serveur ntfy à vous ne réveille l'iPhone que s'il est
    réglé avec `upstream-base-url`. » ; lignes de 28 px (`zoom::scaled(28., cx)`).
- [ ] **Step 1 : tests rouges** :
  - démon `presence.rs` : `presence_route_rules` (table des six cas) ; `presence_ttl_90s` (`tokio::time::pause` :
    rapport « présent » puis 91 s → `any_present` faux) ; `presence_default_on_connect` ; `host_allowed_rules`.
  - app `presence.rs` : `presence_away_after_2min_idle` (horloge de test : saisie, 119 s → présent, 121 s → absent,
    un `PresenceReport { present: false }` reçu par le faux démon) ; `presence_away_on_focus_loss` (toutes les fenêtres
    sans focus → absent tout de suite) ; `presence_heartbeat_30s` ; `presence_resent_on_reconnect` (faux démon coupé
    puis revenu → un rapport à la connexion) ; `presence_every_link` (deux `Link` inscrits → un rapport sur chacun).
  - `settings_window/devices.rs` : `notifications_column_and_test` (faux démon : la colonne montre le genre ; l'action
    envoie `NotifyTest` avec l'identifiant de la ligne) ; `ntfy_server_field_reminder` (rappel affiché ; saisie
    `http://…` → erreur inline, rien d'envoyé).
  - `tests/notify.rs` : `notify_presence_skips` (§9 : connexion `desktop` présente → fin d'agent, aucun appel du faux
    `curl` dans les 5 s ; rapport `absent` → la fin suivante est envoyée ; mode `ALWAYS` → envoyée même présente ;
    `NEVER` → jamais ; app déconnectée → envoyée) ; `presence_only_desktop_kind` (connexion `Cli` locale et téléphone →
    `scope_denied`, le téléphone sonne encore) ; `notify_hosts_filter` (`hosts = ["autre"]` → rien ; liste vide →
    envoyé).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 presence_ host_allowed notifications_column ntfy_server_field notify_presence notify_hosts` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « notifications : présence de l'app sur chaque lien, filtres par machine, Réglages ».

### Task 6 : retrait synchronisé, « Classer », « Plus tard », `AttentionSet` idempotent

**Files :** Create `crates/nyris-daemon/src/notify/attention.rs` ; Modify `crates/nyris-daemon/src/{notify/{mod.rs,
queue.rs,webpush.rs,ntfy.rs},activity_feed.rs}` (`list` remplit 1010–1011 ; filtres), la page Activité de l'app
(J10c, `crates/nyris-app/src/activity/…`, chemin à relire) ; Test : `#[cfg(test)]` de `attention.rs`, de la page
Activité, `tests/notify.rs`.

**Interfaces :**
- Consumes : `activity_events.{read_at, needs_human, snoozed_until, settled_at}` (J10c, `0016`) ; `ActivityMark` et le
  levé de `needs_human` (J10c T1) ; `AgentSeen` (J6c T1, « vu ») ; reçus `client_ops` (`device_id`, `op_id`, `result`,
  `created_at_ms`, purge 24 h ; aides de J11a2, nom à relire : `Db::client_op_get`, `Db::client_op_put` — absentes →
  écrites ici dans `db/link.rs` de J11a2) ; `Notifier` (T2), envois des tâches 3 et 4 ; `ActivityChanged` (J10c).
- Produces :
  - `attention.rs` :
    - `pub(crate) async fn set(state, conn, a: v1::AttentionSet) -> Result<(), v1::Error>` : `client_op_id` vide →
      `invalid_argument` ; reçu existant pour `(appareil ou 'local', op)` → même résultat, aucun effet ; cible
      `activity_event_id` inconnue → `invalid_argument` ; cible `terminal_id` → tous les événements ouverts
      (`settled_at` nul) du terminal, puis `AgentSeen { terminal_ids: [id] }` de J6c pour `read` ; `read` → comme
      `ActivityMark { MARK_READ }` ; `settle` → `settled_at = now` ; `snooze_until_ms` (dans le futur, 30 jours au plus,
      sinon `invalid_argument`) → `snoozed_until` ; `reopen` → les deux remis à 0 ; reçu écrit dans la même
      transaction ; `ActivityChanged` publié ;
    - `pub(crate) struct Snoozes` : une tâche qui se réveille à la prochaine échéance (jamais de scrutation fixe) ;
      à l'échéance d'un événement qui attend encore l'humain : `snoozed_until = 0`, `ActivityChanged`, une notification
      de rappel par `Notifier` (présence et filtres appliqués).
  - Retrait (`queue.rs`) : `Notifier::on_lifted(&self, event_ids: &[String])`, appelé quand un événement est lu
    (`ActivityMark`, `AttentionSet`), classé, reporté, ou quand J10c lève `needs_human`, et quand `AgentSeen` passe un
    terminal en « vu » : pour chaque appareil à qui l'événement a été montré (registre en mémoire : appareil →
    événement → groupe, `id` ntfy) : Android → `Item` de genre `Clear` (`tag` du groupe, même chiffrement, compteur
    neuf) ; iOS → `DELETE` du message ntfy (forme relue au Step 0) ; un échec est journalisé, jamais réessayé plus de 3
    fois.
  - `activity_feed::list` (J10c) : `snoozed_until` et `settled_at` remplis ; « a besoin de vous » exclut les événements
    classés et ceux reportés jusqu'à leur échéance.
  - App, page Activité : boutons de ligne « Classer », « Plus tard ▸ » (« Dans 1 h », « Ce soir », « Demain matin ») et
    « Rouvrir » sur une ligne classée ou reportée ; filtres « Classés » et « Reportés » (masqués par défaut) ; chaque
    geste envoie `AttentionSet` avec un `client_op_id` neuf (UUID v4) ; `pub(crate) fn snooze_until(choice: Snooze,
    now: jiff::Zoned) -> i64` (pur : 1 h ; « ce soir » = 18 h locales, ou demain 18 h passé 17 h ; « demain matin » =
    9 h le lendemain) ; libellés lus « Classer l'événement <titre> » ; tailles par `zoom::scaled`.
- [ ] **Step 0 :** relire dans la documentation publique de ntfy la façon de retirer un message publié (`DELETE` et son
  chemin) ; noter la forme exacte dans le rapport et dans l'en-tête de `ntfy.rs`.
- [ ] **Step 1 : tests rouges** :
  - `attention.rs` : `snooze_bounds` (passé, > 30 jours → `invalid_argument`) ; `client_op_replayed_same_receipt` (§9,
    si J11a2 ne l'a pas déjà posé : même `(appareil, op)` → reçu gardé rendu octet pour octet, aucune écriture ; reçu de
    plus de 24 h purgé, horloge simulée ; même `op` d'un autre appareil → indépendant).
  - page Activité : `activity_settle_snooze_buttons` (faux démon : « Classer » envoie `AttentionSet { settle }` avec
    un `client_op_id` non vide ; « Rouvrir » envoie `reopen`) ; `snooze_choices_local_time` (lundi 10 h → 11 h, 18 h,
    mardi 9 h ; lundi 17 h 30 → « ce soir » = mardi 18 h).
  - `tests/notify.rs` : `attention_set_idempotent` (§9 : `settle` avec l'op `x` deux fois → un seul `ActivityChanged`,
    même reçu ; op `y` après `reopen` → appliqué ; la ligne `client_ops` existe) ; `attention_terminal_target` (deux
    événements ouverts sur un terminal + un d'un autre → `read` par `terminal_id` lit les deux premiers, l'état de J6c
    du terminal passe « vu ») ; `settle_clears_remote_notification` (Android et iPhone notifiés ; `settle` depuis le
    bureau → configuration Android `type == "clear"` déchiffrée avec le bon `tag`, requête `DELETE` relevée pour
    l'iPhone) ; `seen_on_desktop_clears_phone` (`AgentSeen` du bureau → `clear`) ; `snooze_expiry_renotifies`
    (`snooze` de 2 s simulées → à l'échéance, `snoozed_until == 0` et un nouvel envoi) ;
    `activity_list_has_1010_1011`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 snooze_ attention_ client_op_replayed settle_clears seen_on_desktop activity_settle
  activity_list_has` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; les tests de J10c (`clear_ignores_needs_human`, `needs_human_lifted_on_resolve`) restent
  verts ; portes ; porte Windows.
- [ ] **Step 5 :** commit « attention : classer, reporter, retrait synchronisé sur les téléphones ».

### Task 7 : `SpeechTranscribe` et le point d'accroche `SpeechEngine`

**Files :** Create `crates/nyris-daemon/src/notify/speech.rs` ; Modify `crates/nyris-daemon/src/{notify/mod.rs,
server.rs}` (capacité `speech.host.v1` conditionnelle) ; Test : `#[cfg(test)]` de `speech.rs`, `tests/notify.rs`.

**Interfaces :**
- Consumes : règle `ControlHuman` (J11a2) ; état du démon ; `HelloAck.capabilities`.
- Produces :
  - `pub(crate) const SAMPLE_RATE: u32 = 16_000; pub(crate) const MAX_SECONDS: u32 = 60; pub(crate) const MAX_PCM_BYTES:
    usize = 1_920_000;` ;
  - `pub(crate) trait SpeechEngine: Send + Sync { fn name(&self) -> &str; fn transcribe(&self, pcm: &[i16], language:
    Option<&str>) -> Result<String, String>; }` ; champ de l'état `speech: Option<Arc<dyn SpeechEngine>>` (vide en J11 ;
    J14 l'inscrit) ;
  - `pub(crate) fn check_pcm(pcm: &[u8]) -> Result<Vec<i16>, v1::Error>` (pur : vide, longueur impaire ou >
    `MAX_PCM_BYTES` → `invalid_argument` ; petit-boutiste 16 bits) ;
  - bras 282 : sans moteur → `speech_unavailable` (« no speech engine on this host ») ; sinon `check_pcm`,
    `transcribe` en `spawn_blocking` sous un délai de 120 s ; erreur du moteur → `speech_unavailable` avec son message
    réduit ; rend `Transcript { text, language }` ; le PCM n'est jamais écrit sur disque ni journalisé ;
  - `server.rs` : `CAP_SPEECH_HOST` annoncée si et seulement si `State.speech` est posé (Ruling 3).
- [ ] **Step 1 : tests rouges** :
  - `speech.rs` : `speech_pcm_bounds` (3 octets, vide, 1 920 002 octets → `invalid_argument` ; 32 000 octets → 16 000
    échantillons) ; `speech_transcribe_via_engine` (§9, test conditionnel du §15 R18 : état de test avec un moteur
    factice qui rend le nombre d'échantillons → `dispatch` de `SpeechTranscribe` rend « 16000 » ; capacité
    `speech.host.v1` dans le `HelloAck` de cet état).
  - `tests/notify.rs` : `speech_unavailable_without_engine` (démon réel : `speech_unavailable` ; `HelloAck` sans
    `speech.host.v1`) ; `speech_scope_control_human` (téléphone `control` → servi jusqu'au moteur absent ; tunnel de
    genre `cli` → refusé par la règle `ControlHuman`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  speech_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « dictée : SpeechTranscribe par l'hôte, point d'accroche du moteur ».

### Task 8 : bout en bout, documentation, notices, `features.md` (seule)

**Files :** Create `crates/nyris-daemon/tests/notify_e2e.rs` ; Modify `docs/security-link.md` (J11a2 T8),
`THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test : `tests/notify_e2e.rs`, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède ; harnais d'appareils appairés de J11b ; faux `curl`.
- Produces : un scénario qui suit le « Livré » : démon réel, une connexion de bureau, un téléphone Android simulé (clé
  `p256`) et un iPhone simulé (ntfy), tous deux appairés en `control`.
- [ ] **Step 1 : test** `j11d_end_to_end` :
  - Android : `NotifyRegister { unifiedpush {} }` → clé VAPID ; `NotifyRegister { unifiedpush }` ; iPhone : `NotifyRegister {
    ntfy }` → sujet de 26 caractères ;
  - bureau présent → un agent finit → aucun appel du faux `curl` en 5 s ; bureau `away` → l'agent suivant finit → deux
    appels en ≤ 5 s : le corps Android se déchiffre (`type == "agent_done"`, compteur 1) ; la configuration iOS dit
    « Un agent a fini » sans nom de machine ; `NotifyResolve` du jeton de `Click` → le terminal de l'agent ;
  - le téléphone envoie `AttentionSet { settle }` deux fois avec le même op → un seul effet ; `clear` Android et
    `DELETE` ntfy relevés ;
  - révocation de l'iPhone pendant un regroupement → plus aucun appel vers son sujet ; `notify/<id>/*` absents ;
  - `SpeechTranscribe` → `speech_unavailable` ;
  - recherche du point complet, de `auth`, du sujet et du JWT dans l'argv et l'environnement relevés, `nyris.db` et le
    journal du démon → absents.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-fake-tracker` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon --test notify_e2e -- --test-threads=3` →
  PASS (sinon corriger la tâche en cause, pas le test).
- [ ] **Step 3 :** `docs/security-link.md` : section « Notifications » (ce que voit le distributeur UnifiedPush : un
  chiffré RFC 8291, sa taille, l'instant ; ce que voient ntfy et Apple : le texte générique et le lien opaque, ou le
  détail si l'appareil l'a choisi ; où vivent `auth`, le point, la clé VAPID ; révocation). `THIRD_PARTY_NOTICES.md` :
  section Orca (MIT, `aa011193`) : rapport de présence 30 s et péremption 90 s (`desktop-client-presence.ts`), présence
  inconnue sans effet (`desktop-away-state.ts`), retrait synchronisé (`mobile/src/notifications/dismissal/`).
  `docs/features.md` : lignes de la table plus haut, chacune avec son renvoi ; l. 338 et 339 relues : `[x]` si le seul
  manque écrit par J6c est la présence ou les filtres par machine.
- [ ] **Step 4 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p
  nyris-fake-tracker`, puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`,
  `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, porte Windows →
  verts.
- [ ] **Step 5 :** commit « J11d : bout en bout, sécurité des notifications, notices, features.md ».

**Vérification manuelle (propriétaire, non faite par les agents) :** sur le Mac, `NYRIS_HOME` de test, partage allumé
et un téléphone appairé (après J11k2 ou J11l) : quitter l'app de bureau, lancer un agent court → notification sur le
téléphone en quelques secondes ; sous iOS, le texte « Un agent a fini » sans nom de machine dans l'app ntfy ; marquer
lu sur le bureau → la notification Android disparaît ; `ps -ww -o args -p <pid de curl>` pendant un envoi ne montre ni
sujet ni point ; laisser le Mac 2 minutes sans toucher l'app ouverte → le téléphone sonne à la fin suivante.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Inscrire chaque `Link` d'hôte distant à `Presence::subscribe_link` (§15 R24) | J11e T2 |
| Origine d'un événement relayé par la fédération (`Item.origin_host`, filtre par machine) | J11h |
| Notifications des hôtes joints par rebond (WSL, SSH) : chaque démon notifie ses propres appareils | J11g, J11f (rien à faire tant que le téléphone n'est pas appairé à eux) |
| Lecture de `ActivityEvent` 1010–1011, glisser « Classer », « Plus tard », « Annuler » (`reopen`), file hors ligne des `AttentionSet` | J11k2 T6, T9 ; J11l T7, T10 |
| Récepteur UnifiedPush (clé `p256dh`/`auth` tirée par l'app, VAPID par `endpoint` vide), clés du clair (`host_id`, `counter`, `type`, `link`, `tag`, `activity_event_id`, `progress`), compteur rejeté, `clear`, Live Updates | J11k2 T10 ; J11m T11 |
| Assistant « S'abonner dans ntfy » (`ntfy_subscribe_link`), `NotifyResolve`, réglage « détail » avec l'avertissement | J11l T11 |
| Pastille de dictée « par l'ordinateur » visible si `speech.host.v1` | J11m T10, J11n T10 |
| Moteur de dictée inscrit dans `State.speech` | J14 |
| `p256` reste une dépendance de test ; tout code de production passe par `ring` | tous |

## Self-review

- **Couverture de la spec** : §5.16 Envoi → T2 ; Android RFC 8291 et clair → T3 ; iOS ntfy et texte générique → T4 ;
  Serveur → T1 (`ntfy_server`), T5 (rappel) ; Quoi, regroupement, plafonds, sourdine → T2 ; Présence → T5 ; Filtres
  par machine → T5 ; Retrait synchronisé → T6 ; Classer et reporter (1010–1011) → T1, T6 ; Révocation → T2 ; Live
  Updates (état dans le clair) → T3 ; §5.17 → T7 ; §15 R16 → T3 ; R17 → T1, T3 ; R18 → T7 ; R24 → T4 (`NotifyResolve`),
  T5 (chaque `Link`) ; R37 → T6 ; R5 (portées) → T1 ; §6 budget 5 s → T2 (`notify_within_5s`), T8. §9 :
  `webpush_rfc8291_vector` → T3 ; `ntfy_text_generic` → T4 ; `notify_unifiedpush_encrypted` → T3 ;
  `notify_presence_skips` → T5 ; `attention_set_idempotent`, `client_op_replayed_same_receipt` (renvoyé par J11a1 à
  J11a2, J11b ou J11d) → T6 ; `speech_transcribe_via_engine` → T7.
- **Types** : `NotifyRegister`, `NotifyRegistration`, `NotifySettingsSet`, `AttentionSet`, `NotifyTarget`,
  `Transcript` (T1) repris en T3 à T8 ; `Item`, `NotifyKind`, `Burst`, `Notifier` (T2) en T3 à T6 ; `Target::Secret`
  (T2) en T3, T4, T6 ; `LinkTokens` (T4) en T4 et T8 (iOS seulement) ; `Presence` (T5) en T2 et J11e ;
  `SpeechEngine` (T7) pour J14. Noms amont : voir la note ci-dessous.
- **Review Focus** : chaque ligne a son test dans la tâche qui la possède.
- **Proportion** : messages complets, signatures, valeurs, ordres de contrôle et assertions ; aucun corps de fonction.
- **Noms amont** : relus sur les plans du 2026-12-28 : J11a1 (`secrets::{SecretStore, SecretBytes, names::{HOST_SECRET,
  NOTIFY_VAPID, notify_auth, notify_endpoint}}`, `kdf::{derive, Label::NotifyTopic}`), J11b (`devices::revoke`,
  `RevokedBy`, accroche `// J11d : notifications`, `section_notifications` de `settings_window/devices.rs`, section vide
  `// J11d (notify.v1)` de `link.proto`), J11c (accroche `// J11d : secrets à migrer` de `rekey.rs`, ligne 696), J11e
  (`Presence::subscribe_link`, aligné), J11k2 (VAPID d'abord par `unifiedpush` à `endpoint` vide, lien
  `nyris://h/<host>/a/<activité>`, `progress`), J11l (`NtfyTarget.server`, `ntfy_topic`, `NotifyResolve`), J11m et J11n
  (`SpeechTranscribe { pcm, language }`, `speech_unavailable`). Le plan J11a2 n'était pas écrit : l'identité du lien sur
  `ConnHandle`, `link::scope::Rule`, les aides de `client_ops` et le harnais d'appareils appairés restent « à relire » au
  Step 0 de la tâche 1, corrigés dans ce plan avant tout code.
