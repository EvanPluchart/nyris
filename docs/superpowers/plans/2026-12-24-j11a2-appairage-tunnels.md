# J11a2 — Appairage, appareils et tunnels : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j11*.md` et la spec
> `2026-12-28-j11-relay-distant-mobile-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** deuxième des treize plans de J11 (spec §7), **seul, après la fusion de J11a1**. Il sert le bloc
`link.v1` que J11a1 a numéroté et posé dans `link.proto` (section `// J11a2`) : offres et appairage à code, appareils
et révocation, gestes humains par défi, tunnels du démon local et délégation, Réglages > Appareils. Ensuite : J11b ∥
J11c.

**Goal :** à la fin de J11a2, deux machines s'appairent (QR ou code, confirmation par un code à 6 chiffres sur les deux
écrans), `nyris --host <machine> …` passe par un tunnel du démon local, un appareil se révoque (sessions fermées en
moins d'une seconde) et la révocation faite par un autre appareil s'annule sur l'hôte ; les gestes humains d'un
téléphone passent par un défi signé sur les octets exacts de la requête.

**Architecture :**
- **`nyris-link`** gagne `pair.rs` (URL d'offre, code de confirmation, client d'appairage) et `client.rs` (client de
  session : connexion, `NK`, `Hello` avec `DeviceProof` signée par un `Signer`). Le démon local (genre `machine`) et,
  plus tard, les apps mobiles (J11d, J11e, par UniFFI) s'en servent.
- **Démon** : `crates/nyris-daemon/src/link/{pairing.rs,devices.rs,audit.rs,human.rs,tunnel.rs,outbound.rs,
  peer_exe.rs}` ; `link/session.rs` (J11a1) admet le chemin `/v1/pair/<offer_id>` ; `server.rs` sert les bras du bloc.
- **CLI** : `crates/nyris-cli/src/{pair.rs,auth.rs,host.rs}` (`nyris pair …`, `nyris auth …`, options globales
  `--host`, `--environment`, `--pairing-code`).
- **App** : `crates/nyris-app/src/settings_window/devices.rs` (Réglages > Appareils), `crates/nyris-app/src/pair_dialog.rs`
  (QR, confirmation), entrée de rail `RailItem::Devices`, commandes de palette, notification « Nouvel appareil ».
- **QR** : `crates/nyris-runtime/src/qr.rs` (matrice de modules par le crate `qrcode`, sans rendu) ; la CLI la dessine en
  demi-blocs Unicode, l'app en carrés gpui.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, gpui `=0.3.0`, gpui-kit `1.0.0`, `snow`,
`ring`, `hkdf` (J11a1). **Crate neuf : `qrcode`** (spec §7, J11a2 tâche 1), sans la feature `image` (matrice seule) ;
version relevée à la tâche 1, licence contrôlée par `cargo tree` (Global Constraints).

**Spec :** `docs/superpowers/specs/2026-12-24-j11-relay-distant-mobile-design.md` : §5.2 (noms d'appareil, clé de
machine) ; §5.6 (lignes appairage et défis humains) ; §5.7 en entier ; §5.8 en entier ; §5.9 (ce qu'un téléphone ne
peut pas faire) ; §5.10 en entier (preuve humaine, récapitulatif) ; §5.11 en entier ; §5.26 lignes `pair`, `auth`,
options globales ; §5.28 lignes J11a1/J11a2 et codes ; §5.29 (palette, rail « Appareils ») ; §5.30 (dialogue
d'appairage) ; §5.32 (accessibilité) ; §6 `link_pair_confirm`, `revoke_undo`, `link_revoke_closes`, `link_human_rules`,
`tunnel_delegation`, CLI, App ; §7 « J11a2 » ; §8 l. 447, 448, 495, 585, 586, 596, 607, 621, 683, 697, J4 « Mobile ».
Contrôle du constructeur : `.superpowers/sdd/j11-spec-builder-check.md` (questions 2, 4, 5, 6, 8). Plans amont :
`2026-12-24-j11a1-lien-portees.md` (table des numéros, `LinkSession`, `admit`, `human_gesture`, `refusal`, `gate`,
`keys`), `2026-12-24-j8a-socle-cli.md` (`consent::{human, grant_full_access}`, `Caller`, `describe`, `endpoint::Peer`,
`PeerIdentity`), `2026-12-24-j8c-skills-rail.md` (`RailItem`), `2026-12-24-j6c-attention.md` (`notify.rs`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local
`/Users/e-pluchart/projects/perso/.refs/orca` : `src/shared/remote-runtime/pairing/{mobile-pairing-protocol-limits,
device-key-proof,mobile-device-label}.ts` (limites de l'appairage, preuve `register`), `src/cli/specs/{pair,auth}.ts`
(verbes), `src/renderer/src/components/settings/mobile*` (page des appareils). Chaque fichier qui reprend une forme le
dit en tête ; notices en tâche 6.

**Écart avec la spec §7 :** aucun dans l'ordre. Précisions :
- `TunnelOpened` sans `stream_id` (J11a1 : la connexion locale devient le tunnel).
- La requête qui porte une preuve humaine n'a pas de `method` : il est dans `HumanProof.request_bytes`, décodé après la
  vérification de l'empreinte (J11a1 tâche 1).
- La révocation de soi-même (`DeviceRevoke` de son propre `device_id`) ne demande pas de preuve humaine : se couper
  soi-même est sûr (forme de « Non » sûr, J10).

## Numéros

**Aucun numéro propre** (table de J11a1, ligne J11a2) : ce plan sert `Request` 276–292, `Response` 132–139, `Event`
39–42 et les messages de la section `// J11a2` de `link.proto`, tous posés par J11a1. Un champ manquant découvert ici
s'ajoute dans un message de `link.proto` créé par J11a1, au champ 20–29 (dizaine de J11a2) ; dans un message de J0 à
J10, aucun (le relever au coordinateur). Aucune migration (tables de `0016_link.sql`). Codes d'erreur de ce plan :
`pairing_expired`, `pairing_used`, `pairing_refused`, `pairing_burned`, `pairing_contested`, `pairing_kind_mismatch`,
`pairing_suspended`, `human_proof_invalid`, `challenge_expired`, `tunnel_refused`, `tunnel_depth`, `host_unknown`,
`host_offline`.

## Règles du coordinateur

0. **Une offre ne se crée que sur l'hôte, par un humain.** `PairOfferCreate` est `SCOPE_LOCAL_ONLY` (J11a1) ; la CLI
   (`nyris pair`) n'envoie la requête que si `consent::human` (J8a) est vrai, sinon sortie 3 ; l'app locale la crée
   par un clic. Propriétaire : **tâche 1**.
1. **Rien de secret sur le disque ni dans un journal.** `psk`, défis et `PairPending` vivent en mémoire du démon ;
   l'URL de l'offre ne s'écrit dans aucun journal du démon ; la CLI l'imprime au terminal (inerte après 5 min et après
   usage). Propriétaire : **tâche 1**.
2. **Une preuve humaine se vérifie avant de décoder.** `sha256(request_bytes)` est comparé au défi **avant** tout
   `prost::decode` ; un écart → `human_proof_invalid`, rien de décodé ni d'exécuté. Propriétaire : **tâche 3**.
3. **Le genre d'un tunnel se prouve par le processus, jamais par la parole.** `HostTunnelOpen.client_kind = DESKTOP`
   n'est retenu que si l'exécutable du processus pair du socket local est celui de l'app ; sinon `CLI`. Propriétaire :
   **tâche 4**.
4. **Révoquer coupe tout ce qui vient de l'appareil en ≤ 1 s** : sessions (J11a1 `close_device`), tunnels ouverts pour
   lui, défis, demandes d'appairage en attente qu'il devait accepter. Propriétaire : **tâche 2**.

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6**, une voie (un agent lourd). La tâche 5 (app) peut partir après 2 à côté de 3–4 si un
second agent est libre : elle ne touche que `nyris-app` et lit les requêtes de 1 et 2.

| Tâche | Fichiers touchés |
|---|---|
| 1 | `nyris-link/src/{pair.rs,client.rs,lib.rs}`, `nyris-runtime/src/{qr.rs,lib.rs,client.rs}`, `nyris-daemon/src/link/{pairing.rs,outbound.rs,session.rs,mod.rs}`, `server.rs`, `db/link.rs`, `nyris-cli/src/{pair.rs,auth.rs,main.rs}`, `Cargo.toml` |
| 2 | `nyris-daemon/src/link/{devices.rs,audit.rs,scope.rs,mod.rs}`, `server.rs`, `db/link.rs`, `main.rs`, `nyris-cli/src/pair.rs` |
| 3 | `nyris-daemon/src/link/{human.rs,mod.rs,limits.rs}`, `server.rs` (lectrice de `serve`), `confirm.rs`, `nyris-link/src/client.rs` |
| 4 | `nyris-daemon/src/link/{tunnel.rs,peer_exe.rs,outbound.rs}`, `server.rs`, `nyris-runtime/src/client.rs`, `nyris-cli/src/{host.rs,main.rs}` |
| 5 | `nyris-app/src/{settings_window/{devices.rs,mod.rs},pair_dialog.rs,rail.rs,commands.rs,notify.rs,daemon_state.rs}` |
| 6 | bout en bout, `THIRD_PARTY_NOTICES.md`, `docs/features.md`, `.superpowers/sdd/j11a2-security-audit.md` |

## Global Constraints

- Celles de J11a1 (protocole, cryptographie, exposition, portées, dépendances et licences, machine et tests) valent
  ici sans changement ; en particulier : `nice -n 10`, `cargo -j 3`, `--test-threads=3`, construire `nyris-daemon` et
  `nyris-pty-host` avant les tests du démon, `NYRIS_REQUIRE_DAEMON_TESTS=1`, clippy Windows du démon à chaque tâche qui
  le touche, aucun code GPL lu, Orca seulement dans son clone MIT, jamais `~/.ssh` réel (HOME temporaire).
- Limites de l'appairage (spec §5.6, mot pour mot) : « 5 échecs d'une même source sur une offre la brûlent pour cette
  source ; un `offer_id` inconnu ne compte que pour la source ; une offre n'est suspendue une heure qu'après 20 échecs
  par heure, sur des offres vivantes, depuis au moins 3 sources » ; défis humains : 10 par minute et par appareil ;
  offre : 5 minutes ; confirmation : 2 minutes.
- Code de confirmation : HKDF-SHA256 de l'empreinte de la poignée de main, étiquette `nyris-pair-sas/v1`, 6 chiffres,
  affiché `482 913` (3 + 3, chasse fixe).
- Preuve humaine : `nyris-device-proof/v1\0human\0<host_id>\0<device_id>\0<challenge>\0<sha256(request_bytes)>`,
  défi de 32 octets, 60 s, usage unique, lié à l'appareil et à la session.
- Textes d'interface en français, direction « Atelier » : graphite `#0e0f11`, **un seul accent ambre `#e0a458`**
  (focus, « a besoin de vous », bouton principal) ; QR sur fond clair dans les deux thèmes ; aucune autre couleur
  d'accent.
- App : aucun implémenteur ne lance `nyris-app` ni `Nyris.app` ; tests par fenêtres sans tête de gpui-kit.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, messages en français.

## Review Focus

1. **Un QR photographié** : l'attaquant consomme l'offre le premier → l'hôte voit deux demandes, le vrai téléphone
   voit « Deux appareils ont utilisé ce code : appairage annulé » ; aucun appareil n'est enregistré sans « Accepter ».
   → tâche 1 (`second_valid_handshake_contested`, `no_device_without_accept`).
2. **Un attaquant qui devine des `offer_id`** ou force le `psk` : chaque échec compte à sa source ; il ne brûle ni ne
   suspend l'offre d'un autre. → tâche 1 (`unknown_offer_counts_source_only`, `burn_per_source`,
   `suspension_needs_three_sources`).
3. **Un défi humain détourné** : défi demandé pour « ouvrir un terminal », signé, puis requête « accès complet » avec
   la même preuve → `human_proof_invalid` avant décodage ; défi rejoué, expiré, d'une autre session ou d'un autre
   appareil → refusé. → tâche 3 (`proof_other_bytes_refused`, `challenge_single_use`, `challenge_bound_to_session`).
4. **Un agent du portable qui se fait passer pour l'app** : il ouvre `HostTunnelOpen { client_kind: DESKTOP }` → le
   tunnel est `cli`, l'accès complet sur l'hôte sort avec 3 ; un tunnel de profondeur 2 → `tunnel_depth`. → tâche 4
   (`fake_desktop_tunnel_is_cli`, `bounce_depth_one`).
5. **Un voleur qui a le téléphone et sa biométrie** révoque tous les autres appareils → l'hôte annule localement ; une
   révocation faite sur l'hôte ne s'annule pas ; un appareil révoqué qui revient est refusé. → tâche 2
   (`unrevoke_only_remote_revocations`, `revoked_returns_refused`).

---

### Task 1 : appairage — offres, `NKpsk0`, confirmation à code, genres, `nyris pair`, `auth`, `--pairing-code`

**Files :** Create `crates/nyris-link/src/{pair.rs,client.rs}`, `crates/nyris-runtime/src/qr.rs`,
`crates/nyris-daemon/src/link/{pairing.rs,outbound.rs}`, `crates/nyris-cli/src/{pair.rs,auth.rs}` ; Modify
`crates/nyris-link/src/lib.rs`, `crates/nyris-runtime/src/{lib.rs,client.rs}`, `crates/nyris-daemon/src/{server.rs,
link/{mod.rs,session.rs},db/link.rs}`, `crates/nyris-cli/src/main.rs`, `Cargo.toml` (`qrcode`) ; Test : `#[cfg(test)]`
de `pair.rs`, `qr.rs`, `pairing.rs`, `crates/nyris-daemon/tests/link.rs`, `crates/nyris-cli/tests/pair.rs`.

**Interfaces :**
- Consumes : `noise::{initiator, responder, Pattern::Pair, client_handshake, server_handshake}`, `proof::{proof_message,
  verify_p256, MachineKey}`, `label::sanitize_label`, `ws::{connect, pair_path}`, `stream::pump`, `gate` (J11a1 T3–T4) ;
  `keys::{load_or_create, machine_key}` (J11a1 T5) ; `Db::device_insert` (J11a1 T4) ; `consent::human` (J8a) ;
  messages `PairOffer`, `PairRequest`, `PairPending`, `PairDecision`, `PairResult`, `PairAccepted`, `RemoteHost*`
  (J11a1 T1).
- Produces :
  - `nyris-link/src/pair.rs` :
    - `pub const OFFER_SCHEME: &str = "nyris://pair?c=";` ; `pub fn offer_url(o: &v1::PairOffer) -> String`
      (base64url sans remplissage de l'encodage protobuf) ; `pub fn parse_offer(s: &str) -> Result<v1::PairOffer,
      LinkError>` (accepte l'URL entière ou la seule valeur de `c` collée ; `version != 1` → `Protocol("offer
      version")` ; `psk` de 32 octets, `offer_id` de 16, `host_static` de 32, sinon erreur) ;
    - `pub fn sas(handshake_hash: &[u8; 32]) -> String` (HKDF-SHA256, sel vide, info `nyris-pair-sas/v1`, 4 octets lus
      en `u32` gros-boutiste modulo 1 000 000, six chiffres avec zéros) ; `pub fn sas_display(s: &str) -> String`
      (`"482913"` → `"482 913"`) ;
    - `pub struct PairOutcome { pub accepted: Option<v1::PairAccepted>, pub refused: Option<v1::Error>, pub sas:
      String }` ; `pub async fn pair(addr: &str, offer: &v1::PairOffer, req: PairDraft, signer: &dyn Signer,
      on_sas: impl FnOnce(&str) + Send) -> Result<PairOutcome, LinkError>` : `connect(addr, pair_path(offer_id))`,
      `NKpsk0` initiateur, `on_sas(sas(empreinte))` aussitôt (l'appareil montre le code avant l'acceptation), envoie
      `PairRequest` (preuve `register` signée par le `Signer`, preuve humaine `register` par la clé humaine si
      `human_key`), attend `PairResult` (2 min 10 s au plus).
  - `nyris-link/src/client.rs` : `pub trait Signer: Send + Sync { fn public_key(&self) -> [u8; 65]; fn sign(&self,
    usage: Usage, msg: Vec<u8>) -> BoxFuture<'static, Result<Vec<u8>, LinkError>>; fn human_key(&self) ->
    Option<[u8; 65]>; fn sign_human(&self, msg: Vec<u8>) -> BoxFuture<'static, Result<Vec<u8>, LinkError>>; }`
    (`futures_util::future::BoxFuture` ; c'est le trait que J11d expose aux apps par UniFFI) ; `impl Signer for
    MachineKey` (pas de clé humaine) ; `pub struct LinkConn { pub piped: Piped, pub handle: PumpHandle, pub
    handshake_hash: [u8; 32] }` ; `pub async fn open_session(addr: &str, host_static: &[u8; 32]) -> Result<LinkConn,
    LinkError>` (`/v1/link`, `NK`, pompe) ; `pub async fn device_proof(conn: &LinkConn, device_id: &str, signer:
    &dyn Signer) -> Result<v1::DeviceProof, LinkError>` (preuve `auth` sur l'empreinte).
  - `nyris-runtime/src/qr.rs` : `pub fn modules(text: &str) -> Vec<Vec<bool>>` (crate `qrcode`, correction `M`, marge
    de 2 modules) ; `pub fn half_blocks(m: &[Vec<bool>]) -> String` (deux rangées par ligne : `▀`, `▄`, `█`, espace ;
    noir sur clair, comme l'app).
  - `link/pairing.rs` (démon) :
    - `pub(crate) struct Offer { pub id: [u8; 16], psk: Zeroizing<[u8; 32]>, pub kind: DeviceKind, pub scope:
      DeviceScope, pub routes: Vec<v1::Route>, pub expires_at: Instant, state: OfferState, failures: HashMap<IpAddr,
      u32> }` ; `enum OfferState { Open, Pending { pending_id: String, by: SocketAddr }, Burned }`.
    - `pub(crate) struct Offers` (en mémoire, `Mutex`) : `create(&self, state, req: &v1::PairOfferCreate) ->
      Result<v1::PairOfferCreated, v1::Error>` (`load_or_create` : première clé d'hôte ; partage éteint →
      `link_disabled` ; `addresses` vides → adresses liées de `LinkSettings.bound` ; `offer_id` et `psk` tirés par
      `getrandom` ; 5 min) ; `cancel(&self, offer_id)` ; `lookup(&self, offer_id: &[u8; 16], source: IpAddr) ->
      Result<(psk, kind), v1::Error>` (inconnue → `limits.fail(source)` seulement ; expirée → `pairing_expired` ;
      brûlée pour cette source → `pairing_burned` ; suspendue → `pairing_suspended`) ; `failed(&self, offer_id, source)`
      (5 échecs d'une source → brûlée pour elle ; 20 par heure depuis ≥ 3 sources → suspendue 1 h) ;
      `begin(&self, offer_id, source) -> Result<String, v1::Error>` (première poignée de main valide → `Pending` ;
      une seconde poignée de main valide → l'offre brûle, les deux demandes reçoivent `pairing_contested`) ;
      `decide(&self, pending_id, accept: bool)` ; échéance de 2 min sans décision → `pairing_refused`.
    - `pub(crate) async fn pair_session(ws, offer_id, source, state)` : appelée par `session::run` (J11a1) pour un
      chemin `/v1/pair/<32 hex>` ; `responder(Pair { psk })`, `server_handshake(max_msg = 1 024)` (un `psk` faux échoue
      au message 1 → `failed`), pompe, lit **une** trame `PairRequest` (≤ 1 Kio avant décision) ; vérifie : genre égal
      à celui de l'offre (sinon `pairing_kind_mismatch`), `public_key` SEC1 de 65 octets, `proof` =
      `proof_message(Register, empreinte)` signée par `public_key`, `human_proof` signée par `human_key` si présente ;
      nom passé par `sanitize_label` ; publie `Event.pair_pending` (`PairPending { pending_id, sas, label, kind, scope,
      key_hw, os, offer_id }`) ; attend la décision ; acceptée → `device_insert` (`kind`, `scope` de l'offre,
      `paired_via` = `lan`, `tailscale` ou `direct` selon l'adresse, `key_hw`), `DevicesChanged`, `PairResult {
      accepted: PairAccepted { device_id, host_name, routes, host_id, os }, sas }` ; refusée → `PairResult { refused:
      pairing_refused }`.
    - Bras de `server.rs` : `pair_offer_create`, `pair_offer_cancel`, `pair_decision` (portée `HUMAN_GESTURE` de
      J11a1 : l'app locale, un téléphone avec preuve humaine (tâche 3), l'app d'un autre ordinateur par son tunnel
      (tâche 4)).
  - `link/outbound.rs` (côté machine qui s'appaire) : `pub(crate) async fn remote_host_add(state, req:
    &v1::RemoteHostAdd, conn: &ConnHandle) -> Result<v1::RemoteHosts, v1::Error>` : `parse_offer` ; genre de l'offre
    `MOBILE` → `pairing_kind_mismatch` (« Ce code est pour un téléphone ») ; `machine_key` ; essaie les routes
    directes une à une (J11b ajoute la course et le relais) ; publie `RemoteHostStatus { state: PAIRING, sas }` à la
    connexion qui a demandé ; acceptée → ligne `remote_hosts` (`kind = 'paired'`, `host_static_pub`, `routes`,
    `device_id` rendu par l'hôte, `os`, `name`), `RemoteHostsChanged` ; bras `remote_host_add` (portée
    `LOCAL_ONLY`).
  - CLI `pair.rs` : `nyris pair [--mobile] [--address <ip>]… [--relay] [--read-only] [--json]` : `consent::human` faux
    → sortie 3, `confirmation_required`, « Seul un humain crée une offre : lancez nyris pair vous-même » ; sinon
    `PairOfferCreate` ; imprime le QR (`half_blocks`), le lien, « Expire dans 5 min » ; à `PairPending` : « Appairer
    « <nom> » (<téléphone|ordinateur>, <lecture seule|contrôle>) ? Code <sas> [o/N] » → `PairDecision` ; Ctrl-C →
    `PairOfferCancel`. `--relay` sans relais réglé → `relay_unreachable`, « Aucun relais réglé (nyris serve --relay) »
    (J11b le sert). `--json` : `{offer_id, url, expires_at_ms}` puis une ligne par événement, sans question
    (décision par l'app).
  - CLI `auth.rs` : `nyris auth login <code>` → `RemoteHostAdd`, affiche « Code : 482 913 — comparez avec l'écran de
    l'hôte », attend `RemoteHostsChanged` ou le refus ; `nyris auth logout <hôte>` → `RemoteHostRemove { revoke_remote:
    true }` (tâche 4 sert le bras) ; `nyris auth status [--verbose]` → `RemoteHostList` (nom, état, chemin ;
    `--verbose` : routes, dernière connexion). Option globale `--pairing-code <code>` (`main.rs`) : `auth login` puis
    la commande demandée sur cet hôte (`--host`, tâche 4).
- [ ] **Step 0 :** `uptime` ; ajouter `qrcode` (dernière version, `default-features = false`) ; contrôle de licence.
- [ ] **Step 1 : tests rouges** :
  - `pair.rs` (nyris-link) : `offer_url_roundtrip` ; `offer_url_paste_value_only` ; `offer_bad_version_refused` ;
    `sas_same_both_sides` (empreinte égale → même code ; `sas_display` en 3 + 3) ; `sas_golden` (empreinte fixe → code
    fixe).
  - `qr.rs` : `qr_modules_square` ; `half_blocks_two_rows_per_line`.
  - `pairing.rs` (horloge simulée) : `offer_expires_5min` ; `unknown_offer_counts_source_only` ; `burn_per_source` (5
    échecs de A → brûlée pour A, B réussit) ; `suspension_needs_three_sources` (25 échecs de deux sources → pas de
    suspension ; 20 depuis trois → `pairing_suspended` 1 h) ; `second_valid_handshake_contested` ;
    `kind_mismatch_refused` ; `decision_timeout_refused` (2 min) ; `cancel_kills_offer`.
  - `tests/link.rs` (démon réel, client `nyris-link::pair`) : `link_pair_confirm` (offre, appairage, `PairPending` avec
    le même code que le client, « Accepter » → `Devices` contient l'appareil, son nom nettoyé ; la session `NK` suivante
    avec la clé enregistrée → `HelloAck.link`) ; `no_device_without_accept` (sans décision → `pairing_refused`, aucune
    ligne) ; `offer_used_once` (après acceptation, même offre → `pairing_used`) ; `wrong_psk_fails_message1` ;
    `register_proof_required` (preuve `auth` au lieu de `register` → refus) ; `offer_create_refused_on_link`
    (`local_only`) ; `machine_pairs_machine` (deux démons : B crée une offre `machine`, A fait `RemoteHostAdd` →
    `remote_hosts` de A et `devices` de B remplis, `kind = machine`).
  - `crates/nyris-cli/tests/pair.rs` (`assert_cmd`) : `pair_without_human_exits_3` (stdin non terminal) ;
    `pairing_code_expired` (`--pairing-code` d'une offre expirée → `pairing_expired`, sortie non nulle) ;
    `pair_json_shape`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-link -p nyris-runtime -p nyris-daemon -p nyris-cli
  -- --test-threads=3 offer_ sas_ qr_ half_blocks unknown_offer burn_ suspension second_valid kind_mismatch
  decision_timeout cancel_kills link_pair no_device offer_used wrong_psk register_proof offer_create machine_pairs
  pair_without pairing_code pair_json` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « lien : appairage à code, offres en mémoire, nyris pair, nyris auth ».

### Task 2 : appareils — liste, révocation, annulation locale, expiration, journal d'accès

**Files :** Create `crates/nyris-daemon/src/link/{devices.rs,audit.rs}` ; Modify `crates/nyris-daemon/src/{server.rs,
main.rs,link/{mod.rs,scope.rs},db/link.rs}`, `crates/nyris-cli/src/pair.rs` ; Test : `#[cfg(test)]` de `devices.rs`,
`audit.rs`, `crates/nyris-daemon/tests/link.rs`, `crates/nyris-cli/tests/pair.rs`.

**Interfaces :**
- Consumes : `Sessions::close_device` (J11a1 T4), `Offers` (tâche 1), `admit`, `method_name` (J11a1 T6), table
  `devices`, `link_audit`.
- Produces :
  - `devices.rs` :
    - `pub(crate) fn list(state, include_revoked: bool) -> v1::Devices` (nom, genre, portée, `key_hw`, `paired_via`,
      `last_seen_at_ms`, `sessions` comptées dans `Sessions`, `last_path`, `revoked_at_ms`, `revoked_by` ; jamais
      `public_key` ni `human_key` dans la réponse : vides) ;
    - `pub(crate) fn revoke(state, id: &str, by: &str) -> Result<(), v1::Error>` (`by` : `host` pour une connexion
      locale, `device:<id>` pour le lien) : `revoked_at_ms`, `revoked_by`, `notify_*` effacés (colonnes de J11c, mises à
      `NULL`), `close_device`, tunnels de l'appareil fermés (`Tunnels::close_for`, tâche 4), défis annulés
      (`Challenges::drop_device`, tâche 3), `DevicesChanged` ; déjà révoqué → `Ok` (idempotent) ; inconnu →
      `device_unknown` ;
    - `pub(crate) fn unrevoke(state, id) -> Result<(), v1::Error>` : seulement si `revoked_by` commence par
      `device:` (sinon `scope_denied`, « Une révocation faite sur cette machine ne s'annule pas ») ; portée `LOCAL_ONLY`
      (J11a1) et, en CLI, `consent::human` ;
    - `pub(crate) fn rename(state, id, name)` (`sanitize_label`) ;
    - `pub(crate) async fn expiry_loop(state)` : au démarrage puis toutes les 24 h, appareils sans connexion depuis
      180 jours (`last_seen_at_ms`, sinon `created_at_ms`) révoqués avec `revoked_by = 'expiry'`, une ligne au journal
      du démon par appareil.
    - Règle de `DeviceRevoke` sur le lien : son propre `device_id` → permis sans preuve (`admit` de J11a1 reçoit
      l'exception : `scope_of` rend `HumanGesture`, `admit` laisse passer quand `req.device_id ==
      conn.link.device_id`) ; un autre → geste humain (tâche 3).
  - `audit.rs` : `pub(crate) fn record(state, conn: &ConnHandle, method: &request::Method, target: Option<&str>,
    outcome: &str)` : lien seulement ; chaque mutation (`mutates()`) et chaque refus de `admit` (code d'erreur en
    `outcome`), jamais une lecture ; `target` = espace, terminal ou appareil visé (identifiant, jamais un contenu) ;
    purge à 30 jours et 50 000 lignes (dans `expiry_loop`) ; `pub(crate) fn list(state, req: &v1::LinkAuditList) ->
    v1::LinkAudit` (100 par page, `before_ms`). `admit` (J11a1) appelle `record` pour chaque refus ; `serve` pour chaque
    mutation réussie.
  - Bras de `server.rs` : `device_list`, `device_rename`, `device_revoke`, `device_unrevoke`, `link_audit_list`.
  - CLI `pair.rs` : `nyris pair devices [--all] [--json]`, `nyris pair revoke <id> [--yes]` (`consent::human` sinon 3 ;
    question « Révoquer « <nom> » ? » sauf `--yes`), `nyris pair unrevoke <id>` (humain), `nyris pair rename <id>
    <nom>`, `nyris pair log [--device <id>] [--json]`.
- [ ] **Step 1 : tests rouges** :
  - `devices.rs` (horloge simulée) : `list_hides_keys` ; `revoke_idempotent` ; `unrevoke_only_remote_revocations`
    (`device:x` → relevée ; `host`, `instance`, `expiry` → `scope_denied`) ; `expiry_180_days_daily` (appareil vu il y
    a 179 jours → gardé ; le lendemain, sans redémarrage → révoqué `expiry`).
  - `audit.rs` : `audit_mutations_and_refusals_only` (lecture → aucune ligne ; `TerminalInput` → une ligne ; refus
    `scope_denied` → une ligne) ; `audit_purged`.
  - `tests/link.rs` : `link_revoke_closes` (révoquer pendant un flux de terminal → session fermée en ≤ 1 s, reconnexion
    → `DeviceRevoked`) ; `revoke_undo` (révocation par un appareil, annulée localement → l'appareil se reconnecte ;
    révocation par l'hôte → `unrevoke` refusé) ; `revoked_returns_refused` ; `self_revoke_without_proof` (un `Mobile`
    révoque son propre appareil sans preuve → accepté ; un autre appareil → `human_required`).
  - `crates/nyris-cli/tests/pair.rs` : `pair_devices_json` ; `pair_revoke_needs_human`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 list_hides revoke_ unrevoke_ expiry_ audit_ link_revoke revoked_returns self_revoke pair_devices
  pair_revoke` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « lien : appareils, révocation annulable sur l'hôte, expiration, journal d'accès ».

### Task 3 : gestes humains — défis sur les octets exacts, preuves humaines

**Files :** Create `crates/nyris-daemon/src/link/human.rs` ; Modify `crates/nyris-daemon/src/{server.rs,confirm.rs,
link/{mod.rs,limits.rs}}`, `crates/nyris-link/src/client.rs` ; Test : `#[cfg(test)]` de `human.rs`,
`crates/nyris-daemon/tests/link.rs`.

**Interfaces :**
- Consumes : `proof::human_message`, `verify_p256` (J11a1 T3) ; `describe(method, state)` (J8a T9, résumé français) ;
  `human_gesture`, `refusal` (J11a1 T6) ; `LinkSession` (J11a1 T4) ; `HostIdentity` (`host_id`, J11a1 T5).
- Produces :
  - `human.rs` :
    - `pub(crate) struct Challenge { pub bytes: [u8; 32], pub digest: [u8; 32], pub device_id: String, pub session:
      u64, pub expires_at: Instant }` ; `pub(crate) struct Challenges` (en mémoire) : `issue(&self, session:
      &LinkSession, request_bytes: &[u8], now) -> Result<v1::Challenge, v1::Error>` : genre `Mobile` seul (ou `Desktop`
      délégué avec `human_key`, tâche 4) ; 10 par minute et par appareil (`rate_limited`) ; `request_bytes` décodés
      **pour le résumé seulement** (`describe` ; illisible → `invalid_argument`) ; défi de 32 octets aléatoires, 60 s ;
      rend `Challenge { challenge, summary, expires_at_ms }` ; `take(&self, session, challenge: &[u8]) ->
      Result<Challenge, v1::Error>` (usage unique ; autre session ou autre appareil → `human_proof_invalid` ; expiré →
      `challenge_expired`) ; `drop_device(&self, id)`.
    - `pub(crate) fn verify(state, session: &LinkSession, proof: &v1::HumanProof) -> Result<request::Method,
      v1::Error>` : `take` ; `sha256(proof.request_bytes) == challenge.digest` **avant** tout décodage (sinon
      `human_proof_invalid`) ; clé humaine = `devices.human_key` (lien direct) ou `Delegation.human_key` (tunnel) ;
      `verify_p256(clé, human_message(host_id, device_id, challenge, digest), signature)` ; puis `v1::Request::decode`
      des octets, `method` rendu (absent → `invalid_argument`).
  - `server.rs` (lectrice de `serve`) : une requête avec `human` posé et sans `method` → `human::verify` → la méthode
    décodée suit le chemin ordinaire (`admit`, interdits, gardes de J8, `dispatch`) avec `conn.link.proven =
    Some(method_name)` pour cette seule requête ; `human` posé **et** `method` posé → `invalid_argument` (« human
    proof carries its own request ») ; `human` sur une connexion locale → `invalid_argument`.
  - `LinkSession::human_proven(&self, m: &request::Method) -> bool` (J11a1 T6 l'appelait, toujours faux) : vrai si la
    requête en cours a été décodée d'une preuve valide. `confirm::human_gesture` (J11a1) devient donc vrai pour un
    `Mobile` prouvé.
  - Bras `human_challenge` (portée `CONTROL_HUMAN_KIND`).
  - `nyris-link/src/client.rs` : `pub async fn proven_request(conn, signer: &dyn Signer, host_id, device_id,
    request_bytes: Vec<u8>, challenge: v1::Challenge) -> Result<v1::Request, LinkError>` (signe par `sign_human`,
    rend la requête à envoyer : `id`, `human`, pas de `method`) — utilisé par les apps et par les tests.
- [ ] **Step 1 : tests rouges** :
  - `human.rs` (horloge simulée) : `challenge_single_use` ; `challenge_expires_60s` ; `challenge_bound_to_session`
    (autre session du même appareil → refusé) ; `challenges_10_per_min` ; `digest_checked_before_decode` (octets
    différents et non décodables → `human_proof_invalid`, aucun appel à `decode` : compteur de test) ;
    `cli_kind_cannot_get_challenge`.
  - `tests/link.rs` : `link_human_rules` (`agent launch` en accès complet : tunnel `cli` → `human_required`, `--yes`
    sans effet ; `mobile` sans preuve → `human_required` ; preuve d'une autre action (`proof_other_bytes_refused`) →
    `human_proof_invalid` ; bonne preuve → accepté ; la même preuve rejouée → refusée) ; `pair_decision_from_phone`
    (un téléphone `control` accepte un nouvel appareil avec preuve → accepté ; sans preuve → `human_required`) ;
    `revoke_other_from_phone_needs_proof`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-link --
  --test-threads=3 challenge digest_checked cli_kind_cannot link_human pair_decision_from revoke_other proof_other` →
  FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « lien : gestes humains par défi sur les octets exacts ».

### Task 4 : tunnels du démon local, genre prouvé par le processus, délégation, `--host`

**Files :** Create `crates/nyris-daemon/src/link/{tunnel.rs,peer_exe.rs}`, `crates/nyris-cli/src/host.rs` ; Modify
`crates/nyris-daemon/src/{server.rs,link/{outbound.rs,mod.rs,session.rs}}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-cli/src/main.rs`, `crates/nyris-daemon/Cargo.toml` (`windows-sys` : `Win32_System_Pipes`,
`Win32_System_Threading`) ; Test : `#[cfg(test)]` de `tunnel.rs`, `peer_exe.rs`, `crates/nyris-daemon/tests/link.rs`,
`crates/nyris-cli/tests/host.rs`.

**Interfaces :**
- Consumes : `endpoint::Peer { pid }` (J8a T5) ; `client::{open_session, device_proof}` (tâche 1) ; `machine_key` ;
  `remote_hosts` ; `effective`, `Sessions` (J11a1) ; `human::verify` (tâche 3).
- Produces :
  - `peer_exe.rs` : `pub(crate) fn exe_of(pid: u32) -> Option<PathBuf>` (macOS `proc_pidpath`, Linux
    `/proc/<pid>/exe`, Windows `QueryFullProcessImageNameW`) ; `pub(crate) fn app_executables() -> Vec<PathBuf>`
    (`nyris-app` voisin de `current_exe()` ; sous macOS, `…/Nyris.app/Contents/MacOS/nyris-app` du paquet qui contient
    le démon) ; `pub(crate) fn proven_kind(peer: &Peer, declared: ClientKind) -> ClientKind` (`DESKTOP` déclaré et
    exécutable canonique égal à l'un d'eux → `Desktop` ; sinon `Cli` ; `MOBILE` et `PEER` déclarés en local → `Cli`).
  - `tunnel.rs` :
    - `pub(crate) struct Tunnels` : `open_local(state, conn: &ConnHandle, req: &v1::HostTunnelOpen, stream) ->
      Result<(), v1::Error>` : hôte inconnu → `host_unknown` ; aucune route jointe → `host_offline` ; sinon
      `open_session` vers l'hôte, réponse `TunnelOpened { host_id, path: "direct" }` écrite sur la connexion locale,
      puis la connexion locale devient le tunnel : la **première trame** du client (son `Hello`) est lue, décodée et
      réécrite — `auth = DeviceProof` signée par la clé de machine sur l'empreinte de **cette** session,
      `delegation = Delegation { client_kind: proven_kind, scope: DeviceScope::Control (ou Read si le client local
      l'a demandé), origin_label: machine.name, human_key: vide, depth: 0 }` — puis octets recopiés dans les deux
      sens jusqu'à la fermeture de l'un ; `close_for(&self, device_id)` ;
    - rebond sur un lien : `open_bounce(state, session: &LinkSession, req, stream)` : genre effectif `Mobile` ou
      `Desktop` seulement (portée `CONTROL_HUMAN_KIND` de J11a1, revérifiée) ; `session.delegation.depth >= 1` →
      `tunnel_depth` ; délégation transmise : `client_kind` de la session, `scope` = la plus petite, `origin_label` =
      nom de l'appareil d'origine, `human_key` = clé humaine de l'appareil (téléphone) ou celle de sa délégation,
      `depth + 1` ;
    - côté hôte final : `Delegation.scope` ne peut que baisser (`effective`, J11a1) ; `human_key` déléguée admise pour
      `human::verify` (spec §5.11) ; `client_kind = DESKTOP` délégué reçu d'une machine compte comme `Desktop`.
  - Bras `host_tunnel_open` (local : tout genre, genre prouvé ; lien : rebond), `remote_host_list`,
    `remote_host_update` (surnom, routes, reconnexion, teinte ; local), `remote_host_remove` (`revoke_remote` → ouvre
    une session et envoie `DeviceRevoke` de soi-même, sans preuve, tâche 2 ; puis `removed_at`), `RemoteHostStatus`
    publié à chaque changement d'état.
  - `nyris-runtime/src/client.rs` : `pub async fn connect_host(paths: &Paths, host: &str, kind: ClientKind) ->
    Result<Connection, ClientError>` : connexion locale, `HostTunnelOpen`, puis `handshake` ordinaire sur le même flux
    (le jeton local n'est jamais envoyé dans le tunnel : `Hello.auth` vide, le démon local le remplace).
  - CLI `host.rs` + `main.rs` : options globales `--host <sélecteur>` (id, nom ou surnom de `RemoteHostList`) et
    `--environment` (alias) ; toute commande qui ouvre une connexion passe par `connect_host` quand l'option est posée ;
    erreurs `host_unknown` (« Machine inconnue : <sélecteur> — nyris auth status ») et `host_offline`.
- [ ] **Step 1 : tests rouges** :
  - `peer_exe.rs` : `proven_kind_rules` (exécutable égal → `Desktop` ; autre chemin → `Cli` ; `MOBILE` déclaré en local
    → `Cli`) ; `exe_of_self` (le pid du test → `current_exe`).
  - `tunnel.rs` : `hello_rewritten` (le `Hello` sortant porte `DeviceProof` de la machine et la délégation ; le jeton
    local d'origine n'est jamais transmis) ; `scope_only_lowers` (délégation `CONTROL` vers un appareil `READ` → `READ`).
  - `tests/link.rs` (deux démons A et B sur la boucle locale, A appairé à B en `machine`) : `fake_desktop_tunnel_is_cli`
    (processus de test qui déclare `DESKTOP` → sur B, `--full-access` → `human_required`) ; `tunnel_delegation`
    (téléphone de test appairé à A en `mobile` → rebond vers B : sur B, genre `Mobile`, portée du téléphone, preuve
    humaine signée par le téléphone vérifiée par B contre la `human_key` déléguée) ; `bounce_depth_one` (rebond depuis
    un tunnel déjà rebondi → `tunnel_depth`) ; `bounce_refused_to_cli` (un `Cli` sur le lien demande un rebond →
    `scope_denied`) ; `logout_revokes_remote` (`RemoteHostRemove { revoke_remote: true }` → l'appareil de A révoqué
    sur B, `revoked_by = device:<A>`).
  - `crates/nyris-cli/tests/host.rs` : `host_offline_error` (`--host` vers un hôte dont la route ne répond pas →
    `host_offline`) ; `host_unknown_error` ; `host_runs_command` (`nyris --host b project list --json` → projets de B).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 proven_kind exe_of_self hello_rewritten scope_only fake_desktop tunnel_delegation bounce_
  logout_revokes host_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon (`GetNamedPipeClientProcessId`, `QueryFullProcessImageNameW`).
- [ ] **Step 5 :** commit « lien : tunnels du démon local, genre prouvé, délégation, --host ».

### Task 5 : app — Réglages > Appareils, dialogue d'appairage, rail « Appareils »

**Files :** Create `crates/nyris-app/src/settings_window/devices.rs`, `crates/nyris-app/src/pair_dialog.rs` ; Modify
`crates/nyris-app/src/{settings_window/mod.rs,rail.rs,commands.rs,notify.rs,daemon_state.rs,main.rs}` ; Test :
`#[cfg(test)]` de `devices.rs`, `pair_dialog.rs`, fenêtres sans tête de gpui-kit.

**Interfaces :**
- Consumes : requêtes `link_settings_get|set`, `pair_offer_create|cancel`, `pair_decision`, `device_list|revoke|
  unrevoke`, `link_audit_list` ; événements `devices_changed`, `pair_pending` ; `qr::modules` (tâche 1) ;
  `RailItem` (J8c, `rail.rs`) ; `notify.rs` (J6c) ; `NyrisTokens` (`nyris-ui/src/tokens.rs`).
- Produces :
  - `settings_window/devices.rs` : page « Appareils » :
    - « Partager cette machine » (interrupteur, `LinkSettingsSet.enabled`) ; sous lui, les adresses proposées
      (`candidates`, Tailscale d'abord, libellées « Tailscale », « réseau local », « réseau privé 100.64/10 ») à cocher,
      le port, l'état de chaque écoute (`bound` : « écoute », « adresse absente », erreur) ; aucune case pour la boucle
      locale ni `0.0.0.0` ;
    - bouton principal (ambre) « Appairer un appareil… » → `pair_dialog` ;
    - liste des appareils : nom, genre (« Téléphone », « Ordinateur »), portée (« Lecture seule », « Contrôle »),
      vérification (« biométrie », « code »), chemin, « vu il y a … », sessions ; actions « Révoquer » (confirmation)
      et, pour une révocation faite par un autre appareil, « Annuler la révocation » ; appareils révoqués repliés
      sous « Révoqués » ;
    - onglet « Journal » (`LinkAuditList`, 100 lignes, « Plus ») ;
    - capacité `link.v1` absente → la page dit « Ce démon ne gère pas les appareils » et rien d'autre.
  - `pair_dialog.rs` : étape 1 : « Téléphone » ou « Ordinateur », « Lecture seule » ou « Contrôle » (défaut), chemins
    (adresses liées) ; étape 2 : QR (`qr::modules`, carrés noirs sur fond `#f5f3ee` dans les deux thèmes), « Copier le
    lien », « Expire dans 4:59 » ; étape 3 à `PairPending` : « Appairer « <nom> » (<genre>, <portée>) ? », « Code
    482 913 » (chasse fixe, 3 + 3), « Accepter » (ambre) / « Refuser » ; fermer le dialogue → `PairOfferCancel`.
  - `rail.rs` : `RailItem::Devices` (icône Lucide `smartphone`, libellé « Appareils ») qui ouvre la page ; `commands.rs` :
    « Appairer un appareil… », « Appareils », « Partager cette machine » (bascule), sans raccourci par défaut.
  - `notify.rs` : à `DevicesChanged` avec un appareil neuf : « Nouvel appareil appairé : <nom> » avec l'action
    « Révoquer ».
  - Accessibilité (spec §5.32) : chaque contrôle a un nom lisible par VoiceOver ; le code se lit chiffre par chiffre ;
    le QR a pour nom « Code QR d'appairage » et le lien est copiable.
- [ ] **Step 1 : tests rouges** (fenêtres sans tête, faux démon de `test_support.rs`) : `devices_page_lists` ;
  `share_toggle_sends_settings` ; `no_loopback_choice` ; `pair_dialog_flow` (offre → QR rendu → `PairPending` → code
  affiché `482 913` → « Accepter » envoie `PairDecision { accept: true }`) ; `close_dialog_cancels_offer` ;
  `unrevoke_shown_for_remote_only` ; `rail_devices_entry` ; `no_cap_page_hidden` ; `qr_light_in_dark_theme`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 devices_page share_toggle no_loopback
  pair_dialog close_dialog unrevoke_shown rail_devices no_cap_page qr_light` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « app : Réglages > Appareils, dialogue d'appairage, rail Appareils ».

### Task 6 : relecture adverse (`security-audit`), bout en bout, notices, `features.md` (seule)

**Files :** Create `.superpowers/sdd/j11a2-security-audit.md` ; Modify les fichiers des corrections,
`docs/security-link.md`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`, `crates/nyris-daemon/tests/link.rs` ; Test :
`j11a2_end_to_end`, suite complète.

- [ ] **Step 1 : relecture adverse.** Un relecteur neuf avec le skill `security-audit` reçoit le code de ce plan
  (`link/{pairing,devices,audit,human,tunnel,outbound,peer_exe}.rs`, `nyris-link/src/{pair,client}.rs`, bras de
  `server.rs`, `nyris-cli/src/{pair,auth,host}.rs`) et les §5.7, §5.8, §5.10, §5.11 de la spec, **pas** les conclusions
  de ce plan. Mission : appairer sans « Accepter », voler une offre, forcer un code, faire accepter une demande à la
  place d'une autre, rejouer ou détourner une preuve humaine, se faire passer pour l'app par un tunnel, dépasser un
  intermédiaire, garder une session après révocation, annuler une révocation de l'hôte. Rapport dans
  `.superpowers/sdd/j11a2-security-audit.md` (gravité, chemin, reproduction).
- [ ] **Step 2 : corrections** : chaque constat critique ou élevé → test rouge, correction, test vert ; un moyen
  corrigé ou écrit dans `docs/security-link.md` (« Risques connus »). Aucun critique ou élevé ouvert.
- [ ] **Step 3 : `j11a2_end_to_end`** (deux démons réels A et B, CLI) : B allume le partage sur `127.0.0.1`
  (explicite) ; `nyris pair` sur B (humain simulé par un pseudo-terminal) ; `nyris auth login <code>` sur A → même code
  des deux côtés, « o » sur B ; `nyris --host b project list` sur A → projets de B ; `nyris pair revoke <A>` sur B →
  la commande suivante de A sort `device_revoked` en moins d'une seconde.
- [ ] **Step 4 :** `docs/security-link.md` complété (appairage, confirmation, preuve humaine, tunnels, délégation et sa
  limite : une `human_key` déléguée vaut la clé de machine de l'intermédiaire) ; `THIRD_PARTY_NOTICES.md` (Orca :
  limites et verbes `pair`, `auth` ; `qrcode` et sa licence) ; `docs/features.md` (table ci-dessous).
- [ ] **Step 5 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, clippy du workspace,
  clippy Windows du démon, `cargo fmt --all --check`.
- [ ] **Step 6 :** commit « J11a2 : relecture adverse, bout en bout, features.md ». **La fusion de J11a2 attend ce
  commit** (spec §7).

## `docs/features.md` : lignes de J11a2

| Ligne | Après J11a2 | Tâche |
|---|---|---|
| 447 `pair`, `pair devices`, `pair revoke` | `[x]` (`nyris pair`, `devices`, `revoke`, `unrevoke`, `rename`, `log`) | 1, 2 |
| 448 `auth login|logout|status` | `[x]` « appairage d'une machine, aucun compte » | 1, 4 |
| 495 options globales | `[~]` « `--environment`, `--pairing-code` (J11a2) ; sélecteurs : J8a » | 1, 4 |
| 585 serveurs distants : appairage, liste, état | `[~]` « appairage par code, liste et état en CLI (J11a2) ; barre de gauche J11f ; mise à jour J11i » | 1, 4 |
| 586 « Partager cette machine » | `[x]` | 5 |
| 596 nom de la machine | `[~]` « montré à l'appairage (J11a2) ; réglage J11f » | 1 |
| 607 relais avec approbation des nouveaux appareils | `[~]` « approbation à code et ajout d'une machine sans compte (J11a2) ; relais J11b » | 1 |
| 621 appairage LAN, Tailscale, direct | `[~]` « côté hôte et CLI (J11a2) ; caméra, collage, lien : J11d, J11e » | 1, 5 |
| 625 serveur, jetons d'appareil, révocation | `[x]` (lien de J11a1, appairage et révocation de J11a2) | 2 |
| 683 approuver un nouvel appareil depuis le téléphone | `[~]` « preuve humaine côté démon (J11a2) ; écran J11d, J11e » | 3 |
| 697 comptes `login.onorca.dev` | `[~]` « remplacé par l'appairage, sans compte (J11a2) ; notifications J11c ; artefacts J14 ; connecteurs J13 » | 1 |
| J4 destination « Mobile » du rail | note « rail « Appareils » (J11a2) » | 5 |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| `nyris pair --relay`, routes de relais dans l'offre et `PairAccepted`, course des chemins dans `outbound.rs` | J11b |
| Offre imprimée par `nyris serve` (même `Offers::create`) | J11b T2 |
| Notification « nouvel appareil » vers les téléphones, `notify_*` effacés à la révocation (colonnes déjà mises à `NULL`) | J11c |
| `Signer` exposé par UniFFI (trait étranger `async`) | J11d T1 |
| Barre de gauche par machine, sessions de l'app par tunnel (`connect_host`) | J11f T2 |
| `nyris bridge --stdin-delegation` (délégation en première trame d'un pont SSH) | J11i |

## Self-review

- **Couverture** : §5.7 → 1 (offres, durée, `psk` en mémoire, consommation, `pairing_contested`, confirmation, qui
  accepte, fin, genres, `--pairing-code`, `auth`) ; §5.8 → 2 (liste, révoquer, qui, annuler, portée figée : aucun
  `DeviceScopeSet`, expiration, journal) ; §5.10 → 3 (défi, octets, réponses ordinaires laissées à J11a1 T7) ; §5.11 →
  4 ; §5.29 rail et palette → 5 ; §6 `link_pair_confirm` (1), `revoke_undo`, `link_revoke_closes` (2),
  `link_human_rules` (3), `tunnel_delegation` (4), CLI (1, 2, 4), App (5). §7 : six tâches, une pour une ; relecture
  adverse en 6.
- **Types** : `Offers`, `Signer`, `open_session`, `pair` (1) repris en 4, par J11b et J11d ; `Challenges`,
  `human::verify`, `human_proven` (3) repris par J11d, J11e ; `Tunnels`, `proven_kind`, `connect_host` (4) repris par
  J11f, J11i.
- **Review Focus** : chaque ligne a son test dans la tâche propriétaire.
