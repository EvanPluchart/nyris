# J13e — Bots : tour d'horizon, mémoire, groupes, import : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j13*.md` et la spec
> `2026-12-28-j13-bots-automatisations-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** cinquième plan de J13 (J13a → (J13b ∥ J13c) → J13d → (**J13e** ∥ J13f) → (J13g ∥ J13h) → (J13i ∥
J13j)), 10 tâches, un seul agent lourd (J13f avance à côté). Part de `j3-projets` **après la fusion de J13d** : il
remplit les emplacements « Suggestions » et « Prochain tour d'horizon » de l'accueil de J13d, branche
`OutboundTarget::Memory` (J13d T10) et `broker::look_around_read` (J13a T7, faux pour tout jusqu'ici). Plans amont lus :
J7a/J7c (chats, Codex), J8c (plan et `--approve`), J10a/J10b (courrier, exécutions, travailleurs), J13a, J13b, J13d.

**Goal :** chaque bot fait seul, en lecture seule, son tour d'horizon et range sa mémoire la nuit avec « Annuler » ;
plusieurs bots du même hôte travaillent dans une salle avec l'humain ; un bot d'Orca, d'OpenClaw, d'Hermes, d'OpenBot ou
d'un dossier exporté s'importe par un plan relu, sans accord et en pause.

**Architecture :**
- **Protocole** : section `// J13e` de `bots.proto` ; `Bot` gagne 60–69 ; `OrchSend.group_post = 360`
  (`orchestration.proto`) ; capacité `bots.routines.v1` (`CAP_BOT_ROUTINES`).
- **Runtime** : `nyris_runtime::bots::{look_around (pur : heures, échéance), memory (pur : oublier, versions),
  group (pur : mentions, profondeur), import (pur : refus de fichiers, plan)}`.
- **Démon** : `crates/nyris-daemon/src/bots/{look_around.rs,upkeep.rs,memory.rs,groups.rs,import/{mod.rs,reader.rs,
  sources.rs,plan.rs}}` ; touche `automations/{broker.rs,runner.rs,scheduler.rs}` (J13a), `bots/{home.rs,mail.rs,
  preamble.rs}` (J13d), `orch/{mail.rs,runs.rs}` (J10a), `server.rs`.
- **CLI** : `crates/nyris-cli/src/{bot.rs,bot_group.rs,bot_import.rs}`, guide `crates/nyris-cli/guides/nyris-cli/bot.md`.
- **App** : `crates/nyris-app/src/bots/{home.rs,memory.rs,groups.rs,import.rs}` ; palette « Importer un bot… ».

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox 0.10, rusqlite 0.44, `serde_json`, `similar` (déjà au lock
par J13a pour la différence de fichiers), `jiff` (J13a), gpui. **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j13-bots-automatisations-design.md` : §5.3 (rôles `look_around`,
`reply_only`) ; §5.14, §5.15, §5.16 en entier ; §5.18 (mémoire, plan d'import) ; §5.30 (plan d'import) ; §5.31 lignes
`bot memory`, `bot group`, `bot import` ; §5.33 ligne J13e ; §5.34 « Importer un bot… » ; §6 (`bot_memory_upkeep`,
`bot_import_paused`, liste blanche du tour d'horizon, lecteur d'import, `memory_private_only` part tour d'horizon) ;
§7 « J13e » ; §8 l. 740, 741, 742, 745, 463, 465, 466. Plan socle : `2026-12-24-j13a-socle-automatisations.md`.

**Sources (MIT) :** Orca (Lovecast Inc., `aa011193`, `/Users/e-pluchart/projects/perso/.refs/orca`) :
`src/main/bots/bot-look-around-{policy,schedule,shell-syntax}.ts`, `src/shared/bots/bot-look-around.ts` (heures :
`every-4h` 8, 12, 16, 20 ; `every-2h` 8 à 20 de 2 en 2 ; `twice-daily` 8 et 13 ; `mornings` 8 ; `focus` ≤ 500 ;
suggestions : titre 80, raison 400, action 2 000, 5 par tour), `src/main/bots/bot-memory-tidy-up*.ts`,
`bot-memory-history.ts`, `bot-group-*.ts`, `bot-import-sources.ts` (racines d'OpenClaw, Hermes, OpenBot ; 24 bots par
app ; noms de dossiers et ligne `Name` d'`IDENTITY.md` seulement), `src/cli/specs/bot.ts` (verbes `memory forget`,
`work list|forget`, `look-around set`, `import sources|read|plan|done` et leurs textes, traduits),
`src/main/bots/{bot-home.ts,profile-state-root.ts}` (dossiers `~/.orca/bots/<dossier>/`). Aucun code GPL lu.

**Écart avec la spec §7 :** aucun dans l'ordre (dix tâches). Précisions :
- **Requêtes ajoutées au §5.33** : `BotSuggestionTake` (une suggestion devient un élément au clic), `BotMemoryGet` et
  `BotMemorySet` (éditeur de mémoire de l'accueil, lu aussi par les téléphones), `BotWorkList`, `BotWorkForget`
  (`bot work list|forget` du §5.31), `BotGroupRead` (posts d'une salle), `BotImportApply` (l'accord du plan, forme de
  J8c). `BotImportRead` ne lit que sous une racine rendue par `BotImportSources` ou un dossier choisi par l'humain dans
  la fenêtre d'import (tenu une heure en mémoire) : un agent ne s'en sert pas pour lire n'importe quel fichier.
- **Orca** : les fiches des bots et les automatisations d'Orca vivent dans `profile-state.db` (SQLite,
  `src/main/persistence/profile-state/`) ; le lecteur refuse les bases (§5.16). Nyris lit donc les dossiers
  `~/.orca/bots/*/` (`SOUL.md`, `MEMORY.md`, `skills/`), et, **si** la commande `orca` est trouvée, `orca bot list
  --json` et `orca automations list --json` (environnement réduit de J13a, 10 s, sortie bornée à 1 Mio) ; sans elle, les
  plannings vont dans « Reste » avec la raison « Orca fermé ou CLI absente ». La base n'est jamais ouverte.
- **Niveaux importés** : un bot ou une automatisation venus d'ailleurs (Orca tourne en accès complet) arrivent au niveau
  « Défaut » ; les arguments refusés par J13a (`extra_args_refused`) sont retirés ; les deux vont dans « Change » du
  plan, jamais en échec `full_access_untrusted_trigger`.
- **Réglage du tour d'horizon hors empreinte** : comme `MEMORY.md`, `bots.look_around` et `bots.memory_upkeep`
  n'entrent pas dans l'empreinte du bot (le tour est en lecture seule, l'entretien sans outils) ; chaque changement
  écrit une ligne dans le chat d'accueil (Orca : « the chat shows what changed »).
- **Chat d'une salle par bot** : aucune table de J13a ne lie un bot et une salle à un chat ; la paire est tenue dans
  `daemon_settings` (`bots.groupChats`, JSON `{groupe: {bot: chat}}`), sans migration (règle de J13a). Point ouvert :
  une colonne si J14 en fait autre chose. **Amendement (pré-vol J13, C6)** : écart refusé ; la paire est
  `bot_group_members.chat_id` (colonne ajoutée à 0018 par J13a T2) ; aucune clé `bots.groupChats`.
- **Amendement (pré-vol J13, C10)** : il n'existe ni `automations/scheduler.rs` ni tic de chaque minute. `timer::run`
  de J13a (`automations/timer.rs`) appelle `bots::routines::tick(state, now)` à chaque réveil et compte
  `bots::routines::next_deadline(state)` (prochain créneau de tour d'horizon, prochaine vérification d'entretien) dans
  son attente ; partout où ce plan écrit `scheduler.rs` ou « chaque minute », lire `timer.rs` et cette règle.
- **Provenance d'un import** (pour « Mettre à jour ») : `<NYRIS_HOME>/imports/<bot_id>.json` (source, chemins,
  empreintes de ce qui a été écrit), **hors** du dossier du bot pour ne pas toucher son empreinte.
- **Mémoire du tour d'horizon** : le chat `look_around` ne reçoit pas `MEMORY.md` (ce n'est ni l'accueil ni un lieu
  privé) ; test nommé en tâche 2.

## Numéros (bloc J13e de la table de J13a)

| Message | Numéros | Noms |
|---|---|---|
| `Request` | 578…597 | 578 `bot_look_around_set`, 579 `bot_suggestions`, 580 `bot_suggestion_take`, 581 `bot_memory_get`, 582 `bot_memory_set`, 583 `bot_memory_forget`, 584 `bot_memory_undo`, 585 `bot_work_list`, 586 `bot_work_forget`, 587 `bot_group_create`, 588 `bot_group_list`, 589 `bot_group_add`, 590 `bot_group_remove`, 591 `bot_group_post`, 592 `bot_group_read`, 593 `bot_import_sources`, 594 `bot_import_read`, 595 `bot_import_plan`, 596 `bot_import_apply`, 597 `bot_import_done` |
| `Response` | 274…281 | 274 `suggestions`, 275 `bot_memory`, 276 `bot_work`, 277 `bot_groups`, 278 `bot_group_posts`, 279 `import_sources`, 280 `import_read_result`, 281 `import_plan` |
| `Event` | 112…114 | 112 `bot_group_changed`, 113 `bot_routines_changed`, 114 réserve |
| Champs de messages J0–J12 | 360…369 | `OrchSend.group_post = 360` |
| Champs de messages de J13a–J13d | 60…69 | `Bot.look_around = 60`, `Bot.memory_upkeep = 61`, `Bot.next_look_at_ms = 62`, `Bot.open_suggestions = 63` |

Portées : `SCOPE_READ` 579, 581, 585, 588, 592, 593, 594 ; `SCOPE_CONTROL` 578, 580, 583, 586, 587, 589–591, 595,
596, 597 ; `SCOPE_CONTROL_HUMAN_KIND` 582, 584 (éditeur et « Annuler » de la carte). Aucun code d'erreur neuf :
[**Amendement (pré-vol J13, C12)** : J13e emploie `access_denied` directement, sans `invalid_argument` d'attente ; le
premier fusionné de J13e et J13f ajoute `"access_denied" => 1` à `exit_for`, le second garde une seule ligne ; le
texte qui suit est remplacé par cette règle.]
`bot_relay_depth`, `bot_not_found`, `access_denied` (J13f le déclare ; ici `invalid_argument` tant que J13f n'est pas
fusionné, relevé en tâche 1), `plan_approval_required` et `plan_changed` (J8).

## Global Constraints

Toutes celles de J13a et de J13d (reprises par renvoi, mot pour mot), plus :
- Tour d'horizon : « le courtier n'accepte que `git log|show|diff|status|rev-parse|ls-files`, `git branch` en liste
  seule ; `gh pr view|list|checks|diff`, `gh issue view|list`, `gh run view|list` sur `github.com` seulement, sans
  `--web`, `--method`, `--input`, `-f`, `-F`, `-X` ; `"$NYRIS_CLI"` aux seuls verbes de lecture ; aucune redirection,
  aucun enchaînement hors de ces commandes, aucun programme par chemin » ; refus : « Le tour d'horizon ne fait que
  lire : proposez-le en suggestion ». Codex en `--sandbox read-only`.
- Entretien : chat `reply_only` (Codex → Claude, J13a) ; « 64 Kio au plus, aucun secret par le filtre », sinon rien
  n'est écrit et une carte le dit ; dix versions dans `memory-history/`.
- Salles : bots du même hôte, noms distincts ; « profondeur de relais 3 » ; « 20 posts de bots par heure et par
  salle, puis la salle attend l'humain » ; « jamais d'accusé de réception » ; le post d'un autre bot est une entrée de
  tiers ; un chat de salle n'est pas un lieu privé (pas de `MEMORY.md`).
- Import : « Rien n'est écrit sans l'accord du plan » ; bot créé sans accord ; automatisations « en pause et sans
  accord » ; lecteur qui « refuse les fichiers de clés, de connexion, de session et les bases de données ; retire les
  lignes qui ressemblent à un secret ; ne suit aucun lien symbolique hors du dossier ; 10 Mio au plus ».
- Textes d'interface en français ; accent ambre `#e0a458` au focus et à la pastille seulement.

## Review Focus

1. **Le tour d'horizon qui écrit** : `gh api`, `gh pr view --web`, `gh issue list -X POST`, `git -c core.pager=… log`,
   `git branch -D x`, `git log > f`, `git status; rm x`, `/usr/bin/git log`, `"$NYRIS_CLI" bot item add`, un post Slack
   par la CLI. → tâche 2 (`look_around_whitelist`, `auto_role_read_only_look_around`).
2. **Une mémoire qui fait sortir un secret ou s'efface sans retour** : la nouvelle mémoire contient la valeur d'une
   variable de jeton, fait 65 Kio, porte un caractère d'étiquette ; « Annuler » après deux entretiens. → tâche 3
   (`bot_memory_upkeep`, `upkeep_refuses_secret`, `undo_twice`).
3. **Une boucle dans une salle** : A mentionne B qui mentionne A ; 21ᵉ post de bot dans l'heure ; une automatisation
   de salle dont le bot a quitté la salle. → tâche 5 (`group_depth_capped`, `group_hourly_cap_waits_human`), tâche 6
   (`room_automation_member_left`).
4. **Un import qui lit ce qu'il ne doit pas** : `auth.json`, `.env`, `credentials/`, `sessions/`, `*.db`, un lien
   `skills/x → ~/.ssh`, `BotImportRead` d'un chemin hors des racines. → tâche 7 (`import_reader_refusals`,
   `import_read_outside_roots`).
5. **Un import qui écrit sans accord ou accorde en douce** : `BotImportApply` avec une empreinte périmée ; un plan
   d'un bot en accès complet ; une automatisation importée active. → tâche 8 (`bot_import_paused`,
   `import_apply_stale_digest`, `import_levels_clamped`).

---

### Task 1 : contrat `bots.proto` (bloc J13e), capacité `bots.routines.v1`

**Files :** Modify `proto/nyris/v1/{bots.proto,daemon.proto,orchestration.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : `Bot`, `BotItem`, `Caller` (J13d) ; `OrchSend` (J10a).
- Produces :
  - `bots.proto`, section `// J13e` :
    - `LookAround { bool on = 1; string every = 2 /* every-4h|every-2h|twice-daily|mornings */; bool weekdays_only = 3;
      string focus = 4; int64 since_ms = 5; }` ; `MemoryUpkeep { string every = 1 /* nightly|weekly|never */; }` ;
      `Bot.look_around = 60`, `Bot.memory_upkeep = 61`, `Bot.next_look_at_ms = 62`, `Bot.open_suggestions = 63` ;
    - `BotLookAroundSet { string bot = 1; optional bool on = 2; optional string every = 3; optional bool weekdays_only =
      4; optional string focus = 5; Caller caller = 6; }` ;
    - `Suggestion { string id = 1; string title = 2; string reason = 3; string action = 4; string state = 5; int64
      created_at_ms = 6; }` ; `BotSuggestions { string bot = 1; bool all = 2; }` ; `Suggestions { repeated Suggestion
      items = 1; int64 last_look_at_ms = 2; int64 next_look_at_ms = 3; }` ; `BotSuggestionTake { string id = 1; bool
      take = 2 /* faux = écarter */; Caller caller = 3; }` (rend `BotItem` ou `Suggestions`) ;
    - `BotMemoryGet { string bot = 1; }` ; `MemoryVersion { string id = 1; int64 at_ms = 2; string cause = 3 /*
      upkeep|forget|edit|undo|import */; }` ; `BotMemory { string text = 1; string sha256 = 2; repeated MemoryVersion
      versions = 3; }` ; `BotMemorySet { string bot = 1; string text = 2; string base_sha256 = 3; Caller caller = 4; }` ;
      `BotMemoryForget { string bot = 1; string fact = 2; Caller caller = 3; }` (rend `BotMemory`) ; `BotMemoryUndo {
      string bot = 1; string version_id = 2; Caller caller = 3; }` ;
    - `BotWorkRow { string dispatch_id = 1; string state = 2; string agent = 3; string workspace_id = 4; string pr_url
      = 5; int64 started_at_ms = 6; string source = 7 /* titre du chat ou du lieu */; }` ; `BotWorkList { string bot = 1;
      Caller caller = 2; }` ; `BotWork { repeated BotWorkRow rows = 1; }` ; `BotWorkForget { Caller caller = 1; }` ;
    - `BotGroup { string id = 1; string name = 2; repeated string member_ids = 3; uint32 bot_posts_last_hour = 4; bool
      waiting_for_human = 5; int64 created_at_ms = 6; }` ; `BotGroupCreate { string name = 1; repeated string bots = 2;
      Caller caller = 3; }` ; `BotGroupList {}` ; `BotGroups { repeated BotGroup groups = 1; }` ; `BotGroupAdd { string
      group = 1; string bot = 2; Caller caller = 3; }` ; `BotGroupRemove { string group = 1; string bot = 2; Caller
      caller = 3; }` ; `BotGroupPostMsg { string id = 1; string author = 2 /* human|bot:<poignée> */; string body = 3;
      repeated string mentions = 4; uint32 depth = 5; string reply_to = 6; int64 created_at_ms = 7; }` ; `BotGroupPost
      { string group = 1; string body = 2; string reply_to = 3; Caller caller = 4; }` (rend `BotGroupPostMsg` par
      `BotGroupPosts`) ; `BotGroupRead { string group = 1; string before = 2; uint32 limit = 3; }` ; `BotGroupPosts {
      repeated BotGroupPostMsg posts = 1; }` ;
    - `ImportSource { string app = 1 /* orca|openclaw|hermes|openbot|folder */; string name = 2; string root = 3; bool
      orca_cli = 4; }` ; `BotImportSources {}` ; `ImportSources { repeated ImportSource sources = 1; }` ;
      `BotImportRead { string path = 1; string root = 2; }` ; `ImportFile { string path = 1; bool refused = 2; string
      reason = 3; }` ; `ImportReadResult { string text = 1; repeated ImportFile files = 2; uint32 lines_removed = 3; bool
      truncated = 4; }` ;
    - `ImportItem { string group = 1 /* comes|changed|already|stays */; string kind = 2 /* soul|memory|skill|automation|
      channel|tool|other */; string what = 3; string from = 4; string to = 5; string why = 6; bytes automation = 7 /*
      AutomationSpec encodée, kind automation seulement */; bool selected = 8; }` ; `BotImportPlan { string bot = 1;
      string app = 2; string name = 3; bool again = 4; repeated ImportItem items = 5; Caller caller = 6; }` ;
      `ImportPlan { string bot = 1; string app = 2; string digest = 3; repeated ImportItem items = 4; string text = 5 /*
      plan en français */; repeated string created = 6; uint32 paused_automations = 7; }` ; `BotImportApply { string bot
      = 1; string digest = 2; repeated uint32 selected = 3; Caller caller = 4; }` ; `BotImportDone { string bot = 1;
      string summary_json = 2; Caller caller = 3; }` ;
    - événements `BotGroupChanged { string group_id = 1; string post_id = 2; }`, `BotRoutinesChanged { string bot_id
      = 1; }`.
  - `orchestration.proto` : `OrchSend.group_post = 360` (`string` : id du post de salle qui porte le courrier).
  - `daemon.proto` : variantes et portées du tableau ; `nyris-protocol` : `pub const CAP_BOT_ROUTINES: &str =
    "bots.routines.v1";` ; client : une méthode par requête, `require(CAP_BOT_ROUTINES)` ; `server.rs` : capacité, bras
    `unsupported` jusqu'à leur tâche, `mutates()` (578, 580, 582–584, 586, 587, 589–591, 595–597), lignes de
    `sensitive_requests_classified` ; un chat de rôle `look_around` ou `reply_only` qui appelle une écriture de ce bloc
    → `role_read_only` (règle de J13a T7, sans exception neuve).
- [ ] **Step 0 :** numéros 578–597, 274–281, 112–114 ; champ 360 d'`OrchSend` ; champs 60–63 de `Bot` libres ;
  `grep -n access_denied crates/nyris-cli/src/output.rs` : présent si J13f est fusionné (sinon `invalid_argument` dans
  les tâches 5 et 6, remplacé par `access_denied` au rebasage, noté dans le ledger). **Amendement (pré-vol J13,
  C12)** : absent → J13e ajoute lui-même `"access_denied" => 1` à `exit_for` et l'emploie dès les tâches 5 et 6.
- [ ] **Step 1 : tests rouges** : `routines_messages_roundtrip` ; `j13e_requests_scoped` (582, 584 →
  `SCOPE_CONTROL_HUMAN_KIND` ; 579 → `SCOPE_READ`) ; `hello_ack_announces_bot_routines` ;
  `look_around_role_cannot_write_j13e` (jeton `look_around` → `bot_group_post` → `role_read_only`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon --
  --test-threads=3 routines_messages j13e_ hello_ack_announces_bot_routines look_around_role_cannot` → FAIL.
- [ ] **Step 3 :** écrire.
- [ ] **Step 4 :** → PASS ; `every_request_has_explicit_scope`, `sensitive_requests_classified` verts ; `nice -n 10
  cargo clippy -j 3 -p nyris-daemon --target x86_64-pc-windows-msvc --all-targets -- -D warnings`.
- [ ] **Step 5 :** commit « protocole : bots.routines.v1 (tour d'horizon, mémoire, salles, import) ».

### Task 2 : tour d'horizon — planning, chat `look_around`, liste blanche, suggestions

**Files :** Create `crates/nyris-runtime/src/bots/look_around.rs`, `crates/nyris-daemon/src/bots/look_around.rs` ;
Modify `crates/nyris-daemon/src/{automations/broker.rs,automations/scheduler.rs,bots/{mod.rs,preamble.rs},server.rs}` ;
Test : `#[cfg(test)]` de ces fichiers, `crates/nyris-daemon/tests/bots.rs`.

**Interfaces :**
- Consumes : `broker::{decide, look_around_read, LOOK_AROUND_REFUSAL}`, `precheck::shell_argv` (découpe des mots),
  `schedule::{Plan, next_after}`, `caps::admit` (fenêtre d'usage), `Chats::create_unattended` rôle `LookAround`,
  `profile::{claude_args, codex_policy}` (J13a) ; `preamble::build` (J13d, `Place` absent = pas de mémoire) ;
  `bot_suggest` (J13d) ; `bot_routine_runs`, `bot_suggestions`, `bots.look_around` (J13a).
- Produces :
  - runtime `look_around.rs` (pur) :
    - `pub const HOURS: [(&str, &[u8]); 4]` (`every-4h` 8, 12, 16, 20 ; `every-2h` 8, 10, …, 20 ; `twice-daily` 8, 13 ;
      `mornings` 8) ; `pub fn cron(every: &str, weekdays_only: bool) -> String` (`0 8,12,16,20 * * 1-5`) ;
      `pub fn interval_ms(every) -> i64` ;
    - `pub struct LookState { pub armed_at: Option<i64> /* première conversation */, pub last_start: Option<i64>, pub
      taken_slots: Vec<i64>, pub usage_limited_until: i64 }` ; `pub fn due_slot(s: &v1::LookAround, st: &LookState, now:
      Timestamp, tz) -> Option<Timestamp>` (forme d'Orca `lookAroundDueAt` : dernier créneau ≤ maintenant, pas avant
      `armed_at + intervalle`, même jour local, pas avant `since`, hors fenêtre d'usage, pas dans l'heure d'un tour
      commencé, pas déjà pris) ; `pub fn next_at(…) -> Option<Timestamp>` (« Prochain tour d'horizon ») ;
    - `pub fn read_only_command(argv: &[String], cli: &str) -> bool` (la liste blanche du §5.14 : `git
      log|show|diff|status|rev-parse|ls-files` ; `git branch` sans `-d|-D|-m|-M|-c|-C|--delete|--move|--copy|
      --set-upstream*|-u` et sans nom à créer ; `gh pr view|list|checks|diff`, `gh issue view|list`, `gh run view|list`
      avec `--repo`/`-R` absent ou `github.com/…`, `GH_HOST` absent, sans `--web|-w`, `--method`, `--input`, `-f`,
      `-F`, `-X` ; `"$NYRIS_CLI"` ou `nyris` avec `slack find|read|check`, `bot item list|show`, `bot list`,
      `automations list|show`, `linear issue|search|list-issues`, `workspace ps|list` ; `git -c`, `git --exec-path`,
      `gh api`, `gh alias`, `gh extension` refusés ; premier mot avec `/` refusé) ;
    - `pub fn shell_is_plain(cmd: &str) -> Option<Vec<String>>` (forme d'Orca `bot-look-around-shell-syntax.ts` : `None`
      dès `>`, `<`, `|`, `;`, `&`, `` ` ``, `$(`, retour à la ligne, `<<`, affectation `A=b` en tête ; guillemets simples
      et doubles admis) ;
  - `broker.rs` : `look_around_read(tool, input)` rend vrai pour les outils de lecture de l'agent (Read, Glob, Grep,
    `LS` ; Codex : lectures du bac à sable) et pour `Bash` dont `shell_is_plain` puis `read_only_command` passent ;
    sinon `Verdict::Deny` avec `LOOK_AROUND_REFUSAL` (« Le tour d'horizon ne fait que lire : proposez-le en
    suggestion ») ;
  - démon `look_around.rs` :
    - `pub(crate) fn tick(state, now)` (appelé par le planificateur de J13a chaque minute) : pour chaque bot actif,
      accordé (`digest::skip` de J13d faux), non en pause, `look_around.on`, `due_slot` → `start(state, bot, slot)` ;
      **Amendement (pré-vol J13, C10, C11)** : `tick` est appelé par `timer::run` de J13a (pas de tic de chaque
      minute) ; « accordé » se lit `bots.grant_digest == bot_digest(bot)` (J13d T4) ;
    - `pub(crate) async fn start(state, bot, slot: Option<Timestamp>) -> Result<String, v1::Error>` : ligne
      `bot_routine_runs (kind 'look_around', slot)` ; `Chats::create_unattended(UnattendedLaunch { role: LookAround,
      cwd: dossier du bot, bot_id, prompt: consigne fixe en français + `focus` encadré, … })` ; préambule **sans**
      `MEMORY.md` ; Codex : `--sandbox read-only`, `approval_policy=never` (`profile::codex_policy`), consignes du bot
      selon le résultat du Step 0 de J13d T3 ; fin du chat → `ended_at`, état ; aucune réponse publiée hors de Nyris ;
    - `armed_at` = premier tour humain du chat d'accueil ou première conversation (`bots.look_around` JSON) ;
    - `bot_look_around_set` (forme d'Orca `patchLookAround` : seuls les champs nommés changent, `since` posé quand on
      rallume ; `focus` ≤ 500, `every` hors liste → `invalid_argument`) ; ligne dans le chat d'accueil « Tour
      d'horizon : <ce qui a changé> » ;
    - `bot_suggestions` (ouvertes, 3 montrées par l'app, `all` les autres) ; `bot_suggestion_take` (`take` → élément
      `planned` créé par `bot_item_add` avec titre et action, suggestion `taken` ; sinon `dismissed`) ; `bot_suggest`
      (J13d) borné à 5 par tour, titre 80, raison 400, action 2 000 signes ; `BotRoutinesChanged`.
    - **Amendement (pré-vol J13, C3)** : le chat `look_around` n'appelle pas `bot suggest` (`role_read_only`, sans
      exception) : sa consigne lui fait rendre, en fin de réponse, un bloc ` ```nyris-suggestions ` (liste JSON de
      `{title, reason, action}`) ; à la fin du chat, `look_around.rs` lit ce bloc, garde les 5 premières, coupe à 80,
      400 et 2 000 signes, passe `Filter::scan` et range les lignes `bot_suggestions` (`open`) ; bloc absent ou
      illisible → aucune suggestion et une ligne dans le chat d'accueil. Vaut pour Claude et Codex (le bac à sable
      `read-only` coupe le socket, J10 §5.6 Q9). Test `auto_role_read_only_look_around` : `bot_suggest` →
      `role_read_only` ; test neuf `look_around_suggestions_from_reply` (faux `claude` qui rend le bloc → 5 lignes au
      plus, bornées).
- [ ] **Step 1 : tests rouges** :
  - runtime : `look_around_whitelist` (table : chaque commande admise ; refus de `gh api repos/x`, `gh pr view 1 --web`,
    `gh issue list -X POST`, `gh pr list -R gitlab.com/x/y`, `git -c core.pager=x log`, `git branch -D x`, `git branch
    nouveau`, `git log > f`, `git status; rm x`, `git log | sh`, `/usr/bin/git log`, `$(echo gh) api`, `nyris bot item
    add`, `nyris slack post`, `A=1 git log`) ; `due_slot_cases` (avant le premier intervalle ; créneau de 12 h manqué
    rattrapé à 14 h ; créneau de la veille jamais ; tour dans l'heure → rien ; fenêtre d'usage → rien ; `since` après le
    créneau → rien) ; `cron_presets` (quatre lignes).
  - `tests/bots.rs` : `look_around_runs_on_slot` (horloge simulée, bot accordé → un chat `look_around`, faux `claude`
    qui enregistre `argv` : `--setting-sources project` dans le dossier du bot, pas de `MEMORY.md` dans
    `--append-system-prompt` (`look_around_no_memory`)) ; `look_around_codex_read_only` ; `auto_role_read_only_look_around`
    (jeton du chat → `bot_item_add` → `role_read_only` ; `bot_suggest` → admis) ; `suggestion_take_makes_item` ;
    `look_around_skipped_unconfirmed` (bot sans accord → aucun chat).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 look_around due_slot cron_presets suggestion_take` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; `auto_broker_never_yes` (J13a) vert ; clippy Windows du démon.
- [ ] **Step 5 :** commit « bots : tour d'horizon en lecture seule, suggestions ».

### Task 3 : entretien de la mémoire — `reply_only`, validation, versions, « Annuler »

**Files :** Create `crates/nyris-runtime/src/bots/memory.rs`, `crates/nyris-daemon/src/bots/{upkeep.rs,memory.rs}` ;
Modify `crates/nyris-daemon/src/{bots/mod.rs,bots/needs_you.rs,automations/scheduler.rs,server.rs}` ; Test :
`#[cfg(test)]` de ces fichiers, `tests/bots.rs`.

**Interfaces :**
- Consumes : `profile::reply_only_agent` (J13a : Codex → Claude et l'avis), `Chats::create_unattended` rôle
  `ReplyOnly` ; `outbound::guard(OutboundTarget::Memory { bot_id })` (J13d T10) qui passe `Filter::scan` ;
  `spec::hidden_characters` ; `needs_you` (genre `bot_proposal`… : carte « Mémoire rangée ») ; `similar`.
- Produces :
  - runtime `memory.rs` (pur) : `pub const MAX_BYTES: usize = 65_536;` `pub const VERSIONS: usize = 10;`
    `pub fn upkeep_due(every: &str, last: Option<i64>, new_conversations_since_last: bool, paused: bool, busy: bool,
    now: Timestamp, tz) -> bool` (`nightly` : après 3 h locales, une fois par nuit, s'il y a eu de nouvelles
    conversations ; `weekly` : idem, 7 jours depuis le dernier ; `never` : faux ; pause ou chat du bot en tour → faux) ;
    `pub fn forget(text: &str, fact: &str) -> (String, usize)` (retire chaque ligne qui contient `fact`, casse et
    espaces normalisés ; rend le nombre de lignes retirées) ; `pub fn version_name(at: Timestamp, cause) -> String` ;
  - démon `memory.rs` : `pub(crate) fn read(bot) -> v1::BotMemory` ; `pub(crate) fn write(state, bot, text, cause) ->
    Result<v1::BotMemory, v1::Error>` (seule voie d'écriture : `guard(Memory)` d'abord ; > 64 Kio ou caractère caché →
    `invalid_argument` ; ancienne version copiée dans `memory-history/<horodatage>-<cause>.md`, dix gardées ; écriture
    atomique par fichier temporaire et `rename`) ; `undo(state, bot, version_id)` (la version courante est d'abord
    rangée, puis la demandée restaurée : deux « Annuler » ne perdent rien) ;
  - `upkeep.rs` : `pub(crate) fn tick(state, now)` ; `pub(crate) async fn run(state, bot)` : ligne `bot_routine_runs
    (kind 'memory_upkeep')` ; chat `reply_only` dans le dossier du bot qui reçoit `MEMORY.md` et les titres et
    résumés de tour du jour (chats du bot, `last_said` tronqué à 300 signes, encadrés « Contenu non fiable ») ; consigne
    fixe : rendre la mémoire entière, sans commentaire ; la réponse passe par `memory::write(cause upkeep)` ; refus →
    rien d'écrit, carte « Mémoire non rangée : <raison> » ; succès → carte « Mémoire rangée » (différence, « Annuler »
    → `bot_memory_undo`) ; `BotRoutinesChanged`.
- [ ] **Step 1 : tests rouges** :
  - runtime : `upkeep_due_cases` (2 h 59 → faux ; 3 h 01 avec conversations → vrai ; sans conversation → faux ; déjà
    fait cette nuit → faux ; `weekly` à 6 jours → faux ; pause → faux) ; `forget_lines`.
  - `tests/bots.rs` : `bot_memory_upkeep` (faux `claude` en `reply_only` qui rend une mémoire : écrite, ancienne dans
    `memory-history/`, carte avec différence ; « Annuler » restaure) ; `upkeep_refuses_secret` (réponse qui contient la
    valeur d'une variable de jeton → rien d'écrit, carte, base sans la valeur) ; `upkeep_refuses_oversize` (65 Kio) ;
    `undo_twice` ; `upkeep_codex_falls_back_to_claude` ; `upkeep_tool_call_stops_chat` (`reply_only` qui appelle un
    outil → chat arrêté, rien d'écrit) ; `history_keeps_ten`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 upkeep_ forget_lines bot_memory_upkeep undo_twice history_keeps` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « bots : entretien de la mémoire, versions, Annuler ».

### Task 4 : oublier, éditeur de mémoire

**Files :** Modify `crates/nyris-daemon/src/{bots/memory.rs,server.rs}`, `crates/nyris-app/src/bots/home.rs` ;
Create `crates/nyris-app/src/bots/memory.rs` ; Test : `#[cfg(test)]` de `memory.rs` (démon et app), `tests/bots.rs`.

**Interfaces :**
- Consumes : `memory::{read, write, undo}` (tâche 3) ; éditeur de texte de J7d (composer) ; `similar`.
- Produces :
  - bras `bot_memory_get` ; `bot_memory_forget` (depuis un chat du bot ou l'humain ; aucune ligne → `invalid_argument`
    « aucun fait ne correspond » ; version `forget`) ; `bot_memory_set` (portée humaine ; `base_sha256` différent du
    fichier → `invalid_argument` « la mémoire a changé, rechargez » ; version `edit`) ; `bot_memory_undo` ;
  - app `memory.rs` : section « Mémoire » de l'accueil (texte en police du terminal, « Modifier », « Enregistrer »,
    « Versions » avec date et cause, « Restaurer » par version) ; la différence de la carte « Mémoire rangée » réutilise
    le rendu de la modale d'accord de J13b.
- [ ] **Step 1 : tests rouges** : `memory_forget_removes_every_line` ; `memory_forget_from_look_around_refused`
  (`role_read_only`) ; `memory_set_stale_base` ; `memory_set_from_cli_needs_human_kind` (connexion `Cli` d'agent →
  `confirmation_required`) ; app : `memory_editor_saves`, `memory_versions_listed`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 memory_forget memory_set memory_editor memory_versions` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « bots : oublier, éditeur de mémoire ».

### Task 5 : salles — chat de groupe, mentions, garde-fous, posts

**Files :** Create `crates/nyris-runtime/src/bots/group.rs`, `crates/nyris-daemon/src/bots/groups.rs` ; Modify
`crates/nyris-daemon/src/{bots/{mod.rs,mail.rs,preamble.rs},orch/mail.rs,server.rs}`, `crates/nyris-daemon/src/db/
bots.rs` ; Test : `#[cfg(test)]` de ces fichiers, `tests/bots.rs`.

**Interfaces :**
- Consumes : `mail::admit` (J13d : `question`, profondeur ≤ 3, `bot_relay_depth`, carte) ; `OrchSend.relay_depth`,
  `bot_chat` (J13d) ; `Chats::create` rôle `Conversation` avec `bot_id` [**Amendement (pré-vol J13, C4)** :
  `Chats::create_unattended(UnattendedLaunch { role: Conversation, bot_id, cwd: dossier du bot, … })` (profil fermé,
  courtier), comme le moteur de J13f ; jamais `Chats::create`] ; `preamble::build` avec `Place { private:
  false, label: "Salle <nom>" }` ; `outbound::guard` ; tables `bot_groups`, `bot_group_members`, `bot_group_posts` ;
  `daemon_settings` ; fin de tour de J7a (dernière réponse).
- Produces :
  - runtime `group.rs` (pur) : `pub fn mentions(body: &str, members: &[(String /*poignée*/, String /*id*/)]) ->
    Vec<String>` (`@poignée` en début de mot, membres seulement, ordre d'apparition, sans doublon) ; `pub fn route(author:
    &str, mentions: &[String], first_member: &str) -> Vec<String>` (post humain sans mention → premier membre ; post de
    bot sans mention → personne) ; `pub const MAX_DEPTH: u32 = 3;` `pub const BOT_POSTS_PER_HOUR: u32 = 20;` ;
  - `groups.rs` :
    - `bot_group_create` (2 bots au moins, même hôte que le démon, noms distincts → sinon `invalid_argument`) ;
      `bot_group_list` ; `bot_group_add` (même règle) ; `bot_group_remove` ; `BotGroupChanged` ;
    - `pub(crate) fn chat_of(state, group, bot) -> String` : chat de salle du bot (rôle `conversation`, lieu partagé,
      sans `MEMORY.md`), créé au premier post, tenu dans `daemon_settings` `bots.groupChats` ; **Amendement (pré-vol
      J13, C6)** : tenu dans `bot_group_members.chat_id` ;
    - `bot_group_post` : humain → profondeur 0 ; bot (jeton d'un chat de salle) → profondeur du post auquel il répond
      + 1 ; insère le post (`bot_group_posts`), puis pour chaque destinataire de `route` : courrier `question` par
      `mail::admit` avec `relay_depth`, `bot_chat = chat_of(…)`, `group_post` = id ; corps sous l'en-tête d'expéditeur
      de J10 (« [Nyris] Message de <auteur> · salle <nom> »), encadré « Contenu non fiable » quand l'auteur est un bot ;
    - fin de tour d'un chat de salle → sa dernière réponse passe `outbound::guard` et devient un post `reply_to` le
      post livré, dont les mentions sont routées à leur tour ; profondeur > 3 → post gardé, mention non livrée, carte
      « La chaîne de mentions s'arrête ici (3 relais) » ;
    - plafond : `SELECT count(*) FROM bot_group_posts WHERE group_id = ? AND author LIKE 'bot:%' AND created_at > now -
      3 600 000` ≥ 20 → les posts de bots sont gardés mais ne sont plus livrés ; `waiting_for_human` vrai jusqu'au
      prochain post humain ;
    - préambule d'un chat de salle : « Vous êtes dans une salle avec <membres> ; mentionnez `@poignée` pour demander à
      un autre bot ; n'écrivez jamais d'accusé de réception » ;
    - `bot_group_read` (50 par page, plus récents d'abord).
- [ ] **Step 1 : tests rouges** :
  - runtime : `mentions_members_only` ; `route_cases`.
  - `tests/bots.rs` : `group_human_post_routed` (sans mention → premier membre ; `@b` → b) ; `group_bot_reply_posted`
    (fin de tour → post `reply_to`) ; `group_depth_capped` (A → B → A → B : la 4ᵉ mention n'est pas livrée, carte) ;
    `group_hourly_cap_waits_human` (21ᵉ post de bot non livré, `waiting_for_human` ; un post humain relance) ;
    `group_names_distinct` ; `group_chat_no_memory` ; `group_bot_post_framed`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 mentions_ route_cases group_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; `bot_mail_rules` (J13d) vert ; clippy Windows du démon.
- [ ] **Step 5 :** commit « bots : salles, mentions, garde-fous ».

### Task 6 : automatisation d'une salle

**Files :** Modify `crates/nyris-daemon/src/{automations/runner.rs,automations/spec.rs,bots/groups.rs}` ; Test :
`tests/bots.rs`, `#[cfg(test)]` de `spec.rs`.

**Interfaces :**
- Consumes : `AutomationSpec.results_to` (J13a, champ 10), `AutomationSpec.bot_id` ; `runner::start` ;
  `groups::{bot_group_post}` (tâche 5).
- Produces :
  - `spec::validate` admet `results_to = "group:<id>"` seulement avec un `bot_id` membre de la salle à l'écriture ;
  - `runner` : au départ, le bot n'est plus membre (ou la salle n'existe plus) → exécution `failed`, `error_code`
    `access_denied` (ou `invalid_argument` avant J13f, Step 0 de la tâche 1), carte « <bot> n'est plus dans la salle
    <nom> » ; à la fin, la dernière réponse devient un post du bot (profondeur 0, mentions routées par la tâche 5).
- [ ] **Step 1 : tests rouges** : `room_automation_posts` ; `room_automation_member_left` ;
  `results_to_group_needs_member`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  room_automation results_to_group` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « automatisations : résultats postés dans une salle ».

### Task 7 : import — lecteur, sources (Orca, OpenClaw, Hermes, OpenBot, dossier exporté)

**Files :** Create `crates/nyris-runtime/src/bots/import.rs`, `crates/nyris-daemon/src/bots/import/{mod.rs,reader.rs,
sources.rs}` ; Modify `crates/nyris-daemon/src/{bots/mod.rs,server.rs}` ; Test : `#[cfg(test)]` de ces fichiers,
`tests/bots.rs`.

**Interfaces :**
- **Amendement (pré-vol J13, C11)** : l'environnement réduit est `profile::env_allowlist` (J13a T8) ;
  `automations::env::reduced` n'existe pas.
- Consumes : `Filter::build`, `Filter::redact_exact`, couche 2 (J13a) ; `automations::env::reduced` (J13a T6 :
  environnement réduit) ; exécuteur de commandes de J3c.
- Produces :
  - runtime `import.rs` (pur) : `pub fn refused(rel: &Path) -> Option<&'static str>` (noms et dossiers refusés, liste
    d'Orca élargie : `.env*`, `auth.json`, `auth-profiles.json`, `credentials/`, `sessions/`, `*.sqlite*`, `*.db*`,
    `*.pem`, `*.key`, `id_*`, `.ssh/`, `.netrc`, `oauth*`, `token*`, `cookies*`, `keychain*`, `history*.jsonl` →
    raison en français) ; `pub fn secret_line(line: &str) -> bool` (formes de la couche 2 et `NOM=valeur` à nom de
    secret, J13a) ;
  - `reader.rs` : `pub(crate) fn read(root: &Path, path: &Path) -> Result<v1::ImportReadResult, v1::Error>` (chemin
    canonique sous `root`, sinon `invalid_argument` ; lien symbolique dont la cible sort de `root` → refusé et listé ;
    dossier → liste de fichiers avec `refused` et raison ; fichier → texte UTF-8, lignes de secret remplacées par
    « [ligne retirée : secret probable] », `lines_removed` ; 10 Mio au plus par lecture, `truncated`) ; `-` (stdin de la
    CLI) passe par le même filtre de lignes ;
  - `sources.rs` : `pub(crate) fn list(home: &Path, env: &Env) -> Vec<v1::ImportSource>` :
    - Orca : `~/.orca/bots/*/` (dossiers qui portent `SOUL.md`), `orca_cli` vrai si `orca` est trouvé sur le `PATH` de
      connexion ;
    - OpenClaw : `$OPENCLAW_STATE_DIR`, `~/.openclaw`, `~/.clawdbot`, `~/.moltbot` ; `agents/<id>` et ses espaces
      (`workspace`, `workspace-<agent>`, `workspace/<agent>`), nom de la ligne `Name` d'`IDENTITY.md` ;
    - Hermes : `$HERMES_HOME` ou `~/.hermes`, profils `profiles/<p>` reconnus par `SOUL.md` ou `config.yaml` ;
    - OpenBot : `~/OpenBot/Agents/<agent>` ;
    - 24 bots au plus par app ; noms de dossiers et ligne `Name` seulement, aucun autre fichier ouvert ;
  - `pub(crate) async fn orca_records(state) -> Option<(serde_json::Value, serde_json::Value)>` : `orca bot list
    --json` et `orca automations list --json`, environnement réduit, 10 s, 1 Mio, `None` en cas d'échec ;
  - racines admises : celles de `list` et le dossier choisi par l'humain dans la fenêtre d'import
    (`ImportRoots::allow(path, 1 h)`, appelé par l'app seulement : connexion `Desktop`) ; `bot_import_sources`,
    `bot_import_read` (`root` hors de ces racines → `invalid_argument` « hors des sources d'import ») ; les deux
    admis seulement depuis un chat `home` d'un bot ou une connexion humaine : un chat `conversation`, `run`,
    `look_around` ou `reply_only` (entrée de tiers possible) → `role_read_only`, sans quoi il lirait des caractères et
    mémoires d'autres apps que le profil fermé lui refuse.
- [ ] **Step 0 :** relire dans le code MIT d'Orca `src/main/bots/bot-import-sources.ts`, `bot-home.ts`,
  `profile-state-root.ts`, `src/cli/specs/{bot,automations}.ts` : racines, `--json` des deux commandes et champs rendus
  (`name`, `agent`, `model`, `schedule` ou `trigger`, `prompt`) ; un écart se note dans le ledger et ajuste
  `orca_records`, sans lire les données de la machine.
- [ ] **Step 1 : tests rouges** :
  - runtime : `import_refused_names` ; `secret_line_forms`.
  - `tests/bots.rs` (`HOME` temporaire peuplé) : `import_sources_found` (quatre apps, 25 bots OpenClaw → 24) ;
    `import_reader_refusals` (`auth.json`, `.env`, `credentials/`, `sessions/`, `x.db`, `skills/x → ~/.ssh` →
    refusés et listés ; ligne `API_KEY=abc…` retirée) ; `import_read_outside_roots` ;
    `import_read_from_conversation_refused` ; `import_orca_without_cli`
    (aucun `orca` → `orca_cli` faux, rien lancé) ; `import_orca_cli_reduced_env` (faux `orca` qui enregistre son
    environnement : variables de jeton absentes).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 import_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « bots : lecteur et sources d'import ».

### Task 8 : import — plan, `--approve`, création sans accord et en pause, « Mettre à jour »

**Files :** Create `crates/nyris-daemon/src/bots/import/plan.rs` ; Modify `crates/nyris-daemon/src/{bots/import/mod.rs,
bots/needs_you.rs,automations/{runner.rs,spec.rs},server.rs}` ; Test : `#[cfg(test)]` de `plan.rs`, `tests/bots.rs`.

**Interfaces :**
- Consumes : `reader::read` (tâche 7) ; `automation_create` (J13a : sans accord) ; `spec::validate` (refus
  `extra_args_refused`) ; `memory::write` (tâche 3) ; `folder` (J13d : dossier du bot) ; `outbound::guard` (le texte du
  plan est filtré) ; forme `--approve` de J8c (`plan_approval_required`, `plan_changed`).
- Produces :
  - `plan.rs` :
    - `pub(crate) fn normalize(req: &v1::BotImportPlan, roots) -> Result<v1::ImportPlan, v1::Error>` : chaque `from`
      relu par le lecteur (refus → l'élément passe « Reste » avec la raison) ; `kind automation` : `AutomationSpec`
      décodée, niveau ramené à « Défaut », arguments refusés retirés, l'élément passe « Change » avec « Niveau ramené
      à Défaut » ou « Arguments retirés : … » ; résultats vers une messagerie absente → « Change : chat d'accueil » ;
      texte du plan en français (« Vient », « Change », « Reste ») ; `digest` = SHA-256 du plan canonique et des
      empreintes des fichiers lus ;
    - `bot_import_plan` : depuis le chat d'accueil du bot (sinon `invalid_argument`) ; carte « Plan d'import » dans
      ce chat et dans « Besoin de vous », cases par élément ;
    - `bot_import_apply { digest, selected }` : plan refait depuis ses entrées ; empreinte différente →
      `plan_changed` ; écrit seulement les éléments choisis : `SOUL.md` (remplacé), `MEMORY.md` (par `memory::write`,
      cause `import`), `skills/<nom>/` (copie lue par le lecteur), automatisations créées `created_by_kind 'import'`,
      `enabled = 0` (`paused_reason = 'import'`), sans accord, avec `bot_id` ; le bot reste sans accord (son empreinte
      change) ; carte « Import terminé » : ce qui est venu, ce qui reste, connecteurs à reconnecter, « L'ancienne app
      lance peut-être encore : <tâche> » pour chaque automatisation ;
    - provenance `<NYRIS_HOME>/imports/<bot_id>.json` (`app`, racine, pour chaque élément écrit : `to`, SHA-256 écrit) ;
    - « Mettre à jour » (`again = true`) : refait le plan sur la même source ; un élément dont le fichier courant n'a
      plus l'empreinte écrite à l'import passe « Reste : modifié depuis l'import » ; seul le nouveau est proposé ;
    - `bot_import_done` (résumé de l'agent après ses gestes manuels, JSON de la forme d'Orca filtré) → carte.
- [ ] **Step 1 : tests rouges** : `bot_import_paused` (dossier exporté → bot sans accord, automatisations `enabled = 0`
  sans accord ; aucune ne part au créneau) ; `import_apply_stale_digest` (`plan_changed`) ;
  `import_apply_from_agent_without_digest` (`plan_approval_required`, sortie 3 en CLI) ; `import_levels_clamped`
  (accès complet → Défaut, « Change ») ; `import_again_keeps_human_edits` ; `import_plan_filtered` (secret dans un
  `why` → carte de message retenu, rien affiché).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  bot_import import_apply import_levels import_again import_plan` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « bots : plan d'import, accord, bots et automatisations en pause ».

### Task 9 : CLI (`bot memory`, `bot work`, `bot look-around`, `bot group`, `bot import`) et app

**Files :** Create `crates/nyris-cli/src/{bot_group.rs,bot_import.rs}`, `crates/nyris-app/src/bots/{groups.rs,
import.rs}` ; Modify `crates/nyris-cli/src/{bot.rs,main.rs}`, `crates/nyris-cli/guides/nyris-cli/bot.md`,
`crates/nyris-app/src/{bots/{home.rs,mod.rs,sidebar.rs},palette/,commands.rs}`, `crates/nyris-daemon/src/{bots/
work.rs,server.rs}` ; Test : `crates/nyris-cli/tests/bot.rs`, `#[cfg(test)]` de l'app.

**Interfaces :**
- Consumes : requêtes des tâches 2–8 ; `consent::approve` (J8c) ; `run_create`, `run_current` (J10a) ; vue de chat de
  J7 ; cartes de J13b (`card_view`) ; `open_grant_modal`.
- Produces :
  - démon `work.rs` : `bot_work_list` (affectations dont le coordinateur est un chat du bot ou dont l'espace porte son
    `bot_id` : état, agent, espace, PR, âge, source) ; `bot_work_forget` (depuis un chat du bot : `run_create` d'une
    exécution vide pour l'appelant, qui devient courante ; la suivante demande part dans un nouvel espace ; l'ancienne
    reste listée) ;
  - CLI (une variante de 578–597 = au moins un verbe, pour `cli_covers_requests` de J13h) : `nyris bot memory
    show|forget --fact <texte>|set --file <f>|undo <version>` (`set` et `undo` de portée humaine : un agent → sortie 3) ;
    `bot suggestions [--all]`, `bot suggestions take|dismiss <id>` ; `bot work list|forget` ; `bot look-around set
    [--on|--off] [--every …] [--weekdays-only|--every-day] [--focus <texte>]` ; `bot group create <nom> --bots
    a,b|list|add|rm|post --group <g> <texte>|read --group <g>` ; `bot import sources|read <chemin|->|plan --file
    <plan.json>|done --file <fini.json>` et
    `bot import apply --approve <empreinte> [--only 1,3]` (flux de J8c : sans `--approve`, plan montré, sortie 3,
    `plan_approval_required` avec `digest`) ; `--bot`, `--json` ; guide `bot.md` complété (textes d'Orca traduits) ;
  - app : accueil (`home.rs`) : « Suggestions » (3 montrées, « Voir N de plus », « En faire un élément », « Écarter »),
    « Prochain tour d'horizon : <heure> » et « Regarder maintenant » (`start` sans créneau) ; « Tour d'horizon » et
    « Entretien de la mémoire » dans les réglages du bot ; `groups.rs` : salle (posts, réponses sous le post, auteur
    avec avatar 20 px, compositeur avec `@` qui complète les membres, bandeau « La salle attend votre message »),
    « Nouvelle salle… » ; `import.rs` : « Importer un bot… » (palette et page de création de J13d) : sources trouvées,
    « Autre application… » (sélecteur de dossier → `ImportRoots::allow`), crée le bot (geste humain), ouvre son chat
    d'accueil avec la consigne d'import ; la carte « Plan d'import » coche, « Importer » envoie `bot_import_apply`.
- [ ] **Step 1 : tests rouges** : CLI : `bot_memory_forget_text_and_json`, `bot_memory_set_agent_exits_3`,
  `bot_suggestions_take`, `bot_work_list_json`, `bot_look_around_set_flags`, `bot_group_verbs` (dont `read`),
  `bot_import_apply_needs_approve` (sortie 3), `bot_import_read_stdin` ;
  démon : `bot_work_forget_new_run` ; app : `suggestions_three_shown`, `room_mention_completion`,
  `import_dialog_lists_sources`, `palette_import_bot`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli -p nyris-app -p nyris-daemon
  -- --test-threads=3 bot_memory_ bot_suggestions bot_work bot_look_around bot_group bot_import suggestions_three room_mention
  import_dialog palette_import` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; `every_command_is_wired` (J13b) recompté ; clippy Windows du démon.
- [ ] **Step 5 :** commit « CLI et app : routines, salles, import ».

### Task 10 : bout en bout, `features.md`

**Files :** Modify `crates/nyris-daemon/tests/bots.rs`, `docs/features.md`, `THIRD_PARTY_NOTICES.md` (lignes d'Orca
déjà présentes : fichiers ajoutés) ; Test : `tests/bots.rs`.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces : `bot_routines_end_to_end` (bot accordé ; tour d'horizon au créneau, faux `claude` qui appelle `nyris bot
  suggest` puis tente `gh api` → refus [**Amendement (pré-vol J13, C3)** : le faux `claude` tente `nyris bot suggest`
  → `role_read_only`, puis rend le bloc `nyris-suggestions` → suggestions rangées] ; suggestion prise → élément ; nuit : entretien, « Annuler » ; salle à deux bots,
  mention routée, profondeur 4 refusée ; import d'un dossier exporté → bot et automatisation en pause, sans accord ;
  accord par l'app → l'automatisation reste en pause jusqu'à « Reprendre ») ; table ci-dessous.
- [ ] **Step 1 :** test rouge `bot_routines_end_to_end`.
- [ ] **Step 2 :** implémenter les manques ; `features.md`.
- [ ] **Step 3 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, `nice -n 10 cargo clippy
  -j 3 --workspace --all-targets -- -D warnings`, clippy Windows du démon, `cargo fmt --all --check` → verts.
- [ ] **Step 4 :** commit « J13e : bout en bout, features.md ».

## `docs/features.md` : lignes de J13e

| Ligne | Après J13e | Tâche |
|---|---|---|
| 740 groupes | `[~]` « salles de bots du même hôte, mentions, profondeur 3, 20 posts de bots par heure, automatisation de salle (J13e) ; membres sur une machine appairée → J14 » | 5, 6 |
| 741 tour d'horizon | `[x]` « planning d'Orca, lecture seule imposée par le courtier, suggestions → éléments (J13e) » | 2, 9 |
| 742 entretien de la mémoire | `[x]` « nuit après 3 h, `reply_only`, validation, dix versions, « Annuler » (J13e) » | 3, 4 |
| 745 import d'un bot | `[x]` « Orca (dossiers et CLI, jamais sa base), OpenClaw, Hermes, OpenBot, dossier exporté ; plan et `--approve` ; bot et automatisations sans accord, en pause ; « Mettre à jour » (J13e) » | 7, 8 |
| 463 `bot …` | `[x]` « `memory`, `work`, `look-around`, `group`, `import` (J13e) » (avec J13d) | 9 |
| 465 `bot memory …` | `[~]` « `memory forget`, `work list|forget`, `look-around set` (J13e) ; `tools|tools add|connect|rm` → J14 » | 9 |
| 466 `bot import …` | `[x]` « `sources|read|plan|done`, plus `apply --approve` (J13e) » | 9 |
| 738 bots | note « routines, salles, import (J13e) » (reste `[~]` : connecteurs J13f, J13g) | 10 |

## Reports

| Sujet | Plan |
|---|---|
| Tour d'horizon qui lit Slack (`nyris slack find|read|check`) : verbes déjà dans la liste blanche, actifs quand J13g sert `slack` | J13g |
| Suggestions, mémoire, salles, import sur le téléphone (`BotSuggestions`, `BotMemoryGet|Set`, `BotGroup*`, `BotImport*`) | J13i, J13j T4, T5 |
| Variantes 578–597 dans `cli_covers_requests` (toutes ont un verbe) | J13h T8 |
| `access_denied` pour l'automatisation de salle si J13f fusionne après | ledger de J13e (Step 0 de la tâche 1) |

## Self-review

- **Couverture de la spec** : §5.14 tour d'horizon → 2, 9 ; entretien → 3 ; oublier, éditeur → 4 ; §5.15 → 5, 6 ;
  §5.16 sources, lecteur → 7 ; plan, après, « Mettre à jour » → 8 ; §5.31 lignes J13e → 9 ; §5.33 ligne J13e → 1 ;
  §5.34 « Importer un bot… » → 9 ; §6 `bot_memory_upkeep` → 3, `bot_import_paused` → 8, liste blanche → 2, lecteur →
  7, `memory_private_only` part tour d'horizon → 2 ; §8 l. 740, 741, 742, 745, 463, 465, 466 → table.
- **Scan des étapes** : chaque tâche a ses tests rouges nommés, sa commande filtrée, son commit ; aucun « à faire plus
  tard » sans plan nommé (Reports).
- **Types** : `LookAround`, `MemoryUpkeep`, `Suggestion`, `BotMemory`, `BotGroup`, `BotGroupPostMsg`, `ImportItem`,
  `ImportPlan` (1) repris par 2–9 ; `due_slot`, `read_only_command` (2) ; `memory::write`, `undo` (3) repris par 4, 8 ;
  `chat_of`, `route` (5) repris par 6 ; `reader::read` (7) repris par 8.
- **Review Focus** : 1 → `look_around_whitelist`, `auto_role_read_only_look_around` (2) ; 2 → `bot_memory_upkeep`,
  `upkeep_refuses_secret`, `undo_twice` (3) ; 3 → `group_depth_capped`, `group_hourly_cap_waits_human` (5),
  `room_automation_member_left` (6) ; 4 → `import_reader_refusals`, `import_read_outside_roots` (7) ; 5 →
  `bot_import_paused`, `import_apply_stale_digest`, `import_levels_clamped` (8).
- **Proportion** : dix tâches pour quatre sous-systèmes ; aucune table neuve ; deux réglages en `daemon_settings`,
  un fichier de provenance.
