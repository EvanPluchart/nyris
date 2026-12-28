# J14r — Bots et connecteurs : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** voie de parité, paire **(J14r ∥ J14u)**, après **(J14q ∥ J14s)**. J14r (9 tâches) part de `j3-projets`
**après la fusion de J13, J14i, J14n, J14p et J14q** : il lui faut les bots et les connecteurs (J13d–J13g), le coffre
(J14i), l'OAuth par boucle locale (J14n), le relais MCP à secrets `mcp exec` (J14p) et les partages par gist (J14q). Il
reprend **tous les reports de J13** : Composio, Lark, Google, l'entrée publique des webhooks, les membres distants
d'un groupe. Numéros, codes, portées et **Global Constraints** de base : `2026-12-24-j14a-empaquetage-signature.md`.

**Goal :**
- Google : l'utilisateur branche son propre client OAuth (assistant `google-setup`), connecte un ou plusieurs comptes,
  et ses bots et agents lisent et écrivent Gmail, Agenda, Drive, Docs, Sheets et Contacts. Les automatisations se
  déclenchent sur un courriel ou un événement.
- Composio : la clé reste au coffre ; l'agent d'un bot voit les outils des applications connectées, jamais la clé.
- Feishu / Lark devient un connecteur de bot par connexion longue, comme Slack.
- `nyris-relay` gagne une entrée HTTPS publique facultative pour les webhooks (et, plus tard, `/mcp` de J14z).
- Un bot d'une machine appairée devient membre d'une salle ; un bot se partage par gist secret.

**Architecture :**
- **Démon** :
  - `crates/nyris-daemon/src/google/{mod.rs,client.rs,setup.rs,oauth.rs,api.rs,gmail.rs,calendar.rs,drive.rs,
    docs.rs,sheets.rs,contacts.rs,mime.rs,triggers.rs}` ;
  - `crates/nyris-daemon/src/composio/{mod.rs,api.rs,mcp.rs}` ;
  - `crates/nyris-daemon/src/connectors/lark/{mod.rs,socket.rs,frame.rs,api.rs}` (à côté de `slack/` de J13g) ;
  - `crates/nyris-daemon/src/webhooks/public.rs` (requêtes venues du relais) ;
  - `crates/nyris-daemon/src/bots/remote_members.rs`.
- **Relais** : `crates/nyris-relay/src/public.rs` (écoute HTTPS à certificat WebPKI, table fermée des chemins).
- **App** : `crates/nyris-app/src/bots/{google_setup.rs,tools.rs}`, `crates/nyris-app/src/settings_window/
  integrations.rs` (Google, Composio), page Appareils (entrée publique).
- **CLI** : `crates/nyris-cli/src/{google.rs,bot_tools.rs}` ; `bot_group.rs`, `bot_import.rs` (J13e) complétés.
- **Contrat** : section `// J14r` à la fin de `proto/nyris/v1/connectors.proto` (J13f), de `automations.proto` (J13c)
  et de `bots.proto` (J13d), et de `relay.proto` (J11b).

**Tech Stack :** Rust 1.100.1. **Aucun crate neuf.** Déjà au lock : `tokio-tungstenite`, `rustls`, `tokio-rustls`,
`rustls-native-certs` (J13g), `rustls-pemfile` ou l'analyse PEM de `rustls` 0.23 (relevé au Step 0 de T8), `ring`,
`prost`, `serde_json`, `base64`, `httparse`. Toute requête qui porte un jeton passe par l'appel `curl` gardé de J10e avec
le secret par stdin (J14i T3) ; toute lecture sans jeton par `net::fetch`.

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) : §5.25 en
entier, §5.21 (OAuth par boucle locale), §5.23 (`mcp exec`), §5.24 (gists), §5.29 (`google|gmail|calendar|drive|docs|
sheets|contacts`, `bot tools`, `bot composio`, `bot google-setup`), §7 J14r, §8.2 J13 (l. 465, 467, 469–472, 740, 746,
751, 755, 759, 760 ; l. 233), §8.5 (J13 §5.8), §9 décisions 21 et 22. Spec de J13 : §2 et §8 (reports). Plans amont :
J13c (`webhooks/http.rs`, signatures), J13d–J13e (bots, salles, `bot import`), J13f (moteur des connecteurs, identité,
« qui peut demander »), J13g (`slack/socket.rs`, l'exception nommée de la connexion longue), J11b (`nyris-relay`),
J11j (fédération, tunnel `peer`), J14i (`Vault`, `VaultPrompt`, `curl` par stdin), J14n (aide OAuth par boucle locale),
J14p (`mcp exec`), J14q (`shares::pack`).

**Sources (MIT) :** Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca` :
`src/main/google/` (MIME de Gmail, agenda, temps libre, jetons), `src/cli/specs/{google-read,google-write,
google-files,bot,bot-composio}.ts` (formes des commandes), `src/main/composio/`, `src/main/lark/`,
`src/main/webhooks/`. Trame de la connexion longue de Lark : SDK officiel sous MIT (`larksuite/oapi-sdk-go`, lu au Step
0 de T7). Aucun code GPL lu.

**Écart avec la spec §7 :** aucun dans l'ordre (neuf tâches). Précisions :
- **Composio servi par le démon.** Le serveur MCP `composio` est enregistré (J8d) avec la commande intégrée
  `nyris composio mcp-stdio --bot <id>` et **aucune variable** ; `nyris mcp exec composio` le lance par
  `spawn_relayed("composio", Resolved::default())` (J14p, `mcp/relay.rs`). L'enfant parle au démon par le socket
  local, le démon appelle Composio avec la clé lue au coffre. Aucun enfant ne reçoit la clé, même dans son
  environnement (plus strict que « variables résolues pour le seul serveur ») ; `nyris mcp env composio` n'affiche
  aucune variable du coffre ; un bot d'une autre machine passe par `nyris mcp connect <hôte> composio` et la clé de cet
  hôte.
- **L'entrée publique du relais a son propre certificat.** Le relais de J11b ne présente qu'une clé brute (RFC 7250),
  qu'aucun expéditeur de webhook ne sait vérifier. L'entrée publique écoute sur une seconde adresse avec un certificat
  WebPKI fourni par l'hébergeur du relais (fichiers PEM, par exemple ceux de certbot). Les requêtes voyagent jusqu'au
  démon dans une session du relais, comme celles des appareils ; le démon les analyse par `http.rs` de J13c.
- **Table fermée des chemins publics.** `public.rs` n'accepte que les préfixes de `PUBLIC_ROUTES`. J14r y met `/h/`.
  J14z y ajoutera `/mcp` et les points OAuth, **jamais** un chemin du client web : « le relais ne sert jamais de
  JavaScript » devient une propriété du code.

## Numéros (bloc de J14r dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 772 `google_status` (READ), 773 `google_client_op` (LOCAL_ONLY + app locale ; `setup` aussi pour un agent, sans secret), 774 `google_connect` (LOCAL_ONLY + geste humain local), 775 `google_account_op` (HUMAN_GESTURE), 776 `google_call` (CONTROL), 777 `bot_tools_list` (READ), 778 `bot_tools_op` (HUMAN_GESTURE), 779 `composio_events` (READ), 780 `relay_public_get` (LOCAL_ONLY), 781 `relay_public_set` (LOCAL_ONLY + geste humain local), 782 `bot_group_remote_member` (HUMAN_GESTURE) | 783 |
| `Response` | 369 `google_status`, 370 `google_connect`, 371 `google_call`, 372 `bot_tools`, 373 `composio_events`, 374 `relay_public` | — |
| `Event` | 145 `google_changed`, 146 `bot_tools_changed` | — |
| Champs ajoutés (J0–J13) | 570 `GoogleTrigger google` dans le `oneof` de la source d'un déclencheur (J13c) ; 571 `string host_id` du membre d'une salle (J13e) ; 572 `bool public_ingress` d'une route de webhook (J13c) ; 573 `string public_url` de la même route | 574…579 |
| Migration | aucune (clés de `daemon_settings`, lignes des tables de J13) | — |

Valeur `LARK` ajoutée à l'énumération des genres de connecteur de J13f (valeur d'énumération, pas de champ ; numéro
relevé au Step 0). Capacité : `connectors.extra.v1` (`CAP_CONNECTORS_EXTRA`). Codes (sortie 1) : `google_client_missing`,
`google_not_connected`, `google_scope_missing`, `google_api_failed`, `google_method_unknown`, `oauth_timeout`,
`oauth_state_mismatch`, `composio_key_missing`, `composio_failed`, `lark_failed`, `relay_public_off`,
`relay_public_cert`, `group_peer_unpaired`. Ils s'ajoutent à `exit_for`.

## Global Constraints

Toutes celles de J14a, et en plus :
- **Profil et coffre** (J14p, J14i) : `<NYRIS_HOME>` se lit `profiles::home_for(profil servi)` ; le trousseau est
  `profiles::vault_service` ; les noms du coffre de J14r portent le préfixe `connecteur/` (ajouté à la convention de
  J14i, que le contrôle syntaxique des noms admet déjà) ; scrutations Google par `power::interval` (J14t). Entrées **internes** : `Vault::set(…, kind, owner = "nyris")`, jamais résolubles par une référence `vault:<nom>`
  d'une configuration (amendement de J14i demandé : préfixes internes, refusés par `refs.rs`).
- **Aucun jeton hors du démon** : jetons Google (accès et rafraîchissement), secret du client, clé Composio,
  identifiants Lark au coffre (J14i) ; vers `curl` par stdin seulement ; jamais dans une réponse, un événement, un
  journal, `argv`, l'environnement d'un enfant, un gist.
- **Le client OAuth de Google est celui de l'utilisateur** (décision 21). Aucun identifiant du projet n'est compilé.
- **Gestes humains** : brancher un client, connecter ou déconnecter un compte, ajouter, connecter ou retirer un outil
  de bot, ouvrir l'entrée publique, ajouter un membre distant, partager un bot. Terminal marqué → 3 ; lien sans
  `HumanProof` → refus.
- **Texte de tiers non fiable** : courriels, événements, documents, messages Lark et corps de webhooks entrent dans un
  tour d'agent comme texte non fiable, avec les règles de J13f (« qui peut demander », détecteur de secrets des
  messages sortants, `outbound::filter`). Toute écriture vers un tiers (courriel envoyé, partage Drive, réponse Lark)
  passe par `Filter::scan` : un secret probable bloque.
- **Aucune écoute publique dans le démon** : les déclencheurs Google scrutent (API d'historique, `syncToken`) ; l'entrée
  publique est au relais, désactivée par défaut, par route, et **la page dit que le relais voit le corps** (décision
  22).
- **Une machine non appairée ne poste jamais dans une salle**.
- Tests : faux `curl` de J12h (réponses d'exemple de Google, Composio, Lark), faux serveur WebSocket de J13g, relais de
  test de J11b ; aucune commande réseau.

## Review Focus

1. **Un rafraîchissement OAuth qui fuit ou qui casse.** Jeton expiré pendant une scrutation, révoqué côté Google
   (`invalid_grant`), client en « mode test » dont le jeton expire après 7 jours : le compte passe à « Reconnexion
   nécessaire », aucun jeton dans le journal ni dans l'erreur. → T2 (`refresh_invalid_grant`,
   `refresh_token_never_logged`).
2. **Un courriel qui emporte un secret.** Un agent écrit `gmail send` avec une clé dans le corps ou une pièce jointe
   `.env` : refus avant `curl`. → T3 (`gmail_send_secret_blocked`, `gmail_attachment_refused`).
3. **Une boucle locale OAuth détournée.** `state` faux, deuxième redirection, port déjà pris, délai de 120 s dépassé :
   refus, écoute fermée. → T2 (`oauth_state_mismatch`, `oauth_single_use`, `oauth_timeout`).
4. **Le relais public qui sert autre chose.** Chemin `/index.html`, `/v1/client`, `/h/` sans route connue, route
   désactivée, corps de 70 Kio, `Transfer-Encoding` : refus au relais ou au démon, jamais transmis. → T8
   (`public_routes_closed`, `public_route_disabled`, `public_limits`).
5. **Un membre distant qui contourne les plafonds.** Deux machines qui se renvoient des posts : profondeur et plafond de
   J13 comptés sur l'ensemble des machines ; une machine révoquée ne poste plus. → T8 (`remote_depth_global`,
   `remote_revoked_peer_refused`).

---

### Task 1 : contrat `connectors.extra.v1`

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14r T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14r' crates/nyris-cli/tests/app_only.txt` vaut 0.
>
> **Amendement (pré-vol J14, C2)** : les lignes de portée vont dans la table unique `sensitive_requests_classified`
> (J11a1, règle de J14a) ; le nom `j14x_requests_classified` du plan n'est que le filtre `cargo test` de ces lignes.
>
> **Amendement (pré-vol J14, C3)** : les entrées internes (préfixes `nyris.`, `forge/`, `proxy/`, `navigateur/`,
> `connecteur/`, `voix/`, `notify/`, ou `owner = "nyris"`) ne sont jamais résolues par une référence `vault:<nom>` :
> `refs::resolve` de J14i répond `vault_not_found` comme pour un nom absent ; le code interne les lit par
> `Vault::read` avec un nom littéral ; leur saisie passe par `VaultPrompt` (un `VaultSet` sous un nom interne n'est
> admis qu'en réponse à une invite ouverte par le démon pour ce nom).
>
> **Amendement (pré-vol J14, C8)** : `oauth_timeout` et `oauth_state_mismatch` sont ceux de J14n : aucune ligne de
> plus dans `exit_for`.

**Files :** Modify `proto/nyris/v1/{connectors.proto,automations.proto,bots.proto,relay.proto,daemon.proto}`,
`crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/output.rs` ; Test : tests de `nyris-protocol`.

**Interfaces :**
- Consumes : table de J14a ; `(nyris.scope)` ; messages de J13c, J13d, J13e, J13f, J11b.
- Produces :
  - `connectors.proto`, section `// J14r` :
    - `GoogleAccount { string email = 1; repeated string scopes = 2; bool needs_reconnect = 3; bool is_default = 4;
      repeated string bots = 5; }` ;
    - `GoogleStatus {}` → `GoogleStatusResult { bool client_present = 1; string client_id = 2; repeated GoogleAccount
      accounts = 3; GoogleSetupState setup = 4; }` (`client_id` n'est pas un secret ; le secret du client n'apparaît
      jamais) ;
    - `GoogleSetupState { string step = 1; string detail = 2; bool needs_user = 3; string failure = 4; }` (étapes :
      `project`, `apis`, `consent`, `client`, `secret`, `connect`, `done`) ;
    - `GoogleClientOp { oneof op { string import_path = 1; string export_path = 2; bool clear = 3; GoogleSetup setup =
      4; } }` ; `GoogleSetup { string action = 1; string key = 2; string value = 3; }` (`start`, `show`, `step`,
      `set`, `answer`, `need-user`, `done`, `fail` d'Orca ; `set` de `client_secret` refusé : il ouvre `VaultPrompt`) ;
    - `GoogleConnect { repeated string scopes = 1; }` → `GoogleConnectResult { string auth_url = 1; uint32 port = 2;
      int64 expires_at_ms = 3; }` ;
    - `GoogleAccountOp { string email = 1; oneof op { bool disconnect = 2; bool set_default = 3; string assign_bot =
      4; string unassign_bot = 5; } }` ;
    - `GoogleCall { string account = 1; string service = 2; string method = 3; string params_json = 4; }` →
      `GoogleCallResult { string result_json = 1; }` (`service` ∈ `gmail`, `calendar`, `drive`, `docs`, `sheets`,
      `contacts` ; `method` dans la table fermée de T3–T4, sinon `google_method_unknown`) ;
    - `BotTool { string app = 1; bool connected = 2; string account_label = 3; }` ; `BotToolsList { string bot_id = 1;
      }` → `BotToolsResult { repeated BotTool tools = 1; bool composio_key_present = 2; string connect_url = 3; }` ;
    - `BotToolsOp { string bot_id = 1; string app = 2; oneof op { bool add = 3; bool connect = 4; bool remove = 5; } }`
      ;
    - `ComposioEvents { uint32 limit = 1; }` → `ComposioEventsResult { repeated ComposioEvent events = 1; }`,
      `ComposioEvent { string app = 1; string trigger = 2; int64 at_ms = 3; string summary = 4; }` ;
    - `GoogleChanged { string email = 1; }`, `BotToolsChanged { string bot_id = 1; }` ;
  - `automations.proto` : `GoogleTrigger { string account = 1; oneof on { GmailTrigger gmail = 2; CalendarTrigger
    calendar = 3; } }`, `GmailTrigger { string query = 1; string label = 2; }`, `CalendarTrigger { string calendar_id
    = 1; uint32 minutes_before = 2; bool new_invite = 3; }` ; champ 570 ; route de webhook : 572 `public_ingress`, 573
    `public_url` ;
  - `bots.proto` : 571 `host_id` du membre ; `BotGroupRemoteMember { string group_id = 1; string host_id = 2; string
    bot_id = 3; bool remove = 4; }` ;
  - `relay.proto` : `RelayPublic { bool enabled = 1; string bind = 2; string public_host = 3; repeated string
    routes_enabled = 4; string cert_state = 5; }` ; `RelayPublicGet {}`, `RelayPublicSet { RelayPublic value = 1; }` ;
    message de contrôle relais → hôte `RelayPublicIncoming { bytes session = 1; string route_id = 2; string kind = 3;
    }` (section `// J14r` du protocole de contrôle de J11b) ;
  - `daemon.proto` : variantes 772…782, 369…374, 145…146, portées du tableau ; `CAPABILITIES` gagne
    `connectors.extra.v1` ;
  - `output.rs` : les codes de la section Numéros.
- [ ] **Step 0 :** `grep -n` de 772…782, 369…374, 145…146 dans `daemon.proto` et de 570…573 dans les messages visés →
  libres ; valeur libre de l'énumération des genres de connecteur ; aide OAuth de J14n et `mcp exec` de J14p présents
  (sinon arrêt : plan amont manquant).
- [ ] **Step 1 : tests rouges** : `j14r_requests_classified` ; `google_messages_no_secret_field` (réflexion : aucun
  champ `secret`, `token`, `refresh` dans `// J14r`) ; `public_route_message_roundtrip`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -- --test-threads=3 j14r_ google_messages
  public_route_message` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; `every_request_has_explicit_scope` ; clippy du workspace ; clippy Windows du
  démon.
- [ ] **Step 5 :** commit « connecteurs : contrat connectors.extra.v1 ».

### Task 2 : `google-setup`, client de l'utilisateur, OAuth de Google

> **Amendement (pré-vol J14, C5)** : pas d'export du `client_secret` : la page dit « Gardez le fichier JSON téléchargé
> depuis Google Cloud ; il se télécharge de nouveau depuis la console ». Aucune valeur du coffre dans un fichier en
> clair (J14i).

**Files :** Create `crates/nyris-daemon/src/google/{mod.rs,client.rs,setup.rs,oauth.rs}`,
`crates/nyris-app/src/bots/google_setup.rs`, `crates/nyris-daemon/tests/google.rs`, `crates/nyris-cli/src/google.rs`
; Modify `crates/nyris-daemon/src/{lib.rs,server.rs}`, `crates/nyris-daemon/src/net/mod.rs` (usage `Google`),
`crates/nyris-app/src/settings_window/integrations.rs`, `crates/nyris-cli/src/{main.rs,bot.rs}` ; Test : modules,
`tests/google.rs`, CLI.

**Interfaces :**
- Consumes : aide OAuth de J14n (PKCE S256, écoute à usage unique sur `127.0.0.1:<port libre>`, `httparse`, 120 s ;
  noms relevés au Step 0) ; `Vault::{set, read, delete}` ; `VaultPrompt` (J14i) ; `curl` gardé avec secret par stdin.
- Produces :
  - `client.rs` : `pub(crate) fn parse_client_json(bytes: &[u8]) -> Result<(String /* id */, Zeroizing<String> /*
    secret */), v1::Error>` (pur : fichier `client_secret_*.json` de la console, clé `installed` seulement ; `web` →
    refus « Choisissez le type Application de bureau ») ; import → `google.client_id` dans `daemon_settings`, secret au
    coffre (`connecteur/google/client_secret`) ; export → fichier choisi par l'humain, 0600, même forme (geste humain local) ;
  - `setup.rs` : machine d'états de l'assistant (`GoogleSetupState`, étapes du §1) gardée dans `daemon_settings`, pilotée
    par l'app ou par un agent par `bot google-setup start|show|step|set|answer|need-user|done|fail` ; chaque étape a son
    texte (projet Google Cloud, API à activer : Gmail, Calendar, Drive, Docs, Sheets, People ; écran de consentement
    interne ou en test, avec la phrase « En mode test, Google retire l'accès après 7 jours : reconnectez-vous ou
    publiez l'app » *à vérifier au Step 0* ; identifiant d'application de bureau) ; `set client_secret` → `VaultPrompt`
    dans l'app ;
  - `oauth.rs` : `pub(crate) const SCOPES: &[(&str /* service */, &str /* portée */)]` (lecture et écriture de Gmail,
    Agenda, Drive, Docs, Sheets ; contacts en lecture) ; `pub(crate) async fn connect(state, scopes) ->
    v1::GoogleConnectResult` (URL d'autorisation `accounts.google.com/o/oauth2/v2/auth` avec `access_type=offline`,
    `prompt=consent`, PKCE, `state` aléatoire ; l'app ouvre l'URL dans le navigateur par défaut) ; échange du code et
    rafraîchissement par `POST https://oauth2.googleapis.com/token` (curl gardé, corps par stdin) ; jetons au coffre
    (`connecteur/google/<sub>/refresh`, `sub` : identifiant numérique du compte Google, car `+` d'une adresse est refusé par les noms du coffre, accès en cache 60 s de J14i) ; `invalid_grant` → `needs_reconnect` et `GoogleChanged` ;
    adresse du compte lue par `userinfo` ;
  - `net/mod.rs` : usage `Google` (hôtes `accounts.google.com`, `oauth2.googleapis.com`, `www.googleapis.com`,
    `gmail.googleapis.com`, `docs.googleapis.com`, `sheets.googleapis.com`, `people.googleapis.com`) ;
  - CLI : `nyris google status|client import <fichier>|client export <fichier>|connect|disconnect <compte>|default
    <compte>|bot <bot> <compte>` ; `nyris bot google-setup <action> [clé] [valeur]` ;
  - `google_setup.rs` (app) : assistant pas à pas, liens vers la console, « Importer le fichier client », « Connecter
    un compte » ; page Intégrations > Google : comptes, portées, « Reconnecter », « Déconnecter ».
- [ ] **Step 0 :** noms de l'aide OAuth de J14n ; documentation de Google (Context7 ou docs officielles) : points OAuth,
  durée des jetons en mode test, portées exactes ; notés au rapport.
- [ ] **Step 1 : tests rouges** : `client_json_installed_only` ; `setup_state_machine` (chaque action, `set
  client_secret` → `VaultPrompt`) ; `oauth_state_mismatch`, `oauth_single_use`, `oauth_timeout` (aide de J14n et faux
  navigateur) ; `token_exchange_via_stdin` (faux `curl` : code et secret dans stdin seulement) ;
  `refresh_invalid_grant` ; `refresh_token_never_logged` ; `client_export_human_only` (terminal marqué → 3) ;
  `google_status_no_secret`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -- --test-threads=3 client_json setup_state oauth_
  token_exchange refresh_ client_export google_status` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « Google : client de l'utilisateur, assistant et OAuth ».

### Task 3 : Gmail, Agenda, Contacts

**Files :** Create `crates/nyris-daemon/src/google/{api.rs,gmail.rs,mime.rs,calendar.rs,contacts.rs}` ; Modify
`crates/nyris-daemon/src/google/mod.rs`, `crates/nyris-cli/src/google.rs`, `crates/nyris-cli/guides/nyris-cli/
google.md` (neuf) ; Test : modules, `tests/google.rs`, CLI.

**Interfaces :**
- Consumes : jeton d'accès (T2) ; `Filter::{scan, attachment_refused}` (J13a) ; `activity_feed::record` (J10c).
- Produces :
  - `api.rs` : `pub(crate) async fn call(state, account, method: &str, url: &str, body: Option<Value>) ->
    Result<Value, v1::Error>` (curl gardé ; 401 → un rafraîchissement puis un essai ; 403 → `google_scope_missing`
    avec la portée manquante ; 429 et 5xx → attente bornée de J10e ; message d'erreur de Google coupé à 300 signes) ;
    `pub(crate) fn dispatch(service, method, params) -> Result<Op, v1::Error>` : **table fermée** des méthodes ;
  - `gmail.rs` : `search` (`q`, 50 au plus), `read` (en-têtes, texte brut préféré, HTML réduit en texte, pièces
    listées), `draft`, `send`, `archive`, `label`, `mark-read` ; `mime.rs` : `pub(crate) fn build(msg: &Outgoing) ->
    Vec<u8>` (pur : RFC 5322, en-têtes repliés, noms encodés RFC 2047, pièces en base64, `Content-Type` déduit) ;
    `send` et `draft` passent le corps et les pièces par `Filter::scan` et `attachment_refused` avant `curl` ;
  - `calendar.rs` : `list`, `get`, `create`, `update`, `delete`, `respond`, `suggest-time` (créneaux libres par
    `freeBusy`, fenêtre de 14 jours au plus) ;
  - `contacts.rs` : `find` (People API, lecture) ;
  - chaque écriture laisse une ligne dans le fil d'activité (compte, service, méthode ; jamais le contenu) ;
  - CLI : `nyris gmail search|read|draft|send|archive|label|mark-read`, `nyris calendar list|get|create|update|delete|
    respond|suggest-time`, `nyris contacts find` (formes et options d'Orca, `--account`, sortie JSON de J8).
- [ ] **Step 1 : tests rouges** : `mime_build_golden` (sujet accentué, deux pièces) ; `gmail_search_read`
  (réponses d'exemple) ; `gmail_send_secret_blocked` ; `gmail_attachment_refused` ; `calendar_suggest_time` ;
  `contacts_find` ; `method_table_closed` (`gmail delete` → `google_method_unknown`) ; `scope_missing_message` ;
  `google_write_logged_without_content`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 mime_ gmail_ calendar_ contacts_ method_table scope_missing google_write` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « Google : Gmail, Agenda, Contacts ».

### Task 4 : Drive, Docs, Sheets et CLI

**Files :** Create `crates/nyris-daemon/src/google/{drive.rs,docs.rs,sheets.rs}` ; Modify `crates/nyris-daemon/src/
google/{api.rs,mod.rs}`, `crates/nyris-cli/src/google.rs`, `crates/nyris-cli/guides/nyris-cli/google.md` ; Test :
modules, CLI.

**Interfaces :**
- Consumes : `api::call`, `dispatch` (T3).
- Produces :
  - `drive.rs` : `search`, `list`, `read` (Docs, Sheets et Slides exportés en texte ou CSV ; autres fichiers 10 Mio au
    plus, écrits dans un fichier choisi), `upload` (fichier local de l'espace, passé par `attachment_refused` et
    `Filter::scan` s'il est texte ; envoi multipart par `curl -F` avec le chemin, jamais le contenu dans `argv`),
    `mkdir`, `move`, `share` (lecteur ou rédacteur, adresse donnée ; « tout le monde avec le lien » refusé à un agent :
    geste humain) ;
  - `docs.rs` : `read` (texte), `create`, `append`, `replace`, `comment` ;
  - `sheets.rs` : `create`, `read` (plage A1), `write`, `append`, `upsert` (ligne trouvée par une colonne clé) ;
  - CLI : `nyris drive …`, `nyris docs …`, `nyris sheets …` (formes d'Orca).
- [ ] **Step 1 : tests rouges** : `drive_export_kinds` ; `drive_upload_path_not_argv_content` ; `drive_share_anyone_
  needs_human` ; `docs_replace_request_shape` ; `sheets_upsert_finds_row` ; CLI `google_cli_json_forms`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 drive_ docs_ sheets_ google_cli` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « Google : Drive, Docs, Sheets et CLI ».

### Task 5 : déclencheurs Google

**Files :** Create `crates/nyris-daemon/src/google/triggers.rs` ; Modify `crates/nyris-daemon/src/triggers/mod.rs`
(J13c), `crates/nyris-app/src/automations/` (éditeur de déclencheur : sources « Gmail » et « Agenda », fichiers
relevés au Step 0) ; Test : `#[cfg(test)]`, `crates/nyris-daemon/tests/triggers.rs`.

**Interfaces :**
- Consumes : moteur des déclencheurs de J13c (scrutation, état par déclencheur, dédoublonnage) ; `GoogleTrigger` (T1) ;
  intervalles multipliés par le profil d'activité de fond (J14t, s'il est fusionné ; sinon 1).
- Produces :
  - Gmail : point de départ `historyId` du profil à la création ; `users.history.list` toutes les 2 min (`messageAdded`)
    ; chaque message neuf filtré par `query` (évaluée par `users.messages.list` restreint aux identifiants neufs) ou
    `label` ; `historyId` trop vieux (404) → nouveau point de départ et un avis, jamais une rafale ;
  - Agenda : `events.list` avec `syncToken` toutes les 5 min ; `new_invite` (événement neuf dont l'utilisateur est
    invité) ; `minutes_before` (minuterie interne recalculée à chaque synchronisation, jamais deux fois par événement) ;
    `410 Gone` → synchronisation complète ;
  - la charge utile du tour (expéditeur, sujet, extrait de 2 000 signes, ou titre et heure) entre comme texte non
    fiable de J13f ; un compte en `needs_reconnect` suspend ses déclencheurs avec un avis « Besoin de vous ».
- [ ] **Step 1 : tests rouges** : `gmail_history_new_message_fires_once` ; `gmail_history_expired_resets` ;
  `calendar_sync_token_gone` ; `calendar_minutes_before_once` ; `trigger_payload_untrusted` ;
  `reconnect_suspends_triggers`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  gmail_history calendar_ trigger_payload reconnect_suspends` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « Google : déclencheurs sur courriel et événement ».

### Task 6 : Composio et `bot tools`

**Files :** Create `crates/nyris-daemon/src/composio/{mod.rs,api.rs,mcp.rs}`, `crates/nyris-app/src/bots/tools.rs`,
`crates/nyris-cli/src/bot_tools.rs`, `crates/nyris-daemon/tests/composio.rs` ; Modify `crates/nyris-daemon/src/
{lib.rs,server.rs}`, enregistrement du serveur `composio` (J8d, sans variable),
`crates/nyris-daemon/src/net/mod.rs` (usage `Composio`), `crates/nyris-cli/src/{main.rs,bot.rs}` ; Test : modules,
`tests/composio.rs`, CLI.

**Interfaces :**
- Consumes : `spawn_relayed(server, env: Resolved) -> Result<RelaySession, v1::Error>`, `nyris mcp exec|connect|env`
  (J14p, `mcp/relay.rs`, requêtes 752–754) ; `Vault` (`connecteur/composio/api_key`, saisie par `VaultPrompt`) ; dossiers des bots (J13d).
- Produces :
  - `api.rs` : appels Composio par curl gardé (clé par stdin, en-tête par `--expand-header`) : outils d'une
    application, connexion d'un compte (URL de redirection rendue à l'humain), exécution d'un outil, événements ;
    chemins et version de l'API relevés au Step 0 ;
  - `mcp.rs` : serveur MCP intégré : `nyris mcp exec composio` → `spawn_relayed("composio", Resolved::default())`
    lance `nyris composio mcp-stdio --bot <id>`, qui relaie JSON-RPC (stdio) au démon par le socket local ; `tools/list` = outils des applications **connectées pour ce bot** ; `tools/call` →
    `api::execute` ; la clé ne quitte jamais le démon ; l'entrée MCP du bot (J13d) pointe vers cette commande ;
  - `mod.rs` : `BotToolsList`, `BotToolsOp` (`add` inscrit l'application au bot ; `connect` rend `connect_url` que
    l'app ouvre ; `remove`), `ComposioEvents` ; clé absente → `composio_key_missing` « Ajoutez votre clé Composio dans
    Réglages > Intégrations » ;
  - CLI : `nyris bot tools [<bot>]`, `bot tools add|connect|rm <bot> <app>`, `nyris bot composio setup` (ouvre la saisie
    de la clé dans l'app) et `bot composio events` ;
  - `tools.rs` (app) : onglet « Outils » d'un bot : applications, état, « Connecter », « Retirer ».
- [ ] **Step 0 :** documentation de Composio (Context7) : version de l'API, chemins, forme des outils et des
  connexions ; hôte(s) pour l'usage `Composio`.
- [ ] **Step 1 : tests rouges** : `composio_key_never_in_child` (environnement et `argv` de l'enfant `mcp exec`
  relevés : aucune clé) ; `composio_mcp_env_empty` (`nyris mcp env composio` : aucune
  variable du coffre) ; `connector_entries_owner_nyris` ; `composio_tools_list_per_bot` ; `composio_call_roundtrip` (faux `curl`) ;
  `bot_tools_op_needs_human` ; `composio_key_missing_said` ; `composio_events_list`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 composio_ bot_tools` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « bots : outils Composio par le démon, clé au coffre ».

### Task 7 : connecteur Feishu / Lark

**Files :** Create `crates/nyris-daemon/src/connectors/lark/{mod.rs,socket.rs,frame.rs,api.rs}`,
`crates/nyris-daemon/tests/lark.rs` ; Modify `crates/nyris-daemon/src/connectors/mod.rs`, `crates/nyris-app/src/
bots/connectors.rs` (formulaire Lark), `crates/nyris-daemon/src/net/mod.rs` (usage `Lark`) ; Test : modules,
`tests/lark.rs` (faux serveur WebSocket).

**Interfaces :**
- Consumes : moteur des connecteurs de J13f (`engine.rs`, `access.rs`, `identity.rs`, `output.rs`) ; connexion longue
  de J13g (`tokio-tungstenite` sur `tokio-rustls`, exception nommée « connexion sortante longue ») ; `Vault`
  (`connecteur/lark/<connecteur>/app_secret`).
- Produces :
  - `api.rs` : jeton `tenant_access_token` par `POST …/open-apis/auth/v3/tenant_access_token/internal` (curl gardé,
    secret par stdin, gardé en mémoire jusqu'à son expiration) ; envoi `POST …/open-apis/im/v1/messages` ; domaines
    `open.feishu.cn` et `open.larksuite.com` selon le choix « Feishu » ou « Lark » ;
  - `socket.rs` : point de la connexion longue demandé à l'API (chemin relevé au Step 0), URL gardée en mémoire seulement
    ; boucle de lecture, pings, reprise avec attente croissante (1 s à 60 s) ;
  - `frame.rs` (pur) : `pub(crate) fn decode(bytes) -> Result<Frame, FrameError>` et `encode` : trame protobuf du SDK
    (méthode, en-têtes, charge utile, découpage en morceaux recollés par `message_id`) ; accusé envoyé **avant**
    traitement, comme Slack ;
  - `mod.rs` : genre `LARK` dans le moteur de J13f ; messages entrants `im.message.receive_v1` → tour de bot avec les
    règles « qui peut demander » et le texte non fiable ; réponses passées par `Filter::scan`.
- [ ] **Step 0 :** format de la trame et chemin du point de connexion dans `larksuite/oapi-sdk-go` (MIT), notés au
  rapport.
- [ ] **Step 1 : tests rouges** : `frame_roundtrip`, `frame_chunks_reassembled` ; `lark_ack_before_processing` ;
  `lark_message_turn` (faux serveur → tour → réponse par faux `curl`) ; `lark_reply_secret_blocked` ;
  `lark_secret_never_logged` ; `lark_reconnect_backoff`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  frame_ lark_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « connecteurs : Feishu et Lark par connexion longue ».

### Task 8 : entrée publique des webhooks par le relais, membres distants d'une salle, partage d'un bot

**Files :** Create `crates/nyris-relay/src/public.rs`, `crates/nyris-daemon/src/webhooks/public.rs`,
`crates/nyris-daemon/src/bots/remote_members.rs` ; Modify `crates/nyris-relay/src/{main.rs,lib.rs,splice.rs,
limits.rs}`, `crates/nyris-daemon/src/link/relay_client.rs` (J11b), `crates/nyris-daemon/src/webhooks/{mod.rs,
http.rs}` (J13c), `crates/nyris-daemon/src/bots/groups.rs` (J13e), `crates/nyris-daemon/src/orch/federation/
{peer.rs,mail.rs}` (J11j), `crates/nyris-daemon/src/shares/pack.rs` (J14q, sorte `BOT`), `crates/nyris-daemon/src/
bots/import/plan.rs` (J13e, URL de gist), `crates/nyris-app/src/settings_window/devices.rs` (entrée publique),
`docs/relay.md` ; Test : `crates/nyris-relay/tests/relay.rs`, `crates/nyris-daemon/tests/{webhooks.rs,bots.rs}`.

**Interfaces :**
- Consumes : `Routes`, `splice` (J11b) ; `http::read_request`, vérification de signature et registre (J13c) ;
  salles, profondeur et plafond (J13e) ; tunnel `peer` (J11j) ; `pack` (J14q).
- Produces :
  - `nyris-relay` : options `--public-bind <ip>:<port> --public-cert <pem> --public-key <pem>` ; certificat relu à
    chaque `SIGHUP` et chaque jour ; sans ces options, aucune écoute publique ;
  - `public.rs` (relais, pur pour la table) : `pub const PUBLIC_ROUTES: &[(&str /* préfixe */, PublicKind)]` = `[("/h/",
    Webhook)]` ; `pub fn route(path: &str) -> Option<(RouteId, PublicKind)>` (forme `/h/<route 32 hex>/<reste>` ; tout
    autre chemin → `404` sans corps) ; requête acceptée → session du relais vers l'hôte de la route
    (`RelayPublicIncoming`, puis `/v1/accept` comme une session d'appareil), octets HTTP bruts recopiés ; limites :
    en-têtes 8 Kio, corps 64 Kio, 10 s, 20 requêtes par minute et par adresse, 16 sessions publiques par route ;
    `Origin` présente → `403` ;
  - `webhooks/public.rs` (démon) : session publique acceptée seulement si `relay_public.enabled` et la route a
    `public_ingress` ; requête lue par `http::read_request` (mêmes règles que J13c), `Host` égal au `public_host`
    déclaré, chemin `/h/<route>/<id>/<clé>` réduit à `/hooks/<id>/<clé>`, signature vérifiée par J13c ; route
    désactivée → `404` ;
  - page Appareils > « Entrée publique » : interrupteur, hôte public, état du certificat, routes ouvertes une par une,
    texte fixe « Le relais termine TLS : il voit le corps des webhooks qu'il reçoit. N'ouvrez que des routes dont les
    corps viennent de services tiers. » ; `RelayPublicSet` (geste humain local) ;
  - `remote_members.rs` : `BotGroupRemoteMember` (geste humain) ; un membre `host_id` + `bot_id` d'une machine **appairée**
    (ligne `devices` active, sinon `group_peer_unpaired`) ; un post de la salle vers un membre distant voyage par le
    tunnel `peer` (message de courrier de J11j, sorte `group_post`) avec `depth` et le compte du plafond ; le démon qui
    reçoit applique la profondeur et le plafond **reçus** plus les siens ; machine révoquée → posts refusés ;
  - partage d'un bot : `pack(BOT, dossier)` exclut `memory/`, les fichiers de connecteurs et toute valeur `vault:`
    résolue ; `bot import <URL de gist>` passe par `install::fetch` de J14q puis le plan d'import de J13e.
- [ ] **Step 1 : tests rouges** : relais `public_routes_closed` (`/`, `/index.html`, `/v1/client`, `/mcp` → 404) ;
  `public_limits` (corps de 70 Kio, `Transfer-Encoding`, `Origin`) ; `public_off_without_cert` ; démon
  `public_route_disabled` ; `public_host_mismatch` ; `public_webhook_e2e` (relais de test → démon → signature → lancement)
  ; `remote_member_needs_paired` ; `remote_depth_global` ; `remote_revoked_peer_refused` ; `bot_share_excludes_memory`
  ; `bot_import_from_gist`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon -p nyris-relay` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-relay -p nyris-daemon -- --test-threads=3 public_
  remote_ bot_share bot_import_from_gist` → FAIL.
- [ ] **Step 3 :** implémenter ; `docs/relay.md` : section « Entrée publique » (certbot, `--public-*`, phrase sur les
  corps).
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « relais : entrée publique des webhooks ; salles : membres distants ; partage d'un bot ».

### Task 9 : bout en bout, grille UX de J14h, `features.md`

**Files :** Modify `crates/nyris-daemon/tests/{google.rs,composio.rs,lark.rs,webhooks.rs}`, `docs/ux-pass.md`,
`docs/features.md`, `crates/nyris-cli/guides/nyris-cli/{bot.md,google.md}` ; Test : tests de bout en bout.

**Interfaces :**
- Consumes : tout le plan.
- Produces : tests de bout en bout, lignes de `docs/ux-pass.md`, lignes cochées.
- [ ] **Step 1 : tests** : `google_e2e` (assistant → import du client → connexion par faux navigateur → `gmail search`
  → déclencheur → tour de bot) ; `composio_e2e` ; `lark_e2e` ; `relay_public_e2e` ; `tokens_never_in_messages`
  (réflexion sur toutes les réponses et tous les événements après ces parcours : aucun jeton, secret ni clé) ;
  `capability_gates_j14r`.
- [ ] **Step 2 :** grille de J14h sur l'assistant Google, la page Intégrations, l'onglet Outils, le formulaire Lark et
  l'entrée publique ; une ligne par écran dans `docs/ux-pass.md`.
- [ ] **Step 3 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (suite complète, une fois) ; clippy du workspace
  ; clippy Windows du démon.
- [ ] **Step 4 :** `docs/features.md` (tableau ci-dessous) ; publication RC.
- [ ] **Step 5 :** commit « bots et connecteurs : bout en bout et features.md ».

## `docs/features.md` : lignes de J14r

| Ligne (texte) | Tâche | Après J14r |
|---|---|---|
| 465 `bot … tools|tools add|connect|rm` (partie outils) | T6 | `[x]` si J13 a fait le reste |
| 467 `bot composio setup|events` et `bot google-setup …` | T2, T6 | `[x]` |
| 469 `google status|client import|client export|connect|disconnect|default|bot` | T2 | `[x]` |
| 470 `gmail search|read|draft|send|archive|label|mark-read` | T3 | `[x]` |
| 471 `calendar list|get|create|update|delete|respond|suggest-time` | T3 | `[x]` |
| 472 `drive …`, `docs …`, `sheets …`, `contacts find` | T3, T4 | `[x]` |
| 740 salles de bots (partie membres distants) | T8 | `[x]` |
| 746 outils de bot par Composio | T6 | `[x]` |
| 751 connecteur Feishu / Lark | T7 | `[x]` |
| 755 connecteur Google, déclencheurs | T2–T5 | `[x]` (« client OAuth de l'utilisateur ») |
| 759 webhooks (partie entrée publique) `[cloud]` | T8 | `[x]` (« par `nyris-relay` auto-hébergé ; le relais voit les corps ») |
| 760 artefacts publics (partie bot) `[cloud]` | T8 | `[x]` avec J14q (« gists secrets ») |
| Report J5 l. 233 (rafraîchissement OAuth, Google) | T2 | annoté « J14r T2 » |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Préfixes `/mcp` et OAuth ajoutés à `PUBLIC_ROUTES` (jamais de chemin du client web) | J14z |
| Connexion des outils et partage d'un bot sur le téléphone (requêtes 777, 778 ; HUMAN_GESTURE avec `HumanProof`) | J14u, J14v |
| Recettes de bots (Google, Composio, Lark, webhooks publics) | J14w |
| Chaînes de J14r dans les neuf autres langues | J14y |

## Self-review

- **Couverture** : §5.25 → Google et son assistant (T2), API et CLI (T3, T4), déclencheurs par scrutation (T5),
  Composio par le relais MCP à secrets (T6), Lark (T7), entrée publique avec la phrase sur les corps, partage d'un bot,
  membres distants (T8). Reports de J13 : les cinq (Composio, Lark, Google, webhook public, membres distants) ont leur
  tâche.
- **Gestes humains** : client, connexion, comptes, outils, entrée publique, membres distants, partage Drive public,
  partage d'un bot : chacun testé (terminal marqué → 3).
- **Types** : `GoogleCall` (T1 → T3, T4) ; `PUBLIC_ROUTES` (T8, repris par J14z) ; `pack(BOT)` (J14q → T8).
- **Numéros** : 11 requêtes sur 12, 6 réponses, 2 événements, 4 champs : dans le bloc.
