# J11a1 — Lien chiffré et portées : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j11*.md` et la spec
> `2026-12-28-j11-relay-distant-mobile-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J11 compte treize plans, **J11a1 → J11a2 → (J11b ∥ J11c) → (J11d ∥ J11e) → (J11f ∥ J11i) → (J11g ∥
J11h) → (J11j ∥ J11k) → J11l**, 119 tâches (spec §7). **J11a1** (ce plan, 9 tâches) part de `j3-projets` **après la
fusion des cinq plans J10** (donc de J3 à J10). Il pose :
- les contrats `link.proto` (blocs J11a1 et J11a2), `hosts.proto` (vide, sections J11f à J11l), l'option `(nyris.scope)`,
  la table des numéros de **tout J11** et la migration de **tout J11** ;
- le crate `nyris-link` (Noise `NK` et `NKpsk0` par `snow`, WebSocket, tramage, vecteurs, faux hôte) ;
- les gardes de rejeu, les limites, le refus des navigateurs ;
- la clé d'hôte, la clé de machine, `NYRIS_INSTANCE_ID` ;
- la table des portées de toutes les requêtes de J0 à J11, les interdits de lecture, la parité avec J8 sur le lien,
  le retour automatique de la taille du terminal ;
- l'écoute réseau du démon, fermée par défaut ;
- une relecture adverse (`security-audit`) et `docs/security-link.md`.

**Goal :** à la fin de J11a1, un démon dont le partage est allumé écoute sur des adresses explicites, refuse tout ce
qui n'est pas un appareil connu (navigateurs, jeton local, preuve d'une autre session, appareil révoqué), et classe
chaque requête venue du lien ; testé avec des appareils enregistrés par les tests (l'appairage vient avec J11a2).

**Architecture :**
- **Protocole** : `proto/nyris/scope.proto` (neuf, `package nyris`, l'option), `proto/nyris/v1/link.proto` (neuf,
  sections `// J11a1`, `// J11a2`, `// J11b`, `// J11c`), `proto/nyris/v1/hosts.proto` (neuf, vide, sections `// J11f`,
  `// J11i`, `// J11j`, `// J11k`, `// J11l`), tous importés par `daemon.proto`. Capacité `link.v1` (`CAP_LINK`).
- **Cœur réseau** : crate neuf `crates/nyris-link` (bibliothèque, sans tokio `rt` imposé) : `noise.rs`, `proof.rs`,
  `gate.rs`, `ws.rs`, `stream.rs`, `test_host.rs` (feature `test-host`). Partagé par le démon, la CLI, l'app et, par
  UniFFI (feature `uniffi`, posée par J11d), les deux apps mobiles.
- **Démon** : module neuf `crates/nyris-daemon/src/link/` (`mod.rs`, `keys.rs`, `limits.rs`, `session.rs`, `scope.rs`,
  `paths_guard.rs`, `listen.rs`, `addrs.rs`), `db/link.rs` ; touche `server.rs` (`handshake`, `ConnHandle`, `serve`),
  `terminals/` (retour de taille), `terminals/guard.rs` (J8a), `confirm.rs` (J8a, J10a).
- **Pas d'app ni de CLI dans ce plan** hors des réglages `link.*` lus par le démon : Réglages > Appareils et `nyris
  pair` viennent avec J11a2, `nyris serve` avec J11b.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox 0.10, `prost-reflect` 0.16 (déjà au lock par `protox`,
dépendance de construction seulement), rusqlite 0.44, `ring` 0.17 (déjà au lock par `rustls`), `sha2` 0.11, `hkdf`
(déjà au lock), `zeroize` (déjà au lock). **Crates neufs, nommés par la spec §3 et eux seuls** : `snow` **≥ 0.9.5**
(features par défaut), `tokio-tungstenite` (sans TLS dans ce plan ; J11b ajoute `rustls`). Leur version est relevée à
la tâche 3 et leur licence contrôlée par `cargo tree` (voir Global Constraints).

**Spec :** `docs/superpowers/specs/2026-12-24-j11-relay-distant-mobile-design.md`. Sections utilisées : §1 ; §2
objectif 1, anti-objectifs ; §3 en entier ; §4 « Quelle couche chiffre de bout en bout » ; §5.1 ; §5.2 (clé d'hôte, clé
de machine, `NYRIS_INSTANCE_ID`, table `devices`, noms) ; §5.3 ; §5.4 gardes 1 à 3 ; §5.5 ; §5.6 (lignes avant
authentification, sessions, requêtes) ; §5.9 en entier ; §5.10 « Parité avec J8 sur le lien » ; §5.16 (retour de la
taille à 3 s) ; §5.17 (commandes rapides humaines seulement) ; §5.27 ; §5.28 lignes J11a1/J11a2 et codes ; §5.31
(poignée de main ≤ 50 ms) ; §6 lignes J11a1 ; §7 « J11a1 » ; §8 l. 625, 626, 696 ; §9 décisions 1, 3, 5, 6, 9, 13, 14,
20, 29, 31, 33, 39. Contrôle du constructeur : `.superpowers/sdd/j11-spec-builder-check.md` (questions 1, 3, 9, 11,
13 ; « Protocole cryptographique : ce qui tient » ; « Plans »). Plans amont : `2026-12-24-j8a-socle-cli.md`
(`peer.rs`, `PeerIdentity`, genre effectif, `terminals/guard.rs`, `Confirmations`, `describe`),
`2026-12-24-j8b-commandes.md` (règles 3 et 4 : accès complet, `term_send_refused`, encadré),
`2026-12-24-j9a-socle-fichiers.md` (`FileRef { absolute }`, garde de chemin), `2026-12-24-j10a-socle-orchestration.md`
(`human_gesture`, table des numéros), `2026-12-24-j10c-activite-execution.md` (`ApprovalAnswer`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local
`/Users/e-pluchart/projects/perso/.refs/orca` : `src/shared/remote-runtime/pairing/{device-key-proof,
mobile-pairing-protocol-limits,mobile-device-label,web-origin-security}.ts` (forme des preuves séparées par usage,
limites, nettoyage des noms, refus des origines), `docs/site/content/docs/remote-servers.mdx` (plages admises, écart noté
au §5.5 de la spec), `src/main/runtime` (instance, `ORCA_INSTANCE_ID`). Chaque fichier qui reprend une forme le dit en
tête ; notices en tâche 9. Aucun code GPL lu (Zed, Kitty, Ghostty).

**Écart avec la spec §7 :** aucun dans l'ordre (neuf tâches, une pour une). Trois précisions de contrat :
- `hosts.proto` est créé vide par la tâche 1 (comme `extend.proto` par J8a) : J11f et J11i, parallèles, n'ont pas à se
  disputer sa création.
- La réponse que la spec nomme `PairOffer { url, qr, expires_at }` s'appelle `PairOfferCreated` : `PairOffer` est déjà
  le message du QR (§5.7). Le QR se dessine chez le client depuis l'URL (crate `qrcode`, J11a2) : pas de champ `qr`.
- `TunnelOpened` ne porte pas de `stream_id` : après lui, la connexion locale qui a ouvert le tunnel devient le tunnel
  (voir J11a2 tâche 4) ; le client y refait une poignée de main ordinaire.

## Numéros de tout J11 (table fixe, reprise telle quelle par J11a2 à J11l)

**Bases réelles** (pré-vol J9/J10, commit `1809899` : colonne « Libre après J10 » de J10a, colonne « Libre après J9 »
de J9a pour `Error`, `ProjectSettings`, `ProjectSettingsSet`, qu'aucun plan J10 ne touche). Les symboles restent dans
les plans pour la lecture ; **le nombre fait foi**. La tâche 1 de chaque plan vérifie qu'aucun numéro de son bloc n'est
pris (Step 0).

| Base | Nombre | Ce que c'est | Source |
|---|---|---|---|
| `J11_REQ` | **276** | variante libre du `oneof method` de `Request` (`daemon.proto`) | J10a, « Libre après J10 » |
| `J11_RESP` | **132** | variante libre du `oneof result` de `Response` | idem |
| `J11_EVT` | **39** | variante libre du `oneof kind` d'`Event` | idem |
| `J11_APPCMD` | **27** | variante libre du `oneof kind` d'`AppCommand` (`cli.proto`) | idem |
| `J11_ERR` | **6** | champ libre du message `Error` (`worktree.proto` ; J9a a pris 3–5, J10 n'y touche pas) | J9a, « Libre après J9 » |
| `J11_PS` | **22** | champ libre de `ProjectSettings` (`worktree.proto` ; J9b a pris 20–21) | idem |
| `J11_PSS` | **11** | champ libre de `ProjectSettingsSet` (`worktree.proto` ; J9b a pris 9–10) | idem |
| `J11_MIG` | **0016** | migration suivant `0015_orchestration.sql` | J10a |

Les décalages partent de `+0`. Une case « aucun » n'ajoute rien à ce message.

| Message ou ressource | J11a1 (contrat de `link.v1`) | J11a2 | J11b | J11c | J11d, J11e | J11f | J11g, J11h | J11i | J11j | J11k | J11l | Libre après J11 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `Request` (oneof) | `+0`…`+19` | aucun bloc : sert ceux de J11a1 | `+20`…`+27` | `+28`…`+35` | aucun | `+36`…`+51` | aucun | `+52`…`+71` | `+72`…`+77` | `+78`…`+81` | `+82`…`+93` | `+94` |
| `Response` (oneof) | `+0`…`+11` | aucun bloc | `+12`…`+16` | `+17`…`+19` | aucun | `+20`…`+25` | aucun | `+26`…`+33` | `+34`…`+36` | `+37`…`+39` | `+40`…`+43` | `+44` |
| `Event` (oneof) | `+0`…`+5` | aucun bloc | `+6`…`+7` | `+8` | aucun | `+9`…`+14` | aucun | `+15`…`+19` | `+20`…`+21` | `+22`…`+25` | `+26`…`+27` | `+28` |
| `AppCommand` (`cli.proto`, oneof) | aucun | aucun | aucun | aucun | aucun | `+0`…`+1` | aucun | `+2` | aucun | aucun | aucun | `+3` |
| `Error` (`worktree.proto`, champs) | `+0` `retry_after_ms` | aucun | `+1` `trace_id` | aucun | aucun | `+2` `host_id` | aucun | `+3` `fingerprint`, `+4` réserve | aucun | aucun | aucun | `+5` |
| Migration | `J11_MIG` : `crates/nyris-daemon/migrations/0016_link.sql`, **toutes** les tables de J11 | aucune | aucune | aucune | aucune | aucune | aucune | aucune | aucune | aucune | aucune | `J11_MIG+1` |
| Capacité | `link.v1` (`CAP_LINK`, sert aussi J11a2) | — | `link.relay.v1` (`CAP_LINK_RELAY`) | `notify.v1` (`CAP_NOTIFY`) | — (lues sur chaque hôte) | `hosts.v1` (`CAP_HOSTS`) | — | `ssh.v1` (`CAP_SSH`) | `federation.v1` (`CAP_FEDERATION`) | `load.v1` (`CAP_LOAD`) | `environments.v1` (`CAP_ENVIRONMENTS`) | — |
| `ProjectSettings` (`worktree.proto`, champs) | aucun | aucun | aucun | aucun | aucun | `22`…`23` | aucun | `24`…`25` | `26`…`27` | `28`…`29` | `30`…`31` | `32` |
| `ProjectSettingsSet` (`worktree.proto`, champs) | aucun | aucun | aucun | aucun | aucun | `11`…`12` | aucun | `13`…`14` | `15`…`16` | `17`…`18` | `19`…`20` | `21` |

**La même table en nombres** (fait foi) :

| Message ou ressource | J11a1 | J11b | J11c | J11f | J11i | J11j | J11k | J11l | Libre après J11 |
|---|---|---|---|---|---|---|---|---|---|
| `Request` | 276…295 (292 = champ `human`, hors du `oneof`) | 296…303 | 304…311 | 312…327 | 328…347 | 348…353 | 354…357 | 358…369 | 370 |
| `Response` | 132…143 | 144…148 | 149…151 | 152…157 | 158…165 | 166…168 | 169…171 (169 `DoctorReport`, repris par J11l) | 172…175 | 176 |
| `Event` | 39…44 | 45…46 | 47 | 48…53 | 54…58 | 59…60 | 61…64 | 65…66 | 67 |
| `AppCommand` | — | — | — | 27…28 | 29 | — | — | — | 30 |
| `Error` (champs) | 6 `retry_after_ms` | 7 `trace_id` | — | 8 `host_id` | 9 `fingerprint`, 10 réserve | — | — | — | 11 |
| `ProjectSettings` | — | — | — | 22…23 | 24…25 | 26…27 | 28…29 | 30…31 | 32 |
| `ProjectSettingsSet` | — | — | — | 11…12 | 13…14 | 15…16 | 17…18 | 19…20 | 21 |
| Migration | `0016_link.sql` (toutes les tables de J11) | — | — | — | — | — | — | — | `0017` |

J11a2, J11d, J11e, J11g, J11h : aucun numéro. Noms des cases de J11a1 en nombres : `Request` 276
`link_settings_get` … 291 `remote_host_remove`, 292 `human`, 293–295 réserve ; `Response` 132 `link_settings` … 139
`remote_hosts`, 140–143 réserve ; `Event` 39 `devices_changed`, 40 `pair_pending`, 41 `remote_hosts_changed`, 42
`remote_host_status`, 43–44 réserve. J11b : `Request` 296 `relay_test` … 300 `link_trace_list`, `Response` 144
`relay_status`, 145 `serve_info`, 146 `link_traces`, `Event` 45 `relay_status_changed`. J11c : `Request` 304
`notify_register` … 309 `attention_set`, 310 `notify_resolve`, `Response` 149 `notify_registration`, 150 `notify_target`.

**Détail des blocs connus à l'écriture** (noms de la spec §5.28 ; chaque plan arrête les siens à son contrat, dans son
bloc) :
- **J11a1 (contrat de `link.v1`, servi par J11a1 et J11a2)** : `Request` `+0` `link_settings_get`, `+1`
  `link_settings_set`, `+2` `pair_offer_create`, `+3` `pair_offer_cancel`, `+4` `pair_decision`, `+5` `device_list`,
  `+6` `device_rename`, `+7` `device_revoke`, `+8` `device_unrevoke`, `+9` `link_audit_list`, `+10` `human_challenge`,
  `+11` `host_tunnel_open`, `+12` `remote_host_list`, `+13` `remote_host_add`, `+14` `remote_host_update`, `+15`
  `remote_host_remove`, **`+16` : champ `HumanProof human` du message `Request`, hors du `oneof`** (il partage la
  numérotation du message : il ne peut pas prendre un numéro hors bloc), `+17`…`+19` réserve de `link.v1` ;
  `Response` `+0` `link_settings`, `+1` `pair_offer_created`, `+2` `pair_accepted`, `+3` `devices`, `+4` `link_audit`,
  `+5` `challenge`, `+6` `tunnel_opened`, `+7` `remote_hosts`, `+8`…`+11` réserve ; `Event` `+0` `devices_changed`,
  `+1` `pair_pending`, `+2` `remote_hosts_changed`, `+3` `remote_host_status`, `+4`…`+5` réserve. `PairRequest` ne
  passe pas par `Request` : c'est la première trame du chemin `/v1/pair/<offer_id>` (message de `link.proto`).
- **J11b** : `Request` `+20` `relay_test`, `+21` `serve_status`, `+22` `identity_reset` (et `restore`), `+23`
  `relay_set` (local), `+24` `link_trace_list` ; `Response` `+12` `relay_status`, `+13` `serve_info`, `+14`
  `link_traces` ; `Event` `+6` `relay_status_changed` (réserve). Messages du relais dans `relay.proto` (créé par J11b).
- **J11c** : `Request` `+28` `notify_register`, `+29` `notify_unregister`, `+30` `notify_test`, `+31`
  `notify_settings_set`, `+32` `presence_report`, `+33` `attention_set`, `+34` `notify_resolve` ; `Response` `+17` `notify_registration`, `+18` `notify_target` ;
  `Event` `+8` réserve (`ActivityChanged` de J10c est élargi par des champs, ligne « Messages de J0 à J10 »).
- **J11k / J11l** : `DoctorReport` a **un seul** numéro, `Response` `+37`, posé par J11k et réutilisé par J11l (qui ne
  le redéclare pas).

**Champs ajoutés à des messages existants** (nombres concrets, vérifiés par le Step 0 de la tâche 1 de chaque plan) :

| Message (fichier) | Champs de J11 | Plan |
|---|---|---|
| `ClientKind` (`daemon.proto`, enum, 0–3) | `CLIENT_KIND_PEER = 4` | J11a1 (servi par J11j) |
| `RejectReason` (`daemon.proto`, enum, 0–3) | `REJECT_REASON_DEVICE_UNKNOWN = 4`, `REJECT_REASON_DEVICE_REVOKED = 5`, `REJECT_REASON_PROOF_INVALID = 6`, `REJECT_REASON_RATE_LIMITED = 7` ; 8 libre | J11a1 |
| `Hello` (`daemon.proto`, 1–6) | 7 `Delegation delegation` | J11a1 |
| `HelloAck` (`daemon.proto`, 1–7 avec J8a) | 8 `LinkInfo link` (réservé par la table de J8a) | J11a1 |
| `Device` (`daemon.proto`, 1–6) | 7–19 (J11a1, J11a2) ; 20–24 (J11c, notifications) | J11a1, J11c |
| tout autre message de J0 à J10 (`ActivityEvent` de J10c, `WorkerStart` et `Worker` de J10b, `SkillInstall` de J8c…) | une centaine par plan : J11a1 100–109, J11b 110–119, J11c 120–129 (`ActivityEvent` 120 `snoozed_until`, 121 `settled_at`), J11f 140–149, J11i 150–159, J11j 160–169, J11k 170–179, J11l 180–189 | chacun |
| messages créés par un plan J11 (`link.proto`, `hosts.proto`, `relay.proto`) | le plan créateur prend 1–19 ; un autre plan qui y ajoute un champ prend sa dizaine : J11a2 20–29 (hors de ses propres messages), J11b 30–39, J11c 40–49, J11f 50–59, J11i 60–69, J11j 70–79, J11k 80–89, J11l 90–99 | chacun |

**Fichiers de contrat** : `link.proto` (créé ici ; sections `// J11a1`, `// J11a2`, `// J11b`, `// J11c` à la fin) ;
`hosts.proto` (créé vide ici ; sections `// J11f`, `// J11i`, `// J11j`, `// J11k`, `// J11l`) ; `relay.proto` (créé
par J11b) ; `scope.proto` (créé ici). Les plans mobiles (J11d, J11e, J11g, J11h) ne numérotent rien : ils lisent
`proto/` à une étiquette du dépôt principal ; un manque découvert par une app s'ajoute par un amendement au plan du
dépôt principal qui possède la capacité, dans son bloc, avant l'étiquette suivante.

**Codes d'erreur** (chaînes de `Error.code`, spec §5.28), par plan propriétaire : J11a1 `link_disabled`,
`bind_wildcard_refused`, `public_refused`, `device_unknown`, `device_revoked`, `scope_denied`, `local_only`,
`forbidden_path`, `rate_limited`, `human_required` (le refus des gestes humains aux genres `cli` et `peer`, posé par la
tâche 7) ; J11a2 `pairing_expired`, `pairing_used`, `pairing_refused`, `pairing_burned`, `pairing_contested`,
`pairing_kind_mismatch`, `pairing_suspended`, `human_proof_invalid`, `challenge_expired`, `tunnel_refused`,
`tunnel_depth`, `host_unknown`, `host_offline`, `host_version` ; J11b `relay_unreachable`, `relay_pin_mismatch`,
`relay_admission_refused`, `route_unknown` ; J11c `notify_failed` ; J11i `ssh_*`, `install_*`, `forward_failed`,
`transfer_too_large` ; J11j et suivants : `caps_unavailable`, `env_*`. Réutilisés : `confirmation_required` (sortie 3),
`term_send_refused` (J8), `outside_workspace` (J9), `placement_unsupported` (J10, retiré par J11j).

**Règles de la table** (celles de J8a et J10a) :
- Un plan qui manque de place dans son bloc s'arrête et le signale ; il ne déborde jamais sur le bloc d'un autre.
- Chaque plan écrit ses messages et ses champs dans sa section commentée de `link.proto` ou `hosts.proto`. Les
  `import` s'ajoutent en tête par ordre alphabétique ; deux ajouts identiques se fondent à la fusion.
- Si un plan amont a pris l'un de ces numéros à sa fusion, la tâche 1 du plan renumérote dans son bloc et met à jour
  **cette** table avant tout le reste.
- À la fusion de deux plans parallèles (J11b ∥ J11c, J11f ∥ J11i, J11j ∥ J11k), le second fusionné garde les lignes
  des deux dans `daemon.proto`, `link.proto`, `hosts.proto`, `crates/nyris-cli/src/main.rs` et `commands.rs` (règle de
  J6, spec §7).
- Chaque requête nouvelle porte son option `(nyris.scope)` dans son plan (tâche 6 de ce plan) ; sans elle, le test
  `every_request_has_explicit_scope` échoue.

## Règles du coordinateur (sécurité du lien)

0. **Une connexion du lien n'est jamais locale.** `ConnHandle.link` est posé (`Some`) ; `ConnHandle.peer` vaut
   `PeerIdentity::unknown()` (J8a : fermé) ; aucun `identify` (J8a T4) ne tourne. Le genre effectif d'une connexion du
   lien vient de la table `devices` et de la délégation, jamais du `Hello.client_kind` : appareil `mobile` →
   `Mobile` ; appareil `machine` → `Delegation.client_kind` s'il vaut `Desktop`, `Cli` ou `Peer` (`Mobile` seulement
   avec une `human_key` déléguée, cas téléphone → A → B de J11a2) ; sans délégation → `Cli`. Portée effective : la
   plus petite de `devices.scopes` et de `Delegation.scope` ; `admin` jamais sur le lien. Propriétaire : **tâche 4**.
1. **Rien du lien ne compte comme l'app locale.** `AppRelay::register` (J8a T7) n'enregistre jamais une connexion du
   lien, `Status.app_connected` l'ignore, et le test humain de J8a (`caller_human_possible`) y est faux. Propriétaire :
   **tâche 4**.
2. **Ordre des gardes d'une requête venue du lien** : seau de l'appareil (`rate_limited`) → table des portées
   (`local_only`, `scope_denied`, `human_required`) → interdits de lecture (`forbidden_path`) → gardes de J8 (parité) →
   `dispatch`. Un refus n'exécute rien et s'inscrit au journal d'accès (`link_audit`, J11a2). Propriétaires :
   **tâches 4, 6, 7**.
3. **Gestes humains fermés jusqu'à J11a2.** Dans ce plan, un geste humain venu du lien n'est accordé qu'au genre
   effectif `Desktop` (délégation d'une machine) ; `Mobile` reçoit `human_required` faute de preuve (J11a2 T3 ajoute la
   preuve), `Cli` et `Peer` toujours `human_required`. Les sites de J8b et J10 qui rendent `confirmation_required`
   passent par `confirm::refusal(conn)`, qui rend `human_required` sur le lien. Propriétaire : **tâche 6**.
4. **La saisie d'un humain du lien est humaine.** Pour la garde `input_refused` de J8a (et `agent send`, `ChatRespond`
   de J8b), une connexion du lien de genre `Mobile` ou `Desktop` compte comme humaine ; `Cli` et `Peer` jamais. Sans
   cette règle, le téléphone ne répondrait à aucune permission. Propriétaire : **tâche 7**.

## Carte du parallélisme

Ordre : **(1 → 2 → 3) → (voie A : 4 → 5 ∥ voie B : 6 → 7) → 8 → 9.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2, 3 | `proto/nyris/{scope.proto,v1/{link.proto,hosts.proto,daemon.proto,worktree.proto}}`, `nyris-protocol/{build.rs,src/lib.rs}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{server.rs,db.rs,link/mod.rs,link/scope.rs}`, migration, `tests/db.rs`, `crates/nyris-link/*`, `Cargo.toml` |
| 2 | **A** (session) | 4, 5 | `nyris-link/src/gate.rs`, `nyris-daemon/src/link/{limits.rs,session.rs,keys.rs,mod.rs}`, `server.rs` (`handshake`, `serve`), `db/link.rs`, `nyris-runtime/src/paths.rs`, `nyris-daemon/{Cargo.toml,src/main.rs}` |
| 2 | **B** (portées) | 6, 7 | `proto/nyris/v1/daemon.proto` (options), `nyris-protocol/{build.rs,Cargo.toml}`, `nyris-daemon/src/{link/{scope.rs,paths_guard.rs},confirm.rs,terminals/{mod.rs,guard.rs},files/{guard.rs,mod.rs},chat/*,agents/message.rs}` |
| 3 | seule | 8, puis 9 | `nyris-daemon/src/link/{listen.rs,addrs.rs}`, `server.rs` (bras du lien), `docs/security-link.md`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- La tâche 1 pose `ConnHandle.link` (toujours `None` jusqu'à la tâche 4) et l'appel de `link::scope::admit` dans
  `serve` (sans effet pour `None`) : les voies A et B ne se touchent pas, sauf `server.rs` (A : `handshake` et
  `connection` ; B : rien dans `server.rs` hors des lectrices de `TerminalInput`, tâche 7, qui passe après la tâche 4
  dans l'ordre de fusion). Deux agents lourds au plus ; en série, l'ordre 1 à 9 vaut tel quel.
- La tâche 8 (première écoute réelle) n'a lieu **qu'après** 4, 6 et 7 : refus d'`Origin`, table des portées et
  interdits de lecture existent avant qu'un octet du réseau n'arrive (contrôle du constructeur, « Plans »).

**Fichiers que J11a1 crée :** `proto/nyris/scope.proto`, `proto/nyris/v1/{link.proto,hosts.proto}` ;
`crates/nyris-link/{Cargo.toml,src/{lib.rs,noise.rs,proof.rs,label.rs,gate.rs,ws.rs,stream.rs,test_host.rs},
tests/{vectors.rs,vectors/{nk.json,nkpsk0.json,proof.json}}}` ; `crates/nyris-daemon/src/link/{mod.rs,keys.rs,
limits.rs,session.rs,scope.rs,paths_guard.rs,listen.rs,addrs.rs}`, `crates/nyris-daemon/src/db/link.rs`,
`crates/nyris-daemon/migrations/0016_link.sql`, `crates/nyris-daemon/tests/link.rs` ; `docs/security-link.md`.

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J11a1.

**Protocole et données**
- Numéros : la table ci-dessus (le nombre fait foi). « **Protocole additif**, trois fichiers neufs importés par
  `daemon.proto` : `proto/nyris/v1/link.proto` (appareils, appairage, preuves, tunnels, hôtes connus),
  `proto/nyris/v1/hosts.proto` (SSH, environnements, pression, charge), `proto/nyris/v1/relay.proto` » (ce dernier :
  J11b). « Sans [la capacité], l'app masque les pages et la CLI refuse avec la phrase de J8a (« Ce démon ne gère pas
  <capacité> … »). »
- « Une seule migration pour tout J11, numéro suivant celle de J10 » (`0016`) ; écritures par la `WriteGate`
  (`mutates()` de `server.rs`). « **Aucun secret en base** : clé et secret d'hôte, clé de machine dans
  `<NYRIS_HOME>/link/` (0600) ; `psk` des offres et défis en mémoire. »
- Messages du démon en anglais (convention), textes d'interface en français.

**Cryptographie** (spec §3, §4, §5.3)
- « Noise `NK` (session) et `NKpsk0` (appairage), suite `25519_ChaChaPoly_SHA256`, par `snow`, dans le crate
  `nyris-link` » ; prologue `nyris-link/v1` ; « aucune négociation ; une future v2 n'acceptera jamais v1 en silence ».
- `snow` **≥ 0.9.5** (RUSTSEC-2024-0011), features par défaut.
- Clés d'appareil : « ECDSA P-256 partout ; signatures et vérifications par `ring` (`ECDSA_P256_SHA256_ASN1`) » ; clé
  publique « SEC1 non compressée (`04‖X‖Y`) ».
- Preuve `auth` : signature de `nyris-device-proof/v1\0auth\0<empreinte de la poignée de main>` (`get_handshake_hash`).
- Anti-objectif : « une cryptographie écrite à la main : poignée de main, chiffrement et signatures viennent de crates
  revus (`snow`, `ring`) ».

**Exposition** (spec §5.3, §5.5, §5.6)
- « Le démon n'ouvre aucune écoute réseau tant que « Partager cette machine » (Réglages > Appareils) ou `nyris serve`
  ne l'a pas demandé. » Port 6870 (`link.port`).
- « `0.0.0.0` et `::` sont refusés (`bind_wildcard_refused`), sauf `nyris serve --bind-any` » ; « aucune socket TCP
  sur `127.0.0.1` ou `::1`, sauf `--bind 127.0.0.1` écrit ».
- Plages par écoute : Tailscale `100.64.0.0/10` et `fd7a:115c:a1e0::/48` ; réseau local : « le préfixe privé de son
  interface (RFC 1918, lien local, ULA `fc00::/7`) » ; `::ffff:a.b.c.d` normalisé (`to_canonical`) avant tout test ;
  adresse publique refusée à l'acceptation sauf `--allow-public` ; premier refus de chaque heure journalisé.
- « toute mise à niveau WebSocket qui porte un en-tête `Origin` est refusée (`403`, sans corps) avant la poignée de
  main ; toute autre requête HTTP reçoit `404` sans corps ».
- Limites : 1 Kio par message avant authentification ; 10 s pour poignée de main et `Hello` ; 10 poignées de main par
  minute et par adresse (rafale 5) ; 120 par minute en tout ; 32 sockets non authentifiées ; 8 sessions par appareil,
  64 en tout ; 100 requêtes/s par appareil (rafale 400) puis `rate_limited` (la session reste). « limites fixes dans le
  démon, par des seaux à jetons de quelques lignes, aucun crate ».
- Session : 24 h au plus ; ping WebSocket toutes les 15 s, morte sans réponse à 45 s ; « un `Hello` portant
  `local_token` sur un lien est refusé (`REJECT_REASON_UNSUPPORTED_AUTH`) et compté comme échec ».

**Portées** (spec §5.9, §5.10)
- « la portée se déclare à côté de chaque requête, par une option protobuf `(nyris.scope)` lue par un test de
  génération ; le `match` du démon n'a aucun bras `_` ; une requête d'une capacité nouvelle est `local_only` sur un lien
  tant que sa spec ne la classe pas ». « un appareil distant n'a jamais `admin` ».
- Interdits : « `FileRef { absolute }` […] est refusé à `read` et à `peer` ; pour toute portée, une liste d'interdits
  s'applique après résolution des liens symboliques : `<NYRIS_HOME>/link/`, le fichier du jeton local,
  `<NYRIS_HOME>/ssh/`, `~/.ssh/`, les trousseaux du système, les dossiers d'identifiants des agents ; réponse
  `forbidden_path` ; même règle pour `TextSearch`, `FileSearch` ».
- Parité : « `term_send_refused` pour toute saisie vers un terminal `blocked{permission}` ou tenu par
  `HumanPromptHold` ; les terminaux ouverts par `cli` ou `peer` sont marqués et le test humain y échoue toujours ;
  « Oui » une fois sort avec 3, comme `ApprovalAnswer` ; `agent send` et `ChatSend` vers un agent en accès complet
  portent l'encadré « Contenu non fiable » ; les commandes rapides ne s'écrivent que depuis un genre humain ».

**Dépendances et licences**
- Crates neufs : `snow`, `tokio-tungstenite` (spec §3, « aucune autre entrée ») ; `ring`, `hkdf`, `zeroize` deviennent
  directs (déjà au lock) ; `prost-reflect` en dépendance de construction seulement (déjà au lock par `protox`).
  Version : la dernière publiée au moment de la tâche, écrite dans `[workspace.dependencies]`.
- Contrôle de licence de chaque ajout (forme de J9b) : `nice -n 10 cargo tree -p nyris-link -p nyris-daemon -e normal
  --prefix none --format '{p} {l}' | sort -u` ; chaque licence doit être MIT, Apache-2.0, BSD, ISC, Zlib, Unicode, une
  alternative `OR` qui en contient une, ou un `AND` dont chaque terme est permis (`ring` : « Apache-2.0 AND ISC ») ; un crate GPL, LGPL ou AGPL arrête la tâche. La MPL-2.0 n'est admise que
  pour UniFFI non modifié, en J11d, derrière la feature `uniffi` (jamais liée au démon ni à l'app de bureau).

**Machine et tests**
- Tout processus long sous `nice -n 10` ; `cargo … -j 3` ; tests `-- --test-threads=3` ; au plus deux agents lourds ;
  aucun implémenteur ne lance `nyris-app` ni `Nyris.app` ; aucun processus laissé derrière soi ; `uptime` avant une
  construction neuve.
- Avant tout test du démon : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`. Tests au démon réel avec
  `NYRIS_REQUIRE_DAEMON_TESTS=1` ; attente d'un état réel, jamais de `sleep` fixe ; délais par horloge simulée
  (`tokio::time::pause`).
- Aucune commande réseau hors de la boucle locale : les tests du lien écoutent sur `127.0.0.1:0` ou parlent par
  `tokio::io::duplex`.
- Portes par tâche : `cargo fmt --all` ; `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` ;
  démon touché : `nice -n 10 cargo clippy -j 3 -p nyris-daemon --target x86_64-pc-windows-msvc --all-targets -- -D
  warnings`.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, message en français.
- Aucun code GPL lu ; Orca seulement dans son clone MIT ; jamais `~/Library/Application Support/orca`, `~/.claude`,
  `~/.codex`, `~/.ssh` ni un identifiant : les tests qui visent `~/.ssh` posent un `HOME` temporaire.

## Review Focus

1. **Une page web ouverte sur le portable qui vise le lien** (reliaison DNS vers `100.x.y.z:6870`, iframe en bac à
   sable qui envoie `Origin: null`, page `file://`, requête `GET /` simple) : `403` ou `404` sans corps, avant toute
   poignée de main ni lecture de `Hello`. → tâche 4 (`origin_refused_403`, `origin_null_refused`, `plain_http_404`).
2. **Un agent d'une autre machine qui se donne raison par `--host`** : `TerminalInput "y\r"` vers un terminal
   `blocked{permission}` ou tenu, « Oui » à une carte de chat, `ApprovalAnswer { allow: true }`, accès complet avec
   `--yes` : `term_send_refused` ou `human_required`, rien d'exécuté ; le même geste ordinaire depuis un `Mobile`
   passe. → tâche 7 (`link_j8_parity`, `mobile_input_is_human`), tâche 6 (`human_gestures_closed_on_link`).
3. **Un dépôt piégé qui mène aux secrets** : lien symbolique `docs/k → ~/.ssh/id_ed25519`, `→ <NYRIS_HOME>/link/host.key`,
   `→` le jeton local, lu par un appareil `read` en chemin d'espace, en chemin absolu, par `TextSearch` et `FileSearch` :
   `forbidden_path` partout ; un fichier ordinaire du même dépôt se lit. → tâche 7 (`link_read_secrets`).
4. **Adresses trompeuses** : `::ffff:8.8.8.8` sur la socket Tailscale, `100.64.1.2` (CGNAT d'un voisin) sur la socket
   du réseau local, une IPv6 publique du même préfixe que l'interface, l'adresse Tailscale qui disparaît puis revient :
   refusées, ou écoute relâchée puis reliée. → tâche 8 (`mapped_v4_normalized`, `lan_socket_prefix_only`,
   `public_same_prefix_refused`, `address_disappears_released`).
5. **Une session qui survit à ce qui devait la tuer** : ligne `devices` révoquée pendant un flux de terminal, socket à
   moitié ouverte (le téléphone passe en 4G sans fermer), session de plus de 24 h, message de transport dupliqué :
   fermée en ≤ 1 s, à 45 s, à 24 h, aussitôt. → tâches 3 et 4 (`revoked_row_closes_sessions`, `dead_at_45s`,
   `session_max_24h`, `duplicate_transport_message_closes`).

---

### Task 1 : contrat `link.proto` (blocs J11a1 et J11a2), `hosts.proto` vide, option `(nyris.scope)`, capacité, client (seule)

**Files :** Create `proto/nyris/scope.proto`, `proto/nyris/v1/link.proto`, `proto/nyris/v1/hosts.proto`,
`crates/nyris-daemon/src/link/{mod.rs,scope.rs}` (crochet seul) ; Modify `proto/nyris/v1/{daemon.proto,worktree.proto}`,
`crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/{server.rs,lib.rs}` ; Test : `#[cfg(test)]` de `nyris-protocol/src/lib.rs`, `client.rs`,
`server.rs`.

**Interfaces :**
- Consumes : `Error` (`worktree.proto`, 1–5), `require` du client (J5a), `ClientCaps::from_hello`, `CAPABILITIES`,
  `dispatch`, `mutates`, `ConnHandle` (`server.rs`), `DeviceScope`, `Device`, `ClientKind`, `RejectReason`
  (`daemon.proto`).
- Produces :
  - `scope.proto` : `syntax = "proto3"; package nyris; import "google/protobuf/descriptor.proto";` ; `enum Scope {
    SCOPE_UNSPECIFIED = 0; SCOPE_READ = 1; SCOPE_CONTROL = 2; SCOPE_CONTROL_HUMAN_KIND = 3; SCOPE_HUMAN_GESTURE = 4;
    SCOPE_LOCAL_ONLY = 5; }` ; `extend google.protobuf.FieldOptions { Scope scope = 51100; bool peer = 51101; }`
    (`peer` : requête permise à un démon pair, en plus des lectures ; spec §5.9 « Portée `peer` »). S'écrit
    `[(nyris.scope) = SCOPE_READ]` sur un champ du `oneof method`.
  - `link.proto` (`package nyris.v1` ; `import "nyris/v1/worktree.proto";` pour `Error` ; en-tête : capacité `link.v1`,
    crédit Orca, règle des blocs de la table) :
    - section `// J11a1` : `enum DeviceKind { DEVICE_KIND_UNSPECIFIED = 0; DEVICE_KIND_MOBILE = 1; DEVICE_KIND_MACHINE
      = 2; }` ; `LinkInfo { string device_id = 1; DeviceKind kind = 2; DeviceScope scope = 3; string host_name = 4;
      string os = 5; ClientKind client_kind = 6; }` (genre et portée **effectifs**) ; `Delegation { ClientKind
      client_kind = 1; DeviceScope scope = 2; string origin_label = 3; bytes human_key = 4; uint32 depth = 5; }` ;
      `HumanProof { bytes challenge = 1; bytes signature = 2; bytes request_bytes = 3; }` (`request_bytes` = les
      octets exacts d'un `Request` sans `id` ni `human`, que le démon hache **avant** de les décoder ; servi par J11a2
      T3) ; `enum AddrKind { ADDR_KIND_UNSPECIFIED = 0; ADDR_KIND_TAILSCALE = 1; ADDR_KIND_LAN = 2;
      ADDR_KIND_PRIVATE_CGNAT = 3; ADDR_KIND_LOOPBACK = 4; ADDR_KIND_PUBLIC = 5; ADDR_KIND_ANY = 6; }` ; `BindAddr {
      string ip = 1; AddrKind kind = 2; }` ; `BoundAddr { string ip = 1; AddrKind kind = 2; bool listening = 3;
      string error = 4; string iface = 5; }` ; `LinkSettingsGet {}` ; `LinkSettingsSet { bool enabled = 1; repeated
      BindAddr binds = 2; uint32 port = 3; bool allow_public = 4; bool bind_any = 5; }` ; `LinkSettings { bool enabled
      = 1; repeated BindAddr binds = 2; uint32 port = 3; bool allow_public = 4; bool bind_any = 5; repeated BoundAddr
      bound = 6; repeated BindAddr candidates = 7; }` (`candidates` : adresses des interfaces, Tailscale d'abord).
    - section `// J11a2` (posée ici, servie par J11a2) : `enum RouteKind { ROUTE_KIND_UNSPECIFIED = 0; ROUTE_DIRECT =
      1; ROUTE_RELAY = 2; }` ; `Route { RouteKind kind = 1; string address = 2; AddrKind addr_kind = 3; }` (J11b
      ajoute 30–39 : URL, clé épinglée, `route_id`) ; `PairOffer { uint32 version = 1; string host_id = 2; bytes
      host_static = 3; bytes offer_id = 4; bytes psk = 5; repeated Route routes = 6; string host_name = 7; string os =
      8; DeviceKind kind = 9; DeviceScope scope = 10; int64 expires_at_ms = 11; }` (le QR, `version = 1`) ;
      `PairOfferCreate { DeviceKind kind = 1; DeviceScope scope = 2; repeated string addresses = 3; bool relay = 4; }`
      ; `PairOfferCreated { string url = 1; int64 expires_at_ms = 2; string offer_id = 3; }` ; `PairOfferCancel {
      string offer_id = 1; }` ; `PairRequest { DeviceKind kind = 1; string name = 2; bytes public_key = 3; bytes
      human_key = 4; string key_hw = 5; bytes proof = 6; bytes human_proof = 7; string os = 8; }` ; `PairPending {
      string pending_id = 1; string sas = 2; string label = 3; DeviceKind kind = 4; DeviceScope scope = 5; string
      key_hw = 6; string os = 7; string offer_id = 8; }` ; `PairDecision { string pending_id = 1; bool accept = 2; }`
      ; `PairAccepted { string device_id = 1; string host_name = 2; repeated Route routes = 3; string host_id = 4;
      string os = 5; }` ; `PairResult { oneof result { PairAccepted accepted = 1; Error refused = 2; } string sas = 3;
      }` ; `DeviceList { bool include_revoked = 1; }` ; `Devices { repeated Device devices = 1; }` ; `DeviceRename {
      string device_id = 1; string name = 2; }` ; `DeviceRevoke { string device_id = 1; }` ; `DeviceUnrevoke { string
      device_id = 1; }` ; `DevicesChanged {}` ; `LinkAuditList { string device_id = 1; uint32 limit = 2; int64
      before_ms = 3; }` ; `LinkAuditRow { int64 id = 1; string device_id = 2; string device_name = 3; string method =
      4; string target = 5; string outcome = 6; int64 at_ms = 7; }` ; `LinkAudit { repeated LinkAuditRow rows = 1; }`
      ; `HumanChallenge { bytes request_bytes = 1; }` ; `Challenge { bytes challenge = 1; string summary = 2; int64
      expires_at_ms = 3; }` ; `HostTunnelOpen { string host_id = 1; ClientKind client_kind = 2; }` ; `TunnelOpened {
      string host_id = 1; string path = 2; }` (`direct`, `relay`, `ssh`) ; `enum RemoteHostKind {
      REMOTE_HOST_KIND_UNSPECIFIED = 0; REMOTE_HOST_PAIRED = 1; REMOTE_HOST_SSH = 2; REMOTE_HOST_ENVIRONMENT = 3; }` ;
      `enum RemoteHostState { REMOTE_HOST_STATE_UNSPECIFIED = 0; REMOTE_HOST_OFFLINE = 1; REMOTE_HOST_CONNECTING = 2;
      REMOTE_HOST_CONNECTED = 3; REMOTE_HOST_TOO_OLD = 4; REMOTE_HOST_PAIRING = 5; }` ; `RemoteHost { string host_id =
      1; string name = 2; string nickname = 3; RemoteHostKind kind = 4; repeated Route routes = 5; uint32 accent = 6;
      bool reconnect_on_launch = 7; bool app_control = 8; RemoteHostState state = 9; int64 last_connected_at_ms = 10;
      string os = 11; string device_id = 12; string path = 13; }` ; `RemoteHostList {}` ; `RemoteHosts { repeated
      RemoteHost hosts = 1; }` ; `RemoteHostAdd { string offer_url = 1; string nickname = 2; }` ; `RemoteHostUpdate {
      string host_id = 1; optional string nickname = 2; repeated Route routes = 3; optional bool reconnect_on_launch =
      4; optional uint32 accent = 5; }` ; `RemoteHostRemove { string host_id = 1; bool revoke_remote = 2; }` ;
      `RemoteHostsChanged {}` ; `RemoteHostStatus { string host_id = 1; RemoteHostState state = 2; string sas = 3;
      string error = 4; string path = 5; string trace_id = 6; }`.
    - sections `// J11b`, `// J11c` vides.
  - `hosts.proto` : `syntax`, `package nyris.v1;`, en-tête (capacités `hosts.v1`, `ssh.v1`, `federation.v1`, `load.v1`,
    `environments.v1`, règle des blocs), cinq sections vides `// J11f`, `// J11i`, `// J11j`, `// J11k`, `// J11l`,
    aucun message ni `import`.
  - `daemon.proto` : `import "nyris/scope.proto"; import "nyris/v1/hosts.proto"; import "nyris/v1/link.proto";` ;
    variantes 276–291 (`Request`), 132–139 (`Response`), 39–42 (`Event`) aux noms de la table, chacune avec son option
    (tâche 6 pour la valeur ; ici `SCOPE_LOCAL_ONLY` partout sauf `device_list`, `link_audit_list`, `remote_host_list`
    en `SCOPE_CONTROL`, `pair_decision` et `device_revoke` en `SCOPE_HUMAN_GESTURE`, `human_challenge` et `host_tunnel_open` en `SCOPE_CONTROL_HUMAN_KIND`) ; `Request` gagne
    `HumanProof human = 292;` **hors du `oneof`** ; `ClientKind` `CLIENT_KIND_PEER = 4` ; `RejectReason` 4–7 ;
    `Hello.delegation = 7` ; `HelloAck.link = 8` ; `Device { … DeviceKind kind = 7; bytes human_key = 8; string key_hw
    = 9; optional int64 last_seen_at_ms = 10; string paired_via = 11; string revoked_by = 12; bool app_control = 13;
    uint32 sessions = 14; string last_path = 15; }` ; le commentaire « Ed25519 » de `Device.public_key` devient « clé de
    lien P-256, SEC1 non compressée (65 octets) ».
  - `worktree.proto` : `Error.retry_after_ms = 6` (`uint32`, 0 = absent).
  - `build.rs` : compile `nyris/scope.proto`, `link.proto`, `hosts.proto`. `lib.rs` : `pub const CAP_LINK: &str =
    "link.v1";`.
  - `client.rs` : une méthode par requête du bloc, nom en snake_case (`link_settings_get(&self) ->
    Result<v1::LinkSettings, ClientError>`, `link_settings_set(&self, req: v1::LinkSettingsSet) ->
    Result<v1::LinkSettings, ClientError>`, `pair_offer_create(&self, req) -> Result<v1::PairOfferCreated, _>`,
    `pair_offer_cancel`, `pair_decision`, `device_list(&self, include_revoked: bool) -> Result<v1::Devices, _>`,
    `device_rename`, `device_revoke(&self, id: &str) -> Result<(), _>`, `device_unrevoke`, `link_audit_list`,
    `human_challenge(&self, request_bytes: Vec<u8>) -> Result<v1::Challenge, _>`, `remote_host_list`,
    `remote_host_add`, `remote_host_update`, `remote_host_remove`), chacune `require(CAP_LINK)` (`unsupported` local
    sinon, rien envoyé). `host_tunnel_open` n'est pas une méthode de `Connection` : J11a2 T4 l'expose en fonction de
    connexion (la connexion devient un tunnel).
  - `server.rs` : `CAPABILITIES` gagne `CAP_LINK` ; `ConnHandle.link: Option<Arc<link::LinkSession>>` (toujours
    `None` ici) ; dans `serve`, avant `handle` et avant `Terminals::input` / `resize`, `link::scope::admit(&state,
    &conn, &method)` (crochet : `Ok` quand `conn.link` est `None` ; `local_only` sinon, sauf `GetStatus`) ; bras du bloc
    qui rendent `unsupported` (« not yet ») jusqu'à la tâche 8 et J11a2 ; `mutates()` gagne `LinkSettingsSet`,
    `PairOfferCreate`, `PairOfferCancel`, `PairDecision`, `DeviceRename`, `DeviceRevoke`, `DeviceUnrevoke`,
    `RemoteHostAdd`, `RemoteHostUpdate`, `RemoteHostRemove`.
  - `link/mod.rs` : `pub(crate) struct LinkSession` (champs posés en tâche 4 ; ici `device_id: String` seul).
- [ ] **Step 0 : numéros libres.** `grep -n` de chaque numéro J11a1 dans `daemon.proto` (`Request` 276–295,
  `Response` 132–143, `Event` 39–44, `ClientKind` 4, `RejectReason` 4–7, `Hello` 7, `HelloAck` 8, `Device` 7–15) et
  `worktree.proto` (`Error` 6) → aucun pris ; un numéro pris arrête la tâche (pré-vol à refaire). Vérifier que `protox`
  résout `google/protobuf/descriptor.proto` sans fichier ajouté (protox embarque les types connus) ; sinon s'arrêter et
  le signaler.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `link_messages_roundtrip` (`PairOffer` à deux routes et `psk` de 32 octets ; `Hello` avec
    `delegation { client_kind: DESKTOP, scope: CONTROL, human_key: [4;65] }` ; `Request { human: { challenge: [1;32],
    signature: [2;70], request_bytes: [3;10] } }` → décodés à l'identique) ; `device_without_j11_fields_reads` (un
    `Device` de J0 encodé → `kind == UNSPECIFIED`, `human_key` vide) ; `scope_option_present` (le pool de descripteurs
    de `protox` connaît l'extension `nyris.scope` sur `FieldOptions`) ; `pair_offer_fits_qr` (offre complète, deux
    routes directes de 21 caractères, nom de 64 caractères → encodée en moins de 400 octets).
  - `client.rs` : `link_methods_need_cap` (faux démon sans la capacité → `unsupported`, aucune trame reçue).
  - `server.rs` : `hello_ack_announces_link` ; `link_hook_passes_local` (connexion locale → `admit` rend `Ok` pour
    `Shutdown`) ; `link_writes_go_through_gate` (`mutates` vrai pour `DeviceRevoke`, faux pour `DeviceList`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  link_ device_without scope_option pair_offer_fits hello_ack_announces` → FAIL.
- [ ] **Step 3 :** écrire les protos, la constante, les méthodes, le crochet et les bras.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace et clippy Windows du démon.
- [ ] **Step 5 :** commit « protocole : link.proto, hosts.proto, option nyris.scope, capacité link.v1 ».

### Task 2 : migration de J11 (toutes les tables) (seule)

**Files :** Create `crates/nyris-daemon/migrations/0016_link.sql` ; Modify `crates/nyris-daemon/src/db.rs`
(`MIGRATIONS` gagne `(16, include_str!("../migrations/0016_link.sql"))`) ; Test : `crates/nyris-daemon/tests/db.rs`.

**Interfaces :**
- Consumes : `devices` (J0), `projects`, `workspaces` (J3a), `terminals` (J2a, `agent_marked` de J8a),
  `orch_dispatches`, `activity_events` (J10a) ; `PRAGMA foreign_keys = ON`.
- Produces (spec §5.27 ; dates en millisecondes Unix) :
  - `devices` : `ADD COLUMN kind TEXT NOT NULL DEFAULT 'mobile' CHECK (kind IN ('mobile','machine'))`, `human_key
    BLOB`, `key_hw TEXT NOT NULL DEFAULT ''`, `last_seen_at_ms INTEGER`, `paired_via TEXT NOT NULL DEFAULT ''`,
    `app_control INTEGER NOT NULL DEFAULT 0`, `notify_kind TEXT CHECK (notify_kind IN ('unifiedpush','ntfy'))`,
    `notify_endpoint TEXT`, `notify_presence TEXT NOT NULL DEFAULT 'away' CHECK (notify_presence IN
    ('always','away','never'))`, `notify_hosts TEXT NOT NULL DEFAULT '[]'`, `last_notify_counter INTEGER NOT NULL
    DEFAULT 0`, `revoked_by TEXT`, `last_path TEXT` (`revoked_by` : `host`, `device:<id>`, `instance`, `expiry`) ;
  - `link_audit (id INTEGER PRIMARY KEY, device_id TEXT NOT NULL REFERENCES devices(id), method TEXT NOT NULL, target
    TEXT, outcome TEXT NOT NULL, at_ms INTEGER NOT NULL)` + index `(at_ms)`, `(device_id, at_ms)` ;
  - `ssh_targets (id TEXT PRIMARY KEY, alias TEXT NOT NULL, destination TEXT NOT NULL, from_config INTEGER NOT NULL
    DEFAULT 0, removed_from_config INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL)` ;
  - `environments (id TEXT PRIMARY KEY, workspace_id TEXT REFERENCES workspaces(id) ON DELETE SET NULL, project_id
    TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE, recipe TEXT NOT NULL, recipe_hash TEXT NOT NULL, state
    TEXT NOT NULL CHECK (state IN ('provisioning','ready','suspended','failed')), connect TEXT, host_id TEXT, last_error
    TEXT, created_at INTEGER NOT NULL, suspended_at INTEGER)` ;
  - `remote_hosts (host_id TEXT PRIMARY KEY, name TEXT NOT NULL, nickname TEXT, kind TEXT NOT NULL CHECK (kind IN
    ('paired','ssh','environment')), host_static_pub BLOB, routes TEXT NOT NULL DEFAULT '[]', device_id TEXT, os TEXT
    NOT NULL DEFAULT '', accent INTEGER NOT NULL DEFAULT 0, reconnect_on_launch INTEGER NOT NULL DEFAULT 1,
    app_control INTEGER NOT NULL DEFAULT 0, snapshot TEXT CHECK (snapshot IS NULL OR length(snapshot) <= 1048576),
    last_connected_at INTEGER, removed_at INTEGER, ssh_target_id TEXT REFERENCES ssh_targets(id) ON DELETE SET NULL,
    environment_id TEXT REFERENCES environments(id) ON DELETE SET NULL)` (`device_id` : l'identifiant que **l'hôte
    distant** a donné à cette machine ; `accent` : indice 0–7 des teintes de `NyrisTokens`) ;
  - `managed_servers (host_id TEXT PRIMARY KEY REFERENCES remote_hosts(host_id) ON DELETE CASCADE, version TEXT NOT
    NULL, previous_version TEXT, state TEXT NOT NULL, platform TEXT NOT NULL, installed_at INTEGER NOT NULL, last_error
    TEXT)` ;
  - `quick_commands (id TEXT PRIMARY KEY, project_id TEXT REFERENCES projects(id) ON DELETE CASCADE, kind TEXT NOT
    NULL CHECK (kind IN ('terminal','agent')), title TEXT NOT NULL, body TEXT NOT NULL, agent TEXT, submit INTEGER NOT
    NULL DEFAULT 1, sort INTEGER NOT NULL, updated_at INTEGER NOT NULL)` ;
  - `client_ops (device_id TEXT NOT NULL, op_id TEXT NOT NULL, result TEXT NOT NULL, created_at INTEGER NOT NULL,
    PRIMARY KEY (device_id, op_id))` — écart avec la spec (`op_id` seul) : deux appareils ne se volent pas un reçu ;
  - `orch_dispatches` : `ADD COLUMN host_id TEXT`, `ADD COLUMN coordinator_host TEXT` ;
  - `activity_events` : `ADD COLUMN snoozed_until INTEGER`, `ADD COLUMN settled_at INTEGER` ;
  - `terminals` : `ADD COLUMN opened_by TEXT` (`<device_id>:<genre>` pour un terminal ouvert par le lien, `NULL` en
    local ; ajout de ce plan, pour la règle `peer` de la tâche 6).
  - **Amendement (pré-vol J11, C4)** : `devices` : `ADD COLUMN notify_detailed INTEGER NOT NULL DEFAULT 0` (J11c) ; `managed_servers`
    gagne `joined_existing INTEGER NOT NULL DEFAULT 0` après `last_error` (J11i T6, T7 : un démon rejoint refuse mise à
    jour, retour, réparation, oubli avec désinstallation) ; `remote_hosts` gagne `snapshot_at_ms INTEGER` après
    `snapshot` (J11f T3) ; `migration_j11_tables` attend ces colonnes.
  - Aucune ligne de `daemon_settings` : les clés `link.*`, `relay.*`, `notify.*`, `machine.name`, `terminal.linux.*`,
    `agents.hibernateAfterHours` sont lues par leur plan, absentes = défaut.
- [ ] **Step 1 : tests rouges** (`tests/db.rs`) : `migration_j11_tables` (`PRAGMA table_info` de chaque table neuve →
  colonnes exactement celles ci-dessus, dans l'ordre ; colonnes ajoutées présentes et à leur défaut pour une ligne
  d'avant) ; `migration_from_j10_upgrades` (base à la version 15 avec un appareil, un terminal, une affectation et une
  ligne d'activité → ouverte → version 16, lignes intactes, `devices.kind = 'mobile'`) ; `device_checks` (`kind =
  'tablet'` → refusé ; `notify_presence = 'x'` → refusé) ; `snapshot_capped` (1 048 577 octets → refusé) ;
  `client_ops_per_device` (même `op_id` pour deux appareils → deux lignes ; deux fois pour le même → erreur de
  contrainte).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon --test db -- --test-threads=3` → FAIL.
- [ ] **Step 3 :** écrire la migration (tables référencées avant celles qui les référencent), l'enregistrer.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « démon : migration 0016 de J11, toutes les tables ».

### Task 3 : crate `nyris-link` — Noise, preuves, WebSocket, flux, vecteurs, faux hôte (seule)

**Files :** Create `crates/nyris-link/Cargo.toml`, `crates/nyris-link/src/{lib.rs,noise.rs,proof.rs,label.rs,ws.rs,
stream.rs,test_host.rs}`, `crates/nyris-link/tests/{vectors.rs,vectors/nk.json,vectors/nkpsk0.json,vectors/proof.json}` ;
Modify `Cargo.toml` (workspace : membre par `crates/*`, `[workspace.dependencies]` gagne `nyris-link`, `snow`,
`tokio-tungstenite`, `ring`, `zeroize`, `hkdf`) ; Test : `#[cfg(test)]` de chaque module, `tests/vectors.rs`.

**Interfaces :**
- Consumes : `nyris_protocol::{v1, read_frame, write_frame, MAX_FRAME_LEN}` ; `endpoint::Stream` (J1, pour que le
  flux rendu s'emboîte dans `server::connection`).
- Produces (`nyris-link`, licence MIT ; dépendances : `nyris-protocol`, `prost`, `snow`, `tokio` (`io-util`, `net`,
  `time`, `sync`, `macros`, `rt`), `tokio-tungstenite` (sans TLS), `futures-util` (déjà au lock par
  `tokio-tungstenite`), `ring`, `sha2`, `zeroize`, `thiserror` ; feature `test-host`) :
  - `lib.rs` : `pub enum LinkError { Noise(String), Ws(String), Io(io::Error), Closed, TooLarge, Protocol(&'static
    str) }` (`thiserror`) ; ré-exports des modules.
  - `noise.rs` :
    - `pub const PROLOGUE: &[u8] = b"nyris-link/v1";` `pub const NK: &str = "Noise_NK_25519_ChaChaPoly_SHA256";`
      `pub const NKPSK0: &str = "Noise_NKpsk0_25519_ChaChaPoly_SHA256";` `pub const MAX_NOISE_MSG: usize = 65_535;`
      `pub const MAX_PLAIN: usize = MAX_NOISE_MSG - 16;`
    - `pub struct HostKeypair { pub private: Zeroizing<[u8; 32]>, pub public: [u8; 32] }` ;
      `pub fn generate_host_keypair() -> HostKeypair` (`snow::Builder::generate_keypair`).
    - `pub enum Pattern<'a> { Session, Pair { psk: &'a [u8; 32] } }`.
    - `pub fn initiator(p: &Pattern, host_static: &[u8; 32]) -> Result<snow::HandshakeState, LinkError>` ;
      `pub fn responder(p: &Pattern, host: &HostKeypair) -> Result<snow::HandshakeState, LinkError>` (prologue
      toujours ; `psk(0, …)` pour `Pair`) ; versions `#[doc(hidden)] …_with_ephemeral(…, eph: &[u8; 32])` pour les
      vecteurs (`fixed_ephemeral_key_for_testing_only`), jamais appelées hors des tests.
    - `pub struct Established { pub transport: snow::TransportState, pub handshake_hash: [u8; 32] }`.
    - `pub async fn client_handshake<S>(ws: &mut WebSocketStream<S>, hs: HandshakeState) -> Result<Established,
      LinkError>` : message 1 (charge vide), lit message 2 (charge vide exigée), `get_handshake_hash` **avant**
      `into_transport_mode`. `pub async fn server_handshake<S>(ws, hs, max_msg: usize) -> Result<Established,
      LinkError>` : message 1 de plus de `max_msg` octets ou charge non vide → `Protocol("message 1")` ; un message
      non binaire → `Protocol("binary only")`.
  - `proof.rs` (en-tête : forme d'Orca `device-key-proof.ts`) :
    - `pub enum Usage { Auth, Register }` ;
    - `pub fn proof_message(usage: Usage, handshake_hash: &[u8; 32]) -> Vec<u8>` = `b"nyris-device-proof/v1\0"` ‖
      `auth`/`register` ‖ `\0` ‖ empreinte ;
    - `pub fn human_message(host_id: &str, device_id: &str, challenge: &[u8; 32], request_digest: &[u8; 32]) ->
      Vec<u8>` = `nyris-device-proof/v1\0human\0<host_id>\0<device_id>\0<challenge>\0<sha256(request_bytes)>` ;
    - `pub fn verify_p256(public_sec1: &[u8], msg: &[u8], der_sig: &[u8]) -> bool` (`ring`
      `ECDSA_P256_SHA256_ASN1` ; clé de 65 octets commençant par `0x04`, sinon faux) ;
    - `pub fn spki_to_sec1(der: &[u8]) -> Option<[u8; 65]>` : préfixe DER fixe du SubjectPublicKeyInfo P-256
      (`3059301306072a8648ce3d020106082a8648ce3d030107034200`) suivi de 65 octets, sinon `None` ;
    - `pub struct MachineKey` (`ring::signature::EcdsaKeyPair`, `ECDSA_P256_SHA256_ASN1_SIGNING`) :
      `generate_pkcs8() -> Zeroizing<Vec<u8>>`, `from_pkcs8(&[u8]) -> Result<MachineKey, LinkError>`, `public_sec1(&self)
      -> [u8; 65]`, `sign(&self, msg: &[u8]) -> Vec<u8>` (DER).
  - `label.rs` (en-tête : règle d'Orca `mobile-device-label.ts`) : `pub fn sanitize_label(s: &str) -> String` :
    retire les caractères de contrôle (`char::is_control`), de format (U+00AD, U+0600–0605, U+061C, U+06DD, U+070F,
    U+180E, U+200B–200F, U+202A–202E, U+2060–2064, U+2066–206F, U+FEFF, U+FFF9–FFFB, U+E0001, U+E0020–E007F) et les
    séparateurs U+2028, U+2029 ; réduit les blancs à une espace ; rogne ; coupe à 64 caractères ; vide → « Appareil ».
  - `ws.rs` : `pub const PATH_LINK: &str = "/v1/link";` `pub fn pair_path(offer_id: &[u8; 16]) -> String`
    (`/v1/pair/<32 hex>`) ; `pub fn ws_config() -> WebSocketConfig` (message et trame de `MAX_NOISE_MSG + 64` au plus)
    ; `pub async fn connect(addr: &str, path: &str) -> Result<WebSocketStream<TcpStream>, LinkError>` (`ws://`, aucun
    en-tête `Origin`, délai 10 s).
  - `stream.rs` : `pub struct PumpLimits { pub pre_auth_max: usize /* 1024 */, pub ping_every: Duration /* 15 s */,
    pub dead_after: Duration /* 45 s */, pub max_age: Duration /* 24 h */ }` ; `pub fn pump<S>(ws:
    WebSocketStream<S>, transport: TransportState, limits: PumpLimits) -> (Piped, PumpHandle)` : une tâche qui relie un
    `tokio::io::duplex` (256 Kio) au WebSocket ; écriture → découpée en messages de `MAX_PLAIN` au plus, chiffrés ;
    lecture → chaque message binaire déchiffré, recopié ; un échec de déchiffrement (dont un message dupliqué ou
    réordonné : le compteur de Noise avance), un message texte, un message de plus de `pre_auth_max` tant que
    `PumpHandle::authenticated()` n'a pas été appelé, l'âge maximal ou l'absence de tout message et de tout `Pong`
    pendant `dead_after` ferment les deux côtés. `Piped` est l'autre bout du duplex (`AsyncRead + AsyncWrite + Unpin +
    Send` : il implémente `endpoint::Stream`). `PumpHandle { authenticated(&self), close(&self), closed(&self) -> impl
    Future }`.
  - `test_host.rs` (feature `test-host`) : `pub struct Golden(pub Vec<GoldenStep>)` ; `pub enum GoldenStep {
    ClientSends(Vec<u8>), HostSends(Vec<u8>) }` (trames du protocole encodées, lues depuis un JSON `[{"c2s":
    "<base64>"}, {"s2c": "<base64>"}]`) ; `pub struct TestHost { pub addr: SocketAddr, pub host_static: [u8; 32], pub
    host_id: String }` ; `pub async fn TestHost::start(devices: Vec<(String, [u8; 65])>, golden: Golden) -> TestHost`
    (écoute `127.0.0.1:0`, `/v1/link`, NK, vérifie la preuve `auth` d'un appareil de la liste, rend `HelloAck` avec
    `link`, puis rejoue : une trame reçue est comparée au pas `c2s` attendu, `Request.id` ignoré, et les `s2c` qui
    suivent partent avec l'`id` reçu) ; `pub struct Recorder` (enveloppe un flux et écrit un `Golden`). Sert aux tests
    de contrat des apps (J11d, J11e) et à J11a2 T6.
- [ ] **Step 0 :** `uptime` ; ajouter les dépendances à leur dernière version publiée (`snow` ≥ 0.9.5) ; première
  construction seule ; contrôle de licence (Global Constraints) ; le rapport de tâche note les versions retenues.
- [ ] **Step 1 : tests rouges** :
  - `noise.rs` : `nk_roundtrip` (initiateur et répondeur par un duplex, `handshake_hash` égal des deux côtés, un message
    de transport dans chaque sens) ; `nkpsk0_wrong_psk_fails_first_message` (le répondeur échoue en lisant le message 1)
    ; `message1_payload_must_be_empty` ; `prologue_binds` (prologue différent d'un côté → échec au message 2) ;
    `transport_duplicate_fails` (le même chiffré lu deux fois → erreur) ; `transport_reordered_fails`.
  - `proof.rs` : `proof_messages_golden` (octets exacts de `auth`, `register` et `human` pour des entrées fixes) ;
    `usage_separated` (signature `auth` refusée comme `register`, et une `human` refusée comme `auth`) ;
    `der_signature_verified` (signée par `MachineKey`, vérifiée par `verify_p256` ; un octet changé → faux ; clé de 64
    octets → faux) ; `spki_converted` (SPKI construit dans le test depuis une clé `MachineKey` → même `public_sec1`) ;
    `spki_wrong_curve_none`.
  - `label.rs` : `label_sanitized` (`"iPhone\u{202E}moc.evil"` → sans U+202E ; `"a\u{0007}b"` → `"ab"` ; 80 « é » →
    64 ; `"  \u{200B} "` → « Appareil » ; `"x$(touch /tmp/p)"` gardé tel quel : le nom n'entre jamais dans une commande).
  - `stream.rs` : `pump_roundtrip_large` (1 Mio à travers deux pompes reliées → identique, chaque message WebSocket ≤
    `MAX_NOISE_MSG`) ; `pre_auth_limit` (message de 1 025 octets avant `authenticated` → fermé ; après → accepté) ;
    `dead_at_45s` (horloge en pause, pair muet → fermé à 45 s, pas avant) ; `pings_keep_alive` ; `max_age_closes`.
  - `tests/vectors.rs` : `vectors_nk`, `vectors_nkpsk0` (clés statiques et éphémères fixes → octets des messages 1 et
    2, empreinte, premier message de transport `b"hello"` égaux au fichier) ; `vectors_proof` (signature enregistrée
    vérifiée, la même avec un bit changé refusée). `NYRIS_REGEN_VECTORS=1` réécrit les fichiers. Les apps (J11d, J11e)
    relisent ces fichiers à l'étiquette.
  - `test_host.rs` (`--features test-host`) : `test_host_accepts_known_device` (appareil connu → `HelloAck.link`) ;
    `test_host_refuses_unknown` ; `golden_replayed` (deux requêtes → deux réponses enregistrées, `id` repris).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-link --features test-host -- --test-threads=3` → FAIL.
- [ ] **Step 3 :** écrire le crate ; générer les vecteurs une fois (`NYRIS_REGEN_VECTORS=1`), les relire, les committer.
- [ ] **Step 4 :** → PASS ; clippy du workspace ; `nice -n 10 cargo clippy -j 3 -p nyris-link --target
  x86_64-pc-windows-msvc -- -D warnings`.
- [ ] **Step 5 :** commit « nyris-link : Noise NK et NKpsk0, preuves P-256, WebSocket, vecteurs, faux hôte ».

### Task 4 : démon — session du lien, gardes de rejeu, limites, refus des navigateurs (voie A)

**Files :** Create `crates/nyris-link/src/gate.rs`, `crates/nyris-daemon/src/link/{limits.rs,session.rs}`,
`crates/nyris-daemon/src/db/link.rs`, `crates/nyris-daemon/tests/link.rs` ; Modify `crates/nyris-daemon/src/{server.rs,
link/mod.rs,link/scope.rs,db.rs,lib.rs}`, `crates/nyris-daemon/Cargo.toml` (`nyris-link`) ; Test : `#[cfg(test)]` de
`gate.rs`, `limits.rs`, `session.rs`, `tests/link.rs`.

**Interfaces :**
- Consumes : `noise::{responder, server_handshake}`, `stream::pump`, `proof::{proof_message, verify_p256}` (tâche 3) ;
  `server::connection`, `handshake`, `ConnHandle`, `serve` ; `PeerIdentity::unknown()` (J8a T4) ; `AppRelay::register`
  (J8a T7) ; table `devices` (tâche 2).
- Produces :
  - `gate.rs` (nyris-link) : `pub enum HeadVerdict { Upgrade { path: String }, Forbidden, NotFound }` ;
    `pub fn classify_head(head: &[u8], allowed: impl Fn(&str) -> bool) -> HeadVerdict` (pur : ligne `GET <chemin>
    HTTP/1.1`, en-têtes sans casse ; tout en-tête `Origin`, même `null` → `Forbidden` ; `Upgrade: websocket`,
    `Connection` qui contient `upgrade` et `Sec-WebSocket-Key` présents et chemin admis → `Upgrade` ; sinon
    `NotFound`) ; `pub struct Rewind<S>` (rejoue les octets lus puis le flux) ; `pub async fn gate<S: AsyncRead +
    AsyncWrite + Unpin>(s: S, allowed, max_head: usize) -> Result<(Rewind<S>, String), GateError>` : lit jusqu'à
    `\r\n\r\n` (au plus `max_head` = 1 024 octets, sinon fermé sans réponse) ; `Forbidden` → écrit exactement
    `HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n` puis ferme ; `NotFound` → même forme
    avec `404 Not Found` ; `pub async fn accept<S>(r: Rewind<S>) -> Result<WebSocketStream<Rewind<S>>, LinkError>`
    (`accept_hdr_async_with_config`, rappel qui refuse encore un `Origin` : défense en profondeur). Servira aussi au
    relais (J11b).
  - `limits.rs` : `pub(crate) struct Bucket { capacity: f64, per_sec: f64, tokens: f64, at: Instant }` (`take(&mut self,
    now) -> bool`, `retry_after(&self) -> Duration`) ; `pub(crate) struct Limits` avec les valeurs de la spec §5.6 en
    constantes nommées (`PER_SOURCE` 10/min, rafale 5 ; `GLOBAL` 120/min ; `MAX_UNAUTH` 32 ; `SESSIONS_PER_DEVICE` 8 ;
    `SESSIONS_TOTAL` 64 ; `REQUESTS` 100/s, rafale 400) : `admit(&self, ip: IpAddr, now) -> Option<UnauthPermit>`
    (seau de la source, seau global, place parmi les 32 ; le permis libère sa place à la chute), `fail(&self, ip,
    now)` (un échec vide un jeton de plus dans le seau de la source), `request(&self, device: &str, now) -> Result<(),
    Duration>`, `session(&self, device: &str) -> Option<SessionPermit>`. Sources oubliées après 10 min au repos
    (balayage tous les 1 024 `admit` ; `// ponytail:` balayage linéaire, une table à échéances si le relais en a besoin).
  - `db/link.rs` : `DeviceRow { id, name, public_key: Vec<u8>, scope: DeviceScope, kind: DeviceKind, human_key:
    Option<Vec<u8>>, key_hw, revoked_at_ms: Option<i64>, revoked_by: Option<String>, last_seen_at_ms: Option<i64> }` ;
    `Db::device_get(&self, id) -> rusqlite::Result<Option<DeviceRow>>` ; `Db::device_insert(&self, row: &DeviceRow)`
    (utilisée par les tests ici, par l'appairage en J11a2) ; `Db::device_seen(&self, id, at_ms, path: &str)`.
  - `link/mod.rs` : `pub(crate) enum LinkPath { Direct, Relay, Tunnel }` ; `pub(crate) struct LinkSession { pub id: u64,
    pub device_id: String, pub device_kind: DeviceKind, pub kind: ClientKind /* effectif */, pub scope: DeviceScope /*
    effective */, pub source: SocketAddr, pub path: LinkPath, pub delegation: Option<v1::Delegation>, pub handshake_hash:
    [u8; 32], pub opened: Instant, close: watch::Sender<bool> }` ; `pub(crate) struct Sessions` : `insert`, `remove`,
    `count(&self, device) -> usize`, `close_device(&self, device: &str)` (pose `close` : chaque session sort de sa
    boucle de lecture et ferme sa pompe), `all(&self) -> Vec<Arc<LinkSession>>` ; `State.link: link::LinkState {
    sessions, limits, host: Option<HostIdentity> /* tâche 5 */ }`.
  - `pub(crate) fn effective(device: &DeviceRow, delegation: Option<&v1::Delegation>) -> (ClientKind, DeviceScope)` (pur,
    règle 0 du coordinateur ; `ADMIN` ramené à `CONTROL`).
  - `session.rs` : `pub(crate) async fn run(tcp: impl Stream, source: SocketAddr, state: Arc<State>, phase:
    watch::Receiver<Phase>)` : `admit` (sinon fermé sans un octet) → `gate` (chemins admis : `/v1/link` ; J11a2 ajoute
    `/v1/pair/…`) → `accept` → `responder(Session)` → `server_handshake(max_msg = 1 024)` → `pump` → `server::connection`
    avec `Origin::Link(LinkOrigin { source, handshake_hash, path: Direct, pump })` ; **un seul délai de 10 s** couvre
    l'en-tête HTTP, la poignée de main et le `Hello`.
  - `server.rs` :
    - `pub(crate) enum Origin { Local, Link(LinkOrigin) }` ; `connection(stream, state, phase, origin)` ;
      `handshake(stream, state, &origin)` : pour `Link`, `LocalToken` → `UnsupportedAuth` et `limits.fail(source)` ;
      `DeviceProof { device_id, signature }` → appareil inconnu `DeviceUnknown`, révoqué `DeviceRevoked`, signature
      fausse sur `proof_message(Auth, handshake_hash)` `ProofInvalid` (chaque refus : `limits.fail`) ; plafond de
      sessions → `RateLimited` ; accepté → `HelloAck.link` rempli (`LinkInfo` avec genre et portée effectifs,
      `host_name` = `machine.name` sinon nom d'hôte du système, `os`), `pump.authenticated()`, `device_seen`.
    - `ConnHandle.link = Some(session)`, `ConnHandle.peer = PeerIdentity::unknown()`, `ConnHandle.kind` = genre
      effectif ; `AppRelay::register` sauté quand `link` est posé (règle 1) ; la boucle de `serve` sort aussi sur
      `session.close` ; à la sortie, `sessions.remove`.
    - `link::scope::admit` (crochet de la tâche 1) gagne, avant tout : `limits.request(device)` → `rate_limited` avec
      `Error.retry_after_ms`, la session reste.
- [ ] **Step 1 : tests rouges** :
  - `gate.rs` : `origin_refused_403` (`Origin: https://evil.example`) ; `origin_null_refused` ; `plain_http_404` (`GET /`
    sans `Upgrade` ; `POST /v1/link` ; mise à niveau vers `/autre`) ; `upgrade_accepted` ; `oversized_head_closed`
    (1 025 octets sans fin d'en-tête → aucune réponse écrite) ; `exact_refusal_bytes` (les octets écrits sont exactement
    ceux ci-dessus, sans corps).
  - `limits.rs` (horloge simulée) : `source_bucket_10_per_min_burst_5` (6ᵉ refusé ; 6 s plus tard, un de plus) ;
    `global_120_per_min` ; `unauth_cap_32` (33ᵉ refusé, un permis rendu → accepté) ; `sessions_caps` (9ᵉ session d'un
    appareil refusée, 65ᵉ en tout refusée) ; `requests_100_per_s_burst_400` ; `failures_drain_source`.
  - `session.rs` (démon en mémoire, appareils insérés par `device_insert`, client `nyris-link` par `tokio::io::duplex` ou
    `127.0.0.1:0` ouvert **par le test**) : `link_known_device_accepted` (`HelloAck.link.device_id`, genre `MOBILE`,
    portée `CONTROL`) ; `link_local_token_refused` (`UnsupportedAuth`, la source perd deux jetons) ;
    `link_unknown_device_refused` ; `link_revoked_device_refused` ; `proof_of_other_session_refused` (signature valide
    de la session A rejouée dans la session B → `ProofInvalid`) ; `proof_wrong_usage_refused` (signature `register` de
    la bonne empreinte → `ProofInvalid`) ; `message1_replayed_no_effect` (message 1 capturé, rejoué sur une connexion
    neuve : le démon répond, le test ne peut pas finir, aucune session ajoutée) ; `duplicate_transport_message_closes`
    (un mandataire de test duplique un message WebSocket → session fermée) ; `hello_timeout_10s` ;
    `admin_scope_never_on_link` (appareil `ADMIN` en base → `LinkInfo.scope = CONTROL`) ; `effective_kind_rules`
    (mobile → `Mobile` même si `Hello` dit `DESKTOP` ; machine sans délégation → `Cli` ; machine + `Delegation {
    DESKTOP }` → `Desktop` ; portée = la plus petite) ; `revoked_row_closes_sessions` (`sessions.close_device` pendant un
    flux de terminal → connexion fermée en moins de 1 s) ; `link_desktop_not_app_relay_target` (une connexion du lien
    de genre `Desktop` ouverte → `Status.app_connected` faux, `AppCommandSend` local rend `app_unavailable`) ;
    `session_max_24h` ; `rate_limited_keeps_session` (401ᵉ requête de la seconde → `rate_limited` avec
    `retry_after_ms > 0`, la suivante après le délai passe).
  - `tests/link.rs` : `link_handshake_budget` (spec §5.31 : poignée de main et `Hello` sur la boucle locale, médiane de
    20 essais ≤ 50 ms).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-link -p nyris-daemon -- --test-threads=3 origin_ plain_http
  oversized exact_refusal bucket global_120 unauth_cap sessions_caps requests_ failures_ link_ proof_ message1
  duplicate hello_timeout admin_scope effective_kind revoked_row session_max rate_limited` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; suite du démon une fois (les connexions locales ne changent pas) ; clippy Windows du démon.
- [ ] **Step 5 :** commit « démon : session du lien, gardes de rejeu, limites, refus des navigateurs ».

### Task 5 : clé d'hôte, clé de machine, `NYRIS_INSTANCE_ID` (voie A)

**Files :** Create `crates/nyris-daemon/src/link/keys.rs` ; Modify `crates/nyris-runtime/src/paths.rs`,
`crates/nyris-daemon/src/{link/mod.rs,db/link.rs,main.rs}`, `crates/nyris-daemon/Cargo.toml` (`hkdf`, `zeroize`
directs) ; Test : `#[cfg(test)]` de `keys.rs`.

**Interfaces :**
- Consumes : `private::{dir, open, tighten}` (J0, `crates/nyris-daemon/src/private.rs`), `HostKeypair`,
  `generate_host_keypair`, `MachineKey` (tâche 3), table `meta` (J0), `Db::device_*`, `Sessions::close_device` (tâche 4).
- Produces :
  - `paths.rs` : `Paths::link_dir(&self) -> PathBuf` (`<data_dir>/link`).
  - `keys.rs` :
    - `pub(crate) struct HostIdentity { pub keypair: HostKeypair, pub secret: Zeroizing<[u8; 32]> }` ; fichier
      `link/host.key` de 97 octets : `0x01` ‖ privée ‖ publique ‖ secret ; dossier 0700, fichier 0600 (`private::dir`,
      `private::open`) ; `host_id` = 16 premiers octets hex de `sha256(publique)`.
    - `pub(crate) fn load_or_create(dir: &Path) -> io::Result<HostIdentity>` : absent → créé ; longueur ou version
      fausse → `io::ErrorKind::InvalidData` (« link identity unreadable »), **jamais** recréé en silence ; appelée au
      premier partage (tâche 8), jamais au démarrage d'un démon qui ne partage pas.
    - `pub(crate) fn machine_key(dir: &Path) -> io::Result<MachineKey>` (`link/client.key`, PKCS#8, 0600, créée au
      premier usage : tunnels de J11a2).
    - `pub(crate) fn derive(secret: &[u8; 32], label: &str, id: &[u8]) -> [u8; 32]` (HKDF-SHA256, sel vide, info =
      `label` ‖ `0x00` ‖ `id`) ; étiquettes réservées : `nyris-route/v1` (J11b), `nyris-notify/v1`,
      `nyris-notify-topic/v1` (J11c).
    - `pub(crate) enum InstanceOutcome { Unset, Recorded, Same, Reset }` ; `pub(crate) fn check_instance(db: &Db, dir:
      &Path, env: Option<&str>) -> io::Result<InstanceOutcome>` : clé `meta` `link.instance_id` ; aucune valeur
      enregistrée → enregistre (`Recorded`) ; différente → `reset_identity(db, dir, "instance")` puis enregistre
      (`Reset`) ; lue au démarrage du démon (`main.rs`).
    - `pub(crate) fn reset_identity(db: &Db, dir: &Path, by: &str) -> io::Result<PathBuf>` : `host.key` et
      `client.key` déplacés dans `link/backups/<instant>/` (5 sauvegardes au plus, les plus anciennes supprimées),
      appareils non révoqués révoqués avec `revoked_by = by` (pierres tombales), sessions fermées ; rend le dossier
      de sauvegarde ; repris par J11b T3 (`serve reset-identity`, `restore`).
- [ ] **Step 1 : tests rouges** (`keys.rs`, `HOME` et `NYRIS_HOME` temporaires) : `host_key_modes` (Unix : dossier
  0700, fichier 0600, 97 octets, premier octet 1) ; `host_key_stable` (deux chargements → même clé publique) ;
  `corrupt_key_not_regenerated` (fichier tronqué → `InvalidData`, fichier inchangé) ; `derive_label_separated` (même
  secret, étiquettes `nyris-route/v1` et `nyris-notify/v1` → sorties différentes ; même entrée → même sortie) ;
  `instance_first_seen_recorded` ; `instance_same_no_reset` ; `instance_change_resets` (nouvelle clé publique,
  ancienne dans `backups/`, deux appareils révoqués par `instance`) ; `backups_keep_five` ; `machine_key_roundtrip`
  (créée, relue, même clé publique, 0600) ; `no_key_bytes_in_db` (après création et un appareil, le fichier SQLite ne
  contient ni la clé privée ni le secret).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 host_key corrupt_key derive_
  instance_ backups_ machine_key no_key_bytes` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon (`private::*` y est déjà adapté).
- [ ] **Step 5 :** commit « démon : clé d'hôte, clé de machine, identité par instance ».

### Task 6 : table des portées de J0 à J11, test de génération, portée `peer`, gestes humains fermés (voie B)

**Files :** Modify `proto/nyris/v1/daemon.proto` (chaque variante du `oneof method` gagne son option),
`crates/nyris-protocol/{build.rs,Cargo.toml,src/lib.rs}`, `crates/nyris-daemon/src/{link/scope.rs,confirm.rs}`, les
sites de J8b et J10 qui rendent `confirmation_required` ; Test : `#[cfg(test)]` de `nyris-protocol/src/lib.rs`,
`link/scope.rs`, `crates/nyris-daemon/tests/link.rs`.

**Interfaces :**
- Consumes : `scope.proto` (tâche 1) ; `ConnHandle.link`, `LinkSession` (tâche 4) ; `human_gesture` (J10a T7,
  `confirm.rs`), `Confirmations` (J8a T9).
- Produces :
  - `build.rs` : après `protox::compile`, le même jeu de fichiers par `protox::Compiler` → `descriptor_pool()`
    (`prost-reflect`, qui garde les extensions ; `prost-types` les perd) ; pour chaque champ du `oneof method` de
    `nyris.v1.Request`, lit `nyris.scope` et `nyris.peer` ; écrit `$OUT_DIR/scopes.rs` :
    `pub enum Scope { Read, Control, ControlHumanKind, HumanGesture, LocalOnly }`, `pub fn scope_of(m:
    &request::Method) -> Scope` (un bras par variante, **aucun `_`** ; option absente ou `SCOPE_UNSPECIFIED` →
    `LocalOnly`), `pub fn peer_allowed(m: &request::Method) -> bool` (idem, sans `_`), `pub fn method_name(m:
    &request::Method) -> &'static str` (nom protobuf du champ, pour le journal d'accès), `pub const UNANNOTATED:
    &[&str]`. `lib.rs` : `pub mod scope { include!(concat!(env!("OUT_DIR"), "/scopes.rs")); }`.
  - `daemon.proto` : toutes les variantes **existantes** (J0 à J10 et le contrat J11a1/J11a2 de la tâche 1) annotées par familles (spec
    §5.9), table ci-dessous (**Amendement (pré-vol J11, C3)** : les noms de J11b, J11c et J11f dans la table sont la valeur que **leur**
    plan écrit, avec ses lignes de `sensitive_requests_classified` ; ici, ce test ne cite que des variantes qui
    existent). Une variante
    ajoutée plus tard (J11f et suivants, J12…) porte son option dans son plan ; `SCOPE_LOCAL_ONLY` écrit est le défaut
    d'une capacité que sa spec ne classe pas.

    | Portée | Familles (règle) | Cas tranchés |
    |---|---|---|
    | `SCOPE_READ` | lectures d'état, listes, `*Get`, `*List`, recherches, attaches (terminal : observateur tant qu'il ne tape pas ; chat en lecture), `*Preview`, `*Check` sans effet, `TextSearchCancel`, `FileWatch`/`FileUnwatch` | `GetStatus`, `TerminalAttach`, `TerminalDetach`, `TerminalScrollback`, `TerminalLastOutput`, `TerminalSearch`, `TerminalProbe`, `LayoutGet`, `ProjectList`, `ProjectSettingsGet`, `WorkspaceCreatePreview`, `RefSearch`, `WorkspaceDeleteCheck`, `FileRead`, `TextSearch`, `FileSearch`, `WorkspaceResolve`, `DiagnosticsGet`, `AgentIntegrationGet` ; J11c (spec §5.9 : `NotifyRegister` en `read`) : `NotifyRegister`, `NotifyUnregister`, `NotifyTest`, `NotifySettingsSet`, `NotifyResolve` (réglages et liens de l'appareil appelant lui-même) |
    | `SCOPE_CONTROL` | tout ce qu'on fait dans l'app : saisie et taille d'un terminal, création et fermeture d'onglets, terminaux, espaces, projets (dossier, clonage, création sur l'hôte), git, revue, forges, agents à la permission par défaut, envois de chat, réponses aux cartes, courrier et portes de J10, `ApprovalAnswer`, écritures de fichiers dans l'espace, comptes d'agents, marques d'attention, skills, MCP et plugins **par leurs plans** (le `--approve` de J8 reste la porte) | `TerminalInput`, `TerminalResize`, `TerminalSetClientInfo`, `LayoutSet`, `ProjectAdd`, `ProjectClone`, `ProjectCreate`, `ProjectRemove`, `WorkspaceCreate`, `WorkspaceDelete`, `BranchDelete`, `ProjectSettingsSet`, `SetupRun` (scripts déjà approuvés seulement), `AgentSend`, `AgentMessage`, `ChatSend`, `ChatRespond`, `ChatCreate`, `ChatSetOptions`, `ApprovalAnswer`, `OrchGateResolve`, `SkillApply`, `PluginInstall`, `McpApply`, `TrackerSourceTest`, `LinearCall`, `JiraCall`, `DeviceList`, `LinkAuditList`, `RemoteHostList`, J11c : `AttentionSet` |
    | `SCOPE_CONTROL_HUMAN_KIND` | `control`, genres `Mobile` et `Desktop` seulement | `HumanChallenge`, `HostTunnelOpen` (rebond, spec §5.11) ; J11f : `QuickCommandSet`, `QuickCommandDelete` |
    | `SCOPE_HUMAN_GESTURE` | gestes humains de J8 et J10 qui sont une requête entière | `HookTrust`, `ChatTrust`, `TrackerSourceSet`, `TrackerSourceRemove`, `PairDecision`, `DeviceRevoke` (sauf soi-même, J11a2 T2) |
    | `SCOPE_LOCAL_ONLY` | arrêt, réglages du lien et de l'exposition, offres, identité, service, ajout de machines, réglages de sécurité de J8, pilotage de l'interface locale, ce qui lit les données d'un autre logiciel de la machine | `Shutdown`, `ImportOrca`, `AgentHookEvent` (un hook se déclare sur sa machine), `AgentIntegrationSet`, `PluginSystemSet`, `PluginCatalogEdit`, `PluginDev`, `AppCommandSend` et `AppCommandDone` (J11f les ouvre avec l'accord de pilotage), `HumanPromptHold`, `HumanConfirm` (le téléphone passe par `HumanChallenge`), `ExternalEditorOpen`, `LinkSettingsGet`, `LinkSettingsSet`, `PairOfferCreate`, `PairOfferCancel`, `DeviceRename` (un appareil ne renomme pas les autres dans la liste de l'hôte), `DeviceUnrevoke`, `RemoteHostAdd`, `RemoteHostUpdate`, `RemoteHostRemove`, J11b : `RelayTest`, `ServeStatus`, `IdentityReset`, `RelaySet`, `LinkTraceList` ; J11c : `PresenceReport` (l'app locale seule déclare la présence) |

    `NotifyRegister` est `READ` (spec §5.9) ; J11c refuse en plus toute adresse qui n'est pas HTTPS publique (§5.21).
    Les noms de variantes ci-dessus sont ceux des plans J0 à J10 ; l'implémenteur relève le nom exact dans
    `daemon.proto` (`grep -n "= [0-9]*;" proto/nyris/v1/daemon.proto` dans le `oneof method`) et classe **chaque**
    variante, nommée ici ou non, par sa famille.

    `(nyris.peer) = true` : `OrchSend`, `OrchCheck`, `OrchReply`, `OrchAsk`, `OrchGateCreate`, `OrchGateResolve`,
    `WorkerStart`, `WorkerStop`, `TerminalInput` (restreint plus bas). Le lien à **son** exécution est posé par J11j
    (`Caller` du pair) ; ici, `peer` n'atteint que ces requêtes et les lectures.
  - `link/scope.rs` : `pub(crate) fn admit(state: &State, conn: &ConnHandle, method: &request::Method) -> Result<(),
    v1::Error>` (après le seau de la tâche 4) : `conn.link` absent → `Ok` ; genre `Peer` : lecture ou `peer_allowed`,
    et `TerminalInput` seulement vers un terminal dont `opened_by` est `<device_id>:peer`, sinon `scope_denied` ;
    `LocalOnly` → `local_only` (« not available over a link ») ; `Read` → `Ok` ; `Control` → portée `CONTROL` sinon
    `scope_denied` ; `ControlHumanKind` → `CONTROL` et genre `Mobile` ou `Desktop`, sinon `scope_denied` ;
    `HumanGesture` → `CONTROL` et `human_gesture(state, conn, method)`, sinon `human_required` (« Confirmez dans l'app
    ou sur le téléphone »).
  - `confirm.rs` : `human_gesture` (J10a T7) devient, pour une connexion du lien : genre effectif `Desktop` → vrai ;
    sinon `conn.link.human_proven(method)` (toujours faux ici ; J11a2 T3) ; jamais `Confirmations::take` (local
    seulement). `pub(crate) fn refusal(conn: &ConnHandle) -> v1::Error` : `human_required` sur le lien,
    `confirmation_required` en local ; chaque site de J8b et J10 qui rend `confirmation_required` après un
    `human_gesture` faux passe par lui (relevé par `grep -n confirmation_required crates/nyris-daemon/src`).
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `every_request_has_explicit_scope` (`UNANNOTATED` vide) ; `generated_match_has_no_wildcard` (le
    texte de `scopes.rs`, lu par `include_str!(concat!(env!("OUT_DIR"), "/scopes.rs"))`, ne contient pas `_ =>`) ;
    `sensitive_requests_classified` (les « cas tranchés » de la table ci-dessus, un par ligne, avec leur portée).
  - `link/scope.rs` (connexions de test, une par genre et portée) : `read_refuses_mutation` (appareil `read` :
    `TerminalInput`, `FileWrite`, `ChatSend`, `GitCommit` → `scope_denied` ; `FileRead`, `TerminalAttach` → `Ok`) ;
    `local_only_refused_on_link` (`Shutdown`, `LinkSettingsSet`, `PairOfferCreate`, `AppCommandSend` → `local_only` ;
    les mêmes en local → `Ok`) ; `human_kind_only` (`HumanChallenge` par `Cli` → `scope_denied`, par `Mobile` → `Ok`) ;
    `peer_reaches_little` (`Peer` : `ProjectList` → `Ok`, `OrchSend` → `Ok`, `ChatSend` → `scope_denied`,
    `TerminalInput` vers un terminal ouvert par lui → `Ok`, vers un autre → `scope_denied`).
  - `tests/link.rs` (démon réel, connexions du lien par `nyris-link`) : `human_gestures_closed_on_link` (`HookTrust`
    par `Mobile` sans preuve, par `Cli`, par `Peer` → `human_required` ; par `Desktop` délégué → accepté ;
    `TerminalCreate` avec agent en accès complet par `Cli` → `human_required`, `--yes` ou non) ; `local_refusal_unchanged`
    (même `TerminalCreate` en local par la CLI → `confirmation_required`, comme J8b).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -- --test-threads=3 every_request
  generated_match sensitive_requests read_refuses local_only_refused human_kind peer_reaches human_gestures_closed
  local_refusal` → FAIL.
- [ ] **Step 3 :** annoter chaque variante (famille par famille, plan par plan de J0 à J11c), écrire le générateur,
  `admit`, `refusal`.
- [ ] **Step 4 :** → PASS ; **relecture contre J8 §5.2** : l'implémenteur joint au rapport la liste des variantes
  classées `CONTROL` qui touchent un agent (accès complet, permission, confiance) et, pour chacune, la garde de J8 ou
  de J10 qui s'applique encore ; le relecteur de la tâche la vérifie ligne à ligne.
- [ ] **Step 5 :** commit « lien : table des portées de J0 à J11, test de génération, portée peer ».

### Task 7 : interdits de lecture, parité avec J8 sur le lien, retour de la taille du terminal (voie B)

**Files :** Create `crates/nyris-daemon/src/link/paths_guard.rs` ; Modify `crates/nyris-daemon/src/{files/guard.rs,
files/mod.rs,link/scope.rs,terminals/mod.rs,terminals/guard.rs,agents/message.rs,server.rs}` et les bras `ChatRespond`,
`ChatSend`, `ChatQueueEdit` de `chat/` (J8b) ; Test : `#[cfg(test)]` de `paths_guard.rs`, `terminals/mod.rs`,
`crates/nyris-daemon/tests/link.rs`.

**Interfaces :**
- Consumes : `files::guard::{root_of, resolve, Resolved}` (J9a T1) ; `guard::{human_possible, input_refused}` (J8a T3) ;
  `message::is_full_access` (J8b) ; `Terminals::{take_pilot, disconnected}`, `meta.pilot`, `meta.views`
  (`crates/nyris-daemon/src/terminals/mod.rs`) ; `LinkSession` (tâche 4) ; `admit` (tâche 6).
- Produces :
  - `paths_guard.rs` : `pub(crate) fn forbidden_roots(paths: &Paths, home: &Path) -> Vec<PathBuf>` : `link_dir()`, le
    fichier du jeton local (`token_path()`), `<NYRIS_HOME>/ssh/`, `~/.ssh/`, trousseaux (`~/Library/Keychains/` sous
    macOS, `~/.local/share/keyrings/` sous Linux, `%APPDATA%\Microsoft\Protect\` et `\Credentials\` sous Windows),
    dossiers d'identifiants des agents (`~/.claude/`, `~/.codex/`, `~/.config/gh/`, `~/.config/glab-cli/`,
    `~/.aws/`, `~/.config/gcloud/`, `~/.docker/config.json`, `~/.netrc`, `~/.git-credentials`), chacun canonisé s'il
    existe ; `pub(crate) fn check(target: &Path, roots: &[PathBuf]) -> Result<(), v1::Error>` (pur : cible **canonique**
    égale à une racine ou dessous, composant par composant, sans casse sous macOS et Windows → `forbidden_path`, « this
    path is not readable over a link »).
  - `files/` (J9a) : pour une connexion du lien, `FileRef { root: ABSOLUTE }` refusé à `READ` et à `Peer`
    (`forbidden_path`) ; toute lecture, écriture, `DirList`, `FileWatch`, `FileOp` (source et destination), `TextSearch`
    et `FileSearch` passe `check` sur la cible résolue (`Resolved.target` et `link_target`) ; la recherche saute en
    silence les fichiers interdits rencontrés en marchant (aucun chemin, aucun extrait). Les connexions locales ne
    changent pas.
  - Parité (règle 4 du coordinateur) : `pub(crate) fn link_human(conn: &ConnHandle) -> Option<bool>` (`None` en local ;
    `Some(true)` pour `Mobile` et `Desktop` du lien ; `Some(false)` pour `Cli` et `Peer`) ; la lectrice de `serve`
    l'utilise à la place de `caller_human && human_possible` pour la garde de `TerminalInput` ; `agent send` et
    `ChatSend`, `ChatQueueEdit` de J8b de même (encadré « Contenu non fiable » vers un agent en accès complet quand
    `Some(false)`) ; `ChatRespond` : en local, inchangé (J8b) ; sur le lien, `Mobile` et `Desktop` → permis, sauf une
    réponse qui élargit la permission (« Oui, et ne plus demander ») → `human_gesture` ; `Cli` et `Peer` → refus
    (« Non ») permis, toute réponse positive → `human_required` ; `ApprovalAnswer` et l'approbation de J10b : `allow`
    vrai par `Cli` ou `Peer` → `human_required`, `allow` faux permis ; `TerminalCreate` par une connexion du lien →
    `opened_by = <device_id>:<genre>` et marqué (`agent_marked`, J8a) quand le genre est `Cli` ou `Peer`.
  - `terminals/mod.rs` : `take_pilot` rend `None` aussi pour une connexion du lien de portée `READ` (jamais pilote) ;
    `meta.desktop_pilot: Option<u64>` (dernière connexion **locale** `Desktop` qui a piloté) ; quand le pilote est une
    connexion du lien et qu'il se détache, se déconnecte ou se ferme (`disconnected`), une échéance de 3 s
    (`PILOT_RETURN = Duration::from_secs(3)`) : sans nouveau pilote d'ici là et si `desktop_pilot` a encore une vue,
    il redevient pilote et le PTY reprend sa taille (spec §5.16, décision 20 : « tenu par le démon dès J11a1 »). La puce
    et « Reprendre » sont à J11f.
- [ ] **Step 1 : tests rouges** :
  - `paths_guard.rs` : `check_component_wise` (`~/.sshx/f` passe, `~/.ssh/id` refusé, `~/.ssh` lui-même refusé) ;
    `roots_listed` (racines du jeton et de `link/` présentes).
  - `tests/link.rs` (`HOME` et `NYRIS_HOME` temporaires ; faux `~/.ssh/id_ed25519` écrit par le test) :
    `link_read_secrets` (appareil `read` : `FileRead` absolu de `link/host.key`, du jeton, de `~/.ssh/id_ed25519` →
    `forbidden_path` ; un lien `docs/k → ~/.ssh/id_ed25519` posé dans un espace, lu par chemin d'espace →
    `forbidden_path` ; `TextSearch` et `FileSearch` de l'espace ne rendent ni le fichier ni son contenu ; `README.md`
    du même espace → lu) ; `absolute_refused_to_read_and_peer` (appareil `control` : `FileRead` absolu d'un fichier
    ordinaire → permis ; `read` et `Peer` → `forbidden_path`) ; `link_j8_parity` (machine déléguée `Cli` :
    `TerminalInput "y\r"` vers un terminal en `BLOCKED`/`PERMISSION` → `term_send_refused`, rien écrit ; `ChatRespond`
    positif → `human_required` ; « Non » → accepté ; `ApprovalAnswer { allow: true }` → `human_required` ; terminal
    créé → `agent_marked`, `opened_by` posé ; `AgentMessage` vers un agent en accès complet → encadré présent) ;
    `mobile_input_is_human` (même `TerminalInput` par `Mobile` → accepté ; `ChatRespond` « Oui » une fois → accepté ;
    « Oui, et ne plus demander » → `human_required`).
  - `terminals/mod.rs` (horloge simulée) : `read_device_never_pilot` ; `pilot_returns_after_3s` (bureau pilote en
    120×40, téléphone tape en 50×30 → PTY en 50×30 ; téléphone détaché → 2,9 s : 50×30 ; 3 s : 120×40) ;
    `new_pilot_cancels_return` (un autre client tape avant 3 s → sa taille, pas celle du bureau).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 check_component roots_listed
  link_read_secrets absolute_refused link_j8_parity mobile_input read_device_never pilot_returns new_pilot` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests J2, J8a, J8b, J9a du démon verts sans changement (les connexions locales ne changent
  pas) ; clippy Windows du démon.
- [ ] **Step 5 :** commit « lien : interdits de lecture, parité avec J8, retour de la taille du terminal ».

### Task 8 : écoute du démon — fermée par défaut, adresses explicites, plages par écoute (après 4, 6, 7)

**Files :** Create `crates/nyris-daemon/src/link/{listen.rs,addrs.rs}` ; Modify `crates/nyris-daemon/src/{server.rs,
link/mod.rs,main.rs}`, `crates/nyris-daemon/Cargo.toml` (`windows-sys` : `Win32_NetworkManagement_IpHelper`,
`Win32_Networking_WinSock`) ; Test : `#[cfg(test)]` de `addrs.rs`, `listen.rs`, `crates/nyris-daemon/tests/link.rs`.

**Interfaces :**
- Consumes : `session::run` (tâche 4), `keys::load_or_create` (tâche 5), `daemon_settings` (J5a), bras
  `link_settings_get` et `link_settings_set` (tâche 1).
- Produces :
  - `addrs.rs` :
    - `pub(crate) struct Iface { pub name: String, pub ip: IpAddr, pub prefix_len: u8, pub up: bool }` ;
      `pub(crate) fn system_interfaces() -> Vec<Iface>` (`getifaddrs` sous Unix, `GetAdaptersAddresses` sous Windows) ;
      les fonctions qui suivent prennent une `&[Iface]`, les tests passent une liste fixe.
    - `pub(crate) fn kind_of(iface: &Iface) -> v1::AddrKind` (pur) : bouclage → `LOOPBACK` ; `100.64.0.0/10` ou
      `fd7a:115c:a1e0::/48` sur une interface `tailscale0` (Linux) ou `Tailscale` (Windows) → `TAILSCALE` ; les mêmes
      plages ailleurs (dont les `utun*` de macOS) → `PRIVATE_CGNAT` (J11b T4 les relève par `tailscale status`) ;
      RFC 1918, `169.254/16`, `fe80::/10`, `fc00::/7` → `LAN` ; le reste → `PUBLIC`.
    - `pub(crate) fn validate(bind: &v1::BindAddr, bind_any: bool, allow_public: bool) -> Result<(), &'static str>` :
      `0.0.0.0` et `::` → `bind_wildcard_refused` sauf `bind_any` ; `PUBLIC` → `public_refused` sauf `allow_public` ;
      `LOOPBACK` n'est admis qu'écrit (jamais proposé dans `candidates`).
    - `pub(crate) enum Admission { Tailscale, Lan { net: IpAddr, prefix: u8 }, Loopback, Any }` (une par socket) ;
      `pub(crate) fn admitted(a: &Admission, peer: IpAddr, allow_public: bool) -> bool` (pur ; `peer` passé par
      `to_canonical` d'abord) : `Tailscale` → `100.64.0.0/10`, `fd7a:115c:a1e0::/48` ; `Lan` → même préfixe que
      l'interface **et** privé (RFC 1918, lien local, ULA) ; `Loopback` → `127.0.0.0/8`, `::1` ; `Any` → privé ou, avec
      `allow_public`, tout ; une adresse publique n'est jamais admise sans `allow_public`, même du préfixe de
      l'interface (écart avec Orca, spec §5.5).
  - `listen.rs` : `pub(crate) struct Listeners` ; `pub(crate) async fn apply(&self, state: &Arc<State>, settings:
    &v1::LinkSettingsSet) -> v1::LinkSettings` : `enabled` faux → toutes les écoutes fermées, aucune socket ; vrai →
    `load_or_create` (première clé d'hôte) puis, pour chaque adresse : présente et active sur une interface → `bind`
    sur `(ip, port)` (jamais de joker sauf `bind_any`), boucle d'acceptation : `to_canonical(peer)` → `admitted`
    (sinon fermée sans un octet ; premier refus de chaque heure journalisé) → `session::run` ; absente → `BoundAddr {
    listening: false, error: "address_absent" }`. Relecture des interfaces toutes les 30 s (`RESCAN`, réglable en test)
    : une adresse disparue est relâchée, une revenue est reliée. Réglages dans `daemon_settings` : `link.enabled`,
    `link.binds` (JSON), `link.port` (6870), `link.allowPublic`, `link.bindAny` ; relus au démarrage (le service de
    J11b en dépend).
  - `server.rs` : bras `link_settings_get` → réglages, `bound`, `candidates` (interfaces actives, Tailscale d'abord,
    sans bouclage) ; `link_settings_set` → `validate` de chaque adresse (`bind_wildcard_refused`, `public_refused`)
    puis écriture et `apply` (portée `LOCAL_ONLY` déjà posée en tâche 6).
- [ ] **Step 1 : tests rouges** :
  - `addrs.rs` : `wildcard_refused` (`0.0.0.0` et `::` → refusés ; avec `bind_any` → admis) ; `loopback_needs_explicit`
    (absent de `candidates`) ; `mapped_v4_normalized` (socket Tailscale : `::ffff:100.64.1.2` → admis ;
    `::ffff:8.8.8.8` → refusé) ; `tailscale_socket_ranges` (`100.127.255.254` admis, `100.128.0.1` refusé,
    `fd7a:115c:a1e0::1` admis) ; `lan_socket_prefix_only` (interface `192.168.1.10/24` : `192.168.1.20` admis,
    `192.168.2.20` refusé, `100.64.1.2` refusé, `fd7a:115c:a1e0::1` refusé) ; `public_same_prefix_refused` (interface
    `2001:db8:1::10/64` classée `PUBLIC`, pair `2001:db8:1::20` refusé sans `allow_public`, admis avec) ;
    `kind_of_rules` (`utun3` en 100.64/10 → `PRIVATE_CGNAT`, `tailscale0` → `TAILSCALE`).
  - `listen.rs` (interfaces fixes, `RESCAN` à 100 ms en test) : `address_disappears_released` (adresse retirée de la
    liste → plus de socket au tour suivant ; remise → reliée) ; `disabled_closes_all`.
  - `tests/link.rs` (démon réel) : `link_no_listener_default` (démon neuf : `LinkSettings.bound` vide, `enabled` faux,
    aucun fichier `link/host.key` créé, et une connexion TCP vers le port 6870 de chaque adresse des interfaces est
    refusée) ; `bind_wildcard_refused_by_settings` (`LinkSettingsSet { binds: [0.0.0.0] }` → code
    `bind_wildcard_refused`, rien n'écoute) ; `bind_loopback_end_to_end` (`binds: [{127.0.0.1, LOOPBACK}]`, port libre
    choisi par le test → écoute ; un appareil inséré se connecte par TCP réel, `ProjectList` répond ; un `GET /` reçoit
    `404`) ; `settings_set_refused_on_link` (la même requête par le lien → `local_only`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 wildcard_ loopback_
  mapped_v4 tailscale_socket lan_socket public_same kind_of address_disappears disabled_closes link_no_listener
  bind_ settings_set_refused` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon (`GetAdaptersAddresses`).
- [ ] **Step 5 :** commit « démon : écoute du lien fermée par défaut, adresses explicites, plages par écoute ».

### Task 9 : relecture adverse (`security-audit`), corrections, modèle de menace, notices, `features.md` (seule)

**Files :** Create `docs/security-link.md`, `.superpowers/sdd/j11a1-security-audit.md` ; Modify les fichiers que les
corrections touchent, `THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test : ceux des corrections, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces : un rapport de relecture, ses corrections, le modèle de menace du lien.
- [ ] **Step 1 : relecture adverse.** Le coordinateur lance **un** relecteur neuf avec le skill `security-audit`, à qui
  il donne le code seulement (`crates/nyris-link/`, `crates/nyris-daemon/src/link/`, `server.rs` `handshake` et
  `serve`, les options de `daemon.proto`, `files/guard.rs`, `terminals/guard.rs`, `confirm.rs`) et la section §5 de la
  spec — **pas** les conclusions de ce plan. Mission : casser le lien en attaquant non appairé (réseau local,
  navigateur, Tailscale), appareil `read`, appareil `control` de genre `cli`, démon pair ; vérifier les gardes de
  rejeu, les limites, la table des portées famille par famille, les interdits de lecture (liens symboliques, casse,
  `..`, Windows `\\?\`), l'écoute (jokers, IPv4 dans IPv6). Chaque constat : gravité, chemin, reproduction. Rapport
  écrit dans `.superpowers/sdd/j11a1-security-audit.md`.
- [ ] **Step 2 : corrections.** Chaque constat critique ou élevé : un test rouge qui le reproduit, la correction, le
  test vert ; un constat moyen est corrigé de même ou écrit dans `docs/security-link.md` (« Risques connus ») avec son
  plan propriétaire ; le relecteur relit les corrections. Aucun constat critique ou élevé ouvert à la fin.
- [ ] **Step 3 : `docs/security-link.md`** (en français, pour un relecteur extérieur) : acteurs et ce que chacun
  obtient ; ce que Noise `NK` donne et ne donne pas (hôte authentifié, appareil par sa preuve, clé d'hôte volée : se
  faire passer pour l'hôte, jamais pour un appareil ; réparé par `reset-identity`) ; les gardes de rejeu ;
  l'exposition (fermée, adresses, plages, `--allow-public`, « ne jamais rediriger ce port vers Internet ») ; les
  portées et la table ; « ce que `control` veut dire, honnêtement » (spec §5.9) ; gardes d'interface et frontières
  (`desktop`, clé humaine déléguée, `cli` qui tape dans un shell non marqué ; J14) ; ce que voit un relais (J11b
  complète) ; risques connus.
- [ ] **Step 4 :** `THIRD_PARTY_NOTICES.md`, section Orca : « preuves d'appareil séparées par usage
  (`…/v1\0usage\0empreinte`), nettoyage des noms d'appareil, limites de l'appairage et du lien, plages d'adresses admises
  (Nyris refuse en plus les adresses publiques du préfixe de l'interface), refus des origines de navigateur,
  `ORCA_INSTANCE_ID` devenu `NYRIS_INSTANCE_ID` » ; `snow`, `tokio-tungstenite` (licences relevées en tâche 3).
  `docs/features.md` (table ci-dessous).
- [ ] **Step 5 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, `nice -n 10 cargo test
  -j 3 -p nyris-link --features test-host -- --test-threads=3`, clippy du workspace, clippy Windows du démon, `cargo
  fmt --all --check` → verts.
- [ ] **Step 6 :** commit « J11a1 : relecture adverse, corrections, modèle de menace, features.md ». **La fusion de
  J11a1 attend ce commit** (spec §7).

## `docs/features.md` : lignes de J11a1

| Ligne | Après J11a1 | Tâche |
|---|---|---|
| 625 serveur WebSocket, jetons d'appareil, révocation | `[~]` « lien Noise sur WebSocket, port 6870, preuves d'appareil P-256 (J11a1) ; appairage et révocation : J11a2 » | 4, 8 |
| 626 transport relayé chiffré de bout en bout | `[~]` « chiffrement de bout en bout par Noise (J11a1) ; relais : J11b » | 3 |
| 696 contrats du relais, des notifications | `[~]` « `link.proto` (J11a1) ; `relay.proto` J11b ; notifications J11c ; connecteurs J13 ; aucune base Postgres » | 1 |
| 623 taille tenue par le téléphone | `[~]` « retour automatique à 3 s dans le démon (J11a1) ; puce et « Reprendre » J11f ; téléphones J11d, J11e » | 7 |

Un `[~]` posé ici passe à `[x]` dans le dernier plan qui livre sa part.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Chemin `/v1/pair/<offer_id>`, `PairRequest`, offres, brûlage par source, `DeviceRevoke` de soi-même sans preuve | J11a2 T1, T2 |
| `LinkSession::human_proven` (défi sur les octets exacts), `HumanChallenge` | J11a2 T3 |
| `Delegation` émise par le démon local (genre prouvé par le processus pair), `HostTunnelOpen`, profondeur | J11a2 T4 |
| Journal d'accès (`link_audit`) : chaque refus de `admit` et chaque mutation du lien | J11a2 T2 |
| `PRIVATE_CGNAT` relevé en `TAILSCALE` par `tailscale status --json` | J11b T4 |
| `Route` 30–39 (relais), `LinkPath::Relay`, `Rewind`/`gate` réutilisés par `nyris-relay` | J11b |
| Lien de `peer` à **son** exécution (`Caller` du pair), `CLIENT_KIND_PEER` servi | J11j |
| `AppCommandSend` ouvert au lien avec l'accord de pilotage | J11f |
| Commandes rapides `SCOPE_CONTROL_HUMAN_KIND` | J11f |
| Liaisons UniFFI (feature `uniffi` de `nyris-link`), XCFramework, bibliothèques Android | J11d T1 |

## Self-review

- **Couverture de la spec** : §5.2 (clé d'hôte, machine, instance, noms) → 3, 5 ; §5.3 → 3, 4 ; §5.4 gardes 1–3 → 3, 4
  (4 et 5 : J11c, J11a2) ; §5.5 → 8 ; §5.6 (avant authentification, sessions, requêtes) → 4 (appairage, défis :
  J11a2) ; §5.9 → 6, 7 ; §5.10 parité → 7, gestes fermés → 6 ; §5.16 retour à 3 s → 7 ; §5.27 → 2 ; §5.28 lignes
  `link.v1` → 1 ; §5.31 poignée de main ≤ 50 ms → 4 (`link_handshake_budget`) ; §6 : `link_local_token_refused`,
  `link_read_secrets`, `link_j8_parity` (part `Cli`), `link_scope_read` (`read_refuses_mutation`),
  `link_no_listener_default`, vecteurs, preuves, rejeu, adresses, navigateurs, limites, table des portées, interdits ;
  le reste de §6 va aux plans suivants. §7 J11a1 : neuf tâches, une pour une ; relecture adverse en 9.
- **Types** : `LinkSession`, `Sessions`, `effective` (4) repris en 6, 7, 8 ; `admit` (crochet 1, seau 4, table 6) ;
  `HostIdentity`, `derive`, `reset_identity` (5) repris par J11b et J11c ; `Rewind`, `gate`, `classify_head` (4) repris
  par J11b ; `Scope`, `scope_of`, `peer_allowed`, `method_name` (6) repris par J11a2 (journal) ; `human_gesture`,
  `refusal` (6) repris par J11a2 T3.
- **Numéros** : `Request` 276–292, `Response` 132–139, `Event` 39–42, `Error` 6, migration 0016 ; vérifiés au Step 0 de
  la tâche 1.
- **Review Focus** : les cinq lignes ont leur test dans la tâche propriétaire.
- **Proportion** : signatures, valeurs de la spec, tests ; aucun corps sauf la forme exacte des messages signés et des
  refus HTTP, que la spec fixe.
