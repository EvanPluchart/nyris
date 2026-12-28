# J12h — Pile réseau : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j12*.md` et la spec
> `2026-12-28-j12-navigateur-emulateur-computer-use-design.md` (lettres décalées à partir de J12e). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12h (6 tâches) part de **J12d et J12e fusionnés**, **en parallèle de J12f** (un agent lourd chacun) ;
J12g part ensuite de J12e et J12h fusionnés. Table des numéros, règles du coordinateur 0 à 5 et portées :
`2026-12-24-j12a-moteur-profils.md` ; ce plan n'en reprend que son bloc.

**Goal :** une seule fonction du démon, `net::fetch`, sort sur le réseau hors de J10 et J11 ; elle sert, à la demande
de l'humain, les icônes de projet (avatar, favicon) et les aperçus de liens du chat, puis les schémas JSON de
l'éditeur et les skills servies par MCP, sans jamais joindre une adresse interne ni suivre une redirection non
revérifiée ; Réglages > Réseau montre chaque appel.

**Architecture :**
- **Protocole** : capacité `net.v1` (`CAP_NET`) ; section `// J12h` à la fin d'`extend.proto` (le fichier que J12h
  désigne, règle de J12a « `// J12h` du fichier que J12h désigne » ; `extend.proto` n'importe rien, ses messages restent
  donc autonomes) ; variantes de `daemon.proto`.
- **Démon** : module neuf `crates/nyris-daemon/src/net/{mod.rs,curl.rs,guard.rs,cache.rs,log.rs,icons.rs,preview.rs}` ;
  `crates/nyris-daemon/src/schemas.rs` ; `crates/nyris-daemon/src/mcp/skills.rs` (J8d) ;
  **`trackers/curl.rs` (J10e) déménage dans `net/curl.rs`** : un seul constructeur d'arguments et un seul lanceur de
  `curl` pour les suivis de tickets et `net::fetch` (spec §8 : « la fonction reste une ») ; touche `trackers/{mod.rs,
  linear.rs,jira.rs,media.rs}` (imports), `skills/{source.rs,plan.rs}` (J8c : source `mcp`), `forge/detect.rs` (J5d,
  lu), `server.rs`, `db.rs` (`net_log`, table de J12a).
- **Runtime** (pur) : `crates/nyris-runtime/src/{icon_href.rs,json_pointer.rs}` ; `icon_href.rs` reçoit
  `icon_hrefs`, `attr` et `href_candidates`, **déplacées** depuis `crates/nyris-app/src/sidebar/icon.rs` (J3d) pour que
  le démon et l'app partagent la même lecture de `<link rel="icon">`.
- **App** : `crates/nyris-app/src/settings_window/network.rs` (neuf), `crates/nyris-app/src/chat/link_preview.rs`
  (neuf) ; touche `sidebar/icon.rs` (J3d), `chat/rows.rs` (J7a), `editor/mod.rs` (J9b), `skills/{page.rs,
  install_dialog.rs}` (J8c), `settings_window/mod.rs`.
- **CLI** : `crates/nyris-cli/src/skills.rs` (J8c) gagne `install --mcp <serveur>/<nom>`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, `serde_json`, `url` 2.5.9, `sha2` 0.11,
`yaml-rust2` 0.13 (déjà au démon, J8c), `image` 0.25.10 (déjà au lock), commande système `curl` ≥ 8.3 (J10e).
**Crate neuf, nommé par la spec §3** : `jsonschema = { version = "=0.67.0", default-features = false }` (MIT ; licence
et absence de `reqwest`, `rustls`, `aws-lc-rs` contrôlées en tâche 4). Aucun client HTTP.

**Spec :** `docs/superpowers/specs/2026-12-24-j12-navigateur-emulateur-computer-use-design.md` §5.13 en entier ; §2
anti-objectifs (requête automatique vers une URL d'agent, adresse interne atteinte) ; §3 (`jsonschema` sans
fonctionnalités par défaut, aucun client HTTP) ; §5.22 (`net_address_refused`, `net_too_large`) ; §5.23 (`net_log`) ;
§5.24 (`NetLogList`, `SchemaDiagnostics`, `McpSkillList`) ; §6 (garde de destination, `net_fetch_guard`,
`link_preview_not_automatic`, entrées de skills servies par MCP) ; §7 « J12h » ; §8 l. 155, 376, 431, 506 et écarts
J5 §5.15, J10 §5.15 ; §9 décisions 12 à 15. Contrôle du constructeur : `.superpowers/sdd/j12-spec-builder-check.md`
(« §3 », `jsonschema`). Plans amont : `2026-12-24-j10e-linear-jira.md` (`trackers/curl.rs`, `nyris-fake-tracker`),
`2026-12-24-j5d-hebergeurs.md` (`forge/detect.rs`, `forge::run`), `2026-12-24-j8c-skills-rail.md` (`SkillSource`,
plan, `--approve`, page Skills), `2026-12-24-j8d-mcp.md` (`mcp::check`, `Peer`, `RepoGate`, `expand`),
`2026-12-24-j9b-editeur.md` (`diagnostics_mut`), `2026-12-24-j7a-socle-chat.md` (fil, `TextViewState::markdown`),
`2026-12-24-j12b-onglet-navigateur.md` (`open_link`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone
`/Users/e-pluchart/projects/perso/.refs/orca` : `src/main/mcp-skills/{mcp-skill-entries.ts,mcp-skills-listing.ts,
mcp-skills-client.ts}` (extension `io.modelcontextprotocol/skills`, méthodes `skills/list` et `resources/read`, bornes,
empreintes), `src/main/link-preview/` (forme de l'aperçu), `src/main/repository-icons/` (déjà crédité par J3d). Chaque
fichier qui reprend une forme le dit en tête ; notices en tâche 6.

**Écart avec la spec §7 :** aucun dans l'ordre (six tâches). Précisions :
- **`POST` pour MCP seulement.** La spec dit « `GET` seulement » ; un serveur MCP HTTP se joint par `POST` JSON-RPC.
  `net::fetch` n'accepte un corps que pour l'usage `McpSkills` ; tout autre usage est `GET`.
- **Aucun mandataire.** `net::fetch` passe `--noproxy '*'` et retire les variables `*_proxy` : derrière un mandataire,
  `--resolve` n'épingle rien (le mandataire résout lui-même) et la garde anti-rebond tomberait. Les suivis de tickets
  (J10e, avec jeton, vers un hôte fixe) gardent leurs variables de mandataire.
- **Codes ajoutés**, absents du §5.22 : `net_failed` (échec de `curl`, délai, statut ≥ 400, type de contenu refusé ;
  sortie 1), `net_redirect_refused` (redirection hors de la règle de l'usage ; sortie 1). `curl_missing` et
  `curl_too_old` sont ceux de J10e.
- La source `mcp` des skills passe par `SkillSource { kind: "mcp", location: <serveur>, reference: <nom> }` (J8c) :
  aucun champ neuf.

## Bloc de numéros (table de J12a)

`Request` 464–471, `Response` 221–226, `Event` 91 ; champs ajoutés aux messages de J0 à J11 : 270–279 (aucun utilisé) ;
champs ajoutés aux messages créés par un plan J12 : 80–89 (aucun utilisé) ; messages neufs : section `// J12h`
d'`extend.proto`, champs 1–19.

| Variante | Nom | Portée |
|---|---|---|
| `Request` 464 | `net_log_list` | `SCOPE_READ` |
| `Request` 465 | `net_settings_set` | `SCOPE_LOCAL_ONLY` (geste humain) |
| `Request` 466–467 | `net_icon_fetch`, `link_preview_get` | `SCOPE_HUMAN_GESTURE` |
| `Request` 468 | `schema_diagnostics` | `SCOPE_LOCAL_ONLY` |
| `Request` 469 | `mcp_skill_list` | `SCOPE_READ` (cache seulement, aucun lancement) |
| `Request` 470 | `mcp_skill_refresh` | `SCOPE_HUMAN_GESTURE` (lance ou joint les serveurs) |
| `Request` 471 | réserve | — |
| `Response` 221–225 | `net_log`, `net_icon`, `link_preview`, `schema_diagnostics_result`, `mcp_skills` ; 226 réserve | — |
| `Event` 91 | `net_log_changed` | — |

`mutates()` : `net_settings_set`. Aucune requête n'accepte une URL d'un agent : `net_icon_fetch` désigne un projet,
`link_preview_get` exige le geste humain, `schema_diagnostics` ne joint que SchemaStore, `mcp_skill_refresh` ne joint
que les serveurs déclarés.

## Global Constraints

Celles de J12a valent toutes, plus :
- « **`net::fetch`**, seule fonction du démon qui sort sur le réseau hors de J10 et J11 : l'appel `curl` gardé de J10
  (`-q` en premier, `--proto =https`, aucune redirection suivie par `curl`, environnement réduit, stderr réduit),
  **sans jeton**, plus une **garde de destination** ». « le démon résout le nom lui-même et refuse toute adresse de
  boucle, privée, de lien local, de métadonnées, de multidiffusion ou non routable (`net_address_refused`) ; puis
  `curl --resolve <hôte>:443:<adresse>` épingle l'adresse vérifiée ».
- « redirections suivies par le démon, 3 au plus, chacune revérifiée » ; « `--max-filesize` par usage, `--max-time 10`,
  type de contenu vérifié ; cache disque dans `<NYRIS_HOME>/cache/net/` (24 h, 64 Mio, plus ancien d'abord) ».
- « journal des appels (hôte, usage, statut, taille ; jamais d'URL complète avec sa requête) dans la page Réglages >
  Réseau ».
- Icônes : « jamais le relais de Google » ; « Lancé à la demande de l'humain dans le sélecteur d'icône de J3d, pas tout
  seul » ; 256 Kio au plus.
- Aperçus : « **jamais automatiques : l'aperçu d'un lien se charge quand l'humain survole le lien 600 ms ou clique
  « Aperçu »** » ; « balises `og:*` des 256 premiers Kio ; aucune image d'aperçu ».
- Schémas : « `jsonschema` sans ses fonctionnalités par défaut » ; « les `$ref` sont résolus par Nyris, jamais par le
  crate » ; SchemaStore « mis en cache 7 jours ; aucun `$ref` vers un autre hôte » ; « Réglage pour couper SchemaStore ».
- Skills MCP : « Serveurs `stdio` : lancés seulement sur demande de l'humain » ; HTTP par `net::fetch`, « en-têtes
  d'autorisation passés par référence de variable comme J10, jamais gardés » ; seule exception à la garde : « un
  serveur que l'humain a déclaré sur la boucle locale (`http://127.0.0.1`, `http://localhost`) est joint tel quel,
  jamais une adresse privée » ; bornes d'Orca (nom 64, description 1 024, `SKILL.md` 256 Kio, 512 ressources,
  empreintes `sha256:`) ; installation par le plan et `--approve` de J8c.
- Tests : faux `curl` (`nyris-fake-tracker` de J10e, mis en tête du `PATH` du test) ; aucun réseau réel, jamais.

## Review Focus

1. **Une adresse interne déguisée** : `https://127.1/`, `https://[::ffff:169.254.169.254]/`, `https://0x7f000001/`,
   un nom résolu `10.0.0.5`, un nom qui rend une adresse publique puis `127.0.0.1` à la résolution suivante, une
   redirection vers `http://169.254.169.254/latest/meta-data`, un `64:ff9b::a9fe:a9fe` (NAT64 vers les métadonnées) :
   `net_address_refused`, et `curl` reçoit toujours `--resolve` vers l'adresse vérifiée. → tâche 1
   (`guard_refuses_ranges`, `pinned_resolve_no_second_dns`, `redirect_rechecked`).
2. **Une URL écrite par un agent qui part toute seule** : un message d'agent avec `https://x.test/?d=<secret>`, une
   description de PR rendue dans le chat, un `homepage` de dépôt réécrit par un agent : aucun appel sans le survol de
   600 ms ou le clic ; l'icône ne part que du clic de l'humain. → tâche 3 (`link_preview_not_automatic`), tâche 2
   (`icon_fetch_human_only`).
3. **Une réponse énorme ou trompeuse** : favicon de 10 Mio, `text/html` de 50 Mio sans `Content-Length`, schéma de
   4 Mio + 1, SSE qui ne rend jamais la réponse attendue, `Content-Type: application/x-msdownload` pour une icône :
   `net_too_large` ou `net_failed`, lecture coupée au plafond, `curl` arrêté. → tâche 1 (`stream_capped_without_length`,
   `content_type_checked`), tâche 5 (`sse_until_response_or_timeout`).
4. **Un schéma qui sort de SchemaStore** : `$schema: "https://attaquant.test/s.json"`, `$ref` vers un autre hôte, `$ref`
   `file:///etc/passwd`, `$ref` local `../../x.json` qui sort de l'espace, entrée du catalogue vers `raw.githubusercontent.com` :
   rien n'est joint, diagnostic « Schéma refusé : <raison> ». → tâche 4 (`schema_hosts_closed`, `ref_outside_refused`).
5. **Une skill MCP qui ment** : `SKILL.md` différent de l'empreinte listée, ressource `skill://a/%2e%2e/secret.md`, nom
   qui ne correspond pas au dossier, 513 ressources, description de 1 025 signes, frontmatter de 33 Kio : entrée
   écartée ou installation refusée, rien d'écrit. → tâche 5 (`mcp_skill_entries_bounded`, `skill_md_digest_mismatch`).

---

### Task 1 : contrat `net.v1`, `net::fetch`, garde de destination, cache, journal, Réglages > Réseau

**Files :** Create `crates/nyris-daemon/src/net/{mod.rs,guard.rs,cache.rs,log.rs}`,
`crates/nyris-app/src/settings_window/network.rs` ; Move `crates/nyris-daemon/src/trackers/curl.rs` →
`crates/nyris-daemon/src/net/curl.rs` ; Modify `proto/nyris/v1/{extend.proto,daemon.proto}`,
`crates/nyris-protocol/src/lib.rs`, `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{lib.rs,server.rs,
db.rs,trackers/mod.rs,trackers/linear.rs,trackers/jira.rs,trackers/media.rs}`, `crates/nyris-app/src/settings_window/
mod.rs`, `crates/nyris-cli/src/output.rs` ; Test : `#[cfg(test)]` de `guard.rs`, `curl.rs`, `cache.rs`, `net/mod.rs`,
`crates/nyris-daemon/tests/net.rs` (neuf), `tests/trackers.rs` (J10e, inchangé et vert).

**Interfaces :**
- Consumes : `trackers::curl::{locate, parse_version, MIN_VERSION, env}` (J10e), `nyris-fake-tracker` (J10e),
  `browser::access::{host_ip, range_of, Range}` (J12a T8), `Db::setting_get|setting_put` (J5e), `human_gesture`,
  `confirm::refusal`, `require` du client.
- Produces :
  - `extend.proto` `// J12h` : `NetLogEntry { int64 id = 1; string host = 2; string usage = 3; int32 status = 4; uint64
    bytes = 5; string error = 6; int64 at_ms = 7; }` ; `NetLogList { uint32 limit = 1; }` ; `NetLog { repeated
    NetLogEntry entries = 1; bool schemastore = 2; string curl_version = 3; }` ; `NetSettingsSet { optional bool
    schemastore = 1; }` ; `NetLogChanged {}` ; les messages des tâches 2 à 5 (déclarés ici, servis par leur tâche) :
    `NetIconFetch { string project_id = 1; string source = 2; }` (`github_avatar`, `gitlab_avatar`, `favicon`),
    `NetIcon { bytes image = 1; string mime = 2; string source = 3; string host = 4; }`, `LinkPreviewGet { string url =
    1; }`, `LinkPreview { string url = 1; string title = 2; string description = 3; string site_name = 4; bytes favicon
    = 5; }`, `SchemaDiagnostics { string workspace_id = 1; string path = 2; string text = 3; }`, `SchemaDiagnostic {
    string pointer = 1; string message = 2; }`, `SchemaDiagnosticsResult { string schema = 1; repeated SchemaDiagnostic
    diagnostics = 2; string refused = 3; }`, `McpSkillList {}`, `McpSkillRefresh { string server = 1; string
    workspace_id = 2; }`, `McpSkillEntry { string server = 1; string name = 2; string description = 3; string uri = 4;
    bool dynamic = 5; uint32 resources = 6; }`, `McpSkillServerState { string server = 1; string state = 2; string
    detail = 3; int64 listed_at_ms = 4; }`, `McpSkills { repeated McpSkillEntry skills = 1; repeated
    McpSkillServerState servers = 2; }` ;
  - `daemon.proto` : variantes et portées du bloc ; `nyris-protocol` : `pub const CAP_NET: &str = "net.v1";` ;
    `client.rs` : une méthode par requête, chacune `require(CAP_NET)` ; `server.rs` : `CAPABILITIES` gagne `CAP_NET`
    **seulement si** `curl` est trouvé et ≥ 8.3 (règle de J10e), bras `unsupported` jusqu'à leur tâche ; `output.rs` :
    `net_address_refused`, `net_too_large`, `net_failed`, `net_redirect_refused` → 1.
  - `net/curl.rs` (déménagé, une seule voie) : `pub(crate) struct CurlCall<'a> { pub url: &'a str, pub method:
    &'a str, pub body: Option<&'a [u8]>, pub headers: &'a [(&'a str, &'a str)], pub token: Option<TokenRef<'a>>,
    pub max_bytes: u64, pub max_time_s: u32, pub resolve: Option<(&'a str, u16, IpAddr)>, pub proto: Proto, pub
    proxies: bool }` ; `pub(crate) struct TokenRef<'a> { pub env: &'a str, pub auth: Auth }` (`Auth` de J10e) ;
    `pub(crate) enum Proto { HttpsOnly, HttpLoopback }` ; `pub(crate) fn args(c: &CurlCall) -> Vec<String>` (pur ; ordre
    de J10e gardé : `-q`, `--proto =https` (`=http,https` pour `HttpLoopback`), `--tlsv1.2`, `-sS`, `--max-time <n>`,
    `--max-filesize <n>`, `--variable`/`--expand-header` si `token`, `-H` de `headers`, `-X` hors `GET`, `--data-binary
    @-` avec corps, `--resolve <hôte>:<port>:<adresse>` (IPv6 entre crochets) si `resolve`, `--noproxy '*'` si
    `!proxies`, `-o -`, `-w "\n%{json}"`, l'URL) ; `pub(crate) struct CurlOut { pub status: u16, pub content_type:
    String, pub redirect_url: Option<String>, pub headers: Vec<(String, String)>, pub body: Vec<u8> }` (statut, type et
    redirection lus dans la dernière ligne `%{json}`, en-têtes par `%{header_json}`) ; `pub(crate) async fn run(c:
    &CurlCall, env: Vec<(String, String)>) -> Result<CurlOut, CurlFailure>` (lecture de stdout bornée à `max_bytes`
    + 1 : au-delà, `curl` tué, `CurlFailure::TooLarge` ; stderr réduit au code de sortie et au message de `curl`, sans
    l'URL ; `RLIMIT_CORE` 0) ; `trackers::curl::call` (J10e) devient une enveloppe de `run` avec `token`, `proxies:
    true`, `max_time_s: 20` ; **ses tests J10e restent verts sans changement d'attendu** sauf le `-w` (relevé dans le
    test `args_order_and_no_token`, mis à jour).
  - **Amendement (pré-vol J12, C4)** : les adresses IPv4 embarquées et la multidiffusion sont classées par `access::range_of`
    (J12a T8 amendé) ; `routable` = `range_of(ip) == Range::Public` hors plages de documentation et d'essais, sans
    seconde lecture des formes embarquées.
  - `net/guard.rs` (pur) : `pub(crate) fn routable(ip: IpAddr) -> bool` (`access::range_of(ip) == Range::Public` et
    hors : multidiffusion `224/4` et `ff00::/8`, diffusion `255.255.255.255`, documentation `192.0.2/24`,
    `198.51.100/24`, `203.0.113/24`, `2001:db8::/32`, essais `198.18/15`, réservé `240/4`, `0/8`, et adresses IPv4
    embarquées (`::ffff:0:0/96` par `to_canonical`, NAT64 `64:ff9b::/96`, 6to4 `2002::/16`) vérifiées comme IPv4) ;
    `pub(crate) enum Target { Public, LoopbackDeclared }` ; `pub(crate) fn check_url(url: &Url, target: Target) ->
    Result<(String /* hôte */, u16), v1::Error>` (`https` seulement ; `http` seulement pour `LoopbackDeclared` avec
    hôte `127.0.0.1`, `[::1]` ou `localhost` ; identifiants dans l'URL refusés ; littéral IP par `access::host_ip` ;
    sinon `net_address_refused` « adresse refusée : <raison> ») ; `pub(crate) fn pick(addrs: &[IpAddr], target:
    Target) -> Result<IpAddr, v1::Error>` (**toutes** les adresses rendues doivent être routables, sinon refus ;
    `LoopbackDeclared` : boucle locale seulement, jamais une adresse privée).
  - `net/mod.rs` : `pub(crate) enum Usage { ProjectIcon, LinkPreview, Schema, McpSkills, Plugin(String) }` (nom écrit
    dans le journal : `icon`, `preview`, `schema`, `mcp_skills`, `plugin:<clé>`) ; `pub(crate) enum Redirects { None,
    Follow, OnlyTo(&'static [&'static str]), SameHost }` ; `pub(crate) struct FetchReq { pub url: Url, pub usage: Usage,
    pub body: Option<Vec<u8>> /* McpSkills seulement */, pub headers: Vec<(String, String)>, pub token:
    Option<(String, Auth)>, pub accept: &'static [&'static str], pub max_bytes: u64, pub redirects: Redirects, pub
    target: Target, pub cache: Option<Duration> }` ; `pub(crate) struct Fetched { pub status: u16, pub content_type:
    String, pub headers: Vec<(String, String)>, pub body: Vec<u8>, pub final_host: String, pub from_cache: bool }` ;
    `pub(crate) async fn fetch(state: &State, req: FetchReq) -> Result<Fetched, v1::Error>` : `check_url` →
    `tokio::net::lookup_host` (le démon) → `pick` → `curl::run` avec `resolve` épinglé, `max_time_s: 10`, `proxies:
    false` ; 3xx → `redirect_url` relu par `check_url` et `pick` (nouvelle résolution), selon `redirects` (`None` →
    `net_redirect_refused` ; `OnlyTo(h)` → hôte dans `h` sinon refus ; `SameHost` → même hôte sinon refus), 3 au plus,
    sinon `net_failed` « trop de redirections » ; `body` hors `McpSkills` → `invalid_argument` ; type de contenu hors de
    `accept` → `net_failed` « type refusé : <type> » ; statut ≥ 400 → `net_failed` ; chaque appel (réussi ou non) →
    `log::append` ; `cache` posé et requête `GET` → `cache::get` d'abord.
  - `net/cache.rs` : `pub(crate) fn key(url: &str) -> String` (SHA-256 hexadécimal) ; `get(paths, key, max_age) ->
    Option<Fetched>` ; `put(paths, key, &Fetched)` (corps + métadonnées JSON `{content_type, at_ms}` dans
    `<NYRIS_HOME>/cache/net/`, 0700) ; `pub(crate) fn evict(dir, budget: u64)` (64 Mio, plus ancien d'abord) appelé
    après chaque `put`.
  - `net/log.rs` : `append(db, host, usage, status, bytes, error)` (table `net_log` de J12a ; 5 000 lignes au plus, plus
    anciennes retirées ; **jamais** l'URL ni la requête) puis `NetLogChanged` ; bras `net_log_list` (`limit` ≤ 500,
    plus récent d'abord, `schemastore` = réglage `net.schemastore`, défaut vrai ; `curl_version`) ; bras
    `net_settings_set` (`human_gesture`, sinon `confirm::refusal`).
  - `settings_window/network.rs` : volet « Réseau » : en-tête « curl <version> » ou « curl introuvable — installez
    curl 8.3 ou plus récent » ; tableau Hôte · Usage · Statut · Taille · Heure (relu sur `NetLogChanged`) ; texte
    « Nyris ne sort sur le réseau qu'à votre demande, par curl, jamais vers une adresse interne » ; interrupteur
    « Schémas JSON de SchemaStore » (`NetSettingsSet`).
- [ ] **Step 0 :** `grep -n` de 464–471, 221–226, 91 dans `daemon.proto` → libres ; `trackers/curl.rs` présent (J10e) ;
  `browser/access.rs` expose `host_ip` et `range_of` (J12a T8).
- [ ] **Step 1 : tests rouges** :
  - `guard.rs` : `guard_refuses_ranges` (`127.1`, `0x7f000001`, `2130706433`, `[::1]`, `10.0.0.5`, `172.16.0.1`,
    `192.168.1.1`, `100.64.0.1`, `169.254.169.254`, `metadata.google.internal`, `[fe80::1]`, `[fd00:ec2::254]`,
    `224.0.0.1`, `[ff02::1]`, `255.255.255.255`, `192.0.2.1`, `198.18.0.1`, `240.0.0.1`, `[::ffff:169.254.169.254]`,
    `[64:ff9b::a9fe:a9fe]`, `[2002:a9fe:a9fe::]` → refusés ; `93.184.216.34` → permis) ; `http_only_loopback_declared`
    (`http://127.0.0.1:3000` en `LoopbackDeclared` → permis ; en `Public` → refusé ; `http://192.168.1.2` en
    `LoopbackDeclared` → refusé) ; `credentials_in_url_refused` ; `all_addresses_must_be_routable` (`[1.1.1.1,
    10.0.0.1]` → refus).
  - `curl.rs` : `args_order_and_no_token` (J10e, `-w` mis à jour) ; `net_args_resolve_noproxy` (`--resolve
    a.test:443:93.184.216.34`, `--resolve a.test:443:[2606:2800::1]`, `--noproxy '*'`, aucun `-L`, aucun `--location`,
    `-q` en premier) ; `write_out_parsed` (dernière ligne `%{json}` → statut, type, `redirect_url`, en-têtes).
  - `net/mod.rs` (faux `curl`) : `pinned_resolve_no_second_dns` (résolveur de test : première résolution publique,
    seconde `127.0.0.1` → `curl` reçoit l'adresse de la première, une seule résolution par saut) ; `redirect_rechecked`
    (302 vers `https://10.0.0.1/` → `net_address_refused` ; 302 vers un hôte public avec `Redirects::None` →
    `net_redirect_refused` ; quatre 302 → `net_failed`) ; `stream_capped_without_length` (faux `curl` qui écrit
    `max_bytes` + 10 sans en-tête de taille → `net_too_large`, processus tué) ; `content_type_checked` ;
    `body_only_for_mcp` ; `cache_hit_and_evict` (deuxième `GET` servi par le cache, budget de 64 Mio respecté, plus ancien
    retiré).
  - `tests/net.rs` (démon réel, faux `curl`) : `net_fetch_guard` (journal du faux `curl` : `--resolve` présent, aucun
    `-L` ; `net_log` : hôte, usage, statut, taille, **aucune** URL complète ni requête ; journal du démon sans URL) ;
    `net_settings_human_only` (connexion `Cli` → `confirmation_required` ; `Desktop` → écrit) ;
    `net_cap_needs_curl` (pas de `curl` → `HelloAck` sans `net.v1`).
  - `tests/trackers.rs` (J10e) : relancé tel quel → vert.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-fake-tracker` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-protocol -p nyris-runtime --
  --test-threads=3 guard_ http_only credentials_in all_addresses args_order net_args write_out pinned_resolve
  redirect_rechecked stream_capped content_type body_only cache_hit net_fetch_guard net_settings net_cap` → FAIL.
- [ ] **Step 3 :** implémenter (contrat, déménagement de `curl.rs`, garde, `fetch`, cache, journal, volet).
- [ ] **Step 4 :** même commande → PASS ; `tests/trackers.rs` vert ; `every_request_has_explicit_scope` (J11a1) vert ;
  clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « réseau : net::fetch sur l'appel curl gardé, garde de destination, journal ».

### Task 2 : icônes de projet — avatar GitHub ou GitLab, favicon du site, dans le sélecteur de J3d

**Files :** Create `crates/nyris-daemon/src/net/icons.rs`, `crates/nyris-runtime/src/icon_href.rs` ; Modify
`crates/nyris-app/src/sidebar/icon.rs` (`icon_hrefs`, `attr`, `href_candidates` déplacées ; boutons neufs),
`crates/nyris-runtime/src/lib.rs`, `crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de `icons.rs`,
`icon_href.rs`, `sidebar/icon.rs`, `tests/net.rs`.

**Interfaces :**
- Consumes : `net::fetch` (tâche 1), `forge::detect::{parse_remote, pick_remote, provider}` et `forge::run(ForgeCall)`
  (J5d), remotes du projet (J3), `sidebar/icon.rs::{normalize, image_icon, IconDialog}` (J3d), `human_gesture`.
- Produces :
  - `icon_href.rs` (pur, en-tête : Orca `repo-icon-source-href.ts`, `repo-icon-href-candidates.ts`, déjà crédités par
    J3d) : `pub fn icon_hrefs(html: &str) -> Vec<String>` ; `pub fn href_candidates(href: &str, page: &str) ->
    Vec<String>` ; l'app les importe d'ici (comportement inchangé : tests de J3d verts).
  - `icons.rs` : `pub(crate) const MAX_ICON: u64 = 256 * 1024;` ; `pub(crate) const IMAGE_TYPES: &[&str] =
    &["image/png", "image/jpeg", "image/webp", "image/gif", "image/x-icon", "image/vnd.microsoft.icon",
    "image/svg+xml"];` ; `pub(crate) fn avatar_url(provider: &str, host: &str, path: &str) -> Option<Url>` (pur :
    `github` sur `github.com` → `https://github.com/<propriétaire>.png` ; autre hôte GitHub → `None`) ; bras
    `net_icon_fetch` (`human_gesture` exigé, sinon `confirm::refusal`) :
    - `github_avatar` : `fetch` avec `Redirects::OnlyTo(&["avatars.githubusercontent.com"])`, `accept: IMAGE_TYPES`,
      `MAX_ICON`, cache 24 h ;
    - `gitlab_avatar` : `forge::run` `glab api --hostname <hôte> projects/<chemin encodé>` → `avatar_url` (sinon
      `namespace.avatar_url`) ; hôte de l'URL égal à l'hôte du dépôt, sinon `net_redirect_refused` ; `fetch` avec
      `Redirects::SameHost` ;
    - `favicon` : `forge::run` `gh api repos/<propriétaire>/<dépôt>` → `homepage` (vide → `not_found` « Ce dépôt
      n'indique aucun site ») ; `fetch` de la page (`accept: ["text/html"]`, 64 Kio, `Redirects::Follow`) →
      `icon_hrefs` → premier candidat qui répond une image (`MAX_ICON`), sinon `/favicon.ico` de l'origine finale ;
    - aucune image n'est décodée par le démon ; `NetIcon { image, mime, source, host }`.
  - `sidebar/icon.rs` : dans « Icône et couleur », boutons « Avatar GitHub », « Avatar GitLab » (selon le fournisseur
    du projet, J5d) et « Favicon du site », avec le texte « Nyris va contacter <hôte> » ; clic → `NetIconFetch` →
    `normalize` puis `image_icon` (J3d : formats de gpui, 256 Kio) → aperçu dans le dialogue, enregistré par le chemin
    existant (`request`) ; erreur → texte sous le bouton (« Adresse refusée », « Image trop grande », « Format non pris
    en charge ») ; ICO : décodé si la feature `ico` d'`image` est déjà active au lock (`nice -n 10 cargo tree -e
    features -i image`), sinon refus « Format non pris en charge » et le candidat suivant est essayé.
- [ ] **Step 1 : tests rouges** :
  - `icon_href.rs` : tests de J3d déplacés tels quels.
  - `icons.rs` : `avatar_url_github_only` ; `favicon_from_link_rel` (faux `curl` : page avec `<link rel="icon"
    href="/i.png">` → `/i.png` demandé) ; `favicon_ico_fallback` ; `avatar_redirect_only_to_cdn` (302 vers
    `https://evil.test/a.png` → `net_redirect_refused`) ; `gitlab_avatar_same_host`.
  - `tests/net.rs` : `icon_fetch_human_only` (connexion `Cli` → `confirmation_required`, faux `curl` jamais lancé ;
    `Desktop` → image rendue, une ligne `net_log` usage `icon`) ; `no_google_relay` (aucun argument du faux `curl` ne
    contient `google`).
  - `sidebar/icon.rs` (fenêtre headless) : `icon_buttons_by_provider` (GitHub → « Avatar GitHub » et « Favicon du
    site » ; GitLab → « Avatar GitLab ») ; `nothing_fetched_on_open` (ouvrir le dialogue → aucune requête
    `NetIconFetch`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-runtime -p nyris-app
  -- --test-threads=3 icon_href avatar_url favicon_ avatar_redirect gitlab_avatar icon_fetch_human no_google
  icon_buttons nothing_fetched` → FAIL.
- [ ] **Step 3 :** implémenter (déplacement d'abord, tests de J3d verts, puis le reste).
- [ ] **Step 4 :** → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « réseau : avatars et favicons de projet à la demande ».

### Task 3 : aperçus de liens dans le chat, à la demande

**Files :** Create `crates/nyris-daemon/src/net/preview.rs`, `crates/nyris-app/src/chat/link_preview.rs` ; Modify
`crates/nyris-app/src/chat/{rows.rs,mod.rs}`, `crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de
`preview.rs`, `link_preview.rs`, `tests/net.rs`.

**Interfaces :**
- Consumes : `net::fetch`, `icon_href::icon_hrefs` (tâche 2), liens du `TextViewState::markdown` du fil (J7a),
  `open_link` (J12b T13), `human_gesture`.
- Produces :
  - `preview.rs` (en-tête : Orca `src/main/link-preview/`) : `pub(crate) const PREVIEW_BYTES: u64 = 256 * 1024;` ;
    `pub(crate) fn parse_head(html: &str) -> PreviewParts` (pur : `og:title` sinon `<title>`, `og:description` sinon
    `meta name=description`, `og:site_name` sinon l'hôte ; **`og:image` jamais lu** ; textes sans contrôles ni
    caractères de format Unicode, coupés à 200, 500 et 100 signes) ; bras `link_preview_get` (`human_gesture` exigé ;
    URL `https` seulement, `Usage::LinkPreview`, `accept: ["text/html", "application/xhtml+xml"]`, `PREVIEW_BYTES`,
    `Redirects::Follow`, cache 24 h) ; favicon : premier `icon_hrefs` ou `/favicon.ico`, 32 Kio, échec ignoré.
  - `link_preview.rs` : `pub(crate) struct HoverTimer` (pur, horloge de l'app : `enter(link, now)`, `leave()`,
    `due(now) -> Option<Link>` à 600 ms exactement) ; carte flottante sous le lien : titre, description, nom du site,
    favicon, « Ouvrir » (`open_link`) ; menu contextuel d'un lien du fil : « Aperçu » (clic → requête immédiate) ;
    rien n'est demandé au rendu, au défilement, à la frappe d'un agent ni à la restauration d'un fil ; cache en mémoire
    par URL pendant la vie de la fenêtre ; erreur → « Aperçu indisponible ».
- [ ] **Step 1 : tests rouges** :
  - `preview.rs` : `og_tags_parsed` ; `og_image_ignored` ; `text_sanitized_and_bounded` (titre de 10 000 signes, U+202E,
    `\x1b[31m` → nettoyé et coupé) ; `http_refused` (`http://a.test` → `net_address_refused`).
  - `link_preview.rs` : `hover_600ms_exactly` (599 ms → rien ; 600 ms → un lien) ; `leave_cancels`.
  - `tests/net.rs` + fenêtre headless de l'app (faux démon qui compte les requêtes) : `link_preview_not_automatic`
    (message d'agent avec `https://x.test/?d=secret` rendu, défilé, fil restauré → zéro `LinkPreviewGet`, zéro appel au
    faux `curl` ; survol 600 ms → une requête ; « Aperçu » → une requête) ; `preview_human_only` (connexion `Cli` →
    `confirmation_required`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 og_tags og_image text_sanitized http_refused hover_600 leave_cancels link_preview_not preview_human`
  → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « chat : aperçus de liens au survol de 600 ms ou au clic, jamais seuls ».

### Task 4 : schémas JSON — `jsonschema` sans fonctionnalités par défaut, `$schema`, SchemaStore, diagnostics

**Files :** Create `crates/nyris-daemon/src/schemas.rs`, `crates/nyris-runtime/src/json_pointer.rs` ; Modify
`crates/nyris-daemon/Cargo.toml`, `crates/nyris-daemon/src/{lib.rs,server.rs}`, `crates/nyris-runtime/src/lib.rs`,
`crates/nyris-app/src/editor/mod.rs` (J9b) ; Test : `#[cfg(test)]` de `schemas.rs`, `json_pointer.rs`,
`editor/mod.rs`, `tests/net.rs`.

**Interfaces :**
- Consumes : `net::fetch` (tâche 1), `files::guard::{root_of, resolve, open_regular}` (J9a), `globset` (J9a),
  réglage `net.schemastore`, `diagnostics_mut` (J9b).
- Produces :
  - `Cargo.toml` du démon : `jsonschema = { version = "=0.67.0", default-features = false }` ; **contrôle** :
    `nice -n 10 cargo tree -p nyris-daemon -e normal --prefix none --format '{p} {l}' | sort -u` → `jsonschema` MIT,
    aucune ligne `reqwest`, `rustls`, `aws-lc-rs`, `hyper` (sinon la tâche s'arrête) ; API de la version épinglée (option
    de ressources préchargées et `Retrieve` personnalisé) relevée dans sa documentation au Step 0.
  - `schemas.rs` : `pub(crate) const SCHEMA_HOSTS: &[&str] = &["json.schemastore.org", "www.schemastore.org"];` ;
    `pub(crate) const CATALOG_URL: &str = "https://www.schemastore.org/api/json/catalog.json";` ; `pub(crate) const
    MAX_TEXT: usize = 2 << 20; pub(crate) const MAX_SCHEMA: u64 = 4 << 20; pub(crate) const SCHEMA_TTL: Duration = 7
    jours;` ;
    - `pub(crate) enum SchemaRef { File(PathBuf), Url(Url) }` ; `pub(crate) fn schema_ref(root: &Path, path: &Path,
      doc: &Value, catalog: Option<&Catalog>, schemastore: bool) -> Result<Option<SchemaRef>, String>` (pur : `$schema`
      chaîne → chemin relatif ou absolu résolu par la garde de J9 dans l'espace (lien qui sort → `Err`) ; URL `https`
      dont l'hôte est dans `SCHEMA_HOSTS` → `Url` (et `schemastore` vrai) ; autre URL → `Err("hôte non permis")` ;
      sans `$schema` : `fileMatch` du catalogue sur le chemin relatif (motifs `globset`) ; URL de catalogue hors
      `SCHEMA_HOSTS` → ignorée) ;
    - `pub(crate) fn refs_of(schema: &Value) -> Vec<String>` (pur : chaque `$ref` absolu, sans fragment) ;
      `pub(crate) async fn load(state, root, r: SchemaRef) -> Result<Loaded, String>` : document racine, puis chaque
      `$ref` en largeur (64 documents au plus) : même hôte que la racine pour une URL, fichier de l'espace pour un
      fichier ; tout autre `$ref` (autre hôte, `file:` hors espace, `http:`) → `Err("$ref refusé : <hôte>")` ; les
      documents chargés deviennent les ressources du validateur, avec un `Retrieve` qui **refuse tout** ce qui n'a pas
      été préchargé (le crate ne sort jamais) ;
    - `strip_jsonc(text) -> String` (pur : commentaires et virgules finales remplacés par des espaces, même longueur) ;
    - bras `schema_diagnostics` : texte ≤ `MAX_TEXT` ; fichiers `.json` et `.jsonc` seulement ; JSON illisible → résultat
      vide (J9b le signale déjà) ; erreurs de validation → `SchemaDiagnostic { pointer: instance_path, message }`
      (200 au plus) ; refus → `refused` (« Schéma refusé : … ») ; `Usage::Schema`, `Redirects::SameHost`, cache 7 jours.
  - `json_pointer.rs` (pur) : `pub fn span(text: &str, pointer: &str) -> Option<Range<usize>>` (petit lecteur JSON sur
    le texte, échappements `~0` et `~1`, clé → plage de la valeur ; JSONC accepté).
  - `editor/mod.rs` : fichier JSON ou JSONC ouvert, et 500 ms après la dernière frappe → `SchemaDiagnostics` ; résultat →
    `diagnostics_mut` (avertissements « Schéma : <message> » à la plage de `span`, sinon ligne 1) ; `refused` → un
    diagnostic en ligne 1 ; capacité `net.v1` absente → rien.
- [ ] **Step 0 :** relever dans la documentation de `jsonschema` 0.67.0 (Context7 ou docs.rs) l'option de ressources
  préchargées et le trait de récupération ; si l'API diffère, la tâche garde la règle (aucune sortie du crate) et note
  le nom réel au rapport.
- [ ] **Step 1 : tests rouges** :
  - `schemas.rs` : `schema_hosts_closed` (`$schema` `https://attaquant.test/s.json` → refus ; `http://json.schemastore.org`
    → refus ; `https://json.schemastore.org/package.json` → `Url`) ; `catalog_file_match` (`package.json`,
    `.github/workflows/ci.yml` non JSON ignoré, `tsconfig.json`) ; `catalog_foreign_url_ignored` ;
    `ref_outside_refused` (`$ref` autre hôte, `file:///etc/passwd`, `../../x.json` qui sort de l'espace → refus) ;
    `retriever_never_fetches` (schéma avec un `$ref` non préchargé → erreur de résolution, aucun appel au faux `curl`) ;
    `jsonc_stripped_same_length` ; `diagnostics_capped_200`.
  - `json_pointer.rs` : `span_of_nested_key` (`/a/0/b`, `~1`, `~0`, JSONC).
  - `tests/net.rs` (faux `curl` qui sert un catalogue et un schéma) : `schema_cached_7_days` (horloge simulée : un seul
    appel en 7 jours, un second après) ; `schemastore_off` (réglage coupé → aucun appel, `$schema` local seulement) ;
    `no_http_client_in_tree` (le contrôle `cargo tree` ci-dessus en test de script : aucune ligne interdite).
  - `editor/mod.rs` : `schema_diagnostic_mapped` (faux démon : pointeur `/name` → plage de la valeur de `name`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-runtime -p nyris-app
  -- --test-threads=3 schema_ catalog_ ref_outside retriever_never jsonc_stripped diagnostics_capped span_of
  schemastore_off no_http_client` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; contrôle `cargo tree` ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « éditeur : schémas JSON par SchemaStore, $ref résolus par Nyris ».

### Task 5 : skills servies par MCP — stdio, HTTP et SSE, vérifications, page Skills, installation

**Files :** Create `crates/nyris-daemon/src/mcp/skills.rs` ; Modify `crates/nyris-daemon/src/{mcp/mod.rs,
skills/source.rs,skills/plan.rs,server.rs}`, `crates/nyris-cli/src/skills.rs` (J8c), `crates/nyris-cli/guides/
nyris-cli/skills.md`, `crates/nyris-app/src/skills/{page.rs,install_dialog.rs}` ; Test : `#[cfg(test)]` de
`skills.rs`, `source.rs`, `crates/nyris-daemon/tests/mcp_skills.rs` (neuf), `crates/nyris-cli/tests/skills.rs`.

**Interfaces :**
- Consumes : `mcp::check::{route, Route, RepoGate, repo_admitted, expand, MCP_PROTOCOL_VERSION}`, `Peer::start(…,
  Dialect::JsonRpc)`, `Mcp::list` (J8d) ; `net::fetch` (tâche 1 : `body`, `headers`, `token`, `Target::
  LoopbackDeclared`) ; plan, empreinte et `--approve` de J8c (`skills::plan`, `approve_plan`) ; `frontmatter.rs`
  (J8c, `yaml-rust2`) ; `human_gesture`.
- Produces (`mcp/skills.rs`, en-tête : Orca `src/main/mcp-skills/*`) :
  - `pub(crate) const EXTENSION: &str = "io.modelcontextprotocol/skills";` ; bornes : `MAX_NAME = 64`,
    `MAX_DESCRIPTION = 1024`, `MAX_URI = 2048`, `MAX_RESOURCES = 512`, `MAX_SKILL_MD = 256 * 1024`, `MAX_RESOURCE = 16 <<
    20`, `MAX_FRONTMATTER = 32 * 1024` ; empreinte `^sha256:[0-9a-f]{64}$` ;
  - `pub(crate) fn declares_skills(init: &Value) -> bool` (pur : `capabilities.resources` et
    `capabilities.extensions[EXTENSION]` présents) ; `pub(crate) fn entry_of(v: &Value) -> Option<Entry>` (pur, règles
    d'Orca : URI sans blanc ni contrôle ni `<>`, se terminant par `<nom>/SKILL.md` ; nom `^[A-Za-z0-9][A-Za-z0-9._-]*$`
    égal au dossier parent ; ressources `dynamic` ou 1 à 512, chacune sous la racine de la skill (aucun segment vide,
    `.` ou `..`, aussi après décodage `%`), `SKILL.md` parmi elles) ; `pub(crate) fn verify_skill_md(e: &Entry, bytes:
    &[u8]) -> Result<String, String>` (≤ 256 Kio ; taille et empreinte égales à la liste si non `dynamic` ; frontmatter
    lu par `frontmatter.rs`, nom et description égaux à l'entrée) ;
  - transports : `stdio` (route `Stdio` de J8d seulement ; serveur de dépôt non admis → état `untrusted`) ; HTTP :
    `net::fetch` `POST` JSON-RPC, `Accept: application/json, text/event-stream`, `Mcp-Session-Id` repris de la réponse
    d'`initialize`, en-tête d'autorisation par référence de variable (`token`, jamais la valeur) ; serveur déclaré en
    `http://127.0.0.1` ou `http://localhost` → `Target::LoopbackDeclared`, sinon `Public` ; réponse SSE lue jusqu'à
    l'objet JSON-RPC dont l'`id` est attendu, dans le délai de 10 s ; séquence `initialize` →
    `notifications/initialized` → `skills/list` (`cursor`, 10 pages au plus) ;
  - `pub(crate) struct McpSkillsCache` (mémoire + `daemon_settings` `mcp.skills.cache`) ; bras `mcp_skill_list`
    (cache seulement, **aucun lancement**) ; bras `mcp_skill_refresh` (`human_gesture` exigé ; `server` vide = tous les
    serveurs de l'espace) → `McpSkills` ;
  - `skills/source.rs` : `SkillSource { kind: "mcp", location: <serveur>, reference: <nom> }` → la source lit
    `SKILL.md` par `resources/read` (`verify_skill_md`) et chaque ressource listée (taille et empreinte vérifiées ;
    `dynamic` → `SKILL.md` seul et avertissement « ressources dynamiques non copiées ») dans le dossier de travail du
    plan ; puis le plan, l'empreinte et `--approve` de J8c tels quels (un serveur ne lance rien sans le geste) ;
  - CLI : `nyris skills install --mcp <serveur>/<nom>` (groupe exclusif de J8c avec `--from`, `--git`,
    `--git-local`) ; sortie 3 sans `--approve` ; guide `skills.md` complété ;
  - app : page Skills, section « Servies par MCP » (serveur, état, nom, description, « Installer… » → dialogue de plan
    de J8c ; bouton « Interroger les serveurs » → `McpSkillRefresh`) ; texte « Les serveurs stdio ne démarrent que sur
    ce bouton ».
- [ ] **Step 1 : tests rouges** :
  - `skills.rs` : `mcp_skill_entries_bounded` (nom de 65, description de 1 025, 513 ressources, URI avec `%2e%2e`,
    ressource hors racine, nom ≠ dossier, frontmatter de 33 Kio → `None` ; entrée d'Orca valide → `Some`) ;
    `skill_md_digest_mismatch` (taille ou empreinte différente → `Err`, frontmatter différent → `Err`) ;
    `declares_skills_needs_both` ; `sse_until_response_or_timeout` (flux SSE avec deux événements avant la réponse
    attendue → rendue ; flux sans elle → délai 10 s, horloge simulée).
  - `tests/mcp_skills.rs` (faux serveur MCP stdio `fake-mcp-server.sh` de J8d étendu de `skills/list` et
    `resources/read` ; faux `curl` pour HTTP) : `list_never_launches` (`mcp_skill_list` → aucun `mcp-started`) ;
    `refresh_human_only` (connexion `Cli` → `confirmation_required`, aucun lancement) ; `repo_server_untrusted`
    (serveur de dépôt non admis → état `untrusted`, non lancé) ; `http_auth_by_reference` (faux `curl` : `--variable`
    et `--expand-header`, la valeur absente de `argv`) ; `loopback_declared_only` (`http://127.0.0.1:9000` déclaré →
    joint ; `http://192.168.1.4` → `net_address_refused`) ; `install_through_plan` (installation → plan, sortie 3 sans
    `--approve`, puis copie vérifiée).
  - `crates/nyris-cli/tests/skills.rs` : `install_mcp_needs_approve`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -p nyris-app --
  --test-threads=3 mcp_skill skill_md declares_skills sse_until list_never refresh_human repo_server http_auth
  loopback_declared install_through install_mcp` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « skills : skills servies par MCP, vérifiées, installées par le plan ».

### Task 6 : bout en bout, notices, `features.md`

**Files :** Modify `crates/nyris-daemon/tests/net.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - `tests/net.rs` : `net_end_to_end` (démon réel, faux `curl` : icône GitHub depuis l'app de test, aperçu au survol,
    schéma de `package.json`, skills d'un serveur MCP HTTP ; le volet Réseau liste quatre usages, aucun avec une URL
    complète) ;
  - notices, section Orca : « extension `io.modelcontextprotocol/skills`, bornes des entrées et empreintes ; forme des
    aperçus de liens » ; ligne `jsonschema` (MIT) ;
  - `features.md` : table ci-dessous.
- [ ] **Step 1 :** test rouge (`net_end_to_end`).
- [ ] **Step 2 :** notices, `features.md`.
- [ ] **Step 3 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p
  nyris-fake-chrome -p nyris-fake-tracker`, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace --
  --test-threads=3`, clippy du workspace, clippy Windows du démon, `cargo fmt --all --check` → verts.
- [ ] **Step 4 :** commit « J12h : bout en bout, notices, features.md ».

## `docs/features.md` : lignes de J12h

| Ligne | Après J12h | Tâche |
|---|---|---|
| 155 icônes de projet | `[x]` « favicon distant et avatar GitHub ou GitLab à la demande, par l'appel curl gardé, jamais le relais de Google (J12h) » | 2 |
| 376 aperçus de liens | `[x]` « au survol de 600 ms ou au clic, jamais automatiques, garde de destination (J12h) » | 3 |
| 431 skills servies par MCP | `[x]` « stdio sur demande, HTTP et SSE par `net::fetch`, bornes d'Orca, installation par le plan (J12h) » | 5 |
| 506 éditeur | note « schémas JSON par SchemaStore et `$schema`, `$ref` résolus par Nyris (J12h) » | 4 |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| `net::fetch` avec `Usage::Plugin(clé)`, hôte égal au `net:<hôte>` accordé, `Redirects::None` | J12g T3 |
| Validation des réglages de plugin par `jsonschema` si un plugin dépasse les types simples | J12g (ponytail noté là-bas) |
| Diagnostic `curl` manquant ou ancien dans `nyris doctor` (ligne `curl` de J11k) | rien : J11k la lit déjà |

## Self-review

- **Couverture** : §5.13 → 1 (garde, cache, journal, page), 2 (icônes), 3 (aperçus), 4 (schémas), 5 (skills MCP) ;
  §3 `jsonschema` sans défauts → 4 ; §5.22 codes → 1 ; §5.23 `net_log` → 1 ; §5.24 → 1 ; §6 : garde de destination
  (chaque plage, redirection, épinglage, `--resolve`), `net_fetch_guard`, `link_preview_not_automatic`, entrées de
  skills → 1, 3, 5. §7 J12h : six tâches, une pour une. Écarts J5 §5.15 et J10 §5.15 → 1, 2.
- **Types** : `FetchReq`, `Fetched`, `Usage`, `Redirects`, `Target`, `fetch` (1) repris par 2–5 et J12g ;
  `CurlCall`, `run` (1) repris par `trackers` ; `icon_hrefs` (2) repris par 3 ; `SchemaRef`, `span` (4) ;
  `entry_of`, `verify_skill_md` (5).
- **Numéros** : 464–470, 221–225, 91 ; messages neufs dans `// J12h` d'`extend.proto`, champs 1–19.
- **Review Focus** : cinq lignes, chacune avec son test dans la tâche propriétaire.
- **Proportion** : listes fermées de la spec et d'Orca, signatures, tests.
