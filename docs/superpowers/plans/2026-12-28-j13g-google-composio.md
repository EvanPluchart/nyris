# J13g — Google et Composio, relais d'outils : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** septième des neuf plans de J13 (**… (J13g ∥ J13h) → J13i**). J13g (11 tâches) part de `main` après la
fusion de J13c et J13d, en parallèle de J13h. Il donne aux bots Gmail, l'agenda, Drive, Docs, Sheets et Contacts avec
le client OAuth du propriétaire, les déclencheurs courrier et agenda, et les outils Composio par un relais MCP en stdio
qui garde la clé dans le démon.

**Portées (réconciliation du 2026-12-28, spec §12.1).** Chaque tâche de ce plan qui branche une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J13G`), variante par variante selon la table
du §12.1 de la spec, avec sa ligne de `scope_rule_exhaustive` et un cas de `tests/link.rs` (lien `read` : une lecture
permise, une écriture `scope_denied`).

**Goal :** contre un faux Google, l'humain importe son client, se connecte (PKCE, écoute locale fermée après usage) ;
un bot écrit un brouillon ; son `send` devient une carte ; un nouveau courriel lance l'automatisation qui l'écoute ;
un appel d'outil Composio passe par le relais sans que la clé quitte le démon.

**Architecture :**
- **Démon** : `google/{mod.rs,oauth.rs,loopback.rs,client.rs,gmail.rs,calendar.rs,files.rs,contacts.rs,setup.rs,
  triggers.rs}` ; `tools/{mod.rs,composio.rs,relay.rs}` ; `db/google.rs`.
- **CLI** : `crates/nyris-cli/src/{google.rs,gmail.rs,calendar.rs,files.rs,tools_relay.rs}` ; `bot composio`, `bot
  tools`, `bot google-setup`.
- **App** : `settings_window/google.rs` (assistant), `bots/tools.rs` (Composio, outils), cartes d'envoi.

**Tech Stack :** Rust 1.100.1, tokio 1.54, `httparse` (écoute OAuth), `sha2`, `base64`, `getrandom` (vérificateur
PKCE, `state`), `serde_json`, gpui, gpui-kit. Aucun crate neuf.

**Spec :** §5.23 en entier ; §5.24 en entier ; §5.8 (filtres Gmail et Agenda) ; §5.2 (deux voies d'entrée au coffre) ;
§5.4 (configuration MCP stricte) ; §5.16 (sortie) ; §5.27 (374–379, 175, 176) ; §5.30 (verbes) ; §10 Q2, Q3.

**Sources (MIT) :** Orca `src/main/google/*` (PKCE, boucle locale, portées, état par service, signature « demandé par »),
`src/shared/google/google-scopes.ts`, `src/shared/automation-google-triggers.ts`, `src/main/google/
google-trigger-runtime.ts` (60 s, reprises), `src/main/composio/*` (`v3.1`, utilisateur par bot, serveur MCP de
session, attente 2 s / 10 min), `src/main/bots/tool-relay/*` (relais, ici en stdio). Crédit en tâche 11.

**Écarts du plan avec la spec :** aucun.

## Carte du parallélisme

| Phase | Voie | Tâches | Fichiers |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{bots,daemon,automations}.proto` |
| 2 | **D1** | 2, 3, 4, 5, 6 | `nyris-daemon/src/google/*` |
| 2 | **D2** | 7, 8 | `nyris-daemon/src/tools/*`, `nyris-cli/src/tools_relay.rs` |
| 3 | **A** + **C** | 9, 10 | app, CLI |
| 4 | seule | 11 | bout en bout |

## Numéros

Colonne J13g : `Request` 374 `google_account_op`, 375 `gmail_op`, 376 `calendar_op`, 377 `files_op`, 378 `contacts_op`,
379 `tools_op` ; `Response` 175 `google_reply`, 176 `tools_reply` ; `BotReply.result` 70–99 ; `ConnectorsChanged.kinds`
`google`, `tools` ; `NeedsYouPayload` 9 `send` ; `Trigger.google` (champ 11, posé par J13c) ; capacités `google.v1`,
`bots.tools.v1`.

## Global Constraints

**Google** (§5.23) : client du propriétaire importé, secret au coffre après la carte de confirmation (§5.2) ; PKCE S256
+ `state`, redirection `http://127.0.0.1:<port>/oauth`, écoute 5 min, une connexion ; jeton de rafraîchissement au
coffre, jeton d'accès en mémoire ; portées par choix, mot pour mot ; état par service ; par bot : coupé par défaut,
comptes permis ; verbes et limites (14 jours, 49 personnes) ; REST par `curl`, 20 s ; « depuis un chat sans humain,
`gmail send`, `drive share`, `calendar delete|respond` et toute invitation à d'autres personnes ne partent pas : ils
deviennent une carte » ; signature « demandé par <nom> via <bot> » ; déclencheurs : History API (`historyId`, réamorcé
sans rien déclencher), `from` seulement si DMARC « pass », `syncToken`, minuteries `minutes_before`, cadence 60 s
seulement si une règle active existe, reprises 60 s / 5 min / ×2 / 30 min ; contenu d'un courriel = entrée de tiers.
**Composio** (§5.24) : clé au coffre ; utilisateur `nyris-bot-<id>` ; serveur MCP de session ; « l'agent n'atteint
Composio que par un relais MCP en stdio » (`nyris tools-relay <grant>`) ; jeton du chat vérifié, `grant` lié au bot et
au chat ; 16 Mio ; `Mcp-Session-Id` par `grant` ; connexion d'application par carte de l'app, 2 s jusqu'à 10 min ;
événements Composio non repris (`[cloud]`) ; outils MCP distants à en-têtes au coffre, outils en commande sans secret.
**Secrets** : aucune valeur dans `argv`, journal, réponse ; `Debug` sans valeur (`GoogleClientImport`, `ToolHeader`).
**Machine et tests** : portes de J13a ; faux Google (OAuth, Gmail, Calendar, Drive) et faux Composio sur `fake_http.rs`
par les `Seams` (`endpoint.google_oauth`, `endpoint.google_api`, `endpoint.composio`).

## Review Focus

1. **Écoute OAuth** : `127.0.0.1` seulement, fermée après une connexion ou 5 min, `state` faux refusé. → T3
   (`loopback_binds_localhost_only`, `loopback_closes_after_one`, `state_mismatch_refused`).
2. **Envoi sans humain** → carte, jamais d'envoi direct. → T4 (`send_from_bot_becomes_card`).
3. **Clé Composio** jamais vue par l'agent ni dans `argv`. → T8 (`relay_injects_key_agent_never_sees`).
4. **Déclencheurs** : réamorçage sans déclenchement ; DMARC. → T6 (`history_reseed_fires_nothing`,
   `from_requires_dmarc_pass`).
5. **Secret client** entré par la CLI seulement après la carte de l'app. → T2 (`client_import_staged_until_app_confirms`).

### Task 1 : messages de J13g

**Files :** Modify `proto/nyris/v1/{bots,daemon,automations}.proto` ; Test : `numbers.rs`.
**Interfaces :** (section `// J13g`) `GoogleAccountOp { status = 1; client_import = 2; client_export = 3; connect = 4;
disconnect = 5; default = 6; bot_set = 7; setup = 8; }` ; `GoogleAccount { id, email, scopes, choices, status, services
}` ; `GmailOp { search = 1; read = 2; draft = 3; send = 4; archive = 5; label = 6; mark_read = 7; }` ; `CalendarOp { list
= 1; get = 2; create = 3; update = 4; delete = 5; respond = 6; suggest_time = 7; }` ; `FilesOp { drive_search = 1;
drive_list = 2; drive_read = 3; drive_upload = 4; drive_mkdir = 5; drive_move = 6; drive_share = 7; docs_read = 8;
docs_create = 9; docs_append = 10; docs_replace = 11; docs_comment = 12; sheets_create = 13; sheets_read = 14;
sheets_write = 15; sheets_append = 16; sheets_upsert = 17; }` ; `ContactsOp { find = 1; }` ; `GoogleFilter { account,
repeated from, repeated to, subject_contains, label, calendar, minutes_before }` ; `ToolsOp { composio_setup = 1;
composio_apps = 2; composio_connect = 3; tools_list = 4; tools_add = 5; tools_remove = 6; relay = 7; }` ; `ToolsRelay {
string grant = 1; bytes jsonrpc = 2; }` ; `GoogleReply`, `ToolsReply` ; `daemon.proto` 374–379, 175, 176.
- [ ] **Step 1 :** `numbers.rs` → FAIL ; implémenter ; → PASS. Commit « J13g : messages Google et outils ».

### Task 2 : client OAuth importé

**Files :** Create `crates/nyris-daemon/src/google/{mod.rs,client.rs}`, `db/google.rs` ; Test : `#[cfg(test)]`.
**Interfaces :** `client_import(json)` : analyse du fichier « Application de bureau » (`installed.client_id`,
`client_secret`, `project_id`) ; genre effectif app → coffre direct ; sinon `vault::stage` + carte `setup` (« Importer
le client OAuth de <projet> ? ») ; `client_export` sans secret ; `Debug` de `GoogleClientImport` sans secret.
- [ ] **Step 1 : tests rouges** : `client_json_parsed` ; `client_import_staged_until_app_confirms` ;
  `client_export_has_no_secret` ; `client_import_debug_hides_secret`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13g : client OAuth du propriétaire ».

### Task 3 : connexion PKCE et écoute locale

**Files :** Create `crates/nyris-daemon/src/google/{oauth.rs,loopback.rs}` ; Test : `#[cfg(test)]`.
**Interfaces :** `connect(choices)` : vérificateur 64 octets aléatoires, défi S256, `state` 32 octets ; écoute
`127.0.0.1:0` (`httparse`), une requête `GET /oauth?code&state`, page de réponse statique en français, fermée après
une connexion ou 5 min ; URL d'autorisation rendue à l'app (ouverte dans le navigateur du système) ; échange du code
par `curl` (secret client et vérificateur dans la configuration sur l'entrée standard) ; `sub`, `email` depuis le jeton
d'identité ; jeton de rafraîchissement au coffre (`google-refresh.<id>`) ; jeton d'accès en mémoire, renouvelé ;
union des portées quand un choix s'ajoute ; `disconnect` révoque (`oauth2.googleapis.com/revoke`) et retire du coffre.
- [ ] **Step 1 : tests rouges** : `loopback_binds_localhost_only` ; `loopback_closes_after_one` ;
  `loopback_times_out_5_min` ; `state_mismatch_refused` ; `pkce_s256` ; `refresh_token_in_vault_only` ;
  `scopes_union_on_add`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13g : connexion Google ».

### Task 4 : Gmail et Agenda

**Files :** Create `crates/nyris-daemon/src/google/{gmail.rs,calendar.rs}` ; Test : `#[cfg(test)]`, faux Google.
**Interfaces :** verbes Gmail et Agenda par REST (20 s) ; bot sans `google` ou compte non permis → `human_required` ;
appelant chat sans humain + `send`/`delete`/`respond`/invitation → carte `send` (aperçu exact : destinataires, objet,
texte filtré) et code `send_needs_you` à l'agent ; signature « demandé par <nom> via <bot> » ajoutée aux brouillons et
événements ; corps lus = entrée de tiers encadrée quand ils vont à un chat.
- [ ] **Step 1 : tests rouges** : `draft_from_bot_ok_with_stamp` ; `send_from_bot_becomes_card` ;
  `card_send_after_click` ; `bot_google_off_refused` ; `suggest_time_limits`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13g : Gmail et Agenda ».

### Task 5 : Drive, Docs, Sheets, Contacts

**Files :** Create `crates/nyris-daemon/src/google/{files.rs,contacts.rs}` ; Test : `#[cfg(test)]`.
**Interfaces :** verbes de la spec ; Docs en Markdown (conversion simple titres, listes, gras, liens) ; Sheets en A1 ;
`drive share` sans humain → carte ; `upload` depuis le dossier du bot ou l'espace seulement (`attachment_allowed`) ;
signature sur commentaires et descriptions.
- [ ] **Step 1 : tests rouges** : `share_from_bot_becomes_card` ; `upload_path_restricted` ; `sheets_a1_roundtrip` ;
  `docs_markdown_basic`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13g : fichiers Google et contacts ».

### Task 6 : déclencheurs Gmail et Agenda

**Files :** Create `crates/nyris-daemon/src/google/triggers.rs` ; Modify `automations/triggers/mod.rs` ; Test :
`#[cfg(test)]`.
**Interfaces :** tâche à 60 s active seulement si une automatisation active d'un bot permis a une règle Google ; Gmail
`users.history.list` depuis `historyId` (perdu → réamorcé, rien lancé) ; `from` seulement si `Authentication-Results`
porte `dmarc=pass` ; Agenda `events.list` avec `syncToken` + minuteries `minutes_before` (âge max 30 min) ; reprises ;
événements vers `triggers::dispatch` (clé = `gmail:<compte>:<id>`, `calendar:<compte>:<id>:<début>`).
- [ ] **Step 1 : tests rouges** : `history_reseed_fires_nothing` ; `from_requires_dmarc_pass` ; `starting_soon_timer` ;
  `backoff_on_rate_limit` ; `idle_without_rules`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13g : déclencheurs courrier et agenda ».

### Task 7 : assistant `google-setup`

**Files :** Create `crates/nyris-daemon/src/google/setup.rs` ; Test : `#[cfg(test)]`.
**Interfaces :** machine d'étapes (compte, projet, API, écran de consentement, publication « En production », client,
connexion) gardée dans `google_setup` ; `GoogleAccountOp.setup { show | start | step | set | answer | need_user | done |
fail }` ; `set` refuse toute valeur qui ressemble à un secret (filtre couche 2) : le bot demande à l'humain
(`need_user`), qui passe par l'app ; liens des pages de console à ouvrir.
- [ ] **Step 1 : tests rouges** : `setup_steps_in_order` ; `setup_set_refuses_secret`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13g : assistant Google ».

### Task 8 : Composio et relais MCP en stdio

**Files :** Create `crates/nyris-daemon/src/tools/{mod.rs,composio.rs,relay.rs}`, `crates/nyris-cli/src/tools_relay.rs`
; Modify `automations/profile.rs` (configuration MCP stricte avec `composio` = `"$NYRIS_CLI" tools-relay <grant>`) ;
Test : `#[cfg(test)]`, faux Composio.
**Interfaces :** `composio_setup` (clé par `SecretField` ou carte) ; utilisateur par bot ; session MCP par bot ;
`tool_grants` ; `relay.rs` : `ToolsOp.relay { grant, jsonrpc }` — jeton du chat ↔ `grant` (bot et chat), ajoute
`x-api-key` (configuration `curl` sur l'entrée standard), réponse JSON ou SSE lue entière (16 Mio), `Mcp-Session-Id`
gardé ; CLI cachée `nyris tools-relay <grant>` : boucle JSON-RPC en stdio ↔ démon ; `composio_connect(app)` → lien
ouvert par l'app, attente 2 s / 10 min ; outils MCP distants (`tools_add` : URL, en-têtes au coffre `tool-header.<id>`
après carte si venus de la CLI) ; outils en commande : variables sans secret (filtre couche 2 → refus).
- [ ] **Step 1 : tests rouges** : `relay_injects_key_agent_never_sees` (faux Claude lance le relais : ni `argv` ni
  environnement ni messages JSON-RPC rendus ne contiennent la clé) ; `relay_grant_bound_to_chat` (autre chat →
  `human_required`) ; `sse_response_collected` ; `session_id_kept` ; `command_tool_secret_env_refused`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13g : Composio et relais d'outils ».

### Task 9 : app

**Files :** Create `crates/nyris-app/src/settings_window/google.rs`, `crates/nyris-app/src/bots/tools.rs` ; Test :
`#[cfg(test)]`.
**Interfaces :** Réglages ▸ Google (assistant pas à pas, glisser le fichier client, comptes, services et leur état,
choix) ; par bot : interrupteur Google, comptes permis, Composio (clé, applications, « Connecter »), outils MCP ; carte
`send` (aperçu, « Envoyer », « Jeter ») ; connexion en cours en ambre (setup en cours).
- [ ] **Step 1 : tests rouges** : `google_wizard_steps` ; `send_card_preview_exact` ; `bot_google_off_by_default`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13g : Google et outils dans l'app ».

### Task 10 : CLI

**Files :** Create `crates/nyris-cli/src/{google.rs,gmail.rs,calendar.rs,files.rs}` ; Modify `bot.rs`, `main.rs` ;
Test : `crates/nyris-cli/tests/google.rs`.
**Interfaces :** `nyris google status|client import|client export|connect|disconnect|default|bot` ; `nyris gmail …`,
`calendar …`, `drive …`, `docs …`, `sheets …`, `contacts find` ; `bot composio setup|events` (`events` : « non
disponible sans relais (v1) ») ; `bot tools [add|connect|rm]` ; `bot google-setup …` ; `--json`.
- [ ] **Step 1 : tests rouges** : `gmail_send_by_agent_exit_3` ; `composio_events_unavailable_message` ;
  `client_import_cli_stages`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13g : CLI Google et outils ».

### Task 11 : bout en bout, notices (seule)

**Files :** Modify `THIRD_PARTY_NOTICES.md` (Orca : Google, Composio, relais) ; Test : `crates/nyris-daemon/tests/
google.rs`.
- [ ] **Step 1 : test** `e2e_google_and_composio` : import du client (app), connexion (faux Google), brouillon par un
  bot, `send` → carte → clic → envoyé ; nouveau courriel → exécution de l'automatisation ; appel d'outil Composio par le
  relais ; recherche de la clé et du jeton dans journaux, `argv`, réponses : absente.
- [ ] **Step 2 :** portes ; commit « J13g : bout en bout Google et Composio ».

## Self-review

- **Couverture** : §5.23 → 2–7, 9, 10 ; §5.24 → 8, 9, 10 ; §5.8 Gmail/Agenda → 6 ; §5.2 voies d'entrée → 2, 8 ; §5.27
  → 1 ; §5.30 → 10.
- **Types** : `GoogleAccount`, `GoogleFilter`, `ToolsRelay` (T1) repris par T2–T10.
- **Review Focus** : cinq tests nommés.
- **Proportion** : signatures et assertions.
