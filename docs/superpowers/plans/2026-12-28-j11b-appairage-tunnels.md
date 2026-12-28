# J11b — Appairage, appareils, tunnels, gestes humains : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J11 compte seize plans, dans l'ordre **J11a1 → J11a2 → J11b → (J11c ∥ J11d) → J11k1 → (J11k2 ∥ J11l)
→ (J11e ∥ J11f) → (J11m ∥ J11n) → (J11g ∥ J11i) → (J11h ∥ J11j)** (spec §10). **J11b** (ce plan, 10 tâches) est le
troisième ; il **part de `main` après la fusion de J11a2**, seul, un agent lourd. Il sert la seconde moitié de la
capacité `link.v1` : contrat du bloc J11b, offres et canal `NKpsk0` côté hôte, confirmation par code à 6 chiffres et
enregistrement, appareils et révocation, gestes humains à distance (R2), registre des hôtes et `RemoteHostAdd`, tunnels
par le démon local (R1), CLI `pair`, `auth`, `--host`, `--pairing-code`, Réglages > Appareils.
Ensuite J11c (serveur, relais, chemins) et J11d (notifications) partent ensemble de J11b fusionné.

**Goal :** « Livré » de J11b : un téléphone (client de test de `nyris-link`) ou une autre machine s'appaire par QR,
lien ou code collé, **toujours** confirmé sur l'hôte par le même code à 6 chiffres sur les deux écrans ; un QR
photographié et utilisé deux fois annule l'appairage ; la liste des appareils montre nom, genre, portée, clé matérielle,
chemin et sessions, jamais une clé ; révoquer ferme sessions et tunnels de l'appareil en ≤ 1 s, et une révocation venue
d'un autre appareil s'annule sur l'hôte ; un geste humain venu du réseau n'est accordé qu'à un téléphone avec preuve
humaine sur les octets exacts de la requête ou à l'app d'un autre ordinateur par son tunnel, jamais à une CLI ni à un
pair (sortie 3) ; `nyris --host <machine> …` passe par un tunnel du démon local ; Réglages > Appareils dans l'app.

**Architecture :**
- **Protocole** : section `// J11b (link.v1)` de `proto/nyris/v1/link.proto` (créé par J11a1/J11a2) ; bras de
  `daemon.proto` ; `Hello.tunnel` (18) ; `AppCommand.show_devices` (30) dans `cli.proto`. Aucune capacité neuve
  (`link.v1`, `CAP_LINK`, est annoncée par J11a2).
- **`nyris-link`** : rien de neuf ; offres, code à 6 chiffres, noms, client d'appairage et de session, limites et
  magasin de secrets viennent de J11a1 ; seule `client::pair` apprend les codes de fermeture du canal (tâche 2).
- **Démon** : `crates/nyris-daemon/src/link/` gagne `offers.rs`, `pairing.rs`, `devices.rs`, `human.rs`,
  `machine.rs`, `outbound.rs`, `hosts.rs`, `tunnel.rs`, `delegation.rs` ; `db/hosts.rs` (lignes `remote_hosts`) ;
  `link/scope.rs` (règles des requêtes neuves), `link/listen.rs` (chemin `/v1/pair/<offer_id>`), `server.rs`
  (`handshake` : `Hello.tunnel` ; bras ; `mutates()` ; `forwards()`).
- **Runtime** : `crates/nyris-runtime/src/qr.rs` (matrice du QR, demi-blocs) ; `client.rs` : `Connection::over`,
  `connect_host`, méthodes du bloc.
- **CLI** : `crates/nyris-cli/src/{pair.rs,auth.rs,host_opt.rs}` ; `main.rs` (options globales), `output.rs`
  (`human_required` → 3).
- **App** : `crates/nyris-app/src/settings_window/devices.rs` (Réglages > Appareils),
  `crates/nyris-app/src/pair_dialog.rs`
  (QR, confirmation, « Ajouter une machine… »), entrée de rail « Appareils », commandes de palette, notification
  « Nouvel appareil appairé », exécuteur d'`AppCommand.show_devices`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6, protox 0.10, rusqlite 0.44, gpui `=0.3.0`, gpui-kit `1.0.0`.
Posés par J11a1 : `snow` (≥ 0.9.5), `tokio-tungstenite`, `ring` 0.17.14, `hkdf` 0.13.0, `keyring-core` (J10e). **Crate neuf de ce
plan : `qrcode`** (« MIT OR Apache-2.0 », spec §3), sans la feature `image` (matrice seule) — version et licence
vérifiées par la tâche 2 qui l'ajoute (`cargo tree -p nyris-runtime -e normal --prefix none --format '{p} {l}'`) ; refus
si la licence n'est pas MIT, Apache-2.0, BSD ou ISC. `base64` 0.22.1 (déjà au lock, déjà dépendance de l'app) pour le
base64url de l'offre. Aucun autre crate.

**Spec :** `docs/superpowers/specs/2026-12-28-j11-relay-distant-mobile-design.md`. Sections utilisées : §2 objectif 2 ;
§3 (numéros, sortie de la CLI, interface) ; §5.1 ; §5.2 (aucun secret hors du magasin) ; §5.3 (clés d'appareil, noms,
machine) ; §5.5 gardes 2 et 5 ; §5.7 lignes « Échecs d'appairage », « Sessions », « Défis humains » ; §5.8 ; §5.9 ;
§5.10 (règles des requêtes de J11b, parité J8) ; §5.11 ; §5.12 ; §5.29 lignes `pair`, `auth`, options globales ; §5.30
(`devices`, `remote_hosts`) ; §5.31 ligne J11b et codes ; §5.32 ; §5.33 « Dialogue d'appairage » ; §6 révocation,
débit par tunnel ; §7 ; §8 ; §9 (tests nommés ci-dessous) ; §10 J11b ; §11 ; **§15 R1, R2, R5, R12, R32, R35, R38**
(normatifs). Plans amont : `2026-12-28-j11a1-coeur-lien.md`, `2026-12-28-j11a2-lien-demon.md`,
`2026-12-24-j8a-socle-cli.md` (`consent`, `output`, `effective_kind`, `identify`, `ConnHandle.peer`, `AppRelay`,
`describe`), `2026-12-24-j8c-skills-rail.md` (`RailItem`), `2026-12-24-j6c-attention.md` (`notify.rs`).

**Noms amont.** Les noms de J11a1 sont ceux de son plan (`2026-12-28-j11a1-coeur-lien.md`, table « Ce que les plans
suivants consomment »). J11a2 est écrit en même temps que ce plan : ses symboles suivis de « (J11a2 Tn, à relire) »
portent le nom de la spec ; **la tâche 1, Step 0, relit les plans fusionnés et le code de `main`, et corrige ce plan
(noms seulement, jamais une règle) avant tout code.**

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone en lecture
(`…/scratchpad/refs/orca`) : `src/shared/remote-runtime/pairing/device-key-proof.ts` (forme `<domaine>\0<usage>\0
<empreinte>` reprise pour la preuve `register`), `src/shared/remote-runtime/pairing/mobile-device-label.ts` (nettoyage
des noms), `src/shared/remote-runtime/pairing/pairing-offer-creator-capability.ts` (« paired clients cannot create
pairings »), `src/cli/specs/{pair,auth}.ts` (verbes). Chaque fichier qui reprend une forme le dit en tête ; notices en
tâche 10.

**Écarts du plan avec la spec :**
1. Ruling: **un tunnel qui ne s'ouvre pas répond, à la place du `HelloAck`, une `Response { id: 0, error }` (codes
   `host_unknown`, `host_offline`, `host_version`, `tunnel_refused`, `tunnel_depth`, `scope_denied`) puis ferme ;
   `connect_host` la rend en `ClientError::Daemon`** — pourquoi : R1 ne prévoit que le `HelloAck` ou le `HelloRejected`
   de l'hôte, `RejectReason` n'a pas ces codes, et le §10 ne donne à J11b aucun numéro dans `HelloRejected` — coût si
   faux : aucun, seul un client de J11b envoie `Hello.tunnel`.
2. Ruling: **`Delegation` (message de J11a2) gagne `uint32 depth` au premier numéro libre de ce message, relevé en
   tâche 1 ; `LinkInfo.tunnel_depth` de l'hôte vaut `depth`** — pourquoi : l'hôte final doit savoir qu'un intermédiaire
   existe pour refuser un second rebond (§5.12) ; seul le démon qui relaie le sait — coût si faux : si J11a2 a déjà le
   champ, la tâche 1 le reprend.
3. Ruling: **`DeviceAction { revoke }` qui vise l'appareil appelant est `Control` (tout genre, sans preuve)** —
   pourquoi : se couper soi-même est sûr ; `nyris auth logout` en a besoin (le démon local se révoque sur l'hôte) —
   coût si faux : un agent d'une machine peut couper cette machine de l'hôte ; l'hôte l'annule localement (§5.9).
4. Ruling: **une offre vit avec la connexion qui l'a créée : connexion fermée → offre annulée** — pourquoi : Ctrl-C de
   `nyris pair` ou la fermeture de l'app tuent l'offre même sans `PairOfferCancel` (§5.8 « l'offre meurt avec … ») —
   coût si faux : aucun.
5. Ruling: **le canal d'appairage refuse avant Noise par un code de fermeture WebSocket : 4410 (offre inconnue,
   expirée ou consommée → `pairing_expired`), 4403 (brûlée pour cette source → `pairing_burned`), 4429 (suspendue →
   `pairing_suspended`)** — pourquoi : avant la poignée de main rien ne s'authentifie ; un code de fermeture ne dit rien
   de plus qu'un refus et donne un message juste à l'appareil — coût si faux : un message moins précis.
6. Ruling: **`RemoteHostAdd` répond à la fin de l'appairage (≤ 2 min 15 s) ; le code à 6 chiffres arrive avant, par
   `RemoteHostsChanged { pairing }` envoyé à la seule connexion qui a demandé** — pourquoi : le code doit s'afficher
   avant « Accepter » sur l'hôte, et `RemoteHostAdd` n'est pas une opération longue du §5.31 — coût si faux : un délai
   de requête plus long que les autres (la CLI l'attend sans `within`).
7. Ruling: **`remote_hosts` gagne `os TEXT` par `ensure_j11_columns()` (§15 R26), écrit dans la table du §5.30 par la
   tâche 6** — pourquoi : l'OS de l'hôte se montre (§5.28 « nom et OS ») et `PairResult` le donne — coût si faux : nul.
8. Ruling: **décision locale d'un geste humain : `Desktop` effectif (J8a), ou `Cli` dont le verdict
   `caller_human_possible` (J8a T4) est vrai ; sinon `human_required`** — pourquoi : §5.29 « `pair`, `pair revoke` …
   exigent qu'un humain réponde (test de J8), sinon 3 » ; le démon ne doit pas croire la CLI sur parole — coût si faux :
   un humain dans un terminal non fiable de J8a passe par l'app.

9. Ruling: **quand une machine s'appaire (`RemoteHostAdd`), son démon envoie l'accord de l'appareil
   (`PairDeviceConfirm { accepted: true }`, message de J11a1) dès qu'il a publié le code à la connexion qui a demandé ;
   la fermeture de cette connexion avant la fin envoie le refus** — pourquoi : l'humain compare le code sur l'hôte, qui
   seul accepte (§5.8) ; il n'existe pas de requête de J11b pour un second accord côté machine — coût si faux :
   l'utilisateur qui voit un code différent arrête la commande (Ctrl-C) au lieu de répondre « non ».

## Numéros (table fixe du §10 de la spec, recopiée)

| Ressource | J11a2 | **J11b** | J11c | J11d | J11e | Réserve |
|---|---|---|---|---|---|---|
| `Request` | 260–262, 319 (champ) | **263–272 (269 non utilisé)** | 273–275 | 276–282, 312 | 283–289 | 313–318 |
| `Response` | 130–131 | **132–136 (135 non utilisé)** | 137 | 138–139, 149 | 140–141 | 150–154 |
| `Event` | 45 | **46–47** | — | — | 48–50 | 52–54 |
| `AppCommand` | — | **30** | — | — | 31–32 | 33–34 |
| Champs partagés | `Hello.delegation` 17, `HelloAck.link` 18, `Device` 17–26, `Status` 22–23, `Error` 16–17, `TerminalInfo.opened_by` 40, `ClientKind.PEER` 14, `RejectReason` 14–16, `TerminalAttach.observer` 15 | **`Hello.tunnel` 18** | — | activité de J10 1010–1011 | `TerminalInfo.pilot` 38, `Checkout` 23–24 | voir §3 |
| Migration | `0016_link_hosts.sql` (tout J11) | — | — | — | — | — |
| Capacité | `link.v1` | **`link.v1`** | `link.relay.v1` | `notify.v1` | `hosts.v1` | — |

**Requêtes, réponses, événements de J11b :** `Request` 263 `pair_offer_create`, 264 `pair_offer_cancel`, 265
`pair_decision`, 266 `device_list`, 267 `device_action` (`rename`, `revoke`, `unrevoke`), 268 `human_challenge`, 269
réservé à J11b et non utilisé (§15 R1 : le tunnel s'ouvre par `Hello.tunnel`), 270 `remote_host_list`, 271
`remote_host_add`, 272 `remote_host_update` ; `Response` 132 `pair_offer`, 133 `devices`, 134 `challenge`, 135 réservé
non utilisé, 136 `remote_hosts` ; `Event` 46 `pair_pending`, 47 `remote_hosts_changed` ; `AppCommand` 30
`show_devices` ; `Hello.tunnel` 18 (`TunnelRequest`).

**Règles de la table** (spec §10) : un plan qui manque de place prend dans la réserve par un amendement écrit dans ce
tableau, dans son propre plan **et** dans la spec, avant tout code ; il ne déborde jamais sur le bloc d'un autre ; si un
numéro a été pris par un plan amont à sa fusion, la tâche 1 renumérote et met à jour les tables avant tout le reste.
Les messages neufs de `link.proto` ont leurs propres champs (1…), dans la section `// J11b (link.v1)`.

**Codes d'erreur de ce plan** (§5.31) : `pairing_expired`, `pairing_used`, `pairing_refused`, `pairing_burned`,
`pairing_contested`, `pairing_kind_mismatch`, `pairing_suspended`, `device_unknown`, `device_revoked`, `scope_denied`,
`local_only`, `human_required`, `human_proof_invalid`, `challenge_expired`, `rate_limited`, `tunnel_refused`,
`tunnel_depth`, `host_unknown`, `host_offline`, `relay_unreachable` (offre `--relay` avant J11c) ; réutilisés :
`confirmation_required` (J8), `selector_ambiguous` (J8a).

## Lignes de `docs/features.md` (numéros de `main`)

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 447 `orca pair …` | T2, T3, T4, T8 (`pair`, `devices`, `revoke`, `unrevoke`, `rename`, `log`) | T10 `[x]` |
| 448 `orca auth …` `[cloud]` | T6, T8 (`login`, `logout`, `status`, sans compte) | T10 `[x]` « remplacé : appairage d'une machine sans compte » |
| 495 options globales | T8 (`--environment`, `--pairing-code`) ; `--json`, sélecteurs : J8a | T10 `[x]` si J8a a coché sa part, sinon `[~]` « `--environment`, `--pairing-code` : J11b » |
| 579 WSL d'un autre ordinateur | T7 (rebond) ; WSL : J11g | aucune (J11g la coche) |
| 585 serveurs distants : code, liste, état, mise à jour | T6, T8, T9 ; mise à jour d'un démon géré → J11f | T10 `[~]` « mise à jour : J11f » |
| 586 « Partager cette machine » | T9 (avec l'écoute de J11a2) ; appareils révocables T4 | T10 `[x]` |
| 607 `[cloud]` relais géré, approbation | T3, T5 (approbation depuis un appareil) ; relais → J11c | T10 `[~]` « approbation sans compte (J11b) ; relais : J11c » |
| 621 appairage LAN, Tailscale, direct | T2, T3, T9 ; écrans du téléphone → J11k2, J11l | T10 `[~]` « hôte, CLI et cœur (J11b) ; caméra et lien : J11k2, J11l » |
| 625 serveur WebSocket, jetons, révocation | J11a2 (lien), T4 | T10 `[x]` |
| 683 approuver un appareil depuis le téléphone `[cloud]` | T5 | T10 `[~]` « preuve humaine côté démon ; écran : J11k2, J11l » |
| 697 `[cloud]` services privés d'Orca | T3, T6 (appairage sans compte) | T10 `[~]` « remplacé par l'appairage sans compte ; artefacts et connecteurs : J13, J14 » |
| J4, destination « Mobile » du rail | T9 (entrée « Appareils ») | T10 (renvoi écrit à la ligne du rail de J4) |

## Fusion des fichiers partagés

J11b tourne seul (aucun plan parallèle). Il touche des fichiers que J11c et J11d se partageront ensuite ; il y laisse
des points d'accroche nommés pour que leurs deux fusions ne se disputent pas les mêmes lignes :
- `link/devices.rs::revoke` : la suite des effets est une liste ordonnée d'appels, avec deux lignes vides commentées
  `// J11c : route du relais` et `// J11d : notifications` ;
- `link/pairing.rs::register` : même forme, `// J11c : route du relais de l'appareil` ;
- `settings_window/devices.rs` : sections `Partage`, `Appareils`, `Journal` et deux sections vides `Relais` (J11c) et
  `Notifications` (J11d), chacune une fonction `fn section_<nom>(…) -> impl IntoElement`.
- `proto/nyris/v1/link.proto` : sections `// J11c (link.relay.v1)` et `// J11d (notify.v1)` laissées vides à la fin.

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10**, un seul agent lourd.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{link.proto,daemon.proto,cli.proto}`, `nyris-protocol/src/lib.rs`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{server.rs,link/scope.rs}` |
| 2 | démon | 2–7 | `nyris-link/src/client.rs`, `nyris-runtime/src/{qr.rs,client.rs,lib.rs}`, `nyris-daemon/src/{link/*,db/hosts.rs,db.rs,server.rs,main.rs}`, `nyris-daemon/tests/{pairing.rs,tunnels.rs}`, `Cargo.toml` |
| 3 | CLI | 8 | `nyris-cli/src/{main.rs,pair.rs,auth.rs,host_opt.rs,output.rs}`, `nyris-cli/tests/{pair.rs,host.rs}` |
| 4 | app | 9 | `nyris-app/src/{settings_window/{mod.rs,devices.rs},pair_dialog.rs,rail.rs,commands.rs,notify.rs,app_command.rs,main.rs}` |
| 5 | seule | 10 | corrections, `docs/security-link.md`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`, `nyris-daemon/tests/link_e2e.rs` |

- La tâche 9 (app) ne lit que le contrat de la tâche 1 et le faux démon de `test_support.rs` : si un second agent est
  libre et que la machine le permet (au plus deux agents lourds), elle peut partir après la tâche 4, dans son worktree.
- Les tests du démon lancent deux démons réels (« hôte » B, « portable » A) sur la boucle locale avec `HOME`,
  `NYRIS_HOME` et `NYRIS_SECRET_STORE=file` temporaires, et un téléphone de test (harnais `tests/common/link.rs` de la
  tâche 2 : `client::{pair, open_session}` de J11a1 avec deux `MachineKey`, clé de lien et clé humaine).

**Fichiers que J11b crée :**
`crates/nyris-daemon/src/link/{offers.rs,pairing.rs,devices.rs,human.rs,machine.rs,outbound.rs,hosts.rs,tunnel.rs,
delegation.rs}`, `crates/nyris-daemon/src/db/hosts.rs`, `crates/nyris-daemon/tests/{pairing.rs,tunnels.rs,
common/link.rs}` ; `crates/nyris-runtime/src/qr.rs` ; `crates/nyris-cli/src/{pair.rs,auth.rs,host_opt.rs}`,
`crates/nyris-cli/tests/{pair.rs,host.rs}` ; `crates/nyris-app/src/{settings_window/devices.rs,pair_dialog.rs}`. Modifie (sans le créer) `crates/nyris-daemon/tests/link_e2e.rs`,
posé par J11a2.

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J11b.

**Appairage**
- « Ruling: **une offre ne se crée que sur l'hôte, par un humain (l'app locale, ou `nyris pair` quand le test de J8 dit
  qu'un humain répond ; sinon sortie 3)** ».
- « **Durée** : 5 minutes à l'horloge du démon ; le `psk` ne vit qu'en mémoire ; l'offre meurt avec le démon, Ctrl-C de
  `nyris pair` ou la fermeture du dialogue. »
- « `Noise_NKpsk0_25519_ChaChaPoly_SHA256` sur `/v1/pair/<offer_id>` ; un `psk` faux échoue au premier message et compte
  un échec pour la source. Puis `PairRequest { kind, name, public_key, human_key?, key_hw, proof }`, `proof` = signature
  de `nyris-device-proof/v1\0register\0<empreinte>` par la clé de lien (et par la clé humaine pour `human_key`). » ;
  R38 : « `PairRequest.proof` (clé de lien) et `PairRequest.human_proof` (clé humaine) ».
- « Ruling: **l'offre est consommée à la première poignée de main valide ; une seconde poignée de main valide la brûle et
  refuse les deux (`pairing_contested`, « Deux appareils ont utilisé ce code : appairage annulé »)** ».
- « Ruling: **l'appairage n'aboutit qu'après « Accepter » sur l'hôte (dialogue de l'app, ou invite de `nyris pair`) ou
  sur un appareil appairé de genre humain avec preuve humaine ; les deux écrans montrent le même code à 6 chiffres tiré
  de l'empreinte (HKDF, `nyris-pair-sas/v1`) ; refus ou 2 minutes sans réponse → `pairing_refused`** ».
- « **Genres d'offre** : une offre « téléphone » refuse un ordinateur et inversement (`pairing_kind_mismatch`). »
- Limites (§5.7) : « 5 échecs d'une même source sur une offre vivante la brûlent **pour cette source** ; suspension de
  tout appairage 1 h (alerte) après 20 échecs par heure venus d'au moins 3 sources » ; « Sessions : 8 par appareil, 64
  distantes en tout » et R1 « la limite de sessions vaut 64 pour un appareil `machine` (8 pour un téléphone) » ;
  « Défis humains : 10 par minute et par appareil ».
- « **Noms d'appareil** nettoyés (règle d'Orca `mobile-device-label.ts`) : caractères de contrôle, de format, bidi et
  séparateurs retirés, espaces réduits, 64 caractères au plus, « Appareil » si vide. »

**Appareils**
- « **Révoquer** … : `revoked_at_ms` et `revoked_by` posés, sessions et tunnels de l'appareil fermés en ≤ 1 s, défis
  annulés, sa route retirée du relais (une route par appareil, §5.13), notifications arrêtées et effacées (§5.16). Une
  ligne révoquée reste (pierre tombale) ; un appareil révoqué qui revient reçoit `device_revoked`. »
- « Ruling: **une révocation venue d'un autre appareil est immédiate mais l'hôte peut la lever localement par un humain
  (« Annuler la révocation ») ; une révocation faite sur l'hôte ne s'annule pas** » ; « **Portée figée** : la portée ne
  change que par réappairage. » ; « **Expiration** : un appareil sans connexion depuis 180 jours est révoqué (vérifié au
  démarrage puis chaque jour). »
- « **Liste** … : nom, genre, portée, clé matérielle et mode de vérification déclarés, chemin du dernier lien, dernière
  connexion, sessions ouvertes, notifications ; jamais de clé ni de secret. »

**Gestes humains** (§5.11, §15 R2)
- « Ruling: **sur un lien ou un tunnel, un geste humain n'est accordé qu'à un genre humain : `mobile` avec une preuve
  humaine fraîche ; `desktop` quand le tunnel vient de l'exécutable de l'app (§5.12). Jamais à `cli` ni à `peer` : sortie
  3, `human_required`, « Confirmez dans l'app ou sur le téléphone » ; `--yes` et `--approve` n'y changent rien** ».
- R2 : « `HumanProof { bytes challenge = 1; bytes signature = 2; bytes method = 3; }` ; une requête prouvée laisse
  `Request.method` vide et met dans `human_proof.method` l'encodage d'un `Request` qui n'a que son `oneof` (ni `id`, ni
  `human_proof`) ; le démon hache `method`, vérifie la preuve, puis décode `method` ; `HumanChallenge { bytes method }`
  porte les mêmes octets. Message signé : `"nyris-device-proof/v1" 0x00 "human" 0x00 host_id(UTF-8) 0x00
  device_id(UTF-8) 0x00 challenge(32 octets bruts) sha256(method)(32 octets bruts)` ».
- « défi de 32 octets (usage unique, 60 s, lié à l'appareil et à la session) ».

**Tunnels** (§5.12, §15 R1, R35)
- R1 : « le tunnel s'ouvre à la place d'une session locale : le client envoie `Hello { local_token, client_kind, tunnel
  = TunnelRequest { host_id, client_version, capabilities } }` (`Hello.tunnel`, 18) ; le démon local ne lance ni
  `serve()` ni `push_pty_host_state` pour cette connexion ; il ouvre une session de lien neuve vers l'hôte, y fait
  Noise, `DeviceProof` … et `Hello.delegation`, puis renvoie au client, comme sa propre réponse, le `HelloAck` de l'hôte
  (avec `link`) ou son `HelloRejected` ; ensuite il ne fait que recopier des octets. Une session de lien par tunnel,
  jamais de multiplexage ». « `nyris_runtime::client::Connection::over(stream, ack: v1::HelloAck)` construit la
  connexion sur ce flux. »
- « Ruling: **un tunnel ne porte le genre `desktop` que si le processus pair du socket local est l'exécutable de l'app
  … ; sinon `cli`** » ; R35 : « le genre `desktop` réutilise `effective_kind` et `identify` de J8a
  (`ConnHandle.peer`), rien n'est réécrit ».
- « le démon distant prend la plus petite des portées et vérifie lui-même les preuves humaines. La clé humaine déléguée
  vaut la clé de machine de l'intermédiaire » ; « Ruling: **sur un lien, `HostTunnelOpen` (rebond …) n'est servi qu'aux
  genres `mobile` et `desktop`, et jamais au-delà d'un intermédiaire (`tunnel_depth`)** ».
- « **Fermeture** : révoquer un appareil ferme ses tunnels ; un tunnel fermé ne ferme pas les autres. »

**Protocole**
- Numéros : la table ci-dessus. Règles de portée de R5 (lignes de J11b) posées dans `link/scope.rs` par la tâche 1.
- « Écritures par la `WriteGate` de J3 (`mutates()` : toute requête qui écrit en base). »
- Sortie de la CLI : « règles de J8 (objets nus, codes 0, 1, 2, 3, 124) ; tout geste humain demandé par une CLI
  distante sort avec 3. » ; sans `link.v1`, « la CLI refuse avec la phrase de J8a (« Ce démon ne gère pas <capacité> :
  mettez-le à jour ») ».

**Sécurité**
- « un secret (clé privée, secret d'hôte, secret d'admission du relais, `psk` d'offre) dans SQLite, le dépôt, un
  journal, un argument de processus ou une variable d'environnement » est un anti-objectif : le `psk` et les défis
  vivent en mémoire ; la clé de machine `link/machine-key` passe par le magasin `nyris_link::secrets` (trousseau du
  système, repli fichier dit, J11a1 T6) ; l'URL d'une offre n'entre dans aucun journal du démon. « les identifiants
  d'appareil et de route sont tronqués à 8 caractères dans les journaux. »
- « une cryptographie écrite à la main » est un anti-objectif : Noise par `snow`, signatures par `ring`, HKDF par `hkdf`
  (J11a1).

**Interface**
- Direction « Atelier » : graphite `#0e0f11`, barre de gauche `#121316`, **un seul accent ambre `#e0a458`**, réservé au
  focus, au non-lu, à un setup en cours et à la ligne de dépôt ; « Rien d'autre n'est ambre : ni le QR, ni une machine
  connectée, ni le relais. » ; textes en français ; **toute taille fixe passe par `nyris_ui::zoom::scaled`** ; lignes de
  28 px dans les listes de Réglages.
- « **Dialogue d'appairage** : QR noir sur fond clair dans les deux thèmes (lecture des caméras), 192 px
  (`zoom::scaled(192., cx)`), code à 6 chiffres en chasse fixe groupé 3 + 3, nom et OS de l'appareil, portée en mot. »
- « Ruling: **aucun raccourci global par défaut** » ; « Entrée pour « Accepter », Échap pour « Refuser » dans le dialogue
  d'appairage (le refus ne demande jamais de confirmation). »

**Machine et tests** (portes de J9a)
- Au plus deux agents lourds ; avant toute construction lourde, `uptime` (charge > nombre de cœurs → attendre).
- Portes de chaque tâche, une fois au vert : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` ;
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p <crates> -- --test-threads=3 <filtres>` ;
  `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` ; `cargo fmt --all --check`.
- **Porte Windows** (toute tâche qui touche le démon) : faux compilateur C et clippy de `nyris-daemon` pour
  `x86_64-pc-windows-msvc`, forme exacte de J9a ; cible absente → noté au rapport.
- Aucun implémenteur ne lance `nyris-app` ni `Nyris.app` ; aucun processus laissé derrière soi ; attente d'un état réel
  avec échéance (`test_support::until`), jamais de `sleep` fixe ; horloge simulée (`tokio::time::pause`) pour 5 min,
  2 min, 60 s, 180 jours.
- Aucun code GPL lu ; Orca (MIT) seulement dans son clone ; **aucune commande réseau** hors de la boucle locale ; jamais
  `~/.ssh` ni le vrai trousseau (`NYRIS_SECRET_STORE=file`).

## Review Focus

1. **Un QR photographié** : l'attaquant consomme l'offre le premier → l'hôte voit deux poignées de main valides,
   l'offre brûle, les deux reçoivent `pairing_contested` ; aucun appareil n'existe sans « Accepter ». → tâche 2
   (`offer_contested`), tâche 3 (`no_device_without_accept`).
2. **Force brute d'un `psk` ou d'`offer_id`** : chaque échec compte à sa source ; 5 échecs brûlent l'offre pour cette
   source seulement, un autre appareil s'appaire encore ; 20 échecs depuis deux sources ne suspendent rien, depuis
   trois → `pairing_suspended`. → tâche 2 (`offer_burned_per_source_only`, `suspension_needs_three_sources`).
3. **Une preuve humaine détournée** : défi demandé pour ouvrir un terminal, signé, puis renvoyé avec les octets d'un
   lancement en accès complet → `human_proof_invalid` **avant** tout décodage ; défi rejoué, expiré, d'une autre session
   ou signé par la clé de lien → refusé. → tâche 5 (`human_bytes_mismatch_refused_before_decode`,
   `human_challenge_reused_refused`, `human_proof_by_link_key_refused`, `challenge_bound_to_session`).
4. **Un agent du portable qui se fait passer pour l'app** : `Hello { client_kind: DESKTOP, tunnel }` depuis un
   processus qui n'est pas `nyris-app` → genre `cli` sur l'hôte, l'accès complet sort avec 3 ; un second rebond →
   `tunnel_depth`. → tâche 7 (`tunnel_desktop_kind_by_peer_pid`, `bounce_depth_one`).
5. **Un voleur qui a le téléphone et sa biométrie** révoque tous les autres appareils → l'hôte annule localement ; une
   révocation faite sur l'hôte ne s'annule pas ; un appareil révoqué perd sessions et tunnels en ≤ 1 s et reçoit
   `device_revoked` en revenant. → tâche 4 (`revoke_undo`, `link_revoke_closes`).
6. **Un tunnel qui fuit des événements locaux** : un événement publié sur le démon local pendant qu'un tunnel est ouvert
   n'apparaît jamais dans le tuyau ; le jeton local ne part jamais vers l'hôte. → tâche 7 (`tunnel_passthrough`).

---

### Task 1 : contrat du bloc J11b, règles de portée, client (seule)

**Files :** Modify `proto/nyris/v1/{link.proto,daemon.proto,cli.proto}`, `crates/nyris-protocol/src/lib.rs` (tests),
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,link/scope.rs}` ; Test : `#[cfg(test)]` de
`nyris-protocol/src/lib.rs`, `client.rs`, `server.rs`, `link/scope.rs`.

**Interfaces :**
- Consumes : `link.proto` et ses sections `// J11a1`, `// J11a2 (link.v1)` (J11a1 T1 ; J11a2 T1, à relire) ; messages
  `PairOfferPayload`, `PairRequest`, `PairResult`, `LinkRoute`, `LinkScope`, `PairKind`, `KeyHw` (J11a1 T1) ;
  `Device` 17–26, `LinkInfo`, `Delegation`, `HumanProof`, `LinkChanged` (J11a2 T1, à relire) ; `CAP_LINK` ; `rule(&Method)
  -> Rule` et `Rule::{Read, Control, ControlHuman, HumanGesture, LocalOnly}` (J11a2 T4, à relire) ; `ClientCaps`,
  `forwards`, `mutates`, `dispatch` ; `require` du client (J5a).
- Produces :
  - `link.proto`, section `// J11b (link.v1)` (en tête : « J11b : appairage, appareils, gestes humains, registre des
    hôtes, tunnels ») :
    - `PairOfferCreate { PairKind kind = 1; LinkScope scope = 2; repeated string addresses = 3; bool relay = 4; }`
      (`addresses` vides → adresses liées de J11a2) ; `PairOffer { string offer_id = 1; string url = 2; int64
      expires_at_ms = 3; PairKind kind = 4; LinkScope scope = 5; repeated LinkRoute routes = 6; string host_name = 7;
      }` (`offer_id` : 32 hex) ; `PairOfferCancel { string offer_id = 1; }` (réponse `Empty`) ;
    - `PairNotice { string pending_id = 1; string offer_id = 2; string sas = 3; string name = 4; PairKind kind = 5;
      LinkScope scope = 6; KeyHw key_hw = 7; string os = 8; string source = 9; int64 expires_at_ms = 10; string state
      = 11; }` (`state` : `waiting`, `accepted`, `refused`, `contested`, `expired` ; `source` : `tailscale`, `lan`,
      `direct`, `relay`) ; `PairDecision { string pending_id = 1; bool accept = 2; }` (réponse `Empty`) ;
    - `DeviceList { bool include_revoked = 1; }` ; `Devices { repeated Device devices = 1; }` ; `DeviceAction { string
      device_id = 1; oneof action { string rename = 2; bool revoke = 3; bool unrevoke = 4; } }` (réponse `Empty`) ;
    - `HumanChallenge { bytes method = 1; }` (R2) ; `Challenge { bytes challenge = 1; string summary = 2; int64
      expires_at_ms = 3; }` ;
    - `RemoteHost { string host_id = 1; string name = 2; string nickname = 3; string kind = 4; repeated LinkRoute
      routes = 5; string device_id = 6; string accent = 7; bool reconnect_on_launch = 8; string state = 9; string os =
      10; int64 last_connected_at_ms = 11; string last_path = 12; string last_error = 13; bytes snapshot = 14; int64
      snapshot_at_ms = 15; bool app_control = 16; LinkScope scope = 17; }` (`state` : `pairing`, `connected`,
      `connecting`, `offline`, `too_old`, `revoked` ; champs 30 et plus laissés à J11c) ; `RemoteHostList { bool
      with_snapshot = 1; }` ; `RemoteHosts { repeated RemoteHost hosts = 1; }` ;
    - `RemoteHostAdd { string code = 1; string name = 2; }` (`code` : `nyris://pair?c=…` ou la seule valeur de `c`,
      R32 ; `name` : nom montré à l'hôte, défaut `LinkSettings.machine_name`) ;
    - `RemoteHostUpdate { string host_id = 1; oneof change { string nickname = 2; string accent = 3; RouteList routes = 4;
      bool reconnect_on_launch = 5; bytes snapshot = 6; Forget forget = 7; } }` ; `RouteList { repeated LinkRoute
      routes = 1; }` ; `Forget { bool revoke_remote = 1; }` (réponse `RemoteHosts`) ;
    - `RemoteHostsChanged { repeated string host_ids = 1; RemotePairing pairing = 2; }` ; `RemotePairing { uint64
      request_id = 1; string sas = 2; string host_name = 3; string os = 4; LinkScope scope = 5; }` ;
    - `TunnelRequest { string host_id = 1; string client_version = 2; repeated string capabilities = 3; }` ;
    - `Delegation` (J11a2) gagne `uint32 depth = <premier libre>` (Écart 2) ;
    - sections vides `// J11c (link.relay.v1)` et `// J11d (notify.v1)` en fin de fichier.
  - `daemon.proto` : `Hello { … TunnelRequest tunnel = 18; }` ; `Request` 263–268, 270–272 aux noms de la table, et le
    commentaire `// 269 : réservé à J11b, non utilisé (§15 R1)` ; `Response` 132–134, 136, commentaire pour 135 ;
    `Event` 46 `PairNotice pair_pending`, 47 `RemoteHostsChanged remote_hosts_changed`.
  - `cli.proto` : `ShowDevices show_devices = 30;` d'`AppCommand.kind` sous `// J11b` ; `ShowDevices { string device_id
    = 1; }` (vide = la page).
  - `link/scope.rs` : bras exhaustifs (R5) : `pair_offer_create`, `pair_offer_cancel`, `remote_host_add` →
    `LocalOnly` ; `pair_decision` → `HumanGesture` ; `device_action` : `revoke` d'un autre appareil → `HumanGesture`,
    `revoke` de l'appareil appelant → `Control` (Écart 3), `unrevoke` → `LocalOnly`, `rename` → `Control` ;
    `device_list` → `Control` ; `human_challenge`, `remote_host_update` → `ControlHuman` ; `remote_host_list` → `Read`.
    Helper `pub(crate) fn local_human(conn: &ConnHandle) -> bool` (Écart 8 ; s'il manque le verdict dans `ConnHandle`,
    `ConnHandle.caller_human: bool` est ajouté, rempli par `identify` de J8a).
  - `server.rs` : bras qui rendent `unsupported` (« not yet ») jusqu'aux tâches 2 à 7 ; `mutates()` gagne
    `pair_decision`, `device_action`, `remote_host_add`, `remote_host_update` ; `forwards()` : `RemoteHostsChanged` aux
    clients `link` locaux ; `PairNotice` aux clients locaux `link` et aux liens de genre humain en `control`.
  - `client.rs` (chacune `require(CAP_LINK)`) : `pair_offer_create(&self, req: v1::PairOfferCreate) ->
    Result<v1::PairOffer, ClientError>` ; `pair_offer_cancel(&self, offer_id: &str)` ; `pair_decision(&self, pending_id:
    &str, accept: bool)` ; `device_list(&self, include_revoked: bool) -> Result<Vec<v1::Device>, _>` ;
    `device_action(&self, req: v1::DeviceAction)` ; `human_challenge(&self, method: Vec<u8>) -> Result<v1::Challenge, _>`
    ; `remote_host_list(&self, with_snapshot: bool) -> Result<Vec<v1::RemoteHost>, _>` ; `remote_host_add(&self, req:
    v1::RemoteHostAdd) -> Result<v1::RemoteHosts, _>` (sans délai propre) ; `remote_host_update(&self, req:
    v1::RemoteHostUpdate) -> Result<v1::RemoteHosts, _>`.
- [ ] **Step 0 : noms amont et numéros libres.** Relire `2026-12-28-j11a1-coeur-lien.md`, `2026-12-28-j11a2-lien-demon.md`
  et le code fusionné ; remplacer dans ce plan chaque nom « à relire » par le nom réel (règles inchangées). Puis
  `grep -nE "= (26[3-9]|27[0-2]);|= (13[2-6]);|= 4[67];" proto/nyris/v1/daemon.proto`, `grep -n "= 18;"` dans `Hello`,
  `grep -n "= 30;"` dans `AppCommand` → aucun pris ; sinon renuméroter et mettre à jour les tables avant tout le reste.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `j11b_messages_roundtrip` (`PairNotice` complet, `DeviceAction { revoke }`, `RemoteHostUpdate {
    forget: { revoke_remote: true } }`, `Hello { tunnel }` → décodés à l'identique) ; `hello_without_tunnel_reads`
    (`Hello` de J0 encodé → `tunnel` absent).
  - `scope.rs` : `scope_rule_exhaustive` (§9 ; la table de R5 rejouée ligne par ligne pour les dix variantes de J11b) ;
    `self_revoke_is_control` (`DeviceAction { revoke }` de l'appelant → `Control` ; d'un autre → `HumanGesture`).
  - `client.rs` : `link_b_methods_need_cap` (faux démon sans `link.v1` → les neuf méthodes rendent `unsupported`, aucune
    trame reçue).
  - `server.rs` : `pair_pending_only_to_humans` (client local `link` → reçu ; lien `mobile` `read` → non ; lien `cli`
    → non) ; `j11b_mutations_hold_gate`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p
  nyris-daemon -- --test-threads=3 j11b_ hello_without_tunnel scope_rule_exhaustive self_revoke link_b_methods
  pair_pending_only` → FAIL.
- [ ] **Step 3 :** écrire les protos, les règles, les bras, les méthodes.
- [ ] **Step 4 :** même commande → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « protocole : bloc J11b de link.proto, Hello.tunnel, règles de portée ».

### Task 2 : offres et canal d'appairage côté hôte (`NKpsk0`, consommation, échecs par source)

**Files :** Create `crates/nyris-runtime/src/qr.rs`, `crates/nyris-daemon/src/link/{offers.rs,pairing.rs}`,
`crates/nyris-daemon/tests/pairing.rs`, `crates/nyris-daemon/tests/common/link.rs` (harnais) ; Modify
`crates/nyris-link/src/client.rs` (codes de fermeture), `crates/nyris-runtime/{Cargo.toml,src/lib.rs}` (`qrcode`),
`Cargo.toml`, `Cargo.lock`, `crates/nyris-daemon/src/{server.rs,link/{mod.rs,listen.rs}}` ; Test : `#[cfg(test)]` de
`qr.rs`, `offers.rs`, `client.rs`, `tests/pairing.rs`.

**Interfaces :**
- Consumes (J11a1) : `pair::{OfferId, encode_offer, check_request, link_scope_of, OFFER_TTL, PAIR_DECIDE_WITHIN}` (T1) ;
  `noise::{HostStatic, Psk, Handshake::Pair}` (T2) ; `ws::{accept, link_route, LinkRoute::Pair}`,
  `stream::{accept_session, LinkStream, LinkTimers}` (T3) ; `proof::{Proof, DevicePublicKey}`, `kdf::pair_sas`,
  `client::pair` (T4) ; `limits::{PairFailures, PairFailure, Source, HandshakeGate}` (T5) ; `v1::{PairOfferPayload,
  PairRequest, PairReply, PairRefused, LinkRoute}` (T1). (J11a2, à relire) : écoute et routage des chemins
  (`link/listen.rs`), identité de l'hôte (`HostStatic` chargée du magasin), adresses liées ; `local_human` (tâche 1).
- Produces :
  - `nyris-runtime/src/qr.rs` : `pub fn modules(text: &str) -> Vec<Vec<bool>>` (`qrcode`, correction `M`, marge de 2
    modules) ; `pub fn half_blocks(m: &[Vec<bool>]) -> String` (deux rangées par ligne : `▀`, `▄`, `█`, espace ; noir
    sur clair, comme l'app).
  - `nyris-link/src/client.rs` (J11a1) : `pair` rend `LinkError::PairRefused { code }` pour une fermeture 4410
    (`pairing_expired`), 4403 (`pairing_burned`), 4429 (`pairing_suspended`) reçue avant le premier message (Écart 5).
  - `offers.rs` (mémoire seule) : `pub(crate) struct Offer { pub id: OfferId, psk: Psk, pub kind: v1::PairKind, pub
    scope: v1::LinkScope, pub routes: Vec<v1::LinkRoute>, pub conn_id: u64, pub expires_at: Instant, state:
    OfferState }` ; `enum OfferState { Open, Pending { pending_id: String }, Burned, Used }` ; `pub(crate) struct
    Offers { offers, failures: PairFailures }` :
    - `create(&self, state, conn: &ConnHandle, req: &v1::PairOfferCreate) -> Result<v1::PairOffer, v1::Error>` dans
      l'ordre : `local_human(conn)` faux → `human_required` ; partage éteint → `link_disabled` ; `relay` →
      `relay_unreachable`
      « Aucun relais réglé (nyris serve --relay) » jusqu'à J11c ; `kind` ou `scope` `UNSPECIFIED` → `invalid_argument` ;
      `OfferId::generate`, `Psk::generate` ; chemins : `addresses` ou adresses liées (J11a2) ; `PairOffer.url` =
      `encode_offer` ; échéance `OFFER_TTL` ;
    - `cancel(&self, offer_id)` ; `release_conn(&self, conn_id)` (Écart 4) ;
    - `gate(&self, id: &OfferId, source: Source, now) -> Result<Psk, u16 /* code de fermeture */>` : inconnue, expirée,
      `Used` → 4410 ; `failures.is_burned(id, source)` → 4403 ; `failures.suspended(now)` → 4429 ;
    - `failed(&self, id, source, now) -> PairFailure` (`PairFailures::record` : 5 échecs d'une source → brûlée pour
      elle ; 20 dans l'heure depuis ≥ 3 sources → suspension 1 h, ligne d'alerte au journal) ;
    - `valid_handshake(&self, id) -> Result<String /* pending_id */, Contested>` (première → `Pending` ; seconde →
      `Burned`,
      les deux demandes reçoivent `PairRefused { pairing_contested, « Deux appareils ont utilisé ce code : appairage
      annulé » }`).
  - `pairing.rs` : `pub(crate) async fn serve_pair(stream, id: OfferId, source: Source, state: Arc<State>)` (appelée
    par `listen.rs` pour `ws::LinkRoute::Pair` au lieu de 404) : `gate` (refus → fermeture avec son code) ;
    `accept_session(ws, Handshake::Pair(&psk), host, timers)` (un `psk` faux échoue au premier message → `failed`) ;
    `valid_handshake` ; une trame `PairRequest` (≤ 4 Kio, R20) ; contrôles dans l'ordre : `check_request` (forme) ;
    `kind` égal à celui de l'offre (sinon `PairRefused { pairing_kind_mismatch }`) ; `proof` vérifiée par
    `DevicePublicKey::from_sec1(public_key)` sur `Proof::register(empreinte)` ; `human_proof` vérifiée par `human_key`
    sur la même preuve si `human_key` est posée ; tout échec → `PairRefused`, `failed`, fermeture ; puis la tâche 3.
  - `server.rs` : bras `pair_offer_create`, `pair_offer_cancel` ; `Offers::release_conn` à la fermeture d'une connexion.
  - `tests/common/link.rs` (harnais, repris par J11c, J11d, J11e) : `pub struct TestPhone { pub device_id: String, pub
    link_key: MachineKey, pub human_key: MachineKey }` (deux clés logicielles, `KeyHw { SOFTWARE, BIOMETRY }`) ; `pub
    async fn pair_phone(home: &TestHome, scope: v1::LinkScope) -> TestPhone` (offre locale, `client::pair`, « Accepter »
    local) ; `pub async fn session(home, phone: &TestPhone) -> Connection` (`client::open_session` puis
    `Connection::over`, tâche 7) ; `pub async fn pair_machines(a: &TestHome, b: &TestHome)` (tâche 6).
- [ ] **Step 0 :** `uptime` ; ajouter `qrcode` (`default-features = false`) ; licence par `cargo tree`.
- [ ] **Step 1 : tests rouges** :
  - `qr.rs` : `qr_modules_square` ; `half_blocks_two_rows_per_line`.
  - `client.rs` (J11a1) : `pair_close_codes_mapped` (faux hôte qui ferme en 4403 → `PairRefused { pairing_burned }`).
  - `offers.rs` (horloge simulée) : `offer_expires_5min` ; `offer_contested` (§9) ; `offer_dies_with_connection` ;
    `offer_needs_local_human` (connexion `Cli` au verdict J8a faux → `human_required`).
  - `tests/pairing.rs` (démon réel, partage sur `127.0.0.1` écrit) : `offer_burned_per_source_only` (§9, partie
    intégrée : 5 `psk` faux depuis A → 4403 pour A, le téléphone de B s'appaire) ; `suspension_needs_three_sources` (25
    échecs de deux sources → aucune suspension ; 20 depuis trois → 4429 pendant 1 h) ; `pair_wrong_psk_counts_failure` ;
    `offer_create_refused_on_link` (téléphone appairé → `local_only`) ; `pair_kind_mismatch` ; `register_proof_required`
    (preuve `auth` au lieu de `register` → refus, aucune ligne) ; `pair_request_too_large` (4 Kio + 1 → fermeture) ;
    `offer_url_never_logged` (journal du démon : ni l'URL, ni le `psk` en base64url).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-link -p nyris-runtime -p nyris-daemon -- --test-threads=3 qr_ half_blocks
  pair_close offer_ suspension_ pair_wrong_psk pair_kind register_proof pair_request` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « lien : offres d'appairage en mémoire, canal NKpsk0 côté hôte, QR ».

### Task 3 : confirmation par code à 6 chiffres et enregistrement

**Files :** Modify `crates/nyris-daemon/src/{link/{pairing.rs,mod.rs},db/link.rs,server.rs}`,
`crates/nyris-daemon/tests/common/link.rs` ; Test : `#[cfg(test)]` de `pairing.rs`, `tests/pairing.rs`.

**Interfaces :**
- Consumes : `serve_pair` (tâche 2) ; `kdf::pair_sas`, `Sas`, `label::sanitize_device_label`, `v1::{PairReply,
  PairNotice, PairDeviceConfirm, PairResult, PairRefused}` (J11a1) ; table `devices` de `0016` (colonnes du §5.30) et
  ses lectures (J11a2, à relire ; sinon écrites ici dans `db/link.rs`) ; `LinkChanged { kinds: ["devices"] }` (J11a2).
- Produces :
  - `db/link.rs` : `DeviceRow` (colonnes du §5.30) ; `Db::device_insert(&DeviceRow)`, `Db::device(id: &str) ->
    Option<DeviceRow>`, `Db::devices(include_revoked: bool) -> Vec<DeviceRow>` (repris s'ils existent).
  - `pairing.rs` : ordre du canal de J11a1 : `PairRequest` reçue → `PairReply.pending { decide_before_ms }` ; l'hôte
    attend **les deux** accords : `PairDeviceConfirm { accepted }` de l'appareil et la décision humaine de l'hôte, au
    plus `PAIR_DECIDE_WITHIN` (2 min) ;
    - `pub(crate) struct Pendings` (mémoire) : `open(&self, state, p: PendingPair) -> String /* pending_id */` (publie
      `PairNotice { state: "waiting", sas: pair_sas(empreinte).as_str() }`) ; `decide(&self, conn: &ConnHandle,
      pending_id: &str, accept: bool) -> Result<(), v1::Error>` (inconnu ou fini → `pairing_expired`) ;
    - `pub(crate) fn register(state, p: &PendingPair, now_ms) -> Result<String, v1::Error>` : `device_id` = UUID v4 ;
      ligne `devices` (`name` = `sanitize_device_label`, `public_key` SEC1, `scopes` = portée de l'offre, `kind`,
      `human_key`, `key_hw`, `paired_via` = sorte de la source (`tailscale`, `lan`, `direct`), `created_at_ms`) ; offre
      `Used` ; `PairReply.result { device_id, host_id, host_name, routes, scope }` ; `PairNotice { state: "accepted" }` ;
      `LinkChanged { devices }` ; accroche `// J11c : route du relais de l'appareil`.
    - Refus de l'hôte, `PairDeviceConfirm { accepted: false }` ou échéance → `PairRefused { pairing_refused }`,
      `PairNotice { state: "refused" }` ; offre contestée → `state: "contested"`.
  - Bras `pair_decision` : règle `HumanGesture` de la tâche 1 ; local : `local_human` ; lien : genre humain, preuve
    servie en tâche 5.
  - Harnais : `pair_phone` complet (accord de l'appareil par le `oneshot` de `client::pair`).
- [ ] **Step 1 : tests rouges** :
  - `pairing.rs` (horloge simulée) : `decision_timeout_refused` (2 min sans réponse → `pairing_refused`) ;
    `decide_unknown_pending` ; `device_refusal_wins` (hôte « Accepter », appareil `accepted: false` → aucune ligne).
  - `tests/pairing.rs` : `link_pair_confirm` (§9 : téléphone de test, offre `mobile` `control`, `PairNotice.sas` == le
    `Sas` rendu par `on_pending` ; accords des deux côtés → `PairResult.device_id` ; la ligne `devices` porte nom
    nettoyé, `kind = mobile`, `human_key`, `key_hw`, `paired_via = direct` ; la session `NK` suivante → `HelloAck.link {
    device_id, scope: CONTROL }`) ; `no_device_without_accept` (refus → `pairing_refused`, aucune ligne) ;
    `offer_used_once` (même code après succès → 4410) ; `register_sanitizes_name` (nom `"\u{202E}Pi\u{0007}xel  7"` →
    `Pixel 7` en base ; la règle elle-même est `device_label_sanitized` de J11a1) ; `machine_offer_registers_machine` ;
    `devices_changed_on_register`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  decision_timeout decide_unknown device_refusal link_pair_confirm no_device_without offer_used register_sanitizes
  machine_offer devices_changed_on` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « lien : confirmation par code à 6 chiffres, enregistrement des appareils ».

### Task 4 : appareils, révocation et son annulation, expiration

**Files :** Create `crates/nyris-daemon/src/link/devices.rs` ; Modify `crates/nyris-daemon/src/{link/mod.rs,db/link.rs,
server.rs,main.rs}` ; Test : `#[cfg(test)]` de `devices.rs`, `crates/nyris-daemon/tests/pairing.rs`.

**Interfaces :**
- Consumes : `devices` (§5.30 : `revoked_at_ms`, `revoked_by`, `revoked_locally`, `last_seen_at_ms`) ; `Sessions` et
  sa fermeture par appareil (J11a2 T3, à relire : `Sessions::close_device(id)`), comptes de sessions et dernier chemin
  ; `Tunnels::close_origin` (tâche 7) ; `Challenges::drop_device` (tâche 5) ; `sanitize_device_label` (tâche 3) ;
  `local_human` (tâche 1) ; refus `REJECT_REASON_DEVICE_REVOKED` à la poignée de main (J11a2 T3).
- Produces (`devices.rs`) :
  - `pub(crate) enum RevokedBy { Host, Device(String), Expiry, Reset(u32) }` (`revoked_by` : `host`, `device:<id>`,
    `expiry`, `reset:<n>` (J11c : identité renouvelée) ; `revoked_locally` = 1 sauf `Device`) ;
  - `pub(crate) fn list(state, include_revoked: bool) -> v1::Devices` (champs 17–26 de R12 remplis : `kind`, `key_hw`,
    `last_seen_at_ms`, `paired_via`, `revoked_by`, `revoked_locally`, `sessions` (compte vivant), `last_route`,
    `notify_kind` ; `public_key` et `human_key` toujours vides dans la réponse) ;
  - `pub(crate) fn rename(state, id, name) -> Result<(), v1::Error>` (`sanitize_device_label` ; inconnu →
    `device_unknown`) ;
  - `pub(crate) async fn revoke(state, id: &str, by: RevokedBy) -> Result<(), v1::Error>` : inconnu → `device_unknown` ;
    déjà révoqué → `Ok` ; sinon dans l'ordre : ligne (`revoked_at_ms`, `revoked_by`, `revoked_locally`) ;
    `Sessions::close_device` ; `Tunnels::close_origin(id)` ; `Challenges::drop_device(id)` ; `// J11c : route du relais`
    ; `// J11d : notifications` ; `LinkChanged { devices }` ; une ligne au journal (identifiant tronqué à 8) ;
  - `pub(crate) fn unrevoke(state, conn, id) -> Result<(), v1::Error>` : `!local_human(conn)` → `human_required` ;
    `revoked_locally = 1` → `scope_denied`, « Une révocation faite sur cette machine ne s'annule pas » ; sinon colonnes
    remises à `NULL`, `LinkChanged { devices }` ;
  - `pub(crate) async fn expiry_loop(state)` : au démarrage puis toutes les 24 h, appareils dont `last_seen_at_ms` (à
    défaut `created_at_ms`) a plus de 180 jours → `revoke(…, Expiry)` ;
  - bras `device_list`, `device_action` : `revoke` depuis une connexion locale → `RevokedBy::Host` (humain exigé :
    `local_human`), depuis un lien → `RevokedBy::Device(<appelant>)`.
- [ ] **Step 1 : tests rouges** :
  - `devices.rs` (horloge simulée) : `list_hides_keys` ; `revoke_idempotent` ; `unrevoke_only_remote_revocations`
    (`device:x` → relevée ; `host`, `expiry`, `reset:1` → `scope_denied`) ; `expiry_180_days_daily` (vu il y a 179
    jours → gardé ; le lendemain, sans redémarrage → révoqué `expiry`).
  - `tests/pairing.rs` : `link_revoke_closes` (§9 et budget §6 : téléphone attaché à un terminal ; révocation locale →
    session fermée en ≤ 1 s mesurée ; reconnexion → `HelloRejected { DEVICE_REVOKED }`) ; `revoke_undo` (§9 : un second
    téléphone avec preuve humaine révoque le premier (preuve servie en tâche 5 ; ici par appel direct de `revoke(…,
    Device)`) → « Annuler la révocation » locale → le premier se reconnecte ; révoqué par l'hôte → `scope_denied`) ;
    `revoked_row_kept` (pierre tombale listée avec `include_revoked`) ; `device_list_counts_sessions` (deux sessions
    ouvertes → `sessions == 2`, `last_route` posé).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  list_hides revoke_ unrevoke_ expiry_ link_revoke revoked_row device_list_counts` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « lien : appareils, révocation en moins d'une seconde, annulation locale, expiration ».

### Task 5 : gestes humains à distance (défis, preuve sur les octets exacts, §15 R2)

**Files :** Create `crates/nyris-daemon/src/link/human.rs` ; Modify `crates/nyris-daemon/src/{server.rs,link/{mod.rs,
scope.rs}}` ; Test : `#[cfg(test)]` de `human.rs`, `crates/nyris-daemon/tests/pairing.rs`.

**Interfaces :**
- Consumes : `HumanProof` et `Request.human_proof` 319 (J11a2 T1) ; `proof::{Proof, DevicePublicKey, ProofError}`
  (`Proof::human(host_id, device_id, challenge, digest)`, J11a1 T4) ; `limits::{HUMAN_CHALLENGES_PER_DEVICE,
  KeyedBuckets}` (J11a1 T5) ; `describe(method, state) -> Option<String>` (J8a T9, résumé français) ; règle
  `HumanGesture` et son
  contrôle d'admission sur le lien (J11a2 T4, à relire : `scope::admit(rule, link, proven)`) ; `LinkInfo` et la clé
  humaine de l'appareil ou de la délégation (`Delegation.human_key`, J11a2) ; limite « 10 défis par minute et par
  appareil » ; `Error.retry_after_ms` (17, J11a2) ; `client::open_session` (J11a1 T4, pour les tests).
- Produces (`human.rs`) :
  - `pub(crate) struct Challenge { bytes: [u8; 32], digest: [u8; 32], device_id: String, session: u64, expires_at:
    Instant }` ; `pub(crate) struct Challenges` (mémoire) :
    - `issue(&self, state, conn: &ConnHandle, method: &[u8], now) -> Result<v1::Challenge, v1::Error>` : genre
      effectif du lien `mobile` (ou délégation `mobile`) sinon `human_required` ; plus de 10 dans la minute →
      `rate_limited` avec `retry_after_ms` ; `method` décodé **pour le résumé seulement** (`v1::Request` qui n'a que son
      `oneof`, sinon `invalid_argument`) ; défi tiré par `getrandom`, 60 s ; rend `{ challenge, summary,
      expires_at_ms }` ;
    - `take(&self, conn, challenge: &[u8], now) -> Result<Challenge, v1::Error>` (usage unique ; autre session ou autre
      appareil → `human_proof_invalid` ; expiré → `challenge_expired`) ; `drop_device(&self, id)` ; `drop_session(&self,
      session)`.
  - `pub(crate) fn verify(state, conn: &ConnHandle, proof: &v1::HumanProof) -> Result<request::Method, v1::Error>` dans
    l'ordre : `take` ; `sha256(proof.method) == challenge.digest` **avant tout décodage** (sinon `human_proof_invalid`) ;
    clé humaine (`devices.human_key`, ou `Delegation.human_key` d'un tunnel) absente → `human_proof_invalid` ;
    `Proof::human(host_id, device_id, challenge, sha256(method))?.verify(&clé, signature)` ; puis décodage de
    `method` (un `id` ou un `human_proof` posé → `invalid_argument`) ; rend la méthode.
  - `server.rs` (lectrice de `serve`) : `Request` sans `method` et avec `human_proof` → `verify` → la méthode décodée
    suit le chemin ordinaire (règle, interdits, gardes de J8, `dispatch`) marquée prouvée pour cette seule requête ;
    `method` **et** `human_proof` posés → `invalid_argument` ; `human_proof` sur une connexion locale →
    `invalid_argument`.
  - `scope.rs` : `HumanGesture` sur un lien = genre `mobile` prouvé, ou genre `desktop` délégué par une machine
    (tunnel de l'app) ; `cli`, `peer` → `human_required` « Confirmez dans l'app ou sur le téléphone ».
  - Bras `human_challenge` (`ControlHuman`).
- [ ] **Step 1 : tests rouges** :
  - `human.rs` (horloge simulée) : `human_challenge_reused_refused` (§9) ; `challenge_expires_60s` ;
    `challenge_bound_to_session` (autre session du même appareil → `human_proof_invalid`) ; `challenges_10_per_min` ;
    `human_bytes_mismatch_refused_before_decode` (§9 : octets différents **et** indécodables → `human_proof_invalid`,
    compteur de décodages de test resté à 0) ; `request_with_id_refused`.
  - `tests/pairing.rs` : `human_proof_by_link_key_refused` (intégration de `proof_auth_refused_as_human`, J11a1 T4 :
    preuve signée par la clé de lien → `human_proof_invalid`) ;
    `link_human_rules` (§9, tableau du §5.11 rejoué : `pair_decision` et `device_action { revoke }` d'un autre appareil
    — `mobile` sans preuve → `human_required` ; avec preuve → accepté ; preuve d'autres octets → `human_proof_invalid` ;
    même preuve rejouée → refus ; « Non » (`pair_decision { accept: false }`) d'un `mobile` sans preuve → accepté (refus
    toujours sûr) ; un lien `cli` délégué → `human_required` quelles que soient ses options) ;
    `pair_decision_from_phone` (un téléphone `control` accepte un nouvel appareil avec preuve, comme T3 en local).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  human_ challenge_ challenges_ request_with_id link_human pair_decision_from` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « lien : gestes humains par défi sur les octets exacts ».

### Task 6 : registre des hôtes, clé de machine, `RemoteHostAdd`

**Files :** Create `crates/nyris-daemon/src/link/{machine.rs,outbound.rs,hosts.rs}`,
`crates/nyris-daemon/src/db/hosts.rs` ; Modify `crates/nyris-daemon/src/{db.rs,link/mod.rs,server.rs}`,
`crates/nyris-link/src/{client.rs,lib.rs}` (`LinkError::Rejected` porte le `v1::HelloRejected` entier, version du démon
comprise : R1 le rend tel quel, J11c T9 lit la version) ; Test :
`#[cfg(test)]` de `hosts.rs`, `db/hosts.rs`, `crates/nyris-daemon/tests/pairing.rs`.

**Interfaces :**
- Consumes (J11a1) : `pair::parse_offer` (T1) ; `ws::connect`, `stream::{LinkStream, LinkTimers}` (T3) ;
  `client::{pair, open_session, OpenedSession}`, `proof::MachineKey` (T4) ; `secrets::{SecretStore,
  names::MACHINE_KEY}` (T6). Puis : table `remote_hosts` (§5.30) ; `ensure_j11_columns()` (J11a2 T2) ;
  `LinkSettings.machine_name`
  (J11a2) ; `devices::revoke` de soi (Écart 3).
- Produces :
  - `machine.rs` : `pub(crate) async fn machine_key(store: &dyn SecretStore) -> Result<MachineKey, v1::Error>`
    (`names::MACHINE_KEY` lu par `MachineKey::from_pkcs8` ; absent → `MachineKey::generate()` et PKCS#8 rangé ; magasin
    indisponible → `secret_store_unavailable`). Step 0 : si J11a2 l'a posé, repris.
  - `db.rs` : `ensure_j11_columns()` gagne `ALTER TABLE remote_hosts ADD COLUMN os TEXT` (Écart 7 ; idempotent) ;
    `db/hosts.rs` : `RemoteHostRow` (colonnes du §5.30 et `os`) ; `Db::remote_host_upsert(&RemoteHostRow)`,
    `remote_hosts(include_removed: bool) -> Vec<RemoteHostRow>`, `remote_host(id) -> Option<RemoteHostRow>`,
    `remote_host_set(id, change)`, `remote_host_forget(id, now_ms)` ; `routes` gardé en JSON `{"routes":[…],
    "last":"direct"|"relay"|""}`.
  - `outbound.rs` : `pub(crate) async fn open_session(state, host: &RemoteHostRow, hello: v1::Hello) ->
    Result<OpenedSession, HelloFailure>` (`ws::connect` sur TCP puis `client::open_session(ws, host_static_pub,
    device_id, hello, &machine_key, timers)` : `NK`, `DeviceProof` sur l'empreinte de **cette** session ; chemins
    essayés dans l'ordre, 3 s chacun ; aucun chemin → `host_offline` ; `HelloFailure::{Rejected(v1::HelloRejected),
    Error(v1::Error)}` ; J11c remplace la boucle par la course) ; `pub(crate) async fn pair_with(state, conn:
    &ConnHandle, req_id: u64,
    req: &v1::RemoteHostAdd) -> Result<v1::RemoteHosts, v1::Error>` : `parse_offer` (malformé → `invalid_argument`) ;
    offre `mobile` → `pairing_kind_mismatch` « Ce code est pour un téléphone » ; hôte déjà présent et non oublié →
    rendu tel quel ; `client::pair` (genre `MACHINE`, nom = `req.name` ou `machine_name`, clé de lien = `machine_key`,
    aucune clé humaine) ; `on_pending(sas)` → `RemoteHostsChanged { pairing: { request_id, sas, host_name, os, scope }
    }` à la seule connexion `conn` (par `conn.tx`), puis accord de l'appareil envoyé (Écart 9 ; `conn` fermée avant la
    fin → refus) ; accepté → ligne
    `kind = paired` (`host_id`, `host_static_pub`, chemins de l'offre et de `PairResult`, `device_id` rendu, `name`, `os`,
    `scope`, `reconnect_on_launch = 1`) ; `RemoteHostsChanged { host_ids }` à tous.
  - `hosts.rs` : `pub(crate) fn list(state, with_snapshot) -> v1::RemoteHosts` (état `connected` si un tunnel vit,
    sinon `offline` ; J11c et J11e affinent) ; `pub(crate) async fn update(state, req) -> Result<v1::RemoteHosts,
    v1::Error>` : `routes` remplacés sans toucher la clé épinglée (« modifier sans réappairer ») ; `snapshot` > 1 Mio →
    `invalid_argument` ; `forget { revoke_remote }` : si joignable, session ouverte et `DeviceAction { device_id: <le
    nôtre chez lui>, revoke }` envoyée (Écart 3), injoignable → oublié quand même ; puis `removed_at_ms`, tunnels de
    l'hôte fermés.
  - Bras `remote_host_list`, `remote_host_add`, `remote_host_update`.
- [ ] **Step 1 : tests rouges** :
  - `db/hosts.rs` : `remote_hosts_roundtrip` ; `os_column_idempotent` (`ensure_j11_columns` deux fois → une colonne ;
    c'est aussi `j11_columns_idempotent` de R26 pour cette colonne).
  - `hosts.rs` : `routes_update_keeps_pin` ; `snapshot_cap_1mib`.
  - `tests/pairing.rs` (deux démons A et B) : `machine_pairs_machine` (B crée une offre `machine` ; A `RemoteHostAdd`
    du code → A reçoit `RemoteHostsChanged.pairing.sas` == `PairNotice.sas` de B **avant** l'acceptation ; « Accepter »
    sur B → `remote_hosts` de A et `devices` de B remplis, `kind = machine`) ; `remote_host_add_mobile_code_refused` ;
    `remote_host_add_expired` (code d'une offre expirée → `pairing_expired`) ; `logout_revokes_remote` (`forget {
    revoke_remote: true }` → l'appareil de A révoqué sur B, `revoked_by = device:<A>`, `revoked_locally = 0` ; ligne de
    A marquée `removed_at_ms`) ; `machine_key_in_store_only` (base et journal de A lus : aucune clé PKCS#8).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  remote_host os_column routes_update snapshot_cap machine_pairs logout_revokes machine_key_in` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « lien : registre des hôtes, clé de machine, ajouter une machine par code ».

### Task 7 : tunnels (`Hello.tunnel`, une session de lien par tunnel, délégation, `Connection::over`)

**Files :** Create `crates/nyris-daemon/src/link/{tunnel.rs,delegation.rs}`, `crates/nyris-daemon/tests/tunnels.rs` ;
Modify `crates/nyris-daemon/src/{server.rs,link/{mod.rs,outbound.rs,session.rs}}`, `crates/nyris-runtime/src/client.rs`
; Test : `#[cfg(test)]` de `tunnel.rs`, `delegation.rs`, `client.rs`, `tests/tunnels.rs`.

**Interfaces :**
- Consumes : `handshake` de `server.rs` ; `identify`, `effective_kind`, `ConnHandle.peer`, seams de test `app_exe`
  (J8a T4, R35) ; `outbound::open_session` (tâche 6) ; session de lien entrante et son `LinkInfo` (J11a2 T3, à relire :
  `link/session.rs`) ; `Delegation`, `LinkInfo.tunnel_depth` ; limite de sessions par appareil (J11a2) ; `Mux::start`
  du client.
- Produces :
  - `delegation.rs` (côté hôte) : `pub(crate) fn effective(device: &DeviceRow, d: Option<&v1::Delegation>) ->
    Result<LinkInfo, v1::Error>` : sans délégation → genre de l'appareil (`mobile`, ou `cli` pour une `machine`), sa
    portée, `tunnel_depth = 0` ; avec : refusée d'un appareil `mobile` (`tunnel_refused`) ; genres admis d'une `machine`
    : `desktop`, `cli`, `peer`, et `mobile` seulement si `depth == 1` et `human_key` posée ; portée = la plus petite ;
    `tunnel_depth = depth`. Step 0 : si J11a2 T3 l'a posé, seule la profondeur est ajoutée.
  - `tunnel.rs` :
    - `pub(crate) enum TunnelOrigin { Local { kind: v1::ClientKind }, Link { link: LinkInfo, device_id: String,
      human_key: Option<Vec<u8>> } }` ;
    - `pub(crate) async fn open(state, stream: Box<dyn Stream>, hello: v1::Hello, req: v1::TunnelRequest, origin:
      TunnelOrigin)` : hôte inconnu ou oublié → `host_unknown` ; origine `Link` : genre non humain → `tunnel_refused`,
      `link.tunnel_depth >= 1` → `tunnel_depth` ; `Hello` de l'hôte = `{ protocol_version, client_kind, client_version,
      capabilities }` du `TunnelRequest`, `auth = DeviceProof` (machine), `delegation = { client_kind: genre retenu,
      scope: CONTROL (ou celui de l'origine), origin_label: nom de cette machine ou de l'appareil d'origine, human_key:
      clé humaine de l'appareil d'origine, depth: 0 en local, 1 pour un rebond }` ; `open_session` (échec → Écart 1) ;
      le `HelloAck` ou `HelloRejected` de l'hôte réécrit tel quel au client ; puis `copy_bidirectional` entre le flux
      local et le flux clair de la session jusqu'à la fermeture de l'un. Jamais `serve()`, jamais
      `push_pty_host_state`, jamais inscrit aux événements locaux ; le jeton local n'est jamais recopié.
    - `pub(crate) struct Tunnels` (registre : hôte, origine, ouverture) : `close_origin(&self, device_id)`,
      `close_host(&self, host_id)`, `live(&self, host_id) -> usize`.
  - `server.rs`, `handshake` : `Hello.tunnel` posé avec un `local_token` juste → genre retenu `Desktop` seulement si
    `effective_kind` le rend (sinon `Cli` ; `Mobile`, `Peer` déclarés en local → `Cli`) → `tunnel::open(…, Local)` à la
    place de `serve` ; sur un lien (session entrante de J11a2), `Hello.tunnel` → `tunnel::open(…, Link)`.
  - `client.rs` : `impl Connection { pub fn over(stream: LocalStream, ack: v1::HelloAck) -> Connection }` (R1 ;
    `Mux::start` sur le flux, rien d'autre) ; `pub async fn connect_host(paths: &Paths, host_id: &str, kind:
    v1::ClientKind) -> Result<Connection, ClientError>` (connexion locale, `Hello { local_token, tunnel }` avec les
    capacités de `handshake`, réponse : `HelloAck` → `over`, `HelloRejected` → `Rejected`, `Response { id: 0, error }`
    → `ClientError::Daemon(error)`).
- [ ] **Step 1 : tests rouges** :
  - `delegation.rs` : `scope_only_lowers` (`CONTROL` délégué vers un appareil `READ` → `READ`) ;
    `mobile_cannot_delegate` ; `mobile_delegated_needs_depth_and_key`.
  - `client.rs` : `over_reuses_stream` (faux démon : `Connection::over` sur un flux déjà salué → `hello_ack()` est celui
    passé, `status()` répond) ; `tunnel_error_frame_mapped` (`Response { id: 0, error: host_offline }` →
    `ClientError::Daemon`).
  - `tests/tunnels.rs` (A appairé à B en `machine`, téléphone de test appairé à A en `mobile`) :
    `tunnel_passthrough` (§9 : `connect_host(b)` → `hello_ack().host_id` = B, `project_list` rend les projets de B ; un
    `ProjectsChanged` publié sur A n'apparaît pas dans le tunnel ; le `Hello` reçu par B ne porte pas le jeton local de
    A) ; `tunnel_delegation` (§9 : rebond du téléphone par A vers B → sur B genre `mobile`, portée du téléphone, preuve
    humaine signée par le téléphone vérifiée par B contre la `human_key` déléguée) ; `tunnel_desktop_kind_by_peer_pid`
    (§9 : processus de test qui déclare `DESKTOP` sans être `app_exe` → `link.client_kind == CLI` sur B ; même test avec
    la seam `app_exe` = exécutable du test → `DESKTOP`) ; `bounce_depth_one` (rebond depuis une session déjà déléguée
    → `tunnel_depth`) ; `bounce_refused_to_cli` (lien `cli` qui demande un rebond → `tunnel_refused`) ;
    `tunnel_host_offline` (B arrêté → `host_offline`) ; `one_session_per_tunnel` (deux tunnels → deux sessions sur B ;
    fermer l'un laisse l'autre) ; `revoke_closes_tunnels` (B révoque A → les deux tunnels fermés en ≤ 1 s) ;
    `tunnel_throughput_20mib` (budget §6 : terminal de B qui écrit 64 Mio, lu par le tunnel ≥ 20 Mio/s sur la boucle
    locale) ; `machine_sessions_64` (65ᵉ session d'un appareil `machine` refusée ; un téléphone garde 8).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 scope_only mobile_cannot mobile_delegated over_reuses tunnel_ bounce_ one_session revoke_closes_tunnels
  machine_sessions` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « lien : tunnels par le démon local, délégation, Connection::over ».

### Task 8 : CLI `nyris pair`, `nyris auth`, `--host`, `--environment`, `--pairing-code`

**Files :** Create `crates/nyris-cli/src/{pair.rs,auth.rs,host_opt.rs}`, `crates/nyris-cli/tests/{pair.rs,host.rs}` ;
Modify `crates/nyris-cli/src/{main.rs,output.rs}` ; Test : `#[cfg(test)]` de `pair.rs`, `host_opt.rs`, `output.rs`,
`tests/pair.rs`, `tests/host.rs`.

**Interfaces :**
- Consumes : `struct Cli` et `--json` global, `output::{Failure, classify, exit_for, french, need_cap}`,
  `consent::{human, confirm_destructive, ask_stdin, YesArg}` (J8a T5) ; `ensure_daemon`, `connect_host` (tâche 7) ;
  méthodes de la tâche 1 ; `qr::{modules, half_blocks}` (tâche 2), `kdf::Sas::grouped` (J11a1 T4) ; `LinkAuditList`
  (J11a2 T8) ; `AppRelay` (J8a, pour `--app`).
- Produces :
  - `main.rs` : options globales `#[arg(long, global = true, alias = "environment", value_name = "MACHINE")] host:
    Option<String>` et `#[arg(long, global = true, value_name = "CODE")] pairing_code: Option<String>` ; toute commande
    qui ouvre une connexion passe par `host_opt::connect(&paths, &cli)` ; sous-commandes `Pair` et `Auth`.
  - `host_opt.rs` : `pub(crate) fn resolve(hosts: &[v1::RemoteHost], sel: &str) -> Result<String, Failure>` (pur :
    `host_id` exact, puis nom ou surnom sans casse ; aucun → `host_unknown` « Machine inconnue : <sel> — nyris auth
    status » ; plusieurs → `selector_ambiguous` « Plusieurs machines s'appellent <sel> : donnez son identifiant ») ;
    `pub(crate) async fn connect(paths, cli) -> Result<Connection, Failure>` (`--pairing-code` → `auth::login` puis
    l'hôte obtenu ; `--host` → `ensure_daemon` local, `need_cap(CAP_LINK)`, `remote_host_list`, `resolve`,
    `connect_host` ; sinon `ensure_daemon`).
  - `output.rs` : `exit_for("human_required") == 3` ; textes français : `human_required` « Confirmez dans l'app ou sur
    le téléphone », `pairing_expired` « Code d'appairage expiré : créez-en un autre sur la machine », `pairing_refused`
    « Appairage refusé sur la machine », `pairing_contested` « Deux appareils ont utilisé ce code : appairage annulé »,
    `pairing_kind_mismatch`, `pairing_burned`, `pairing_suspended`, `host_offline` « <machine> est hors ligne »,
    `tunnel_depth`, `tunnel_refused`, `device_revoked` « Cet appareil a été révoqué sur <machine> ».
  - `pair.rs` (en-tête : Orca `src/cli/specs/pair.ts`) :
    - `nyris pair [--mobile] [--address <ip>]… [--relay] [--read-only]` : `consent::human` faux → `human_required`
      « Seul un humain crée une offre : lancez nyris pair vous-même » (sortie 3) ; `pair_offer_create` ; imprime le QR
      (`half_blocks`), le lien, « Expire dans 5 min » ; à `PairNotice` de son offre : « Appairer « <nom> » (<téléphone|
      ordinateur>, <lecture seule|contrôle>) ? Code <482 913> [o/N] » (`ask_stdin`) → `pair_decision` ; `accepted` →
      « Appareil appairé : <nom> », sortie 0 ; `refused`, `contested`, `expired` → leur code ; Ctrl-C → connexion
      fermée (offre annulée). `--json` : `{"offer_id","url","expires_at_ms"}` puis une ligne par `PairNotice`, sans
      question (la décision vient de l'app).
    - `pub(crate) async fn offer_loop(conn, req, json) -> Result<(), Failure>` (réutilisée par `nyris serve`, J11c).
    - `devices [--all] [--app]` (`--app` → `AppCommand.show_devices` par l'app ouverte) ; `revoke <id> [--yes]`
      (`consent::human` faux → `human_required` ; question « Révoquer « <nom> » ? Ses sessions seront fermées. » sauf
      `--yes`) ; `unrevoke <id>` (humain) ; `rename <id> <nom>` ; `log [--device <id>] [--limit <n>]`.
  - `auth.rs` (en-tête : Orca `src/cli/specs/auth.ts`, « sans compte ») : `pub(crate) async fn login(conn, code: &str,
    json) -> Result<String /* host_id */, Failure>` (`remote_host_add` ; à `RemoteHostsChanged.pairing` de sa requête :
    « Code : 482 913 — comparez avec l'écran de <machine> » ; fin → « <machine> ajoutée ») ; `nyris auth login <code>` ;
    `nyris auth logout <machine> [--yes]` (`forget { revoke_remote: true }`) ; `nyris auth status [--verbose]` (nom,
    surnom, OS, état, chemin ; `--verbose` : chemins, dernière connexion ; J11c y ajoute les traces).
- [ ] **Step 1 : tests rouges** :
  - `host_opt.rs` : `resolve_id_then_name` ; `resolve_ambiguous`. `output.rs` : `human_required_exits_3`.
  - `tests/pair.rs` (`assert_cmd`, démon réel) : `pair_without_human_exits_3` (§9 : stdin non terminal →
    `human_required`, sortie 3, aucune offre) ; `pair_json_shape` ; `pair_devices_json` (champs `kind`, `scope`,
    `sessions`, jamais `public_key`) ; `pair_revoke_needs_human` (sortie 3 ; `--yes` sans humain → 3 aussi :
    `human_required` vient du démon) ; `pair_log_json` ; `pair_devices_text` (une ligne par appareil, en français).
  - `tests/host.rs` (deux démons) : `pairing_code_expired` (§9 : `--pairing-code` d'une offre expirée →
    `pairing_expired`, sortie 1) ; `pairing_code_value_only` (R32 : seule valeur de `c` acceptée) ; `host_offline_error`
    (§9 : `--host b` alors que B est arrêté → `host_offline`, sortie 1) ; `host_unknown_error` ; `host_runs_command`
    (`nyris --host b project list --json` → projets de B ; `--environment b` identique) ; `host_full_access_exits_3`
    (une commande de geste humain par `--host` → 3 même avec `--yes`) ; `auth_status_json` ; `auth_logout_revokes`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-cli` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli -- --test-threads=3 resolve_ human_required
  pair_ pairing_code host_ auth_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « cli : nyris pair, nyris auth, --host, --pairing-code ».

### Task 9 : app — Réglages > Appareils, dialogue d'appairage, rail « Appareils »

**Files :** Create `crates/nyris-app/src/settings_window/devices.rs`, `crates/nyris-app/src/pair_dialog.rs` ; Modify
`crates/nyris-app/src/{settings_window/mod.rs,rail.rs,commands.rs,notify.rs,app_command.rs,main.rs}` ; Test :
`#[cfg(test)]` de `devices.rs`, `pair_dialog.rs`, `app_command.rs`, `commands.rs` (fenêtres sans tête de gpui-kit, faux
démon de `test_support.rs`).

**Interfaces :**
- Consumes : `link_settings_get|set`, `LinkSettings` (`enabled`, adresses candidates et liées, `port`,
  `secret_store`, `machine_name`) et `LinkChanged` (J11a2 T8, à relire) ; méthodes et événements de la tâche 1 ;
  `qr::modules` (tâche 2) ; `RailItem` (J8c) ; `notify.rs` (J6c : `show_system_notification`) ; exécuteur `AppCommand`
  (J8a) ; `NyrisTokens` ; `zoom::scaled` ; `menu::confirm` (J3c).
- Produces :
  - `settings_window/devices.rs`, page « Appareils » (capacité `link.v1` absente → « Ce démon ne gère pas les
    appareils : mettez-le à jour », rien d'autre) :
    - `fn section_share` : interrupteur « Partager cette machine » ; adresses à cocher (« Tailscale » proposée en
      premier, « Réseau local » avec la mise en garde « Tout appareil de ce Wi-Fi pourra tenter de se connecter »),
      port, état de chaque écoute ; jamais de case pour la boucle locale ni `0.0.0.0` ; `secret_store == "file"` →
      avertissement « Trousseau indisponible : clés gardées dans un fichier protégé » ;
    - bouton « Appairer un appareil… » → `pair_dialog` ;
    - `fn section_devices` : lignes de 28 px (`zoom::scaled(28., cx)`) : nom, genre (« Téléphone », « Ordinateur »),
      portée (« Lecture seule », « Contrôle »), clé (« matérielle », « logicielle ») et vérification (« biométrie »,
      « code »), chemin du dernier lien, « vu il y a … », sessions ; « Renommer », « Révoquer » (confirmation « Révoquer
      « <nom> » ? Ses sessions seront fermées. ») ; « Révoqués » repliés, avec « Annuler la révocation » pour une
      révocation venue d'un appareil, sous le rappel « Révoqué par <appareil> le <date> » ;
    - `fn section_audit` : onglet « Journal » (`LinkAuditList`, 100 lignes, « Plus ») ;
    - `fn section_relay` (vide, J11c) et `fn section_notifications` (vide, J11d).
  - `pair_dialog.rs` (mode « Appairer un appareil ») : étape 1 « Téléphone » / « Ordinateur », « Lecture seule » /
    « Contrôle » (défaut), chemins ; étape 2 : QR `zoom::scaled(192., cx)`, modules noirs sur fond clair dans les deux
    thèmes, nom accessible « Code QR d'appairage », « Copier le lien », « Expire dans 4:59 » ; étape 3 à `PairNotice` :
    « Appairer « <nom> » (<genre>, <portée>) ? », OS, code en chasse fixe 3 + 3 lu chiffre par chiffre, « Accepter »
    (Entrée) / « Refuser » (Échap, sans confirmation) ; fermer le dialogue → `pair_offer_cancel`. Mode « Ajouter une
    machine… » : champ « Code d'appairage » → `remote_host_add` ; le code de `RemoteHostsChanged.pairing` s'affiche
    avec « Comparez avec l'écran de <machine> » ; fin → « <machine> ajoutée ».
  - `rail.rs` : `RailItem::Devices` (icône Lucide `smartphone`, libellé « Appareils », destination « Mobile » de J4) ;
    `commands.rs` : « Appairer un appareil… », « Appareils », « Partager cette machine » (bascule), « Ajouter une
    machine… » (code d'appairage), sans raccourci ; `app_command.rs` : `ShowDevices` → page ouverte, ligne
    `device_id` sélectionnée.
  - `notify.rs` : à `PairNotice { state: "accepted" }` vu par l'app locale : « Nouvel appareil appairé : <nom> » avec
    l'action « Révoquer » (→ `device_action { revoke }` après confirmation).
- [ ] **Step 1 : tests rouges** : `devices_page_lists` ; `share_toggle_sends_settings` ; `no_loopback_choice` ;
  `pair_dialog_flow` (offre → QR rendu → `PairNotice` → « 482 913 » affiché → Entrée → `pair_decision { accept: true
  }`) ; `pair_dialog_escape_refuses_without_confirm` ; `close_dialog_cancels_offer` ; `sas_read_digit_by_digit` (nom
  accessible « 4 8 2 9 1 3 ») ; `unrevoke_shown_for_remote_only` ; `revoke_asks_first` ; `secret_store_file_warning` ;
  `add_machine_shows_sas` ; `rail_devices_entry` ; `show_devices_app_command` ; `no_cap_page_hidden` ;
  `qr_light_in_dark_theme` ; `new_device_notification_revoke` ; `devices_zoom_200_no_overflow` ;
  `j11b_commands_in_palette` (et `every_command_has_label_and_category` reste vert).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 devices_ share_toggle no_loopback
  pair_dialog close_dialog sas_read unrevoke_shown revoke_asks secret_store_file add_machine rail_devices show_devices
  no_cap_page qr_light new_device j11b_commands` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « app : Réglages > Appareils, dialogue d'appairage, rail Appareils ».

### Task 10 : relecture adverse, bout en bout, notices, `features.md` (seule)

**Files :** Modify `crates/nyris-daemon/tests/link_e2e.rs` (créé par J11a2 T9 : J11b y ajoute ses scénarios) ; Create
`.superpowers/sdd/j11b-security-review.md` ; Modify les
fichiers des corrections, `docs/security-link.md`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test : `link_e2e.rs`,
suite complète.

**Interfaces :**
- Consumes : tout ce qui précède ; `docs/security-link.md` (J11a2 T8).
- Produces : rapport de relecture, corrections, scénario « Livré », sections de `docs/security-link.md`.
- [ ] **Step 1 : relecture adverse** (§8 : relecteur neuf, sans le contexte de l'implémenteur, qui lit le diff,
  `docs/security-link.md` et le §8 de la spec, **pas** ce plan). Mission : appairer sans « Accepter », voler ou rejouer
  une offre, faire accepter une demande à la place d'une autre, détourner une preuve humaine (autres octets, autre
  session, clé de lien), se faire passer pour l'app par un tunnel, dépasser un intermédiaire, garder une session ou un
  tunnel après révocation, annuler une révocation faite par l'hôte, lire un secret (`psk`, clé de machine, URL d'offre)
  dans un journal, la base ou `ps`. Rapport : gravité, chemin, reproduction.
- [ ] **Step 2 : corrections** : chaque constat bloquant → test rouge, correction, test vert ; aucun bloquant ouvert
  avant la fusion ; un risque accepté est écrit dans `docs/security-link.md` (« Risques connus »).
- [ ] **Step 3 : `j11b_end_to_end`** (démons réels A et B, CLI, téléphone de test) :
  - B allume le partage sur `127.0.0.1` (écrit) ; `nyris pair` sur B sous un pseudo-terminal (humain) ; `nyris auth
    login <code>` sur A → même code des deux côtés, « o » sur B ; `nyris --host b project list --json` sur A → projets
    de B ;
  - le téléphone de test s'appaire à B (`mobile`, `control`, clé humaine), « Accepter » par l'app simulée (faux client
    `Desktop`) ; il révoque A avec défi et preuve humaine → la commande suivante de A sort `device_revoked` en moins
    d'une seconde ; « Annuler la révocation » sur B (humain) → A repasse ;
  - un processus de test se déclarant `DESKTOP` ouvre un tunnel de A vers B et demande `pair_decision` → `human_required`.
  - `secrets_never_logged` (§9) : pendant l'appairage du téléphone, journal de B, base de B et `ps` (arguments et
    environnement des processus du test) lus → ni `psk`, ni URL d'offre, ni clé de machine, ni défi.
- [ ] **Step 4 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-cli` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon --test link_e2e -- --test-threads=3` → PASS
  (sinon corriger la tâche en cause, pas le test).
- [ ] **Step 5 :** `docs/security-link.md` : appairage (offre, `psk`, contestation, code à 6 chiffres), révocation et
  son annulation, preuve humaine sur les octets, tunnels et délégation, et la limite dite telle quelle : « le genre
  `desktop` d'un tunnel et la clé humaine déléguée sont des gardes de consentement ». `THIRD_PARTY_NOTICES.md` : Orca
  (MIT, `aa011193`) : forme des preuves par usage (`device-key-proof.ts`), nettoyage des noms
  (`mobile-device-label.ts`), règle « les clients appairés ne créent pas d'offre »
  (`pairing-offer-creator-capability.ts`), verbes `pair` et `auth` ; `qrcode` et sa licence. `docs/features.md` :
  la table des lignes ci-dessus.
- [ ] **Step 6 :** suite complète une fois : build, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3
  --workspace -- --test-threads=3`, clippy du workspace, `cargo fmt --all --check`, porte Windows → verts.
- [ ] **Step 7 :** commit « J11b : relecture adverse, bout en bout, notices, features.md ». **La fusion attend ce
  commit** (§8).

**Vérification manuelle (propriétaire, non faite par les agents) :** Mac AZERTY, `NYRIS_HOME` et `HOME` de test ;
Réglages > Appareils : « Partager cette machine » sur l'adresse Tailscale, `lsof -iTCP -sTCP:LISTEN -P` ne montre
qu'elle ; « Appairer un appareil… » → QR lisible par la caméra d'un téléphone (sur fond clair en thème sombre) ; sur
un second ordinateur, `nyris auth login <code>` : le même code sur les deux écrans, Entrée accepte, Échap refuse sans
question ; `nyris --host <machine> project list` ; « Révoquer » coupe la commande suivante ; VoiceOver lit le code
chiffre par chiffre ; zoom 200 % sans débordement.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| `PairOfferCreate.relay`, route du relais par appareil (accroches de `pairing::register` et `devices::revoke`), course des chemins dans `outbound::open_session`, traces dans `auth status --verbose`, `RemoteHost` 30 et plus | J11c |
| Offre imprimée par `nyris serve` (`pair::offer_loop`) | J11c T3 |
| Notifications arrêtées et effacées à la révocation (accroche `// J11d`), section « Notifications » de Réglages > Appareils | J11d |
| Canal d'appairage côté hôte (`PairNotice`, `pair_decision` avec preuve) servi aux téléphones par `client::pair` de J11a1 ; écrans d'appairage et carte « Nouvel appareil » | J11k1, J11k2, J11l |
| Un `Link` par hôte dans l'app sur `connect_host`, barre de gauche par machine, instantanés (`RemoteHostUpdate.snapshot`) | J11e |
| Pont SSH et WSL comme chemins d'un tunnel (`Hello.bridge`, `BridgeAuth`, R3) | J11f, J11g |
| Genre `peer` par le registre des hôtes (tunnel interne du démon) | J11h |

## Self-review

- **Couverture de la spec** : §5.8 création, contenu, durée → T2 ; poignée `NKpsk0`, `PairRequest` (R38) → T2 ;
  consommation, `pairing_contested` → T2 ; confirmation, code, 2 min → T3, T5 (depuis un appareil) ; fin, notification
  → T3, T9 ; genres d'offre → T2, T6 ; `--pairing-code`, `auth` → T6, T8. §5.9 liste, révoquer, qui, annuler, portée
  figée (aucune requête ne la change), expiration → T4 ; journal → J11a2 (lu en T8, T9). §5.11 → T5 (récapitulatif
  rejoué par `link_human_rules`). §5.12 → T7 (R1, R35, délégation, rebond, fermeture). §5.7 lignes de J11b → T2, T5,
  T7. §5.10 règles des requêtes de J11b (R5) → T1. §5.29 `pair`, `auth`, `--host`, `--pairing-code` → T8. §5.32
  palette, rail, clavier du dialogue → T9. §5.33 dialogue → T9. R12 (`Device` 17–26 remplis) → T4. R32 → T2, T8.
- **Tests du §9 de J11b** : `offer_contested`, `offer_burned_per_source_only` (partie intégrée) (T2) ;
  `link_pair_confirm` (T3) ; `link_revoke_closes`, `revoke_undo` (T4) ;
  `human_challenge_reused_refused`, `human_bytes_mismatch_refused_before_decode`, `link_human_rules` (T5) ;
  `tunnel_passthrough`, `tunnel_delegation`, `tunnel_desktop_kind_by_peer_pid` (T7) ;
  `scope_rule_exhaustive` (T1, lignes de J11b) ; CLI `pair` sans humain, `--host` hors ligne, `--pairing-code` expiré
  (T8) ; App Réglages > Appareils, dialogue (lecture du code, Entrée, Échap), zoom 200 % (T9) ; `secrets_never_logged`
  pendant un appairage (T10). De J11a1 et seulement intégrés ici : `noise_nkpsk0_wrong_psk_fails_first_message` (T2,
  `pair_wrong_psk_counts_failure`), `sas_same_both_sides` (T3, `link_pair_confirm`), `device_label_sanitized` (T3,
  `register_sanitizes_name`), `proof_auth_refused_as_human` (T5, `human_proof_by_link_key_refused`).
- **Types** : `PairOffer`, `PairNotice`, `RemoteHost*`, `TunnelRequest` (T1) repris en T2 à T9 ; `Offers`, `serve_pair`
  (T2) en T3 ; `register`, `Pendings` (T3) en T5 ; `revoke`, `RevokedBy` (T4) en T6, T7 et par J11c, J11d ;
  `Challenges`, `verify` (T5) en T4, T7 ; `machine_key`, `open_session`, `pair_with` (T6) en T7 et par J11c ;
  `Tunnels`, `Connection::over`, `connect_host` (T7) en T8 et par J11e ; `offer_loop` (T8) par J11c.
- **Review Focus** : les six lignes ont leur test dans la tâche propriétaire.
- **Proportion** : messages complets, signatures, ordres de contrôle et assertions ; aucun corps de fonction.
