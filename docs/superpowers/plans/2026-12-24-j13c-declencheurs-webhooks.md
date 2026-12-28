# J13c — Déclencheurs GitHub et Linear, webhooks : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j13*.md` et la spec
> `2026-12-28-j13-bots-automatisations-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** troisième plan de J13 (J13a → (J13b ∥ **J13c**) → J13d → …), 10 tâches. Part de `j3-projets` **après la
fusion de J13a** ; tourne à côté de J13b (un seul agent lourd chacun). **Sa tâche 1 (contrat) se fusionne en premier**
: J13b tâche 5 la lit. Plans amont lus : J5d (`forge/exec.rs`, `budget.rs`, `poll.rs`, `github.rs`), J10e et J12h
(`trackers/linear.rs`, `net/curl.rs`), J11a1 (`link/addrs.rs` : classement et validation des adresses d'écoute),
J13a (tout le socle).

**Goal :** une automatisation se déclenche sur un événement GitHub ou Linear, ou sur un appel de webhook signé, avec le
texte reçu encadré comme entrée de tiers, sans second scrutateur et sans rien écouter que l'humain n'ait demandé.

**Architecture :**
- **Protocole** : section `// J13c` d'`automations.proto` (messages de déclencheurs et de webhooks), champs 40–49 de
  `Trigger` ; capacité `automations.triggers.v1` (`CAP_AUTOMATION_TRIGGERS`).
- **Démon** : module neuf `crates/nyris-daemon/src/triggers/` (`mod.rs` livraison, `github.rs` source GitHub,
  `github_filters.rs`, `linear.rs` source Linear, `self_writes.rs` registre des écritures de Nyris) et
  `crates/nyris-daemon/src/webhooks/` (`mod.rs`, `listen.rs`, `http.rs`, `sign.rs`, `ledger.rs`) ;
  `crates/nyris-daemon/src/secret_file.rs` (fichier de secret `0600`, repris par J13f) ;
  `crates/nyris-daemon/src/db/triggers.rs`. Touche `forge/{poll.rs,github.rs,create.rs}` (J5d), `trackers/linear.rs`
  (J10e), `automations/{runner.rs,caps.rs,spec.rs}` (J13a), `outbound/filter.rs` (J13a), `process.rs` (J7a),
  `agents/launch.rs` (J6a), `server.rs`.
- **Runtime** : `nyris_runtime::automations::untrusted_trigger` vrai pour GitHub, Linear et webhook.
- **CLI** : `crates/nyris-cli/src/{webhooks.rs,automations.rs}`, guide `crates/nyris-cli/guides/nyris-cli/webhooks.md`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox 0.10, rusqlite 0.44, `serde_json`, `httparse` 1.10.1 (au lock,
devient direct pour le démon), `hmac` 0.13.0 (au lock, devient direct ; compatible avec `sha2` 0.11 déjà direct),
`subtle` 2.6 (workspace, devient direct pour le démon), `getrandom` 0.4 (déjà direct), `zeroize` (direct depuis J13a
T12). **Aucun crate neuf** ; licences contrôlées à la tâche qui les rend directs.

**Spec :** `docs/superpowers/specs/2026-12-24-j13-bots-automatisations-design.md` (révisée par `e39c22a`) : règle 3 ;
§5.3 « Entrée de tiers » ; §5.5 (regroupement) ; §5.6 (30 appels par webhook et par heure) ; §5.7 en entier ; §5.8 en
entier ; §5.18 (fichier `0600`, environnement des enfants, journaux) ; §5.30 (`WebhookListenSet` local) ; §5.31 lignes
J13c ; §5.33 ligne J13c ; §5.36 (webhook ≤ 20 ms, scrutation 304) ; §6 (`github_events_single_queue`,
`webhook_listener_closed`, `token_file_rules` part webhook, `self_writes_ignored` part Linear, analyse des webhooks) ;
§7 « J13c » ; §8 l. 757, 759, 462. Plan socle : `2026-12-24-j13a-socle-automatisations.md` (numéros, Global
Constraints, `runner::start`, `ThirdParty`, `caps::admit`, `Filter`). Plans amont : `2026-12-24-j5d-hebergeurs.md`,
`2026-12-24-j10e-linear-jira.md`, `2026-12-24-j12h-pile-reseau.md`, `2026-12-24-j11a1-lien-portees.md`.

**Sources (MIT) :** Orca (Lovecast Inc., `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca`) :
`src/shared/automation-github-triggers.ts` (règles des filtres : `label=` pour l'étiquette seule, état d'une PR suivi
pour une PR sans auteur, exécution de workflow attendue avec échéance), `src/shared/automations/automation-run-row-copy.ts`
(noms des événements), `src/main/automations/automation-trigger-runs.ts` (regroupement). Aucun code GPL lu.

**Vérifié pour ce plan (2026-12-25, Context7, documentation REST de GitHub)** :
- Routes : `GET /repos/{owner}/{repo}/events` ; `GET /repos/{owner}/{repo}/dependabot/alerts` (lecture, jeton
  personnel) ; `GET /repos/{owner}/{repo}/deployments` et `GET /repos/{owner}/{repo}/deployments/{deployment_id}/statuses`.
- L'API d'événements allège ses charges : `PullRequestEvent` porte un `Pull Request Minimal` (numéro, `head`, `base`,
  sans titre, sans auteur, sans `merged`) ; `IssueCommentEvent` n'a que l'action `created` ; `PushEvent` porte `ref`,
  `head`, `before`, sans commits. D'où, plus bas : « fusionnée » se lit par la PR, « prête » par l'état des PR, le
  texte d'une poussée par la comparaison.

**Écart avec la spec §7 :** aucun dans l'ordre (dix tâches, une pour une). Précisions :
- **`watch-pr`** n'a pas de requête : la CLI compose une `AutomationCreate` (attente `once` sur les états d'une PR, avec
  échéance) ; le bloc de requêtes garde la place libérée en réserve.
- **`hmac_source`** (colonne de `webhooks`, J13a T2) : `{"file": "<chemin>"}` ou `{"env": "<NOM>"}` ; la spec §5.32
  disait `hmac_env`, antérieur au fichier `0600`.
- **Événements « prête » et « fusionnée »** : tirés du rafraîchissement des PR (`isDraft`, `state`, `mergedAt`), pas de
  l'API d'événements (charge minimale, vérifiée ci-dessus).
- **Windows et `token_file_unsafe`** : pas de mode Unix ; le fichier est refusé s'il est un point d'analyse (lien
  symbolique, jonction), si son propriétaire n'est pas l'utilisateur courant, ou si sa DACL donne un accès à un autre
  principal que l'utilisateur, `SYSTEM` et `Administrators`.

## Numéros (bloc J13c de la table de J13a)

| Message | Numéros | Noms |
|---|---|---|
| `Request` | 536…549 | 536 `trigger_options`, 537 `trigger_event_list`, 538 `webhook_list`, 539 `webhook_get`, 540 `webhook_create`, 541 `webhook_rotate`, 542 `webhook_remove`, 543 `webhook_calls`, 544 `webhook_check`, 545 `webhook_listen_get`, 546 `webhook_listen_set`, 547–549 réserve |
| `Response` | 256…263 | 256 `trigger_options_result`, 257 `trigger_events`, 258 `webhooks`, 259 `webhook`, 260 `webhook_created`, 261 `webhook_calls_result`, 262 `webhook_listen`, 263 réserve |
| `Event` | 106…108 | 106 `trigger_event`, 107 `webhooks_changed`, 108 réserve |
| `Trigger` (oneof, J13a) | 40…49 | 40 `github`, 41 `linear`, 42 `webhook`, 43–49 réserve |
| Champs de messages J0–J12 | 340…349 | aucun utilisé |

Portées : `SCOPE_READ` 536–539, 543, 545 ; `SCOPE_CONTROL` 540–542, 544 ; `SCOPE_LOCAL_ONLY` 546.

## Global Constraints

Toutes celles de J13a (reprises par renvoi, mot pour mot), plus :
- « **aucun second scrutateur** : les événements viennent de la file de lecture de J5 (partagée avec J5d, J7f et J10d,
  budget du contrôle Q13 de J10), pour les seuls dépôts qu'un déclencheur actif ou un connecteur GitHub nomme » ;
  `If-None-Match` (« une réponse 304 ne coûte rien sur le quota »), au rythme de `X-Poll-Interval` (60 s au moins).
- Linear : « une seule requête GraphQL par clé toutes les 60 s, qui couvre toutes les sources nommées » ; appel `curl`
  gardé, 4 requêtes simultanées, `429 RATELIMITED` et `Retry-After` respectés.
- « un événement n'est livré qu'une fois (clé `source:id`), même après un redémarrage ».
- Webhooks : « le démon n'écoute pas les webhooks par défaut » ; « jamais `0.0.0.0` » ; « `401` pour un identifiant
  inconnu comme pour une clé fausse » ; « la base ne garde que l'empreinte SHA-256 de la clé ; l'URL complète n'est
  montrée qu'une fois » ; signature « obligatoire dès que l'écoute n'est pas sur la boucle locale » ; « Jamais l'URL
  avec sa clé » dans le registre.
- Secret de webhook : lu au moment de vérifier, tenu le temps du calcul, effacé (`zeroize`) ; fichier `0600` ou
  variable nommée ; « retiré de l'environnement de ses enfants ».
- Un déclencheur GitHub, Linear ou webhook porte une entrée de tiers : jamais d'accès complet
  (`full_access_untrusted_trigger`, posé par J13a T4 via `untrusted_trigger`).

## Review Focus

1. **Un appel de webhook forgé ou rejoué** : identifiant inconnu, clé fausse (mêmes `401` et même temps de réponse à
   la mesure près), signature absente hors boucle locale, horodatage à 6 min, même corps sous un autre
   `X-GitHub-Delivery`, `Transfer-Encoding: chunked`, deux `Content-Length`, corps de 65 Kio, 17ᵉ connexion lente. →
   tâche 6 (`http_limits`), tâche 7 (`webhook_auth_rules`, `replay_by_body_hash`).
2. **Une boucle par ses propres écritures** : un bot commente une issue Linear sous la clé du propriétaire, ou
   l'utilisateur de `gh` pousse : l'événement revient et ne relance rien ; les états rapportés par GitHub
   (vérifications, conflits, fusion) déclenchent toujours. → tâche 3 (`self_actions_ignored`), tâche 4
   (`linear_self_writes_ignored`).
3. **Le quota GitHub épuisé par les déclencheurs** : deux automatisations sur un dépôt → une requête d'événements par
   intervalle ; un 304 n'est pas compté ; `X-Poll-Interval` de 120 s respecté ; budget bas → lectures repoussées, jamais
   un geste humain bloqué. → tâche 2 (`github_events_single_queue`, `poll_interval_respected`).
4. **Un secret de webhook qui fuit** : dans l'environnement d'un chat, d'un travailleur, d'une prévérification, dans le
   registre, dans une erreur ; le fichier lu malgré un lien symbolique ou un mode `0644`. → tâche 7
   (`hmac_file_unsafe`), tâche 9 (`webhook_secret_stripped`, `logs_redacted`).
5. **Une adresse d'écoute trop large** : `0.0.0.0`, `::`, adresse publique sans `--allow-public`, écoute allumée depuis
   le téléphone ou une CLI distante. → tâche 6 (`webhook_listener_closed`, `listen_set_local_only`).

---

### Task 1 : contrat (bloc J13c), capacité `automations.triggers.v1` (seule, fusionnée en premier)

**Files :** Modify `proto/nyris/v1/{automations.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/{client.rs,automations.rs}`, `crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/output.rs`
; Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : section `// J13a` d'`automations.proto` (`Trigger`, `Once`), `BindAddr`, `BoundAddr` (`link.proto`,
  J11a1 : `import "nyris/v1/link.proto";` ajouté en tête d'`automations.proto`), `Caller`.
- Produces :
  - `automations.proto`, section `// J13c` :
    - `GithubTrigger { string event = 1 /* noms d'Orca : pr_opened, pr_ready, pr_closed, pr_merged, issue_opened,
      issue_closed, comment, review, review_requested, labeled, pr_pushed, ci_failed, ci_passed, ci_finished,
      pr_conflicted, deploy_finished, security_alert, workflow_finished */; repeated string in = 2 /* owner/repo */;
      string subject = 3 /* owner/repo#n */; repeated string from = 4; repeated string except = 5; string contains = 6;
      string label = 7; string run = 8 /* lien d'une exécution */; bool mine = 9 /* « mes nouvelles PR » */; string host
      = 10 /* github.com ou GHE */; }` ;
    - `LinearTrigger { string event = 1 /* assigned, created, moved, mentioned, labeled */; string source_id = 2 /*
      source de J10e */; repeated string team = 3; repeated string project = 4; repeated string from = 5; repeated
      string except = 6; string contains = 7; string label = 8; }` ;
    - `WebhookTrigger {}` (le webhook pointe l'automatisation, `webhooks.automation_id`) ;
    - `Trigger` gagne `GithubTrigger github = 40; LinearTrigger linear = 41; WebhookTrigger webhook = 42;` ;
    - `TriggerOptions { string source = 1; }` ; `TriggerOptionsResult { repeated TriggerOption options = 1; }` ;
      `TriggerOption { string source = 1; string event = 2; string label = 3 /* français */; repeated string filters = 4;
      bool needs_subject = 5; bool needs_deadline = 6; }` ;
    - `TriggerEventRow { string id = 1; string automation_id = 2; string source = 3; string summary = 4; string outcome =
      5; string run_id = 6; int64 received_at_ms = 7; }` ; `TriggerEventList { string automation_id = 1; uint32 limit =
      2; }` ; `TriggerEvents { repeated TriggerEventRow rows = 1; }` ; événement `TriggerEvent { TriggerEventRow row =
      1; }` ;
    - `Webhook { string id = 1; string automation_id = 2; string hmac_file = 3; string hmac_env = 4; int64 created_at_ms =
      5; int64 rotated_at_ms = 6; uint32 calls_last_hour = 7; }` ; `WebhookList { string automation_id = 1; }` ;
      `Webhooks { repeated Webhook items = 1; }` ; `WebhookGet { string id = 1; }` ; `WebhookCreate { string
      automation_id = 1; string hmac_file = 2; string hmac_env = 3; Caller caller = 4; }` ; `WebhookRotate { string id =
      1; Caller caller = 2; }` ; `WebhookCreated { Webhook webhook = 1; string url = 2 /* vide pour un agent */; }` ;
      `WebhookRemove { string id = 1; Caller caller = 2; }` ;
    - `WebhookCall { string id = 1; int64 received_at_ms = 2; string delivery_id = 3; string status = 4; uint32 size =
      5; string content_type = 6; string user_agent = 7; string run_id = 8; bytes body = 9 /* acceptés seulement */; }` ;
      `WebhookCalls { string id = 1; uint32 limit = 2; }` ; `WebhookCallsResult { repeated WebhookCall calls = 1; }` ;
      `WebhookCheck { string id = 1; }` (rend `WebhookCall`) ; **Amendement (pré-vol J13, C14)** : rend
      `WebhookCallsResult` (Response 261) avec un seul appel ; 263 reste en réserve ;
    - `WebhookListen { bool enabled = 1; repeated BindAddr binds = 2; uint32 port = 3; bool allow_public = 4; repeated
      BoundAddr bound = 5; }` ; `WebhookListenGet {}` ; `WebhookListenSet { WebhookListen settings = 1; }` ;
    - `WebhooksChanged { repeated string ids = 1; }`.
  - `daemon.proto` : variantes et portées du tableau ci-dessus ; `nyris-protocol` : `pub const CAP_AUTOMATION_TRIGGERS:
    &str = "automations.triggers.v1";` ; client : une méthode par requête, `require(CAP_AUTOMATION_TRIGGERS)`.
  - runtime `automations.rs` : `untrusted_trigger` vrai pour `github`, `linear`, `webhook` ; `pub fn needs_deadline(t:
    &v1::Trigger) -> bool` (`workflow_finished`).
  - `server.rs` : `CAPABILITIES` gagne la capacité ; bras `unsupported` jusqu'à leur tâche ; `mutates()` gagne 540–542,
    546 ; lignes de `sensitive_requests_classified` (J11a1) pour 536–546.
  - `output.rs` : `webhook_not_found`, `webhooks_closed`, `token_file_unsafe` → 1.
- [ ] **Step 0 :** numéros 536–549, 256–263, 106–108 et champs 40–42 de `Trigger` libres ; sinon renuméroter dans le
  bloc et corriger la table de J13a.
- [ ] **Step 1 : tests rouges** : `trigger_messages_roundtrip` ; `j13c_requests_scoped` (546 → `SCOPE_LOCAL_ONLY`) ;
  `untrusted_for_event_triggers` (runtime) ; `j13c_exit_codes` ; `trigger_spec_digest_stable` (une définition de J13a
  sans déclencheur d'événement garde son encodage : champs 40–42 absents).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -p nyris-cli --
  --test-threads=3 trigger_ j13c_ untrusted_for_event` → FAIL.
- [ ] **Step 3 :** écrire.
- [ ] **Step 4 :** → PASS ; `every_request_has_explicit_scope`, `sensitive_requests_classified` verts ; clippy Windows du
  démon.
- [ ] **Step 5 :** commit « protocole : déclencheurs et webhooks, capacité automations.triggers.v1 ».

### Task 2 : source GitHub dans la file de J5 — événements sous ETag, `X-Poll-Interval`, états des PR, exécutions, curseurs

**Files :** Create `crates/nyris-daemon/src/triggers/{mod.rs,github.rs}`, `crates/nyris-daemon/src/db/triggers.rs`,
`crates/nyris-daemon/tests/triggers.rs` ; Modify `crates/nyris-daemon/src/{forge/poll.rs,forge/github.rs,lib.rs,main.rs}`
; Test : `#[cfg(test)]` de `github.rs`, `tests/triggers.rs`.

**Interfaces :**
- Consumes : `forge::exec::{run, ForgeCall, parse_include, Cli}`, `forge::budget::{Budget, Bucket}`, `forge::poll::Pacer`
  (J5d) ; table `automation_event_cursors` (J13a T2) ; faux `nyris-fake-forge` (J5d).
- Produces :
  - `triggers/github.rs` :
    - `pub(crate) fn watched_repos(state) -> BTreeSet<RepoKey>` : dépôts nommés par un déclencheur GitHub d'une
      automatisation accordée et non en pause (et par un connecteur GitHub, J13f) ; rien d'autre n'est lu ;
    - `pub(crate) async fn poll_events(state, repo: &RepoKey) -> Vec<RawEvent>` : `gh api -i repos/<o>/<r>/events
      ?per_page=100` par `ForgeCall { bucket: Core, gesture: false }` avec `-H If-None-Match: <etag>` lu dans
      `automation_event_cursors` (clé `github:<hôte>/<o>/<r>:events`) ; 304 → rien, non compté par le `Pacer` ; 200 →
      ETag et dernier `id` vu rangés ; intervalle `max(60 s, X-Poll-Interval)` lu dans les en-têtes de `parse_include` ;
      événements plus vieux que le curseur ignorés ;
    - `pub(crate) fn map_event(e: &serde_json::Value) -> Option<GithubEvent>` (pur) : `PullRequestEvent` `opened` →
      `pr_opened`, `closed` → `pr_closed` (puis `pr_merged` si la lecture `pulls/<n>` sous ETag rend `merged_at`),
      `labeled` → `labeled` ; `IssuesEvent` `opened`, `closed` ; `IssueCommentEvent` → `comment` ;
      `PullRequestReviewEvent` → `review` ; `PullRequestReviewCommentEvent` → `comment` ; `PullRequestEvent`
      `review_requested` → `review_requested` ; `PushEvent` → `pr_pushed` quand `ref` est la branche de tête d'une PR
      ouverte connue ; acteur par `actor.id` numérique ;
    - **états des PR** : le rafraîchissement des PR de J5d (`forge/github.rs`) est étendu aux PR ouvertes des dépôts
      surveillés, toutes les 2 min (`gh pr list --json number,headRefOid,statusCheckRollup,mergeable,isDraft,state`) ;
      `pub(crate) fn state_events(before: &PrSnapshot, after: &PrSnapshot) -> Vec<GithubEvent>` (pur : `ci_failed`,
      `ci_passed`, `ci_finished` à la fin de toutes les vérifications du `headRefOid`, `pr_conflicted` sur passage à
      `CONFLICTING`, `pr_ready` sur `isDraft` vrai → faux) ; instantanés rangés dans le curseur (`…:prs`) ;
    - **exécutions de workflow** : pour chaque `run=` attendu, `gh run view <id> --json status,conclusion` toutes les
      2 min jusqu'à `completed` → `workflow_finished` ;
    - **commentaires** : `gh api -i repos/<o>/<r>/issues/comments?since=<curseur>&per_page=100` sous ETag, toutes les
      60 s, seulement si un déclencheur `comment` (ou une commande `/nyris`, J13f) vise le dépôt ;
    - **alertes et déploiements** (toutes les 5 min, sous ETag) : `repos/<o>/<r>/dependabot/alerts?state=open&
      sort=created&direction=desc&per_page=20` → `security_alert` pour un `number` neuf ; `repos/<o>/<r>/deployments?
      per_page=10` puis `deployments/<id>/statuses?per_page=1` pour un déploiement non fini → `deploy_finished` sur
      `success`, `failure` ou `error` ; 403 ou 404 (droits manquants) → source coupée pour ce dépôt, carte « réglage »
      une fois ;
  - `db/triggers.rs` : `Db::cursor_get(source, key)`, `cursor_put(…)`, `event_seen(source_id) -> bool` (clé
    `github:<hôte>:<id>` gardée 7 jours, survit au redémarrage) ;
  - toutes les lectures passent par le `Pacer` et le `Budget` de J5d (aucun minuteur à part) ; budget `critical` →
    sources de déclencheurs repoussées avant les PR sélectionnées.
- [ ] **Step 0 :** relire avec Context7 (documentation REST de GitHub) les actions de `PullRequestEvent` et la présence
  de `ready_for_review` ; si l'API d'événements le porte, l'ajouter à `map_event` en plus de l'état des PR (sans
  doublon : clé d'événement commune `pr_ready:<n>:<headRefOid>`).
- [ ] **Step 1 : tests rouges** : `map_event_table` (une charge par genre, tirée de la documentation) ;
  `state_events_diff` ; `github_events_single_queue` (faux `gh`, deux automatisations sur un dépôt → une requête
  `events` par intervalle dans `calls.jsonl`) ; `etag_304_not_counted` ; `poll_interval_respected` (`X-Poll-Interval:
  120`) ; `delivered_once_after_restart` ; `only_watched_repos` ; `alerts_403_disables_source`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-fake-forge` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 map_event state_events
  github_events etag_304 poll_interval delivered_once only_watched alerts_403` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de J5d (`tests/forge.rs`) verts sans changement ; clippy Windows du démon.
- [ ] **Step 5 :** commit « déclencheurs : source GitHub dans la file de J5 ».

### Task 3 : filtres GitHub (règles d'Orca), ce que l'humain fait lui-même, `trigger-options`

**Files :** Create `crates/nyris-daemon/src/triggers/{github_filters.rs,self_writes.rs}` ; Modify
`crates/nyris-daemon/src/{triggers/github.rs,automations/spec.rs,forge/create.rs,trackers/linear.rs,server.rs}` ; Test :
`#[cfg(test)]` de `github_filters.rs`, `self_writes.rs`, `tests/triggers.rs`.

**Interfaces :**
- Consumes : `GithubTrigger` ; `spec::validate` (J13a T4) ; identité de `gh` (`gh api user`, J5d, `id` numérique).
- Produces :
  - `github_filters.rs` (pur ; en-tête : Orca `automation-github-triggers.ts`) :
    - `pub(crate) fn validate(t: &v1::GithubTrigger, once_by: Option<i64>) -> Result<(), String>` : `label=` pour
      `labeled` seulement ; `run=` pour `workflow_finished` seulement, lien `https://<hôte>/<o>/<r>/actions/runs/<id>`
      et un seul `in=` ; `ci_passed`, `ci_finished`, `pr_conflicted` exigent `subject=` et refusent `from=`/`except=`
      (« l'état d'une PR n'a pas d'auteur ») ; `workflow_finished` exige `--once --by` ; textes d'erreur en français →
      `invalid_argument` dans `spec::validate` ;
    - `pub(crate) fn matches(t: &v1::GithubTrigger, e: &GithubEvent) -> bool` : `in=`, `subject=`, `from=`, `except=`
      (par `id` numérique résolu à l'écriture et rangé dans la définition, nom montré), `contains=` (sans casse ; pour
      `pr_pushed`, sur les messages de la comparaison `compare/<before>...<head>` lue seulement quand ce filtre existe) ;
  - « ce que l'humain fait lui-même » : un événement dont l'acteur est l'utilisateur de `gh` ne déclenche pas (sauf
    `pr_opened` avec `mine = true`) ; les événements d'état (`ci_*`, `pr_conflicted`, `pr_merged`, `pr_closed`,
    `workflow_finished`, `deploy_finished`, `security_alert`) déclenchent toujours ;
  - `self_writes.rs` : `pub(crate) fn record(state, kind: &str /* github|linear|slack|telegram */, external_id: &str)` ;
    `pub(crate) fn is_self(state, kind, external_id) -> bool` (table `external_writes`, 7 jours, purge horaire) ;
    appelé par `forge/create.rs` (commentaires, étiquettes, PR créées par Nyris) et `trackers/linear.rs` (commentaires
    et changements écrits par Nyris) ; tout événement qui porte un identifiant enregistré est ignoré (`self`) ;
  - bras `trigger_options` : la table des événements de GitHub et Linear (libellés français, filtres admis,
    `needs_subject`, `needs_deadline`).
- [ ] **Step 1 : tests rouges** : `orca_filter_rules` (chaque refus d'Orca, texte exact) ; `matches_filters` ;
  `from_by_numeric_id` (nom libéré puis repris par un autre `id` → pas de correspondance) ; `self_actions_ignored` (faux
  `gh` : commentaire de l'utilisateur de `gh` → rien ; vérification échouée sur sa PR → lancé) ; `own_write_ignored`
  (commentaire écrit par `forge/create.rs` → revient dans les événements → `self`) ; `trigger_options_table`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  orca_filter matches_filters from_by_numeric self_actions own_write trigger_options_table` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « déclencheurs : filtres GitHub, écritures de Nyris ignorées ».

### Task 4 : source Linear par J10e, filtres

**Files :** Create `crates/nyris-daemon/src/triggers/linear.rs` ; Modify `crates/nyris-daemon/src/{trackers/linear.rs,
triggers/mod.rs}` ; Test : `#[cfg(test)]` de `triggers/linear.rs`, `tests/triggers.rs`.

**Interfaces :**
- Consumes : `LinearCall`, `trackers::linear::query` (J10e) sur `net/curl.rs` (J12h) ; sources de J10e (`source_id`,
  clé par fichier ou variable) ; faux `nyris-fake-tracker` (J10e) ; `self_writes::is_self`.
- Produces :
  - `pub(crate) async fn poll(state, key_ref: &TokenRef) -> Vec<LinearEvent>` : **une** requête GraphQL par clé toutes
    les 60 s (`issues(filter: { updatedAt: { gt: <curseur> } }, first: 100)` avec équipe, projet, état, assigné,
    étiquettes, et `history(first: 10)` pour l'acteur de chaque changement) couvrant toutes les sources nommées ;
    filtrage ensuite dans le démon ; curseur `linear:<source>:updated` ; `429` → `Retry-After` honoré ; 4 requêtes
    simultanées au plus (budget de J10e) ;
  - `pub(crate) fn diff(before: Option<&IssueSnap>, after: &IssueSnap, history: &[HistoryEntry]) -> Vec<LinearEvent>`
    (pur) : `created`, `assigned` (assigné changé vers l'utilisateur de la clé), `moved` (état changé), `mentioned`
    (corps ou commentaire neuf qui cite l'utilisateur), `labeled` (étiquette ajoutée ; acteur tiré de `history`, **un
    acteur nul (intégration) n'est jamais compté comme une personne**) ;
  - `pub(crate) fn matches(t: &v1::LinearTrigger, e: &LinearEvent) -> bool` : équipe, projet, auteurs (`id`), texte,
    étiquette ;
  - écritures de Nyris sous la clé du propriétaire ignorées (`self_writes`).
- [ ] **Step 1 : tests rouges** : `linear_diff_events` ; `linear_null_actor_not_person` ;
  `linear_single_query_per_key` (trois automatisations, deux équipes, une clé → une requête par minute au faux) ;
  `linear_self_writes_ignored` (commentaire écrit par `linear comment add` d'un bot → aucun déclencheur) ;
  `linear_429_retry_after`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-fake-tracker` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 linear_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de J10e verts sans changement ; clippy Windows du démon.
- [ ] **Step 5 :** commit « déclencheurs : source Linear, une requête par clé ».

### Task 5 : livraison — regroupement, entrée de tiers, accès complet refusé, attentes `once`, `watch-pr`

**Files :** Modify `crates/nyris-daemon/src/{triggers/mod.rs,automations/{runner.rs,caps.rs,timer.rs},db/triggers.rs}` ;
Test : `#[cfg(test)]` de `triggers/mod.rs`, `tests/triggers.rs`.

**Interfaces :**
- Consumes : `runner::start(…, TriggerKind::Event, Some(ThirdParty))`, `caps::admit` (J13a T6, T10) ; `trigger_events`
  (J13a T2).
- Produces :
  - `pub(crate) async fn deliver(state, automation_id: &str, ev: ExternalEvent)` : clé `source:id` déjà vue → rien ;
    `self` → ligne `self` ; filtre non passé → ligne `filtered` ; exécution vivante de la même automatisation → l'événement
    rejoint la file de la suivante (20 au plus, ligne `batched` ; au-delà, `capped`) ; plafonds → `capped` ; sinon
    `runner::start` avec `ThirdParty { source: "github" | "linear", sender: Sender { label: "@<login> · GitHub · o/r" },
    summary, body }` (résumé « PR #412 de @x : vérification `ci/test` échouée » ; corps : charge utile réduite aux champs
    utiles, texte brut) ; ligne `launched` ; `TriggerEvent` publié ;
  - plusieurs événements regroupés → un seul encadré par événement, dans l'ordre, sous un en-tête commun « 3 événements » ;
  - attente `once` à déclencheur (`Trigger.once.by_ms` + un déclencheur d'événement) : le premier événement qui passe
    lance l'exécution ; l'échéance atteinte sans événement lance l'exécution avec l'entrée « Échéance atteinte sans
    événement » (texte de Nyris, non encadré) ; l'automatisation `once` s'efface ensuite (J13a T6) ;
  - accès complet : une définition à déclencheur d'événement au niveau complet est déjà refusée à l'écriture (J13a T4) ;
    `deliver` le revérifie (défense) et rend `full_access_untrusted_trigger` sans lancer ;
  - bras `trigger_event_list` (100 dernières lignes, 7 jours, purge horaire).
- [ ] **Step 1 : tests rouges** : `deliver_frames_third_party` (argv du faux Claude : en-tête, résumé, encadré) ;
  `batch_while_running` (trois événements pendant une exécution → une suivante avec trois encadrés) ; `batch_cap_20` ;
  `once_event_or_deadline` (événement avant l'échéance → lancé et effacé ; aucun → lancé à l'échéance) ;
  `deliver_refuses_full_access` ; `ledger_outcomes`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  deliver_ batch_ once_event ledger_outcomes` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête : Orca `automation-trigger-runs.ts`.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « déclencheurs : livraison encadrée, regroupement, attentes ».

### Task 6 : écoute des webhooks — réglage local, adresses de J11, `httparse`, limites

**Files :** Create `crates/nyris-daemon/src/webhooks/{mod.rs,listen.rs,http.rs}`, `crates/nyris-daemon/tests/webhooks.rs`
; Modify `crates/nyris-daemon/{Cargo.toml,src/lib.rs,src/main.rs,src/server.rs}` ; Test : `#[cfg(test)]` de `http.rs`,
`listen.rs`, `tests/webhooks.rs`.

**Interfaces :**
- Consumes : `link::addrs::{system_interfaces, kind_of, validate}` (J11a1 T4) ; `daemon_settings` clé `webhooks.listen` ;
  `confirm::refusal`.
- Produces :
  - `listen.rs` : `pub(crate) struct Listener` ; `pub(crate) async fn apply(state, s: &v1::WebhookListen) ->
    v1::WebhookListen` : `enabled` faux (défaut) → aucune socket ; vrai → une `TcpListener` par adresse validée par
    `addrs::validate(bind, bind_any = false, allow_public)` (donc ni `0.0.0.0` ni `::`, publique seulement avec
    `allow_public`) ; `bound` rendu ; bras `webhook_listen_set` servi à une connexion locale `Desktop` seulement
    (portée `SCOPE_LOCAL_ONLY` sur le lien ; en local non `Desktop` → `confirm::refusal`) ; `webhook_listen_get` ;
  - `http.rs` (pur sur des octets, puis lecture bornée) : `pub(crate) enum Parsed { Ok { id: String, key: String,
    headers: Vec<(String, String)>, body: Vec<u8> }, Reject(u16) }` ; `pub(crate) async fn read_request<R: AsyncRead +
    Unpin>(r: R) -> Parsed` : en-têtes ≤ 8 Kio (`httparse`, 32 en-têtes au plus) ; méthode `POST` seule (sinon 405 →
    rendu `401` : aucun autre chemin servi) ; chemin `/hooks/<id>/<clé>` exact ; `Content-Length` exigé et unique ;
    `Transfer-Encoding` présent → 400 ; corps ≤ 64 Kio (sinon 413) ; 10 s pour tout lire ; réponse sans corps,
    `Connection: close` ; 16 connexions simultanées (sémaphore ; la 17ᵉ attend puis est fermée à 10 s) ;
  - la réponse (`202`, `401`, `413`, `429`, `400`) part **avant** tout lancement ; le lancement est confié à une tâche.
- [ ] **Step 1 : tests rouges** : `http_limits` (sans longueur, deux `Content-Length`, `Transfer-Encoding`, `GET`,
  chemin autre, en-têtes de 9 Kio, corps de 65 Kio → 413, lecture lente → fermée à 10 s) ; `webhook_listener_closed`
  (aucune écoute par défaut : connexion refusée ; boucle locale allumée → 401 sur un id inconnu ; `0.0.0.0` →
  `bind_wildcard_refused` ; publique sans `allow_public` → `public_refused`) ; `listen_set_local_only` (CLI locale non
  `Desktop` → `confirmation_required`) ; `seventeenth_connection_waits`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  http_limits webhook_listener listen_set seventeenth` → FAIL.
- [ ] **Step 3 :** implémenter ; contrôle de licence d'`httparse`.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « webhooks : écoute explicite, analyse bornée ».

### Task 7 : webhooks — clé par empreinte, signature, HMAC par fichier ou variable, doublons, même `401`, registre, plafond, `check`

**Files :** Create `crates/nyris-daemon/src/webhooks/{sign.rs,ledger.rs}`, `crates/nyris-daemon/src/secret_file.rs` ;
Modify `crates/nyris-daemon/{Cargo.toml,src/webhooks/mod.rs,src/server.rs,src/automations/caps.rs}` ; Test :
`#[cfg(test)]` de `sign.rs`, `ledger.rs`, `secret_file.rs`, `tests/webhooks.rs`.

**Interfaces :**
- Consumes : `getrandom`, `sha2`, `hmac`, `subtle`, `zeroize` ; `terminals::login_env` (J2) ; `caps` (J13a T10) ;
  `deliver` (tâche 5, `ThirdParty { source: "webhook <id>" }`).
- Produces :
  - `secret_file.rs` : `pub(crate) fn check(path: &Path) -> Result<(), v1::Error>` (Unix : ouverture `O_NOFOLLOW`
    puis `fstat` : fichier ordinaire, `st_uid == geteuid()`, `mode & 0o777 == 0o600` ; Windows : écart de l'en-tête) ;
    `pub(crate) fn read(path: &Path, max: usize) -> Result<Zeroizing<Vec<u8>>, v1::Error>` (après `check`, 4 Kio au
    plus, fin de ligne retirée) ; refus → `token_file_unsafe` avec la raison (« mode 0644 », « lien symbolique »,
    « autre propriétaire ») ; repris par J13f pour les jetons des connecteurs ;
  - `mod.rs` : bras `webhook_create` (clé de 128 bits par `getrandom`, base64url sans remplissage ; ligne `webhooks` avec
    `key_hash = sha256(clé)` ; `hmac_source` vérifié — fichier par `secret_file::check`, variable présente dans
    l'environnement de connexion — ; `WebhookCreated.url` = `http://<adresse liée>:<port>/hooks/<id>/<clé>` rendue
    **seulement** à une connexion `Desktop` ou à un humain prouvé, vide pour un agent ; la clé n'est jamais rangée),
    `webhook_rotate` (nouvelle clé, même règle), `webhook_remove`, `webhook_list`, `webhook_get` ;
  - `sign.rs` (pur) :
    - `pub(crate) fn key_ok(stored: Option<&[u8; 32]>, presented: &str) -> bool` : SHA-256 de la clé présentée comparé
      en temps constant (`subtle`) à l'empreinte rangée, ou à une empreinte factice quand l'identifiant est inconnu
      (même travail, même `401`) ;
    - `pub(crate) enum SigForm { Github, Nyris { t: i64 } }` ; `pub(crate) fn verify(headers, body, secret: &[u8], now:
      i64) -> Result<SigForm, ()>` : `X-Hub-Signature-256: sha256=<hex>` = HMAC-SHA-256 du corps ; `X-Nyris-Signature:
      t=<s>,sha256=<hex>` = HMAC-SHA-256 de `<t>.<corps>`, `|now - t| ≤ 300` ; comparaison en temps constant ;
    - `pub(crate) fn signature_required(bound_kind: v1::AddrKind) -> bool` : vrai hors `LOOPBACK` ;
  - flux d'un appel : clé → signature (exigée hors boucle locale ; sur la boucle locale, vérifiée si présente) →
    doublon (empreinte du corps vue depuis 24 h pour la forme GitHub ; `(t, empreinte)` pour la forme Nyris) → plafond
    (30 appels par webhook et par heure → `429`) → `202` → `deliver` ;
  - `ledger.rs` : une ligne `webhook_calls` par appel (instant, taille, `Content-Type`, `X-GitHub-Delivery` ou
    identifiant Nyris, `User-Agent` tronqué à 200 signes, statut, exécution) ; corps gardé pour `accepted` seulement ;
    7 jours et 1 000 lignes par webhook ; aucune URL ni clé ; en-têtes passés par `Filter::redact_exact` (J13a T12) ;
  - bras `webhook_calls` : registre d'un webhook, plus récents d'abord (`limit` défaut 100, 1 000 au plus), corps
    rendu pour les appels `accepted` seulement ;
  - bras `webhook_check` : le démon signe (forme Nyris) un corps `{"check":true}` et l'envoie à sa propre écoute
    (adresse liée) ; rend l'appel du registre ; écoute fermée → `webhooks_closed` ;
  - secret HMAC lu au moment de vérifier (`secret_file::read` ou valeur de la variable dans l'environnement de
    connexion), tenu dans un `Zeroizing`, effacé après le calcul.
- [ ] **Step 1 : tests rouges** : `key_hash_constant_time_path` (id inconnu et clé fausse → même code, même branche) ;
  `hmac_two_forms` (vecteurs : corps connu, secret connu, signature attendue) ; `timestamp_window` (6 min → refus) ;
  `webhook_auth_rules` (démon réel, écoute sur une adresse non boucle locale de test injectée : sans signature → 401 ;
  id inconnu et clé fausse → le même 401) ; `replay_by_body_hash` (même corps, autre `X-GitHub-Delivery` → `202`,
  `duplicate`, aucune exécution) ; `webhook_cap_30` ; `url_shown_once_not_to_agent` ; `hmac_file_unsafe` (`0644`, lien
  symbolique, autre propriétaire → `token_file_unsafe`) ; `ledger_no_key_and_retention` ; `webhook_check_roundtrip` ;
  `accept_budget` (analyse, clé, signature, registre ≤ 20 ms, médiane de 20, mesure dans le test).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 key_hash
  hmac_ timestamp_window webhook_ replay_by url_shown ledger_no_key accept_budget` → FAIL.
- [ ] **Step 3 :** implémenter ; contrôle de licence d'`hmac` et `subtle`.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon (chemin Windows de `secret_file::check` compilé).
- [ ] **Step 5 :** commit « webhooks : clé par empreinte, signature, rejeu, registre ».

### Task 8 : CLI `nyris webhooks`, `automations trigger-options|watch-pr`, options de déclencheurs

**Files :** Create `crates/nyris-cli/src/webhooks.rs`, `crates/nyris-cli/tests/webhooks.rs`,
`crates/nyris-cli/guides/nyris-cli/webhooks.md` ; Modify `crates/nyris-cli/src/{automations.rs,main.rs}`,
`crates/nyris-cli/guides/nyris-cli/automations.md`, `crates/nyris-cli/tests/automations.rs` ; Test : ces fichiers.

**Interfaces :**
- Consumes : client (tâche 1) ; `consent::{confirm_destructive, YesArg}`, `output::need_cap` (J8a) ; `Caller::from_env`.
- Produces :
  - `nyris webhooks list [--automation <id>]`, `show <id>`, `create --automation <id> [--hmac-file <chemin> |
    --hmac-env <NOM>]`, `rotate <id>`, `rm <id> [--yes]` (destructive), `calls <id> [--limit n]`, `check <id>` ;
    `create`/`rotate` d'un agent : « Webhook créé : <id>. L'URL n'est montrée qu'à l'humain, dans l'app » ;
  - `nyris automations create|edit` gagnent `--on <source>.<événement>` (répétable ; `github.ci_failed`,
    `linear.assigned`, `webhook`), `--in`, `--subject`, `--from`, `--except`, `--contains`, `--label`, `--run`,
    `--mine`, `--linear-source <id>`, `--team`, `--project` ;
  - `nyris automations trigger-options [--source github|linear]` (caché) : table de `TriggerOptions` ;
  - `nyris automations watch-pr <owner/repo#n> --by <instant ou durée> --prompt <texte> [--on ci_finished|ci_failed|
    pr_conflicted|pr_merged]` (caché) : compose `AutomationCreate` (attente `once`, `subject=`, échéance) ; rend
    l'identifiant et `"grant": "pending"` ;
  - guides `webhooks.md` et `automations.md` (déclencheurs, attentes, `curl` d'exemple avec `X-Nyris-Signature`).
- [ ] **Step 1 : tests rouges** : chaque verbe en texte et `--json` ; `webhooks_create_agent_no_key` (`CLAUDECODE=1` →
  pas d'URL dans la sortie) ; `rm_needs_yes` ; `on_flags_build_trigger` ; `watch_pr_composes_once` ;
  `trigger_options_hidden_from_help` ; `need_cap_triggers`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli --test webhooks --test
  automations -- --test-threads=3` → FAIL.
- [ ] **Step 3 :** implémenter ; écrire les guides.
- [ ] **Step 4 :** → PASS ; `agent_context` (J8a) à jour.
- [ ] **Step 5 :** commit « CLI : nyris webhooks, déclencheurs d'automatisation ».

### Task 9 : secrets de webhook retirés des enfants ; valeurs exactes retirées des journaux

**Files :** Modify `crates/nyris-daemon/src/{process.rs,agents/launch.rs,automations/profile.rs,automations/precheck.rs,
orch/workers/start.rs,net/curl.rs,activity_feed.rs,outbound/filter.rs}` ; Test : `#[cfg(test)]` de `process.rs`,
`tests/webhooks.rs`.

**Interfaces :**
- Consumes : `webhooks.hmac_source` ; sources de J10e (`token_env`) ; `Filter` (J13a T12).
- Produces :
  - `pub(crate) fn secret_env_names(state) -> BTreeSet<String>` : noms des variables HMAC des webhooks, des sources de
    J10e et des connecteurs tenus en variable (J13f y ajoute les siens) ; `process::spawn` (chats de J7, quel que soit
    leur rôle), `agents/launch.rs` (agents lancés dans un terminal par le démon), `orch/workers/start.rs` et
    `automations/precheck.rs` retirent ces noms de l'environnement de l'enfant (les terminaux de shell de l'humain ne
    sont pas touchés : la valeur y vient de son propre profil) ;
  - `Filter::build` reçoit aussi les valeurs des variables HMAC ; les fichiers ne sont pas lus pour le filtre (§5.18) ;
  - `redact_exact` appliqué avant écriture : titres d'activité (`activity_feed::record`), erreurs de `curl`
    (`net/curl.rs`), en-têtes du registre des webhooks (tâche 7).
- [ ] **Step 1 : tests rouges** : `webhook_secret_stripped` (variable HMAC posée dans l'environnement de connexion →
  absente de l'environnement d'un chat humain, d'un travailleur, d'une prévérification, d'un agent lancé) ;
  `logs_redacted` (erreur de `curl` qui cite la valeur → `[secret retiré]` en base) ; `human_shell_untouched`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  webhook_secret_stripped logs_redacted human_shell_untouched` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « démon : secrets de webhook hors des enfants et des journaux ».

### Task 10 : bout en bout, `features.md`

**Files :** Modify `crates/nyris-daemon/tests/{triggers.rs,webhooks.rs}`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` ;
Test : ces fichiers, suite complète.

**Interfaces :**
- Produces :
  - bout en bout : une automatisation `github.ci_failed` accordée → faux `gh` rend une vérification échouée →
    exécution lancée, entrée encadrée, ligne `launched` ; une automatisation `webhook` → `curl` local signé → `202`,
    exécution, registre ; même appel rejoué → `duplicate` ;
  - `THIRD_PARTY_NOTICES.md`, section Orca : « règles des filtres GitHub (`automation-github-triggers.ts`), noms des
    événements, regroupement des événements » ;
  - `docs/features.md` : table ci-dessous.
- [ ] **Step 1 :** écrire les deux tests → FAIL.
- [ ] **Step 2 :** notices, `features.md`.
- [ ] **Step 3 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p
  nyris-fake-forge -p nyris-fake-tracker`, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace --
  --test-threads=3`, clippy du workspace, clippy Windows du démon, `cargo fmt --all --check` → verts.
- [ ] **Step 4 :** commit « J13c : bout en bout, notices, features.md ».

## `docs/features.md` : lignes de J13c

| Ligne | Après J13c | Tâche |
|---|---|---|
| 757 déclencheurs GitHub et Linear | `[x]` « événements de GitHub par la file de J5 sous ETag, états des PR, exécutions, alertes, déploiements ; Linear par une requête par clé ; filtres d'Orca ; écritures de Nyris ignorées ; attentes (J13c) » | 2–5 |
| 759 webhooks | `[x]` « écoute explicite, clé par empreinte, signature obligatoire hors boucle locale, rejeu, registre de 7 jours, plafond (J13c) ; entrée publique par `nyris-relay` → J14 » | 6, 7 |
| 462 `webhooks …` | `[x]` « `list|show|create|rotate|rm|calls|check` (J13c) » | 8 |
| 461 `automations …` | `[x]` « `trigger-options|watch-pr` (J13c) » (avec J13a) | 8 |

## Reports

| Sujet | Plan |
|---|---|
| Commandes `/nyris <poignée>` dans les commentaires GitHub, étiquette Linear `bot:<poignée>`, lieux écoutés par bot | J13f |
| `secret_file::{check, read}` pour les jetons des connecteurs (`curl --variable NOM@<fichier>`) | J13f T2 |
| `secret_env_names` étendu aux variables des connecteurs | J13f |
| Entrée publique des webhooks par `nyris-relay` | J14 |
| Source GitLab des déclencheurs | backlog (spec §8) |

## Self-review

- **Couverture** : §5.7 événements → 2 ; source unique sous ETag → 2 ; filtres d'Orca → 3 ; ce que l'humain fait → 3 ;
  Linear → 4 ; curseurs → 2 ; livraison → 5 ; `watch-pr` → 8 ; §5.8 écoute → 6 ; analyse → 6 ; adresse et clé → 7 ;
  signature → 7 ; rejeu → 7 ; registre → 7 ; `check` → 7 ; §5.18 fichier `0600` (webhook) → 7 ; environnement des
  enfants et journaux → 9 ; §5.31 lignes J13c → 8 ; §5.33 → 1 ; §5.36 → 2 (304), 7 (20 ms) ; §6 :
  `github_events_single_queue`, `webhook_listener_closed`, `token_file_rules` (webhook), `self_writes_ignored`
  (Linear), analyse des webhooks → 2, 4, 6, 7 ; §7 J13c : dix tâches, une pour une ; §8 l. 757, 759, 462 → 10.
- **Types** : `GithubTrigger`, `LinearTrigger`, `WebhookTrigger` (1) ; `map_event`, `state_events` (2) ;
  `github_filters::{validate, matches}`, `self_writes::{record, is_self}` (3) ; `linear::{poll, diff, matches}` (4) ;
  `deliver` (5) ; `Listener`, `read_request` (6) ; `secret_file::{check, read}`, `sign::{key_ok, verify}` (7) ;
  `secret_env_names` (9) — chacun défini une fois.
- **Numéros** : 536–546, 256–262, 106–107, `Trigger` 40–42 ; vérifiés au Step 0 de la tâche 1.
- **Review Focus** : cinq lignes, chacune testée (6, 7 ; 3, 4 ; 2 ; 7, 9 ; 6).
