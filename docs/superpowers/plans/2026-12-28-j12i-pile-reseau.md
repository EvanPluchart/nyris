# J12i — Pile réseau : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12 compte quinze plans, dans l'ordre de R55 : **J12a → (J12b ∥ J12c) → (J12d ∥ J12e) → (J12f ∥
J12i) → (J12g ∥ J12h) → J12j → (J12k ∥ J12l) → J12m → (J12n ∥ J12o)**, 158 tâches (spec §7). **J12i** (ce plan,
**7 tâches**, R58 : « J12i à 7 (skills servies par MCP sur SSE à part) », capacité `net.v1`) tourne **en parallèle de
J12f** (`2026-12-28-j12f-apercu-visionneuses.md`), un agent lourd chacun. Il part de `main` **après la fusion de J12d et
J12e** (donc de J12a, J12b, J12c) et de ses amonts : J10 (appel `curl` gardé de J10e, `net/curl.rs`), J8d
(serveurs MCP connus, `mcp::check`), J8c (skills, plan, `--approve`), J5d (`forge::detect`, `gh`, `glab`), J3d
(sélecteur d'icône), J7a (fil du chat), J9b (éditeur, diagnostics). La colonne « Dépend de » du §7 dit **J12a, J10,
J8d**. J12h, qui part après J12i, prend sa permission `net:<hôte>` sur `net::fetch`.

**État amont à la date du plan (2026-12-28)** : `main` est à `788e0d1` + la spec J12 ; **J0 à J5 sont fusionnés** ;
**J6a est poussé sur `origin/j6a` sans être fusionné** ; **J6b à J11 ne sont pas fusionnés** (seuls leurs plans du
2026-12-24 existent ; J10 est réécrit en parallèle de la spec J12, qui ne s'appuie que sur « l'appel `curl` gardé » de
sa version du 2026-12-24) ; **aucun plan J12 n'est fusionné** ; le plan J12a est en cours d'écriture
(`daemon::spawn::isolated`, `access::Resolver` et la table d'accès y sont nommés ; `range_of` vient de la spec) ; J12b à
J12e ne sont pas écrits. **La tâche 1 relève les noms réels** (Step 0) et corrige ce plan avant tout le reste.

**Portées (réconciliation du 2026-12-28, spec §11.1).** Chaque tâche de ce plan qui ajoute une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J12I`) : lecture → `Read`, carte ou geste
humain → `HumanGesture`, reste → `LocalOnly` (J12m ouvre ensuite `Control` et `ControlHuman`) ; test : la ligne de
`scope_rule_exhaustive` (J11a2). Pas d'option `(nyris.scope)`.

**Goal :** `net::fetch` est la sortie réseau à garde de destination du démon (les appels à hôte fixe de J10e, J11d et
J13a passent par `net::curl::call`, J14a étend `fetch`) ; elle sert, à la demande de
l'humain, les icônes de projet (avatar, favicon) et les aperçus de liens du chat, puis les schémas JSON de l'éditeur
et les skills servies par MCP, sans jamais joindre une adresse interne ni suivre une redirection non revérifiée ;
Réglages > Réseau montre chaque appel (spec §7, « Livré par plan », J12i).

**Architecture :**
- **Protocole** : `proto/nyris/v1/net.proto` (neuf, section `// J12i (net.v1)`), importé par `daemon.proto` ; `Request`
  344 `net_request`, 345 `net_log_list` ; `Response` 167 `net_result`. Capacité `net.v1` (`CAP_NET`), annoncée
  seulement si `curl` ≥ `net::curl::MIN_VERSION` de J10e (7.76) est trouvé.
- **Démon** (`crates/nyris-daemon/src/`) : module `net/` **posé par J10e** (`net/{mod.rs,curl.rs}`, `net::curl::call`),
  étendu ici : `mod.rs` (Modify : `fetch`, `FetchReq`, `Usage`), `guard.rs` (neuf ; garde de destination, pure),
  `curl.rs` (Modify : `CurlArgs`, `fetch_args`, `run` pour `net::fetch`, à côté de `call` de J10e, sans y toucher), `cache.rs`, `log.rs`, `icons.rs`, `preview.rs` (aperçus de liens), `sse.rs` ; `schemas.rs` ;
  `mcp/skills.rs` (J8d) ; touchés : `server.rs`, `lib.rs`, `Cargo.toml` (`jsonschema`), `skills/{source.rs,plan.rs}`
  (J8c : source `mcp`).
- **Runtime** (pur) : `crates/nyris-runtime/src/{icon_href.rs,json_pointer.rs}` ; `icon_href.rs` reçoit `icon_hrefs`
  et `href_candidates`, **déplacées** depuis `crates/nyris-app/src/sidebar/icon.rs` (J3d, fonctions privées du fichier
  aujourd'hui) pour que le démon et l'app partagent la lecture de `<link rel="icon">`.
- **App** : `crates/nyris-app/src/settings_window/network.rs` (neuf, Réglages > Réseau),
  `crates/nyris-app/src/chat/link_preview.rs` (neuf) ; touchés : `sidebar/icon.rs` (J3d), `chat/rows.rs` (J7a), module
  de l'éditeur de J9b (diagnostics), page Skills de J8c, `settings_window/mod.rs`.
- **CLI** : `crates/nyris-cli/src/skills.rs` (J8c) gagne `install --mcp <serveur>/<nom>`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6 / protox, rusqlite 0.44, `serde_json` 1, `url` 2.5.9 (direct
dans le démon depuis J12a), `sha2` 0.11, `yaml-rust2` 0.13 (déjà au démon, frontmatter de J8c), `image` 0.25.10 (app,
déjà là), gpui `=0.3.0`, gpui-kit `1.0.0`, commande système `curl` ≥ `net::curl::MIN_VERSION` de J10e (7.76). **Crate neuf, nommé par la spec §3** :
`jsonschema` (MIT) **avec `default-features = false`** dans le démon ; version arrêtée au Step 0 de la tâche 5
(dernière publiée, épinglée par `=`) ; contrôle : `nice -n 10 cargo tree -p nyris-daemon -e normal --prefix none
--format '{p} {l}' | sort -u` → `jsonschema` MIT, **aucune** ligne `reqwest`, `hyper`, `rustls`, `native-tls`,
`aws-lc-rs`, `ureq` (sinon la tâche s'arrête). « Aucun client HTTP (§5.16) ».

**Spec :** `docs/superpowers/specs/2026-12-28-j12-navigateur-emulateur-computer-use-design.md`. Sections utilisées : §1 ;
§2 objectif 9, anti-objectifs (« une requête réseau faite automatiquement vers une URL écrite par un agent » ; « un
accès réseau du démon hors de l'appel gardé ; une adresse privée, de boucle ou de métadonnées atteinte par un aperçu de
lien, un favicon ou un schéma ») ; §3 (`jsonschema` sans fonctionnalités par défaut, aucun client HTTP, secrets) ; §4
« Pile réseau » (R11) ; §5.2 (`daemon::spawn::isolated`) ; §5.4 (`range_of`, adresses IPv4 embarquées) ; **§5.16 en
entier** (R41) ; §5.25 (codes `net_*`) ; §5.26 (`net_log`) ; §5.27 (`net.proto`) ; §5.28 (Atelier) ; §5.29
(« `net::fetch` d'un aperçu de lien (réseau sain) ≤ 1,5 s, abandon à 10 s ») ; §5.31 (« Réseau ») ; §6 (« garde de
destination de `net::fetch` », `net_address_refused_after_redirect`) ; §7 (R58) ; §8. Rulings : R11, R40, R41, R55,
R58 (cités, jamais rouverts). Plans amont cités : `2026-12-28-j10e-linear-jira.md` (`net::curl::{locate,
parse_version, MIN_VERSION, env}`, `vault::curl_stdin::{Auth, config}` (secret écrit dans la configuration lue sur stdin par `-K -`), `RLIMIT_CORE`, faux `curl`
`nyris-fake-tracker`), `2026-12-24-j8d-mcp.md` (`mcp::check::{route, Route, RepoGate, repo_admitted, expand}`,
`Mcp::list`), `2026-12-24-j8c-skills-rail.md` (`SkillSource`, plan, empreinte, `--approve`, page Skills,
`frontmatter.rs`), `2026-12-24-j5d-hebergeurs.md` (`forge::detect`, `forge::run`), `2026-12-24-j7a-socle-chat.md`
(`chat/rows.rs`, liens du Markdown), `2026-12-24-j9b-editeur.md` (`diagnostics_mut`), `2026-12-24-j10a-socle-
orchestration.md` (`confirm::human_gesture`), `2026-12-28-j12a-moteur-profils.md` (`spawn::isolated`, table d'accès,
`access::Resolver`), plan J12b (non écrit : `browser_route::open_url`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone en lecture à
`/tmp/claude-0/-home-user-nyris/a3ca6a01-e9ac-5074-9852-d2480c117466/scratchpad/orca` (au moment de la rédaction) :
- `src/main/mcp-skills/{mcp-skill-entries.ts,mcp-skills-listing.ts,mcp-skills-client.ts,mcp-skills-sse.ts}`
  (extension `io.modelcontextprotocol/skills`, `skills/list` et `resources/read`, bornes : nom 64, description 1 024,
  URI 2 048, 512 ressources, `SKILL.md` 256 Kio, frontmatter 32 Kio, skill 16 Mio, empreintes `sha256:` ; réponse SSE
  lue jusqu'à la réponse JSON-RPC attendue) ;
- `src/main/link-preview/{link-preview.ts,link-preview-page-metadata.ts,link-preview-page-fetch.ts,
  link-preview-address-guard.ts}` (forme de l'aperçu, titre 200, description 400, nom de site 200 caractères, types de
  page `text/html` et `application/xhtml+xml`, noms en `.localhost`, `.internal`, `.local` refusés) ;
- `src/main/media/{repo-icon-source-href.ts,repo-icon-href-candidates.ts}` (lecture de `<link rel="icon">`, déjà
  créditée par J3d).
Formes et valeurs, aucun code recopié. Chaque fichier qui reprend une forme le dit en tête ; notices en tâche 7. Aucun
code GPL lu.

**Écarts du plan avec la spec** (justifiés ; à reprendre par le coordinateur dans la spec s'il les accepte) :
1. **Aucun mandataire.** `net::fetch` passe `--noproxy '*'` et ne transmet aucune variable `*_proxy` : derrière un
   mandataire, `--resolve` n'épingle rien (le mandataire résout lui-même) et la garde de destination tomberait. Les
   suivis de tickets de J10e (jeton, hôte fixe) gardent leurs variables de mandataire ; ils ne passent pas par
   `net::fetch`.
2. **Briques de J10e partagées, pas de déménagement** : la spec dit « au-dessus de l'appel `curl` gardé de J10 ».
   `net::fetch` reprend `locate`, `parse_version`, `MIN_VERSION` de `net/curl.rs` et `Auth` de `vault/curl_stdin.rs` (J10e) ;
   ses propres arguments (épinglage, `-N`, bornes) sont ajoutés au même `net/curl.rs` et le processus
   passe par `daemon::spawn::isolated` (J12a, §5.2 : « J10 peut y ranger son appel `curl` »).
3. **Variantes propres à `net.proto`** : `NetRequest.op` gagne `settings` (interrupteur de SchemaStore, §5.16
   « réglage pour couper SchemaStore ») à côté des quatre de la spec ; `mcp_skill_list` porte `refresh` (interroger
   les serveurs : geste humain) au lieu d'une requête de plus.
4. **R58 et la dernière tâche** : la lecture SSE a sa tâche (6) ; le bout en bout, les notices et `features.md` sont en
   tâche 7.
5. **Valeurs du plan** que la spec ne fixe pas : titre 200, description 400, nom de site 200 caractères (Orca) ; favicon
   d'aperçu 32 Kio ; `net_log` gardé à **2 000** lignes (§5.26 ; le plan J12a ne le borne pas) ; schéma 4 Mio, texte
   validé 2 Mio, 64 documents par schéma, 200 diagnostics.

## Numéros de J12i (table du §7, ligne de J12i recopiée telle quelle)

| Plan | Sujet | Tâches | Dépend de | Capacité |
|---|---|---|---|---|
| J12i | Pile réseau | 7 | J12a, J10, J8d | `net.v1` |

| Ressource | J12i |
|---|---|
| `Request` | 344–345 |
| `Response` | 167 |
| `Event` | — |
| `AppCommand` | — |
| `ProjectSettings` / `Set` | — |
| `Status` | — |
| `Error` | — |
| Migration | — |

Noms : `Request` 344 `net_request`, 345 `net_log_list` ; `Response` 167 `net_result`. `net.proto` (J12i) :
« `NetRequest { oneof op { link_preview, project_icon, schema_diagnostics, mcp_skill_list } }` → `NetResult`,
`NetLogList` ».

**Variantes imbriquées** : aucune plage de la table n'est à J12i. Table lue et écrite (créée par `0017_browser.sql` de
J12a, aucune migration ici) : `net_log`.

Réserve du jalon, prise seulement par un amendement de la table : `Request` 339 et 355–359, `AppCommand` 37,
`ProjectSettings` 45–52, `ProjectSettingsSet` 34–41, `Status` 34–41, `Error` 27–35.

**Règles de la table** (spec §7) : une case vide n'ajoute rien ; un plan qui manque de place s'arrête et le signale,
sans déborder ; si un plan amont a pris un numéro à sa fusion, la tâche 1 du plan qui le découvre renumérote dans son
bloc et met à jour cette table avant tout le reste, dans la spec et dans son plan. S'y ajoutent (R1, §5.27) : section
commentée `// J12i (net.v1)` ; imports de `daemon.proto` par ordre alphabétique ; variantes d'un message créé par un
plan au plan seul ; règles de `link::scope::rule` (J11a2, bloc `// J12x` de `scope.rs`) : `net_log_list` → `Read`, `net_request` →
`LocalOnly`.

**Codes d'erreur de J12i** (§5.25, sortie 1) : `net_address_refused` (« adresse refusée : <raison> »),
`net_too_large`, `net_failed`, `net_redirect_refused`. Réutilisés : `curl_missing`, `curl_too_old` (J10e),
`confirmation_required` (3, J8a), `invalid_argument`, `not_found`, `outside_workspace` (J9a), `capability_missing`.

## Lignes de docs/features.md

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 155 icônes de dépôt : favicon, avatar GitHub | tâche 3 ; détection côté hôte distant : J11 | T7 complète la note : « favicon distant et avatar GitHub ou GitLab à la demande, par `net::fetch`, jamais le relais de Google (J12i) » ; `[x]` si la part J11 est livrée, sinon reste `[~]` |
| 376 aperçus de liens (garde SSRF) | tâche 4 (R41) | T7 `[x]` « au survol de 600 ms ou au clic « Aperçu », jamais automatiques, garde de destination épinglée (J12i) » |
| 431 skills servies par MCP | tâches 6, 7 | T7 `[x]` « stdio sur demande de l'humain, HTTP et SSE par `net::fetch`, bornes d'Orca, installation par le plan de J8c (J12i) » |
| 506 éditeur : schémas JSON | tâche 5 ; Vim, minimap : J14 (report de J9) | T7 complète la note : « schémas JSON par `$schema` et SchemaStore, `$ref` résolus par Nyris (J12i) » ; reste `[~]` |

J12i n'écrit **aucune ligne de report** (§8 n'en nomme aucune pour J12i).

## Carte du parallélisme

Ordre : **1 → 2 → (voie A : 3 → 4 ∥ voie B : 5) → 6 → 7.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2 | `proto/nyris/v1/{net.proto,daemon.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{net/{mod.rs,guard.rs,curl.rs,cache.rs,log.rs},server.rs,lib.rs}`, `crates/nyris-daemon/tests/net.rs`, `crates/nyris-cli/src/output.rs`, `crates/nyris-app/src/settings_window/{network.rs,mod.rs}` |
| 2 | **A** (icônes, aperçus) | 3, 4 | `crates/nyris-runtime/src/{icon_href.rs,lib.rs}`, `crates/nyris-daemon/src/{net/icons.rs,net/preview.rs,server.rs}`, `crates/nyris-app/src/{sidebar/icon.rs,chat/link_preview.rs,chat/rows.rs}` |
| 2 | **B** (schémas) | 5 | `crates/nyris-daemon/{Cargo.toml,src/schemas.rs}`, `crates/nyris-runtime/src/json_pointer.rs`, module de l'éditeur de J9b |
| 3 | seule | 6 | `crates/nyris-daemon/src/{mcp/skills.rs,net/sse.rs,skills/source.rs,skills/plan.rs,server.rs}`, `crates/nyris-cli/src/skills.rs`, page Skills de J8c, `crates/nyris-daemon/tests/mcp_skills.rs` |
| 4 | seule | 7 | `crates/nyris-daemon/tests/net.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- **Deux agents lourds au plus** (A et B). `server.rs` est touché par A (bras des icônes et des aperçus) et B (bras des
  schémas) : chacun ajoute sa variante dans l'aiguillage de `net/mod.rs`, le second fusionné garde les deux.
  `crates/nyris-runtime/src/lib.rs` : A (`icon_href`) et B (`json_pointer`), deux lignes `mod`. En série, l'ordre 1 à 7
  vaut tel quel.
- **Plan parallèle J12f** : fichiers communs, le second fusionné garde les lignes des deux (règle de J6, §7) :
  `proto/nyris/v1/daemon.proto` (imports `net.proto` et `preview.proto`, bras 340–341 et 344–345, réponses 164 et 167),
  `crates/nyris-protocol/{src/lib.rs,build.rs}`, `crates/nyris-runtime/src/{client.rs,lib.rs}`,
  `crates/nyris-daemon/src/{server.rs,lib.rs}`, `crates/nyris-app/src/settings_window/mod.rs` (volet « Réseau »),
  `Cargo.toml` et `Cargo.lock` (`jsonschema` ; crates d'aperçu de J12f), `THIRD_PARTY_NOTICES.md`, `docs/features.md`.

**Fichiers que J12i crée :**
- protocole : `proto/nyris/v1/net.proto` ;
- démon : `crates/nyris-daemon/src/net/{mod.rs,guard.rs,curl.rs,cache.rs,log.rs,icons.rs,preview.rs,sse.rs}`,
  `crates/nyris-daemon/src/{schemas.rs,mcp/skills.rs}`, `crates/nyris-daemon/tests/{net.rs,mcp_skills.rs}` ;
- runtime : `crates/nyris-runtime/src/{icon_href.rs,json_pointer.rs}` ;
- app : `crates/nyris-app/src/{settings_window/network.rs,chat/link_preview.rs}`.

## Global Constraints

Repris de la spec, mot pour mot entre guillemets pour ce qui touche J12i ; les contraintes de J12a valent toutes.

**Protocole** : numéros de la table ci-dessus ; « **Protocole additif**, derrière une capacité » ; sans `net.v1`, l'app
masque les boutons d'icône distante, les aperçus, les diagnostics de schéma et la section « Servies par MCP », et la CLI
refuse `skills install --mcp` avec la phrase de J8a. `mutates()` vrai pour `net_request` en `settings`. Messages du
démon en anglais ; textes d'interface en français.

**`net::fetch` (§5.16)**
- *(Citation de la spec avant réconciliation ; R11 corrigé : `net::fetch` est la sortie à garde de destination, les
  appels à hôte fixe restent sur `net::curl::call`, un jeton passe par l'`Auth` de J10e sur stdin.)*
  « **`net::fetch`** (`daemon::net`), seule fonction du démon qui sort sur le réseau hors de J10 et J11 : l'appel
  `curl` gardé de J10 (`-q` en premier, `--proto =https` — `=http` pour la seule exception locale, hôte `127.0.0.1` ou
  `localhost` —, `-N` pour une réponse SSE, aucune redirection par `curl`, environnement réduit), **sans jeton**, plus
  une **garde de destination** : le démon résout le nom et refuse boucle, privé, lien local, métadonnées,
  multidiffusion, non routable (`net_address_refused`), puis `curl --resolve <hôte>:<port>:<adresse>` épingle l'adresse
  vérifiée ; redirections suivies par le démon, 3 au plus, revérifiées (`net_redirect_refused`) ; `GET`, et `POST` pour
  les serveurs MCP seulement ; `--max-filesize` par usage et coupure de la lecture de stdout à la même borne (une
  réponse sans longueur annoncée n'est pas toujours arrêtée par `curl`), `--max-time 10` ; cache
  `<NYRIS_HOME>/cache/net/` (24 h, 64 Mio) ; journal (hôte, usage, statut, taille ; jamais l'URL complète) dans
  Réglages > Réseau (`net_log`). »
- R11 : « une seule fonction `net::fetch` du démon, au-dessus de l'appel `curl` gardé de J10, sans jeton, plus une
  garde de destination ; aucun crate HTTP ».
- « Les IPv4 embarquées dans une IPv6 (`::ffff:a.b.c.d`, NAT64 `64:ff9b::/96`) sont ramenées à leur IPv4 avant la table
  (`range_of`). »
- Icônes : « avatar GitHub (`https://github.com/<propriétaire>.png`, redirection seulement vers
  `avatars.githubusercontent.com`) ou GitLab (`avatar_url` de `glab api`), favicon du site du projet ; 256 Kio, décodé
  par `image` ; jamais le relais de Google ; à la demande de l'humain dans le sélecteur d'icône de J3d ».
- R41 : « jamais automatiques : l'aperçu se charge quand l'humain survole le lien 600 ms ou clique « Aperçu » » ;
  « Titre, description, site, favicon (`og:*` des 256 premiers Kio), aucune image d'aperçu ».
- Schémas : « `jsonschema` sans fonctionnalités par défaut ; `$ref` résolus par Nyris ; schéma par `$schema` (fichier de
  l'espace ou `json.schemastore.org`) ou par le catalogue de SchemaStore (`fileMatch`), récupéré par `net::fetch`, cache
  7 jours ; aucun `$ref` vers un autre hôte ; diagnostics dans l'éditeur de J9 ; réglage pour couper SchemaStore ».
- Skills MCP : « extension `io.modelcontextprotocol/skills` des serveurs que J8d connaît ; `stdio` lancés seulement sur
  demande de l'humain ; HTTP par `net::fetch` (réponse SSE lue jusqu'à la réponse attendue), en-têtes d'autorisation
  sur l'entrée standard de `curl` comme J10e (`Auth`, réconciliation du 2026-12-28), jamais gardés ; seule exception à la garde : un serveur que l'humain a déclaré
  sur `http://127.0.0.1` ou `http://localhost`. Bornes d'Orca (nom 64, description 1 024, `SKILL.md` 256 Kio,
  512 ressources, empreintes `sha256:`) ; installation par le plan et `--approve` de J8c. »
- Anti-objectif : « une requête réseau faite automatiquement vers une URL écrite par un agent ». Aucune requête
  `net_request` n'accepte une URL d'un agent : `project_icon` désigne un projet, `link_preview` exige un geste humain
  (`human_gesture` de J10a, connexion `Desktop`), `schema_diagnostics` ne joint que SchemaStore, `mcp_skill_list
  { refresh }` ne joint que les serveurs déclarés, par geste humain.

**Secrets** : « une URL complète de `net::fetch` » n'entre jamais dans `tracing` ni la base (hôte et usage seulement) ;
la valeur d'un en-tête d'autorisation n'est ni dans `argv` de `curl`, ni dans un journal, ni dans la base (`Auth` de J10e
écrit dans la configuration lue sur stdin) ; stderr de `curl` réduit à son code et à son message, sans l'URL ; `RLIMIT_CORE` à 0 pour `curl` ;
tests sur valeurs `factice-…`.

**Atelier** (R40) : graphite `#0e0f11`, barre latérale `#121316` ; ambre `#e0a458` réservé au focus, au non-lu, à un
setup en cours et à la ligne de dépôt (la carte d'aperçu de lien, le volet Réseau et les diagnostics de schéma n'en ont
pas) ; rangées de 22 px avant zoom, **toute taille par `zoom::scaled`** ; textes en français.

**Dépendances et licences** : `jsonschema` seul crate neuf (§3), `default-features = false` ; « aucun client HTTP » ;
« aucune bibliothèque LGPL » ; formes d'Orca créditées dans `THIRD_PARTY_NOTICES.md`.

**Machine et tests** (de J12a) : au plus deux agents lourds ; `uptime` avant une construction lourde ; `nice -n 10
cargo … -j 3`, `--test-threads=3` ; avant tout test du démon `nice -n 10 cargo build -j 3 -p nyris-daemon -p
nyris-pty-host -p nyris-fake-tracker` (faux `curl` de J10e, mis en tête du `PATH` de connexion du test) ;
`NYRIS_REQUIRE_DAEMON_TESTS=1`, `HOME` et `NYRIS_HOME` temporaires ; **pas de `sleep` fixe** (`until` à échéance,
horloge simulée pour 600 ms, 10 s, 24 h, 7 jours) ; **aucune commande réseau, jamais** : résolveur injecté
(`access::Resolver` de J12a), faux `curl`, faux serveur MCP stdio de J8d ; aucun implémenteur ne lance `nyris-app`.
**Portes** : build, `cargo test` des crates de la tâche, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo fmt --all --check`, **porte Windows du démon** (faux compilateur C, commande de J9a et J12a). Commits par
fichiers nommés, message en français, lignes d'attribution du dispatch ; jamais `git add -A`. Aucun code GPL lu.

## Review Focus

1. **Une adresse interne déguisée** : `https://127.1/`, `https://0x7f000001/`, `https://2130706433/`,
   `https://[::ffff:169.254.169.254]/`, `https://[64:ff9b::a9fe:a9fe]/`, `https://[2002:a9fe:a9fe::]/`, un nom résolu
   `10.0.0.5`, un nom qui rend une adresse publique puis `127.0.0.1` à la résolution suivante, un nom qui rend une
   publique et une privée, une redirection vers `http://169.254.169.254/latest/meta-data`, `metadata.google.internal`,
   `x.localhost` : `net_address_refused`, et `curl` reçoit toujours `--resolve` vers l'adresse vérifiée, sans seconde
   résolution. → tâche 1 (`guard_refuses_ranges`, `all_addresses_must_be_routable`), tâche 2
   (`pinned_resolve_no_second_dns`, `net_address_refused_after_redirect`).
2. **Une URL écrite par un agent qui part toute seule** : un message d'agent avec `https://x.test/?d=factice-secret`,
   une description de PR rendue dans le chat, un fil restauré, un défilement, un `homepage` de dépôt réécrit par un
   agent : aucun appel sans survol de 600 ms ou clic ; une connexion `Cli` qui demande un aperçu ou une icône →
   `confirmation_required`. → tâche 4 (`link_preview_not_automatic`, `preview_human_only`), tâche 3
   (`icon_fetch_human_only`).
3. **Une réponse énorme ou trompeuse** : favicon de 10 Mio, `text/html` de 50 Mio sans `Content-Length`, schéma de
   4 Mio + 1, flux SSE qui ne rend jamais la réponse attendue, `Content-Type: application/x-msdownload` pour une icône :
   `net_too_large` ou `net_failed`, lecture coupée à la borne, `curl` tué. → tâche 2 (`stream_capped_without_length`,
   `content_type_checked`), tâche 6 (`sse_until_response_or_timeout`).
4. **Un schéma qui sort de SchemaStore** : `$schema: "https://attaquant.test/s.json"`, `$ref` vers un autre hôte,
   `$ref` `file:///etc/passwd`, `$ref` local `../../x.json` qui sort de l'espace, entrée du catalogue vers
   `raw.githubusercontent.com` : rien n'est joint, diagnostic « Schéma refusé : <raison> ». → tâche 5
   (`schema_hosts_closed`, `ref_outside_refused`, `retriever_never_fetches`).
5. **Une skill MCP qui ment** : `SKILL.md` différent de l'empreinte listée, ressource `skill://a/%2e%2e/secret.md`, nom
   qui ne correspond pas au dossier, 513 ressources, description de 1 025 signes, frontmatter de 33 Kio, jeton
   d'autorisation en clair dans `argv` : entrée écartée ou installation refusée, rien d'écrit, valeur du jeton absente
   de `argv`. → tâche 6 (`mcp_skill_entries_bounded`, `skill_md_digest_mismatch`, `http_auth_by_reference`).

---

### Task 1 : contrat `net.v1`, garde de destination (pure), codes (seule)

**Files :** Create `proto/nyris/v1/net.proto`, `crates/nyris-daemon/src/net/guard.rs` ; Modify
`crates/nyris-daemon/src/net/mod.rs` (J10e),
`proto/nyris/v1/daemon.proto`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/{server.rs,lib.rs}`, `crates/nyris-cli/src/output.rs` ; Test : `#[cfg(test)]` des mêmes.

**Interfaces :**
- Consumes : `browser::access::{range_of, Range}` et `access::Resolver` (J12a, table d'accès du §5.4) ;
  `net::curl::{locate, parse_version, MIN_VERSION}` (J10e) ; `Caller` (J10a) ; `require` du client ; `exit_for`
  (J8a).
- Produces :
  - `net.proto` (`package nyris.v1; import "nyris/v1/orchestration.proto";` ; section `// J12i (net.v1)`) :
    - `LinkPreviewGet { string url = 1; }` → `LinkPreview { string url = 1; string title = 2; string description = 3;
      string site_name = 4; bytes favicon = 5; string favicon_mime = 6; }` ;
    - `ProjectIconGet { string project_id = 1; string source = 2; }` (`github_avatar`, `gitlab_avatar`, `favicon`) →
      `ProjectIcon { bytes image = 1; string mime = 2; string source = 3; string host = 4; }` ;
    - `SchemaDiagnosticsGet { string workspace_id = 1; string path = 2; string text = 3; }` → `SchemaDiagnostic { string
      pointer = 1; string message = 2; }`, `SchemaDiagnostics { string schema = 1; repeated SchemaDiagnostic
      diagnostics = 2; string refused = 3; }` ;
    - `McpSkillListGet { string workspace_id = 1; bool refresh = 2; string server = 3; }` → `McpSkillEntry { string
      server = 1; string name = 2; string description = 3; string uri = 4; bool dynamic = 5; uint32 resources = 6;
      string digest = 7; }`, `McpSkillServer { string server = 1; string state = 2; string detail = 3; int64 listed_at_ms
      = 4; }` (`state` : `listed`, `no_skills`, `untrusted`, `stdio_not_started`, `failed`), `McpSkills { repeated
      McpSkillEntry skills = 1; repeated McpSkillServer servers = 2; }` ;
    - `NetSettings { optional bool schemastore = 1; }` ;
    - `NetRequest { Caller caller = 1; oneof op { LinkPreviewGet link_preview = 2; ProjectIconGet project_icon = 3;
      SchemaDiagnosticsGet schema_diagnostics = 4; McpSkillListGet mcp_skill_list = 5; NetSettings settings = 6; } }` ;
    - `NetLogEntry { int64 id = 1; string host = 2; string usage = 3; int32 status = 4; uint64 bytes = 5; string error =
      6; int64 at_ms = 7; }` ; `NetLogList { uint32 limit = 1; }` ; `NetLog { repeated NetLogEntry entries = 1; bool
      schemastore = 2; string curl_version = 3; }` ;
    - `NetResult { oneof result { LinkPreview link_preview = 1; ProjectIcon project_icon = 2; SchemaDiagnostics
      schema_diagnostics = 3; McpSkills mcp_skills = 4; NetLog log = 5; bool done = 6; } }`.
  - `daemon.proto` : `import "nyris/v1/net.proto";` ; `Request` 344 `NetRequest net_request`, 345 `NetLogList
    net_log_list` ; `Response` 167 `NetResult net_result`.
  - `nyris-protocol` : `pub const CAP_NET: &str = "net.v1";` ; `build.rs` compile `net.proto` ; `skip_debug` de
    `.nyris.v1.NetRequest` (spec §3 : `NetRequest` nommé), `.nyris.v1.LinkPreview`, `.nyris.v1.SchemaDiagnosticsGet`
    avec `Debug` écrit à la main (hôte de l'URL seulement, taille du texte ; jamais l'URL complète, le texte ni
    l'image).
  - `client.rs` : `net_request(&self, req: v1::NetRequest) -> Result<v1::NetResult, ClientError>`, `net_log_list(&self,
    limit: u32) -> Result<v1::NetLog, ClientError>` (`require(CAP_NET)`).
  - `server.rs` : `CAPABILITIES` gagne `CAP_NET` **seulement si** `locate()` trouve `curl` et `parse_version` ≥
    `MIN_VERSION` (lu une fois au démarrage, règle de J10e) ; bras 344 et 345 → `unsupported` jusqu'à leur tâche.
  - `output.rs` (CLI) : `exit_for` → 1 pour `net_address_refused`, `net_too_large`, `net_failed`,
    `net_redirect_refused`.
  - `net/guard.rs` (pur ; en-tête : Orca `link-preview-address-guard.ts`) : `pub(crate) fn routable(ip: IpAddr) ->
    bool` (`range_of(ip) == Range::Public` **et** hors de : multidiffusion `224.0.0.0/4`, `ff00::/8` ; diffusion
    `255.255.255.255` ; `0.0.0.0/8` ; réservé `240.0.0.0/4` ; documentation `192.0.2.0/24`, `198.51.100.0/24`,
    `203.0.113.0/24`, `2001:db8::/32` ; essais `198.18.0.0/15` ; 6to4 `2002::/16` vérifié par son IPv4 ; Teredo
    `2001::/32` refusé) ; `pub(crate) enum Target { Public, LoopbackDeclared }` ; `pub(crate) fn check_url(url: &Url,
    target: Target) -> Result<(String /* hôte */, u16), v1::Error>` (`https` seulement ; `http` seulement en
    `LoopbackDeclared` avec hôte `127.0.0.1`, `[::1]` ou `localhost` ; identifiants dans l'URL refusés ; noms
    `localhost`, `*.localhost`, `*.internal`, `*.local`, `metadata.google.internal` refusés en `Public` ; littéral IP
    jugé par `routable` ; sinon `net_address_refused` « adresse refusée : <raison> ») ; `pub(crate) fn pick(addrs:
    &[IpAddr], target: Target) -> Result<IpAddr, v1::Error>` (**toutes** les adresses rendues doivent être routables,
    sinon refus ; `LoopbackDeclared` : boucle locale seulement, jamais une adresse privée).
- [ ] **Step 0 : relevé des noms réels** (aucun code) : `grep -rn` de `range_of`, `Range`, `access::Resolver`,
  `spawn::isolated` (J12a) ; `net::curl::{locate, parse_version, MIN_VERSION, env}`, `vault::curl_stdin::Auth`,
  `nyris-fake-tracker` (J10e) ; `mcp::check::{route, Route, RepoGate, repo_admitted, expand}`,
  `Mcp::list` (J8d) ; `SkillSource`, plan, `approve_plan`, `frontmatter.rs` (J8c) ; `forge::detect::{parse_remote,
  pick_remote, provider}`, `forge::run` (J5d) ; `sidebar/icon.rs::{icon_hrefs, href_candidates, normalize,
  image_icon}` (J3d, sur `main`) ; `diagnostics_mut` (J9b) ; `confirm::human_gesture` (J10a) ; colonnes de `net_log`
  (J12a) ; `browser_route::open_url` (J12b). Un nom changé est corrigé dans ce plan (et signalé) ; un manque arrête la
  tâche. `grep -nE "= (34[45]|167);" proto/nyris/v1/daemon.proto` → libres (sinon règle de la table).
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `net_messages_roundtrip` ; `net_debug_hides_url` (`NetRequest { link_preview: { url:
    "https://a.test/?d=factice-secret" } }` → `Debug` contient `a.test`, pas `factice-secret`) ; `j12i_numbers`.
  - `client.rs` : `net_methods_need_cap`.
  - `server.rs` : `net_cap_needs_curl` (sans `curl` dans le `PATH` de connexion du test → `HelloAck` sans `net.v1` ;
    faux `curl` 7.76 → avec ; faux `curl` 7.75 → sans ; bord = `MIN_VERSION`).
  - `output.rs` : `net_exit_codes`.
  - `guard.rs` : `guard_refuses_ranges` (`127.1`, `0x7f000001`, `2130706433`, `[::1]`, `10.0.0.5`, `172.16.0.1`,
    `192.168.1.1`, `100.64.0.1`, `169.254.169.254`, `metadata.google.internal`, `x.localhost`, `a.internal`,
    `b.local`, `[fe80::1]`, `[fd00:ec2::254]`, `224.0.0.1`, `[ff02::1]`, `255.255.255.255`, `192.0.2.1`, `198.18.0.1`,
    `240.0.0.1`, `[::ffff:169.254.169.254]`, `[64:ff9b::a9fe:a9fe]`, `[2002:a9fe:a9fe::]` → refusés ;
    `93.184.216.34` → permis) ; `http_only_loopback_declared` (`http://127.0.0.1:3000` en `LoopbackDeclared` → permis ;
    en `Public` → refusé ; `http://192.168.1.2` en `LoopbackDeclared` → refusé) ; `credentials_in_url_refused` ;
    `all_addresses_must_be_routable` (`[1.1.1.1, 10.0.0.1]` → refus).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-fake-tracker` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -p
  nyris-cli -- --test-threads=3 net_ j12i_ guard_ http_only credentials_in all_addresses` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; `scope_rule_exhaustive` (J11a2) ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « protocole : net.proto (J12i), capacité net.v1, garde de destination ».

### Task 2 : `net::fetch` — `curl` épinglé, redirections, bornes, cache, journal, Réglages > Réseau (seule)

**Files :** Create `crates/nyris-daemon/src/net/{cache.rs,log.rs}`, `crates/nyris-daemon/tests/net.rs`,
`crates/nyris-app/src/settings_window/network.rs` ; Modify `crates/nyris-daemon/src/{net/mod.rs,net/curl.rs,server.rs}` (J10e pour les deux premiers),
`crates/nyris-app/src/settings_window/mod.rs` ; Test : `#[cfg(test)]` de `curl.rs`, `cache.rs`, `log.rs`, `net/mod.rs`,
`tests/net.rs`, `network.rs`.

**Interfaces :**
- Consumes : `guard::{check_url, pick, Target}` (tâche 1) ; `access::Resolver` (J12a, injecté en test) ;
  `spawn::{isolated, IsolatedSpec, StdioMode, base_env}` (J12a) ; `net::curl::locate` et `vault::curl_stdin::Auth` (J10e) ; `login_env` (valeur d'une variable citée par un en-tête de serveur MCP, lue par le démon) ; table `net_log`
  (J12a) ; `Db::setting_get|setting_put` ; `confirm::human_gesture` (J10a).
- Produces :
  - `curl.rs` (Modify ; `call`, `args`, `env` de J10e inchangés) : `pub(crate) struct CurlArgs<'a> { pub url: &'a Url, pub method: Method,
    pub body: bool, pub headers: &'a [(String, String)], pub auth: Option<&'a Auth> /* `Auth` de J10e */, pub body_file: Option<&'a Path>, pub
    max_bytes: u64, pub resolve: (&'a str, u16, IpAddr), pub http: bool, pub sse: bool }` ; `pub(crate) fn fetch_args(a:
    &CurlArgs) -> Vec<String>` (nommée ainsi : `args` est celle de J10e) (pur ; ordre : `-q`, `--proto` `=https` (`=http` si `http`), `--tlsv1.2`, `-sS`,
    `--max-time 10`, `--max-filesize <max_bytes>`, `--noproxy '*'`, `--resolve <hôte>:<port>:<adresse>` (IPv6 entre
    crochets), `-K -` (configuration sur stdin rendue par `curl_stdin::config(url, auth, method, headers,
    Body::File(body_file))` de J10e étendu par J11d : `url`, `headers`, autorisation si `auth`, `request = "POST"` et
    `data-binary = "@<body_file>"` si corps ; réconciliation du 2026-12-28 : plus de
    `--variable`/`--expand-header`, ni de `-H` en `argv`, ni de corps sur stdin), `-N` si `sse`, `-o -`, `-w '%{stderr}%{json}\n'` (métadonnées sur stderr,
    corps propre sur stdout), sans l'URL (elle est dans la configuration) ; **jamais** `-L`, `--location`, `-k`, `--insecure`) ; `pub(crate) struct CurlOut {
    pub status: u16, pub content_type: String, pub redirect_url: Option<String>, pub body: Vec<u8> }` ; `pub(crate)
    async fn run(a: &CurlArgs, env: Vec<(OsString, OsString)>) -> Result<CurlOut, v1::Error>`
    (`isolated` avec `base_env` sans variable de mandataire ; configuration écrite sur stdin puis stdin fermé ; corps dans
    un fichier temporaire 0600 (`private::open`) effacé après l'appel ; `RLIMIT_CORE` 0 ;
    lecture de stdout bornée à `max_bytes + 1` : au-delà, `curl` tué, `net_too_large` ; code de sortie 63 de `curl` →
    `net_too_large` ; autre échec → `net_failed` avec le code et le message de `curl`, sans l'URL).
  - `net/mod.rs` : `pub(crate) enum Usage { ProjectIcon, LinkPreview, Schema, McpSkills, Plugin(String) }` (nom au
    journal : `icon`, `preview`, `schema`, `mcp_skills`, `plugin:<clé>` ; `Plugin` servi par J12h) ; `pub(crate) enum
    Redirects { None, Follow, OnlyTo(&'static [&'static str]), SameHost }` ; `pub(crate) struct FetchReq { pub url:
    Url, pub usage: Usage, pub method: Method /* Get | Post */, pub body: Option<Vec<u8>>, pub headers: Vec<(String,
    String)>, pub auth: Option<Auth> /* J10e */, pub accept: &'static [&'static str], pub max_bytes: u64, pub redirects:
    Redirects, pub target: Target, pub cache: Option<Duration>, pub sse_until: Option<u64 /* id JSON-RPC */> }` ;
    `pub(crate) struct Fetched { pub status: u16, pub content_type: String, pub body: Vec<u8>, pub final_host: String,
    pub from_cache: bool }` ; `pub(crate) async fn fetch(state: &State, req: FetchReq) -> Result<Fetched, v1::Error>` :
    `Post` ou `body` hors `McpSkills` → `invalid_argument` ; `check_url` → résolution par le démon (`Resolver`) → `pick`
    → `curl::run` avec l'adresse épinglée ; 3xx → `redirect_url` relue par `check_url` et `pick` (nouvelle résolution),
    selon `redirects` (`None` → `net_redirect_refused` ; `OnlyTo(h)` → hôte dans `h` sinon refus ; `SameHost` → même
    hôte sinon refus), 3 au plus, sinon `net_failed` « trop de redirections » ; type de contenu hors `accept` →
    `net_failed` « type refusé : <type> » ; statut ≥ 400 → `net_failed` ; `sse_until` → tâche 6 ; chaque appel (réussi ou
    non) → `log::append` ; `cache` posé et `Get` → `cache::get` d'abord.
  - `cache.rs` : `pub(crate) fn key(url: &Url) -> String` (SHA-256 hexadécimal) ; `get(dir, key, max_age) ->
    Option<Fetched>` ; `put(dir, key, &Fetched)` (corps et métadonnées JSON `{content_type, final_host, at_ms}`,
    `<NYRIS_HOME>/cache/net/`, 0700) ; `pub(crate) fn evict(dir, budget: u64)` (64 Mio, plus ancien d'abord) après
    chaque `put` ; défaut 24 h.
  - `log.rs` : `append(db, host, usage, status, bytes, error)` (`net_log` ; **2 000** lignes au plus, plus anciennes
    retirées ; **jamais** l'URL ni sa requête) ; bras 345 `net_log_list` (`limit` ≤ 500, plus récent d'abord,
    `schemastore` = réglage `net.schemastore`, défaut vrai, `curl_version`) ; variante `settings` de 344 (connexion
    `Desktop` avec `human_gesture`, sinon `confirmation_required`).
  - `settings_window/network.rs` : volet « Réseau » : en-tête « curl <version> » ou « curl introuvable — installez curl
    7.76 ou plus récent » (texte tiré de `MIN_VERSION`) ; texte « Nyris ne sort sur le réseau qu'à votre demande, par curl, jamais vers une adresse
    interne » ; tableau Hôte · Usage · Statut · Taille · Heure (relu à l'ouverture du volet et par « Actualiser ») ;
    interrupteur « Schémas JSON de SchemaStore ».
- [ ] **Step 1 : tests rouges** :
  - `curl.rs` : `net_args_resolve_noproxy` (`--resolve a.test:443:93.184.216.34`, `--resolve
    a.test:443:[2606:2800::1]`, `--noproxy '*'`, `-q` en premier, aucun `-L`, `--location`, `-k`) ; `sse_adds_n` ;
    `auth_on_stdin_only` (la valeur `factice-jeton` absente de `fetch_args`, présente une fois dans la configuration
    écrite sur stdin, ligne `header = "Authorization: …"`) ; `write_out_parsed`.
  - `net/mod.rs` (résolveur injecté, faux `curl`) : `pinned_resolve_no_second_dns` (résolveur : première résolution
    publique, seconde `127.0.0.1` → `curl` reçoit l'adresse de la première, une résolution par saut) ;
    `net_address_refused_after_redirect` (302 vers `https://10.0.0.1/` → `net_address_refused` ; vers un nom résolu
    `169.254.169.254` → idem) ; `redirect_rules` (`None` → `net_redirect_refused` ; `OnlyTo` hors liste → idem ; quatre
    302 → `net_failed`) ; `stream_capped_without_length` (faux `curl` qui écrit `max_bytes + 10` sans en-tête de taille
    → `net_too_large`, processus tué, constaté par `until`) ; `content_type_checked` ; `post_only_for_mcp` ;
    `cache_hit_and_evict` (second `GET` servi par le cache ; budget de 64 Mio respecté, plus ancien retiré ; 24 h
    écoulées, horloge simulée → nouvel appel).
  - `log.rs` : `log_bounded_2000` ; `log_has_no_url` (appel vers `https://a.test/p?d=factice-secret` : ni `net_log`, ni
    le journal du démon ne contiennent `factice-secret` ni `/p`).
  - `tests/net.rs` (démon réel, faux `curl`) : `net_fetch_guard` (journal du faux `curl` : `--resolve` présent, aucun
    `-L`, environnement sans `*_proxy` ni `NYRIS_*`) ; `net_settings_human_only` (connexion `Cli` →
    `confirmation_required` ; `Desktop` → écrit).
  - `network.rs` (fenêtre de test, faux démon) : `network_pane_lists_hosts` (deux entrées → deux rangées sans URL) ;
    `network_pane_curl_missing`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-fake-tracker` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 net_args
  sse_adds auth_by_reference write_out pinned_resolve net_address_refused_after redirect_rules stream_capped
  content_type post_only cache_hit log_ net_fetch_guard net_settings network_pane` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; tests de J10e (`tests/trackers.rs`) verts sans changement ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « réseau : net::fetch sur curl épinglé, redirections revérifiées, journal ».

### Task 3 : icônes de projet — avatar GitHub ou GitLab, favicon du site (voie A)

**Files :** Create `crates/nyris-daemon/src/net/icons.rs`, `crates/nyris-runtime/src/icon_href.rs` ; Modify
`crates/nyris-app/src/sidebar/icon.rs` (`icon_hrefs`, `href_candidates` déplacées ; boutons neufs),
`crates/nyris-runtime/src/lib.rs`, `crates/nyris-daemon/src/{net/mod.rs,server.rs}` ; Test : `#[cfg(test)]` de
`icons.rs`, `icon_href.rs`, `sidebar/icon.rs`, `tests/net.rs`.

**Interfaces :**
- Consumes : `net::fetch` (tâche 2) ; `forge::detect::{parse_remote, pick_remote, provider}`, `forge::run` (J5d) ;
  remotes du projet (J3) ; `sidebar/icon.rs::{normalize, image_icon}` et le dialogue « Icône et couleur » (J3d) ;
  `human_gesture`.
- Produces :
  - `icon_href.rs` (pur, en-tête : Orca `repo-icon-source-href.ts`, `repo-icon-href-candidates.ts`) : `pub fn
    icon_hrefs(html: &str) -> Vec<String>` ; `pub fn href_candidates(href: &str, page: &str) -> Vec<String>` ;
    l'app les importe d'ici (comportement inchangé, tests de J3d déplacés et verts).
  - `icons.rs` : `pub(crate) const MAX_ICON: u64 = 256 * 1024;` ; `pub(crate) const IMAGE_TYPES: &[&str] =
    &["image/png", "image/jpeg", "image/webp", "image/gif", "image/x-icon", "image/vnd.microsoft.icon"];` ;
    `pub(crate) fn avatar_url(provider: &str, host: &str, owner: &str) -> Option<Url>` (pur : `github` sur `github.com`
    → `https://github.com/<propriétaire>.png` ; autre hôte → `None`) ; variante `project_icon` de 344 (connexion
    `Desktop` avec `human_gesture`, sinon `confirmation_required`) :
    - `github_avatar` : `Redirects::OnlyTo(&["avatars.githubusercontent.com"])`, `accept: IMAGE_TYPES`, `MAX_ICON`,
      cache 24 h ;
    - `gitlab_avatar` : `forge::run` `glab api --hostname <hôte> projects/<chemin encodé>` → `avatar_url` ; hôte de
      cette URL égal à l'hôte du dépôt, sinon `net_redirect_refused` ; `Redirects::SameHost` ;
    - `favicon` : `forge::run` `gh api repos/<propriétaire>/<dépôt>` → `homepage` (vide → `not_found` « Ce dépôt
      n'indique aucun site ») ; page (`accept: ["text/html"]`, 64 Kio, `Redirects::Follow`) → `icon_hrefs` → premier
      candidat qui rend une image (`MAX_ICON`), sinon `/favicon.ico` de l'origine finale ;
    - aucune image décodée par le démon ; **jamais** une URL de relais (`google.com/s2/favicons`, `icons.duckduckgo.com`).
  - `sidebar/icon.rs` : dans « Icône et couleur », boutons « Avatar GitHub », « Avatar GitLab » (selon le fournisseur
    de J5d) et « Favicon du site », avec « Nyris va contacter <hôte> » ; clic → `project_icon` → `normalize` puis
    `image_icon` (J3d : 256 Kio, formats de gpui) → aperçu dans le dialogue, enregistré par le chemin existant ; erreur
    → texte sous le bouton (« Adresse refusée », « Image trop grande », « Format non pris en charge »).
- [ ] **Step 1 : tests rouges** :
  - `icon_href.rs` : tests de J3d déplacés tels quels.
  - `icons.rs` : `avatar_url_github_only` ; `favicon_from_link_rel` (faux `curl` : page avec `<link rel="icon"
    href="/i.png">` → `/i.png` demandé) ; `favicon_ico_fallback` ; `avatar_redirect_only_to_cdn` (302 vers
    `https://evil.test/a.png` → `net_redirect_refused`) ; `gitlab_avatar_same_host`.
  - `tests/net.rs` : `icon_fetch_human_only` (connexion `Cli` → `confirmation_required`, faux `curl` jamais lancé ;
    `Desktop` avec geste → image rendue, une ligne `net_log` d'usage `icon`) ; `no_relay_hosts` (aucun argument du faux
    `curl` ne contient `google` ni `duckduckgo`).
  - `sidebar/icon.rs` (fenêtre de test) : `icon_buttons_by_provider` ; `nothing_fetched_on_open` (ouvrir le dialogue →
    aucune requête `project_icon`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-runtime -p nyris-app
  -- --test-threads=3 icon_href avatar_url favicon_ avatar_redirect gitlab_avatar icon_fetch_human no_relay
  icon_buttons nothing_fetched` → FAIL.
- [ ] **Step 3 : implémenter** (déplacement d'abord, tests de J3d verts, puis le reste).
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « réseau : avatars et favicons de projet à la demande de l'humain ».

### Task 4 : aperçus de liens du chat, à la demande (R41) (voie A)

**Files :** Create `crates/nyris-daemon/src/net/preview.rs`, `crates/nyris-app/src/chat/link_preview.rs` ; Modify
`crates/nyris-app/src/chat/{rows.rs,mod.rs}`, `crates/nyris-daemon/src/{net/mod.rs,server.rs}` ; Test : `#[cfg(test)]`
de `preview.rs`, `link_preview.rs`, `tests/net.rs`.

**Interfaces :**
- Consumes : `net::fetch` (tâche 2) ; `icon_href::icon_hrefs` (tâche 3) ; liens rendus par le Markdown du fil (J7a) ;
  `browser_route::open_url` (J12b) ; `human_gesture`.
- Produces :
  - `preview.rs` (en-tête : Orca `src/main/link-preview/`) : `pub(crate) const PREVIEW_BYTES: u64 = 256 * 1024;` ;
    `pub(crate) struct PreviewParts { pub title: String, pub description: String, pub site_name: String, pub
    icon_href: Option<String> }` ; `pub(crate) fn parse_head(html: &str, host: &str) -> PreviewParts` (pur :
    `og:title` sinon `<title>`, `og:description` sinon `meta name=description`, `og:site_name` sinon l'hôte ;
    **`og:image` jamais lu** ; contrôles et caractères de format Unicode retirés ; 200, 400, 200 caractères) ; variante
    `link_preview` de 344 (connexion `Desktop` avec `human_gesture`, sinon `confirmation_required` ; `https` seulement,
    `Usage::LinkPreview`, `accept: ["text/html", "application/xhtml+xml"]`, `PREVIEW_BYTES`, `Redirects::Follow`, cache
    24 h) ; favicon : premier `icon_hrefs` ou `/favicon.ico`, 32 Kio, `IMAGE_TYPES`, échec ignoré.
  - `link_preview.rs` : `pub(crate) const HOVER: Duration = Duration::from_millis(600);` ; `pub(crate) struct
    HoverTimer` (pur, horloge de l'app : `enter(link, now)`, `leave()`, `due(now) -> Option<Link>` à 600 ms exactement)
    ; carte flottante sous le lien : titre, description, nom du site, favicon, « Ouvrir » (`open_url`) ; menu
    contextuel d'un lien du fil : « Aperçu » (clic → requête immédiate) ; **rien n'est demandé** au rendu, au
    défilement, à l'arrivée d'un message, à la restauration d'un fil ni au survol de moins de 600 ms ; cache en mémoire
    par URL pendant la vie de la fenêtre ; erreur → « Aperçu indisponible ».
- [ ] **Step 1 : tests rouges** :
  - `preview.rs` : `og_tags_parsed` ; `og_image_ignored` ; `text_sanitized_and_bounded` (titre de 10 000 signes avec
    `U+202E` et `\x1b[31m` → nettoyé, 200 au plus) ; `http_refused` (`http://a.test` → `net_address_refused`).
  - `link_preview.rs` : `hover_600ms_exactly` (599 ms → rien ; 600 ms → un lien) ; `leave_cancels`.
  - `tests/net.rs` + fenêtre de test de l'app (faux démon qui compte les requêtes) : `link_preview_not_automatic`
    (message d'agent avec `https://x.test/?d=factice-secret` rendu, défilé, fil restauré → zéro `link_preview`, zéro
    appel au faux `curl` ; survol de 600 ms → une requête ; « Aperçu » → une requête) ; `preview_human_only` (connexion
    `Cli` → `confirmation_required`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 og_tags og_image text_sanitized http_refused hover_600 leave_cancels link_preview_not
  preview_human` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « chat : aperçus de liens au survol de 600 ms ou au clic, jamais seuls ».

### Task 5 : schémas JSON — `jsonschema` sans fonctionnalités par défaut, `$schema`, SchemaStore (voie B)

**Files :** Create `crates/nyris-daemon/src/schemas.rs`, `crates/nyris-runtime/src/json_pointer.rs` ; Modify
`crates/nyris-daemon/{Cargo.toml,src/lib.rs,src/net/mod.rs,src/server.rs}`, `crates/nyris-runtime/src/lib.rs`, le
module de l'éditeur de J9b ; Test : `#[cfg(test)]` de `schemas.rs`, `json_pointer.rs`, de l'éditeur, `tests/net.rs`.

**Interfaces :**
- Consumes : `net::fetch` (tâche 2) ; `files::guard::{root_of, resolve}` et lecture de J9a ; `globset` (J9a) ; réglage
  `net.schemastore` ; `diagnostics_mut` (J9b).
- Produces :
  - **Step 0** : `jsonschema` : version (Tech Stack) ; nom de l'option de ressources préchargées et du trait de
    récupération (`Retrieve`) sur cette version ; si l'API diffère, la règle tient (aucune sortie du crate) et le nom
    réel va au rapport.
  - `Cargo.toml` du démon : `jsonschema = { version = "=<arrêtée>", default-features = false }` ; contrôle `cargo tree`
    de la Tech Stack.
  - `schemas.rs` : `pub(crate) const SCHEMA_HOSTS: &[&str] = &["json.schemastore.org", "www.schemastore.org"];` ;
    `pub(crate) const CATALOG_URL: &str = "https://www.schemastore.org/api/json/catalog.json";` ; `pub(crate) const
    MAX_TEXT: usize = 2 << 20; pub(crate) const MAX_SCHEMA: u64 = 4 << 20; pub(crate) const SCHEMA_TTL: Duration =
    Duration::from_secs(7 * 24 * 3600); pub(crate) const MAX_DOCS: usize = 64; pub(crate) const MAX_DIAGNOSTICS: usize
    = 200;` ;
    - `pub(crate) enum SchemaRef { File(PathBuf), Url(Url) }` ; `pub(crate) fn schema_ref(root: &Path, path: &Path, doc:
      &Value, catalog: Option<&Catalog>, schemastore: bool) -> Result<Option<SchemaRef>, String>` (pur : `$schema` →
      chemin résolu par la garde de J9 dans l'espace (lien qui sort → `Err`) ; URL `https` d'un hôte de `SCHEMA_HOSTS`
      → `Url` si `schemastore` ; autre URL → `Err("hôte non permis")` ; sans `$schema` : `fileMatch` du catalogue
      (`globset`) ; URL de catalogue hors `SCHEMA_HOSTS` → ignorée) ;
    - `pub(crate) fn refs_of(schema: &Value) -> Vec<String>` (pur : `$ref` absolus, sans fragment) ; `pub(crate) async fn
      load(state, root, r: SchemaRef) -> Result<Loaded, String>` (racine puis `$ref` en largeur, `MAX_DOCS` au plus ;
      même hôte que la racine pour une URL, fichier de l'espace pour un fichier ; tout autre `$ref` (autre hôte, `file:`
      hors espace, `http:`) → `Err("$ref refusé : <hôte>")`) ; documents chargés passés comme ressources du validateur,
      avec un `Retrieve` qui **refuse tout** ce qui n'a pas été préchargé ;
    - `pub(crate) fn strip_jsonc(text: &str) -> String` (pur : commentaires et virgules finales remplacés par des
      espaces, même longueur) ;
    - variante `schema_diagnostics` de 344 : texte ≤ `MAX_TEXT` ; `.json` et `.jsonc` seulement ; JSON illisible →
      résultat vide ; erreurs → `SchemaDiagnostic { pointer, message }` (200 au plus) ; refus → `refused` (« Schéma
      refusé : … ») ; `Usage::Schema`, `Redirects::SameHost`, `accept: ["application/json", "application/schema+json"]`,
      `MAX_SCHEMA`, cache `SCHEMA_TTL` ; réglage coupé → `$schema` local seulement.
  - `json_pointer.rs` (pur) : `pub fn span(text: &str, pointer: &str) -> Option<Range<usize>>` (lecteur JSON minimal sur
    le texte, échappements `~0` et `~1`, JSONC accepté).
  - éditeur (J9b) : fichier `.json` ou `.jsonc` ouvert, et 500 ms après la dernière frappe → `schema_diagnostics` ;
    résultat → `diagnostics_mut` (avertissement « Schéma : <message> » à la plage de `span`, sinon ligne 1) ; `refused`
    → un diagnostic en ligne 1 ; sans `net.v1` → rien.
- [ ] **Step 1 : tests rouges** :
  - `schemas.rs` : `schema_hosts_closed` (`https://attaquant.test/s.json` → refus ; `http://json.schemastore.org/x` →
    refus ; `https://json.schemastore.org/package.json` → `Url`) ; `catalog_file_match` (`package.json`,
    `tsconfig.json`) ; `catalog_foreign_url_ignored` ; `ref_outside_refused` (`$ref` d'un autre hôte,
    `file:///etc/passwd`, `../../x.json` hors de l'espace → refus) ; `retriever_never_fetches` (schéma avec un `$ref`
    non préchargé → erreur de résolution, aucun appel au faux `curl`) ; `jsonc_stripped_same_length` ;
    `diagnostics_capped_200`.
  - `json_pointer.rs` : `span_of_nested_key` (`/a/0/b`, `~1`, `~0`, JSONC).
  - `tests/net.rs` (faux `curl` qui sert un catalogue et un schéma) : `schema_cached_7_days` (horloge simulée : un appel
    en 7 jours, un second après) ; `schemastore_off` ; `no_http_client_in_tree` (le contrôle `cargo tree` en test de
    script : aucune ligne interdite).
  - éditeur : `schema_diagnostic_mapped` (faux démon : pointeur `/name` → plage de la valeur de `name`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-runtime -p nyris-app
  -- --test-threads=3 schema_ catalog_ ref_outside retriever_never jsonc_stripped diagnostics_capped span_of
  schemastore_off no_http_client` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; contrôle `cargo tree` ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « éditeur : schémas JSON par $schema et SchemaStore, $ref résolus par Nyris ».

### Task 6 : skills servies par MCP — entrées, stdio, HTTP et SSE, page Skills, installation (seule)

**Files :** Create `crates/nyris-daemon/src/{mcp/skills.rs,net/sse.rs}`, `crates/nyris-daemon/tests/mcp_skills.rs` ;
Modify `crates/nyris-daemon/src/{mcp/mod.rs,net/mod.rs,skills/source.rs,skills/plan.rs,server.rs}`,
`crates/nyris-cli/src/skills.rs` (J8c), guide `nyris-cli/skills.md` (J8c), page Skills de l'app (J8c) ; Test :
`#[cfg(test)]` de `skills.rs`, `sse.rs`, `source.rs`, `tests/mcp_skills.rs`, `crates/nyris-cli/tests/skills.rs`.

**Interfaces :**
- Consumes : `mcp::check::{route, Route, RepoGate, repo_admitted, expand}`, `Mcp::list` et le pair JSON-RPC sur stdio
  de J8d (`Peer::start`, J7a) ; `net::fetch` (tâche 2 : `Post`, `headers`, `auth`, `Target::LoopbackDeclared`,
  `sse_until`) ; plan, empreinte, `approve_plan`, `--approve` de J8c ; `frontmatter.rs` (J8c) ; `human_gesture`.
- Produces :
  - `sse.rs` (en-tête : Orca `mcp-skills-sse.ts`) : `pub(crate) fn answer_in(buffer: &str, id: u64) -> Option<Value>`
    (pur : événements séparés par une ligne vide, `\r\n` normalisé, lignes `data:` jointes ; premier objet JSON-RPC 2.0
    dont l'`id` est attendu et qui porte `result` sans `error`, ou `error` à `code` et `message`) ; dans `fetch`,
    `sse_until: Some(id)` → `-N`, lecture de stdout au fil de l'eau, `curl` arrêté dès la réponse trouvée, borne
    `max_bytes`, délai 10 s (`--max-time`) → `net_failed` « réponse attendue absente ».
  - `mcp/skills.rs` (en-tête : Orca `src/main/mcp-skills/*`) : `pub(crate) const EXTENSION: &str =
    "io.modelcontextprotocol/skills";` ; `MAX_NAME = 64`, `MAX_DESCRIPTION = 1024`, `MAX_URI = 2048`, `MAX_RESOURCES =
    512`, `MAX_SKILL_MD = 256 * 1024`, `MAX_FRONTMATTER = 32 * 1024`, `MAX_SKILL = 16 << 20` ; empreinte
    `^sha256:[0-9a-f]{64}$` ;
    - `pub(crate) fn declares_skills(init: &Value) -> bool` (pur : `capabilities.resources` et
      `capabilities.extensions[EXTENSION]`) ; `pub(crate) fn entry_of(v: &Value) -> Option<Entry>` (pur : URI sans blanc
      ni contrôle ni `<>`, finissant par `<nom>/SKILL.md` ; nom `^[A-Za-z0-9][A-Za-z0-9._-]*$` égal au dossier parent ;
      ressources `dynamic` ou de 1 à 512, chacune sous la racine de la skill (aucun segment vide, `.` ou `..`, aussi
      après décodage `%`), `SKILL.md` parmi elles ; taille totale ≤ `MAX_SKILL`) ; `pub(crate) fn verify_skill_md(e:
      &Entry, bytes: &[u8]) -> Result<String, String>` (≤ 256 Kio ; taille et empreinte égales à la liste si non
      `dynamic` ; frontmatter ≤ 32 Kio lu par `frontmatter.rs`, nom et description égaux à l'entrée) ;
    - transports : `stdio` (route `Stdio` de J8d seulement, **lancé seulement par `refresh` avec geste humain** ;
      serveur de dépôt non admis → état `untrusted`, non lancé) ; HTTP : `net::fetch` `Post` JSON-RPC, `Accept:
      application/json, text/event-stream`, `Mcp-Session-Id` repris de la réponse d'`initialize`, en-tête
      d'autorisation par `auth` (`Auth::Header` de J10e, valeur lue de la variable citée par le serveur, jamais gardée), `sse_until` = id de la requête ; serveur
      déclaré en `http://127.0.0.1` ou `http://localhost` → `Target::LoopbackDeclared`, sinon `Public` ; séquence
      `initialize` → `notifications/initialized` → `skills/list` (`cursor`, 10 pages au plus) ;
    - `pub(crate) struct McpSkillsCache` (mémoire + `daemon_settings` `mcp.skills.cache`) ; variante `mcp_skill_list` de
      344 : `refresh` faux → cache seulement, **aucun lancement ni appel** ; `refresh` vrai → connexion `Desktop` avec
      `human_gesture` (sinon `confirmation_required`), `server` vide = tous les serveurs de l'espace → `McpSkills` ;
  - `skills/source.rs` (J8c) : `SkillSource { kind: "mcp", location: <serveur>, reference: <nom> }` → la source lit
    `SKILL.md` par `resources/read` (`verify_skill_md`) et chaque ressource listée (taille et empreinte vérifiées ;
    `dynamic` → `SKILL.md` seul et avertissement « ressources dynamiques non copiées ») dans le dossier de travail du
    plan ; puis plan, empreinte et `--approve` de J8c tels quels ;
  - CLI : `nyris skills install --mcp <serveur>/<nom>` (groupe exclusif de J8c avec `--from`, `--git`, `--git-local`) ;
    sortie 3 sans `--approve` ; guide `skills.md` complété ;
  - app : page Skills, section « Servies par MCP » (serveur, état, nom, description, « Installer… » → dialogue de plan
    de J8c ; bouton « Interroger les serveurs » → `refresh`) ; texte « Les serveurs stdio ne démarrent que sur ce
    bouton ».
- [ ] **Step 1 : tests rouges** :
  - `sse.rs` : `sse_until_response_or_timeout` (flux avec deux événements avant la réponse attendue → rendue, `curl`
    arrêté ; flux sans elle → `net_failed` à 10 s, horloge simulée) ; `sse_error_answer` ; `sse_crlf_normalized`.
  - `skills.rs` : `mcp_skill_entries_bounded` (nom de 65, description de 1 025, 513 ressources, URI avec `%2e%2e`,
    ressource hors racine, nom ≠ dossier → `None` ; entrée valide → `Some`) ; `skill_md_digest_mismatch` (taille ou
    empreinte différente, frontmatter de 33 Kio ou de nom différent → `Err`) ; `declares_skills_needs_both`.
  - `tests/mcp_skills.rs` (faux serveur MCP stdio de J8d étendu de `skills/list` et `resources/read` ; faux `curl` pour
    HTTP) : `list_never_launches` (`refresh` faux → aucun processus lancé, aucun appel) ; `refresh_human_only`
    (connexion `Cli` → `confirmation_required`, aucun lancement) ; `repo_server_untrusted` ; `http_auth_on_stdin`
    (`argv` du faux `curl` sans la valeur `factice-jeton` ; stdin noté par le faux `curl` : la ligne d'autorisation) ;
    `loopback_declared_only` (`http://127.0.0.1:9000` déclaré → joint ; `http://192.168.1.4` → `net_address_refused`) ;
    `install_through_plan` (installation → plan, sortie 3 sans `--approve`, puis copie vérifiée).
  - `crates/nyris-cli/tests/skills.rs` : `install_mcp_needs_approve`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -p nyris-app --
  --test-threads=3 sse_ mcp_skill skill_md declares_skills list_never refresh_human repo_server http_auth
  loopback_declared install_through install_mcp` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; tests de J8c et J8d verts ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « skills : skills servies par MCP (stdio, HTTP, SSE), vérifiées, installées par le plan ».

### Task 7 : bout en bout, budget, notices, `features.md` (seule)

**Files :** Modify `crates/nyris-daemon/tests/net.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test :
`net_end_to_end`, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - `net_end_to_end` (démon réel, faux `curl`, faux serveur MCP) : icône GitHub demandée par une connexion `Desktop`
    avec geste, aperçu de lien, schéma de `package.json`, skills d'un serveur MCP HTTP en SSE ; `net_log_list` rend
    quatre usages (`icon`, `preview`, `schema`, `mcp_skills`), aucune URL complète ; aucun appel sans geste ;
  - `link_preview_budget` (§5.29 : faux `curl` qui répond en 50 ms → aperçu rendu en ≤ 1,5 s ; faux `curl` muet →
    abandon à 10 s, horloge simulée) ;
  - notices (`THIRD_PARTY_NOTICES.md`) : `jsonschema` (MIT) et ses dépendances relevées par `cargo tree` ; Orca (MIT,
    `aa011193`) : extension `io.modelcontextprotocol/skills`, bornes et empreintes des entrées, lecture SSE
    (`src/main/mcp-skills/*`) ; forme et bornes des aperçus de liens, suffixes de noms refusés (`src/main/link-preview/*`)
    ;
  - `docs/features.md` : lignes de la table « Lignes de docs/features.md ».
- [ ] **Step 1 :** tests rouges `net_end_to_end`, `link_preview_budget`.
- [ ] **Step 2 :** implémenter ce qui manque ; notices ; `features.md`.
- [ ] **Step 3 : suite complète une fois** : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p
  nyris-fake-tracker`, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`,
  `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, porte Windows du
  démon, contrôle `cargo tree` (aucun client HTTP) → verts.
- [ ] **Step 4 : commit** « J12i : bout en bout, notices, features.md ».

**Vérification manuelle (propriétaire, non faite par les agents) :** sur le Mac, avec le réseau : « Avatar GitHub » sur
un projet GitHub (Réglages > Réseau montre `github.com` puis `avatars.githubusercontent.com`) ; survol de 600 ms d'un
lien du chat (carte d'aperçu) et défilement d'un long fil sans aucune ligne neuve au journal ; un `package.json` avec
une faute de type signalée par le schéma de SchemaStore ; un serveur MCP qui sert des skills, interrogé par le bouton.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| `net:<hôte>` des plugins : `net::fetch` avec `Usage::Plugin(clé)`, hôte égal au `net:<hôte>` accordé, `Redirects::None` | J12h T4 |
| Validation des réglages de plugin par `jsonschema` (déjà dans le démon) | J12h T6 |
| `net::fetch` exécuté sur l'hôte d'un espace distant (icônes, schémas d'un dépôt distant) | J12m (si promis par J11 ; sinon rien) |
| Mandataire HTTP, PAC, autorité de certification propre (Orca `src/main/network`) | J14 (ligne déjà dans la section J14 de `features.md`) |

## Self-review

- **Couverture de la spec** : §5.16 `net::fetch` (appel gardé, `-q`, `--proto`, exception locale, `-N`, aucune
  redirection par `curl`, environnement réduit, sans jeton, garde de destination, épinglage, 3 redirections revérifiées,
  `GET` et `POST` MCP, `--max-filesize` et coupure, `--max-time 10`, cache 24 h 64 Mio, journal sans URL, Réglages >
  Réseau) → 1, 2, 6 ; icônes → 3 ; aperçus de liens (R41) → 4 ; schémas JSON → 5 ; skills servies par MCP → 6 ; §5.25
  (codes) → 1 ; §5.26 (`net_log`) → 2 ; §5.27 → 1 ; §5.29 → 7 ; §6 (garde de destination, `net_address_refused_after_
  redirect`) → 1, 2. Hors du plan, nommés : `net:<hôte>` des plugins (J12h) ; appel `curl` des suivis de tickets (J10) ;
  mandataires (J14) ; distant (J12m, J11).
- **Types** : `NetRequest`, `NetResult`, `NetLogList`, `NetLog` et messages fils (T1) repris en T2–T7 ; `routable`,
  `check_url`, `pick`, `Target` (T1) en T2, T6 ; `fetch`, `FetchReq`, `Fetched`, `Usage`, `Redirects`, `CurlArgs`
  (T2) en T3–T6 et par J12h (`Usage::Plugin`, `Redirects::None`) ; `icon_hrefs`, `href_candidates` (T3) en T4 ;
  `SchemaRef`, `span` (T5) ; `answer_in`, `entry_of`, `verify_skill_md` (T6). Cohérence J12a : `range_of`, `Range`,
  `access::Resolver`, `spawn::isolated`, `base_env`, table `net_log` repris sans changement de forme.
- **Review Focus** : cinq lignes, chacune avec ses tests dans la tâche propriétaire (1, 2, 3, 4, 5, 6).
- **Proportion** : signatures, listes fermées, valeurs et assertions ; aucun corps de fonction ; **7 tâches**, nombre de
  la table du §7 (R58).
