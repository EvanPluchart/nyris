# J10c — Activité, vue Exécution, terminal miroir : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j10*.md` et la spec
> `2026-12-28-j10-orchestration-taches-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J10 compte cinq plans, **J10a → (J10b ∥ J10d) → (J10c ∥ J10e)** (spec §7). **J10c** (ce plan, 8 tâches)
part de `j3-projets` **après la fusion de J10b** (et de J10d, qui le précède dans l'ordre), à côté de J10e
(`2026-12-24-j10e-linear-jira.md`). Il livre l'interface de l'orchestration : le fil d'activité et son rail, la vue
« Exécution » avec un terminal miroir par travailleur, les cartes où l'humain tranche, « même invite à plusieurs
modèles », le chat latéral et la puce `@<modèle>`.

**Goal :** à la fin de J10c, l'humain voit dans « Activité » chaque fin de tour, blocage, compte rendu et escalade ; la
vue Exécution montre le graphe des tâches et le terminal de chaque travailleur en direct sans jamais le redimensionner ;
une proposition d'`approve` ne débloque l'agent qu'au clic de l'humain.

**Architecture :**
- **Protocole** : section `// J10c` de `orchestration.proto` ; capacité `activity.v1` (`CAP_ACTIVITY`) ; la variante
  `AppCommand.run_show` (posée par J10a) est servie ici.
- **Démon** : `crates/nyris-daemon/src/activity_feed.rs` (producteur, rétention, lectures ; le nom évite
  `projects/activity.rs`, qui existe) ; `orch/approvals.rs` (`ApprovalAnswer`).
- **App** : `crates/nyris-app/src/activity/{mod.rs,feed.rs}`, `run_view/{mod.rs,graph.rs,cards.rs,mirror.rs}`,
  `multi_model.rs`, `chat/side_chat.rs` ; touche `rail.rs`, `commands.rs`, `app_command.rs`, `terminal/{view.rs,
  hyperlink.rs}`, `notify.rs`, le dialogue « Nouvel agent… » (J6b) et « Nouvel espace » (J3c, J5d), le composer (J7d),
  `settings_window/` (Agents).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, gpui `=0.3.0`, gpui-kit `1.0.0`. **Aucun
crate nouveau.**

**Spec :** `docs/superpowers/specs/2026-12-24-j10-orchestration-design.md`. Sections utilisées : §2 objectif 4 ; §5.2
point (4) ; §5.4 (réveil humain) ; §5.5 (carte « Décision requise ») ; §5.7 (carte « propose d'autoriser ») ; §5.12 ;
§5.17 ; §5.18 ; §5.22 ligne J10c ; §5.23 à §5.26 ; §6 lignes App ; §7 « J10c » ; §8 l. 536, 545, 543, 395, 400, 402, 407,
J4 §8 ; §9 décisions 13–16, 28, 35, 39. Contrôle du constructeur : Q3 (4), Q10, Q14 (Ctrl-clic, miroir focalisé au clic,
carte tirée de la demande enregistrée). Plans amont : `2026-12-24-j10a-socle-orchestration.md` (table, `OrchChanged`,
`AppCommand.run_show`, `human_gesture`), `2026-12-24-j10b-travailleurs.md` (`Worker`, `orch_approvals`, `OrchLimits`,
`WorkerStart`), `2026-12-24-j8a-socle-cli.md` (`ConfirmHuman`, modale, exécuteur), `2026-12-24-j8c-skills-rail.md`
(`rail.rs`), `2026-12-24-j6c-attention.md` (`notify.rs`, `reveal_terminal`, `reveal_space`), `2026-12-20-j2b-vue-terminal.md`
(`TerminalView`, pilote), `2026-12-24-j7d-composeur.md` (citation, puces), `2026-12-24-j7b-claude-cartes.md` et
`2026-12-24-j7c-codex-chat.md` (bifurcation, cartes de permission), `2026-12-24-j5b-diff-revue.md` (résumé de diff).

**Sources (MIT) :** Orca `aa011193` : `src/renderer/src/components/{orchestration,activity}`, `docs/site/content/docs/
activity.mdx` (fil, regroupement par agent, agents au travail épinglés), `standalone-terminal/open-standalone-terminal.ts`
et `dashboard/terminal-preview/AgentTerminalPreview.tsx` (`answersQueries: false`). T3Code (MIT) : sélection de plusieurs
modèles au ⇧-clic, « Ask in side chat », `@<modèle>` (formes seulement).

**Écart avec la spec §7 :** une tâche de plus, la tâche 9 `agent wait --follow` (Amendement (pré-vol J9/J10, C14) :
report de J8b vers J10, pris par décision du propriétaire ; J10c passe de 8 à 9 tâches, J10 de 49 à 50). Elle se fait
avant la tâche 8, qui reste la dernière. Précisions :
- **Gestes humains par une carte de l'app (§5.2 (4)).** L'accès complet d'un travailleur (J10b) et la connexion d'une
  source (J10e) passent déjà par la modale `ConfirmHuman` de J8a, liée à l'empreinte de la requête exacte : c'est la
  carte de l'app pour ces deux gestes. J10c y ajoute la ligne d'activité qui les signale et, pour les portes `--human`
  et les propositions d'`approve`, des cartes à boutons dans la vue Exécution et le fil.
- **Ambre** : la spec §5.24 le donne aux cartes « Décision requise » ; la règle Atelier du coordinateur le réserve au
  focus, au non-lu, au setup en cours et à la ligne de dépôt. Les cartes « Décision requise » ont une bordure de
  `NyrisTokens` (texte fort) et l'icône d'attention ; seule leur pastille non lue est ambre.
- Réglages des bornes `orchestration.*` (J10b) et de `activity.retentionDays` : section « Orchestration » de Réglages >
  Agents, en tâche 2 (l'app est le seul écrivain).

## Numéros de J10c (bloc fixé par J10a, repris tel quel)

Nombres réels (Amendement (pré-vol J9/J10, C2)).

| Message ou ressource | Bloc J10c | Pris par ce plan | Laissé libre |
|---|---|---|---|
| `Request` | 254…259 | 254 `activity_list`, 255 `activity_mark`, 256 `approval_answer`, 257 `activity_retention_set` | 258, 259 |
| `Response` | 122…123 | 122 `activity` | 123 |
| `Event` | 37 | `activity_changed` | — |
| `AppCommand` | 26 | aucun (`run_show`, 25, posé par J10a, servi ici) | 26 |
| Messages J10a/J10b | champs 30–39 | `OrchChanged.activity_unread = 30` | 31–39 |
| Capacité | `activity.v1` | `CAP_ACTIVITY` | — |
| `daemon_settings` | — | `activity.retentionDays` | — |

**Fichiers partagés avec J10e (parallèle) :** `daemon.proto` (oneofs, blocs disjoints), `crates/nyris-protocol/src/lib.rs`,
`commands.rs` (palette), et (Amendement (pré-vol J9/J10, C10)) `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/server.rs`, `crates/nyris-daemon/src/chat/mod.rs` (J10c T1 ; J10e T3 `strip_token_envs`),
`crates/nyris-daemon/src/projects/create.rs` (J10c T1 ; J10e T5), `crates/nyris-app/src/sidebar/new_workspace.rs` (J10c
T6 ; J10e T5, T8) et `crates/nyris-cli/tests/fixtures/agent-context.json` (J10c T9 ; J10e T10). J10e ne touche ni
`settings_window/mod.rs` ni `notify.rs` (seulement `settings_window/integrations.rs`). Le second fusionné garde les lignes
des deux, additionne les décomptes par catégorie de `commands.rs` (Amendement (pré-vol J9/J10, C12) : chaque tâche qui
ajoute une commande de palette, ici T2, T3, T6, T7, met à jour le décompte de sa catégorie dans la même tâche) et
régénère `agent-context.json` une fois les deux CLI présentes (`NYRIS_UPDATE_GOLDENS=1` ; Amendement (pré-vol J9/J10,
C13)).

## Global Constraints

Celles de J10a (protocole, machine et tests, portes par tâche dont le clippy Windows du démon quand le démon change,
`nice -n 10`, `-j 3`, `--test-threads=3`, pty-host construit avant les tests du démon, `NYRIS_REQUIRE_DAEMON_TESTS=1`),
plus :
- **Consentement** : `ApprovalAnswer` « app seule, humain » : refusé à toute connexion qui n'est pas `Desktop`
  effective (`confirmation_required`) ; la carte « Le coordinateur propose d'autoriser » « tire `<outil, commande>` de
  la demande enregistrée par J6 ou J7, jamais des arguments du coordinateur, montre la commande en entier et la raison du
  coordinateur en citation » ; bouton par défaut « Refuser » ; seul un clic réel compte (règle des 500 ms de la modale
  de J8a reprise).
- **Miroir** (§5.18) : « jamais client pilote : il ne redimensionne pas le PTY […], et il ne répond à aucune requête du
  terminal » ; « la frappe y est permise et part au terminal, mais le miroir ne prend le focus qu'au clic, jamais par
  Tab » ; « Agrandir » ouvre le vrai onglet ; police du terminal à 85 %.
- **Activité** (§5.17) : « rien de l'agent n'est écrit en base hors titres » ; aperçu de 200 caractères lu à
  l'affichage ; « 30 jours et 10 000 lignes » ; « une ligne qui attend l'humain ne s'efface pas ».
- **Clavier** : ⌘F (Ctrl+F) filtre le fil (contexte `Activity`) ; Entrée ouvre la ligne ; ⌘-clic (Ctrl-clic sous Linux
  et Windows) multi-sélection ; aucun raccourci global ; palette : « Activité », « Exécutions d'orchestration… »,
  « Même invite à plusieurs modèles… », « Demander dans un chat latéral » ; contrôle de conflits de J1 et règles AZERTY
  de J8 décision 23.
- **Apparence** (§5.24) : graphite `#0e0f11`, ambre `#e0a458` au focus, au non-lu, au setup en cours, à la ligne de
  dépôt ; états des tâches et des travailleurs en icône **et** en mot ; graphe en colonnes de 240 px, liens fins ; thèmes
  clair et sombre par `NyrisTokens`.
- **Budgets** (§5.25) : fil de 10 000 lignes ouvert en ≤ 100 ms ; miroir à la cadence de la vue principale.
- Tests de l'app sans tête ; jamais plus d'une fenêtre GPUI réelle ; jamais `nyris-app` lancé par un implémenteur.

## Review Focus

1. **Le miroir qui pilote** : carte de 300 px de large qui a le focus, Tab dans la vue Exécution, Échap pendant que le
   miroir a le focus, requête DA1 ou DSR émise par l'agent → aucun `Resize`, aucune réponse de l'app, Tab ne s'y arrête
   jamais, Échap ne part au terminal que si l'humain a cliqué dans le miroir. → tâche 4 (`mirror_never_resizes`,
   `tab_skips_mirror`, `mirror_no_query_reply`).
2. **Une proposition qui dit autre chose que la demande** : raison du coordinateur qui contient une fausse commande,
   demande disparue avant le clic, clic pendant les 500 premières ms, Entrée sur la carte → commande de la demande
   enregistrée, `expired` sans réponse, rien envoyé, « Refuser » par défaut. → tâche 5 (`approve_card_from_record`,
   `approval_expired_no_answer`, `card_needs_real_click`).
3. **Une ligne qui attend l'humain perdue** : « Effacer » sur une sélection qui la contient, purge à 10 000 lignes, 30
   jours dépassés pendant l'attente → gardée. → tâche 1 (`retention_keeps_needs_human`), tâche 2
   (`clear_skips_needs_human`).
4. **Gros fil** : 10 000 lignes, aperçus de transcriptions absentes → ouverture ≤ 100 ms, aperçu vide sans erreur. →
   tâche 1 (`activity_list_budget`), tâche 2 (`missing_preview_is_empty`).
5. **Même invite à trois modèles dont un échoue** : deux espaces créés et gardés, l'échec montré sur sa carte, aucun
   nom d'espace invalide (`<nom>-<modèle>` passé par `ticket_branch`). → tâche 6 (`multi_model_partial_failure`).

---

### Task 1 : capacité `activity.v1`, événements du démon, rétention, `ActivityList`, `ActivityMark`

**Files :** Create `crates/nyris-daemon/src/activity_feed.rs`, `crates/nyris-daemon/tests/activity.rs` ; Modify
`proto/nyris/v1/{orchestration.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`, `crates/nyris-runtime/src/
client.rs`, `crates/nyris-daemon/src/{server.rs,lib.rs,orch/{wake.rs,mail.rs,gates.rs},orch/workers/{settle.rs,
permissions.rs,start.rs},agents/mod.rs,chat/mod.rs,projects/create.rs,app_relay.rs}` ; Test : `#[cfg(test)]` de
`activity_feed.rs`, `tests/activity.rs`.

**Interfaces :**
- Consumes : table `activity_events` (J10a T2) ; `AgentChanged` (J6a : `DONE`, `BLOCKED`), états des chats (J7a T8) ;
  `Budget` plafonné (J10a T6), `on_mail` pour l'humain (J10a T6) ; portes `--human` (J10a T7) ; `on_worker_done`,
  escalades, silence de 30 min, `repo_trust` (J10b T2, T4, T7) ; `AppRelay::send` de `ConfirmHuman` (J8a T9) ;
  `ps::last_texts` (J10a T9) ; historique des chats (J7a).
- Produces :
  - proto (section `// J10c`) : `ActivityEvent { string id = 1; string kind = 2; string workspace_id = 3; string
    terminal_id = 4; string chat_id = 5; string run_id = 6; string title = 7; int64 created_at = 8; int64 read_at = 9;
    bool needs_human = 10; string dispatch_id = 11; string approval_id = 12; string gate_id = 13; string agent = 14;
    string preview = 15 /* lu à la demande, jamais rangé */; }` ; `ActivityList { uint32 limit = 1; int64 before = 2;
    bool previews = 3; }` ; `Activity { repeated ActivityEvent events = 1; uint32 unread = 2; }` ; `enum MarkOp {
    MARK_READ = 0; MARK_UNREAD = 1; MARK_CLEAR = 2; }` ; `ActivityMark { repeated string ids = 1; MarkOp op = 2; }` ;
    `ApprovalAnswer { string approval_id = 1; bool allow = 2; }` ; `ActivityRetentionSet { uint32 days = 1; }` ;
    `ActivityChanged { uint32 unread = 1; repeated string ids = 2; }` ; `OrchChanged.activity_unread = 30`.
  - `lib.rs` : `pub const CAP_ACTIVITY: &str = "activity.v1";` ; client : une méthode par requête.
  - `activity_feed.rs` :
    - `pub(crate) const KINDS: [&str; 12] = ["turn_done", "agent_blocked", "workspace_created", "worker_done",
      "escalation", "gate_human", "approval_proposed", "mail_for_human", "wake_capped", "worker_silent",
      "repo_trust_waiting", "confirm_pending"];` ; `pub(crate) fn needs_human(kind: &str) -> bool` (vrai pour
      `agent_blocked`, `gate_human`, `approval_proposed`, `mail_for_human`, `repo_trust_waiting`, `confirm_pending`) ;
    - `pub(crate) fn record(state, kind, ids: EventIds, title: &str)` : titre seul (≤ 120 signes : nom d'agent,
      espace, sujet ; jamais de corps), `ActivityChanged` publié ; `needs_human` levé (et ligne marquée lue) quand la
      cause est réglée (porte résolue, proposition répondue ou expirée, agent sorti de `blocked`, confirmation
      donnée ou refusée) ;
    - `pub(crate) fn purge(state, now_ms, days: u32)` : au démarrage et chaque heure, efface les lignes de plus de
      `days` jours (défaut 30) puis garde les 10 000 plus récentes ; une ligne `needs_human` encore vraie n'est jamais
      effacée ;
    - `list(state, req) -> v1::Activity` (plus récentes d'abord, `limit` défaut 500 ; `previews` → `preview` lu à la
      demande : `ps::last_texts` de la transcription de J6 ou dernière réponse de l'historique de J7, coupé à 200
      signes ; illisible → vide) ; `mark(state, req)` (`MARK_CLEAR` ignore les lignes `needs_human`) ;
      `retention_set` (connexion `Desktop` seulement, sinon `confirmation_required`).
  - producteurs branchés : fin de tour (J6 `DONE`, chat qui finit son tour), blocage, espace créé, `worker_done`,
    escalade, porte `--human`, proposition, courrier pour l'humain, réveil plafonné, travailleur muet, confiance du
    dépôt, `ConfirmHuman` relayé (`confirm_pending`, résumé du démon en titre).
- [ ] **Step 0 :** numéros libres (`grep -n` dans `daemon.proto`, champ 30 d'`OrchChanged`) ; sinon renuméroter dans le
  bloc J10c et mettre à jour les tables.
- [ ] **Step 1 : tests rouges** :
  - `activity_feed.rs` : `needs_human_kinds` ; `title_never_has_body` (`mail_for_human` d'un corps de 5 000 signes → titre
    = expéditeur et sujet seulement).
  - `tests/activity.rs` (démon réel) : `events_recorded` (faux agent qui finit son tour, puis `worker_done`, porte
    `--human`, proposition → quatre lignes, `ActivityChanged` à chaque fois) ; `retention_keeps_needs_human` (10 005
    lignes dont une porte ouverte vieille de 40 jours → 10 000 gardées, la porte comprise) ; `activity_list_budget`
    (10 000 lignes, `previews` faux → ≤ 100 ms sur démon chaud, mesure dans le test) ; `clear_ignores_needs_human` ;
    `retention_set_app_only` ; `needs_human_lifted_on_resolve`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -- --test-threads=3 needs_human title_never
  events_recorded retention_ activity_list_budget clear_ignores needs_human_lifted` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy du workspace et clippy Windows du démon.
- [ ] **Step 5 :** commit « démon : fil d'activité, rétention, capacité activity.v1 ».

### Task 2 : app — rail « Activité », fil, filtre, multi-sélection, passage au panneau, aperçus ; Réglages

**Files :** Create `crates/nyris-app/src/activity/{mod.rs,feed.rs}` ; Modify `crates/nyris-app/src/{rail.rs,
commands.rs,app_command.rs,daemon_link.rs,main.rs}`, `crates/nyris-app/src/settings_window/` (Agents), keymap (contexte
`Activity`) ; Test : `#[cfg(test)]` de `feed.rs`, `mod.rs`, `rail.rs`, section Orchestration des Réglages.

**Interfaces :**
- Consumes : `RailItem`, `visible_items` (J8c) ; `Connection::{activity_list, activity_mark, activity_retention_set,
  orch_limits_get, orch_limits_set}` ; `ActivityChanged` ; `reveal_terminal`, `reveal_space`, `open_chat` (J6c, J7a) ;
  états d'agent (J6a) pour l'épinglage.
- Produces :
  - `rail.rs` : `RailItem::Activity` (`"activity"`, « Activité », icône Lucide `activity`, capacité `activity.v1`),
    pastille non-lu ambre ; libellé a11y « Activité, 3 non lus ».
  - `activity/mod.rs` : `pub(crate) fn open_activity_page(workspace_id, activate, window, cx)` (vue typée `activity`) ;
    `PageOpen { page: "activity" }` ; commande « Activité ».
  - `activity/feed.rs` :
    - `pub(crate) struct Thread { key: String /* terminal ou chat */, agent: String, workspace: String, working: bool,
      events: Vec<v1::ActivityEvent> }` ; `pub(crate) fn threads(events, working: impl Fn(&str) -> bool) ->
      Vec<Thread>` (pur : regroupés par agent, fils dont l'agent est au travail en tête, puis par date) ;
    - ligne : icône du genre, titre, « il y a 2 min », non-lu en ambre, aperçu (200 signes, gardé en mémoire de l'app,
      relu quand la ligne réapparaît) ; ligne lue « Codex, api-fix, a fini, il y a 2 min, non lu » ;
    - gestes : clic ou Entrée → l'espace et le panneau (`reveal_terminal` ou `open_chat`), ligne lue ; ⌘F / Ctrl+F →
      filtre texte ; clic droit → « Marquer comme lu », « Marquer comme non lu », « Effacer » ; ⌘-clic (`cmd` sous
      macOS, `ctrl` ailleurs, par `pick`) multi-sélection, ⇧-clic plage ; « Effacer » ignore les lignes qui attendent
      l'humain et le dit (« 1 ligne attend votre réponse : gardée ») ;
    - aperçus demandés par `ActivityList { previews: true }` pour les seules lignes visibles.
  - Réglages > Agents, section « Orchestration » : « Profondeur maximale » (4), « Travailleurs vivants au total » (16),
    « Travailleurs vivants par exécution » (8) (`orch_limits_set`), « Garder l'activité » (jours, 30) ; valeurs lues
    par `orch_limits_get`.
- [ ] **Step 1 : tests rouges** (`TestAppContext`, faux démon) : `threads_pin_working` ; `rail_badge_counts_unread` ;
  `click_reveals_panel_and_reads` ; `ctrl_f_filters_feed` ; `multi_select_platform_modifier` (macOS `cmd`, autres
  `ctrl`) ; `clear_skips_needs_human` ; `missing_preview_is_empty` ; `row_accessible_label` ;
  `orchestration_settings_write` (champs → `OrchLimitsSet` et `ActivityRetentionSet` envoyés).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 threads_pin rail_badge click_reveals
  ctrl_f_filters multi_select clear_skips missing_preview row_accessible orchestration_settings` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête : Orca `components/activity`.
- [ ] **Step 4 :** → PASS ; tests de J8c et J10d du rail verts (décomptes mis à jour).
- [ ] **Step 5 :** commit « app : fil d'activité et rail Activité ».

### Task 3 : vue `run` — graphe, cartes de travailleurs, portes, courrier, liens `task_…` dans les terminaux

**Files :** Create `crates/nyris-app/src/run_view/{mod.rs,graph.rs,cards.rs}` ; Modify `crates/nyris-app/src/
{app_command.rs,commands.rs,terminal/hyperlink.rs,activity/feed.rs}` ; Test : `#[cfg(test)]` de `graph.rs`, `mod.rs`,
`hyperlink.rs`.

**Interfaces :**
- Consumes : `orch_run_get`, `orch_run_list`, `orch_task_list`, `orch_gate_list`, `orch_inbox { run_id }` (J10a) ;
  `worker_list` (J10b) ; `OrchChanged` ; `AppCommand.run_show` (J10a T1) ; détection de liens de J2c1
  (`terminal/hyperlink.rs`) ; résumé de diff d'un espace (J5b).
- Produces :
  - `run_view/graph.rs` : `pub(crate) fn columns(tasks: &[v1::OrchTask]) -> Vec<Vec<String>>` (pur : colonne =
    profondeur dans le graphe des dépendances, ordre stable par création) ; `pub(crate) const COLUMN_W: f32 = 240.0;` ;
    liens de dépendance en traits fins ; état en icône **et** mot (« en attente », « prête », « en cours », « terminée »,
    « échouée », « bloquée »).
  - `run_view/mod.rs` : `pub(crate) fn open_run_view(run_id: &str, activate: bool, window, cx)` (vue typée `run` dans la
    feuille `view` de l'espace de l'exécution, sinon de l'espace actif ; une par exécution) ; en-tête : objectif,
    coordinateur (expéditeur, « parti » s'il a disparu) ; zones : graphe, cartes de travailleurs, portes, courrier de
    l'exécution en fil (expéditeur sur chaque ligne) ; rafraîchie sur `OrchChanged` qui la nomme ; ouverte par le fil
    d'activité, `AppCommand.run_show` (fin de la réponse `unsupported` de J10a), la palette « Exécutions
    d'orchestration… » (liste des exécutions ouvertes) et un clic sur `task_…` ou `d-…` dans un terminal.
  - `run_view/cards.rs` : carte de travailleur : agent, modèle, espace, état J6 en mot, note de progrès, `worker_done`
    (issue, rapport replié, fichiers touchés), `next` ; zone du miroir (tâche 4) ; carte de porte (tâche 5).
  - `hyperlink.rs` : motifs `\btask_[0-9a-z]{6,}\b` et `\bd-[0-9a-z]{6,}\b` (liens de l'app, pas d'URL) → ouvre la vue
    `run` de l'exécution qui porte cet identifiant (requête `orch_task_list` / `worker_get`).
- [ ] **Step 1 : tests rouges** : `columns_by_depth` (diamant → trois colonnes) ; `run_show_opens_view` (exécuteur :
  `RunShow` → vue `run`, `ok: true`) ; `palette_lists_runs` ; `task_id_link_opens_run` ; `view_refreshes_on_change` ;
  `gone_coordinator_marked`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 columns_by_depth run_show_opens
  palette_lists_runs task_id_link view_refreshes gone_coordinator` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête : Orca `components/orchestration`.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « app : vue Exécution ».

### Task 4 : terminal miroir (jamais pilote, aucune réponse aux requêtes)

**Files :** Create `crates/nyris-app/src/run_view/mirror.rs` ; Modify `crates/nyris-app/src/terminal/{view.rs,
link.rs,element.rs}` ; Test : `#[cfg(test)]` de `mirror.rs`, `view.rs`.

**Interfaces :**
- Consumes : `TerminalView::new`, `schedule_resize`, la règle « vue focalisée = pilote » (`view.rs`), l'attache à la
  taille (0, 0) de `link.rs` (« jamais pilote à l'attache »), le masque de grille rognée ou à marge (`element.rs`, J2 §4) ;
  `reveal_terminal` (J6c).
- Produces :
  - `view.rs` : `TerminalView` gagne `pub mirror: bool` (faux par défaut) ; miroir → `schedule_resize` ne part jamais
    (ni à l'attache, ni au focus, ni au redimensionnement de la carte) ; aucune réponse de l'app à une requête du
    terminal (si la vue en émet une, la voie est coupée pour le miroir ; le démon répond, une fois) ; OSC 52 ignoré ;
    focus seulement au clic (`tab_index` absent du parcours, `track_focus` sans arrêt de tabulation) ; la frappe part au
    terminal comme dans la vue principale.
  - `mirror.rs` : `pub(crate) fn mirror(terminal_id: &str, agent: &str, cx) -> Entity<TerminalView>` (police du terminal
    à 85 %, bordure de carte, nom a11y « Terminal de <agent>, miroir ») ; bouton « Agrandir » visible au survol et
    atteint par Tab → `reveal_terminal(terminal_id)` (le vrai onglet) ; seule une carte en terminal a un miroir (chat :
    dernier message à la place).
- [ ] **Step 1 : tests rouges** (`TestAppContext`, faux démon) : `mirror_never_resizes` (vue principale 120×40 et miroir
  dans une carte de 300 px, focus donné au miroir par clic, puis carte redimensionnée → le faux démon ne reçoit aucun
  `Resize` du miroir ; la vue principale garde sa taille) ; `mirror_no_query_reply` (sortie `ESC [ c` et `ESC [ 6 n` →
  aucune entrée envoyée par le miroir) ; `tab_skips_mirror` (Tab parcourt la vue Exécution : « Agrandir » atteint, le
  miroir jamais) ; `click_then_type_reaches_terminal` ; `escape_only_after_click` (Échap avec le focus dans la vue →
  rien au terminal) ; `expand_reveals_real_tab`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 mirror_ tab_skips click_then_type
  escape_only_after expand_reveals` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête de `mirror.rs` : Orca `open-standalone-terminal.ts`, `AgentTerminalPreview.tsx`.
- [ ] **Step 4 :** → PASS ; tests de J2b de `view.rs` (pilote au focus) verts sans changement.
- [ ] **Step 5 :** commit « app : terminal miroir des cartes de travailleurs ».

### Task 5 : cartes humaines — `ApprovalAnswer`, portes `--human`, confirmations, réveils humains, notifications

**Files :** Create `crates/nyris-daemon/src/orch/approvals.rs` ; Modify `crates/nyris-daemon/src/{server.rs,
orch/workers/permissions.rs}`, `crates/nyris-app/src/{run_view/cards.rs,activity/feed.rs,notify.rs}` ; Test :
`#[cfg(test)]` de `approvals.rs`, `cards.rs`, `notify.rs`, `crates/nyris-daemon/tests/activity.rs`.

**Interfaces :**
- Consumes : `orch_approvals` et `prompt_ref` (J10b T7) ; réponse aux cartes de permission des chats (J7b, J7c) ;
  `DENY_KEYS` et la garde de `deny` (J10b T7) ; `OrchGateResolve` depuis le bureau (J10a T7 : `human_gesture` vrai pour
  `Desktop`) ; modale `ConfirmHuman` et `accepts` (J8a T9) ; `Change` de `notify.rs` (J6c, J10a T6, J10b T7).
- Produces :
  - démon `approvals.rs` : `pub(crate) fn answer(state, conn, req: v1::ApprovalAnswer) -> Result<(), v1::Error>` :
    connexion non `Desktop` → `confirmation_required` ; proposition non `proposed` → `invalid_argument` ; demande
    disparue → `expired`, rien envoyé ; chat → réponse « autoriser une fois » ou « refuser » à la carte de J7 ;
    terminal : `allow` → rien n'est tapé par le démon, l'app montre le terminal du travailleur et l'humain répond
    lui-même (spec §5.7), état `allowed` posé quand J6 voit la demande quittée ; `allow` faux → touche de refus avec la
    garde de `deny` ; `ActivityChanged` et `OrchChanged`.
  - app `cards.rs` :
    - carte « Le coordinateur propose d'autoriser » : `<outil>` et la commande **en entier** depuis `summary` (tirée de
      la demande enregistrée), la raison du coordinateur en citation, boutons « Refuser » (par défaut) et « Autoriser
      une fois » ; seul un clic réel après 500 ms compte (`accepts` de J8a) ; terminal → « Autoriser une fois » ouvre le
      terminal du travailleur (`reveal_terminal`) avec la consigne « Répondez à la question de l'agent » ;
    - carte « Décision requise » (porte `--human`) : question, une touche par option, plus « Autre réponse… » (champ) →
      `OrchGateResolve` depuis l'app ; région vivante annoncée une fois ;
    - ligne « Confirmation demandée : <résumé> » (`confirm_pending`) : clic → met devant la modale `ConfirmHuman` de J8a
      encore ouverte ; ce sont les cartes de l'accès complet d'un travailleur (J10b) et de la connexion d'une source
      (J10e) ;
    - « attend l'humain : confiance du dépôt » → bouton « Voir le setup » qui ouvre le dialogue de confiance de J3c.
  - `notify.rs` : les notifications de J10a et J10b ouvrent désormais la carte dans la vue `run` (exécution connue) ou
    le fil, plus le terminal ; les lignes d'activité des réveils humains (`mail_for_human`) apparaissent.
- [ ] **Step 1 : tests rouges** :
  - démon : `approval_answer_app_only` ; `approval_expired_no_answer` (demande disparue → `expired`, faux agent n'a rien
    reçu) ; `chat_allow_once_answers_card` (faux pair JSON-lines) ; `terminal_allow_types_nothing`.
  - app : `approve_card_from_record` (raison qui contient « rm -rf / » → affichée en citation seulement, commande = celle
    de `summary`) ; `card_needs_real_click` (clic à 0,3 s → rien ; Entrée → rien ; clic à 0,6 s → envoyé) ;
    `refuse_is_default` ; `gate_card_buttons_resolve` ; `confirm_line_raises_modal` ; `notification_opens_card`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 approval_ chat_allow terminal_allow approve_card card_needs refuse_is gate_card confirm_line
  notification_opens` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « cartes de l'humain : propositions, décisions, confirmations ».

### Task 6 : même invite à plusieurs modèles

**Files :** Create `crates/nyris-app/src/multi_model.rs` ; Modify le dialogue « Nouvel agent… » (J6b T9) et « Nouvel
espace » (J3c, J5d `sidebar/new_workspace.rs`), `crates/nyris-app/src/{commands.rs,run_view/mod.rs}` ; Test :
`#[cfg(test)]` de `multi_model.rs`, des deux dialogues, `crates/nyris-daemon/tests/workers.rs`.

**Interfaces :**
- Consumes : liste des modèles (`agents::models`, J8b T10) ; `orch_run_create`, `orch_task_create` (J10a) ;
  `worker_start` (J10b, opération longue, depuis une connexion `Desktop` : humain) ; `ticket_branch` (J10a T9) ; résumé
  de diff par espace (J5b).
- Produces :
  - dialogues : ⇧-clic sur un modèle l'ajoute à la sélection (clic simple : un seul) ; deux modèles ou plus → le bouton
    devient « Lancer sur <n> modèles » ;
  - `multi_model.rs` : `pub(crate) fn plan(name: &str, models: &[(String /*agent*/, String /*modèle*/)]) ->
    Vec<(String /*espace*/, String, String)>` (pur : `<nom>-<modèle>` passé par la même règle que `ticket_branch`,
    doublons suffixés `-2`) ; `pub(crate) async fn launch(conn, project, spec, plan)` : une exécution sans coordinateur
    agent (l'humain), une tâche de même consigne par modèle, un `WorkerStart { placement: NEW_TOP_LEVEL ou NEW_CHILD,
    keep_open: true, model }` par modèle ; un échec n'arrête pas les autres ; puis `open_run_view` ;
  - vue `run` : pour une exécution « plusieurs modèles », cartes côte à côte, chacune avec le résumé de diff de son
    espace (J5b) ; commande de palette « Même invite à plusieurs modèles… » (ouvre « Nouvel agent… » en mode multiple).
- [ ] **Step 1 : tests rouges** : `plan_names_valid` (`opus`, `gpt-5.4 high` → noms valides, doublons suffixés) ;
  `shift_click_selects_many` ; démon `multi_model_partial_failure` (trois modèles, le faux agent du second échoue au
  lancement → deux espaces gardés ouverts, une carte en échec, exécution présente).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon --
  --test-threads=3 plan_names shift_click multi_model_partial` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « même invite à plusieurs modèles ».

### Task 7 : chat latéral, puce `@<modèle>` du composer

**Files :** Create `crates/nyris-app/src/chat/side_chat.rs` ; Modify la vue `chat` (J7a), le composer (J7d),
`crates/nyris-app/src/commands.rs` ; Test : `#[cfg(test)]` de `side_chat.rs`, du composer.

**Interfaces :**
- Consumes : bifurcation de session au tour courant (J7b Claude, J7c Codex), citation dans le composer (J7d), split à
  droite (J4b), absence de bifurcation des agents ACP (J7e) ; liste des modèles (J8b T10) ; bloc lu par le guide
  `delegation.md` (J10a T10).
- Produces :
  - `side_chat.rs` : `pub(crate) fn ask_in_side_chat(chat_id: &str, turn_id: &str, passage: &str, window, cx)` :
    agent qui bifurque → nouvelle session bifurquée au tour courant dans un split à droite, le passage cité dans le
    composer (forme de citation de J7d) ; agent ACP sans bifurcation → nouveau chat du même agent, la citation seule ;
    menu contextuel d'une sélection dans une réponse « Demander dans un chat latéral » ; commande de palette du même nom
    (sélection courante, sinon grisée).
  - composer : `@` suivi d'un nom de modèle connu (`@opus`, `@sonnet`, `@codex`, `@gpt-5.4`…) devient une puce ; à
    l'envoi, la puce est retirée du texte et le bloc « Délègue à : <agent>, modèle <modèle> » est ajouté en fin de
    message ; inconnu → texte laissé tel quel.
- [ ] **Step 1 : tests rouges** : `side_chat_forks_into_split` (faux démon : bifurcation demandée au bon tour, split à
  droite, citation dans le composer) ; `acp_side_chat_new_chat` ; `at_model_becomes_chip` ; `delegate_block_on_send`
  (texte envoyé finit par « Délègue à : Claude, modèle opus ») ; `unknown_at_left_as_text`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 side_chat acp_side_chat at_model
  delegate_block unknown_at` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête : T3Code (formes « Ask in side chat », `@<modèle>`).
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « chat latéral et délégation par @modèle ».

### Task 8 : accessibilité, bout en bout, `features.md` (seule ; après la tâche 9, Amendement (pré-vol J9/J10, C14))

**Files :** Modify `crates/nyris-app/src/{run_view/*,activity/*}`, `crates/nyris-daemon/tests/activity.rs`,
`crates/nyris-cli/guides/nyris-orchestration/delegation.md` (puce `@<modèle>`), `THIRD_PARTY_NOTICES.md`,
`docs/features.md`.

- [ ] **Step 1 : tests rouges d'accessibilité** : `run_tasks_as_keyboard_list` (vue Exécution : liste des tâches au
  clavier dans l'ordre topologique, ligne lue « Tâche <titre>, prête, dépend de <titres> ») ; `decision_card_live_region_once` ;
  `mirror_named` (« Terminal de Codex, miroir ») ; `feed_active_descendant`.
- [ ] **Step 2 :** implémenter ; `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 run_tasks_as decision_card
  mirror_named feed_active` → PASS.
- [ ] **Step 3 : bout en bout** `j10c_activity_end_to_end` (démon réel, app sans tête) : un coordinateur lance deux
  travailleurs (J10b) ; le fil montre leurs lignes ; la vue Exécution montre graphe, deux cartes, deux miroirs (aucun
  `Resize` du miroir relevé par le démon) ; un travailleur demande une permission, le coordinateur `approve` → carte ;
  clic « Refuser » → touche de refus, ligne levée ; porte `--human` → carte, clic sur une option → résolue.
- [ ] **Step 4 :** notices (Orca : fil d'activité, panneau d'orchestration, `answersQueries: false` ; T3Code : formes
  de la sélection multiple, du chat latéral, de `@<modèle>`) ; `features.md` (table ci-dessous) ; suite complète une
  fois (pty-host construit, `NYRIS_REQUIRE_DAEMON_TESTS=1`), clippy, clippy Windows du démon, `cargo fmt --all --check`.
- [ ] **Step 5 :** commit « J10c : accessibilité, bout en bout, features.md ».

### Task 9 : `agent wait --follow` (CLI) — Amendement (pré-vol J9/J10, C14)

Report de J8b (« `agent wait --follow` (flux) → J10 ») pris ici par décision du propriétaire. Se fait **avant la tâche
8** (numéro 9 pour ne pas renuméroter).

**Files :** Modify `crates/nyris-cli/src/agent.rs` (J8b T10), `crates/nyris-cli/guides/nyris-cli/index.md` (ligne
`agent wait`), `crates/nyris-cli/tests/fixtures/agent-context.json` ; Test : `#[cfg(test)]` de `agent.rs`,
`crates/nyris-cli/tests/agent.rs` (J8b).

**Interfaces :**
- Consumes : `turn_settled(status, kind, since_ms, after_ms) -> Option<Value>`, `resolve_target`, `Target` (J8b T10) ;
  abonnement `AgentChanged`, `AgentSendChanged`, `ChatsChanged` (J8b) ; `TimeoutArg`, `timed_out` (`wait_timeout`,
  sortie 124, J8a/J8b) ; `--json` global.
- Produces :
  - `agent wait <cible> --follow [--after MS]` + `TimeoutArg` : même abonnement que `agent wait`, mais la commande ne
    rend pas au premier état réglé : elle écrit **une ligne JSON par changement d'état réglé** (`{"state": "done"|
    "blocked"|"error", "kind"?, "at_ms"}`, règle J8 « une ligne JSON par élément » des commandes en flux), puis
    continue avec `after` = `at_ms` de la ligne écrite ; deux événements qui donnent le même état réglé de suite → une
    seule ligne ; texte : une ligne lisible par état (« terminé », « bloqué : permission », « erreur ») ;
  - fin : `--timeout` atteint → sortie **124** (`wait_timeout`) après les lignes déjà écrites ; cible disparue (terminal
    fermé, chat supprimé) → sortie 0 avec une dernière ligne `{"state": "gone", "at_ms"}` ; connexion au démon perdue →
    sortie 1 (code de J8a de la coupure, comme `agent wait`) ;
  - `--follow` et `--send` s'excluent (clap `conflicts_with`, sortie 2) : `--send` attend un tour précis ;
  - `pub(crate) fn follow_step(prev: Option<&Value>, next: Option<Value>) -> Option<Value>` (pur : `None` si l'état
    n'est pas réglé ou s'il répète `prev`).
- [ ] **Step 1 : tests rouges** : `follow_step_dedups` (même état deux fois → une ligne ; `done` puis `blocked` → deux) ;
  `follow_conflicts_with_send` (sortie 2) ; démon réel (`tests/agent.rs`, faux agent scripté) : `wait_follow_streams`
  (deux tours → deux lignes `done`, puis `--timeout 2` → sortie 124, stdout de deux lignes JSON valides) ;
  `wait_follow_target_gone` (terminal fermé → ligne `gone`, sortie 0) ; `agent_context_lists_follow` (golden : `agent
  wait` porte `--follow`).
- [ ] **Step 2 :** build du démon et de `nyris-pty-host`, puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3
  -p nyris-cli -- --test-threads=3 follow_ wait_follow agent_context` → FAIL.
- [ ] **Step 3 :** implémenter ; `NYRIS_UPDATE_GOLDENS=1` réécrit `agent-context.json` (C13 : le second fusionné de
  J10c ∥ J10e le réécrit encore).
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « nyris agent wait --follow : une ligne par état réglé ».

## `docs/features.md` : lignes de J10c

Chaque ligne est retrouvée **par son texte** : les numéros sont ceux de l'écriture du plan et peuvent avoir glissé
(Amendement (pré-vol J9/J10, C15)).

| Ligne | Après J10c | Tâche |
|---|---|---|
| 536 terminal autonome (miroir) | `[x]` | 4 |
| 545 panneau d'orchestration | `[x]` (vue Exécution, sans interrupteur « expérimental ») | 3 |
| 543 portes, `approve`/`deny` | `[x]` | 5 |
| 395 fil d'activité | `[~]` (synchronisation entre appareils → J11 ; éléments de bots → J13) | 1, 2 |
| 400 même invite à plusieurs modèles | `[x]` | 6 |
| 402 délégation | `[~]` (`@<modèle>` et `worker-start` ; vers une autre machine → J11) | 7 |
| 407 citer, chat latéral | `[x]` (citer : J7d) | 7 |
| 547 `agent send|read|wait` | `[x]` (`send`, `read`, `wait` : J8b ; expéditeurs : J10a ; `wait --follow` : J10c ; Amendement (pré-vol J9/J10, C14)) | 9 |
| J4 §8 rail « Activité » | note « J10c » | 2 |

## Self-review

- **Couverture de la spec** : §5.17 → 1 (événements, rétention, aperçu), 2 (rail, gestes) ; §5.18 → 3 (vue), 4
  (miroir) ; §5.2 (4), §5.5, §5.7 cartes → 5 ; §5.12 → 6, 7 ; §5.23 (⌘F, palette) → 2, 3, 6, 7 ; §5.24 → 2, 3, 5 ; §5.25
  (fil ≤ 100 ms, miroir sans redimensionnement) → 1, 4 ; §5.26 → 8 ; §6 App (rail Activité, fil filtré et
  multi-sélection, vue Exécution, carte qui ne répond qu'au clic, Tab hors miroir, miroir sans redimensionnement, chat
  latéral, ⇧-clic) → 2–7.
- **Types** : `ActivityEvent`, `MarkOp` (T1) en T2 et T5 ; `open_run_view` (T3) en T5 et T6 ; `TerminalView.mirror`
  (T4) seule ; `plan` (T6) seule.
- **Tâche 9** (C14) : `agent wait --follow` → 9 ; `follow_step` (T9) seule.
- **Review Focus** : cinq lignes avec leur test.
- **Proportion** : signatures, libellés exacts, tests.
