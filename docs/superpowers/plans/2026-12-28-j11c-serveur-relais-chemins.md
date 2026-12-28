# J11c — Service utilisateur, serveur, relais et chemins : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J11 compte seize plans, dans l'ordre **J11a1 → J11a2 → J11b → (J11c ∥ J11d) → J11k1 → (J11k2 ∥ J11l)
→ (J11e ∥ J11f) → (J11m ∥ J11n) → (J11g ∥ J11i) → (J11h ∥ J11j)** (spec §10). **J11c** (ce plan, 10 tâches) **part de
`main` après la fusion de J11b, en parallèle de J11d** (notifications), un agent lourd chacun. Il pose :
- le contrat `link.relay.v1` (`Request` 273–275, `Response` 137) et `proto/nyris/v1/relay.proto` (paquet
  `nyris.relay.v1`, jamais dans `Envelope`) ;
- le **service utilisateur des trois OS** que J0 n'a jamais écrit (§15 R7), dont J11f dépend ;
- `nyris serve` (partage au premier plan, offre en QR, supervision), l'identité du lien (réinitialiser, restaurer,
  copies d'image) et `nyris serve secrets migrate` (R29) ;
- la détection de Tailscale ;
- le relais auto-hébergeable `nyris-relay` (crate neuf `crates/nyris-relay`) et son client dans le démon ;
- les chemins et la bascule dans `nyris-link` (course « happy eyeballs », relais à 1,5 s, retour au direct, journal de
  connexion à traces) ;
- les versions décalées (« Démon trop ancien sur <machine> »).
Ensuite J11k1 part de J11c et J11d fusionnés ; J11f a besoin du service utilisateur.

**Goal :** « Livré » de J11c : un serveur Linux sans app se partage par `nyris serve` (adresses écrites, QR dans le
terminal, service utilisateur qui survit à la déconnexion avec le *lingering*) ; un appareil le joint en direct, par
Tailscale reconnu par sa liste d'adresses, ou, en 4G sans Tailscale, par un `nyris-relay` que le propriétaire héberge,
**sans que le relais voie un octet clair ni puisse servir une route sans son secret** ; le client choisit le chemin qui
répond (directs d'abord, relais à 1,5 s), revient au direct après trois sondes, ne renvoie jamais une requête en vol ;
un démon trop ancien se dit ; l'identité du lien se réinitialise et se restaure, une VM clonée en tire une neuve.

**Architecture :**
- **Protocole** : `proto/nyris/v1/relay.proto` (neuf, `package nyris.relay.v1`, compilé par `nyris-protocol` dans
  `nyris_protocol::relay::v1`) ; section `// J11c (link.relay.v1)` de `link.proto` ; champs 30 et plus de
  `RemoteHost` et `RemoteHostList` (messages de J11b) ; capacité `link.relay.v1` (`CAP_LINK_RELAY`).
- **Runtime** : `crates/nyris-runtime/src/service.rs` (launchd, systemd `--user`, tâche planifiée Windows) ;
  `crates/nyris-runtime/src/versions.rs` (verdict de versions) ; `client.rs` : `ensure_daemon` préfère le service,
  `ClientError::ResultUnknown`, méthodes du bloc.
- **`nyris-link`** : `tls.rs` (TLS à clé brute épinglée, RFC 7250, côté client et serveur), `paths.rs` (candidats,
  course, sondes, délais, traces).
- **Relais** : crate neuf `crates/nyris-relay` (bibliothèque et binaire `nyris-relay`) : `main.rs`, `lib.rs`,
  `keys.rs`, `routes.rs`, `splice.rs`, `limits.rs` ; il réutilise le passage HTTP (`Origin` → 403, 404) de
  `nyris_link` et `nyris_link::secrets`.
- **Démon** : `crates/nyris-daemon/src/link/{serve.rs,rekey.rs,tailscale.rs,relay_client.rs,versions.rs}` ;
  `link/outbound.rs` (J11b) passe par la course ; `link/devices.rs`, `link/pairing.rs`, `link/offers.rs` (J11b)
  gagnent les routes du relais ; `src/main.rs` lit `--home` (Windows).
- **CLI** : `crates/nyris-cli/src/{serve.rs,supervise.rs}` ; `auth.rs` (J11b) montre les traces.
- **App** : `settings_window/devices.rs` (J11b) : sections « Relais » et diagnostic Tailscale ; `pair_dialog.rs`
  (J11b) : case « Proposer le relais ».
- **Docs** : `docs/relay.md` (neuf), section « Relais » de `docs/security-link.md`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6, protox 0.10, rusqlite 0.44, gpui `=0.3.0`, gpui-kit `1.0.0`.
Posés par J11a1 : `snow` (≥ 0.9.5), `tokio-tungstenite` (feature `handshake` seule : ni `native-tls` ni racines web,
R36), `ring` 0.17.14, `hkdf` 0.13.0, `keyring-core` et les magasins de J10e (R14). Dépendances directes neuves de ce plan, **toutes déjà
au lock** : `rustls` 0.23.49 (nommé au §3 : « `tokio-tungstenite` (MIT) avec `rustls` (déjà au lock) », fournisseur
`ring`, types `rustls::pki_types`), `tokio-rustls` 0.26.6 (Écart 1 ; TLS sous `ws::connect` et `ws::accept` de J11a1,
qui prennent tout flux), `clap` (workspace) pour `nyris-relay` ; noms de l'API de clés brutes de `rustls` relus sur la
version du lock par la tâche 6.
Licences vérifiées par la tâche qui ajoute chaque dépendance (`cargo tree -p <crate> -e normal --prefix none --format
'{p} {l}'`), refus hors MIT, Apache-2.0, BSD, ISC (`ring` : « Apache-2.0 AND ISC », chaque terme admis).

**Spec :** `docs/superpowers/specs/2026-12-28-j11-relay-distant-mobile-design.md`. Sections utilisées : §2 objectif 3 ;
§3 (numéros, crates, outils du système, crédits) ; §5.2 (éléments `relay/admission`, `relay/server`, repli, `secrets
migrate`) ; §5.3 « Copies d'une image » ; §5.4 (TLS vers le relais, navigateurs) ; §5.6 (adresses de `nyris serve`) ;
§5.7 (sources derrière le relais) ; §5.13 ; §5.14 ; §5.15 ; §5.29 lignes `serve`, `nyris-relay` ; §5.31 ligne J11c et
codes ; §6 (surcoût du relais, mémoire du relais, bascule) ; §8 ; §9 (tests nommés ci-dessous) ; §10 J11c ; §11 ;
**§15 R4, R7, R14, R19, R29, R33, R36** (normatifs). Plans amont : `2026-12-28-j11a1-coeur-lien.md`,
`2026-12-28-j11a2-lien-demon.md`, `2026-12-28-j11b-appairage-tunnels.md` (`Offers`, `pairing::register`,
`devices::revoke`, `outbound::open_session`, `RemoteHost`, `pair::offer_loop`, `connect_host`),
`2026-12-24-j8a-socle-cli.md` (`consent`, `output`, seams de test).

**Noms amont.** Les noms de J11a1 sont ceux de son plan (table « Ce que les plans suivants consomment ») et ceux de J11b
ceux de son plan ; J11a2 est écrit en même temps : ses symboles suivis de « (J11a2 …, à relire) » portent le nom de la
spec ; **la tâche 1, Step 0, les relit sur les plans fusionnés et sur `main`, et corrige ce plan (noms seulement) avant
tout code.**

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone en lecture
(`…/scratchpad/refs/orca`) : `src/cli/runtime/serve/supervision/serve-supervisor-brake.ts` (6 échecs en 15 minutes,
délais de 1 s à 30 s, frein gardé par version, `--force`), `src/cli/server/serve-service.ts` et
`src/cli/runtime/serve/supervision/serve-service-unit.ts` (`launchctl bootstrap gui/<uid>`, `systemctl --user`,
`loginctl … --property=Linger`), `src/main/runtime/mobile-cloud-relay/origin-lifecycle/relay-control-race.ts`
(`CONTROL_RACE_STAGGER_MS = 1_500`), `src/cli/specs/serve.ts` (options de `serve`). Le relais d'Orca
(`cloud/apps/relay*`) n'est **pas** repris : Nyris le remplace par une instance sans état. Chaque fichier qui reprend
une valeur le dit en tête ; notices en tâche 10.

**Écarts du plan avec la spec :**
1. Ruling: **`tokio-rustls` 0.26.6 (déjà au lock) devient direct pour `nyris-link` (client vers le relais) et
   `nyris-relay` (serveur), sous les `ws::connect` et `ws::accept` génériques de J11a1** — pourquoi : J11a1 garde
   `tokio-tungstenite` sans fonction TLS (R36) et annonce ce choix ; R36 admet les dépendances transitives de licence
   permise — coût si faux : un `TlsAcceptor` de 40 lignes sur `rustls::ServerConnection`.
2. Ruling: **`--relay-pin` = base64url sans remplissage des 32 octets de `RelayRoute.pin` de J11a1 (SHA-256 du SPKI
   DER de la clé du relais, écart 3 de J11a1), soit 43 caractères ;
   le client vérifie la signature TLS 1.3 par `rustls` avec la clé brute reçue, puis compare son empreinte au pin**
   — pourquoi : une valeur courte se copie à la main ; `rustls` vérifie `CertificateVerify` lui-même (§5.13) — coût si
   faux : aucun.
3. Ruling: **le secret d'admission du relais est dérivé de sa clé (HKDF-SHA256, info `nyris-relay-admission/v1`) ;
   le relais ne garde qu'un élément, `relay/server` ; son espace de noms est l'empreinte du chemin canonique de
   `--data` (règle d'origine du §5.2)** — pourquoi : le §5.2 ne nomme que `relay/server`, et le relais n'a pas de table
   `meta` pour l'espace de noms aléatoire de R15 — coût si faux : changer le secret d'admission impose de changer la
   clé (donc le pin), ce qui est la même opération pour l'utilisateur.
4. Ruling: **le service porte une étiquette par racine de données : `dev.nyris.daemon.<8 hex>` (launchd),
   `nyris-daemon-<8 hex>.service` (systemd), `Nyris\daemon-<8 hex>` (Windows), où `<8 hex>` est le début de SHA-256 du
   chemin canonique de `NYRIS_HOME`** — pourquoi : profils (J11i) et tests à `NYRIS_HOME` temporaire ne touchent
   jamais le service réel — coût si faux : un nom moins lisible dans `launchctl list`.
5. Ruling: **sous Windows la tâche planifiée est écrite en XML (`schtasks /Create /XML`) et lance `nyris-daemon --home
   <NYRIS_HOME>` ; le démon gagne l'option `--home <dossier>`, équivalente à `NYRIS_HOME`** — pourquoi : le
   Planificateur ne pose pas de variable d'environnement et `/TR` est limité à 261 caractères — coût si faux : aucun.
6. Ruling: **`IdentityAction { restore }` relève aussi les appareils révoqués par la réinitialisation restaurée
   (`revoked_by = reset:<n>`), et eux seuls** — pourquoi : sans cela, restaurer une identité ne rend rien aux
   appareils ; la réinitialisation est un geste local, son annulation aussi — coût si faux : un appareil révoqué pour
   une autre raison reste révoqué (test `restore_keeps_other_revocations`).
7. Ruling: **le démon ne coupe jamais un tunnel qui marche pour changer de chemin : ses sondes posent
   `RemoteHost.better_path` et publient `RemoteHostsChanged` ; le client (l'app, J11e) ouvre un tunnel neuf, se
   rattache (R11), puis ferme l'ancien ; la course suivante part du meilleur chemin** — pourquoi : un tunnel est un
   tuyau d'octets du protocole ordinaire (R1) ; seul le client peut rattacher ses flux ; « ouvrir, rattacher, fermer »
   reste l'ordre du §5.14 — coût si faux : la CLI, de vie courte, ne bascule jamais (elle rouvre).
8. Ruling: **une session reçue par la route d'un appareil n'admet que cet appareil (`DeviceProof.device_id` autre →
   `device_unknown`) ; une route d'offre ne mène qu'au canal d'appairage** — pourquoi : défense en profondeur ; une
   route est déjà par appareil (§5.13) — coût si faux : nul.
9. Ruling: **`--bind` absent sur `nyris serve` → adresses classées « Tailscale » (J11a2, puis la règle de la tâche 5) ;
   aucune → refus avec la liste des adresses proposées (« Choisissez une adresse : nyris serve --bind <ip> »), sortie 2 ; jamais une adresse
   du réseau local implicite** — pourquoi : §5.6 « Adresses explicites, jamais de joker », Tailscale proposée en
   premier — coût si faux : un argument de plus sur un serveur sans Tailscale.

## Numéros (table fixe du §10 de la spec, recopiée)

| Ressource | J11a2 | J11b | **J11c** | J11d | J11e | Réserve |
|---|---|---|---|---|---|---|
| `Request` | 260–262, 319 (champ) | 263–272 (269 non utilisé) | **273–275** | 276–282, 312 | 283–289 | 313–318 |
| `Response` | 130–131 | 132–136 (135 non utilisé) | **137** | 138–139, 149 | 140–141 | 150–154 |
| `Event` | 45 | 46–47 | **—** | — | 48–50 | 52–54 |
| `AppCommand` | — | 30 | **—** | — | 31–32 | 33–34 |
| Champs partagés | `Hello.delegation` 17, `HelloAck.link` 18, `Device` 17–26, `Status` 22–23, `Error` 16–17, `TerminalInfo.opened_by` 40, `ClientKind.PEER` 14, `RejectReason` 14–16, `TerminalAttach.observer` 15 | `Hello.tunnel` 18 | **—** | activité de J10 1010–1011 | `TerminalInfo.pilot` 38, `Checkout` 23–24 | voir §3 |
| Migration | `0016_link_hosts.sql` (tout J11) | — | **—** | — | — | — |
| Capacité | `link.v1` | `link.v1` | **`link.relay.v1`** | `notify.v1` | `hosts.v1` | — |

**Requêtes et réponse de J11c :** `Request` 273 `serve_status`, 274 `relay_configure`, 275 `identity_action` (`reset`,
`restore`, `migrate_secrets`) ; `Response` 137 `serve_info`. Aucun événement neuf : l'état du partage et du relais part
par `LinkChanged` (45, J11a2) avec `kinds` `serve` et `relay`, l'état des hôtes par `RemoteHostsChanged` (47, J11b).
Champs ajoutés aux messages de J11b (`link.proto`, aucune règle du coordinateur ne les numérote : J11c prend 30 et plus) :
`RemoteHost.traces` 30, `RemoteHost.better_path` 31, `RemoteHostList.with_traces` 30. `relay.proto` : paquet neuf,
champs 1 et plus.

**Règles de la table** (spec §10) : un plan qui manque de place prend dans la réserve par un amendement écrit dans ce
tableau, dans son propre plan **et** dans la spec, avant tout code ; jamais de débordement sur le bloc d'un autre ; un
numéro pris par un plan amont à sa fusion est renuméroté en tâche 1 avant tout le reste.

**Codes d'erreur de ce plan** (§5.31) : `relay_unreachable`, `relay_pin_mismatch`, `relay_admission_refused`,
`route_unknown`, `host_version`, `secret_store_unavailable`, `bind_wildcard_refused`, `public_refused`, `link_disabled`,
`rate_limited`, `local_only`, `human_required` ; réutilisés : `confirmation_required` (J8).

## Lignes de `docs/features.md` (numéros de `main`)

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 446 `orca serve` (+ `reset-identity`, `restore`, `service …`) | T2, T3, T4 (`identity reset|restore`, `service install|status|uninstall`) | T10 `[x]` |
| 573 démon sans fenêtre | T3 ; fournisseurs de navigateur → J12 ; profil servi → J11i | T10 `[~]` « `nyris serve` (J11c) ; navigateur : J12 ; profils : J11i » |
| 587 `serve` (bind, adresse d'appairage, LAN/Tailscale, public, supervise, service) | T2, T3, T5 | T10 `[x]` |
| 588 Tailscale | T5 | T10 `[x]` |
| 599 profils, export, rollback | T4 (identité du lien) ; profils → J11i | T10 `[~]` « identité du lien sauvegardée et restaurée (J11c) ; profils : J11i » |
| 604 bascule entre chemins | T8 | T10 `[x]` « cœur et démon ; écrans : J11e, J11k2, J11l » |
| 607 `[cloud]` relais géré, approbation | T6, T7 (approbation : J11b) | T10 `[x]` « remplacé : `nyris-relay` auto-hébergé, approbation sans compte (J11b) » |
| 614 versions décalées, mise à jour des serveurs | T9 ; mise à jour des démons gérés → J11f ; canaux → J14 | T10 `[~]` « versions décalées (J11c) ; mise à jour : J11f ; Stable et Nightly : J14 » |
| 622 `[cloud]` appairage par le relais | T7 (offre `--relay`) ; écrans → J11k2, J11l | T10 `[~]` « remplacé : relais auto-hébergé ; écrans : J11k2, J11l » |
| 624 plusieurs hôtes, modifier sans réappairer | T8 (chemins modifiables, J11b `RemoteHostUpdate`) ; écrans → J11k2, J11l | T10 `[~]` « cœur (J11c) ; écrans : J11k2, J11l » |
| 626 `[cloud]` transport relayé E2E | J11a2 (Noise), T6, T7 | T10 `[x]` « remplacé : Noise de bout en bout à travers `nyris-relay` » |
| 682 diagnostic à traces | T8 (traces, `auth status --verbose`) ; écrans → J11k2, J11l | T10 `[~]` « traces dans le démon et la CLI ; écrans : J11k2, J11l » |
| 691, 692, 693 `[cloud]` relais d'Orca, edge, courtier | T6 | T10 `[x]` « remplacés : `nyris-relay`, instance sans état » |
| 696 `[cloud]` contrats | T1 (`relay.proto`) ; `link.proto` : J11a2, J11b ; push : J11d | T10 `[~]` « `relay.proto` ; push : J11d » ; le second fusionné de J11c et J11d le passe à `[x]` |

## Fusion de J11c et J11d (fichiers partagés)

Les deux plans partent de J11b fusionné et tournent ensemble. Le second fusionné garde les lignes des deux (règle de J6).

| Fichier | J11c ajoute | J11d ajoute |
|---|---|---|
| `proto/nyris/v1/link.proto` | section `// J11c (link.relay.v1)` ; `RemoteHost` 30–31, `RemoteHostList` 30 | section `// J11d (notify.v1)` |
| `proto/nyris/v1/daemon.proto` | `Request` 273–275, `Response` 137 | `Request` 276–282, 312, `Response` 138–139, 149 |
| `proto/nyris/v1/relay.proto` | neuf | — |
| `crates/nyris-protocol/{build.rs,src/lib.rs}` | `relay.proto` compilé, `pub mod relay`, `CAP_LINK_RELAY` | `CAP_NOTIFY` |
| `crates/nyris-daemon/src/server.rs` | bras 273–275, `ClientCaps.link_relay`, `mutates()` (274, 275), `forwards()` (`LinkChanged { relay }`) | bras de J11d, `ClientCaps.notify`, `mutates()` |
| `crates/nyris-daemon/src/link/scope.rs` | règles 273–275 | règles de J11d |
| `crates/nyris-daemon/src/link/devices.rs` (J11b) | ligne `// J11c : route du relais` → `relay.remove_route(id)` | ligne `// J11d : notifications` |
| `crates/nyris-daemon/src/link/pairing.rs` (J11b) | `// J11c : route du relais de l'appareil` | (notification « nouvel appareil » vers les téléphones, s'il la sert) |
| `crates/nyris-daemon/src/link/mod.rs` | `pub mod serve, rekey, tailscale, relay_client, versions` | ses modules |
| `crates/nyris-daemon/src/link/rekey.rs` (neuf, J11c) | accroche `// J11d : secrets à migrer` dans `migrate_secrets` | le second fusionné y ajoute `names::notify_auth(id)`, `names::notify_endpoint(id)` et `NOTIFY_VAPID` |
| `crates/nyris-runtime/src/client.rs` | `serve_status`, `relay_configure`, `identity_action`, `ResultUnknown`, `ensure_daemon` par le service | méthodes de J11d, présence |
| `crates/nyris-cli/src/main.rs` | sous-commande `serve` ; option `--home` absente (démon seulement) | ses sous-commandes s'il en a |
| `crates/nyris-app/src/settings_window/devices.rs` (J11b) | `fn section_relay`, ligne de diagnostic Tailscale dans `section_share` | `fn section_notifications` |
| `crates/nyris-link/src/lib.rs` | `pub mod tls, paths` | ses modules s'il en a |
| `Cargo.toml` (workspace) | `rustls`, `tokio-rustls` en dépendances de workspace ; membre `nyris-relay` (déjà couvert par `crates/*`) | `p256` en dépendance de test (R16) |
| `docs/security-link.md` | section « Relais » | sections « ntfy », « UnifiedPush » |
| `THIRD_PARTY_NOTICES.md`, `docs/features.md` | lignes de J11c ; 696 `[~]` | lignes de J11d ; le second passe 696 à `[x]` |

## Carte du parallélisme

Ordre dans ce plan : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10**, un seul agent lourd (J11d tourne à côté avec le sien ;
au plus deux sur la machine).

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{relay.proto,link.proto,daemon.proto}`, `nyris-protocol/{build.rs,src/lib.rs}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{server.rs,link/scope.rs}` |
| 2 | serveur | 2–5 | `nyris-runtime/src/{service.rs,client.rs,lib.rs}`, `nyris-daemon/src/{main.rs,link/{serve.rs,rekey.rs,tailscale.rs,devices.rs,mod.rs}}`, `nyris-cli/src/{serve.rs,supervise.rs,main.rs}`, `nyris-cli/tests/serve.rs`, `nyris-app/src/settings_window/devices.rs` |
| 3 | relais | 6–8 | `crates/nyris-relay/*`, `nyris-link/src/{tls.rs,paths.rs,lib.rs}`, `nyris-daemon/src/link/{relay_client.rs,outbound.rs,pairing.rs,offers.rs,devices.rs,listen.rs}`, `nyris-daemon/tests/relay.rs`, `nyris-cli/src/auth.rs`, `nyris-app/src/{settings_window/devices.rs,pair_dialog.rs}`, `docs/relay.md`, `Cargo.toml` |
| 4 | seule | 9, 10 | `nyris-runtime/src/versions.rs`, `nyris-daemon/src/link/versions.rs`, `nyris-cli/src/output.rs`, corrections, `docs/security-link.md`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`, `nyris-daemon/tests/relay_e2e.rs` |

- Aucun test n'installe un vrai service : `launchctl`, `systemctl`, `loginctl`, `schtasks` sont de faux binaires qui
  enregistrent leurs arguments, désignés par la seam de test `service_tools` (fichier de seams de J8a, lu seulement en
  `cfg(debug_assertions)` et sous `std::env::temp_dir()`).
- Le relais des tests écoute sur `127.0.0.1:0` ; un mandataire TCP de test (dans le test) se place entre le client et
  le chemin direct pour le couper et le rétablir ; faux `tailscale` dans un `PATH` de test.

**Fichiers que J11c crée :** `proto/nyris/v1/relay.proto` ; `crates/nyris-runtime/src/{service.rs,versions.rs}` ;
`crates/nyris-link/src/{tls.rs,paths.rs}` ; `crates/nyris-relay/{Cargo.toml,src/{main.rs,lib.rs,keys.rs,routes.rs,
splice.rs,limits.rs},tests/relay.rs}` ; `crates/nyris-daemon/src/link/{serve.rs,rekey.rs,tailscale.rs,relay_client.rs,
versions.rs}`, `crates/nyris-daemon/tests/{relay.rs,relay_e2e.rs}` ; `crates/nyris-cli/src/{serve.rs,supervise.rs}`,
`crates/nyris-cli/tests/serve.rs` ; `docs/relay.md`.

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J11c.

**Relais** (§5.13, R4)
- « **Rôle** : un binaire Rust (`crates/nyris-relay` : tokio, `tokio-tungstenite`, `rustls`) qui soude un appareil et un
  hôte qui ne se joignent pas directement (4G sans Tailscale). Il remplace le relais d'Orca … par **une instance sans
  état** : ni base, ni compte, ni journal de contenu. »
- « Ruling: **au premier lancement le relais tire un secret d'admission ; `nyris-relay pin` imprime la clé publique
  (`--relay-pin`) et le secret (`--relay-key`) ; l'hôte présente le secret dans `RelayHostHello` ; les appareils n'en
  ont pas besoin** ».
- « Pour chaque appareil (et chaque offre en cours), l'hôte dérive un secret de route (HKDF du secret d'hôte,
  `nyris-route/v1`, identifiant d'appareil ou d'offre) ; `route_id` = SHA-256 de ce secret tronqué à 128 bits, donné à
  l'appareil. » « Ruling: **seul qui connaît le secret d'une route la sert ; une socket qui le prouve reprend la route
  à une socket plus ancienne ; révoquer retire la route de cet appareil seulement** ».
- « Ruling: **le relais sert une clé publique brute (RFC 7250, `rustls` 0.23) ; hôtes et appareils l'épinglent depuis
  l'offre, sans autorité de certification ni certificat** ».
- « **Écoute** : `nyris-relay --bind <adresse> [--port 443] [--data <dossier>]`, `--bind` sans valeur par défaut ; refus
  d'`Origin` et `404` comme le démon. La clé du relais va dans le trousseau de la machine du relais (§5.2), avec le même
  repli ; `--data` n'est utilisé que par le repli. »
- « **Limites** : 20 connexions par minute et par adresse source, 16 sessions par route, 10 Mio/s par session, messages
  de 64 Kio, 10 s pour que l'hôte accepte, 120 s d'inactivité, 1 000 sessions en tout. Journal : connexions et refus
  avec la route tronquée, jamais un octet de contenu. »
- « **Contrat** : `proto/nyris/v1/relay.proto`, paquet `nyris.relay.v1` … ; le flux soudé ne porte que des messages
  binaires opaques. » R4 : « messages préfixés `Relay` ».
- « **Côté hôte** : … `nyris serve --relay <url> --relay-pin <clé> --relay-key-stdin` (le secret se lit sur l'entrée
  standard, jamais en argument) ; le démon tient la socket de contrôle, se reconnecte de 1 s à 60 s. »
- R19 : « Pour une session relayée, la « source » est le `route_id` ; plafond global de 60 poignées de main par minute
  pour l'ensemble des sessions relayées ; la suspension de l'appairage compte les sources ainsi définies. »
- §5.4 : « Ruling: **pas de TLS sur un chemin direct ; TLS (`rustls`, clé publique brute épinglée, RFC 7250) seulement
  vers un relais** ».

**Chemins** (§5.14)
- « directs d'abord, décalés de 250 ms ; relais à 1,5 s (valeur d'Orca `CONTROL_RACE_STAGGER_MS`) si aucun direct n'a
  répondu, tout de suite si le dernier lien réussi était relayé. » ; « sur un lien relayé, une sonde directe toutes les
  60 s ; bascule après 3 sondes de suite plus rapides que le relais et au moins 30 s sur le relais. »
- « Ruling: **une requête en vol sur l'ancien chemin n'est jamais renvoyée : son résultat est « inconnu », montré tel
  quel, sauf les envois dédoublonnés (§5.5)** » ; « **Reconnexion** : aucun budget qui abandonne ; délais de 0,5 s à
  30 s ; reprise immédiate au retour au premier plan (téléphone) ou au réveil. »
- « un chemin faux échoue à la poignée de main, jamais en silence. » ; « chaque tentative porte un identifiant de trace
  court (8 caractères) ».

**Serveur et service** (§5.15, R7, R33)
- « **`nyris serve [--bind <ip>]… [--port] [--allow-public] [--bind-any] [--relay … --relay-pin …
  --relay-key-stdin] [--pairing-address <adresse>] [--supervise] [--no-pairing] [--grant-desktop-control
  <appareil>]`** : allume le partage (lance le démon s'il ne tourne pas), imprime adresses et une offre (QR en
  demi-blocs, lien), reste au premier plan jusqu'à Ctrl-C. » (`--grant-desktop-control` : J11e.)
- « Le service n'imprime jamais d'offre : `nyris pair` en crée une. » ; « sous Linux, `install` dit si le *lingering*
  est actif » ; « **Supervision** (`--supervise`, Orca) : relance à délais croissants ; 6 échecs en 15 minutes → arrêt
  jusqu'à `--force`. »
- R7 : « J11c tâche 2 l'écrit pour les trois OS (agent launchd chargé par `launchctl bootstrap gui/<uid>`, ou
  `user/<uid>` sans session graphique ; unité `systemd --user` ; tâche planifiée Windows à l'ouverture de session) et
  `ensure_daemon` le préfère quand il est installé ». R33 : « Ctrl-C sur `nyris serve` éteint le partage, sauf si le
  service porte le partage. »
- « Ruling: **une adresse n'est « Tailscale » que si `tailscale status --json` la liste dans `Self.TailscaleIPs` ou si
  son interface est celle de Tailscale ; sinon « réseau privé 100.64/10 »** » ; « La CLI est cherchée dans le `PATH`
  puis dans l'app macOS ; le nom MagicDNS s'ajoute aux chemins. Diagnostic : « Tailscale non détecté », « interface
  arrêtée », rappel des ACL. »
- « **Versions décalées** (l. 614) : un hôte sans une capacité ou d'une version de protocole refusée s'affiche « Démon
  trop ancien sur <machine> » avec l'action possible … ; un client trop ancien pour un hôte reçoit `HelloRejected {
  UNSUPPORTED_VERSION }` et le dit. »
- `pair`, `serve` (hors lecture) et `serve identity …` « exigent qu'un humain réponde (test de J8), sinon 3 ».

**Secrets et identité** (§5.2, §5.3, R14, R29)
- « **Repli.** … le démon passe au fichier `<NYRIS_HOME>/link/secrets` (0600, dossier 0700) et le dit … ; il ne repasse
  jamais seul d'un magasin à l'autre ; `nyris serve secrets migrate` (local, humain) déplace les secrets vers le
  trousseau quand il revient ».
- « **Copies d'une image** (VM clonées) : `NYRIS_INSTANCE_ID` dans l'environnement du démon ; une valeur différente de
  la valeur enregistrée tire une nouvelle identité et révoque les appareils de cette copie ; `nyris serve identity
  reset` (local, humain) fait de même à la demande ; l'ancienne identité est gardée (5 dernières) sous
  `link/backup/<n>/…` dans le magasin de secrets ; `nyris serve identity restore` la remet. »
- Aucun secret (clé du relais, secret d'admission, secret d'hôte, secret de route) en base, dans un journal, un
  argument de processus ou une variable d'environnement : tout passe par `nyris_link::secrets` (trousseau du système,
  repli fichier dit). URL et pin du relais vont dans `daemon_settings` (`relay.url`, `relay.pin`) : ce ne sont pas des
  secrets. « les identifiants d'appareil et de route sont tronqués à 8 caractères dans les journaux. »

**Interface**
- Direction « Atelier » : graphite `#0e0f11`, barre de gauche `#121316`, **un seul accent ambre `#e0a458`** (focus,
  non-lu, setup en cours, ligne de dépôt) ; « Rien d'autre n'est ambre : ni le QR, ni une machine connectée, ni le
  relais. » ; textes en français ; **toute taille fixe passe par `nyris_ui::zoom::scaled`** ; état en icône **et** en
  mot, jamais par la couleur seule.

**Machine et tests** (portes de J9a)
- Au plus deux agents lourds ; `uptime` avant toute construction lourde.
- Portes de chaque tâche : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` ;
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p <crates> -- --test-threads=3 <filtres>` ;
  `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` ; `cargo fmt --all --check`.
- **Porte Windows** (tâches qui touchent le démon ou `service.rs`) : faux compilateur C et clippy de `nyris-daemon`
  (et de `nyris-runtime` en tâche 2) pour `x86_64-pc-windows-msvc`, forme exacte de J9a ; cible absente → noté.
- Aucun processus laissé (relais, démons, superviseur arrêtés à la fin de chaque test) ; attentes à échéance
  (`test_support::until`), jamais de `sleep` fixe ; horloge simulée pour 250 ms, 1,5 s, 60 s, 30 s, 15 min.
- Aucun code GPL lu ; **aucune commande réseau** hors de la boucle locale ; jamais le vrai trousseau
  (`NYRIS_SECRET_STORE=file`), jamais un vrai `tailscaled`, jamais un vrai gestionnaire de services.

## Review Focus

1. **Le relais comme relais gratuit** : `/v1/host` sans secret d'admission, avec un faux, ou avec le bon rejoué
   ailleurs sans TLS épinglé → refusé, aucune route déclarée. → tâche 6 (`relay_admission`).
2. **Un appareil révoqué ou un curieux qui se fait passer pour l'hôte** : il connaît un `route_id` mais pas le secret →
   il ne déclare ni ne reprend la route ; révoquer A retire la route de A, B passe encore ; une session arrivée par la
   route de A qui présente l'appareil B → `device_unknown`. → tâches 6, 7 (`route_takeover_needs_secret`,
   `revoke_removes_own_route`, `route_admits_its_device_only`).
3. **Le relais lit le trafic** : une chaîne connue tapée dans un terminal n'apparaît dans aucun octet vu par le relais
   ni dans son journal. → tâche 7 (`relay_splice_never_plaintext`), tâche 6 (`relay_logs_no_bytes`).
4. **Une bascule qui rejoue une mutation** : un `TerminalInput` en vol à la coupure du chemin direct → « résultat
   inconnu », les octets arrivent au plus une fois ; le terminal se rattache par instantané. → tâche 8
   (`route_failover`).
5. **Un relais d'un autre** : TLS vers un relais dont la clé ne correspond pas au pin → `relay_pin_mismatch` avant tout
   message ; un client qui n'accepte qu'un certificat X.509 échoue. → tâche 7 (`relay_pin_mismatch_refused`), tâche 6
   (`raw_key_tls_only`).
6. **Un secret qui fuit par la ligne de commande** : `nyris serve --relay-key <secret>` refusé sans écho ; le secret lu
   sur stdin n'apparaît ni dans `ps`, ni dans le journal, ni en base ; le service n'imprime jamais d'offre. → tâche 3
   (`serve_relay_key_argument_refused`, `serve_relay_key_stdin_not_leaked`), tâche 2 (`service_never_prints_offer`).

---

### Task 1 : contrat `link.relay.v1` et `relay.proto` (seule)

**Files :** Create `proto/nyris/v1/relay.proto` ; Modify `proto/nyris/v1/{link.proto,daemon.proto}`,
`crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/{server.rs,link/scope.rs}` ; Test : `#[cfg(test)]` de `nyris-protocol/src/lib.rs`,
`client.rs`, `server.rs`, `scope.rs`.

**Interfaces :**
- Consumes : `link.proto` et `RemoteHost`, `RemoteHostList` (J11b T1) ; `LinkChanged` (J11a2 T1) ; `rule`, `Rule`
  (J11a2 T4) ; `local_human` (J11b T1) ; `ClientCaps`, `forwards`, `mutates`, `dispatch`, `require`.
- Produces :
  - `relay.proto` (`syntax = "proto3"; package nyris.relay.v1;`, en tête : « Contrôle du relais `nyris-relay` ; jamais
    dans `Envelope` ; une trame `RelayFrame` par message WebSocket binaire sur `/v1/host` et en tête de `/v1/accept` ;
    le flux soudé ne porte que des messages binaires opaques ») :
    - `RelayFrame { oneof kind { RelayHostHello host_hello = 1; RelayRouteAdd route_add = 2; RelayRouteAdded
      route_added = 3; RelayRouteRemove route_remove = 4; RelayIncoming incoming = 5; RelayAccept accept = 6;
      RelayRefused refused = 7; } }` ;
    - `RelayHostHello { bytes admission = 1; uint32 version = 2; }` ; `RelayRouteAdd { bytes route_secret = 1; }` ;
      `RelayRouteAdded { bytes route_id = 1; }` ; `RelayRouteRemove { bytes route_id = 1; }` ; `RelayIncoming { bytes
      session = 1; bytes route_id = 2; }` ; `RelayAccept { bytes session = 1; }` ; `RelayRefused { string code = 1;
      string message = 2; }` (`relay_admission_refused`, `route_unknown`, `rate_limited`).
  - `link.proto`, section `// J11c (link.relay.v1)` :
    - `ServeStatus {}` ; `ServeInfo { bool sharing = 1; repeated string bound = 2; uint32 port = 3; bool allow_public =
      4; bool bind_any = 5; ServiceState service = 6; RelayState relay = 7; TailscaleInfo tailscale = 8; string
      secret_store = 9; string host_id = 10; string machine_name = 11; bool instance_reset = 12; uint32
      identity_backups = 13; }` ;
    - `ServiceState { string manager = 1; bool installed = 2; bool running = 3; string lingering = 4; bool
      carries_sharing = 5; string label = 6; }` (`manager` : `launchd`, `systemd`, `schtasks`, `""` ; `lingering` :
      `yes`, `no`, `unknown`, `""`) ;
    - `RelayState { bool configured = 1; string url = 2; string pin = 3; string state = 4; uint32 routes = 5; uint32
      latency_ms = 6; string error = 7; int64 since_ms = 8; }` (`state` : `off`, `connecting`, `connected`, `refused`) ;
    - `TailscaleInfo { bool detected = 1; bool running = 2; repeated string ips = 3; string magic_dns = 4; string
      diagnostic = 5; }` ;
    - `RelayConfigure { oneof action { RelaySet set = 1; bool clear = 2; bool test = 3; } }` ; `RelaySet { string url
      = 1; string pin = 2; bytes admission = 3; }` (réponse `ServeInfo`) ;
    - `IdentityAction { oneof action { bool reset = 1; bool restore = 2; bool migrate_secrets = 3; } }` (réponse
      `ServeInfo`) ;
    - `ConnTrace { string trace_id = 1; string path = 2; string address = 3; string step = 4; uint32 duration_ms = 5;
      string error = 6; int64 at_ms = 7; }` (`path` : `direct`, `tailscale`, `relay` ; `step` : `tcp`, `tls`, `noise`,
      `hello`) ;
    - dans les messages de J11b : `RemoteHost { … repeated ConnTrace traces = 30; string better_path = 31; }`,
      `RemoteHostList { … bool with_traces = 30; }`.
  - `daemon.proto` : `Request` 273 `ServeStatus serve_status`, 274 `RelayConfigure relay_configure`, 275
    `IdentityAction identity_action` ; `Response` 137 `ServeInfo serve_info` ; commentaire de `HelloAck.capabilities`
    pour `link.relay.v1`.
  - `nyris-protocol` : `build.rs` compile `relay.proto` ; `pub mod relay { pub mod v1 { … } }` ; `pub const
    CAP_LINK_RELAY: &str = "link.relay.v1";`.
  - `scope.rs` (R5) : `serve_status` → `Read` ; `relay_configure`, `identity_action` (toutes) → `LocalOnly` ; local :
    `relay_configure { set, clear }` et `identity_action` exigent `local_human`, `relay_configure { test }` non.
  - `server.rs` : `CAPABILITIES` gagne `CAP_LINK_RELAY` ; `ClientCaps.link_relay` ; `forwards()` : `LinkChanged` dont
    `kinds` ne contient que `relay` ou `serve` aux seuls clients `link_relay` ; `mutates()` gagne 274 (`set`, `clear`)
    et 275 ; bras `unsupported` (« not yet ») jusqu'aux tâches 3, 4, 7.
  - `client.rs` (chacune `require(CAP_LINK_RELAY)`) : `serve_status(&self) -> Result<v1::ServeInfo, ClientError>` ;
    `relay_configure(&self, req: v1::RelayConfigure) -> Result<v1::ServeInfo, _>` ; `identity_action(&self, req:
    v1::IdentityAction) -> Result<v1::ServeInfo, _>` ; `handshake` annonce `CAP_LINK_RELAY` pour `Desktop` et `Cli`.
- [ ] **Step 0 : noms amont et numéros libres.** Relire les plans J11a1, J11a2, J11b fusionnés et `main` ; remplacer
  les noms « à relire ». `grep -nE "= (27[3-5]);|= 137;" proto/nyris/v1/daemon.proto` ; champs 30–31 de `RemoteHost`,
  30 de `RemoteHostList` dans `link.proto` → libres ; sinon renuméroter et mettre à jour les tables avant tout.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `relay_frames_roundtrip` (chaque variante de `RelayFrame`) ; `serve_info_roundtrip` ;
    `remote_host_traces_roundtrip` (un `RemoteHost` de J11b encodé sans traces → `traces` vide).
  - `scope.rs` : `scope_rule_exhaustive` (lignes de J11c de R5).
  - `client.rs` : `relay_methods_need_cap`.
  - `server.rs` : `hello_ack_announces_relay_cap` ; `relay_changed_only_to_relay_clients`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p
  nyris-daemon -- --test-threads=3 relay_frames serve_info remote_host_traces scope_rule_exhaustive relay_methods
  hello_ack_announces_relay relay_changed` → FAIL.
- [ ] **Step 3 :** écrire les protos, la constante, les règles, les bras, les méthodes.
- [ ] **Step 4 :** même commande → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « protocole : relay.proto (nyris.relay.v1), bloc J11c, capacité link.relay.v1 ».

### Task 2 : service utilisateur des trois OS (R7), `ensure_daemon` qui le préfère

**Files :** Create `crates/nyris-runtime/src/service.rs` ; Modify `crates/nyris-runtime/src/{lib.rs,client.rs,
paths.rs}`, `crates/nyris-daemon/src/main.rs` (`--home`), `crates/nyris-cli/src/{main.rs,serve.rs}` (verbes `service`
seuls), `crates/nyris-daemon/src/link/serve.rs` (lecture de l'état) ; Test : `#[cfg(test)]` de `service.rs`,
`client.rs`, `crates/nyris-cli/tests/serve.rs`.

**Interfaces :**
- Consumes : `Paths` (`data_dir` = `NYRIS_HOME`), `daemon_binary`, `ensure_daemon_with`, `spawn_detached`, `START_LIMIT`
  (`client.rs`) ; seams de test de J8a (`write_test_seams`, J8a T4), qui gagnent `service_tools` ; `consent::human`
  (J8a) ;
  `LinkSettingsSet` (J11a2 T8).
- Produces (`service.rs`, en-tête : Orca `serve-service.ts`, `serve-service-unit.ts`) :
  - `pub enum Manager { Launchd, Systemd, Schtasks }` ; `pub fn manager() -> Option<Manager>` (macOS, Linux avec
    `systemctl`, Windows ; sinon `None`) ; `pub fn label(home: &Path) -> String` (Écart 4) ;
  - pures : `pub fn launchd_plist(daemon: &Path, home: &Path) -> String` (`Label`, `ProgramArguments` = `[daemon]`,
    `EnvironmentVariables` = `{NYRIS_HOME}`, `RunAtLoad` vrai, `KeepAlive` = `{SuccessfulExit: false}` (un `daemon stop`
    reste arrêté), sorties vers `/dev/null`) ; `pub fn systemd_unit(daemon: &Path, home: &Path) -> String`
    (`ExecStart=` cité, `Environment=NYRIS_HOME=` cité, `Restart=on-failure`, `WantedBy=default.target`) ; `pub fn
    task_xml(daemon: &Path, home: &Path, user: &str) -> String` (déclencheur à l'ouverture de session de `user`,
    `LeastPrivilege`, `ExecutionTimeLimit PT0S`, relance sur échec, `Exec { Command: daemon, Arguments: --home
    "<home>" }`, Écart 5) ; `pub fn parse_linger(out: &str) -> Option<bool>` (`Linger=yes|no`) ; `pub fn
    parse_launchd_print(out: &str) -> (bool /* running */, Option<u32>)` ; `pub fn parse_systemd_show(out: &str) ->
    (bool, Option<u32>)` ; `pub fn parse_schtasks_csv(out: &str) -> bool` ;
  - `pub fn launchd_domain(uid: u32, gui: bool) -> String` (`gui/<uid>`, sans session graphique `user/<uid>`, R7) ;
  - `pub struct ServiceStatus { pub manager: Option<Manager>, pub installed: bool, pub running: bool, pub lingering:
    Option<bool>, pub label: String }` ; `pub fn status(paths: &Paths) -> io::Result<ServiceStatus>` ; `pub fn
    install(paths: &Paths, daemon: &Path) -> io::Result<ServiceStatus>` (fichier écrit 0644 dans
    `~/Library/LaunchAgents/`, `~/.config/systemd/user/` ou un fichier XML temporaire ; puis `launchctl bootout` (sans
    erreur si absent) et `launchctl bootstrap <domaine> <plist>`, `systemctl --user daemon-reload`, `enable`,
    `restart`, `schtasks /Create /TN <label> /XML <fichier> /F` puis `/Run`) ; `pub fn uninstall(paths) ->
    io::Result<()>` ; `pub fn start(paths) -> io::Result<bool>` (`launchctl kickstart`, `systemctl --user start`,
    `schtasks /Run` ; faux si non installé) ; outils cherchés à leur chemin système (`/bin/launchctl`,
    `/usr/bin/systemctl`, `/usr/bin/loginctl`, `%SystemRoot%\System32\schtasks.exe`), remplacés par la seam
    `service_tools` en test ; arguments en tableau, jamais de shell.
  - `client.rs` : `ensure_daemon_with` : démon absent et `service::status(paths).installed` → `service::start` puis la
    même attente que `spawn_daemon` (repli sur `spawn_daemon` si `start` échoue, une ligne au journal du client).
  - démon `main.rs` : `--home <dossier>` lu avant `Paths::resolve` (équivaut à `NYRIS_HOME`) ; tout autre argument →
    erreur et sortie 2.
  - CLI `serve.rs` : `nyris serve service install|status|uninstall [--json]` : `install` et `uninstall` exigent
    `consent::human` (sinon `human_required`, 3) ; `install` écrit `serve.service_sharing = true` (le service porte le
    partage, R33) par `LinkSettingsSet`, n'allume pas d'offre, et sous Linux dit « Le service s'arrêtera à la
    déconnexion : sudo loginctl enable-linger <utilisateur> » si `lingering == Some(false)` ; `status` : gestionnaire,
    installé, actif, *lingering*, partage porté ; plateforme sans gestionnaire → « Pas de service utilisateur sur cette
    plateforme », sortie 2.
  - `link/serve.rs` : `pub(crate) fn service_state(paths: &Paths) -> v1::ServiceState` (lu par `ServeInfo`, tâche 3).
- [ ] **Step 1 : tests rouges** :
  - `service.rs` : `plist_golden`, `systemd_unit_golden`, `task_xml_golden` (chemins avec espaces et guillemets cités) ;
    `label_per_home` (deux `NYRIS_HOME` → deux étiquettes ; la même → la même) ; `linger_parsed` ;
    `launchd_domain_without_gui` ; `launchd_print_parsed`, `systemd_show_parsed`, `schtasks_csv_parsed`.
  - `client.rs` : `ensure_daemon_prefers_service` (seam `service_tools` vers de faux outils qui notent leurs arguments ;
    service « installé » → `launchctl kickstart …` (ou `systemctl --user start …`) appelé, `spawn_detached` jamais) ;
    `ensure_daemon_falls_back_to_spawn`.
  - `crates/nyris-cli/tests/serve.rs` : `serve_service_install` (§9 : faux outils, `HOME` temporaire → fichier écrit à
    sa place avec le contenu du golden, `bootstrap gui/<uid>` puis `status` → installé, actif ; `uninstall` → fichier
    retiré, `bootout` appelé ; sous Linux `enable-linger` conseillé quand `Linger=no`) ; `service_needs_human`
    (sortie 3) ; `service_never_prints_offer` (après `install`, journal du démon et sortie : aucun `nyris://pair`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-cli` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-cli -- --test-threads=3 plist_
  systemd_ task_xml label_per linger_ launchd_ schtasks_ ensure_daemon_ serve_service service_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows (`nyris-runtime` et `nyris-daemon`).
- [ ] **Step 5 :** commit « runtime : service utilisateur (launchd, systemd --user, tâche planifiée) préféré par
  ensure_daemon ».

### Task 3 : `nyris serve`, offre au premier plan, supervision

**Files :** Create `crates/nyris-cli/src/supervise.rs`, `crates/nyris-cli/tests/serve.rs` (suite) ; Modify
`crates/nyris-cli/src/{serve.rs,main.rs,output.rs}`, `crates/nyris-daemon/src/{server.rs,link/serve.rs}` ; Test :
`#[cfg(test)]` de `supervise.rs`, `serve.rs`, `tests/serve.rs`.

**Interfaces :**
- Consumes : `LinkSettingsSet` (`enabled`, adresses, `port`, `allow_public`, `bind_any`, boucle locale écrite) et
  `LinkSettings` (J11a2 T7–T8, noms à relire) ; `pair::offer_loop`, `qr::half_blocks` (J11b T8, T2) ;
  `relay_configure` (tâche 1, servi en tâche 7) ; `service::status` (tâche 2) ; adresses candidates classées
  `tailscale` (J11a2 T7, à relire ; la tâche 5 resserre ce classement) pour `--bind` absent (Écart 9) ;
  `consent::human` ; `daemon_binary`.
- Produces :
  - `link/serve.rs` : bras `serve_status` → `ServeInfo` (partage, adresses liées, port, options, service, relais (tâche
    7), Tailscale (tâche 5), magasin de secrets, `host_id`, `machine_name`, `instance_reset`, sauvegardes (tâche 4)).
  - CLI `serve.rs` (en-tête : Orca `src/cli/specs/serve.ts`) : `nyris serve [--bind <ip>]… [--port <n>] [--allow-public]
    [--bind-any] [--relay <url> --relay-pin <pin> --relay-key-stdin] [--pairing-address <adresse>] [--supervise
    [--force]] [--no-pairing] [--json]` :
    - dans l'ordre : option `--relay-key <x>` (cachée) → refus `relay_key_argument_refused`, « Le secret du relais ne
      passe jamais en argument : --relay-key-stdin », sortie 2, la valeur jamais écrite ; `consent::human` faux →
      `human_required` (3) ; démon lancé s'il ne tourne pas (`ensure_daemon`) ; `--bind` absent → Écart 9 ;
      `LinkSettingsSet` ; `--relay*` → secret lu sur stdin (une ligne, blancs retirés, jamais affiché) puis
      `relay_configure { set }` ;
    - imprime « Nyris partage cette machine sur <adresses>:<port> », les avertissements écrits (`--bind-any`,
      `--allow-public`), puis, sauf `--no-pairing`, une offre par `pair::offer_loop` (chemin direct = `--pairing-address`
      s'il est posé, par exemple le nom MagicDNS) : QR en demi-blocs, lien, « Expire dans 5 min » ; une offre neuve
      après chaque appairage réussi tant que la commande tourne ;
    - Ctrl-C (R33) : `ServeInfo.service.carries_sharing` → le partage reste (« Le service garde le partage ») ; sinon
      `LinkSettingsSet { enabled: false }` ; sortie 0.
  - `supervise.rs` (en-tête : Orca `serve-supervisor-brake.ts`) : `pub(crate) const WINDOW: Duration = 15 min; pub(crate)
    const LIMIT: usize = 6; pub(crate) const BACKOFF_BASE: Duration = 1 s; pub(crate) const BACKOFF_MAX: Duration =
    30 s;` ; `pub(crate) struct Brake { build: String, failures: Vec<i64>, gave_up: Option<i64> }` (fichier
    `<NYRIS_HOME>/serve-supervisor.json`, remis à zéro quand la version du démon change) ; `pub(crate) enum Decision {
    Restart(Duration), GiveUp }` ; `pub(crate) fn decide(brake: &mut Brake, now_ms: i64) -> Decision` (pur : échecs hors
    fenêtre oubliés ; 6 dans la fenêtre → `GiveUp` ; sinon délai 1 s doublé jusqu'à 30 s) ; `pub(crate) async fn
    run(paths, daemon: &Path, force: bool) -> Result<(), Failure>` : démon déjà lancé hors supervision → « Un démon
    tourne déjà : nyris daemon stop, puis nyris serve --supervise » ; frein posé sans `--force` → « Nyris s'est arrêté
    6 fois en 15 minutes : réparez la cause, puis nyris serve --supervise --force » (sortie 1) ; `--force` → frein
    retiré ; démon lancé en enfant (entrées et sorties nulles), attendu ; sortie 0 après `Shutdown` → fin ; autre sortie
    → `decide`.
- [ ] **Step 1 : tests rouges** :
  - `supervise.rs` (pur) : `supervise_backoff_and_give_up` (délais 1, 2, 4, 8, 16, 30 s ; 6ᵉ échec en 15 min →
    `GiveUp`) ; `brake_reset_on_new_build` ; `old_failures_forgotten`.
  - `tests/serve.rs` (`assert_cmd`, démon réel, pseudo-terminal) : `serve_without_human_exits_3` ;
    `serve_bind_loopback_prints_offer` (`--bind 127.0.0.1` : adresse, QR et lien imprimés ; Ctrl-C → `link_settings`
    relu : partage éteint) ; `serve_ctrl_c_keeps_service_sharing` (R33 : service « installé » portant le partage →
    partage gardé) ; `serve_relay_key_argument_refused` (§9 : sortie 2, la valeur absente de stdout et stderr) ;
    `serve_relay_key_stdin_not_leaked` (secret sur stdin → ni `ps` du test, ni journal, ni base ne le contiennent) ;
    `serve_no_bind_without_tailscale_refused` (faux `tailscale` absent → liste des candidats, sortie 2) ;
    `serve_wildcard_needs_bind_any` (`--bind 0.0.0.0` sans `--bind-any` → `bind_wildcard_refused`) ;
    `serve_status_json` ; `supervise_restarts_daemon` (`NYRIS_DAEMON_BIN` vers un faux démon qui sort en 1 → relancé
    deux fois, horloge du test ; frein écrit) ; `supervise_force_clears`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli -p nyris-daemon --
  --test-threads=3 supervise_ brake_ old_failures serve_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « cli : nyris serve, offre au premier plan, supervision ».

### Task 4 : identité du lien (réinitialiser, restaurer, copies d'image) et `secrets migrate`

**Files :** Create `crates/nyris-daemon/src/link/rekey.rs` ; Modify `crates/nyris-daemon/src/{server.rs,link/{mod.rs,
devices.rs,serve.rs}}`, `crates/nyris-cli/src/serve.rs` ; Test : `#[cfg(test)]` de `rekey.rs`,
`crates/nyris-daemon/tests/relay.rs` (scénarios d'identité), `crates/nyris-cli/tests/serve.rs`.

**Interfaces :**
- Consumes : identité de l'hôte (`link/host-static`, `link/host-secret`) et son chargement (J11a2, à relire :
  `link::identity`) ; `secrets::{SecretStore, Keychain, FileStore, StoreKind, open_store, migrate, names::{HOST_STATIC,
  HOST_SECRET, MACHINE_KEY, RELAY_ADMISSION, backup}}` (J11a1 T6) ; `noise::HostStatic` (J11a1 T2) ;
  `LinkSettings.secret_store` (J11a2) ; table `meta` (J0) ; `devices::revoke` et `RevokedBy::Reset` (J11b T4) ;
  `Sessions` (J11a2) ;
  `RelayClient::redeclare` (tâche 7, accroche posée ici, vide jusque-là).
- Produces (`rekey.rs`) :
  - `pub(crate) const BACKUPS: u8 = 5;` ; génération `g` croissante gardée dans `meta` (`link.identity_generation`) ;
    `pub(crate) fn slot(g: u32) -> u8` (`((g - 1) % 5) + 1`) ; `pub(crate) async fn reset(state, cause: ResetCause) ->
    Result<u32 /* g */, v1::Error>` (`ResetCause::{Asked, Instance}`) dans l'ordre : identité courante copiée sous
    `names::backup(slot(g), HOST_STATIC)` et `…(slot(g), HOST_SECRET)` (la sixième écrase la plus ancienne) ;
    `HostStatic::generate` et secret d'hôte neufs ; appareils non révoqués → `revoke(…, Reset(g))` (`revoked_by =
    reset:<g>`, `revoked_locally = 1`) ; offres
    annulées ; sessions fermées ; `redeclare` ; `LinkChanged { serve, devices }` ; une ligne au journal (« Identité du
    lien renouvelée (<cause>) : <k> appareils révoqués ») ;
  - `pub(crate) async fn restore(state) -> Result<(), v1::Error>` : aucune sauvegarde → `invalid_argument` « Aucune
    identité sauvegardée » ; sinon la sauvegarde de la dernière génération `g` remise (l'identité courante prend son
    emplacement, génération `g + 1`) ; appareils de `revoked_by = reset:<g>` relevés (Écart 6), les autres jamais ;
  - `pub(crate) fn check_instance(state, env: Option<&str>)` (au démarrage, avant l'écoute) : `meta`
    `link.instance_id` absent → écrit ; présent et différent → `reset(Instance)`, `ServeInfo.instance_reset` vrai
    jusqu'au prochain `ServeStatus` ; `env` absent → rien ;
  - `pub(crate) async fn migrate_secrets(state) -> Result<(), v1::Error>` : magasin courant déjà le trousseau → `Ok` ;
    trousseau injoignable → `secret_store_unavailable` ; sinon `secrets::migrate(file, keychain, &noms)` où `noms` =
    `HOST_STATIC`, `HOST_SECRET`, `MACHINE_KEY`, `RELAY_ADMISSION`, les dix `backup(1..=5, …)` et ceux de J11d
    (`notify/*` des appareils, par l'accroche `// J11d : secrets à migrer`) ; `StoreKind::Keychain` gardé dans `meta`,
    `LinkSettings.secret_store = "keychain"` ; un échec en cours laisse le fichier intact.
  - Bras `identity_action` (`LocalOnly` + `local_human`).
  - CLI : `nyris serve identity reset [--yes]` (humain ; question « Tous les appareils devront être réappairés.
    Continuer ? » sauf `--yes`), `nyris serve identity restore`, `nyris serve secrets migrate` (R29).
- [ ] **Step 1 : tests rouges** :
  - `rekey.rs` : `identity_backups_keep_5` ; `restore_without_backup`.
  - `tests/relay.rs` (démon réel, `NYRIS_SECRET_STORE=file`) : `identity_reset_revokes_and_backs_up` (deux appareils
    appairés → révoqués `reset:1`, clé statique neuve, ancienne sous `link/backup/1/`) ;
    `identity_restore_unrevokes_only_reset` (`restore_keeps_other_revocations` : un appareil révoqué par l'hôte avant
    reste révoqué ; ceux de `reset:1` reviennent ; l'ancienne clé statique redevient l'épinglée) ;
    `instance_id_change_resets` (démon lancé avec `NYRIS_INSTANCE_ID=a`, appareil appairé, relancé avec `b` → appareil
    révoqué, `instance_reset` vu une fois) ; `secrets_migrate_file_to_keychain` (« trousseau » de test de J11a1 T6,
    `KeyringOps` en mémoire → éléments déplacés, fichier vidé) ; `secret_store_never_switches_alone` (trousseau de test
    joignable au redémarrage → magasin resté `file`) ; `secret_store_file_fallback` (§9, repris de J11a1 côté démon :
    `NYRIS_SECRET_STORE=file` → `ServeInfo.secret_store == "file"`).
  - `tests/serve.rs` : `identity_cli_needs_human` ; `secrets_migrate_cli_needs_human`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 identity_ restore_ instance_id secrets_migrate secret_store_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « lien : réinitialiser et restaurer l'identité, copies d'image, secrets migrate ».

### Task 5 : Tailscale reconnu par sa liste d'adresses, diagnostic

**Files :** Create `crates/nyris-daemon/src/link/tailscale.rs` ; Modify `crates/nyris-daemon/src/link/{mod.rs,serve.rs,
offers.rs}`, le classement des adresses de J11a2 (`link/addrs.rs`, à relire), `crates/nyris-app/src/settings_window/
devices.rs` ; Test : `#[cfg(test)]` de `tailscale.rs`, du classement, `devices.rs` (app), `tests/relay.rs`.

**Interfaces :**
- Consumes : relecture des interfaces toutes les 30 s et classement des adresses candidates (J11a2 T7, à relire :
  `Candidate { addr, kind, iface }`) ; `Offers::create` (J11b T2) ; `section_share` (J11b T9).
- Produces (`tailscale.rs`) :
  - `pub(crate) fn locate(path_env: &OsStr) -> Option<PathBuf>` : `tailscale` dans le `PATH`, puis
    `/Applications/Tailscale.app/Contents/MacOS/Tailscale` sous macOS ;
  - `pub(crate) struct TsStatus { pub running: bool, pub ips: Vec<IpAddr>, pub dns_name: Option<String> }` ;
    `pub(crate) fn parse_status(json: &[u8]) -> Option<TsStatus>` (pur : `BackendState == "Running"`,
    `Self.TailscaleIPs`, `Self.DNSName` sans le point final) ; `pub(crate) async fn status(bin: &Path) ->
    Option<TsStatus>` (`tailscale status --json`, 3 s, entrée nulle, environnement réduit à `PATH` et `HOME`) ;
  - `pub(crate) fn is_tailscale(addr: IpAddr, iface: &str, ts: Option<&TsStatus>) -> bool` (pur : listée dans
    `ts.ips`, ou interface `tailscale0` (Linux) ou « Tailscale » (Windows) ; `utun*` seul ne suffit pas) ; une adresse
    `100.64.0.0/10` non reconnue est libellée « réseau privé 100.64/10 » ;
  - `pub(crate) fn diagnostic(ts: Option<&TsStatus>, found: bool, iface_up: bool) -> Option<String>` (pur : CLI absente
    → « Tailscale non détecté » ; `running` faux → « Tailscale est arrêté » ; adresse listée sans interface active →
    « Interface Tailscale arrêtée » ; sinon `None`) ;
  - relu avec les interfaces ; `ServeInfo.tailscale` rempli ; les offres gagnent le nom MagicDNS comme chemin direct
    quand il existe.
  - App (`section_share`) : ligne de diagnostic (icône et mot), rappel « Les ACL de Tailscale doivent laisser passer le
    port <port> » ; adresses libellées « Tailscale » ou « réseau privé 100.64/10 ».
- [ ] **Step 1 : tests rouges** :
  - `tailscale.rs` : `tailscale_status_parsed` (fixture JSON) ; `tailscale_stopped` ; `cgnat_listed_is_tailscale` ;
    `cgnat_unlisted_private` (`100.96.1.2` sur `utun4`, absente de la liste → privé) ; `tailscale_iface_name_linux` ;
    `tailscale_diagnostics` ; `tailscale_locate_mac_app` (dossier temporaire qui imite le chemin de l'app, sous
    `cfg(target_os = "macos")`).
  - `tests/relay.rs` : `serve_status_reports_tailscale` (faux `tailscale` dans le `PATH` du démon de test, adresse
    `127.0.0.1` listée → `ServeInfo.tailscale.ips`, `magic_dns`) ; `magic_dns_in_offer_routes`.
  - App : `tailscale_diagnostic_shown` (icône et mot, jamais seulement une couleur).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 tailscale_ cgnat_ serve_status_reports magic_dns` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « lien : Tailscale reconnu par sa liste d'adresses, diagnostic ».

### Task 6 : binaire `nyris-relay` (admission, routes, clé brute, limites)

**Files :** Create `crates/nyris-relay/{Cargo.toml,src/{main.rs,lib.rs,keys.rs,routes.rs,splice.rs,limits.rs},
tests/relay.rs}`, `crates/nyris-link/src/tls.rs` (côté serveur), `docs/relay.md` ; Modify `Cargo.toml` (`rustls`,
`tokio-rustls` en dépendances de workspace), `Cargo.lock`, `crates/nyris-link/{Cargo.toml,src/lib.rs}` ; Test :
`#[cfg(test)]` de chaque module, `crates/nyris-relay/tests/relay.rs`.

**Interfaces :**
- Consumes : `relay.proto` (tâche 1) ; `ws::{accept, ws_config, HeadVerdict, REFUSAL_403, REFUSAL_404}` (passage HTTP
  du lien : `Origin` → 403, autre requête → 404, sans corps ; route passée par l'appelant) (J11a1 T3) ;
  `limits::{TokenBucket, KeyedBuckets, Source, relay::*}` (J11a1 T5) ; `kdf::{route_id, RouteId}` (J11a1 T4) ;
  `secrets::{open_store, names::RELAY_SERVER, Namespace}` (J11a1 T6) ; `ring` (`EcdsaKeyPair`, `hkdf`,
  `constant_time`).
- Produces :
  - `nyris-link/src/tls.rs` : `pub fn server_config(pkcs8: &[u8]) -> Result<Arc<rustls::ServerConfig>, LinkError>`
    (TLS 1.3 seul, fournisseur `ring`, clé brute exigée : résolveur de clés brutes de `rustls` 0.23 sur le SPKI DER, noms
    relus sur la documentation de la version du lock) ; `pub fn spki(pkcs8: &[u8]) -> Vec<u8>` ; `pub fn pin_of(spki:
    &[u8]) -> String` (Écart 2).
  - `nyris-relay` (`license = "MIT"` ; dépendances : `nyris-link`, `nyris-protocol`, `tokio`, `tokio-tungstenite`,
    `rustls`, `tokio-rustls`, `ring`, `sha2`, `clap`, `tracing`, `tracing-subscriber` s'il est au lock) :
    - `main.rs` : `nyris-relay --bind <ip> [--port 443] [--data <dossier>]` (`--bind` obligatoire : absent →
      « Choisissez l'adresse d'écoute : --bind <ip> », sortie 2 ; `0.0.0.0` et `::` permis ici : c'est un serveur
      public par nature, écrit au démarrage) ; `nyris-relay pin [--data <dossier>]` imprime « --relay-pin <pin> » et
      « --relay-key <secret base64url> » sur deux lignes, avec « Sur l'hôte : nyris serve --relay wss://<adresse>:<port>
      --relay-pin <pin> --relay-key-stdin, puis collez le secret » ; dossier par défaut `$XDG_DATA_HOME/nyris-relay`
      (sinon `~/.local/share/nyris-relay`), 0700 ;
    - `keys.rs` : `pub fn load_or_create(store: &dyn SecretStore) -> Result<RelayKeys, RelayError>` (élément
      `relay/server` = PKCS#8 P-256 tiré par `ring` au premier lancement ; espace de noms : Écart 3) ; `pub struct
      RelayKeys { pub pkcs8: Zeroizing<Vec<u8>>, pub admission: Zeroizing<[u8; 32]> }` (secret d'admission par HKDF,
      info `nyris-relay-admission/v1`) ;
    - `routes.rs` : `pub struct Routes` (mémoire seule) : `declare(&self, host: HostConn, secret: &[u8; 32]) ->
      RouteId` (`kdf::route_id(secret)` ; une route tenue par une autre socket est **reprise** par celle qui
      prouve le secret) ; `remove(&self, host, route_id)` (seule la socket qui tient la route) ; `lookup(&self,
      route_id) -> Option<HostConn>` ; `drop_host(&self, host)` ;
    - `splice.rs` : TLS, puis passage HTTP (`Origin` → 403, chemin inconnu → 404) ; `/v1/host` : premier message
      `RelayFrame.host_hello`, secret comparé en temps constant (faux → `RelayRefused { relay_admission_refused }`,
      fermeture) ; `route_add` → `route_added` ; `route_remove` ; `/v1/client?route=<32 hex>` : route inconnue →
      `RelayRefused { route_unknown }`, fermeture ; sinon `session` de 16 octets tirés, `RelayIncoming` à l'hôte, attente
      de `/v1/accept` (premier message `RelayAccept { session }`) 10 s au plus ; soudure : messages binaires recopiés
      tels quels dans les deux sens, message texte → fermeture des deux ;
    - `limits.rs` : application des constantes de `nyris_link::limits::relay` (J11a1 T5 : 20 connexions par minute et
      par source, 16 sessions par route, 10 Mio/s par session, messages de 64 Kio, acceptation en 10 s, 120 s
      d'inactivité, 1 000 sessions) ; aucune valeur redéfinie ici ;
    - journal : connexion, refus, session ouverte et fermée, `route_id` tronqué à 8 caractères hexadécimaux ; jamais
      un octet de message ni un secret.
  - `docs/relay.md` (français) : héberger son relais (VPS, `--bind`, port 443, pare-feu), unité systemd d'exemple
    (`Restart=on-failure`, utilisateur dédié), `nyris-relay pin`, réglage de l'hôte (`nyris serve --relay …
    --relay-key-stdin`, Réglages > Appareils > Relais), ce que voit le relais (adresses IP, tailles et instants, un
    identifiant de route stable par appareil), ce qu'il ne voit jamais (aucun clair), mandataire TLS en TCP brut
    seulement ; perdre la clé du relais impose de recopier le nouveau pin sur chaque hôte.
- [ ] **Step 0 :** `uptime` ; fonctions de `tokio-tungstenite` (connecteur `rustls` sans racines) et API de clés brutes
  de `rustls` 0.23.49 relues dans leur documentation, versions notées au rapport ; licences de `nyris-relay` par
  `cargo tree`.
- [ ] **Step 1 : tests rouges** (`tests/relay.rs`, relais sur `127.0.0.1:0`, client TLS de test qui épingle le pin) :
  `relay_needs_bind` ; `relay_admission` (§9 : `/v1/host` sans secret, avec un faux → `relay_admission_refused` ; bon
  → `route_added`) ; `route_takeover_needs_secret` (une seconde socket d'hôte admise qui prouve le secret reprend la
  route ; une qui donne un autre secret obtient une autre route, la première reste) ; `route_unknown_refused` ;
  `splice_binary_only` ; `accept_timeout_10s` (horloge simulée) ; `relay_origin_403` et `relay_plain_404` (§9
  `origin_header_403`, `plain_http_404`, posés par J11a1 T3, rejoués côté relais) ; `relay_limits` (21ᵉ connexion d'une
  adresse dans la minute refusée ; 17ᵉ session d'une route refusée ;
  message de 64 Kio + 1 → fermeture) ; `relay_logs_no_bytes` (journal capturé : aucun octet de message, aucun secret,
  routes tronquées) ; `pin_prints_key_and_secret` ; `raw_key_tls_only` (un client qui n'accepte que des certificats
  X.509 échoue) ; `relay_session_memory_64k` (budget §6 : 200 sessions soudées et inactives, RSS relu sous Linux par
  `/proc/self/statm` → ≤ 64 Kio par session ; sauté hors Linux).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-relay -p nyris-link -- --test-threads=3 relay_ route_ splice_
  accept_timeout pin_prints raw_key` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes (clippy du workspace couvre `nyris-relay`).
- [ ] **Step 5 :** commit « nyris-relay : relais sans état, admission, routes à secret, clé brute, limites ».

### Task 7 : client du relais dans le démon, routes par appareil, appairage par le relais

**Files :** Create `crates/nyris-daemon/src/link/relay_client.rs`, `crates/nyris-daemon/tests/relay.rs` (suite) ;
Modify `crates/nyris-link/src/tls.rs` (côté client), `crates/nyris-daemon/src/{server.rs,link/{mod.rs,pairing.rs,
offers.rs,devices.rs,listen.rs,serve.rs,rekey.rs}}`, `crates/nyris-app/src/{settings_window/devices.rs,pair_dialog.rs}`
; Test : `#[cfg(test)]` de `relay_client.rs`, `tls.rs`, `tests/relay.rs`, `devices.rs` et `pair_dialog.rs` (app).

**Interfaces :**
- Consumes : `nyris-relay` (tâche 6, lancé dans le test) ; `secrets::names::{HOST_SECRET, RELAY_ADMISSION}` (J11a1 T6) ;
  `kdf::{derive, Label::Route, route_id, RouteId}` (J11a1 T4) ; `ws::connect` (J11a1 T3) ; `v1::{LinkRoute,
  RelayRoute}` (J11a1 T1) ; session de lien entrante (J11a2 T3, à relire : `link::session::serve_ws(stream, source,
  path)`) et `Source::Route` (R19) ; `pairing::serve_pair`, `pairing::register`, `Offers` (J11b T2, T3) ;
  `devices::revoke` (J11b T4) ; `relay/admission` dans `nyris_link::secrets` ; `daemon_settings` (`relay.url`,
  `relay.pin`).
- Produces :
  - `tls.rs` (client) : `pub fn client_config(pin: &str) -> Arc<rustls::ClientConfig>` (clé brute exigée, signature
    vérifiée par `rustls`, empreinte du SPKI reçu comparée au pin en temps constant, sinon `LinkError::PinMismatch`) ;
    `pub async fn connect_relay(url: &str, pin: &[u8; 32], path: &str) -> Result<WebSocketStream<TlsStream<TcpStream>>,
    LinkError>` (`wss://` seul ; TCP, `tokio_rustls::TlsConnector`, puis `ws::connect` de J11a1, sans `Origin`).
  - `relay_client.rs` :
    - `pub(crate) fn route_secret(host_secret: &[u8; 32], id: &str) -> Zeroizing<[u8; 32]>` (`kdf::derive(host_secret,
      Label::Route, id.as_bytes())`) ; le `route_id` est `kdf::route_id(&secret)` ;
    - `pub(crate) struct RelayClient` (tâche de fond tant que `relay.url` est posé) : `connect_relay(url, pin,
      "/v1/host")`, `RelayHostHello { admission }`, `route_add` pour chaque appareil non révoqué et chaque offre vivante
      créée avec `relay` ; reconnexion 1 s doublée jusqu'à 60 s ; `RelayState` tenu, `LinkChanged { relay }` à chaque
      changement ; `RelayIncoming { session, route_id }` → `/v1/accept`, `RelayAccept { session }`, puis : route
      d'appareil → `serve_ws(stream, Source::Route(route_id), Path::Relay)` n'admettant que cet appareil (Écart 8) ;
      route d'offre → `serve_pair` ;
    - `add_route(&self, id)`, `remove_route(&self, id)`, `redeclare(&self)` ; accroches de J11b remplies :
      `pairing::register` → `add_route(device_id)` et `PairResult.routes` gagne `LinkRoute { relay: RelayRoute { url,
      pin, route_id }, label: "relay" }` ; `devices::revoke` → `remove_route(id)` ; `rekey::reset` → `redeclare` ;
    - `Offers::create` : `relay` vrai et relais réglé → chemin relais (URL, pin, `route_id` de l'offre) dans l'offre,
      route retirée à l'échéance ; relais non réglé → `relay_unreachable` (inchangé depuis J11b) ;
    - limites R19 : seaux de poignée de main par `route_id` et plafond global de 60 par minute pour les sessions
      relayées ;
    - bras `relay_configure` : `set` (URL `wss://` seule, pin de 43 caractères, secret d'admission écrit dans le
      magasin `relay/admission`, jamais en base ; URL et pin dans `daemon_settings`) ; `clear` (tout retiré, socket
      fermée) ; `test` (connexion, pin, admission, latence → `ServeInfo.relay`).
  - App : `fn section_relay` (URL, pin, secret d'admission en champ masqué, « Tester », état en mot : « connecté »,
    « clé différente », « admission refusée », « injoignable », latence) ; `pair_dialog` : case « Proposer le relais »
    quand un relais est réglé.
- [ ] **Step 1 : tests rouges** :
  - `relay_client.rs` : `route_derivation_per_device` (deux appareils → deux routes ; le même → la même) ;
    `route_id_truncated_sha256`.
  - `tls.rs` : `pin_mismatch_typed`.
  - `tests/relay.rs` (démon réel, relais de la tâche 6, téléphone de test) : `relay_splice_never_plaintext` (§9 :
    appareil appairé, session par le relais seul, `TerminalInput` d'une chaîne connue, sortie reçue ; un mandataire de
    test enregistre tout ce que voit le relais : la chaîne n'y est pas) ; `relay_pin_mismatch_refused` (pin faux côté
    hôte → `RelayState { state: "refused", error: "relay_pin_mismatch" }`, aucune route) ;
    `relay_admission_from_daemon` (secret faux → `relay_admission_refused` dans `ServeInfo`) ;
    `revoke_removes_own_route` (révoquer A → la route de A refusée par le relais, B passe encore) ;
    `route_admits_its_device_only` ; `pair_over_relay` (offre `--relay`, appairage par la seule route du relais, même
    code des deux côtés) ; `relay_reconnects` (relais relancé → routes redéclarées dans le délai croissant, horloge
    simulée) ; `relayed_limits_by_route` (R19) ; `admission_secret_not_in_db` (base et journal lus) ;
    `relay_overhead_5ms` (budget §6 : aller-retour par le relais local moins direct, médiane de 50 essais ≤ 5 ms).
  - App : `relay_section_test_button` ; `pair_dialog_offers_relay_when_set`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-link -p nyris-daemon -p nyris-app
  -- --test-threads=3 route_derivation route_id_truncated pin_mismatch relay_ revoke_removes route_admits pair_over_relay
  admission_secret` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « lien : client du relais, routes par appareil, appairage par le relais ».

### Task 8 : chemins et bascule dans `nyris-link` (course, retour au direct, traces, résultat inconnu)

**Files :** Create `crates/nyris-link/src/paths.rs` ; Modify `crates/nyris-link/src/lib.rs`,
`crates/nyris-daemon/src/{link/{outbound.rs,hosts.rs},db/hosts.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-cli/src/auth.rs` ; Test : `#[cfg(test)]` de `paths.rs`, `client.rs`, `tests/relay.rs`,
`crates/nyris-cli/tests/host.rs`.

**Interfaces :**
- Consumes : `v1::{LinkRoute, RelayRoute}` (J11a1 T1 : `direct` = `hôte:port`, `label` ∈ `tailscale`, `magicdns`,
  `lan`, `private`, `relay`) ; `connect_relay` (tâche 7) ; `ws::connect`, `client::open_session` (J11a1 T3, T4) ;
  `outbound::open_session`, `hosts::list`, `RemoteHostUpdate {
  routes }` (J11b T6) ; `Tunnels` (J11b T7) ; `Mux` du client (`pending` des requêtes en vol).
- Produces :
  - `paths.rs` (en-tête : Orca `relay-control-race.ts`, `CONTROL_RACE_STAGGER_MS`) :
    - `pub const DIRECT_STAGGER: Duration = 250 ms; pub const RELAY_AFTER: Duration = 1_500 ms; pub const PROBE_EVERY:
      Duration = 60 s; pub const PROBES_TO_RETURN: u32 = 3; pub const MIN_ON_RELAY: Duration = 30 s;` ;
    - `pub enum PathKind { Direct, Tailscale, Relay }` ; `pub struct Candidate { pub kind: PathKind, pub route:
      v1::LinkRoute }` ; `pub fn plan(routes: &[v1::LinkRoute], last: Option<PathKind>) -> Vec<(Duration, Candidate)>`
      (pur : directs aux instants 0, 250, 500 ms… dans l'ordre `tailscale`, `magicdns`, `lan`, `private` ; relais à 1,5
      s, ou à
      0 si `last == Relay`) ;
    - `pub async fn race<C: Connect>(plan: Vec<(Duration, Candidate)>, connect: &C, log: &ConnLog) -> Result<(C::Conn,
      PathKind), LinkError>` (le premier `NK` réussi gagne, les autres tentatives abandonnées ; une erreur de pin ou de
      Noise sur un chemin n'arrête pas les autres ; tout échoue → la dernière erreur) ; `pub trait Connect` (connexion
      directe ou relayée, `NK` compris ; faux connecteurs en test) ;
    - `pub struct Prober` : `record_relay(rtt)`, `record_probe(rtt, now)`, `should_return(&self, now) -> bool` (3 sondes
      de suite plus rapides que le relais et ≥ 30 s sur le relais) ;
    - `pub fn backoff(attempt: u32) -> Duration` (0,5 s doublé jusqu'à 30 s, sans plafond de tentatives) ;
    - `pub struct ConnLog` : `begin(&self, path, address) -> Trace` (identifiant de 8 caractères base32 tirés),
      `Trace::step(step, result)` ; 200 dernières entrées en mémoire ; `entries(&self) -> Vec<v1::ConnTrace>` ; jamais
      un secret ni une route entière (tronquée à 8).
  - `outbound.rs` (J11b) : `open_session` passe par `plan` + `race` (dernier chemin réussi gardé dans `routes.last`),
    une trace par tentative dans le `ConnLog` de l'hôte ; un `host_offline` porte dans son message les identifiants de
    trace ; sur un tunnel relayé, un `Prober` sonde le direct (poignée `NK` sans `Hello`) toutes les 60 s ;
    `should_return` → `RemoteHost.better_path = "direct"`, `RemoteHostsChanged` (Écart 7).
  - `hosts.rs` (J11b) : `list` remplit `traces` quand `with_traces`, `last_path`, `better_path`.
  - `client.rs` : `ClientError::ResultUnknown` ; à la perte de la connexion, chaque requête en vol rend
    `ResultUnknown` (jamais renvoyée ; texte « Résultat inconnu : la connexion a été perdue pendant la requête ») ;
    `output.rs` : `result_unknown` → sortie 1.
  - CLI `auth.rs` (J11b) : `nyris auth status --verbose` montre les 10 dernières traces par machine (identifiant,
    chemin, étape, durée, erreur).
- [ ] **Step 1 : tests rouges** :
  - `paths.rs` (horloge simulée, faux connecteurs) : `race_direct_then_relay_1500ms` (§9 : directs muets → relais tenté
    à 1,5 s et gagnant ; un direct qui répond à 300 ms gagne et le relais n'est jamais tenté) ;
    `relay_first_when_last_relayed` ; `candidates_order` ; `back_to_direct_after_3_probes` (§9 : trois sondes rapides en
    25 s → reste ; la 3ᵉ après 30 s → retour ; une sonde lente remet le compte à zéro) ; `backoff_never_gives_up`
    (tentative 1 000 → 30 s) ; `trace_ids_8_chars` ; `wrong_route_fails_not_silently`.
  - `client.rs` : `inflight_becomes_unknown` (faux démon qui coupe pendant une requête → `ResultUnknown`, aucune trame
    renvoyée sur une connexion suivante).
  - `tests/relay.rs` (A appairé à B, relais local, mandataire sur le chemin direct) : `route_failover` (§9 et budget §6
    : tunnel de A vers B en direct, terminal attaché ; mandataire coupé → `TerminalInput` en vol rend « résultat
    inconnu », les octets arrivent au plus une fois ; le client rouvre `connect_host` → course → relais en ≤ 2 s après
    la coupure détectée (horloge simulée) ; `TerminalAttach` rend l'instantané avec la sortie d'avant (R11) ; direct
    rétabli → après trois sondes `better_path == "direct"` ; tunnel neuf → direct) ; `edited_route_wrong_fails_handshake`
    (l. 624 : `RemoteHostUpdate { routes }` vers une adresse d'un autre démon → échec `noise` tracé, jamais connecté) ;
    `traces_listed`.
  - `tests/host.rs` (CLI) : `auth_status_verbose_traces`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-link -p nyris-runtime -p
  nyris-daemon -p nyris-cli -- --test-threads=3 race_ relay_first candidates_ back_to_direct backoff_ trace_ids
  wrong_route inflight_ route_failover edited_route traces_listed auth_status_verbose` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « nyris-link : chemins, course, relais à 1,5 s, retour au direct, traces ».

### Task 9 : versions décalées (« Démon trop ancien sur <machine> »)

**Files :** Create `crates/nyris-runtime/src/versions.rs`, `crates/nyris-daemon/src/link/versions.rs` ; Modify
`crates/nyris-runtime/src/lib.rs`, `crates/nyris-daemon/src/link/{tunnel.rs,hosts.rs}`, `crates/nyris-cli/src/
{host_opt.rs,output.rs,auth.rs}` ; Test : `#[cfg(test)]` de `versions.rs` (runtime), `tests/relay.rs`, `tests/host.rs`.

**Interfaces :**
- Consumes : `HelloRejected { reason: UNSUPPORTED_VERSION, daemon_protocol_version }` (J0), `HelloAck.capabilities`,
  `PROTOCOL_VERSION` ; `tunnel::open` (J11b T7) ; `RemoteHost.state` (J11b) ; `host_opt::connect` (J11b T8).
- Produces :
  - `nyris-runtime/src/versions.rs` : `pub enum HostVersion { Ok, HostTooOld { missing: Vec<String>, remote: u32 },
    ClientTooOld { remote: u32 } }` ; `pub fn verdict(ours: u32, reply: Result<&v1::HelloAck, &v1::HelloRejected>,
    needed: &[&str]) -> HostVersion` (pur : rejet `UNSUPPORTED_VERSION` avec une version distante plus petite →
    `HostTooOld`, plus grande → `ClientTooOld` ; `HelloAck` sans une capacité de `needed` → `HostTooOld { missing }`) ;
    `pub fn message(v: &HostVersion, machine: &str) -> String` (« Démon trop ancien sur <machine> : mettez Nyris à jour
    sur cette machine » ; « Cette version de Nyris est trop ancienne pour <machine> : mettez-la à jour » ; J11f ajoute
    l'action « Mettre à jour » d'un démon géré).
  - `link/versions.rs` (démon) : à chaque ouverture de tunnel, le verdict sur la réponse de l'hôte pose
    `RemoteHost.state = too_old` et `last_error = host_version` (ou les efface), puis `RemoteHostsChanged` ; la réponse
    de l'hôte part au client sans changement (R1).
  - CLI : `--host` vers un hôte trop ancien → `host_version`, sortie 1, avec le message ; capacité manquante pour une
    commande → la phrase de J8a (« Ce démon ne gère pas <capacité> : mettez-le à jour ») ; `auth status` montre
    « trop ancien ».
- [ ] **Step 1 : tests rouges** :
  - `versions.rs` : `version_verdict_rules` (les trois cas, et `Ok`).
  - `tests/relay.rs` : `too_old_state_recorded` (démon distant de test qui refuse la version → `state == "too_old"`,
    `last_error == "host_version"`) ; `client_too_old_message` ; `remote_restart_resumes` (§5.15 : terminal ouvert par
    un tunnel ; démon distant arrêté puis relancé, le pty-host de J0 garde le terminal → nouveau tunnel, `TerminalAttach`
    rend le terminal vivant et son instantané).
  - `tests/host.rs` : `host_version_cli`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p
  nyris-cli -- --test-threads=3 version_verdict too_old_state client_too_old remote_restart host_version` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « lien : versions décalées, démon trop ancien dit tel quel ».

### Task 10 : relecture adverse, bout en bout, notices, `features.md` (seule)

**Files :** Create `crates/nyris-daemon/tests/relay_e2e.rs`, `.superpowers/sdd/j11c-security-review.md` ; Modify les
fichiers des corrections, `docs/security-link.md`, `docs/relay.md`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` ;
Test : `relay_e2e.rs`, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces : rapport de relecture, corrections, scénario « Livré », section « Relais » de `docs/security-link.md`.
- [ ] **Step 1 : relecture adverse** (§8 : relecteur neuf, sans le contexte de l'implémenteur, qui lit le diff,
  `docs/security-link.md`, `docs/relay.md` et le §8 de la spec, **pas** ce plan). Mission : se servir du relais sans
  secret d'admission ; voler, déclarer ou reprendre une route sans son secret ; lire ou modifier le trafic relayé ;
  épuiser le relais (sessions, octets, sockets à moitié ouvertes, acceptations jamais faites) ; contourner
  l'épinglage TLS ; faire rejouer une mutation par une bascule ; faire écrire une offre ou un secret dans un journal du
  service, du démon ou du relais ; exposer le démon par `serve` sans adresse écrite ; faire passer une VM clonée pour
  l'originale ; faire écrire au service un fichier hors des dossiers prévus. Rapport : gravité, chemin, reproduction.
- [ ] **Step 2 : corrections** : chaque constat bloquant → test rouge, correction, test vert ; aucun bloquant ouvert
  avant la fusion ; un risque accepté est écrit dans `docs/security-link.md` (« Risques connus »).
- [ ] **Step 3 : `j11c_end_to_end`** (relais local, démon « serveur » B lancé par `nyris serve --bind 127.0.0.1 --relay
  wss://127.0.0.1:<p> --relay-pin <pin> --relay-key-stdin --no-pairing` sous un pseudo-terminal, démon « portable » A,
  faux outils de service) :
  - `nyris pair --relay` sur B ; `nyris auth login <code>` sur A avec la route directe volontairement fausse → appairé
    par la seule route du relais, même code des deux côtés ;
  - `nyris --host b project list --json` sur A → par le relais ; `auth status --verbose` montre `relay` et des traces ;
  - route directe corrigée par `RemoteHostUpdate`, mandataire direct rétabli → après trois sondes `better_path ==
    "direct"`, la commande suivante passe en direct ;
  - `nyris serve service install` puis `status` (faux outils) → installé ; Ctrl-C sur `serve` → partage gardé ;
  - `secrets_never_logged` (§9, part de J11c) : journaux du démon et du relais, base, `ps` lus → ni secret
    d'admission, ni secret de route, ni clé du relais.
- [ ] **Step 4 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-cli -p nyris-relay` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon --test relay_e2e -- --test-threads=3` → PASS
  (sinon corriger la tâche en cause, pas le test).
- [ ] **Step 5 :** `docs/security-link.md`, section « Relais » : ce qu'il voit et ne voit pas, admission, routes par
  appareil et identifiant stable (traçabilité d'un appareil par son `route_id`), épinglage, R19, service et secrets
  (`--relay-key-stdin`, repli fichier, `secrets migrate`), copies d'image. `THIRD_PARTY_NOTICES.md` : Orca (MIT,
  `aa011193`) : 6 échecs en 15 minutes et délais 1–30 s (`serve-supervisor-brake.ts`), formes du service et du
  *lingering* (`serve-service.ts`, `serve-service-unit.ts`), 1,5 s (`relay-control-race.ts`), options de `serve`
  (`serve.ts`) ; `rustls`, `tokio-rustls` et leurs licences. `docs/features.md` : la table des lignes ci-dessus.
- [ ] **Step 6 :** suite complète une fois : build, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3
  --workspace -- --test-threads=3`, clippy du workspace, `cargo fmt --all --check`, porte Windows → verts.
- [ ] **Step 7 :** commit « J11c : relecture adverse, bout en bout, notices, features.md ». **La fusion attend ce
  commit** (§8).

**Vérification manuelle (propriétaire, non faite par les agents) :** sur un petit VPS Linux : `nyris-relay --bind <ip>
--port 443` puis `nyris-relay pin` ; sur le Mac : `nyris serve --bind <adresse Tailscale> --relay wss://<vps>
--relay-pin <pin> --relay-key-stdin`, coller le secret ; `lsof -iTCP -sTCP:LISTEN -P` ne montre que l'adresse
Tailscale ; un second ordinateur appairé : Wi-Fi coupé, Tailscale arrêté → la commande suivante passe par le relais
(`nyris auth status --verbose` : `relay`) ; Tailscale relancé → retour au direct ; `nyris serve service install` sur le
Mac puis redémarrage : le démon revient, le partage aussi .

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| `paths::{plan, race, Prober, backoff, ConnLog}` et `tls::connect_relay` sous l'interface C ; `LinkStatus.path`, `trace_id` ; reprise au premier plan | J11k1 |
| Bascule côté app sur `RemoteHost.better_path` (ouvrir, rattacher, fermer) ; « Journal de connexion » de l'app sur `RemoteHost.traces` ; puce de chemin par machine | J11e |
| Écrans « Machines », journal de connexion et chemin sur les téléphones | J11k2, J11l |
| Service utilisateur pour un démon géré (`service::install` sur l'hôte SSH, `launchd` sous macOS, TN3179) ; action « Mettre à jour » de « Démon trop ancien » | J11f |
| `--grant-desktop-control` de `nyris serve` | J11e |
| Profils (`--profile` : étiquette de service par racine déjà prête) ; `nyris doctor` (service, *lingering*, Tailscale, relais, magasin de secrets) | J11i |
| Ligne 696 passée à `[x]` par le second fusionné de J11c et J11d | J11c ou J11d |

## Self-review

- **Couverture de la spec** : §5.13 rôle, admission, routes, reprise, TLS brut, écoute, limites, ce que voit le relais,
  contrat → T1, T6, T7 ; côté hôte (Réglages, `RelayConfigure`, `--relay-key-stdin`, reconnexion 1–60 s) → T3, T7 ;
  §5.14 candidats, retour au direct, bascule et résultat inconnu, reconnexion, modifier sans réappairer, traces → T8 ;
  §5.15 `serve` → T3, service → T2 (R7), supervision → T3, Tailscale → T5, versions décalées → T9 ; §5.2 repli et
  `secrets migrate` → T4 (R29) ; §5.3 copies d'image, `identity reset|restore` → T4 ; §5.7 et R19 (sources relayées)
  → T7 ; §5.4 TLS vers le relais, `Origin` → 403 et 404 dans le relais → T6 ; §5.29 `serve`, `nyris-relay` → T2, T3,
  T4, T6 ; R4 (`nyris.relay.v1`, préfixe `Relay`) → T1 ; R14 (magasins de `keyring-core` posés par J10e, délais) → T4 ;
  R33 → T2, T3 ; R36 → T6.
- **Tests du §9 de J11c** : `relay_admission` (T6), et côté relais `origin_header_403`, `plain_http_404` de J11a1
  (`relay_origin_403`, `relay_plain_404`, T6) ;
  `relay_splice_never_plaintext` (T7) ; `race_direct_then_relay_1500ms`, `back_to_direct_after_3_probes`,
  `route_failover` (T8) ; `serve_service_install` (T2) ; `secret_store_file_fallback` (T4, côté démon) ; CLI « `serve
  --relay-key` en argument refusé » (T3) ; `secrets_never_logged` (part relais, T10). Budgets du §6 : surcoût du relais
  ≤ 5 ms (T7), mémoire du relais ≤ 64 Kio par session (T6), bascule ≤ 2 s (T8).
- **Types** : `RelayFrame` et ses messages (T1) repris en T6, T7 ; `ServeInfo`, `ServiceState`, `RelayState`,
  `TailscaleInfo` (T1) remplis en T2, T3, T5, T7 ; `service::{status, install, start, label}` (T2) repris en T3 et par
  J11f, J11i ; `Brake`, `decide` (T3) ; `rekey::{reset, restore, check_instance, migrate_secrets}` (T4) ; `TsStatus`,
  `is_tailscale` (T5) resserre le classement que T3 lit (Écart 9) ; `server_config`, `client_config`, `connect_relay`, `pin_of` (T6, T7)
  repris en T8 et par J11k1 ; `RelayClient`, `route_secret`, `route_id` (T7) ; `plan`, `race`, `Prober`, `ConnLog`,
  `ResultUnknown` (T8) repris par J11e, J11k1 ; `verdict` (T9) repris par J11e, J11f. Avec J11b : `RevokedBy::Reset`,
  `pair::offer_loop`, `outbound::open_session`, `RemoteHost` 1–17 inchangés ; J11c n'ajoute que 30–31.
- **Review Focus** : les six lignes ont leur test dans la tâche propriétaire.
- **Proportion** : messages complets, signatures, constantes, ordres de contrôle et assertions ; aucun corps de
  fonction.
