# J14z — Surface HTTP auto-hébergée : client web appairé, coque web mobile, MCP avec OAuth : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** dernier plan de parité, **après J14y**, seul. J14z (18 tâches) part de `j3-projets` après la fusion de
J14p (`nyris mcp serve` : `tools()`, `call`), de J14r (entrée HTTPS publique du relais, `PUBLIC_ROUTES`) et de J14y
(onze catalogues). J14w (fermeture) attend sa fusion. Numéros, codes, portées et **Global Constraints** de base :
`2026-12-24-j14a-empaquetage-signature.md`. **Relecture adverse** (skill `security-audit`) avant fusion (T17).

**Goal :**
- Un navigateur sur la machine (`localhost`) ou sur le tailnet (`tailscale serve`, HTTPS) ouvre l'interface web de
  Nyris, s'appaire comme un téléphone et parle le même protocole chiffré de bout en bout, dans un WebSocket.
- Les écrans sont ceux des apps mobiles (espaces, fils, chat, terminal, diff et revue, validations, « Besoin de vous »,
  automatisations), installables comme application web (coque web mobile).
- `nyris web serve` démarre le mode web et affiche l'adresse et le code d'appairage.
- Un agent hébergé ou local se connecte à `/mcp` par OAuth 2.1 (PKCE, CIMD, DCR en repli), seulement pendant une
  fenêtre « Connecter un agent » que l'humain ouvre dans l'app ; l'exposition publique passe par l'entrée HTTPS du
  relais ou `tailscale funnel`, jamais avec le client web.

**Architecture :**
- **Démon, mode web** : `crates/nyris-daemon/src/web/{mod.rs,listen.rs,host.rs,assets.rs,ws.rs,burn.rs,settings.rs}` :
  écoute de boucle locale (désactivée par défaut), liste fermée de `Host`, contrôle d'`Origin`, fichiers embarqués,
  WebSocket qui porte les octets du lien de J11 (comme une session du relais).
- **Démon, MCP par HTTP** : `crates/nyris-daemon/src/mcp_http/{mod.rs,listen.rs,transport.rs,window.rs,expose.rs}`,
  `crates/nyris-daemon/src/mcp_http/oauth/{mod.rs,metadata.rs,authorize.rs,token.rs,store.rs,cimd.rs,dcr.rs,pages.rs}`
  : **une seconde écoute de boucle locale, « MCP seulement »** (chemins `/mcp`, `/.well-known/oauth-*`, `/authorize`,
  `/token`, `/register`, `/revoke`), la seule que le relais et `tailscale funnel` joignent.
- **Outils partagés** : `crates/nyris-runtime/src/mcp_tools.rs` (déplacé de `crates/nyris-cli/src/mcp_serve/tools.rs`,
  J14p ; `tools()` et `call` gardent leurs noms ; la CLI réexporte).
- **Client du lien en WebAssembly** : `crates/nyris-link-wasm/` (`cdylib`, `wasm-bindgen`) au-dessus de `nyris-link`
  sous une fonctionnalité `wasm` (sans `tokio` ni socket : le transport est un WebSocket du navigateur).
- **Client web** : `web/` (TypeScript, Preact, `@xterm/xterm`, `@bufbuild/protobuf`, esbuild) ; sortie `web/dist/`,
  embarquée par `crates/nyris-daemon/build.rs`.
- **Relais** : `crates/nyris-relay/src/public.rs` (J14r) : préfixes MCP et OAuth ajoutés à `PUBLIC_ROUTES`.
- **App** : Réglages > Appareils > « Interface web » et « Agents connectés (OAuth) », fenêtre « Connecter un agent »
  (`crates/nyris-app/src/settings_window/{web.rs,mcp_clients.rs}`, `crates/nyris-app/src/mcp_connect.rs`).
- **Contrat** : `proto/nyris/v1/web.proto`, créé ici (`// J14z`) ; ajouts à `link.proto` (J11a1) et `relay.proto`
  (J14r).

**Tech Stack :** Rust 1.100.1 ; crates déjà au lock : `httparse` 1.10.1, `tokio-tungstenite` (J13g), `ring`,
`wasm-bindgen` 0.2.130, `prost`, `snow` (J11), `getrandom` (fonctionnalité navigateur), `serde_json`.
**Crate neuf** : `web-sys` et `js-sys` (MIT/Apache-2.0, même dépôt que `wasm-bindgen`, version alignée) dans
`nyris-link-wasm` seulement. **Paquets npm** (versions épinglées, `package-lock.json` committé, `npm ci
--ignore-scripts`) : `preact` (MIT), `@xterm/xterm` (MIT), `@bufbuild/protobuf` et `@bufbuild/protoc-gen-es`
(Apache-2.0), `esbuild` (MIT), `typescript` (Apache-2.0). Construction du client en CI seulement ; `wasm-bindgen-cli` à
la version du lock.

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) : §5.36 en
entier, §5.23 (`mcp serve`), §5.33, §6 (`web_host_allowlist`, `web_serve`, `mcp_oauth`), §7 J14z, §8.1 l. 610, 613,
655, 656, §8.4 (client hébergé par un tiers, liens d'invité : `[cloud]`), §8.5 (écart à J11 décision 39), §9 décisions
40 à 45. Spec de J11 : §5.6 (appairage), §5.9 (portées par genre), §5.11 (délégation), décision 39. Plans amont :
J11a1 (`DeviceKind`, `PairRequest`, `HumanProof` 292), J11a2 (`pairing.rs` : `Offers`, brûlage), J11b
(`link/tailscale.rs` : `TsStatus.dns_name`), J11d (`ffi.rs` : `FfiSigner`, `spki_to_sec1` ; `tokens.json`), J11f
(code et lien d'appairage), J12h (`net::fetch`, `check_url`, `Target`), J13c (`webhooks/http.rs` : `read_request`),
J14p (`mcp serve`), J14r (`PUBLIC_ROUTES`, `relay_public_*`, `webhooks/public.rs`), J14g et J14y (catalogues), J14c
(page Appareils).

**Sources :** spécification MCP (transport HTTP « streamable », autorisation, CIMD ; version relevée au Step 0 de T1),
RFC 6749, 7636 (PKCE), 8252 (applications natives), 8414 (métadonnées), 9728 (ressource protégée), 7591 (DCR), 7009
(révocation), W3C WebAuthn niveau 3, WebCrypto. Orca, commit `aa011193` (MIT), clone
`/Users/e-pluchart/projects/perso/.refs/orca` : `mobile/modules/orca-mobile-web-shell/`, `mobile/web-entry/`
(structure de la coque, aucun code repris tel quel). Aucun code GPL lu.

**Écart avec la spec §7 :** aucun dans l'ordre (dix-huit tâches). Précisions :
- **Deux écoutes de boucle locale** : le mode web (client et WebSocket) et « MCP seulement ». Le relais et `tailscale
  funnel` ne joignent que la seconde, qui ne sert aucun fichier du client : la règle « le relais ne sert jamais le
  client web » tient par construction, pas seulement par une table de chemins.
- **Consentement à code** : la fenêtre « Connecter un agent » montre, à l'arrivée d'une demande, le nom du client,
  l'hôte de redirection et un code de 8 caractères ; l'humain recopie le code dans la page `/authorize` (HTML sans
  JavaScript). Recopier le code est le consentement ; « Refuser » ferme la fenêtre.
- **WebAuthn** : la preuve humaine du web porte les données de l'authentificateur, d'où deux champs ajoutés à
  `HumanProof` (630, 631) et l'identifiant de l'identifiant WebAuthn sur `PairRequest` et `Device` (632, 633).

## Numéros (bloc de J14z dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 816 `web_settings_get` (READ), 817 `web_settings_set` (LOCAL_ONLY + geste humain local), 818 `web_serve` (LOCAL_ONLY + geste humain local), 819 `mcp_connect_window` (LOCAL_ONLY + app locale + geste humain), 820 `mcp_clients_list` (READ), 821 `mcp_client_revoke` (HUMAN_GESTURE), 822 `mcp_expose_get` (READ), 823 `mcp_expose_set` (LOCAL_ONLY + geste humain local) | 824…831 |
| `Response` | 392 `web_settings`, 393 `web_serve`, 394 `mcp_connect_window`, 395 `mcp_clients`, 396 `mcp_expose` | 397…399 |
| `Event` | 155 `mcp_connect_pending`, 156 `web_status_changed` | — |
| Champs ajoutés (J0–J13) | 630 `bytes webauthn_authenticator_data` et 631 `bytes webauthn_client_data` de `HumanProof` (J11a1) ; 632 `bytes webauthn_credential_id` de `PairRequest` (J11a1) ; 633 `bytes webauthn_credential_id` de `Device` (J11a1) ; valeur d'énumération `DEVICE_KIND_WEB = 3` de `DeviceKind` | 634…639 |
| Champs ajoutés (messages de J14) | 270 `bool mcp` de `RelayPublic` (J14r ; règle `20 + 10 × rang`, z = 25) | 271…279 |
| Migration | `0027_mcp_oauth.sql` | — |

Capacités : `web.v1` (`CAP_WEB`), `mcp.http.v1` (`CAP_MCP_HTTP`). Codes (sortie 1) : `web_disabled`,
`web_assets_missing`, `web_host_refused`, `web_origin_refused`, `web_lan_refused`, `webauthn_unavailable`,
`webauthn_invalid`, `mcp_window_closed`, `mcp_code_invalid`, `mcp_client_invalid`, `mcp_client_revoked`,
`mcp_token_invalid`, `mcp_expose_unavailable`, `tailscale_serve_missing`. Ils s'ajoutent à `exit_for`.

## Global Constraints

Toutes celles de J14a, et en plus (spec, mot pour mot pour les décisions) :
- « **une socket du mode web, désactivée par défaut, qui ne sert que sur `localhost` et derrière `tailscale serve`** » ;
  l'écoute ne se lie qu'à `127.0.0.1` et `::1` ; toute demande de liaison à une autre adresse → `web_lan_refused`.
- « **liste fermée de `Host` (`localhost:<port>`, `127.0.0.1:<port>`, le nom `tailscale serve` de la machine) en plus du
  contrôle d'`Origin`** » ; autre `Host` → 421 ; mise à niveau WebSocket seulement si `Origin` est l'origine de la
  page.
- « **`nyris-relay` ne transmet que `/mcp` et les points OAuth, jamais de JavaScript** ».
- **Écart à J11 décision 39** : seules ces deux écoutes de boucle locale existent ; toute autre écoute de J11 garde la
  règle ; brûlage de l'appairage **par appareil et par fenêtre** pour le genre `web`.
- **Fichiers du client** : liste fermée embarquée dans le binaire, sommes SHA-256 calculées au build et revérifiées au
  démarrage ; en-têtes `Content-Security-Policy: default-src 'self'; script-src 'self' 'wasm-unsafe-eval'` (plus
  `style-src` relevé au Step 0 de T2 pour `@xterm/xterm`), `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff`,
  `Referrer-Policy: no-referrer`, `Cache-Control: no-store` pour `index.html`.
- **Gestes humains depuis le web** : WebAuthn avec vérification de l'utilisateur, sinon refusés (`webauthn_unavailable`
  : « Faites-le depuis l'app ou le téléphone ») ; genre `web` = portées du téléphone (J11 §5.9).
- **OAuth** : PKCE S256 seul ; jetons aléatoires de 32 octets, gardés **hachés** (SHA-256) ; accès 1 h ; rafraîchissement
  à rotation (réutilisation d'un ancien → toute la famille révoquée) ; codes d'autorisation 60 s, usage unique ; portée =
  délégation de J11 §5.11, client classé **agent** (un geste humain renvoie l'erreur de portée, `data.exit = 3`).
- **Hors de la fenêtre « Connecter un agent »**, `/authorize` et `/register` répondent « Aucune connexion en attente.
  Ouvrez Nyris > Connecter un agent. » (HTTP 403), sans afficher le nom ni la redirection du client.
- **`net::fetch`** pour tout document de client (CIMD), garde de destination de J12 (adresses publiques seulement),
  64 Kio, 5 s, aucune redirection.
- Textes dans les **onze** catalogues (CI de J14y) ; écrans web : rôles ARIA, clavier seul, contraste de J14h.
- Commandes : `nice -n 10` partout ; Rust `-j 3`, `--test-threads=3`, `NYRIS_REQUIRE_DAEMON_TESTS=1`, `nyris-pty-host`
  construit d'abord, clippy Windows du démon ; npm et esbuild en CI ; un seul navigateur automatisé à la fois (tests de
  bout en bout en CI, Playwright `--workers=1`), fermé à la fin.

## Review Focus

1. **DNS rebinding et `Host`.** Page de `evil.example` rebindée vers `127.0.0.1` : `Host: evil.example:<port>` → 421 ;
   `Origin` égal au `Host` rebindé ne suffit pas ; WebSocket d'une autre origine → refus ; aucun fichier servi. → T3
   (`web_host_allowlist`, `ws_origin_must_match`, `rebinding_refused`).
2. **Le client web servi par un tiers.** Relais ou `tailscale funnel` qui demande `/`, `/index.html`, `/app.js`,
   `/sw.js`, `/assets/…` : 404 sur l'écoute « MCP seulement », qui ne contient aucun fichier du client ;
   `PUBLIC_ROUTES` ne liste aucun chemin du client. → T16 (`relay_never_serves_client`,
   `mcp_listener_has_no_assets`).
3. **Hameçonnage du consentement.** `/authorize` sans fenêtre ouverte, deux demandes pendant une fenêtre, code faux 5
   fois, `redirect_uri` différent de celui du document du client, `client_id` CIMD vers une adresse privée : refus ;
   aucune notification « X demande… » dans l'app hors fenêtre. → T13, T14, T15 (`authorize_outside_window_403`,
   `one_request_per_window`, `code_attempts_burn`, `redirect_exact_match`, `cimd_ssrf_refused`).
4. **Jetons OAuth.** Jeton en clair en base ou dans un journal, PKCE `plain`, code rejoué, rafraîchissement rejoué,
   jeton d'un client révoqué : refus ; base inspectée → hachés seulement. → T13 (`mcp_oauth`,
   `tokens_hashed_at_rest`, `refresh_reuse_revokes_family`).
5. **Preuve humaine du web.** Assertion WebAuthn sans `UV`, `challenge` d'une autre requête, `origin` hors de la liste,
   `rpIdHash` d'un autre site, compteur qui recule : `webauthn_invalid` ; navigateur sans WebAuthn : geste refusé. →
   T7 (`webauthn_uv_required`, `webauthn_challenge_bound`, `webauthn_origin_checked`).

---

### Task 1 : contrats `web.v1` et `mcp.http.v1`

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14z T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14z' crates/nyris-cli/tests/app_only.txt` vaut 0.
>
> **Amendement (pré-vol J14, C2)** : les lignes de portée vont dans la table unique `sensitive_requests_classified`
> (J11a1, règle de J14a) ; le nom `j14x_requests_classified` du plan n'est que le filtre `cargo test` de ces lignes.

**Files :** Create `proto/nyris/v1/web.proto`, `crates/nyris-daemon/migrations/0027_mcp_oauth.sql`,
`crates/nyris-daemon/src/{web/mod.rs,mcp_http/mod.rs}` ; Modify `proto/nyris/v1/{daemon.proto,link.proto,
relay.proto}`, `crates/nyris-daemon/src/{server.rs,db.rs}`, `crates/nyris-cli/src/output.rs` ; Test : `nyris-protocol`,
`#[cfg(test)]` de `db.rs`.

**Interfaces :**
- Consumes : table de J14a ; `HumanProof`, `PairRequest`, `Device`, `DeviceKind` (J11a1) ; `RelayPublic` (J14r).
- Produces :
  - `web.proto` (`package nyris.v1`, capacités `web.v1`, `mcp.http.v1`) : `WebSettings { bool enabled = 1; uint32
    port = 2; uint32 mcp_port = 3; string tailscale_name = 4; bool tailscale_serving = 5; }` ; `WebSettingsGet {}`,
    `WebSettingsSet { WebSettings value = 1; }` ; `WebServe { bool tailscale = 1; }` → `WebServeResult { repeated
    string urls = 1; string pair_code = 2; string pair_link = 3; int64 expires_at_ms = 4; }` ;
    `McpConnectWindow { oneof op { bool open = 1; bool close = 2; } }` → `McpConnectWindowResult { bool open = 1; int64
    closes_at_ms = 2; }` ; `McpConnectPending { string client_name = 1; string client_id = 2; string redirect_host = 3;
    string code = 4; bool cimd = 5; }` ; `McpClient { string client_id = 1; string name = 2; string redirect_host = 3;
    bool cimd = 4; int64 created_at_ms = 5; int64 last_used_at_ms = 6; }`, `McpClientsList {}` → `McpClientsResult {
    repeated McpClient clients = 1; }`, `McpClientRevoke { string client_id = 1; }` ; `enum McpExposure {
    MCP_EXPOSURE_UNSPECIFIED = 0; LOCAL_ONLY_EXPOSURE = 1; RELAY = 2; FUNNEL = 3; }`, `McpExposeGet {}`,
    `McpExposeSet { McpExposure exposure = 1; }` → `McpExposeResult { McpExposure exposure = 1; string public_url = 2;
    string detail = 3; }` ; `WebStatusChanged { WebSettings value = 1; uint32 web_devices_online = 2; }` ;
  - `link.proto` : `DEVICE_KIND_WEB = 3` ; champs 630–633 (table) ; `relay.proto` : `RelayPublic.mcp = 270` ;
  - `daemon.proto` : `import "nyris/v1/web.proto";` ; variantes 816…823, 392…396, 155…156 ; `CAPABILITIES` gagne
    `web.v1` et `mcp.http.v1` ;
  - `0027_mcp_oauth.sql` : `mcp_oauth_clients (client_id TEXT PRIMARY KEY, kind TEXT NOT NULL CHECK (kind IN
    ('cimd','dcr')), name TEXT NOT NULL, redirect_uris TEXT NOT NULL, metadata_url TEXT, created_at_ms INTEGER NOT NULL,
    last_used_at_ms INTEGER, revoked_at_ms INTEGER)` ; `mcp_oauth_tokens (hash BLOB PRIMARY KEY, client_id TEXT NOT
    NULL REFERENCES mcp_oauth_clients(client_id) ON DELETE CASCADE, kind TEXT NOT NULL CHECK (kind IN
    ('access','refresh')), family TEXT NOT NULL, scope TEXT NOT NULL, expires_at_ms INTEGER NOT NULL, used_at_ms
    INTEGER, revoked_at_ms INTEGER)` ; index sur `(client_id)`, `(family)` ;
  - `output.rs` : codes de la section Numéros.
- [ ] **Step 0 :** J14p, J14r, J14y fusionnés (`mcp_serve/tools.rs`, `PUBLIC_ROUTES`, onze catalogues) sinon arrêt ;
  `grep -n` de 816…823, 392…396, 155…156, 630…633, 270 → libres ; version de la spécification MCP (transport,
  autorisation, CIMD) notée au rapport.
- [ ] **Step 1 : tests rouges** : `j14z_requests_classified` ; `device_kind_web_scopes_like_mobile` (table de J11
  §5.9) ; `migration_0027_applies`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -- --test-threads=3 j14z_
  device_kind_web migration_0027` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; `every_request_has_explicit_scope` ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « web : contrats web.v1 et mcp.http.v1 ».

### Task 2 : socket du mode web (`httparse`, fichiers embarqués, CSP)

**Files :** Create `crates/nyris-daemon/src/web/{listen.rs,assets.rs,settings.rs}`, `crates/nyris-daemon/build.rs`
(ou ajout au `build.rs` existant), `crates/nyris-daemon/tests/web.rs` ; Modify `crates/nyris-daemon/src/webhooks/
http.rs` (J13c : `read_request_with(Limits)`), `crates/nyris-daemon/src/{lib.rs,server.rs}` ; Test : modules,
`tests/web.rs`.

**Interfaces :**
- Consumes : `read_request` (J13c, `httparse`) ; réglages du démon.
- Produces :
  - `http.rs` : `pub(crate) struct Limits { methods: &'static [&'static str], max_header: usize, max_body: usize,
    require_length: bool }` ; `read_request_with(stream, limits)` ; `read_request` de J13c = `read_request_with(&
    WEBHOOK)`, inchangé pour ses tests ;
  - `build.rs` : si `web/dist/` existe, embarque chaque fichier (`include_bytes!` généré) avec son type, sa somme et son
    chemin ; liste fermée `pub(crate) static ASSETS: &[Asset]` ; sinon `ASSETS` vide et `web_assets_missing` ;
  - `assets.rs` : `pub(crate) fn verify_all() -> Result<(), v1::Error>` au démarrage (sommes recalculées) ;
    `pub(crate) fn get(path) -> Option<&Asset>` (chemin exact de la liste, `/` → `/index.html`, rien d'autre) ;
  - `listen.rs` : écoute `127.0.0.1:<port>` et `[::1]:<port>` (port du réglage, 0 = choisi puis gardé) ; GET et HEAD
    pour les fichiers ; en-têtes de la section Global Constraints ; 64 connexions, 10 s d'inactivité avant
    l'en-tête ; désactivée par défaut ; `WebStatusChanged` ;
  - `settings.rs` : `WebSettingsGet|Set` (geste humain pour activer).
- [ ] **Step 0 :** `@xterm/xterm` à la version choisie injecte-t-il des `<style>` ou des attributs `style` ? (lecture
  de son code, MIT) ; décision `style-src 'self'` ou `style-src 'self' 'unsafe-inline'` limitée aux styles, notée au
  rapport.
- [ ] **Step 1 : tests rouges** : `web_disabled_by_default` ; `web_serves_index_with_csp` (en-têtes exacts) ;
  `web_unknown_path_404` ; `web_path_traversal_404` (`/../`, `%2e%2e`, `//`) ; `web_assets_verified_at_start` (somme
  altérée en test → refus de démarrer le mode web) ; `web_binds_loopback_only` ; `webhook_reader_unchanged` (tests de
  J13c).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 web_ webhook_reader` → FAIL.
- [ ] **Step 3 :** implémenter (fichiers d'essai dans `crates/nyris-daemon/tests/fixtures/web-dist/` pour les tests).
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « web : socket du mode web, fichiers embarqués, CSP ».

### Task 3 : liste fermée de `Host`, contrôle d'`Origin`, localhost et `tailscale serve` seulement

**Files :** Create `crates/nyris-daemon/src/web/host.rs` ; Modify `crates/nyris-daemon/src/web/{listen.rs,settings.rs}`,
`crates/nyris-daemon/src/link/tailscale.rs` (J11b : nom servi) ; Test : `#[cfg(test)]`, `tests/web.rs`.

**Interfaces :**
- Consumes : `TsStatus.dns_name` (J11b).
- Produces :
  - `host.rs` (pur) : `pub(crate) fn allowed_hosts(port: u16, ts_name: Option<&str>) -> Vec<String>` (`localhost:<port>`,
    `127.0.0.1:<port>`, `[::1]:<port>`, et `<ts_name>` sans port, car `tailscale serve` présente le 443) ; `pub(crate)
    fn check(host: Option<&str>, origin: Option<&str>, method, is_ws: bool, allowed) -> Result<(), Refusal>` : `Host`
    absent ou hors liste → 421 ; `Origin` présent et hors des origines `http://localhost:<port>`,
    `http://127.0.0.1:<port>`, `https://<ts_name>` → 403 ; WebSocket sans `Origin` ou d'une autre origine → 403 ;
  - `settings.rs` : « Servir sur le tailnet » lance, sur geste humain, `tailscale serve --bg --https=443
    http://127.0.0.1:<port>` (ligne relevée au Step 0, `argv` sans shell) et lit l'état ; `tailscale` absent →
    `tailscale_serve_missing` « Installez Tailscale pour ouvrir l'interface depuis un autre appareil ».
- [ ] **Step 0 :** syntaxe actuelle de `tailscale serve` (documentation publique) et format de `tailscale serve status
  --json` ; notés.
- [ ] **Step 1 : tests rouges** : `web_host_allowlist` (§6 : `localhost:<p>`, `127.0.0.1:<p>`, nom du tailnet acceptés ;
  `evil.example:<p>`, `127.0.0.1:<autre port>`, `100.64.0.1:<p>`, absent → 421) ; `rebinding_refused` (`Host` et
  `Origin` tous deux `evil.example`) ; `ws_origin_must_match` ; `tailscale_serve_argv` (faux `tailscale`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  web_host rebinding ws_origin tailscale_serve` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « web : liste fermée de Host, contrôle d'Origin, tailscale serve ».

### Task 4 : écart à J11 décision 39 : brûlage par appareil et par fenêtre

**Files :** Create `crates/nyris-daemon/src/web/{ws.rs,burn.rs}` ; Modify `crates/nyris-daemon/src/link/pairing.rs`
(J11a2), `crates/nyris-daemon/src/link/mod.rs` (session acceptée depuis le WebSocket), `docs/superpowers/specs/`
(rien : l'écart est déjà au §8.5) ; Test : `#[cfg(test)]`, `tests/web.rs`.

**Interfaces :**
- Consumes : `Offers::{check, failed}` (J11a2) ; acceptation d'une session du lien (J11a1, J11b).
- Produces :
  - `ws.rs` : mise à niveau WebSocket (`tokio-tungstenite`, `accept_hdr_async` avec le contrôle de T3) sur
    `/link` ; trames binaires seulement, 1 Mio au plus ; les octets vont à la même boucle de session que le relais (la
    poignée de main Noise et l'authentification de J11 se font dedans) ; source notée `WebLoopback` ;
  - `burn.rs` : pour une source `WebLoopback`, les échecs se comptent **par offre** (fenêtre d'appairage) et **par
    appareil annoncé** (clé publique de `PairRequest`) : 5 échecs d'une offre → brûlée pour toutes les sources web ;
    une clé d'appareil refusée 3 fois → refusée jusqu'à la fin de l'offre ; les règles « par source » et « 20 par heure
    depuis ≥ 3 sources » restent pour toutes les autres écoutes ;
  - genre `web` accepté seulement sur une offre créée pour lui (`PairOfferCreate { kind: WEB }`).
- [ ] **Step 1 : tests rouges** : `web_burn_per_offer` ; `web_burn_per_device_key` ; `non_web_rules_unchanged` (tests
  de J11a2 sans changement d'attendu) ; `ws_binary_only_1mib` ; `web_kind_needs_web_offer`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  web_burn non_web_rules ws_binary web_kind` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « web : WebSocket du lien, brûlage par appareil et par fenêtre ».

### Task 5 : client du lien en WebAssembly (`snow`, `prost`)

**Files :** Create `crates/nyris-link-wasm/{Cargo.toml,src/lib.rs,src/signer.rs,src/transport.rs}` ; Modify
`crates/nyris-link/{Cargo.toml,src/lib.rs}` (fonctionnalité `wasm` : sans `tokio` ni socket), `Cargo.toml` racine
(membre), `.github/workflows/ci.yml` (cible `wasm32-unknown-unknown`, `wasm-bindgen-cli`) ; Test : `#[cfg(test)]` de
`nyris-link` (natif), `wasm-bindgen-test` en CI (navigateur sans tête).

**Interfaces :**
- Consumes : machine d'états du lien de `nyris-link` (poignée de main Noise par `snow` avec le résolveur pur Rust,
  trames, `request`, reprise) ; `FfiSigner` de J11d (même forme).
- Produces :
  - `nyris-link` : la logique sans E/S (poignée de main, chiffrement des trames, corrélation des requêtes) séparée du
    transport derrière `trait Transport { fn send(&mut self, bytes: Vec<u8>); }` et une entrée `on_bytes(&[u8])` ;
    le natif garde son transport `tokio`, inchangé pour ses tests ;
  - `nyris-link-wasm` (`#[wasm_bindgen]`) : `WebLink::new(signer: JsSigner, noise_key: Uint8Array) -> WebLink` ;
    `on_bytes(&mut self, bytes)` ; `request(&mut self, bytes) -> Promise<Uint8Array>` ; `human_request(&mut self, bytes)
    -> Promise<Uint8Array>` (défi, puis signature WebAuthn par le JS) ; `pair(offer_url, name, signer) -> Promise` ;
    `JsSigner` : fonctions JS `signAuth(msg)`, `signHuman(challenge)` (rend `{signature, authenticatorData,
    clientDataJSON}`), `publicKey()` ; `getrandom` par la fonctionnalité navigateur ;
  - taille du `.wasm` après `wasm-opt -Oz` (si présent) notée ; budget 1,5 Mio.
- [ ] **Step 0 (spike, arrêt explicite) :** `cargo build -j 3 -p nyris-link --target wasm32-unknown-unknown --features
  wasm --no-default-features` ; si `ring`, `tokio` ou une autre dépendance bloque sans séparation raisonnable (plus de
  deux jours de travail estimés), **arrêter le plan** et rapporter au coordinateur avec la liste des blocages ; sinon
  noter les fonctionnalités retenues.
- [ ] **Step 1 : tests rouges** : natif `link_core_without_tokio` (poignée de main et requête entre deux cœurs reliés
  par un transport en mémoire) ; `native_transport_unchanged` ; CI `wasm_handshake_against_test_daemon`
  (`wasm-bindgen-test`, démon de test joint par WebSocket).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-link -- --test-threads=3 link_core native_transport` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; construction `wasm32` ; clippy ; job CI `wasm` vert.
- [ ] **Step 5 :** commit « web : client du lien compilé en WebAssembly ».

### Task 6 : coquille du client web (Preact, thème, langues)

**Files :** Create `web/{package.json,package-lock.json,tsconfig.json,build.mjs,index.html}`, `web/src/{main.tsx,
app.tsx,router.ts,theme.ts,i18n.ts,a11y.ts}`, `web/src/proto/` (généré par `protoc-gen-es`, committé),
`scripts/{build-web.sh,gen-web-proto.sh,gen-web-locales.py}` ; Modify `.github/workflows/ci.yml` (job `web` : `npm ci
--ignore-scripts`, `tsc --noEmit`, esbuild, tests ; artefact `web/dist/` pour le build du démon),
`THIRD_PARTY_NOTICES.md` (paquets npm) ; Test : `web/test/*.test.ts` (exécuteur de test de Node, `node --test`).

**Interfaces :**
- Consumes : `tokens.json` (J11d) ; catalogues des onze langues (J14g, J14y : clés `web.*` de `nyris-ui`) ;
  `nyris-link-wasm` (T5).
- Produces :
  - `theme.ts` : variables CSS générées depuis `tokens.json` (clair, sombre, `prefers-color-scheme`, accent
    `#e0a458`) ; `prefers-reduced-motion` respecté ;
  - `i18n.ts` : langue de `navigator.languages` choisie par la même règle que `choose` (J14g), catalogues JSON produits
    par `gen-web-locales.py` depuis les YAML ; pluriels par la table `locales/plural-forms.json` (J14y) ;
  - `app.tsx` : barre de navigation, routes, état de connexion (« Connecté à <machine> », « Reconnexion… ») ;
    `index.html` sans script en ligne ;
  - `build.mjs` : esbuild, sortie `web/dist/` avec noms à somme, `manifest.json` des sommes.
- [ ] **Step 0 :** versions npm épinglées (`npm view`), licences ; noté au rapport.
- [ ] **Step 1 : tests rouges** : `theme_tokens_complete` ; `i18n_choose_matches_rust` (vecteurs partagés avec
  `choose`) ; `i18n_plural_forms` ; `no_inline_script_in_index`.
- [ ] **Step 2 :** `cd web && nice -n 10 npm ci --ignore-scripts && nice -n 10 node --test test/` → FAIL.
- [ ] **Step 3 :** implémenter ; clés `web.*` dans les onze catalogues.
- [ ] **Step 4 :** même commande → PASS ; `npx tsc --noEmit` ; job CI `web` vert ; `catalog_*` verts.
- [ ] **Step 5 :** commit « web : coquille du client (Preact, thème, langues) ».

### Task 7 : appairage, clé WebCrypto non exportable, WebAuthn

**Files :** Create `web/src/pair/{PairScreen.tsx,keys.ts,webauthn.ts,store.ts}`, `crates/nyris-daemon/src/link/
webauthn.rs` ; Modify `crates/nyris-daemon/src/link/{pairing.rs,proof.rs}` (J11a2 : preuve WebAuthn) ; Test :
`web/test/keys.test.ts`, `#[cfg(test)]` de `webauthn.rs`, `tests/web.rs`.

**Interfaces :**
- Consumes : code et lien d'appairage (J11f) ; `HumanProof` (J11a2) ; `spki_to_sec1` (J11d).
- Produces :
  - `keys.ts` : clé de signature P-256 `crypto.subtle.generateKey({name:"ECDSA", namedCurve:"P-256"}, false,
    ["sign"])`, gardée dans IndexedDB (objet `CryptoKey`, jamais exporté) ; clé statique Noise : octets générés par le
    wasm, chiffrés par une clé AES-GCM non exportable, gardés dans IndexedDB ;
  - `webauthn.ts` : à l'appairage, `navigator.credentials.create` (`userVerification: "required"`, `residentKey:
    "discouraged"`, `rp.id` = nom d'hôte de la page) → clé publique (`getPublicKey()`, SPKI) envoyée en `human_key`,
    `rawId` en `webauthn_credential_id` (632) ; à chaque geste, `navigator.credentials.get` avec le défi du démon ;
    WebAuthn absent ou refusé → `webauthn_unavailable` dit à l'écran ;
  - `webauthn.rs` (démon) : `pub(crate) fn verify(proof: &HumanProof, device: &DeviceRow, allowed_origins: &[String]) ->
    Result<(), v1::Error>` : `clientDataJSON.type == "webauthn.get"`, `challenge` == base64url du défi de la requête,
    `origin` dans la liste de T3, `rpIdHash` == SHA-256 du nom d'hôte de l'origine, drapeaux `UP` et `UV`, compteur
    non décroissant s'il n'est pas nul, signature ECDSA P-256 sur `authenticatorData ‖ SHA-256(clientDataJSON)` par
    `ring` ;
  - un appareil `web` par origine (`localhost` et le nom du tailnet sont deux appareils ; la page le dit).
- [ ] **Step 1 : tests rouges** : `webauthn_uv_required` ; `webauthn_challenge_bound` ; `webauthn_origin_checked` ;
  `webauthn_rpid_hash` ; `webauthn_counter_regress` ; `webauthn_signature_vectors` (vecteurs d'essai générés par un
  authentificateur logiciel en test) ; web `signing_key_not_extractable` ; `noise_key_encrypted_at_rest`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  webauthn_` et `cd web && nice -n 10 node --test test/keys.test.ts` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** mêmes commandes → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « web : appairage, clés WebCrypto, preuve WebAuthn ».

### Task 8 : espaces et fils

**Files :** Create `web/src/screens/{Hosts.tsx,Workspaces.tsx,Threads.tsx}`, `web/src/model/{workspaces.ts,
threads.ts}` ; Test : `web/test/workspaces.test.ts` (contre les goldens de `crates/nyris-link/goldens/`).

**Interfaces :**
- Consumes : requêtes de J11d (projets, espaces, états d'agents, fils) ; goldens.
- Produces : listes au clavier (flèches, Entrée), rôles `list`/`listitem`, états d'agent annoncés, « Besoin de vous »
  en tête ; mêmes textes que les écrans de J11d (clés `web.*`).
- [ ] **Step 1 : tests rouges** : `workspaces_against_goldens` ; `threads_against_goldens` ; `lists_keyboard_nav`.
- [ ] **Step 2 :** `cd web && nice -n 10 node --test test/workspaces.test.ts` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS.
- [ ] **Step 5 :** commit « web : espaces et fils ».

### Task 9 : chat et terminal (`@xterm/xterm`)

**Files :** Create `web/src/screens/{Chat.tsx,Terminal.tsx,Composer.tsx}`, `web/src/model/{chat.ts,terminal.ts}` ;
Test : `web/test/{chat,terminal}.test.ts`.

**Interfaces :**
- Consumes : flux de chat et de terminal de J11 (le terminal du téléphone : flux d'octets et taille) ; brouillons.
- Produces :
  - `Chat` : messages, cartes de permission (réponse par la requête de J11 ; accès complet → WebAuthn), composer
    (brouillon gardé en mémoire de l'onglet ; envoi par appui ou ⌘/Ctrl+Entrée) ;
  - `Terminal` : `@xterm/xterm` sur le flux de J11, redimensionnement, collage entre crochets, sélection et copie ;
    aucune extension de xterm chargée hors de la liste fermée ; lecteur d'écran par le mode accessibilité de xterm.
- [ ] **Step 1 : tests rouges** : `chat_against_goldens` ; `permission_full_access_needs_webauthn` ;
  `terminal_bytes_roundtrip` ; `terminal_paste_bracketed` ; `composer_never_autosends`.
- [ ] **Step 2 :** `cd web && nice -n 10 node --test test/chat.test.ts test/terminal.test.ts` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS.
- [ ] **Step 5 :** commit « web : chat et terminal ».

### Task 10 : diff, revue, validations, « Besoin de vous »

**Files :** Create `web/src/screens/{Diff.tsx,Review.tsx,Approvals.tsx,NeedsYou.tsx,Automations.tsx}`,
`web/src/model/{review.ts,needsyou.ts}` ; Test : `web/test/{review,needsyou}.test.ts`.

**Interfaces :**
- Consumes : requêtes de diff et de revue (J11g), validations de workflow et accords (J13i), « Besoin de vous »
  (J11c, J13), automatisations (J13i, lecture et accords).
- Produces : diff unifié lisible au clavier, notes de revue, validations ; tout accord ou geste → WebAuthn ;
  notifications par l'API `Notification` tant que l'onglet est ouvert (permission demandée par un bouton, jamais au
  chargement) ; pas de Web Push.
- [ ] **Step 1 : tests rouges** : `diff_against_goldens` ; `approval_needs_webauthn` ; `needs_you_notification_when_open`
  ; `no_push_subscription` (aucun appel à `pushManager`).
- [ ] **Step 2 :** `cd web && nice -n 10 node --test test/review.test.ts test/needsyou.test.ts` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS.
- [ ] **Step 5 :** commit « web : diff, revue, validations, Besoin de vous ».

### Task 11 : `nyris web serve`, coque web mobile (application web, service worker à sommes)

> **Amendement (pré-vol J14, C11)** : aucune entrée « Ouvrir l'interface web » dans les apps natives : l'amendement de
> J11d et J11e est refusé. Le client web se rejoint depuis l'ordinateur (`nyris web serve`, Réglages > Interface web).

**Files :** Create `crates/nyris-cli/src/web.rs`, `web/src/sw.ts`, `web/manifest.webmanifest`, `web/icons/` ; Modify
`crates/nyris-cli/src/main.rs`, `crates/nyris-daemon/src/web/{settings.rs,assets.rs}` (`/sums.json` servi),
`web/build.mjs`, écrans des apps natives (rapport : « Ouvrir l'interface web » → J11d, J11e, amendement léger noté) ;
Test : CLI, `tests/web.rs`, `web/test/sw.test.ts`.

**Interfaces :**
- Consumes : `WebServe` (818) ; offre d'appairage de genre `web` (J11a2).
- Produces :
  - `nyris web serve [--tailscale]` : geste humain local (terminal marqué → 3) ; active le mode web pour la session si
    coupé, crée une offre `web` de 10 min, affiche les adresses (`http://localhost:<port>`, `https://<nom du
    tailnet>` si servi), le code et le lien ; texte et JSON ;
  - `sums.json` : sommes de tous les fichiers du client, servi par le démon (jamais par le relais) ;
  - `sw.ts` : met en cache seulement les fichiers dont la somme figure dans `sums.json` récupéré à l'installation et à
    chaque mise à jour ; un fichier dont la somme diffère est refusé (pas mis en cache, pas servi) ; aucun cache des
    réponses du lien ;
  - `manifest.webmanifest` : nom « Nyris », icônes, `display: standalone`, couleurs des jetons ; installable sur
    téléphone par le nom du tailnet (contexte sécurisé).
- [ ] **Step 1 : tests rouges** : `web_serve` (§6 : CLI active, offre `web`, adresses et code affichés) ;
  `web_serve_agent_exit_3` ; `sums_json_matches_assets` ; `sw_refuses_mismatched_file` ; `sw_never_caches_link`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon -p nyris-cli` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -- --test-threads=3 web_serve
  sums_json` et `cd web && nice -n 10 node --test test/sw.test.ts` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** mêmes commandes → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « web : nyris web serve, application web installable ».

### Task 12 : point MCP HTTP (outils de `mcp serve`)

> **Amendement (pré-vol J14, C12)** : `mcp_tools.rs` existe déjà dans `nyris-runtime` (J14p T10) : cette tâche ajoute
> le `ToolClient` du démon et ne déplace rien.

**Files :** Create `crates/nyris-runtime/src/mcp_tools.rs`, `crates/nyris-daemon/src/mcp_http/{listen.rs,
transport.rs}`, `crates/nyris-daemon/tests/mcp_http.rs` ; Modify `crates/nyris-cli/src/mcp_serve/{mod.rs,tools.rs}`
(J14p : réexport), `crates/nyris-runtime/src/lib.rs` ; Test : `tests/mcp_http.rs`, tests de `mcp_serve` de J14p sans
changement d'attendu.

**Interfaces :**
- Consumes : `tools() -> Vec<ToolDef>`, `call(name, args, client) -> Result<Value, McpError>` (J14p).
- Produces :
  - `mcp_tools.rs` : `tools()` et `call` déplacés tels quels ; `client` devient `&dyn ToolClient` (`#[async_trait] trait ToolClient {
    async fn request(&self, req: v1::Request) -> Result<v1::Response, v1::Error>; }`, `async_trait` comme `FfiSigner`
    de J11d, car un trait à `async fn` natif n'est pas utilisable en `dyn`) ; la CLI implémente
    `ToolClient` par sa connexion ; le démon par un répartiteur interne qui applique la portée du jeton ;
  - `listen.rs` : écoute « MCP seulement » sur `127.0.0.1:<mcp_port>` ; chemins fermés : `/mcp`, `/.well-known/
    oauth-authorization-server`, `/.well-known/oauth-protected-resource` (et `/mcp` en suffixe), `/authorize`,
    `/token`, `/register`, `/revoke` ; tout autre chemin → 404 ; aucun fichier du client ; `Host` contrôlé (T3, plus
    l'hôte public de T16) ;
  - `transport.rs` : `POST /mcp` JSON-RPC (réponse JSON, ou flux SSE pour un appel long), `GET /mcp` → 405 si le flux
    serveur n'est pas servi, `DELETE /mcp` ferme la session ; en-têtes `Mcp-Session-Id` et `MCP-Protocol-Version`
    (version du Step 0 de T1) ; `Authorization: Bearer` exigé (T13) ; sinon 401 avec `WWW-Authenticate: Bearer
    resource_metadata="<base>/.well-known/oauth-protected-resource"` ; client classé agent ; geste humain → erreur
    JSON-RPC avec `data.exit = 3`.
- [ ] **Step 1 : tests rouges** : `mcp_http_tools_list_same_as_stdio` ; `mcp_http_call_roundtrip` ;
  `mcp_http_401_metadata_header` ; `mcp_http_human_gesture_is_3` ; `mcp_listener_has_no_assets` ;
  `mcp_serve_tests_unchanged`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon -p nyris-cli` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -p nyris-runtime --
  --test-threads=3 mcp_http mcp_listener mcp_serve` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « MCP : point HTTP streamable, outils partagés avec mcp serve ».

### Task 13 : serveur d'autorisation OAuth 2.1 (PKCE, jetons hachés, révocation)

> **Amendement (pré-vol J14, C7)** : cette tâche remplit `Lost.mcp_tokens` d'`after_restore::diff` (J14b T6) : clients
> présents dans la base vivante et absents de la copie, listés « Agents à reconnecter ». Test :
> `rollback_lists_mcp_clients`.

**Files :** Create `crates/nyris-daemon/src/mcp_http/oauth/{mod.rs,metadata.rs,authorize.rs,token.rs,store.rs,
pages.rs}`, `crates/nyris-app/src/settings_window/mcp_clients.rs` ; Modify `crates/nyris-daemon/src/mcp_http/
{listen.rs,transport.rs}` ; Test : `#[cfg(test)]`, `tests/mcp_http.rs`, fenêtre headless.

**Interfaces :**
- Consumes : fenêtre (T15) ; client enregistré (T14) ; délégation de J11 §5.11.
- Produces :
  - `metadata.rs` : `/.well-known/oauth-authorization-server` (`issuer`, points, `code_challenge_methods_supported:
    ["S256"]`, `grant_types_supported: ["authorization_code","refresh_token"]`,
    `client_id_metadata_document_supported: true`, `registration_endpoint`) ; `/.well-known/oauth-protected-resource`
    (`resource`, `authorization_servers`) ; base = origine de la requête parmi les hôtes admis ;
  - `authorize.rs` : `GET /authorize` (paramètres vérifiés : `response_type=code`, `client_id`, `redirect_uri` exact,
    `code_challenge` S256, `state`, `resource`) → page `pages.rs` (HTML sans JavaScript, CSP `default-src 'none';
    style-src 'self'; form-action 'self'`) qui montre client et hôte de redirection et un champ « Code affiché dans
    Nyris » ; `POST /authorize` avec le code → redirection 302 avec `code` et `state` ; hors fenêtre → 403 ;
  - `token.rs` : `POST /token` : `authorization_code` (vérifie `code_verifier`, client, redirection, 60 s, usage
    unique) → accès (1 h) et rafraîchissement ; `refresh_token` à rotation ; réutilisation → famille révoquée ;
    `POST /revoke` (RFC 7009) ; erreurs OAuth au format JSON ;
  - `store.rs` : jetons aléatoires de 32 octets (`getrandom`), base64url ; seul le SHA-256 est écrit ;
    `last_used_at_ms` mis à jour ; `McpClientsList`, `McpClientRevoke` (geste humain : clients et jetons révoqués) ;
  - page « Agents connectés (OAuth) » (Réglages > Appareils) : nom, hôte de redirection, CIMD ou DCR, dernière
    utilisation, « Révoquer ».
- [ ] **Step 1 : tests rouges** : `mcp_oauth` (§6 : parcours complet code + PKCE → jeton → `/mcp` → rafraîchissement →
  révocation → 401) ; `pkce_plain_refused` ; `code_single_use_60s` ; `redirect_exact_match` ;
  `tokens_hashed_at_rest` (base relue : aucun jeton en clair) ; `refresh_reuse_revokes_family` ;
  `revoked_client_401` ; `authorize_page_no_script` ; `metadata_documents_shape` ; `clients_page_revoke_keyboard`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 mcp_oauth pkce_ code_single redirect_exact tokens_hashed refresh_reuse revoked_client
  authorize_page metadata_documents clients_page` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « MCP : serveur d'autorisation OAuth 2.1 ».

### Task 14 : CIMD par `net::fetch`, DCR en repli

**Files :** Create `crates/nyris-daemon/src/mcp_http/oauth/{cimd.rs,dcr.rs}` ; Modify `crates/nyris-daemon/src/net/
mod.rs` (usage `McpClientMetadata`), `crates/nyris-daemon/src/mcp_http/oauth/authorize.rs` ; Test : `#[cfg(test)]`,
`tests/mcp_http.rs` (faux `curl`).

**Interfaces :**
- Consumes : `net::fetch`, `check_url`, `Target::Public` (J12h).
- Produces :
  - `cimd.rs` : `client_id` qui est une URL `https://` avec un chemin → document récupéré par `net::fetch` (usage
    `McpClientMetadata` : toute adresse publique, aucune redirection, 64 Kio, 5 s, `Accept: application/json`) ;
    contrôles : `client_id` du document égal à l'URL, `redirect_uris` non vides, chacune `https://` ou boucle locale
    `http://127.0.0.1|localhost|[::1]` (port libre, RFC 8252), `client_name` ≤ 80 signes sans caractère de
    contrôle ; document gardé 24 h ;
  - `dcr.rs` : `POST /register` (RFC 7591) **seulement pendant une fenêtre ouverte**, mêmes contrôles ; `client_id`
    aléatoire ; client `dcr` ;
  - le nom montré dans l'app et la page est toujours suivi de l'hôte de redirection.
- [ ] **Step 1 : tests rouges** : `cimd_fetch_and_validate` ; `cimd_ssrf_refused` (`https://10.0.0.1/…`,
  `https://localhost/…`, nom résolu vers une adresse privée) ; `cimd_redirect_not_followed` ; `cimd_client_id_mismatch`
  ; `dcr_only_during_window` ; `redirect_uri_rules`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 cimd_
  dcr_ redirect_uri_rules` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « MCP : clients par CIMD, DCR en repli ».

### Task 15 : fenêtre « Connecter un agent » et consentement à code

**Files :** Create `crates/nyris-daemon/src/mcp_http/window.rs`, `crates/nyris-app/src/mcp_connect.rs` ; Modify
`crates/nyris-daemon/src/mcp_http/oauth/authorize.rs`, `crates/nyris-app/src/{commands.rs,settings_window/web.rs}` ;
Test : `#[cfg(test)]`, `tests/mcp_http.rs`, fenêtre headless.

**Interfaces :**
- Consumes : `McpConnectWindow` (819), `McpConnectPending` (155).
- Produces :
  - `window.rs` : `pub(crate) struct Window { closes_at, pending: Option<Pending>, attempts: u8 }` : ouverte par l'app
    locale sur geste humain (`ConfirmHuman`), 10 min ; la **première** demande valide de `/authorize` devient
    `pending` (nom, `client_id`, hôte de redirection, code de 8 caractères base32 sans ambiguïté) et émet
    `McpConnectPending` ; une seconde demande pendant `pending` → 409 « Une connexion est déjà en cours » ; 5 codes
    faux → fenêtre fermée ; succès → fenêtre fermée ; « Refuser » → fermée ;
  - `mcp_connect.rs` (app) : fenêtre « Connecter un agent » : décompte, puis à l'arrivée d'une demande : « <nom> veut
    se connecter. Redirection vers <hôte>. Si c'est vous, recopiez ce code dans la page qui s'est ouverte : » + code
    en grand, « Refuser » ; texte fixe : « Ne recopiez jamais ce code pour une demande que vous n'avez pas lancée. » ;
    commande « Connecter un agent » dans ⌘K et dans Réglages > Appareils ;
  - aucune notification système pour une demande, même fenêtre ouverte (seule la fenêtre de l'app la montre).
- [ ] **Step 1 : tests rouges** : `authorize_outside_window_403` (aucun `McpConnectPending` émis) ;
  `one_request_per_window` ; `code_attempts_burn` ; `window_closes_after_10min` ; `window_needs_local_human`
  (terminal marqué → 3 ; lien distant refusé) ; `connect_window_ui_shows_redirect_host` ; `no_system_notification`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 authorize_outside one_request code_attempts window_ connect_window no_system_notification` → FAIL.
- [ ] **Step 3 :** implémenter ; chaînes dans les onze catalogues.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « MCP : fenêtre Connecter un agent et consentement à code ».

### Task 16 : exposition de `/mcp` par le relais (jamais le client) ou `tailscale funnel`

**Files :** Create `crates/nyris-daemon/src/mcp_http/expose.rs` ; Modify `crates/nyris-relay/src/public.rs` (J14r),
`crates/nyris-daemon/src/webhooks/public.rs` (J14r : genre `Mcp` dirigé vers l'écoute « MCP seulement »),
`crates/nyris-app/src/settings_window/web.rs` ; Test : `#[cfg(test)]`, `crates/nyris-relay/tests/public.rs`,
`tests/mcp_http.rs`.

**Interfaces :**
- Consumes : `PUBLIC_ROUTES`, `route`, `RelayPublic` (J14r) ; `tailscale` (J11b).
- Produces :
  - `public.rs` (relais) : `PUBLIC_ROUTES` gagne `("/mcp", Mcp)`, `("/.well-known/oauth-authorization-server", Mcp)`,
    `("/.well-known/oauth-protected-resource", Mcp)`, `("/authorize", Mcp)`, `("/token", Mcp)`, `("/register", Mcp)`,
    `("/revoke", Mcp)` ; correspondance exacte ou préfixe suivi de `/` ou `?` ; un test fige la table : aucun préfixe
    `/`, `/index`, `/assets`, `/sw`, `/sums`, `/link`, `/app` ;
  - démon : session publique `Mcp` acceptée seulement si `RelayPublic.mcp` (270) et exposition `RELAY` ; octets
    remis à l'écoute « MCP seulement », avec l'hôte public ajouté à sa liste de `Host` ;
  - `expose.rs` : `McpExposeGet|Set` (geste humain) : `LOCAL_ONLY_EXPOSURE` (défaut), `RELAY` (exige l'entrée publique
    de J14r ; sinon `mcp_expose_unavailable`), `FUNNEL` (`tailscale funnel --bg --https=8443 http://127.0.0.1:<mcp
    port>`, ligne relevée au Step 0 ; refus si funnel n'est pas autorisé sur le tailnet, raison dite) ; `public_url`
    affichée ; page : « Un agent hébergé (ChatGPT, Claude) joint Nyris par cette adresse. Le client web n'y est jamais
    servi. Le relais voit les requêtes MCP en clair. »
- [ ] **Step 0 :** syntaxe de `tailscale funnel` (ports admis : 443, 8443, 10000) et coexistence avec `tailscale
  serve` sur 443 ; noté.
- [ ] **Step 1 : tests rouges** : `relay_never_serves_client` (table figée et requêtes `/`, `/index.html`, `/sw.js` par
  le relais → 404 du relais, jamais transmises) ; `relay_mcp_route_forwarded` ; `relay_mcp_off_by_default` ;
  `funnel_argv` (faux `tailscale`) ; `expose_needs_human`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon -p nyris-relay` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-relay -p nyris-daemon -- --test-threads=3 relay_
  funnel_ expose_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « MCP : exposition par le relais ou tailscale funnel, jamais le client web ».

### Task 17 : relecture adverse et accessibilité

**Files :** Create `docs/security/j14z-audit.md` (constats et suites) ; Modify les fichiers corrigés ;
`docs/ux-pass.md` ; Test : tests ajoutés par les constats.

**Interfaces :**
- Consumes : tout le plan.
- Produces : relecture par le skill `security-audit` (surface publique, OAuth, WebAssembly, WebSocket, service worker,
  CSP, pages sans JavaScript, Host et Origin) ; chaque constat de gravité moyenne ou plus corrigé avec un test rouge
  d'abord ; grille de J14h sur le client web (clavier seul, lecteur d'écran avec NVDA ou VoiceOver dans Chrome et
  Safari, contraste, zoom 200 %, `prefers-reduced-motion`), sur la fenêtre « Connecter un agent », la page `/authorize`
  et les pages de réglages.
- [ ] **Step 1 :** relecture ; constats écrits dans `docs/security/j14z-audit.md` (gravité, preuve, correction).
- [ ] **Step 2 :** pour chaque constat retenu : test rouge, correction, test vert.
- [ ] **Step 3 :** grille UX ; une ligne par écran dans `docs/ux-pass.md`.
- [ ] **Step 4 :** tests touchés relancés une fois après correction ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « web et MCP : relecture adverse et accessibilité ».

### Task 18 : bout en bout, `features.md`

**Files :** Create `web/e2e/{pair.spec.ts,chat.spec.ts,mcp.spec.ts}` (Playwright, CI) ; Modify `crates/nyris-daemon/
tests/{web.rs,mcp_http.rs}`, `crates/nyris-cli/guides/nyris-cli/{web.md,mcp.md}`, `docs/features.md`,
`.github/workflows/ci.yml` (job `web-e2e`, `--workers=1`) ; Test : bout en bout.

**Interfaces :**
- Consumes : tout le plan ; démon de test, faux authentificateur WebAuthn de Chrome (protocole DevTools
  `WebAuthn.addVirtualAuthenticator`).
- Produces : parcours de bout en bout, lignes cochées.
- [ ] **Step 1 : tests** : `pair.spec` (`nyris web serve` → page → appairage → espaces visibles) ; `chat.spec`
  (message envoyé par appui, accès complet avec authentificateur virtuel, terminal qui affiche une sortie) ;
  `mcp.spec` (client OAuth de test : fenêtre ouverte par l'API de test locale, CIMD servi par un serveur d'essai,
  code recopié, `tools/list`) ; Rust `capability_gates_web`.
- [ ] **Step 2 :** CI `web-e2e` verte (navigateur sans tête, un seul à la fois, fermé à la fin).
- [ ] **Step 3 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (suite complète, une fois) ; clippy du workspace
  ; clippy Windows du démon ; `cd web && nice -n 10 node --test test/` → PASS.
- [ ] **Step 4 :** `docs/features.md` (tableau ci-dessous) ; publication RC.
- [ ] **Step 5 :** commit « web et MCP : bout en bout et features.md ».

## `docs/features.md` : lignes de J14z

| Ligne (texte) | Tâche | Après J14z |
|---|---|---|
| 610 agents extérieurs par MCP avec OAuth | T12–T16 | `[x]` |
| 613 client web hébergé et service local | T2–T11 | `[~]` « auto-hébergé (`nyris web serve`, localhost, `tailscale serve`) ; client hébergé par un tiers : `[cloud]`, §8.4 » |
| 655 coque web mobile | T11 | `[x]` |
| 656 client web appairé | T5–T10 | `[x]` |
| 608 liens d'invité | — | inchangée, `[cloud]` (§8.4) |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Documentation « Interface web », « Connecter un agent (OAuth) », exposition et ce que voit le relais | J14w |
| « Ouvrir l'interface web » dans les apps natives pour un appareil sans l'app | refusé (Amendement (pré-vol J14, C11)) |
| Client web hébergé par un tiers, liens d'invité | §8.4, après v1 |

## Self-review

- **Couverture** : §5.36 point par point → serveur, CSP (T2), Host et Origin (T3), écart de la décision 39 (T4), wasm
  (T5), client et écrans (T6–T10), `nyris web serve` et coque (T11), `/mcp` (T12), OAuth (T13), CIMD et DCR (T14),
  fenêtre (T15), relais et funnel (T16), relecture adverse (T17), bout en bout (T18). §6 `web_host_allowlist` (T3),
  `web_serve` (T11), `mcp_oauth` (T13).
- **Arrêt explicite** : spike WebAssembly (T5, Step 0).
- **Types** : `ToolClient`, `tools`, `call` (T12) ; `Window` (T15) ; `PUBLIC_ROUTES` (T16) ; `webauthn::verify` (T7).
- **Numéros** : 8 requêtes sur 16, 5 réponses sur 8, 2 événements, champs 630–633 et 270, migration 0027 : dans le
  bloc.
