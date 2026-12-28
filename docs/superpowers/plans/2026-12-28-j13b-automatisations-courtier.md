# J13b — Automatisations, accord, profil fermé, courtier : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** deuxième des neuf plans de J13 (**J13a → J13b → (J13c ∥ J13d) → …**, spec §7). J13b (13 tâches) part de
`main` après la fusion de J13a. Il fait tourner une automatisation sans humain, sous règle explicite :
- `Schedule` et sa forme texte, planificateur qui dort jusqu'à l'échéance, grâce, étalement ;
- exécutions : cible, setup et confiance, prévérification, lancement d'un chat de J7, reprise, fin, annulation,
  historique ;
- empreinte, accord humain, surveillance pendant l'exécution ;
- profil fermé par rôle, courtier branché sur J7, jeton de chat ;
- « Besoin de vous » (file, réponses, cartes `setup` du coffre), plafonds ;
- CLI `automation`, `needs-you` ; `AppCommand.show_automation` (côté démon et CLI ; l'app l'ouvre en J13c).

**Portées (réconciliation du 2026-12-28, spec §12.1).** Chaque tâche de ce plan qui branche une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J13B`), variante par variante selon la table
du §12.1 de la spec, avec sa ligne de `scope_rule_exhaustive` et un cas de `tests/link.rs` (lien `read` : une lecture
permise, une écriture `scope_denied`).

**Goal :** une automatisation créée par la CLI, accordée par la confirmation de J8a, tourne à l'heure avec un faux
Claude dans son espace ; ce qui sort de sa liste fermée attend dans « Besoin de vous » ; une modification l'empêche de
repartir sans nouvel accord ; rien ne tourne sans accord, jamais en accès complet sur texte de tiers.

**Architecture :**
- **Runtime** : `crates/nyris-runtime/src/schedule.rs` (pur : `parse`, `format`, `next_after`, `spread_offset`,
  `occurrences`).
- **Démon** : module `crates/nyris-daemon/src/automations/` : `mod.rs` (registre, `dispatch` des familles 360, 361,
  363, 364), `spec.rs` (`AutomationSpec`, forme canonique, empreinte), `grant.rs`, `scheduler.rs`, `run.rs`
  (machine d'une exécution), `precheck.rs`, `profile.rs`, `broker.rs`, `needs_you.rs`, `limits.rs`, `watch.rs`
  (surveillance des chemins couverts) ; `db/automations.rs`. Crochet dans `chat/` de J7 : `chat/policy.rs`
  (`PermissionPolicy`). `upkeep/cleanup/evidence.rs` : rang `AutomationRun`.
- **CLI** : `crates/nyris-cli/src/{automation.rs,needs_you.rs}`.
- **App** : rien de visible hors de la confirmation de J8a (déjà là) et des notifications de J6c ; la page arrive en
  J13c.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost, rusqlite 0.44, `jiff` 0.2.46 (déjà direct), `notify` 9 (déjà
direct), `sha2`. Aucun crate neuf.

**Spec :** §3 (agents) ; §4 (courtier) ; §5.1 ; §5.3 en entier ; §5.4 en entier ; §5.5 en entier ; §5.6 en entier ;
§5.7 en entier ; §5.13 (« Besoin de vous » : genres, réponses, notifications) ; §5.26 (couture J7, jeton de chat,
`activity_feed`, `Scope`) ; §5.27 (lignes 360, 361, 363, 364, événements 61, 62, `AppCommand` 38) ; §5.30 (verbes
`automation`, `needs-you`) ; §5.31 (espaces d'exécution) ; §5.34 (planificateur) ; §6 ; §11 points 2, 8, 12, 16.

**Sources (MIT) :** Orca, commit `aa011193` : `src/shared/automations/automation-definition.ts`,
`scheduling/{automation-schedule-parsing,automation-schedule-spread}.ts`, `src/main/automations/
{automation-due-runs,automation-trigger-runs}.ts`, `launch/automation-precheck.ts`, `history/{automation-run,
automation-run-retention,automation-session-reuse}.ts`, `persistence/scheduling-automations/
automation-definition-operations.ts` (grâce 720). Crédit en tâche 13.

**Écarts du plan avec la spec :** aucun.

## Carte du parallélisme

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{automations,daemon,cli}.proto`, `nyris-protocol/src/lib.rs` |
| 2 | **R** (runtime) | 2 | `nyris-runtime/src/schedule.rs` |
| 2 | **D** (démon) | 3–11 | `nyris-daemon/src/{automations/*,chat/policy.rs,db/automations.rs,server.rs,upkeep/cleanup/evidence.rs}` |
| 3 | **C** (CLI) | 12 | `nyris-cli/src/{automation.rs,needs_you.rs,main.rs}` |
| 4 | seule | 13 | bout en bout, notices |

## Numéros

Table de `2026-12-28-j13a-contrats-coffre-filtre.md`, colonne J13b : `Request` 360 `automation_op`, 361 `run_op`, 363
`needs_you_op`, 364 `limits_op` ; `Response` 170 `automation_reply`, 172 `needs_you_reply` ; `Event` 61
`automations_changed`, 62 `needs_you_changed` ; `AppCommand` 38 `show_automation` ; `oneof` partagés d'`automations.proto`
1–29 ; capacité `automations.v1`.

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J13b.

**Accord** (§5.3)
- « Empreinte = SHA-256 de `nyris-automation/v1\0` + encodage `prost` + empreintes des contenus désignés. Le démon la
  calcule, jamais reprise d'un client. »
- « seul un humain accorde : par l'app (connexion de genre effectif app), ou par la confirmation de J8a […] ; `--yes`
  et `--approve` n'accordent jamais ; venue d'un agent, la demande sort en 3 (`confirmation_required`). »
- « `AutomationOp.grant` porte l'empreinte montrée (`{id, digest}`) ; empreinte courante différente → refus
  `grant_stale`. » « toute écriture […] remet `grant_digest` à vide. » « au départ de chaque exécution, empreinte
  recalculée ; différente → `skipped_unconfirmed` » ; « pendant l'exécution, `notify` surveille les chemins couverts
  et toute écriture interrompt le chat (`grant_lost`) ».
- Caractères d'étiquette (U+E0000–E007F) et contrôles bidirectionnels refusés (`hidden_characters`).

**Rôles et courtier** (§5.4) : la table « Listes fermées par rôle » mot pour mot ; « Nyris n'accorde rien au-delà de
la liste fermée du rôle » ; « Codex refusé en `look_around`, en `conversation` et dans toute exécution à entrée de
tiers » ; « Agents ACP […] refusés dans tout rôle sans humain (`agent_profile_unsupported`) » ; « un déclencheur qui
porte une entrée de tiers interdit l'accès complet (`full_access_untrusted_trigger`) » ; « aucun chat ni aucune
exécution portant un `bot_id` ne tourne en accès complet (`full_access_bot`) » ; « au-delà de 24 h sans réponse […]
`expired` ».

**Planification** (§5.5) : préréglages, cron (5 champs, 2 Kio), RRULE restreinte ; « deux occurrences séparées d'au
moins 10 min » ; étalement 0–3 min par FNV-1a pour une cadence ≥ 15 min ; grâce 720 min par défaut (0 à 10 080), une
seule exécution rattrapée, les autres repliées en `skipped_missed` ; « le planificateur dort jusqu'à la prochaine
échéance […] saut d'horloge détecté (écart > 2 s […], vérifié toutes les 30 s) ».

**Exécutions** (§5.6) : états et sauts mot pour mot ; prévérification 60 s par défaut, 1–600 s, shell sans fichier de
démarrage, 4 000 caractères gardés par sortie ; « Exécuter maintenant » la saute ; arguments en plus : modèle, effort,
`--add-dir` ; « Annuler » interrompt puis arrête le chat ; 100 exécutions par automatisation, purge à 90 jours.

**Plafonds** (§5.7) : la table mot pour mot ; « réglages `automations.*` et `bots.*` en base, écrits par l'app seule » ;
clés de `daemon_settings`.

**Interface** : textes de l'app en français ; codes d'erreur stables (§5.27) ; messages du démon en anglais.

**Machine et tests** : portes de J13a ; faux Claude et faux Codex de J7 (enregistrent `argv`, environnement, fichier
`--settings`) ; horloge suspendue (`tokio::time::pause`) pour le planificateur ; aucun processus laissé derrière soi.

## Review Focus

1. **Rien ne tourne sans accord** : création par un agent, modification, fichier couvert changé pendant l'exécution.
   → tâches 4, 8 (`agent_created_not_granted`, `edit_clears_grant`, `covered_file_write_interrupts_run`).
2. **Le profil fermé est réellement fermé** : `argv` et `--settings` du faux Claude ; aucune source de réglages
   utilisateur ; environnement en liste blanche. → tâche 6 (`claude_profile_argv_for_each_role`,
   `profile_env_whitelist`).
3. **Le courtier ne dit jamais oui hors liste** : une demande hors liste attend ; `look_around` refusé. → tâche 7
   (`broker_table`, `run_waits_on_out_of_list_request`).
4. **Planificateur** : grâce, étalement, heure d'été, saut d'horloge. → tâche 3 (`grace_runs_latest_once`,
   `dst_gap_slides`, `clock_jump_wakes`).
5. **Genre effectif** : une CLI qui se dit app n'accorde pas. → tâche 4 (`grant_refused_from_cli_claiming_desktop`).

### Task 1 : messages de J13b

**Files :** Modify `proto/nyris/v1/{automations,daemon,cli}.proto`, `crates/nyris-protocol/src/lib.rs` ; Test :
`crates/nyris-protocol/tests/numbers.rs`.

**Interfaces :**
- Produces (section `// J13b` d'`automations.proto`) :
  - `Schedule { oneof kind { Preset preset = 1; string cron = 2; string rrule = 3; } string timezone = 4; bool
    timezone_explicit = 5; }` ; `Preset { PresetKind kind = 1; uint32 minute = 2; uint32 hour = 3; repeated uint32
    days = 4; }` ;
  - `Target { oneof kind { string workspace_id = 1; PerRun per_run = 2; string bot_id = 3; } }`, `PerRun { string
    project_id = 1; string base_branch = 2; }` ;
  - `AutomationSpec { string name = 1; string prompt = 2; string agent = 3; string model = 4; string effort = 5;
    Level level = 6; Target target = 7; Schedule schedule = 8; repeated Trigger triggers = 9 /* J13c remplit */;
    Precheck precheck = 10; bool reuse_session = 11; uint32 grace_minutes = 12; Limits limits = 13; string bot_id = 14;
    repeated string extra_args = 15; ResultsTo results_to = 16; Once once = 17; }` ;
  - `Automation { string id = 1; AutomationSpec spec = 2; bool enabled = 3; string digest = 4; string grant_digest = 5;
    Level grant_level = 6; int64 next_run_at = 7; int64 last_run_at = 8; string last_status = 9; string created_by =
    10; }` ;
  - `Run { string id = 1; string automation_id = 2; uint32 number = 3; string trigger = 4; string status = 5; string
    error_code = 6; repeated string error_params = 7; int64 scheduled_for = 8; int64 started_at = 9; int64 ended_at =
    10; string chat_id = 11; string workspace_id = 12; Usage usage = 13; PrecheckResult precheck = 14; uint32
    occurrence_count = 15; string title = 16; }` ;
  - `AutomationOp { oneof op { AutomationList list = 1; AutomationGet get = 2; AutomationSave save = 3; AutomationRemove
    remove = 4; AutomationPause pause = 5; AutomationResume resume = 6; AutomationRunNow run_now = 7; AutomationGrant
    grant = 8; /* 9–29 : J13b ; 30–49 : J13c (watch_pr = 30) */ } }` ; `AutomationGrant { string id = 1; string digest
    = 2; Level level = 3; }` ;
  - `RunOp { oneof op { RunList list = 1; RunGet get = 2; RunCancel cancel = 3; } }` ;
  - `NeedsYou { string id = 1; string kind = 2; string bot_id = 3; string automation_id = 4; string run_id = 5; string
    chat_id = 6; NeedsYouPayload payload = 7; int64 created_at = 8; }` ; `NeedsYouPayload { oneof kind { GrantCard
    grant = 1; PermissionCard permission = 2; QuestionCard question = 3; SetupCard setup = 4; /* 5–19 : J13d–J13g
    (access, held, item…) */ } }` ; `NeedsYouOp { oneof op { NeedsYouList list = 1; NeedsYouAnswer answer = 2;
    NeedsYouDismiss dismiss = 3; } }` ;
  - `LimitsOp { oneof op { LimitsGet get = 1; LimitsSet set = 2; } }`, `Limits` (champs du §5.7) ;
  - `AutomationReply { oneof result { Automations list = 1; Automation automation = 2; Runs runs = 3; Run run = 4;
    Limits limits = 5; /* 6–29 J13b, 30–49 J13c, 50–69 J13h */ } }` ; `NeedsYouReply { repeated NeedsYou items = 1; }` ;
  - `AutomationsChanged { repeated string kinds = 1; repeated string automation_ids = 2; repeated string run_ids = 3;
    repeated string workflow_ids = 4; }` ; `NeedsYouChanged { repeated string bot_ids = 1; uint32 count = 2; }` ;
  - `cli.proto` : `ShowAutomation show_automation = 38;` (`automation_id`, `run_id`, `workflow_id`).
- [ ] **Step 1 :** `numbers.rs` étendu (360, 361, 363, 364, 170, 172, 61, 62, 38) → FAIL ; implémenter ; → PASS.
- [ ] **Step 2 :** commit « J13b : messages des automatisations ».

### Task 2 : `schedule.rs` (runtime, pur)

**Files :** Create `crates/nyris-runtime/src/schedule.rs` ; Modify `crates/nyris-runtime/{Cargo.toml,src/lib.rs}`
(`jiff`) ; Test : `#[cfg(test)]`.

**Interfaces :**
- Produces : `pub fn parse(text: &str) -> Result<v1::Schedule, ScheduleError>` (formes `hourly :15`, `daily 09:00`,
  `weekdays 09:00`, `weekly mon,thu 09:00`, `cron …`, `rrule …`) ; `pub fn format(s: &v1::Schedule) -> String` ;
  `pub fn next_after(s, after: jiff::Timestamp, tz: &jiff::tz::TimeZone) -> Option<Timestamp>` ; `pub fn
  min_gap_ok(s, tz) -> bool` (≥ 10 min sur les 730 prochains jours ou 2 000 occurrences) ; `pub fn spread_offset(id:
  &str, gap: Duration) -> Duration` (FNV-1a, 0 si gap < 15 min, sinon < 3 min) ; `pub fn describe_fr(s) -> String`
  (« chaque jour ouvré à 09:00, Europe/Paris »).
  `ScheduleError::{Invalid(String), TooFrequent}` → codes `schedule_invalid`, `schedule_too_frequent`.
- [ ] **Step 1 : tests rouges** : `schedule_text_roundtrip` (chaque forme) ; `rrule_subset` (`INTERVAL=1`,
  `BYSECOND=0`, `WKST` tolérés ; `INTERVAL=2`, `COUNT`, `UNTIL`, `BYMONTH` refusés) ; `cron_five_fields_and_2k` ;
  `dst_gap_slides` (Europe/Paris, 02:30 le jour du passage à l'heure d'été → 03:00) ; `dst_overlap_once` ;
  `too_frequent_refused` (`cron */5 * * * *`) ; `spread_stable_and_bounded` ; `describe_fr_examples`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS.
- [ ] **Step 3 :** commit « J13b : plannings, forme texte unique ».

### Task 3 : planificateur

**Files :** Create `crates/nyris-daemon/src/automations/{mod.rs,scheduler.rs}`, `crates/nyris-daemon/src/db/
automations.rs` ; Modify `crates/nyris-daemon/src/{server.rs,lib.rs,db.rs}` ; Test : `#[cfg(test)]` de
`scheduler.rs`.

**Interfaces :**
- Produces : `pub(crate) struct Scheduler { wake: Notify, … }` ; tâche unique qui calcule la prochaine échéance (avec
  étalement) de toutes les automatisations actives, dort (`sleep_until`), se réveille sur `wake.notify_one()` (toute
  écriture), sur arrêt (`WriteGate::closing`) et sur saut d'horloge (vérification toutes les 30 s : écart > 2 s entre
  `SystemTime` et `Instant`) ; à l'échéance : `run::start(automation, Trigger::Scheduled, scheduled_for)` ; grâce : la
  dernière occurrence manquée dans la grâce part une fois, les autres font **une** ligne `skipped_missed` avec
  `occurrence_count` ; une automatisation dont le planning ne s'évalue plus → ligne repliée `skipped_unavailable`,
  `next_run_at` gardé.
  `db/automations.rs` : `AutomationRow`, `RunRow`, `insert`, `update_spec` (efface l'accord), `set_grant`, `list`,
  `runs_page(automation_id, cursor, limit)`, `fold_skip(automation_id, code)`, `prune(automation_id)` (100, 90 jours,
  jamais une non finie).
- [ ] **Step 1 : tests rouges** (horloge suspendue, faux lanceur) : `scheduler_sleeps_until_due` (aucun réveil entre
  deux échéances hors vérification de 30 s) ; `run_starts_within_1s` ; `grace_runs_latest_once` (démon arrêté 3 h, 3
  occurrences manquées dans la grâce → une exécution + une ligne `skipped_missed` `occurrence_count = 2`) ;
  `beyond_grace_skipped` ; `clock_jump_wakes` ; `write_wakes_scheduler` ; `prune_keeps_unfinished`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS ; portes.
- [ ] **Step 3 :** commit « J13b : planificateur qui dort jusqu'à l'échéance ».

### Task 4 : définition, empreinte, accord

**Files :** Create `crates/nyris-daemon/src/automations/{spec.rs,grant.rs}` ; Modify `automations/mod.rs`,
`server.rs` (`dispatch`, `mutates_op`) ; Test : `#[cfg(test)]`, `crates/nyris-daemon/tests/automations.rs`.

**Interfaces :**
- Consumes : `consent`/`Confirmations`/`ConfirmHuman` de J8a, `effective_kind` (J8a), `describe` (J8a).
- Produces :
  - `spec.rs` : `fn validate(spec: &AutomationSpec, ctx: &Ctx) -> Result<(), v1::Error>` (nom ≤ 64, consigne ≤ 16 Kio,
    caractères cachés, `extra_args` ⊂ {`--model`, `--effort`, `--add-dir <chemin>`}, planning, accès complet interdit
    pour bot ou déclencheur de tiers, agent ACP refusé, Codex refusé si entrée de tiers) ; `fn digest(spec, contents:
    &CoveredContents) -> [u8; 32]` ; `struct CoveredContents { files: Vec<(PathBuf, [u8; 32])> }` ; `fn covered(spec,
    ctx) -> Result<CoveredContents>` (dossier du bot hors mémoire et avatar, script de prévérification, en accès
    complet : racine de l'espace, binaire d'agent, `CLAUDE.md`, `AGENTS.md`, `.claude/`, `.codex/`, `.mcp.json`) ;
    `fn show_hidden(text) -> String` (`⟦U+200B⟧`).
  - `grant.rs` : `async fn grant(state, conn, req: AutomationGrant) -> Result<Automation>` : genre effectif app → direct ;
    sinon `ConfirmHuman` de J8a avec `describe_grant(automation)` (texte français : nom, consigne, niveau, déclencheurs
    en mots, cible, prévérification « s'exécute avec vos droits, sans courtier ») ; empreinte recalculée, différente de
    `req.digest` → `grant_stale` ; copie des fichiers couverts (1 Mio) dans `<NYRIS_HOME>/grants/<id>/` ; rôle de chat
    sans humain → `human_required`.
  - `AutomationOp.save` : `created_by` = « vous » ou « <agent> · chat <n> » d'après le jeton ; toute écriture efface
    l'accord et crée une carte `grant` (« Confirmer la nouvelle version ») ; `remove` destructif (règles de J8).
- [ ] **Step 1 : tests rouges** : `digest_stable_and_covers_files` (même spec → même empreinte ; un octet de
  `precheck.sh` change → autre) ; `hidden_characters_refused` ; `full_access_bot_refused` ;
  `full_access_untrusted_trigger_refused` (déclencheur de tiers simulé) ; `acp_agent_refused_unattended` ;
  `agent_created_not_granted` (save par un client au jeton de chat → `grant_digest` vide, carte `grant` créée) ;
  `edit_clears_grant` ; `grant_stale_on_changed_digest` ; `grant_refused_from_cli_claiming_desktop` (pas de
  `HumanConfirm` → `confirmation_required`, sortie 3 côté CLI) ; `grant_from_chat_role_refused`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS ; portes.
- [ ] **Step 3 :** commit « J13b : empreinte et accord humain ».

### Task 5 : crochet de permission dans J7 (`chat/policy.rs`)

**Files :** Create `crates/nyris-daemon/src/chat/policy.rs` ; Modify `crates/nyris-daemon/src/chat/{mod.rs,claude/*,
codex/*}` (point où une demande de permission ouvre une carte, J7b et J7c) ; Test : `#[cfg(test)]`, tests de chat de
J7 avec le faux Claude.

**Interfaces :**
- Produces : `pub(crate) trait PermissionPolicy: Send + Sync { fn decide(&self, chat: &ChatMeta, req:
  &PermissionRequest) -> PolicyDecision; }` ; `PolicyDecision::{Interactive /* carte de J7 inchangée */, Allow, Deny {
  message }, AskHuman }` ; `Chats::set_policy(Arc<dyn PermissionPolicy>)` ; défaut : `Interactive` pour tout chat sans
  `role` ou de rôle interactif ; `ChatMeta { role, bot_id, run_id }` lu des colonnes de `chats` (`0018`).
  `AskHuman` → la demande est enregistrée (`ChatItem` de J7, jamais un texte de l'agent) et une carte `permission`
  est créée par `needs_you::open_permission` (tâche 9) ; la réponse revient par `ChatRespond` de J7b.
- [ ] **Step 1 : tests rouges** : `interactive_chat_unchanged` (chat sans rôle → carte de J7 comme avant) ;
  `policy_deny_answers_agent` (faux Claude reçoit le refus avec le message) ; `policy_ask_human_waits` (état du chat
  `waiting{permission}`) ; `ask_human_card_from_recorded_request` (le texte de la carte vient de la demande enregistrée).
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS ; tests de J7 de chat toujours verts.
- [ ] **Step 3 :** commit « J13b : crochet de politique de permission dans les chats ».

### Task 6 : profil fermé (`profile.rs`)

**Files :** Create `crates/nyris-daemon/src/automations/profile.rs` ; Modify `crates/nyris-daemon/src/chat/{claude,
codex}/launch.rs` (paramètres internes `role`, `profile`) ; Test : `#[cfg(test)]`, faux Claude.

**Interfaces :**
- Consumes : `terminals/login_env.rs` (PATH du shell de connexion), catalogue de J6 (`nyris-runtime/src/agents.rs`).
- Produces :
  - `pub(crate) enum Role { Home, Conversation, Run, LookAround, ReplyOnly, Triage, Worker }` (texte stable pour la
    colonne `chats.role`) ; `pub(crate) const PROFILE_VERSION: u32 = 1` (entre dans l'empreinte) ;
  - `pub(crate) struct Profile { pub args: Vec<OsString>, pub settings_json: String, pub env: Vec<(OsString,
    OsString)>, pub mcp_config: Option<String> }` ; `fn claude(role, level, workdir, bot_dir: Option<&Path>,
    nyris_home, cli_verbs: &[&str]) -> Result<Profile>` (options de la spec §5.4, liste fermée du rôle en `allow`,
    `deny` de la spec) ; `fn codex(role, level, workdir) -> Result<Profile>` (refus `agent_profile_unsupported` pour
    `LookAround`, `Conversation`, `ReplyOnly`, et pour `Run` si `third_party_input`) ; `fn env(captured_path: &OsStr)
    -> Vec<…>` (liste blanche) ;
  - **Vérification des options** : `fn check_cli(agent, version_help: &str) -> Result<(), MissingFlag>` : les options
    utilisées doivent figurer dans `--help` de la version installée, sinon `agent_profile_unsupported` (aucun
    lancement ouvert).
- [ ] **Step 1 : tests rouges** : `claude_profile_argv_for_each_role` (pour chaque rôle : `--setting-sources`,
  `--settings`, `--strict-mcp-config`, `--append-system-prompt` présents selon la spec ; jamais `user`) ;
  `settings_allow_list_per_role` (JSON comparé à un attendu par rôle) ; `deny_rules_present` ; `profile_env_whitelist`
  (`NODE_OPTIONS`, `DYLD_INSERT_LIBRARIES`, `ANTHROPIC_API_KEY`, `CODEX_HOME` posés chez le parent → absents) ;
  `codex_refused_roles` ; `missing_flag_refuses_launch` (faux `--help` sans `--strict-mcp-config` → refus).
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS.
- [ ] **Step 3 :** commit « J13b : profil fermé par rôle ».

### Task 7 : courtier (`broker.rs`) et jeton de chat

**Files :** Create `crates/nyris-daemon/src/automations/broker.rs` ; Modify `automations/mod.rs`, le jeton de chat
(J10a s'il est fusionné ; sinon `chat/token.rs` neuf, même forme que `NYRIS_AGENT_TOKEN` de J6) ; Test : `#[cfg(test)]`.

**Interfaces :**
- Produces : `pub(crate) fn decide(role: Role, level: Level, req: &PermissionRequest, list: &ClosedList) -> Decision`
  (pure) ; `impl PermissionPolicy for Broker` ; `pub(crate) fn level_of(op: &AutomationOpKind) -> link::scope::Level` (J11a2 ; table de la spec §12.1), appelée par le bras
  d'`AutomationOp` dans `link/scope.rs` ;
  refus par jeton : rôles `LookAround`, `ReplyOnly`, `Triage` + opération qui écrit → `role_read_only` ; tout rôle sans
  humain + `grant`, coffre, qui peut demander, connexion d'un service → `human_required`.
- [ ] **Step 1 : tests rouges** : `broker_table` (table de cas : rôle × demande → décision, une ligne par case de la
  table de la spec) ; `run_waits_on_out_of_list_request` (faux Claude demande `Bash(rm -rf x)` en `run` → carte
  `permission`, chat en attente) ; `look_around_denies_write` ; `reply_only_tool_call_stops_chat` ;
  `token_role_read_only` ; `token_human_required_for_grant`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS.
- [ ] **Step 3 :** commit « J13b : courtier par rôle, jeton de chat ».

### Task 8 : exécution (`run.rs`, `precheck.rs`, `watch.rs`)

**Files :** Create `crates/nyris-daemon/src/automations/{run.rs,precheck.rs,watch.rs}` ; Modify `automations/mod.rs`,
`projects/create.rs` (paramètre interne `owner: WorkspaceOwner` pour `per_run`), `upkeep/cleanup/evidence.rs` ; Test :
`#[cfg(test)]`, `crates/nyris-daemon/tests/automations.rs`.

**Interfaces :**
- Consumes : `WorkspaceCreate` interne (J3c), `HookTrust`, `ChatTrust` (J7 §5.15), `ChatCreate`/`ChatSend`/
  `ChatInterrupt`/`ChatStop` internes de J7, `Profile` (T6), `limits` (T10).
- Produces :
  - `pub(crate) async fn start(state, automation: &Automation, trigger: Trigger, scheduled_for: i64) -> RunId` : ordre
    fixe — bots coupés ? → `skipped_bots_off` ; plafonds (T10) ; empreinte = accord ? sinon `skipped_unconfirmed` ;
    cible (espace existant, `per_run` créé avec `Workspace.automation_id`, dossier du bot) ; setup approuvé et
    `ChatTrust` ? sinon `skipped_untrusted` + carte ; prévérification (planifiée ou déclenchée seulement) ;
    reprise de session ou chat neuf (`role = Run`, profil, consigne précédée de l'en-tête de la spec) ; surveillance
    (`watch.rs`) ; fin par l'état du chat (`completed`, `failed`) ; usage relevé du chat.
  - `precheck.rs` : `async fn run(cmd: &str, cwd, path: &OsStr, timeout) -> PrecheckResult` (`zsh -f -c`, `bash
    --noprofile --norc -c`, `cmd /d /c`, arbre tué, 4 000 caractères par sortie).
  - `watch.rs` : `notify` sur les chemins couverts ; écriture → `ChatInterrupt`, `ChatStop`, `grant_lost`, accord
    effacé, carte.
  - `RunOp.cancel` : `ChatInterrupt` puis `ChatStop`, `cancelled`.
  - Redémarrage : `running` dont le chat se reprend et dont l'accord vaut → continue ; sinon `lost`.
  - `evidence.rs` : `AutomationRun` par rang (au-delà des 3 derniers de la même automatisation, 10 min sans terminal
    vivant).
- [ ] **Step 1 : tests rouges** (faux Claude, faux git de J3) : `run_happy_path` (exécution planifiée → chat `run`
  lancé avec le profil, en-tête dans la consigne, `completed`, usage rangé) ; `precheck_nonzero_skips` ;
  `precheck_timeout_kills_tree` ; `run_now_skips_precheck` ; `untrusted_repo_skipped_with_card` ;
  `per_run_workspace_marked` (`Workspace.automation_id` posé) ; `reuse_session_same_grant_only` ; `busy_skipped` ;
  `covered_file_write_interrupts_run` ; `cancel_stops_chat` ; `restart_running_continues_or_lost` ;
  `cleanup_keeps_last_three_runs`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS ; portes.
- [ ] **Step 3 :** commit « J13b : exécutions, prévérification, surveillance ».

### Task 9 : « Besoin de vous » (`needs_you.rs`)

**Files :** Create `crates/nyris-daemon/src/automations/needs_you.rs` ; Modify `automations/mod.rs`, `server.rs`
(`ClientCaps.automations`, `forwards` pour 61 et 62) ; Test : `#[cfg(test)]`.

**Interfaces :**
- Consumes : `vault::{stage, commit_staged}` (J13a), notifications de J6c, `activity_feed::record` (J10c, si présent).
- Produces : `fn open(kind, payload, refs) -> NeedsYouId` ; `open_permission`, `open_grant`, `open_question`,
  `open_setup_secret(staged_id, label)` ; `NeedsYouOp.answer` : `permission` (« Oui une fois », « Non » + raison →
  `ChatRespond`), `grant` (→ `grant.rs`), `question` (réponse → chat), `setup` secret (`confirm_pending` →
  `commit_staged`) ; réponses humaines seulement (genre effectif app, ou CLI pour `question` quand le test humain
  passe) ; `NeedsYouChanged` regroupé 100 ms ; notification de J6c (« Scout attend votre accord », générique) ; si J10c
  est fusionné, la liste inclut ses `needs_human` en lecture et renvoie leurs réponses à `HumanAnswer`.
- [ ] **Step 1 : tests rouges** : `permission_answer_reaches_chat` ; `answer_refused_from_agent_token` ;
  `setup_secret_confirmed_only_by_app` ; `events_coalesced` ; `notification_text_generic`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS.
- [ ] **Step 3 :** commit « J13b : file Besoin de vous ».

### Task 10 : plafonds (`limits.rs`)

**Files :** Create `crates/nyris-daemon/src/automations/limits.rs` ; Test : `#[cfg(test)]`.

**Interfaces :**
- Produces : `struct Limits` (valeurs de la table, clés `automations.*`, `bots.*` de `daemon_settings`) ; `LimitsOp.set`
  (genre effectif app seulement, sinon `human_required`) ; `fn admit(automation, now) -> Admit::{Go, Wait(until),
  Skip(code)}` (vivantes en tout, par automatisation, par jour au fuseau de l'automatisation, coût du jour) ; compteurs
  de jetons d'une exécution (→ `capped`) ; durée hors attente humaine (→ `capped`) ; fenêtre d'usage de J6d à 80 % →
  `skipped_usage_limit`.
- [ ] **Step 1 : tests rouges** : `live_runs_cap_waits_then_skips` ; `daily_cap_resets_at_local_midnight` ;
  `tokens_cap_interrupts` ; `waiting_time_not_counted` ; `limits_set_refused_from_cli`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS.
- [ ] **Step 3 :** commit « J13b : plafonds écrits par l'app seule ».

### Task 11 : `dispatch`, `mutates_op`, événements, capacité

**Files :** Modify `crates/nyris-daemon/src/server.rs`, `automations/mod.rs` ; Test : `#[cfg(test)]` de `server.rs`.

**Interfaces :**
- Produces : bras 360, 361, 363, 364 ; `mutates_op` par opération (`save`, `remove`, `pause`, `resume`, `grant`, `set`,
  `answer`, `dismiss` → vrai ; `list`, `get`, `run_now`, `cancel` → faux) ; `CAP_AUTOMATIONS` annoncée ;
  `ClientCaps.automations` ; `forwards` : 61 et 62 aux seuls clients `automations.v1` ; `AppCommand.show_automation`
  relayé (J8a) quand la CLI le demande.
- [ ] **Step 1 : tests rouges** : `automation_ops_mutates_table` ; `events_only_to_automations_clients` ;
  `hello_announces_automations_cap`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS.
- [ ] **Step 3 :** commit « J13b : routage et capacité automations.v1 ».

### Task 12 : CLI `automation`, `needs-you`

**Files :** Create `crates/nyris-cli/src/{automation.rs,needs_you.rs}` ; Modify `crates/nyris-cli/src/main.rs` ; Test :
`crates/nyris-cli/tests/automation.rs`.

**Interfaces :**
- Produces : `nyris automation list|show|create|edit|remove|run|runs|cancel-run|pause|resume|grant` (alias
  `automations`) ; `create` : `--name`, `--prompt` ou `--prompt-file`, `--agent`, `--model`, `--effort`, `--level`,
  `--workspace <sélecteur>` | `--project <sélecteur> --per-run [--base <branche>]`, `--schedule "<texte>"` ou
  `--hourly :MM` `--daily HH:MM` `--weekdays HH:MM` `--weekly <jours> HH:MM`, `--timezone`, `--precheck`,
  `--precheck-timeout`, `--reuse-session`, `--grace-minutes`, `--add-dir` ; `grant <id>` : confirmation de J8a, sortie 3
  si appelée par un agent ; `run <id>` ; `runs <id> [--limit]` ; `cancel-run <run>` ; `--json` partout (objets nus).
  `nyris needs-you list|answer <id> --choice …`.
- [ ] **Step 1 : tests rouges** : `automation_create_json_shape` ; `create_by_agent_pending` (sortie 0, état « à
  confirmer ») ; `grant_by_agent_exit_3` ; `schedule_flags_same_text` (`--daily 09:00` ≡ `--schedule "daily 09:00"`) ;
  `remove_needs_yes` ; `needs_you_answer_from_agent_refused`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS ; portes.
- [ ] **Step 3 :** commit « J13b : nyris automation et needs-you ».

### Task 13 : bout en bout, notices (seule)

**Files :** Modify `THIRD_PARTY_NOTICES.md` (Orca : modèle d'automatisation, préréglages, RRULE restreinte, grâce de
720 min, étalement de 3 min, prévérification 60 s et 4 000 caractères, 100 exécutions) ; Test :
`crates/nyris-daemon/tests/automations.rs`.
- [ ] **Step 1 : test** `e2e_create_grant_run_edit` : CLI (jeton d'agent) crée → `pending_grant` ; client app accorde ;
  horloge avancée → exécution, faux Claude reçoit le profil `run`, demande `Bash(rm x)` → carte → client app « Non » →
  faux Claude reçoit le refus → `completed` ; CLI modifie la consigne → accord effacé → échéance suivante
  `skipped_unconfirmed`.
- [ ] **Step 2 :** portes complètes ; porte Windows (`precheck` en `cmd /d /c`).
- [ ] **Step 3 :** commit « J13b : bout en bout des automatisations ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Déclencheurs d'événements (`Trigger`), `watch_pr`, page et modale riche | J13c |
| Chats `home`, `conversation`, `worker` (rôles déjà dans `Role`) | J13d, J13f |
| Genres `access`, `held`, `item` de `NeedsYouPayload` (5–19) | J13d, J13f |
| Rôles `LookAround`, `ReplyOnly` (profil prêt) | J13e |

## Self-review

- **Couverture de la spec** : §5.3 → 4, 8 ; §5.4 → 5, 6, 7 ; §5.5 → 2, 3 ; §5.6 → 8 ; §5.7 → 10 ; §5.13 (file) → 9 ;
  §5.26 (J7 exigée, jeton, `activity_feed`, `Scope`) → 5, 7, 9 ; §5.27 lignes J13b → 1, 11 ; §5.30 → 12 ; §5.31
  espaces d'exécution → 8 ; §5.34 → 3 ; §11 points 2, 8, 12, 16 → 4 à 7.
- **Types** : `Role`, `Profile` (T6) repris par T7, T8 ; `PermissionPolicy` (T5) implémenté par T7 ; `Schedule` (T1,
  T2) par T3, T12 ; `NeedsYouPayload` (T1) par T9.
- **Review Focus** : les cinq lignes ont leur test.
- **Proportion** : signatures, valeurs, assertions ; aucun corps.
