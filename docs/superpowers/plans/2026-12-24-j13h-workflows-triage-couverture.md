# J13h — Workflows durables, triage, toute capacité atteignable : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j13*.md` et la spec
> `2026-12-28-j13-bots-automatisations-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** huitième plan de J13 (J13a → (J13b ∥ J13c) → J13d → (J13e ∥ J13f) → (J13g ∥ **J13h**) → (J13i ∥
J13j)), 9 tâches, un seul agent lourd (J13g avance à côté). Part de `j3-projets` **après la fusion de J13e et de
J13f**. Plans amont lus : J2 (shell), J3c (règle des setups de dépôt), J5d (`gh`), J8 (`agent-context`, skills livrées
de J8c), J10a/J10b/J10c (exécutions, tâches, portes, travailleurs, reprise Q12, vue Exécution), J11k (`nyris doctor`),
J13a (accord, profil fermé, courtier, `ChatTrust`, `schedule`, `GrantWatch`, `automations.workflow_id`), J13b (page),
J13c (déclencheurs, attentes `once`), J13d, J13e, J13f.

**Goal :** un fichier TOML décrit un workflow (commandes, agents, validations humaines, attentes) qui, une fois accordé
par ses octets, se compile en une exécution de J10 et reprend après un redémarrage ; un problème de Nyris se décrit, un
agent en lecture seule enquête et rédige une issue que seul l'humain dépose ; un test garantit que chaque requête du
démon a son verbe ou sa raison d'être réservée à l'app.

**Architecture :**
- **Protocole** : `proto/nyris/v1/workflows.proto` (neuf, 1–29) ; `OrchRun.workflow_id = 390`, `OrchTask.step_kind =
  390`, `OrchTask.waiting_on = 391` (`orchestration.proto`) ; `AutomationSpec.workflow_task_id = 90` ; capacités
  `workflows.v1` (`CAP_WORKFLOWS`) et `triage.v1` (`CAP_TRIAGE`).
- **Runtime** : `nyris_runtime::workflows::{parse, graph, compile}` (pur).
- **Démon** : module neuf `crates/nyris-daemon/src/workflows/{mod.rs,load.rs,watch.rs,run.rs,steps.rs,waits.rs}`,
  `crates/nyris-daemon/src/triage/{mod.rs,bundle.rs,draft.rs}` ; touche `automations/{runner.rs,digest.rs,grant.rs,
  schedule.rs}` (J13a), `orch/{runs.rs,gates.rs,workers/start.rs}` (J10a, J10b), `server.rs`.
- **Skill** : `crates/nyris-runtime/skills/nyris-workflows/SKILL.md`, `bundled_skills.rs` (J8c).
- **CLI** : `crates/nyris-cli/src/{workflows.rs,triage.rs,coverage.rs}`, guides `workflows.md`, `triage.md` ;
  `crates/nyris-cli/tests/{cli_covers_requests.rs,app_only.txt}`.
- **App** : `crates/nyris-app/src/run_view/{graph.rs,cards.rs}` (J10c), `crates/nyris-app/src/automations/
  {list.rs,workflows.rs}` (J13b), `crates/nyris-app/src/triage/{mod.rs,card.rs}`, palette.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox 0.10, rusqlite 0.44, `toml` 1.2.3 (déjà direct pour le
démon), `notify` 9, `serde_json`, `gh`, gpui. **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j13-bots-automatisations-design.md` : §5.2 (empreinte d'un fichier de
workflow) ; §5.3 (accès complet et entrée de tiers) ; §5.25, §5.26, §5.27 en entier ; §5.29 (workflows, triage :
téléphone) ; §5.30 (accorder un workflow, créer l'issue) ; §5.31 lignes `workflows`, `triage` ; §5.33 ligne J13h ;
§5.34 « Workflows », « Signaler un problème de Nyris… » ; §6 (`workflow_resume`, `cli_covers_requests`, analyse TOML,
cycle, compilation, `max_parallel`) ; §7 « J13h » ; §8 l. 764, 765, 766, J11 l. 672.

**Sources :** forme du TOML de la spec (§5.25) ; T3Code n'est pas lu pour son code (TypeScript non repris, J12 §3).
Aucun code GPL lu.

**Écart avec la spec §7 :** aucun dans l'ordre (neuf tâches). Précisions :
- **Requêtes ajoutées au §5.33** : `WorkflowRuns` (`workflows runs`), `WorkflowRunCancel`, `SchedulePreview`.
  `SchedulePreview { planning, fuseau } → description et prochaines occurrences` sert l'éditeur de tâches planifiées des
  téléphones (l. 673) : le cœur mobile (`nyris-link` par UniFFI, J11d) n'embarque pas `nyris-runtime`, donc pas
  `schedule::upcoming`. Aucun bloc de J13 ne le portait ; il vit ici, sous `workflows.v1` (un workflow a aussi un
  planning). Sans cette capacité, le téléphone montre la description de l'automatisation sans aperçu.
- **Une seule source d'accord** : le déclencheur d'un workflow et chacune de ses attentes sont des lignes
  `automations` à `workflow_id` (`created_by_kind 'nyris'`) ; `digest::skip` et `grant::review` les jugent **par
  l'accord du workflow** (`workflows.grant_digest = workflows.digest`), jamais par le leur ; elles n'apparaissent pas
  dans « Besoin de vous » et ne demandent aucun accord propre (sinon `skipped_unconfirmed` sans fin).
- **Étapes `agent`** : jamais un travailleur de terminal (il lirait les règles `allow` de l'utilisateur et échapperait
  au courtier) : un chat sans humain de J13a (`Chats::create_unattended`, rôle `Worker`, profil fermé, courtier), inscrit
  comme affectation de J10 (`target_kind 'chat'`) pour la reprise et la vue ; niveau par étape (`permission`, défaut
  « Défaut »), « Accès complet » refusé à l'analyse si le workflow a un déclencheur d'entrée de tiers.
  **Amendement (pré-vol J13, C2)** : rôle **`Run`**, pas `Worker` : J13a T7 laisse `Worker` hors du courtier (chemin
  de J7) et ne donne l'accès complet qu'à `Run` sans `bot_id`. Une étape `agent` est donc
  `Chats::create_unattended(UnattendedLaunch { role: Run, run_id: Some(<ligne automation_runs de l'exécution>),
  bot_id: None, … })`, toujours inscrite comme affectation de J10 (`target_kind 'chat'`) ; courtier, profil fermé,
  liste `role_read_only` de `Run`, attente de 24 h et règle d'accès complet de J13a s'appliquent sans changement.
  Partout où ce plan écrit « rôle `Worker` », lire `Run`. Plusieurs chats d'étape partagent le `run_id` d'une même
  exécution (et tournent en parallèle sous `max_parallel`) : les écritures de cycle de vie de J13a sur
  `automation_runs` (fin → `completed`/`failed`, `waiting{permission}` → `waiting`, 24 h → `expired`, reprise au
  redémarrage ou `lost`, `reuse_session`) **sautent** tout chat inscrit comme affectation de J10 (ce plan modifie
  `runner.rs` pour cela) ; seul `run.rs` écrit l'état de la ligne de l'exécution ; seule la reprise de J10b
  (`orch_restart_recovery`) reprend un chat d'étape ; la carte de permission s'ouvre par chat (`chat_id`) ; le niveau
  de `LaunchGrant` vient du `permission` de l'étape, sous l'accord du workflow. Test `step_chats_share_run_row`
  (deux étapes `agent` parallèles : la fin de l'une ne clôt pas la ligne ; redémarrage : une seule reprise par chat).
- **Amendement (pré-vol J13, C7)** : pas de `workflows.proto` ; les messages de J13h vont dans `automations.proto`,
  section `// J13h` (créée par J13a T1), mêmes numéros (messages créés ici : 1–29) ; `nyris-protocol/build.rs` ne
  gagne aucun fichier. Partout où ce plan écrit `workflows.proto`, lire cette section.
- **Échéance d'une attente** : événement avant l'échéance → tâche `completed` avec son résumé ; échéance sans événement
  → tâche `failed` (« échéance dépassée sans événement ») et ses dépendantes ne partent pas (J13c lance à l'échéance ;
  une étape de workflow attend un fait, pas une heure).
- **Espace d'un workflow** : clé `workspace` (identifiant ou chemin de projet) ; un fichier de projet vise par défaut
  l'espace principal de ce projet ; un fichier de `<NYRIS_HOME>/workflows/` sans `workspace` → `workflow_invalid`.
- **Coordinateur** : `orch_runs.coordinator_kind = 'process'`, `coordinator_id = 'workflow:<id>'` (valeurs admises par
  J10a).

## Numéros (bloc J13h de la table de J13a)

| Message | Numéros | Noms |
|---|---|---|
| `Request` | 618…631 | 618 `workflow_list`, 619 `workflow_get`, 620 `workflow_check`, 621 `workflow_run`, 622 `workflow_runs`, 623 `workflow_grant`, 624 `triage_start`, 625 `triage_list`, 626 `triage_get`, 627 `triage_update`, 628 `triage_file`, 629 `schedule_preview`, 630 `workflow_run_cancel`, 631 réserve |
| `Response` | 292…297 | 292 `workflows`, 293 `workflow`, 294 `workflow_check_result`, 295 `workflow_runs_result`, 296 `triage_drafts`, 297 `schedule_preview_result` |
| `Event` | 119…121 | 119 `workflows_changed`, 120 `triage_changed`, 121 réserve |
| Champs de messages J0–J12 | 390…399 | `OrchRun.workflow_id = 390` ; `OrchTask.step_kind = 390`, `OrchTask.waiting_on = 391` |
| Champs de messages de J13a–J13g | 90…99 | `AutomationSpec.workflow_task_id = 90` |

Portées : `SCOPE_READ` 618, 619, 620, 622, 625, 626, 629 ; `SCOPE_CONTROL` 621, 624, 627, 630 ;
`SCOPE_HUMAN_GESTURE` 623, 628. Codes d'erreur (J13a les attribue à J13h) : `workflow_invalid`, `workflow_cycle`,
`triage_not_found` → 1.

## Global Constraints

Toutes celles de J13a (reprises par renvoi, mot pour mot), plus :
- « rien de l'événement ou du webhook n'est jamais interpolé dans `run` ; l'étape le reçoit en fichier
  (`NYRIS_EVENT_FILE`, JSON, lecture seule) et une étape `agent` sous l'encadré « Contenu non fiable » ».
- « une commande coupée par un redémarrage finit `outcome_unknown` et n'est relancée que si l'étape porte `idempotent =
  true` » ; la reprise des étapes `agent` est celle de J10 (Q12).
- « l'empreinte est celle des octets du fichier ; un fichier modifié (y compris par un agent ou par un `git pull` du
  projet) perd son accord, et une exécution en cours garde la version avec laquelle elle est partie » ; « un fichier de
  projet est une entrée de dépôt : il est listé, jamais lancé, avant l'accord ».
- `max_parallel` ≤ 8 (borne de J10b par exécution).
- Triage : chat `look_around` ; journaux filtrés, chemins personnels remplacés par `~` ; « « Créer l'issue » est un clic
  humain » ; « Copier » suffit sans `gh` ; dépôt visé figé à la construction.
- `cli_covers_requests` : chaque variante de `Request` a un verbe ou figure dans la liste figée « app seulement » avec
  sa raison.
- Textes d'interface en français ; accent ambre `#e0a458` au focus et à la pastille seulement.

## Review Focus

1. **Une injection par les données d'un déclencheur** : un corps de webhook ou un titre d'issue qui finirait dans `run`,
   dans `prompt` sans encadré, ou dans un argument de `gh issue create`. → tâche 3 (`event_data_by_file_only`,
   `agent_step_framed`), tâche 7 (`triage_file_body_on_stdin`).
2. **Un workflow qui tourne sans l'accord de ses octets** : fichier de projet arrivé par `git pull` ; fichier modifié par
   un agent pendant une exécution ; attente ou déclencheur qui demanderait son propre accord ; « Exécuter maintenant »
   d'une version non accordée. → tâche 4 (`project_file_listed_not_run`, `edit_drops_grant`,
   `run_keeps_started_version`, `waits_follow_workflow_grant`, `workflow_grant_human_only`).
3. **Une étape `agent` qui échappe au profil fermé** : lancée en terminal, avec les règles `allow` de l'utilisateur, en
   accès complet sur un déclencheur de tiers, dans un dépôt sans `ChatTrust`. → tâche 3 (`agent_step_closed_profile`,
   `agent_step_full_access_refused`, `agent_step_untrusted_repo_skipped`).
4. **Une reprise qui rejoue un effet** : commande coupée relancée sans `idempotent` ; porte résolue deux fois ; attente
   réglée deux fois après redémarrage. → tâche 3 (`workflow_resume`), tâche 6 (`approval_once`).
5. **Un brouillon de triage qui publie un secret ou part seul** : valeur de variable dans les journaux, chemin
   `/Users/<nom>/…`, issue créée sans clic, depuis un agent. → tâche 7 (`triage_bundle_filtered`,
   `triage_file_human_only`).

---

### Task 1 : contrat `workflows.proto`, capacités `workflows.v1` et `triage.v1`

**Files :** Create `proto/nyris/v1/workflows.proto` ; Modify `proto/nyris/v1/{daemon.proto,orchestration.proto,
automations.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/output.rs` ; Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : `AutomationGrantState`, `GrantReview`, `Trigger`, `Schedule` (J13a), `OrchRun`, `OrchTask` (J10a).
- Produces :
  - `workflows.proto` : `WorkflowStep { string id = 1; string kind = 2 /* command|agent|approval|wait */; repeated
    string needs = 3; string summary = 4 /* texte du démon */; string permission = 5; bool idempotent = 6; }` ;
    `Workflow { string id = 1; string name = 2; string path = 3; bool project_file = 4; string digest = 5;
    AutomationGrantState grant = 6; string error = 7; repeated WorkflowStep steps = 8; uint32 max_parallel = 9; string
    trigger_summary = 10; string workspace_id = 11; int64 loaded_at_ms = 12; }` ; `WorkflowList {}` ; `Workflows {
    repeated Workflow items = 1; }` ; `WorkflowGet { string id = 1; }` ; `WorkflowCheck { string toml = 1; string path =
    2 /* pour les messages et l'espace par défaut */; }` ; `WorkflowCheckResult { bool ok = 1; repeated string errors =
    2; repeated WorkflowStep steps = 3; repeated string columns = 4 /* étapes par colonne, « a,b » */; }` ; `WorkflowRun
    { string id = 1; Caller caller = 2; }` (rend `OperationStarted` avec l'id de l'exécution J10) ; `WorkflowRuns {
    string id = 1; uint32 limit = 2; }` ; `WorkflowRunsResult { repeated OrchRun runs = 1; }` ; `WorkflowRunCancel {
    string run_id = 1; Caller caller = 2; }` ; `WorkflowGrant { string id = 1; string digest = 2; Caller caller = 3; }` ;
    `TriageDraft { string id = 1; string chat_id = 2; string title = 3; string body = 4; string state = 5 /*
    investigating|draft|filed|failed */; string issue_url = 6; int64 created_at_ms = 7; }` ; `TriageStart { string
    describe = 1; Caller caller = 2; }` ; `TriageList {}` ; `TriageGet { string id = 1; }` ; `TriageUpdate { string id =
    1; optional string title = 2; optional string body = 3; Caller caller = 4; }` ; `TriageFile { string id = 1; Caller
    caller = 2; }` ; `TriageDrafts { repeated TriageDraft items = 1; string repository = 2; bool gh_available = 3; }` ;
    `SchedulePreview { Schedule schedule = 1; string timezone = 2; uint32 count = 3; }` ; `SchedulePreviewResult {
    string description = 1; repeated int64 next_ms = 2; string error = 3; }` ; événements `WorkflowsChanged { repeated
    string ids = 1; }`, `TriageChanged { string id = 1; }` ;
  - `orchestration.proto` : `OrchRun.workflow_id = 390` ; `OrchTask.step_kind = 390`, `OrchTask.waiting_on = 391` ;
    `automations.proto` : `AutomationSpec.workflow_task_id = 90` (absent de l'encodage d'une automatisation ordinaire :
    empreintes inchangées) ;
  - `daemon.proto` : variantes et portées ; `CAP_WORKFLOWS`, `CAP_TRIAGE` ; client ; `server.rs` : bras `unsupported`
    jusqu'à leur tâche, `mutates()`, `sensitive_requests_classified`, `confirm::describe` pour 623 (résumé du workflow,
    étapes et niveaux) et 628 (« Nyris créera une issue publique sur <dépôt> ») ; `output.rs` : codes → 1.
- [ ] **Step 0 :** numéros 618–631, 292–297, 119–121 ; champs 390–391 d'`OrchRun` et `OrchTask`, 90 d'`AutomationSpec`
  libres.
- [ ] **Step 1 : tests rouges** : `workflows_messages_roundtrip` ; `j13h_requests_scoped` (623, 628 →
  `SCOPE_HUMAN_GESTURE`) ; `hello_ack_announces_workflows_triage` ; `automation_digest_unchanged_by_field_90` ;
  `j13h_exit_codes`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -p nyris-cli --
  --test-threads=3 workflows_messages j13h_ hello_ack_announces_workflows automation_digest_unchanged` → FAIL.
- [ ] **Step 3 :** écrire.
- [ ] **Step 4 :** → PASS ; `every_request_has_explicit_scope`, `sensitive_requests_classified` verts ; `nice -n 10
  cargo clippy -j 3 -p nyris-daemon --target x86_64-pc-windows-msvc --all-targets -- -D warnings`.
- [ ] **Step 5 :** commit « protocole : workflows.proto, capacités workflows.v1 et triage.v1 ».

### Task 2 : analyse TOML, graphe, `workflows check`

**Files :** Create `crates/nyris-runtime/src/workflows/{mod.rs,parse.rs,graph.rs}` ; Modify
`crates/nyris-daemon/src/server.rs` (bras 620, 629), `crates/nyris-daemon/src/automations/schedule.rs` ; Test :
`#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : `toml` ; `schedule::{from_proto, describe, upcoming, check_gap}` (J13a) ; `has_cycle` (J10a, pur) ;
  validation des déclencheurs de J13c (`github_filters::validate`) ; noms d'événements de `trigger_options` (J13c).
- Produces :
  - `parse.rs` : `pub struct WorkflowFile { pub name: String, pub max_parallel: u32, pub workspace: Option<String>, pub
    trigger: Option<TriggerSpec>, pub steps: Vec<Step> }` ; `pub enum StepKind { Command { run: String, timeout_s: u32,
    idempotent: bool }, Agent { agent: String, prompt: String, permission: Permission, model: Option<String> },
    Approval { question: String, options: Vec<String> }, Wait { event: Option<String>, subject: Option<String>, by_s:
    u64 } }` ; `pub fn parse(text: &str) -> Result<WorkflowFile, Vec<String>>` (clés inconnues refusées ; `id`
    `[a-z][a-z0-9-]{0,31}` unique ; `needs` connus ; `max_parallel` 1–8 ; `timeout` ≤ 4 h ; `by` ≤ 7 j ; `wait` sans
    `event` ni `by` refusé ; `trigger.schedule` par `schedule::from_proto` et `check_gap` ; événements inconnus refusés ;
    `hidden_characters` (J13a) sur `prompt`, `question`, `run` ; messages en français avec la ligne) ;
    `pub fn third_party(f: &WorkflowFile) -> bool` (déclencheur d'événement ou webhook) ; « Accès complet » d'une étape
    `agent` avec `third_party` → erreur `full_access_untrusted_trigger` ;
  - `graph.rs` : `pub fn check(f: &WorkflowFile) -> Result<Vec<Vec<String>>, Vec<String>>` (cycle → `workflow_cycle`,
    colonnes = profondeur, ordre stable) ;
  - bras `workflow_check` (contenu envoyé par la CLI : le démon ne lit pas le chemin) ; bras `schedule_preview`
    (`describe` + `upcoming(n ≤ 10)` ; erreurs `schedule_invalid`, `schedule_too_frequent`).
- [ ] **Step 1 : tests rouges** : `parse_spec_example` (le TOML du §5.25 → 4 étapes, `needs` justes) ;
  `parse_refusals` (clé inconnue, `id` dupliqué, `needs` inconnu, `max_parallel = 9`, `wait` vide, événement inconnu,
  caractère d'étiquette) ; `cycle_refused` ; `columns_stable` ; `full_access_with_third_party_refused` ;
  `schedule_preview_ten`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 parse_spec parse_refusals cycle_refused columns_stable full_access_with schedule_preview` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « workflows : analyse, graphe, check, aperçu de planning ».

### Task 3 : compilation en exécution de J10 (`agent`, `command`, `approval`, `wait`), `max_parallel`, durabilité

**Files :** Create `crates/nyris-runtime/src/workflows/compile.rs`, `crates/nyris-daemon/src/workflows/{mod.rs,run.rs,
steps.rs,waits.rs}` ; Modify `crates/nyris-daemon/src/{automations/runner.rs,orch/runs.rs,orch/gates.rs,
orch/workers/start.rs,server.rs}` ; Test : `#[cfg(test)]` de ces fichiers, `crates/nyris-daemon/tests/workflows.rs`.

**Interfaces :**
- Consumes : `run_create`, `task_create`, `effective` (J10a) ; portes `human_only` (J10a) ; affectations
  `target_kind 'chat'`, `orch_restart_recovery` (J10b) ; `Chats::create_unattended` rôle `Worker`, `UnattendedLaunch`,
  `profile`, `broker`, `ChatTrust` (`skipped_untrusted`), `precheck::shell_argv`, environnement réduit (J13a §5.5),
  `caps::admit`, `charge` ; attentes `once` (J13c : `Trigger.once.by_ms` + déclencheur d'événement) ; `ThirdParty`,
  `frame_input`.
- Produces :
  - runtime `compile.rs` : `pub fn tasks(f: &WorkflowFile) -> Vec<(String /*id*/, Vec<String> /*deps*/, StepKind)>` ;
  - `run.rs` : `pub(crate) async fn start(state, wf: &WorkflowRow, trigger: &str, event: Option<ThirdParty>) ->
    Result<String, v1::Error>` : accord du workflow exigé (`workflows.grant_digest == digest`, sinon `grant_required`) ;
    texte du fichier accordé relu depuis la copie de `snapshots::copy_granted` (la version de départ, même si le fichier
    change ensuite) ; plafonds : `caps::admit` sur la ligne déclencheur du workflow (`automations` à `workflow_id` sans
    `workflow_task_id` ; un workflow seulement manuel en reçoit une sans déclencheur, jamais réveillée par
    l'ordonnanceur, créée à l'accord) puis une ligne `automation_runs` par exécution, dont l'id est le `run_id` de
    chaque étape `agent` : `caps::charge` de J13a s'applique sans changement (jetons cumulés sur l'exécution entière ;
    durée de 30 min comptée par étape `agent`, c'est-à-dire par chat, une attente pouvant durer des jours) ; refus →
    exécution `skipped_*` comme une automatisation ; `orch_runs` (`coordinator_kind 'process'`, `coordinator_id
    'workflow:<id>'`) ; une tâche par étape, la définition entière de l'étape (genre compris, texte de la version de
    départ) en JSON dans `orch_tasks.spec`, `deps` ; **aucune colonne neuve** : `OrchRun.workflow_id` se dérive de
    `coordinator_id`, `OrchTask.step_kind` de `spec`, `OrchTask.waiting_on` de la ligne `automations` dont
    `workflow_task_id` est la tâche ; garder l'étape dans `spec` est ce qui fait qu'une exécution garde sa version de
    départ (la copie accordée, elle, est remplacée par un nouvel accord) ; données de l'événement écrites en `<NYRIS_HOME>/workflows/runs/<run>/event.json`
    (`0400`) ; ordonnanceur : au plus `max_parallel` tâches vivantes ; chaque tâche prête part par son genre ;
  - `steps.rs` :
    - `command` : shell de J2 par `shell_argv`, dossier de l'espace, environnement réduit + `NYRIS_EVENT_FILE`,
      délai, 64 Kio de sortie gardés dans `orch_tasks.result` (filtrés par les valeurs exactes) ; sortie 0 →
      `completed`, sinon `failed` ; reçu `pending` posé avant le lancement ;
    - `agent` : `Chats::create_unattended(UnattendedLaunch { role: Worker, run_id: Some(<ligne automation_runs de
      l'exécution>), … })` dans l'espace, niveau de
      l'étape, consigne fixe + `prompt` + données de l'événement encadrées ; dépôt sans `ChatTrust` → tâche `failed`
      (`skipped_untrusted`) ; affectation de J10 inscrite (`target_kind 'chat'`) ; fin du chat → `worker_done` de J10 ;
      jetons imputés à l'exécution (`caps::charge`) ;
    - `approval` : porte `human_only` sur la tâche (`question`, `options`) ; résolue → `completed` avec la réponse ;
    - `wait` : ligne `automations` (`workflow_id`, `workflow_task_id = <tâche>`, `created_by_kind 'nyris'`, `Trigger.once`
      avec `by_ms` et le déclencheur d'événement s'il y en a) ; `runner::start` d'une telle ligne règle la tâche au lieu de
      lancer un chat (et ne passe ni par `admit` ni par une ligne `automation_runs`) : événement → `completed` (résumé de l'événement, non encadré, texte de Nyris) ; échéance → `failed`
      (« échéance dépassée sans événement ») ; la ligne s'efface ensuite (règle `once` de J13c) ;
  - `runner.rs` : une ligne à `workflow_id` sans `workflow_task_id` est le déclencheur du workflow → `run::start` ;
  - reprise au démarrage : `command` à reçu `pending` → `outcome_unknown`, relancée seulement si `idempotent` ; `agent` →
    reprise de J10b ; `approval` ouverte → reste ouverte ; `wait` → sa ligne `once` existe encore (rien à refaire) ;
  - `workflow_run_cancel` : tâches vivantes arrêtées (`ChatInterrupt`, commande tuée), exécution close ;
    `workflow_runs`.
- [ ] **Step 0 :** relire les sorties des Steps 0 de J13a T8 (`--setting-sources ""`), de J13d T3 (consignes de Codex
  avec `developer_instructions: null`) et de J13c T2 (`ready_for_review`) dans leurs ledgers : la tâche les applique telles
  qu'elles sont (aucune nouvelle décision) ; un `wait` sur `pr_ready` n'est admis par l'analyse (tâche 2) que si J13c
  l'a ajouté. **Amendement (pré-vol J13, C16)** : `pr_ready` est toujours admis : J13c le tire de l'état des PR
  (`isDraft` vrai → faux) ; son Step 0 n'ajoute que la voie de l'API d'événements (latence), même clé.
- [ ] **Step 1 : tests rouges** : runtime : `compile_tasks_deps` ; `tests/workflows.rs` : `workflow_runs_steps` (faux
  `claude`, commande `true`, porte résolue par l'app, attente réglée par un faux événement) ; `max_parallel_bounded`
  (cinq étapes sans dépendance, `max_parallel = 2` → deux vivantes au plus) ; `event_data_by_file_only` (corps de webhook
  `$(touch /tmp/x)` : `argv` de la commande inchangé, fichier `event.json` en `0400`) ; `agent_step_framed` ;
  `agent_step_closed_profile` (faux `claude` : `--setting-sources` sans `user` ni `local`, `--strict-mcp-config`, aucun
  terminal créé) ; `agent_step_full_access_refused` ; `agent_step_untrusted_repo_skipped` ; `workflow_resume`
  (redémarrage pendant une étape `agent` → reprise ; pendant une `command` → `outcome_unknown` sans relance ; avec
  `idempotent = true` → relancée) ; `wait_deadline_fails_task` ; `workflow_cancel_stops_all` ;
  `workflow_start_admitted` (25ᵉ exécution du jour → `skipped_rate_limited`, aucune tâche créée) ;
  `workflow_agent_step_charged` (faux `claude` qui rend 2 100 000 jetons → chat interrompu, `capped`, compté sur la
  ligne `automation_runs` de l'exécution) ; `step_kind_from_spec` (aucune colonne `workflow_id` ni `step_kind` :
  `PRAGMA table_info` des tables de J10 inchangé).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 compile_tasks workflow_runs max_parallel event_data agent_step workflow_resume wait_deadline
  workflow_cancel workflow_start_admitted workflow_agent_step_charged step_kind_from_spec` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; `orch_restart_recovery` (J10b) vert ; clippy Windows du démon.
- [ ] **Step 5 :** commit « workflows : compilation en exécution de J10, reprise ».

### Task 4 : rechargement à chaud, accord par les octets, fichiers de projet listés jamais lancés

**Files :** Create `crates/nyris-daemon/src/workflows/{load.rs,watch.rs}`, `crates/nyris-daemon/src/db/workflows.rs` ;
Modify `crates/nyris-daemon/src/{automations/{digest.rs,grant.rs,watch.rs},server.rs}` ; Test : `#[cfg(test)]` de ces
fichiers, `tests/workflows.rs`.

**Interfaces :**
- Consumes : `digest::{file_digest, contents_of, Content}`, `grant::{review, grant}`, `GrantWatch`,
  `snapshots::copy_granted` (J13a) ; `notify` ; projets ouverts (J3) ; table `workflows`.
- Produces :
  - `load.rs` : `pub(crate) fn scan(state)` : `<NYRIS_HOME>/workflows/*.toml` et `<projet>/.nyris/workflows/*.toml` de
    chaque projet ouvert → lignes `workflows` (`path` unique, `digest` = SHA-256 des octets, `error` = erreurs
    d'analyse) ; un digest différent de `grant_digest` = non accordé, carte « Workflow modifié : accord requis » (une par
    version) ; un fichier retiré → ligne et lignes `automations` à `workflow_id` supprimées (exécutions en cours
    gardées) ; lignes `automations` du déclencheur réécrites à chaque version **accordée** ;
  - `watch.rs` : `notify` sur ces dossiers, regroupement de 500 ms, `scan` ; `WorkflowsChanged` ;
  - `contents_of(workflow)` → `Content { label: "workflow", sha256 }` ; `GrantWatch` sur le fichier pendant une exécution
    : écriture → l'exécution garde sa copie, l'accord tombe pour les suivantes ;
  - `workflow_list`, `workflow_get` (étapes et résumé de l'accord) ; `workflow_grant` (geste humain ; `digest`
    différent → `grant_stale` ; un agent → sortie 3) ; `workflow_run` (`control` ; version accordée seulement ; si une
    étape est en « Accès complet » : geste humain, comme « Exécuter maintenant » de J13a) ;
  - `digest::skip` et `grant::review` : une ligne `automations` à `workflow_id` est jugée par l'accord de son workflow.
  - **Amendement (pré-vol J13, C5)** : le démon filtre ces lignes pour tous les clients : `automation_list` les omet
    (`automation_get` les rend encore) ; `automation_grant` et `automation_grant_review` sur une telle ligne →
    `invalid_argument` (« accordez le workflow ») ; aucune carte « Besoin de vous » ne les vise. Le filtre de l'app
    (tâche 6) reste en second. Test `workflow_rows_hidden_from_list_daemon` (liste, accord direct refusé).
- [ ] **Step 1 : tests rouges** : `hot_reload_picks_new_file` ; `edit_drops_grant` ; `project_file_listed_not_run`
  (fichier de projet avec planning : listé, jamais lancé avant l'accord) ; `workflow_grant_human_only` ;
  `waits_follow_workflow_grant` (attente créée par une exécution : partie sans carte d'accord propre) ;
  `run_keeps_started_version` (fichier modifié pendant l'exécution : les étapes suivantes suivent la version de départ) ;
  `removed_file_removes_rows`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  hot_reload edit_drops project_file_listed workflow_grant waits_follow run_keeps removed_file` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; `grant_watch` (J13a) vert ; clippy Windows du démon.
- [ ] **Step 5 :** commit « workflows : rechargement, accord par les octets ».

### Task 5 : skill livrée `nyris-workflows`, CLI

**Files :** Create `crates/nyris-runtime/skills/nyris-workflows/SKILL.md`, `crates/nyris-cli/src/workflows.rs`,
`crates/nyris-cli/guides/nyris-cli/workflows.md` ; Modify `crates/nyris-runtime/src/bundled_skills.rs` (J8c),
`crates/nyris-cli/src/main.rs` ; Test : `#[cfg(test)]` de `bundled_skills.rs`, `crates/nyris-cli/tests/workflows.rs`.

**Interfaces :**
- Consumes : requêtes 618–623, 630 ; `BUNDLED` (J8c) ; consentement de J8 (sortie 3).
- Produces :
  - `SKILL.md` : format du fichier (exemple du §5.25), genres d'étapes, `needs`, `max_parallel`, `idempotent`,
    `NYRIS_EVENT_FILE`, « `nyris workflows check <fichier>` avant tout », « un workflow écrit par un agent attend
    l'accord de l'humain ; ne lancez pas `grant` », emplacements ; `BUNDLED` gagne `nyris-workflows` ;
  - CLI (une variante de 618–630 = un verbe, pour `cli_covers_requests`) : `nyris workflows list|show <id>|check
    <fichier>|run <id>|runs <id>|cancel-run <run>|grant <id>` (`grant` humain : un agent → sortie 3, question à
    l'humain sinon) ; `nyris automations preview --schedule <expr> [--tz <fuseau>]` (629) ; `check` lit le fichier côté CLI et envoie son contenu, affiche erreurs et colonnes ;
    `--json` ; guide `workflows.md`.
- [ ] **Step 1 : tests rouges** : `bundled_has_workflows` ; CLI : `workflows_check_reports_errors`,
  `workflows_grant_agent_exits_3`, `workflows_verbs_text_json` (dont `cancel-run`), `automations_preview_json`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-cli --
  --test-threads=3 bundled_has_workflows workflows_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « workflows : skill livrée, CLI ».

### Task 6 : vue — étapes dans la vue Exécution, liste dans la page Automatisations

**Files :** Create `crates/nyris-app/src/automations/workflows.rs` ; Modify `crates/nyris-app/src/{run_view/{graph.rs,
cards.rs,mod.rs},automations/{list.rs,mod.rs},commands.rs,palette/}` ; Test : `#[cfg(test)]` de ces fichiers,
`tests/workflows.rs`.

**Interfaces :**
- Consumes : `columns`, `open_run_view` (J10c) ; `OrchTask.step_kind`, `waiting_on` ; portes de J10 (`orch_gate_resolve`
  avec la confirmation humaine de J10a) ; page de J13b (`rows`, `Filters`, contexte `AutomationsList`).
- Produces :
  - vue Exécution : chaque nœud dit son genre en icône **et** en mot (« Commande », « Agent », « Validation »,
    « Attente ») ; une commande montre sa sortie gardée ; une attente « Attend <événement> sur <sujet> jusqu'à <heure> » ;
    une validation ouverte montre sa question avec « Valider » / « Refuser » (bouton par défaut « Refuser », ambre au
    focus seulement) ; en-tête « Workflow <nom> » pour `OrchRun.workflow_id` ;
  - page Automatisations : les lignes `automations` à `workflow_id` (déclencheur, attentes) sont **masquées** de la
    liste de J13b et de ses filtres (« en attente de votre accord » n'y compte pas) : elles suivent l'accord du
    workflow, montré une fois dans l'onglet ; test `workflow_rows_hidden_from_list` ;
  - page Automatisations : onglet « Workflows » (nom, chemin, « fichier de projet », état de l'accord, dernière
    exécution, erreur d'analyse), détail (étapes, colonnes, exécutions → vue Exécution), « Accorder… » (modale de
    J13b, différence du fichier), « Exécuter maintenant », palette « Workflows » ; J, K, ←, →, ⌘[ comme J13b ;
  - `approval_once` : une porte résolue deux fois (app et téléphone) ne règle la tâche qu'une fois.
- [ ] **Step 1 : tests rouges** : app : `step_kind_icon_and_word`, `approval_default_refuse`,
  `workflow_rows_hidden_from_list`,
  `workflows_tab_lists_project_files`, `palette_workflows` ; démon : `approval_once`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon --
  --test-threads=3 step_kind_icon approval_ workflow_rows_hidden workflows_tab palette_workflows` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; `every_command_is_wired` recompté ; clippy Windows du démon.
- [ ] **Step 5 :** commit « app : workflows dans la vue Exécution et la page Automatisations ».

### Task 7 : triage — paquet filtré, chat `look_around`, brouillon, carte, `gh issue create` au clic, CLI

**Files :** Create `crates/nyris-daemon/src/triage/{mod.rs,bundle.rs,draft.rs}`, `crates/nyris-app/src/triage/
{mod.rs,card.rs}`, `crates/nyris-cli/src/triage.rs`, `crates/nyris-cli/guides/nyris-cli/triage.md` ; Modify
`crates/nyris-daemon/src/server.rs`, `crates/nyris-app/src/{commands.rs,palette/}`, `crates/nyris-cli/src/main.rs` ;
Test : `#[cfg(test)]` de ces fichiers, `tests/triage.rs`, `crates/nyris-cli/tests/triage.rs`.

**Interfaces :**
- Consumes : `DoctorReport` (J11k) ; journaux du démon et de l'app (J0) ; `Filter` (valeurs exactes et couche 2) ;
  `Chats::create_unattended` rôle `LookAround`, `profile::claude_args` (J13a T8, hors dossier de bot : `--setting-sources
  ""` selon son Step 0) ; `forge/exec.rs` (J5d : `gh`) ; table `triage_drafts`.
- Produces :
  - `bundle.rs` : `pub(crate) fn build(state, id, describe) -> PathBuf` : `<NYRIS_HOME>/triage/<id>/` (`0700`) avec
    `versions.txt` (app, démon, CLI, agents trouvés), `os.txt`, `capabilities.txt`, `doctor.txt`, `daemon.log` et
    `app.log` (500 dernières lignes, filtre des valeurs exactes et des formes, `$HOME` → `~`, nom d'utilisateur retiré),
    `description.txt` ;
  - `triage_start` : paquet, chat `look_around` dans ce dossier (lecture seule, liste blanche de J13e) ; un projet ouvert
    sur le dépôt de Nyris est ajouté en lecture (`--add-dir`) ; consigne fixe : rendre titre, étapes, attendu, observé,
    pistes, extraits de journal ; fin du chat → `draft.rs` lit la réponse, la passe au filtre (correspondance → carte de
    message retenu, brouillon masqué), `triage_drafts (state 'draft')` ; carte « Brouillon d'issue » ;
  - `triage_list`, `triage_get`, `triage_update` (titre, corps ; le filtre repasse) ; `triage_file` (geste humain) :
    `gh issue create --repo <dépôt> --title <titre> --body-file -` (corps sur stdin, titre en argument après refus des
    retours à la ligne et 256 signes au plus), `issue_url` ; dépôt = `env!("CARGO_PKG_REPOSITORY")` de `nyris-daemon` ;
    `gh` absent → `gh_available` faux, seul « Copier » est montré ; `TriageChanged` ;
  - app : palette « Signaler un problème de Nyris… » (champ « Ce que vous avez vu »), carte modifiable, « Créer
    l'issue » (confirmation qui nomme le dépôt), « Copier » ;
  - CLI : `nyris triage [--describe <texte>]`, `list`, `show <id>`, `edit <id> [--title <t>] [--body-file <f>|-]`
    (627), `file <id>` (humain : agent → sortie 3).
- [ ] **Step 1 : tests rouges** : `triage_bundle_filtered` (valeur d'une variable de jeton et `/Users/alice/x` dans le
  journal → absente, `~/x`) ; `triage_chat_read_only` (`gh issue create` depuis le chat → refus du courtier) ;
  `triage_draft_from_reply` ; `triage_file_human_only` ; `triage_file_body_on_stdin` (faux `gh` : corps absent
  d'`argv`) ; `triage_without_gh_copy_only` ; CLI : `triage_start_text_json`, `triage_edit_body_stdin`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -p nyris-app --
  --test-threads=3 triage_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « triage : paquet filtré, brouillon, issue au clic ».

### Task 8 : test `cli_covers_requests` et sa liste « app seulement » figée

**Files :** Create `crates/nyris-cli/src/coverage.rs`, `crates/nyris-cli/tests/{cli_covers_requests.rs,app_only.txt}` ;
Modify `crates/nyris-cli/src/main.rs` (exposition de l'arbre `clap`), `crates/nyris-cli/guides/nyris-cli/` (renvoi
`agent-context`) ; Test : `tests/cli_covers_requests.rs`.

**Interfaces :**
- Consumes : descripteur embarqué de `nyris-protocol` (celui que sert `agent-context`, J8) ; arbre `clap` de la CLI.
- Produces :
  - `coverage.rs` : `pub const VERB_OF: &[(&str /* variante de Request */, &str /* « automations list » */)]` ;
    `pub const APP_ONLY: &[(&str, &str /* raison en français */)]` ;
  - `cli_covers_requests` : énumère **toutes** les variantes du `oneof` de `Request` depuis le descripteur ; chacune est
    dans `VERB_OF` (et le verbe existe dans l'arbre `clap`) ou dans `APP_ONLY` ; aucune dans les deux ; aucune entrée
    orpheline ; `APP_ONLY` est égale, ligne pour ligne, à `tests/app_only.txt` (liste figée : un ajout passe par une
    modification relue de ce fichier) ;
  - remplissage initial : J0–J13 (variantes de J13g comprises si J13g est fusionné ; sinon J13g les ajoute, règle de sa
    tâche 5) ; raisons types : « geste local de l'app », « flux d'images de l'app », « réglage local seulement »,
    « assistant de connexion humain ».
  - **Amendement (pré-vol J13, C9)** : décisions arrêtées pour les variantes de J13a, J13c et J13d sans verbe :
    `VERB_OF` : 520 → `automations grant`, 551 → `bot show` (ajouté par J13d T13), 555 → `bot grant` ; `APP_ONLY` :
    525 « file « Besoin de vous » de l'app et du téléphone », 526 « réponse humaine à une carte », 527 « décision
    humaine sur un message retenu », 528 et 529 « plafonds : réglage local de l'app », 537 « journal des événements de
    la page Automatisations », 545 et 546 « écoute des webhooks : réglage local seulement », 553 « clic humain « Créer
    le bot » », 573 « flux d'images de l'app », 574 « image choisie dans l'app », 575 « interrupteur des bots : réglage
    local seulement ».
- [ ] **Step 1 : test rouge** `cli_covers_requests` (échoue en listant chaque variante non couverte).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-cli -- --test-threads=3 cli_covers_requests` → FAIL.
- [ ] **Step 3 :** remplir `VERB_OF` et `APP_ONLY` (une raison par ligne) ; aucun verbe neuf ici : une variante sans
  verbe ni raison défendable se note dans les Reports pour son plan.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « CLI : toute requête atteignable ou réservée à l'app, liste figée ».

### Task 9 : bout en bout ; goldens de J13 et étiquette pour les téléphones si J13g est déjà fusionné

**Files :** Modify `crates/nyris-daemon/tests/{workflows.rs,triage.rs}`, `docs/features.md` ; si J13g est fusionné :
`crates/nyris-daemon/tests/goldens.rs`, `crates/nyris-link/goldens/*.json`, `crates/nyris-app/src/approval_cards.rs`
(`card_texts_golden`) ; Test : ces fichiers.

**Interfaces :**
- Consumes : tout ce qui précède ; goldens de J11f et J12l.
- Produces :
  - `workflow_end_to_end` (fichier « Notes de version » du §5.25 : écrit par un agent → listé sans accord ; accordé par
    l'app ; planning → exécution ; commande, agent, porte « Publier ? » attend ; redémarrage du démon au milieu ; reprise ;
    porte validée ; attente réglée par un faux événement) ; `triage_end_to_end` ;
  - **goldens et étiquette** (règle : le second fusionné de J13g et J13h les pose) : si la fusion de J13g est dans
    `j3-projets`, la liste de J13g T10 (flux de J13 lus par les téléphones, `schedule_preview` compris, et
    `card_texts.json` des genres de carte de J13) ; à la fusion : étiquette annotée `link-v1.4`, poussée ; sinon, rien
    ici (J13g T10 le fait) ;
  - table ci-dessous.
- [ ] **Step 0 :** `git tag -l 'link-v*'` : `link-v1.4` libre (sinon la suivante, notée dans J13i et J13j par un
  amendement) ; J13g fusionné ou non.
  **Amendement (pré-vol J13, C8)** : la deuxième puce se décide **à la fusion** : après le rebasage sur `j3-projets`
  et avant de fusionner, relire `git log` ; si J13g est fusionné et que les goldens de J13 manquent, les écrire (liste
  de J13g T10), relancer leur test, puis fusionner et poser `link-v1.4`.
- [ ] **Step 1 :** tests rouges `workflow_end_to_end`, `triage_end_to_end` (et goldens, relus par `git diff
  --exit-code` en CI, si la deuxième puce s'applique).
- [ ] **Step 2 :** implémenter les manques ; `features.md`.
- [ ] **Step 3 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, `nice -n 10 cargo clippy
  -j 3 --workspace --all-targets -- -D warnings`, clippy Windows du démon, `cargo fmt --all --check` → verts.
- [ ] **Step 4 :** commit « J13h : bout en bout, features.md » ; à la fusion, si J13g l'est déjà : étiquette `link-v1.4`.

## `docs/features.md` : lignes de J13h

| Ligne | Après J13h | Tâche |
|---|---|---|
| 764 workflows durables | `[x]` « TOML compilé vers J10 : commandes, agents, validations, attentes, déclencheurs d'automatisation, reprise, `max_parallel`, accord par les octets (J13h) ; TypeScript non repris » | 2–6 |
| 765 triage | `[~]` « paquet filtré, enquête en lecture seule, brouillon, issue au clic, CLI (J13h) ; depuis le téléphone : J13i, J13j » | 7 |
| 766 toute capacité atteignable | `[x]` « chaque requête a son verbe ou sa raison « app seulement » (test `cli_covers_requests`, liste figée) ; pas de serveur MCP (J13h) » | 8 |
| 672 chronologie d'un workflow, validations | `[~]` « étapes et validations dans la vue Exécution du bureau (J13h) ; téléphone : J13i, J13j » | 6 |

## Reports

| Sujet | Plan |
|---|---|
| Goldens de J13 et `link-v1.4`, si J13h fusionne avant J13g | J13g T10 |
| Variantes de J13g dans `cli_covers_requests`, si J13h fusionne avant J13g | J13g T5 |
| Chronologie d'un workflow, validations par preuve humaine, triage et aperçu de planning (`SchedulePreview`) sur le téléphone | J13i, J13j T2, T6 |
| Variantes sans verbe ni raison défendable relevées par la tâche 8 | plan propriétaire de la variante (amendement) |

## Self-review

- **Couverture de la spec** : §5.25 fichier → 2 ; exécution → 3 ; données d'un déclencheur → 3 ; durabilité → 3 ;
  accord → 4 ; skill → 5 ; vue → 6 ; §5.26 → 7 ; §5.27 → 8 ; §5.29 (bureau) → 6 ; §5.30 (workflow, issue) → 4, 7 ;
  §5.31 `workflows`, `triage` → 5, 7 ; §5.33 J13h → 1 ; §5.34 entrées → 6, 7 ; §6 `workflow_resume` 3 et 4,
  `cli_covers_requests` 8, analyse et cycle 2, compilation et `max_parallel` 3.
- **Scan des étapes** : Steps 0 de J13a T8, J13d T3, J13c T2 repris en tâche 3 sans nouvelle décision ; chaque tâche a
  tests rouges, commande filtrée, commit.
- **Types** : `Workflow`, `WorkflowStep`, `TriageDraft`, `SchedulePreview` (1) ; `WorkflowFile`, `StepKind`, `parse`,
  `check` (2) ; `tasks`, `run::start` (3) ; `scan` (4) ; `VERB_OF`, `APP_ONLY` (8) — chacun défini une fois.
- **Review Focus** : 1 → `event_data_by_file_only`, `agent_step_framed` (3), `triage_file_body_on_stdin` (7) ; 2 →
  `project_file_listed_not_run`, `edit_drops_grant`, `waits_follow_workflow_grant`, `workflow_grant_human_only` (4) ;
  3 → `agent_step_closed_profile`, `agent_step_full_access_refused`, `agent_step_untrusted_repo_skipped` (3) ; 4 →
  `workflow_resume` (3), `approval_once` (6) ; 5 → `triage_bundle_filtered`, `triage_file_human_only` (7).
- **Proportion** : neuf tâches ; aucune table neuve (`workflows`, `triage_drafts` de J13a ; exécutions de J10).
