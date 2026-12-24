# J11a1 — Lien chiffré et portées : plan d'implémentation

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
`notify_register` … 309 `attention_set`, `Response` 149 `notify_registration`.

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
  `notify_settings_set`, `+32` `presence_report`, `+33` `attention_set` ; `Response` `+17` `notify_registration` ;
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

<!-- La suite du plan (règles, carte, contraintes, tâches) est complétée dans le commit suivant. -->
