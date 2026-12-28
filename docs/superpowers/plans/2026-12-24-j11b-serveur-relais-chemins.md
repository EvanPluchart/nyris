# J11b — Serveur, relais et chemins : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j11*.md` et la spec
> `2026-12-28-j11-relay-distant-mobile-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** troisième plan de J11 (spec §7), **après la fusion de J11a2, en parallèle de J11c** (un agent lourd
chacun). Il pose `nyris serve` (démon sans fenêtre, service, supervision, identité), la détection de Tailscale, le
relais auto-hébergeable `nyris-relay`, le client du relais dans le démon, les chemins (course, relais, retour au direct,
bascule) dans `nyris-link`, et l'avis « démon trop ancien ». Ensuite : J11d ∥ J11e, qui partent de l'étiquette
`link-v1.0` posée à la fusion du second de J11b et J11c.

**Goal :** à la fin de J11b, un serveur Linux sans app se partage par `nyris serve` (service utilisateur, QR dans le
terminal) ; un appareil le joint en direct ou, en 4G sans Tailscale, par un relais que le propriétaire héberge, sans que
le relais voie un clair ; le client bascule de chemin sans perdre un terminal et ne renvoie jamais une requête en vol.

**Architecture :**
- **Protocole** : `proto/nyris/v1/relay.proto` (neuf, `package nyris.v1`, messages du relais) ; section `// J11b` de
  `link.proto` (requêtes et champs 30–39 des messages de J11a1) ; capacité `link.relay.v1` (`CAP_LINK_RELAY`).
- **Relais** : crate neuf `crates/nyris-relay` (binaire `nyris-relay` et bibliothèque pour les tests) : `main.rs`,
  `tls.rs`, `routes.rs`, `splice.rs`, `limits.rs` ; il réutilise `nyris_link::{gate, bucket}`.
- **`nyris-link`** gagne `bucket.rs` (seau à jetons, déplacé du démon), `tls.rs` (client TLS à clé brute épinglée),
  `paths.rs` (candidats, course, sondes, journal de connexion) et `resilient.rs` (client du protocole qui survit à une
  bascule : corrélation des requêtes, rattachement des flux, « résultat inconnu »).
- **Démon** : `crates/nyris-daemon/src/link/{relay_client.rs,tailscale.rs,serve.rs,versions.rs}` ; `link/outbound.rs`
  (J11a2) passe par `paths::Connector`.
- **CLI** : `crates/nyris-cli/src/{serve.rs,service.rs}`.
- **App** : Réglages > Appareils gagne « Relais » et le diagnostic Tailscale (`settings_window/devices.rs`).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, `snow`, `tokio-tungstenite` (J11a1, gagne
la feature `rustls-tls-*` côté relais seulement si le crate l'exige ; sinon TLS par `tokio-rustls`), **`rustls` 0.23
et `tokio-rustls` 0.26** (déjà au lock : `rustls` 0.23.49, `tokio-rustls` 0.26.6 ; deviennent directs pour
`nyris-link` et `nyris-relay`), `ring`, `hkdf`. Aucun crate neuf hors de cette liste (spec §3) ; licences contrôlées
par `cargo tree` (Global Constraints de J11a1).

**Spec :** `docs/superpowers/specs/2026-12-24-j11-relay-distant-mobile-design.md` : §3 ; §5.2 (`reset-identity`,
copies d'une image) ; §5.3 (TLS vers le relais, navigateurs) ; §5.12 en entier ; §5.13 en entier ; §5.14 en entier ;
§5.26 lignes `serve`, `nyris-relay` ; §5.28 ligne J11b et codes ; §5.31 (surcoût du relais, mémoire du relais) ; §6
`relay_admission`, `relay_splice`, `route_failover`, chemins (horloge simulée), navigateurs dans le relais ; §7
« J11b » ; §8 l. 446, 573, 587, 588, 599, 604, 607, 614, 622, 624, 626, 682, 691, 692, 693, 696. Contrôle du
constructeur : `.superpowers/sdd/j11-spec-builder-check.md` (questions 7, 10, 12 ; « relais »). Plans amont :
`2026-12-24-j11a1-lien-portees.md` (table des numéros, `gate`, `limits`, `keys::{derive, reset_identity}`,
`session::run`, `LinkPath`), `2026-12-24-j11a2-appairage-tunnels.md` (`Offers`, `outbound.rs`, `open_session`,
`Signer`, `connect_host`), `2026-12-24-j8a-socle-cli.md` (`consent::human`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local
`/Users/e-pluchart/projects/perso/.refs/orca` : `src/cli/specs/serve.ts` (verbes et options de `serve`),
`src/main/network` (détection de Tailscale), `src/main/runtime` (`--supervise`, `ORCA_INSTANCE_ID`),
`docs/site/content/docs/remote-servers.mdx` (service, *lingering*), `mobile/src/transport` (ordre des chemins). Le
relais d'Orca (`cloud/apps/relay*`) n'est **pas** repris : Nyris le remplace par une instance sans état. En-tête de
chaque fichier qui reprend une forme ; notices en tâche 10.

**Écart avec la spec §7 :** aucun dans l'ordre (dix tâches). Précisions :
- `PairAccepted.relay_route` est le champ 30 de `PairAccepted` (message de J11a1, dizaine de J11b).
- `--bind` de `nyris serve` sans valeur : **Décision du plan** — les adresses Tailscale relevées (tâche 4) ; aucune →
  refus avec la liste des adresses proposées (« Choisissez une adresse : nyris serve --bind <ip> ») ; jamais une adresse
  du réseau local implicite — pourquoi : la spec (§5.5) n'ouvre que des adresses écrites ou choisies ; Tailscale est le
  chemin que la spec propose en premier.
- Les sessions relayées comptent leurs seaux par **route** et non par adresse source (l'adresse est celle du relais) :
  sinon tous les téléphones relayés partageraient un seau.

## Numéros

Table de J11a1, ligne J11b (nombres réels) : `Request` **296…303** (296 `relay_test`, 297 `serve_status`, 298
`identity_reset`, 299 `relay_set`, 300 `link_trace_list`, 301–303 réserve), `Response` **144…148** (144
`relay_status`, 145 `serve_info`, 146 `link_traces`, 147–148 réserve), `Event` **45…46** (45 `relay_status_changed`,
46 réserve), `Error` champ **7** `trace_id`. Champs ajoutés aux messages de `link.proto` créés par J11a1 : dizaine
**30–39**. `relay.proto` (créé ici) : champs 1–19. Aucune migration. Capacité `link.relay.v1`. Codes d'erreur de ce
plan : `relay_unreachable`, `relay_pin_mismatch`, `relay_admission_refused`, `route_unknown`, `host_version`.

## Règles du coordinateur

0. **Le relais ne voit jamais un clair.** Il recopie des messages WebSocket binaires opaques ; Noise est de bout en
   bout entre l'appareil et le démon ; aucun journal du relais n'écrit un octet de message. Propriétaire : **tâche 5**.
1. **Seul qui connaît le secret d'une route la sert.** Le relais ne garde que `sha256(secret)[..16]` ; `RouteAdd`
   prouve le secret ; une socket qui le prouve reprend la route. Propriétaires : **tâches 5, 6**.
2. **TLS vers le relais : clé brute épinglée, vérifiée par `rustls`.** Aucun vérificateur maison qui ne compare que le
   SPKI ; aucune autorité de certification ; aucun `rcgen`. Propriétaires : **tâches 5, 7**.
3. **Une requête en vol sur un chemin perdu n'est jamais renvoyée** : son résultat est « inconnu », sauf les envois
   dédoublonnés (`message_id` de `ChatSend`, `client_op_id`). Propriétaire : **tâche 7**.
4. **`nyris serve` n'imprime jamais d'offre depuis le service** et ne crée une offre que si un humain répond (J8a).
   Propriétaire : **tâche 2**.

## Carte du parallélisme

Ordre : **1 → (voie S : 2 → 3 → 4 ∥ voie R : 5 → 6 → 7) → 8 → 9 → 10**, dans **un seul agent lourd** (spec §7 : J11c
tourne à côté). Les deux voies ne partagent que `link/mod.rs` (une ligne `pub mod` chacune) et `server.rs` (bras
distincts).

| Tâche | Fichiers touchés |
|---|---|
| 1 | `proto/nyris/v1/{relay.proto,link.proto,daemon.proto,worktree.proto}`, `nyris-protocol/{build.rs,src/lib.rs}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/server.rs` |
| 2 | `nyris-cli/src/{serve.rs,service.rs,main.rs}`, `nyris-daemon/src/link/serve.rs`, `server.rs` |
| 3 | `nyris-daemon/src/link/{keys.rs,serve.rs}`, `server.rs`, `nyris-cli/src/serve.rs` |
| 4 | `nyris-daemon/src/link/{tailscale.rs,addrs.rs,listen.rs}`, `nyris-app/src/settings_window/devices.rs` |
| 5 | `crates/nyris-relay/*`, `nyris-link/src/{bucket.rs,gate.rs,lib.rs}`, `nyris-daemon/src/link/limits.rs`, `docs/relay.md`, `Cargo.toml` |
| 6 | `nyris-link/src/tls.rs`, `nyris-daemon/src/link/{relay_client.rs,pairing.rs,devices.rs,session.rs,mod.rs}`, `server.rs`, `nyris-app/src/settings_window/devices.rs` |
| 7 | `nyris-link/src/{paths.rs,resilient.rs}`, `nyris-daemon/src/link/outbound.rs`, `nyris-cli/src/auth.rs` |
| 8 | `nyris-daemon/src/link/{versions.rs,outbound.rs}`, `nyris-cli/src/{host.rs,auth.rs}` |
| 9 | corrections, `.superpowers/sdd/j11b-security-audit.md`, `docs/security-link.md`, `docs/relay.md` |
| 10 | bout en bout, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

## Global Constraints

- Celles de J11a1 valent sans changement (machine et tests : `nice -n 10`, `cargo -j 3`, `--test-threads=3`,
  `nyris-pty-host` construit avant les tests du démon, `NYRIS_REQUIRE_DAEMON_TESTS=1`, clippy Windows du démon ;
  licences par `cargo tree` ; aucun code GPL lu ; aucun accès à `~/.ssh` réel).
- **Aucune commande réseau hors de la boucle locale** : le relais des tests écoute sur `127.0.0.1:0` ; aucun test ne
  joint Internet ni un vrai `tailscaled` (faux binaire `tailscale` dans un `PATH` de test).
- Relais (spec §5.12, mot pour mot) : « 20 connexions par minute et par adresse source, 16 sessions par route, 10 Mio/s
  par session, messages de 64 Kio, 10 s pour que l'hôte accepte, 120 s d'inactivité (pings), 1 000 sessions en tout par
  défaut » ; « `--bind` n'a pas de valeur par défaut » ; secret d'admission ; routes dérivées par HKDF
  (`nyris-route/v1`), `route_id` = SHA-256 du secret tronqué à 128 bits ; mémoire ≤ 64 Kio par session (§5.31).
- Chemins (spec §5.13) : directs décalés de 250 ms ; relais à 1,5 s, ou tout de suite si le dernier lien réussi était
  relayé ; sonde directe toutes les 60 s sur un lien relayé ; retour après 3 sondes de suite plus rapides et au moins
  30 s sur le relais ; reconnexion de 0,5 s à 30 s, sans abandon.
- Démon côté relais : socket de contrôle avec reconnexion de 1 s à 60 s ; secret d'admission dans
  `<NYRIS_HOME>/link/relay.key` (0600), jamais en base ; URL et empreinte de la clé dans `daemon_settings`
  (`relay.url`, `relay.pin`).
- Textes d'interface en français ; direction « Atelier », un seul accent ambre `#e0a458`.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, messages en français.

## Review Focus

1. **Le relais comme relais gratuit** : `/v1/host` sans secret d'admission, avec un faux, rejoué depuis une autre
   adresse → refusé ; aucune route déclarée. → tâche 5 (`relay_admission`).
2. **Un appareil révoqué ou un curieux qui se fait passer pour l'hôte sur le relais** : il connaît `route_id` mais pas
   le secret → il ne peut ni déclarer ni reprendre la route ; révoquer A retire la route de A, B passe encore. → tâches
   5, 6 (`route_takeover_needs_secret`, `revoke_removes_own_route`).
3. **Le relais lit le trafic** : une chaîne connue envoyée dans un terminal n'apparaît dans aucun octet vu par le
   relais. → tâche 6 (`relay_splice`).
4. **Une bascule qui rejoue une mutation** : une requête `TerminalInput` en vol au moment de la coupure → « résultat
   inconnu », jamais renvoyée ; le terminal reprend sans trou de séquence. → tâche 7 (`route_failover`).
5. **Un relais d'un autre** (épinglage) : TLS vers un relais dont la clé diffère de l'empreinte de l'offre →
   `relay_pin_mismatch` avant tout message. → tâche 7 (`relay_pin_mismatch_refused`).

---

### Task 1 : contrat (blocs J11b), capacité `link.relay.v1`, `relay.proto`

**Files :** Create `proto/nyris/v1/relay.proto` ; Modify `proto/nyris/v1/{link.proto,daemon.proto,worktree.proto}`,
`crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs`
; Test : `#[cfg(test)]` de `nyris-protocol/src/lib.rs`, `client.rs`, `server.rs`.

**Interfaces :**
- Produces :
  - `relay.proto` (`package nyris.v1`) : `RelayHostHello { bytes admission_secret = 1; uint32 version = 2; }` ;
    `RelayRouteAdd { bytes route_secret = 1; }` ; `RelayRouteRemove { bytes route_id = 1; }` ; `RelayIncoming {
    bytes session = 1; bytes route_id = 2; }` ; `RelayRefused { string code = 1; string message = 2; }` ; `RelayAck {
    bytes route_id = 1; }` ; `RelayControl { oneof kind { RelayHostHello hello = 1; RelayRouteAdd add = 2;
    RelayRouteRemove remove = 3; RelayIncoming incoming = 4; RelayRefused refused = 5; RelayAck ack = 6; } }` (une
    trame `RelayControl` par message WebSocket binaire sur `/v1/host`). Le flux soudé (`/v1/client`, `/v1/accept`) ne
    porte que des messages binaires opaques. Préfixe `Relay` : `HostHello` existe déjà dans `pty_host.proto`.
  - `link.proto`, section `// J11b` : `Route` gagne `string relay_url = 30; bytes relay_pin = 31; bytes route_id = 32;`
    ; `PairAccepted` gagne `Route relay_route = 30;` ; `LinkSettings` gagne `string tailscale_diagnostic = 30; string
    magic_dns = 31;` ; `PairOfferCreate.relay` (J11a1, champ 4) servi ; messages neufs : `RelayTest { string url = 1;
    bytes pin = 2; }` ; `RelaySet { string url = 1; bytes pin = 2; bytes admission_secret = 3; bool clear = 4; }` ;
    `RelayStatus { bool configured = 1; string url = 2; bool reachable = 3; bool pin_ok = 4; bool admitted = 5; uint32
    latency_ms = 6; uint32 routes = 7; string error = 8; }` ; `ServeStatus {}` ; `ServeInfo { bool sharing = 1; repeated
    BoundAddr bound = 2; bool service_installed = 3; bool service_running = 4; bool lingering = 5; RelayStatus relay =
    6; string host_id = 7; string host_name = 8; }` ; `IdentityReset { bool restore = 1; }` ; `LinkTraceList { string
    host_id = 1; uint32 limit = 2; }` ; `LinkTrace { string trace_id = 1; string host_id = 2; string path = 3; string
    step = 4; uint32 duration_ms = 5; string error = 6; int64 at_ms = 7; }` ; `LinkTraces { repeated LinkTrace traces
    = 1; }` ; `RelayStatusChanged { RelayStatus status = 1; }`.
  - `daemon.proto` : variantes 296–300, 144–146, 45 aux noms de la table, toutes `SCOPE_LOCAL_ONLY`, option écrite ici
    (**Amendement (pré-vol J11, C3)** : valeur de la table de J11a1 T6, qui ne peut pas annoter des variantes encore absentes ; lignes
    ajoutées à `sensitive_requests_classified`, et `every_request_has_explicit_scope` au Step 1) ; `worktree.proto` : `Error.trace_id = 7` (`string`).
  - `lib.rs` : `CAP_LINK_RELAY = "link.relay.v1"` ; `client.rs` : `relay_test`, `relay_set`, `serve_status`,
    `identity_reset(&self, restore: bool)`, `link_trace_list`, chacune `require(CAP_LINK_RELAY)`.
  - `server.rs` : capacité annoncée ; bras `unsupported` (« not yet ») jusqu'aux tâches 2–7 ; `mutates()` gagne
    `RelaySet`, `IdentityReset`.
- [ ] **Step 0 : numéros libres** : `grep -n` de 296–303, 144–148, 45–46 dans `daemon.proto`, de `Error` 7, des champs
  30–39 de `Route`, `PairAccepted`, `LinkSettings` dans `link.proto` → aucun pris.
- [ ] **Step 1 : tests rouges** : `relay_messages_roundtrip` ; `route_relay_fields_roundtrip` ; `relay_methods_need_cap`
  (client) ; `hello_ack_announces_relay_cap` (serveur).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  relay_ route_relay hello_ack_announces_relay` → FAIL.
- [ ] **Step 3 :** écrire les protos, la constante, les méthodes, les bras.
- [ ] **Step 4 :** → PASS ; clippy du workspace et Windows du démon.
- [ ] **Step 5 :** commit « protocole : relay.proto, blocs J11b de link.proto, capacité link.relay.v1 ».

### Task 2 : `nyris serve`, QR dans le terminal, `--supervise`, service, *lingering* (voie S)

**Files :** Create `crates/nyris-cli/src/{serve.rs,service.rs}`, `crates/nyris-daemon/src/link/serve.rs` ; Modify
`crates/nyris-cli/src/main.rs`, `crates/nyris-daemon/src/{server.rs,link/mod.rs}` ; Test : `#[cfg(test)]` de
`serve.rs`, `service.rs`, `crates/nyris-cli/tests/serve.rs`.

**Interfaces :**
- Consumes : `LinkSettingsSet` et `apply` (J11a1 T8), `Offers::create` (J11a2 T1), `qr::{modules, half_blocks}`
  (J11a2), `consent::human` (J8a), `client::spawn_detached` (`crates/nyris-runtime/src/client.rs`), `tailscale::status`
  (tâche 4, pour le `--bind` par défaut).
- Produces :
  - `link/serve.rs` (démon) : bras `serve_status` → `ServeInfo` (partage, écoutes, service relu par le fichier
    d'unité, relais, `host_id`, `host_name`).
  - CLI `serve.rs` : `nyris serve [--bind <ip>]… [--port <n>] [--allow-public] [--bind-any] [--relay <url> --relay-pin
    <pin> --relay-key <secret>] [--pairing-address <adresse>] [--supervise [--force]] [--no-pairing] [--json]` :
    - démon absent → lancé (`spawn_detached`) ; `consent::human` faux et une option qui change l'exposition → sortie
      3 (« nyris serve change l'exposition de cette machine : lancez-le vous-même ») ; `ServeStatus` (lecture) n'exige
      rien ;
    - `--bind` absent → adresses Tailscale (Décision du plan, en-tête) ; aucune → refus avec la liste des candidats ;
      `LinkSettingsSet { enabled: true, binds, port, allow_public, bind_any }` ; `--relay*` → `RelaySet` (tâche 6) ;
    - imprime « Nyris partage cette machine sur <adresses>:<port> », puis, sauf `--no-pairing`, une offre (`PairOffer`
      dont la route directe vaut `--pairing-address` si posé, ex. le nom MagicDNS) : QR en demi-blocs, lien, « Expire
      dans 5 min » ; accepte les demandes comme `nyris pair` (même code) ; une nouvelle offre à chaque appairage
      réussi tant que la commande tourne ;
    - Ctrl-C : service installé → l'écoute reste ; sinon `LinkSettingsSet { enabled: false }` ;
    - `--supervise` : boucle qui relance le démon s'il meurt, délais 1, 2, 4… 60 s ; 6 échecs en 15 minutes → arrêt
      (« Nyris s'est arrêté 6 fois en 15 minutes : nyris serve --supervise --force pour reprendre ») et un fichier
      `<NYRIS_HOME>/link/supervise.stop` ; `--force` le retire ;
    - `pub(crate) fn supervise_decision(failures: &[Instant], now: Instant) -> Supervise` (pur : `Restart(Duration)`
      ou `Stop`).
  - CLI `service.rs` : `nyris serve service install|status|uninstall` : **Step 0** relève si J0 a déjà un service
    utilisateur (`grep -rn "LaunchAgents\|systemd" crates/`) et le réutilise ; sinon ce fichier l'écrit : macOS agent
    `~/Library/LaunchAgents/dev.nyris.daemon.plist` (`RunAtLoad`, `KeepAlive`, programme = binaire du démon voisin,
    `NYRIS_HOME` hérité), `launchctl bootstrap gui/<uid>` ; Linux unité `~/.config/systemd/user/nyris-daemon.service`
    (`Restart=on-failure`), `systemctl --user enable --now` ; Windows → « Le service sous Windows vient avec J14 »
    (sortie 2) ; `install` allume le partage (réglages `link.*` déjà en base) et, sous Linux, lit `loginctl show-user
    <user> -p Linger` : « Le service s'arrêtera à la déconnexion : sudo loginctl enable-linger <user> » ; `status`
    (installé, actif, *lingering*, partage) ; `uninstall` (arrête, retire le fichier). Fonctions pures testées :
    `launchd_plist(bin: &Path, home: &Path) -> String`, `systemd_unit(bin: &Path, home: &Path) -> String`,
    `parse_linger(out: &str) -> Option<bool>`. Aucune offre n'est jamais écrite dans les journaux du service.
- [ ] **Step 1 : tests rouges** : `supervise_backoff_and_stop` (horloge simulée : 6 échecs en 15 min → `Stop`) ;
  `plist_golden`, `unit_golden` ; `linger_parsed` ; `crates/nyris-cli/tests/serve.rs` (`assert_cmd`, démon réel,
  `NYRIS_HOME` temporaire) : `serve_without_human_exits_3` ; `serve_bind_loopback_prints_offer` (`--bind 127.0.0.1`,
  pseudo-terminal : adresse et QR imprimés, Ctrl-C → partage éteint) ; `serve_no_bind_without_tailscale_refused`
  (faux `tailscale` absent → liste des candidats, sortie 2) ; `serve_status_json` ; `service_windows_deferred`
  (`#[cfg(windows)]`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli -p nyris-daemon -- --test-threads=3
  supervise_ plist_ unit_golden linger_ serve_ service_` → FAIL.
- [ ] **Step 3 :** implémenter (aucun test n'installe un vrai service : `install` testé par ses fonctions pures).
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « cli : nyris serve, QR dans le terminal, supervision, service utilisateur ».

### Task 3 : `serve reset-identity`, `restore`, copies d'image (voie S)

**Files :** Modify `crates/nyris-daemon/src/{link/keys.rs,link/serve.rs,server.rs,main.rs}`,
`crates/nyris-cli/src/serve.rs` ; Test : `#[cfg(test)]` de `keys.rs`, `crates/nyris-cli/tests/serve.rs`.

**Interfaces :**
- Consumes : `keys::{reset_identity, check_instance}` (J11a1 T5), `relay_client` (tâche 6 : routes retirées).
- Produces :
  - `keys.rs` : `reset_identity(db, dir, by)` révoque avec `revoked_by = "reset:<sauvegarde>"` (au lieu du seul `by`
    pour la réinitialisation demandée) ; `pub(crate) fn restore(db: &Db, dir: &Path) -> io::Result<()>` : la dernière
    sauvegarde redevient l'identité (l'identité courante va à son tour dans `backups/`), les appareils révoqués par
    **cette** réinitialisation (`revoked_by = reset:<même sauvegarde>`) sont relevés ; aucune sauvegarde →
    `NotFound`.
  - Bras `identity_reset` (`LOCAL_ONLY`, J11a1) : `restore` faux → `reset_identity` ; vrai → `restore` ; puis sessions
    fermées, routes du relais redéclarées (tâche 6), `DevicesChanged`.
  - CLI : `nyris serve reset-identity [--yes]` (humain, question « Tous les appareils devront être réappairés.
    Continuer ? » sauf `--yes`) ; `nyris serve restore` (humain).
  - Copies d'image : au démarrage, `check_instance` rendant `Reset` écrit dans le journal du démon « Nouvelle instance
    (NYRIS_INSTANCE_ID) : identité du lien renouvelée, appareils de l'image retirés » et `ServeInfo` le montre une
    fois ; `docs/relay.md` et l'aide de `serve` disent de poser `NYRIS_INSTANCE_ID` dans l'unité de service d'une image
    clonée.
- [ ] **Step 1 : tests rouges** : `reset_then_restore` (clé publique revenue, appareils relevés, sauvegarde de la clé
  intermédiaire présente) ; `restore_keeps_other_revocations` (un appareil révoqué par l'hôte avant la
  réinitialisation reste révoqué) ; `restore_without_backup` ; CLI `reset_identity_needs_human`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 reset_then restore_ reset_identity` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « démon : réinitialiser et restaurer l'identité du lien ».

### Task 4 : détection et diagnostic de Tailscale (voie S)

**Files :** Create `crates/nyris-daemon/src/link/tailscale.rs` ; Modify `crates/nyris-daemon/src/link/{addrs.rs,
listen.rs,mod.rs}`, `crates/nyris-app/src/settings_window/devices.rs` ; Test : `#[cfg(test)]` de `tailscale.rs`,
`addrs.rs`, `devices.rs`.

**Interfaces :**
- Consumes : `kind_of`, `candidates` (J11a1 T8).
- Produces :
  - `tailscale.rs` :
    - `pub(crate) fn locate(path_env: &OsStr) -> Option<PathBuf>` : `tailscale` dans le `PATH`, puis
      `/Applications/Tailscale.app/Contents/MacOS/Tailscale` (macOS ; l'app ne met pas la CLI dans le `PATH`, spec
      §5.14 « à vérifier au plan » : le Step 0 le vérifie dans la documentation de Tailscale et note le résultat) ;
    - `pub(crate) struct TsStatus { pub running: bool, pub ips: Vec<IpAddr>, pub dns_name: Option<String> }` ;
      `pub(crate) fn parse_status(json: &[u8]) -> Option<TsStatus>` (pur : `BackendState == "Running"`,
      `Self.TailscaleIPs`, `Self.DNSName` sans le point final) ;
    - `pub(crate) async fn status() -> Option<TsStatus>` (`tailscale status --json`, délai 3 s, aucune entrée, environnement
      réduit à `PATH` et `HOME`) ; relu avec les interfaces (toutes les 30 s, J11a1 T8) ;
    - `pub(crate) fn diagnostic(st: Option<&TsStatus>, ifaces: &[Iface]) -> Option<String>` (pur) : CLI absente →
      « Tailscale non détecté » ; `running` faux → « Tailscale est arrêté » ; une IP listée sans interface active →
      « Adresse Tailscale présente mais l'interface est arrêtée » ; sinon `None`.
  - `addrs.rs` : `kind_of` reçoit `ts: Option<&TsStatus>` : une adresse `PRIVATE_CGNAT` listée dans `ts.ips` →
    `TAILSCALE` (spec §5.14 : sinon « réseau privé 100.64/10 », même sur `utun*`) ; WARP (`100.96.0.0/12`) et NetBird
    ne sont jamais `TAILSCALE` sans la liste (Step 0 relève les plages de WARP et NetBird dans leur documentation, note
    le résultat dans le rapport ; la règle ne dépend que de la liste).
  - `LinkSettings.tailscale_diagnostic`, `LinkSettings.magic_dns` remplis ; les routes des offres gagnent le nom
    MagicDNS (route directe) quand il existe.
  - App (`devices.rs`) : ligne de diagnostic sous les adresses (icône et mot, jamais seulement une couleur), rappel
    « Les ACL de Tailscale doivent laisser passer le port 6870 » ; adresses `PRIVATE_CGNAT` libellées « réseau privé
    100.64/10 ».
- [ ] **Step 1 : tests rouges** : `ts_status_parsed` (JSON de fixture, sans réseau) ; `ts_status_stopped` ;
  `cgnat_listed_is_tailscale` ; `cgnat_unlisted_stays_private` (WARP `100.96.1.2` → `PRIVATE_CGNAT`) ;
  `diagnostic_messages` ; `locate_mac_app_path` (dossier temporaire qui imite le chemin) ; app `ts_diagnostic_shown`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 ts_ cgnat_
  diagnostic_messages locate_mac` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « démon : Tailscale reconnu par sa liste d'adresses, diagnostic ».

### Task 5 : binaire `nyris-relay` — admission, routes et reprise, clés brutes RFC 7250, refus d'`Origin`, limites (voie R)

**Files :** Create `crates/nyris-relay/{Cargo.toml,src/{main.rs,lib.rs,tls.rs,routes.rs,splice.rs,limits.rs},
tests/relay.rs}`, `crates/nyris-link/src/bucket.rs`, `docs/relay.md` ; Modify `crates/nyris-link/src/{lib.rs,gate.rs}`,
`crates/nyris-daemon/src/link/limits.rs` (utilise `nyris_link::bucket::Bucket`), `Cargo.toml` (membre,
`[workspace.dependencies]` : `rustls`, `tokio-rustls`, `nyris-relay`) ; Test : `#[cfg(test)]` de chaque module,
`tests/relay.rs`.

**Interfaces :**
- Consumes : `gate::{gate, accept, classify_head}` (J11a1 T4), `relay.proto` (tâche 1).
- Produces :
  - `nyris-link/src/bucket.rs` : `pub struct Bucket` (déplacé de `limits.rs` du démon, mêmes méthodes ; le démon le
    réimporte, ses tests ne changent pas).
  - `nyris-relay` (licence MIT ; dépendances : `nyris-link`, `nyris-protocol`, `tokio`, `tokio-tungstenite`, `rustls`
    (fournisseur `ring`), `tokio-rustls`, `ring`, `sha2`, `clap`, `tracing`) :
    - `main.rs` : `nyris-relay --bind <ip> [--port 443] [--data <dossier>]` (`--bind` obligatoire : absent → « Choisissez
      l'adresse d'écoute : --bind <ip> », sortie 2) ; `nyris-relay pin [--data <dossier>]` imprime `--relay-pin
      <base64url du SPKI>` et `--relay-key <base64url du secret>` ; dossier de données par défaut
      `$XDG_DATA_HOME/nyris-relay` (sinon `~/.local/share/nyris-relay`), 0700 ; premier lancement : clé TLS
      (`EcdsaKeyPair::generate_pkcs8`, ECDSA P-256) dans `relay.key` et secret d'admission (32 octets) dans
      `admission.secret`, 0600 ;
    - `tls.rs` : `pub fn server_config(pkcs8: &[u8]) -> Arc<rustls::ServerConfig>` : `CertifiedKey` dont la seule
      « chaîne » est le SPKI DER de la clé (`SubjectPublicKeyInfoDer`), résolu par `AlwaysResolvesServerRawPublicKeys`,
      clés brutes exigées (RFC 7250) ; TLS 1.3 ; `pub fn spki(pkcs8: &[u8]) -> Vec<u8>` ; l'implémenteur lit la
      documentation de `rustls` 0.23 (Context7 ou docs.rs) pour les noms exacts et note la version ;
    - `routes.rs` : `pub struct Routes` : `declare(&self, host: HostId, secret: &[u8; 32]) -> [u8; 16]` (`route_id =
      sha256(secret)[..16]` ; une route déjà tenue par une autre socket d'hôte est **reprise** : l'ancienne socket perd
      la route) ; `remove(&self, host, route_id)` (seulement par la socket qui la tient) ; `lookup(&self, route_id) ->
      Option<HostId>` ; aucune donnée persistée ;
    - `splice.rs` : `/v1/host` (contrôle : premier message `RelayHostHello`, secret d'admission comparé en temps
      constant (`subtle` ou `ring::constant_time`), faux → `RelayRefused { relay_admission_refused }` et fermeture) ;
      `/v1/client?route=<32 hex>` (route inconnue → `RelayRefused { route_unknown }` puis fermeture ; sinon `session`
      de 16 octets aléatoires, `RelayIncoming` à l'hôte, attente de `/v1/accept?session=<hex>` pendant 10 s) ;
      `/v1/accept?session=<hex>` (session inconnue → fermeture) ; soudure : messages binaires recopiés tels quels
      dans les deux sens, messages texte → fermeture ;
    - `limits.rs` : constantes de la spec (20 connexions/min par adresse, 16 sessions par route, 10 Mio/s par session
      (seau d'octets), messages de 64 Kio (`WebSocketConfig`), 10 s pour accepter, 120 s d'inactivité avec pings,
      1 000 sessions) ;
    - chemins HTTP passés par `gate` (TLS d'abord, puis `gate` sur le flux TLS : `Origin` → `403`, autre requête →
      `404`, sans corps) ;
    - journal (`tracing`) : connexion, refus, session ouverte et fermée, avec `route_id` tronqué à 4 octets ; jamais un
      octet de message ni le secret.
  - `docs/relay.md` (français) : héberger son relais (VPS, `--bind`, port 443, pare-feu), unité systemd d'exemple,
    `nyris-relay pin`, réglage côté hôte (`nyris serve --relay … --relay-pin … --relay-key …`, Réglages > Appareils >
    Relais), ce que voit le relais (adresses, tailles, instants, identifiant de route stable par appareil), ce qu'il ne
    voit jamais (aucun clair), mandataire TLS en TCP brut seulement.
- [ ] **Step 0 :** `uptime` ; versions de `rustls`, `tokio-rustls` du lock reprises ; contrôle de licence de
  `nyris-relay` (`cargo tree -p nyris-relay -e normal --prefix none --format '{p} {l}'`) ; `ring` « Apache-2.0 AND ISC »
  admis (chaque terme est permis).
- [ ] **Step 1 : tests rouges** (`tests/relay.rs`, relais sur `127.0.0.1:0`, client TLS de test qui épingle la clé) :
  `relay_needs_bind` ; `relay_admission` (`/v1/host` sans secret, avec un faux → `relay_admission_refused` ; bon →
  `RelayAck` à `RouteAdd`) ; `route_takeover_needs_secret` (une seconde socket d'hôte admise qui prouve le secret
  reprend la route ; une qui donne un autre secret obtient une autre route, la première reste) ;
  `route_unknown_refused` ; `splice_binary_only` ; `accept_timeout_10s` (horloge simulée) ; `relay_origin_403` ;
  `relay_plain_404` ; `relay_limits` (21ᵉ connexion d'une adresse dans la minute refusée ; 17ᵉ session d'une route
  refusée ; message de 65 Kio → fermeture) ; `relay_logs_no_bytes` (journal capturé : aucun octet de message, aucun
  secret) ; `pin_prints_spki` ; `raw_key_tls_only` (un client qui n'accepte que des certificats X.509 échoue).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-relay -p nyris-link -p nyris-daemon -- --test-threads=3 relay_
  route_ splice_ accept_timeout pin_prints raw_key bucket` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; `nice -n 10 cargo clippy -j 3 -p nyris-relay --all-targets -- -D warnings`.
- [ ] **Step 5 :** commit « nyris-relay : relais sans état, admission, routes, clés brutes, limites ».

### Task 6 : client du relais dans le démon — socket de contrôle, routes par appareil, acceptation (voie R)

**Files :** Create `crates/nyris-daemon/src/link/relay_client.rs`, `crates/nyris-link/src/tls.rs` ; Modify `crates/nyris-daemon/src/{server.rs,
link/{mod.rs,pairing.rs,devices.rs,session.rs,keys.rs}}`, `crates/nyris-app/src/settings_window/devices.rs` ; Test :
`#[cfg(test)]` de `relay_client.rs`, `crates/nyris-daemon/tests/relay.rs`, `devices.rs` (app).

**Interfaces :**
- Consumes : `keys::derive` (`nyris-route/v1`, J11a1 T5) ; `nyris-link/src/tls.rs` est créé par cette tâche (repris en 7) ; `session::run` (J11a1) ; `Offers`
  (J11a2) ; `devices::revoke` (J11a2).
- Produces :
  - `nyris-link/src/tls.rs` : `pub fn client_config(pin_spki: &[u8]) -> Arc<rustls::ClientConfig>` (clés brutes
    exigées, vérification de la signature du serveur par `rustls`, clé attendue égale à `pin_spki`, sinon erreur de
    poignée de main traduite en `LinkError::PinMismatch`) ; `pub async fn connect_relay(url: &str, pin: &[u8], path:
    &str) -> Result<WebSocketStream<TlsStream<TcpStream>>, LinkError>` (`wss://`, sans `Origin`).
  - `relay_client.rs` :
    - `pub(crate) fn route_secret(host_secret: &[u8; 32], id: &[u8]) -> [u8; 32]` (`derive(…, "nyris-route/v1", id)`) ;
      `pub(crate) fn route_id(secret: &[u8; 32]) -> [u8; 16]` ;
    - `pub(crate) struct RelayClient` : tâche de fond quand `relay.url` est posé : `connect_relay(url, pin, "/v1/host")`,
      `RelayHostHello { admission_secret }` (lu dans `link/relay.key`), `RelayRouteAdd` pour chaque appareil non
      révoqué et chaque offre vivante créée avec `relay` ; reconnexion 1 s → 60 s ; `RelayStatusChanged` publié ;
      `RelayIncoming { session, route_id }` → ouvre `/v1/accept?session=<hex>` et lance `session::run` sur ce flux
      avec `LinkPath::Relay` et la route comme clé de limite (en-tête : écart précisé) ; une route d'offre mène à
      `pair_session` (J11a2) ;
    - `add_device(&self, id)`, `remove_device(&self, id)` (appelés par l'appairage et par `devices::revoke`) ;
    - bras `relay_set` (`RelaySet` : URL, empreinte, secret d'admission écrit dans `link/relay.key` 0600 ; `clear` →
      retire tout), `relay_test` (connexion, épinglage, admission, latence → `RelayStatus`) ;
    - offres : `PairOfferCreate.relay` vrai et relais réglé → route `RELAY` (`relay_url`, `relay_pin`, `route_id` de
      l'offre) ajoutée à `PairOffer.routes` ; `PairAccepted.relay_route` = route de l'appareil.
  - App (`devices.rs`) : section « Relais » : URL, empreinte (`--relay-pin`), secret d'admission (champ masqué),
    « Tester » (`RelayTest` : « joignable », « clé différente », « admission refusée », latence) ; case « Proposer le
    relais » dans le dialogue d'appairage quand un relais est réglé.
- [ ] **Step 1 : tests rouges** :
  - `relay_client.rs` : `route_derivation_per_device` (deux appareils → deux routes ; même appareil → même route) ;
    `route_id_truncated_sha256`.
  - `crates/nyris-daemon/tests/relay.rs` (démon réel, relais de la tâche 5 dans le même test, appareil de test par
    `nyris-link`) : `relay_splice` (appareil appairé, session par le relais seul, `TerminalInput` d'une chaîne connue,
    sortie reçue ; un mandataire de test enregistre tout ce que voit le relais : la chaîne n'y est pas) ;
    `relay_pin_mismatch_refused` (empreinte fausse côté hôte → `relay_pin_mismatch`, aucune route) ;
    `revoke_removes_own_route` (révoquer A → la route de A est refusée par le relais, B passe encore) ;
    `pair_over_relay` (offre avec route de relais, appairage par le relais seul, code identique) ;
    `relay_reconnects` (relais redémarré → routes redéclarées dans le délai croissant).
  - App : `relay_section_test_button`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-link -p nyris-app
  -- --test-threads=3 route_derivation route_id_truncated relay_splice relay_pin_mismatch revoke_removes pair_over_relay
  relay_reconnects relay_section` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « démon : client du relais, routes par appareil, appairage par le relais ».

### Task 7 : chemins dans `nyris-link` — candidats, course, relais, retour au direct, bascule, journal de connexion (voie R)

**Files :** Create `crates/nyris-link/src/{paths.rs,resilient.rs}` ; Modify `crates/nyris-link/src/{lib.rs,client.rs}`,
`crates/nyris-daemon/src/{link/outbound.rs,server.rs}`, `crates/nyris-cli/src/auth.rs` ; Test : `#[cfg(test)]` de
`paths.rs`, `resilient.rs`, `crates/nyris-daemon/tests/relay.rs`.

**Interfaces :**
- Consumes : `open_session` (J11a2 T1), `connect_relay` (tâche 6), `Route` (J11a1, champs 30–32).
- Produces :
  - `paths.rs` :
    - `pub enum PathKind { Direct, Relay }` ; `pub struct Candidate { pub kind: PathKind, pub address: String, pub
      relay: Option<(String, Vec<u8>, [u8; 16])> }` ; `pub fn candidates(routes: &[v1::Route], last: Option<PathKind>)
      -> Vec<(Duration, Candidate)>` (pur : directs aux instants 0, 250, 500 ms… ; relais à 1,5 s, ou à 0 si `last ==
      Relay`) ;
    - `pub struct Connector { … }` ; `pub async fn race(&self, host_static: &[u8; 32], routes: &[v1::Route], last:
      Option<PathKind>, trace: &mut ConnLog) -> Result<(LinkConn, PathKind), LinkError>` (le premier `NK` réussi gagne,
      les autres sont abandonnés) ;
    - `pub struct Prober` : sur un lien relayé, une sonde directe (poignée de main `NK` sans `Hello`, mesurée) toutes
      les 60 s ; `pub fn should_return(&self, now) -> bool` (3 sondes de suite plus rapides que la dernière mesure du
      relais et ≥ 30 s sur le relais) ;
    - `pub struct ConnLog` : entrées `LinkTrace` (identifiant de trace de 8 caractères base32 par tentative, chemin,
      étape `tcp` / `tls` / `noise` / `hello`, durée, erreur), 200 dernières en mémoire ; `pub fn backoff(attempt:
      u32) -> Duration` (0,5 s doublé jusqu'à 30 s, sans plafond de tentatives).
  - `resilient.rs` : `pub struct Resilient` : client du protocole au-dessus de `LinkConn` qui survit à une bascule :
    `request(&self, method) -> Outcome` (`pub enum Outcome { Done(v1::Response), Unknown }` : une requête en vol quand
    le chemin tombe rend `Unknown`, **jamais renvoyée** ; seules `ChatSend` avec `message_id` et les requêtes à
    `client_op_id` sont renvoyées) ; flux de terminal suivis par `(terminal_id, last_seq)` et rattachés sur la nouvelle
    session (`TerminalAttach` depuis `last_seq`, J2) ; flux de chat par `after_seq` (J7) ; bascule : nouvelle session
    ouverte (course), flux rattachés, puis ancienne fermée ; `events() -> Receiver<LinkEvent>` (`PathChanged`,
    `Reconnecting { in }`, `Connected`, `ResultUnknown { id }`). C'est le cœur que J11d et J11e exposent aux apps.
  - `outbound.rs` (démon) : `remote_host_add` et les tunnels (J11a2) passent par `Connector::race` ; le dernier chemin
    réussi est gardé dans `remote_hosts.routes` (champ `last`) ; `ConnLog` du démon servi par `link_trace_list` ;
    `TunnelOpened.path` vaut `direct` ou `relay`.
  - CLI `auth.rs` : `nyris auth status --verbose` montre les dernières traces (identifiant, chemin, étape, durée,
    erreur).
- [ ] **Step 1 : tests rouges** :
  - `paths.rs` (horloge simulée) : `candidates_order` (directs décalés de 250 ms, relais à 1,5 s) ;
    `relay_first_when_last_relayed` ; `race_first_wins` (faux connecteurs : le second direct répond à 300 ms, le
    premier à 900 ms → le second gagne, le premier abandonné) ; `return_to_direct_after_3_probes_30s` (3 sondes rapides
    en 25 s → reste ; la 3ᵉ après 30 s → retour) ; `backoff_never_gives_up`.
  - `resilient.rs` (deux sessions simulées par `tokio::io::duplex`) : `inflight_becomes_unknown` ;
    `dedup_requests_resent` (`ChatSend` avec `message_id` renvoyé) ; `terminal_reattached_from_seq`.
  - `crates/nyris-daemon/tests/relay.rs` : `route_failover` (démon, relais local, appareil `Resilient` : direct coupé
    (mandataire de test fermé) → relais ; direct revenu → retour ; terminal rattaché sans trou de séquence ; un
    `TerminalInput` en vol à la coupure → `Unknown`, le terminal n'a reçu les octets qu'une fois au plus) ;
    `trace_ids_listed` (`LinkTraceList` rend les tentatives avec leur identifiant).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-link -p nyris-daemon --
  --test-threads=3 candidates_ relay_first race_first return_to_direct backoff_ inflight_ dedup_ terminal_reattached
  route_failover trace_ids` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; budget §5.31 relevé une fois par `relay_overhead` (aller-retour par le relais local moins
  direct, médiane de 50 essais ≤ 20 ms), test marqué `#[ignore]` hors CI (mesure, pas porte).
- [ ] **Step 5 :** commit « nyris-link : chemins, course, relais, retour au direct, bascule sans renvoi ».

### Task 8 : versions — hôte trop ancien, avis

**Files :** Create `crates/nyris-daemon/src/link/versions.rs` ; Modify `crates/nyris-daemon/src/link/outbound.rs`,
`crates/nyris-cli/src/{host.rs,auth.rs}` ; Test : `#[cfg(test)]` de `versions.rs`, `crates/nyris-daemon/tests/link.rs`,
`crates/nyris-cli/tests/host.rs`.

**Interfaces :**
- Consumes : `HelloRejected { reason: UNSUPPORTED_VERSION, daemon_protocol_version }` (J0), `HelloAck.capabilities`.
- Produces :
  - `versions.rs` : `pub(crate) fn verdict(ack: Result<&v1::HelloAck, &v1::HelloRejected>, needed: &[&str]) ->
    HostVersion` (pur : `Ok`, `TooOld { missing: Vec<String>, remote_protocol: u32 }`, `TooNew { remote_protocol }`) ;
    `RemoteHostState::TOO_OLD` posé et `RemoteHostStatus.error = "host_version"` ; message « Démon trop ancien sur
    <machine> » avec l'action : « mettez à jour Nyris sur cette machine » (démon géré : J11i ; serveur `--supervise`
    installé depuis une archive : « remplacez l'archive puis nyris serve --supervise --force ») ; une app de bureau
    distante qui se met à jour seule → J14 (texte « l'app se met à jour elle-même »).
  - CLI : `--host` vers un hôte trop ancien → `host_version`, sortie 2, avec le message ; `nyris auth status` montre
    « trop ancien ».
  - Les fils survivent au redémarrage d'un démon distant (reprise de J2 et J6) : rien de neuf, vérifié par
    `remote_restart_resumes`.
- [ ] **Step 1 : tests rouges** : `verdict_rules` ; `too_old_state_published` (démon distant de test qui n'annonce pas
  `link.v1` → `TOO_OLD`) ; `remote_restart_resumes` (démon distant redémarré : le terminal ouvert par le tunnel reprend
  après reconnexion) ; CLI `host_version_error`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 verdict_rules too_old_state remote_restart host_version` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « lien : hôte trop ancien, avis et action ».

### Task 9 : relecture adverse (`security-audit`) du relais, du client du relais et de `serve`, corrections

**Files :** Create `.superpowers/sdd/j11b-security-audit.md` ; Modify les fichiers des corrections,
`docs/security-link.md` (section « Relais »), `docs/relay.md`.

- [ ] **Step 1 :** un relecteur neuf avec le skill `security-audit` reçoit le code (`crates/nyris-relay/`,
  `nyris-link/src/{tls,paths,resilient,bucket}.rs`, `nyris-daemon/src/link/{relay_client,serve,tailscale,versions}.rs`,
  `nyris-cli/src/{serve,service}.rs`) et les §5.3, §5.12, §5.13, §5.14 de la spec, **pas** les conclusions de ce plan.
  Mission : se servir du relais sans secret d'admission, voler ou reprendre une route sans son secret, lire ou modifier
  le trafic relayé, épuiser le relais (sessions, octets, sockets à moitié ouvertes), contourner l'épinglage TLS, faire
  rejouer une mutation par une bascule, faire écrire une offre dans un journal du service, exposer le démon par
  `serve` sans adresse écrite. Rapport dans `.superpowers/sdd/j11b-security-audit.md`.
- [ ] **Step 2 :** chaque constat critique ou élevé → test rouge, correction, test vert ; un moyen corrigé ou écrit dans
  « Risques connus ». Aucun critique ou élevé ouvert.
- [ ] **Step 3 :** `docs/security-link.md` : section « Relais » (ce qu'il voit, ce qu'il ne voit pas, admission, routes
  par appareil, épinglage, traçabilité d'un appareil par son identifiant de route) ; `docs/relay.md` relu.
- [ ] **Step 4 :** suite des crates touchés une fois.
- [ ] **Step 5 :** commit « J11b : relecture adverse du relais et de serve, corrections ». **La fusion de J11b attend
  ce commit et la tâche 10** (spec §7).

### Task 10 : bout en bout, notices, `features.md`, étiquette `link-v1.0`

**Files :** Modify `crates/nyris-daemon/tests/relay.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`.

- [ ] **Step 1 : `j11b_end_to_end`** (relais local, démon « serveur » lancé par `nyris serve --bind 127.0.0.1 --relay
  … --no-pairing` sous un pseudo-terminal, démon « portable ») : `nyris pair --relay` sur le serveur, `nyris auth login`
  sur le portable par la seule route du relais (route directe volontairement fausse) ; `nyris --host serveur project
  list` ; mandataire direct rétabli → `auth status --verbose` montre le retour au direct.
- [ ] **Step 2 :** `THIRD_PARTY_NOTICES.md` : Orca (verbes et options de `serve`, supervision, détection de
  Tailscale, ordre des chemins) ; `rustls`, `tokio-rustls` et leurs licences ; `docs/features.md` (table ci-dessous).
- [ ] **Step 3 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, clippy du workspace,
  clippy Windows du démon, `cargo fmt --all --check`.
- [ ] **Step 4 :** commit « J11b : bout en bout, features.md ».
- [ ] **Step 5 : étiquette du cœur.** Après la fusion de J11b : si J11c est **déjà** fusionné, poser sur le commit de
  fusion l'étiquette annotée `link-v1.0` (« proto/ et nyris-link pour les apps mobiles : link.v1, link.relay.v1,
  notify.v1 ») et la pousser ; sinon J11c la pose à sa fusion (même règle, J11c tâche 6). Décision : **une seule
  étiquette `link-v1.0`, posée par le second fusionné de J11b et J11c** — pourquoi : les apps (J11d, J11e) ont besoin
  des trois capacités ; une étiquette par plan ferait deux mises à jour de sous-module pour rien.

## `docs/features.md` : lignes de J11b

| Ligne | Après J11b | Tâche |
|---|---|---|
| 446 `serve`, `reset-identity`, `restore`, `service` | `[x]` | 2, 3 |
| 573 démon sans fenêtre | `[~]` « `nyris serve` (J11b) ; fournisseurs de navigateur J12 ; profil servi J14 » | 2 |
| 587 `serve` (adresses, appairage, LAN, Tailscale, public, supervision, service) | `[x]` | 2, 4 |
| 588 Tailscale | `[x]` | 4 |
| 599 profils, export | `[~]` « identité du lien sauvegardée et restaurée (J11b) ; profils J14 » | 3 |
| 604 bascule entre chemins | `[x]` (cœur ; écrans J11d, J11e, J11f) | 7 |
| 607 relais avec approbation | `[x]` (approbation J11a2, relais auto-hébergé J11b) | 5, 6 |
| 614 versions décalées | `[~]` « hôte trop ancien (J11b) ; mise à jour des démons gérés J11i ; canaux J14 » | 8 |
| 622 appairage par le relais | `[~]` « côté hôte et cœur, sans compte (J11b) ; écrans J11d, J11e » | 6 |
| 624 plusieurs hôtes, modifier sans réappairer | `[~]` « routes modifiables, chemins (J11b) ; écrans J11d, J11e » | 7 |
| 626 transport relayé chiffré | `[x]` (Noise J11a1, relais J11b) | 5, 6 |
| 682 diagnostic avec identifiants de trace | `[~]` « traces dans le cœur et `auth status --verbose` (J11b) ; écrans J11d, J11e » | 7 |
| 691, 692, 693 relais d'Orca | `[x]` « remplacé par `nyris-relay`, instance sans état » | 5 |
| 696 contrats | `[~]` « `relay.proto` (J11b) ; notifications J11c ; connecteurs J13 » | 1 |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| `Resilient`, `Connector`, `Signer` exposés par UniFFI ; écrans de chemin et de journal de connexion | J11d T1, T4 ; J11e T1, T4 |
| Sessions de l'app par `Resilient`, puce de chemin par machine | J11f T2 |
| Démons gérés (mettre à jour depuis le client) ; pont SSH comme troisième chemin (`TunnelOpened.path = "ssh"`) | J11i |
| Service sous Windows ; profils | J14 |

## Self-review

- **Couverture** : §5.12 → 5, 6 (admission, routes, reprise, TLS brut, écoute, limites, ce que voit le relais,
  contrat, côté hôte) ; §5.13 → 7 (candidats, retour, bascule, reconnexion, modifier sans réappairer par
  `RemoteHostUpdate` de J11a2, diagnostic) ; §5.14 → 2, 3, 4, 8 ; §5.2 copies d'image → 3 ; §6 `relay_admission` (5),
  `relay_splice` (6), `route_failover` (7), navigateurs dans le relais (5), chemins (7). §7 : dix tâches, une pour une ;
  relecture adverse en 9.
- **Types** : `Bucket` (5) repris par le démon ; `client_config`, `connect_relay` (6) repris en 7 ; `Connector`,
  `Resilient`, `ConnLog` (7) repris par J11d, J11e, J11f ; `verdict` (8) repris par J11f.
- **Review Focus** : chaque ligne a son test.
