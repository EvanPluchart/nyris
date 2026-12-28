# J10c — Activité, vue Exécution, bande d'équipe, miroir, cartes humaines : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J10 compte cinq plans, **J10a → (J10b ∥ J10d) → (J10c ∥ J10e)** (spec §10). **J10c** (ce plan,
**10 tâches**) part de `main` **après la fusion de J10b** (J10a, J10b et J10d déjà fusionnés), en parallèle de J10e
(`2026-12-28-j10e-linear-jira.md`), avec un seul agent lourd. Il livre l'interface de l'orchestration : le fil
d'activité et son rail, la vue « Exécution » avec un terminal miroir par travailleur, la bande d'équipe du coordinateur,
les cartes où l'humain tranche, « même invite à plusieurs modèles », le chat latéral, la puce `@<modèle>` et
`nyris agent wait --follow`.

**Remplace** `2026-12-24-j10c-activite-execution.md`. Ce fichier reste comme historique ; un constructeur ne le suit
plus.

**Goal :** à la fin de J10c, l'humain voit dans « Activité » chaque fin de tour, blocage, compte rendu et escalade ;
la vue Exécution montre le graphe des tâches et le terminal de chaque travailleur en direct, sans jamais le
redimensionner ; le coordinateur voit ses travailleurs dans une bande sous son en-tête ; une proposition d'`approve` ne
débloque l'agent qu'au clic de l'humain, depuis l'app seule.

**Architecture :**
- **Protocole** : section `// J10c` de `proto/nyris/v1/orchestration.proto` (fichier posé par J10a) ; trois bras de
  `Request`, un de `Response`, un d'`Event` dans `daemon.proto` ; capacité `activity.v1` (`CAP_ACTIVITY`). La variante
  `AppCommand.run_show` (25, posée par J10a) est **servie** ici.
- **Démon** (`crates/nyris-daemon`) :
  - Create `src/activity_feed.rs` (producteur, rétention, lectures ; le nom évite `projects/activity.rs`, qui existe) ;
  - Create `src/orch/human.rs` (cartes humaines, `HumanAnswer`, touche d'acceptation gardée) ;
  - Modify `src/server.rs` (`dispatch`, `mutates`, `CAPABILITIES`, `ClientCaps::forwards`), `src/lib.rs`, les points
    de production de J10a et J10b (`orch/` : courrier, réveil, portes, travailleurs, permissions), `agents/` (J6),
    `chat/` (J7a), `projects/create.rs` ;
  - Create `tests/activity.rs`, `tests/human_cards.rs`.
- **Runtime** : `crates/nyris-runtime/src/client.rs` (une méthode par requête neuve).
- **CLI** : `crates/nyris-cli/src/orchestration.rs` (nom de J10a, vérifié au Step 0) : `run-show --open` relaie
  `AppCommand.run_show` au lieu de sortir avec 1.
- **App** (`crates/nyris-app/src`) :
  - Create `activity/{mod.rs,feed.rs,threads.rs}`, `run_view/{mod.rs,graph.rs,keyboard.rs,cards.rs,mirror.rs}`,
    `human_cards.rs`, `team_band.rs`, `orch_style.rs`, `multi_model.rs`, `chat/side_chat.rs` ;
  - Modify `view_slot.rs` (`make_view` : sorte `run`), `rail.rs` (J8c), `commands.rs`, `app_command.rs` (J8a),
    `notify.rs` (J6c), `terminal/{view.rs,header.rs,hyperlink.rs}`, `chat/{view.rs,chips.rs}` (J7a, J7d),
    `agents/launch_dialog.rs` (J6b), `sidebar/new_workspace.rs`, `settings_window/` (section « Orchestration »),
    `daemon_link.rs`, `main.rs`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14 (protox), rusqlite 0.44, gpui `=0.3.0`, gpui-kit `1.0.0`
(gpui-base, Lucide), clap 4. **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-28-j10-orchestration-taches-design.md`. Sections utilisées :
- §2 objectif 4 ; §5.2 garde 4 ; §5.4 (réveil humain, plafond) ; §5.5 (carte « Décision requise ») ;
- §5.6 (confiance du dépôt, travailleur muet) ; §5.7 (carte « propose d'autoriser ») ; §5.9 ;
- §5.12 (plusieurs modèles, délégation, chat latéral) ; §5.17 ; §5.18 ; §5.21 (`activity_events`,
  `orch_human_cards`) ; §5.22 ligne J10c ; §5.23 ; §5.24 ; §5.25 ;
- §6 (fil, vue Exécution, miroir) ; §7 ; §8 (consentement) ; §9 (tests App) ; §10.1 colonne J10c ; §11 ;
- **§15 prime** : 15.1 point 5 (ambre), point 6 (`prompt_ref`, `tool_input`) ; 15.2 Q3, Q5, Q13, Q19, Q20.

**Plans amont cités comme producteurs** (noms de la spec, vérifiés au Step 0) : `2026-12-28-j10a-socle-orchestration.md`
(`orchestration.proto`, migration `0015`, `OrchCaller`, `OrchRun`, `OrchTask`, `OrchGate`, `OrchMessage`,
`OrchChanged`, `AppCommand.run_show`, `j10_settings_set`) ; `2026-12-28-j10b-travailleurs.md` (`Worker`, `Workers`,
`WorkerStart`, `WorkerEnd`, `WorkerPermission`, `prompt_ref`, `tool_input`, garde de `deny_stale`) ; et, du
2026-12-24 : J6a/J6c (`NyrisTokens`, `notify.rs`, `reveal_terminal`), J7a/J7b/J7d (chats, cartes, bifurcation,
composer), J8a/J8c (`ClientKind::Desktop` effectif, `AppCommand`, `confirm_modal.rs`, `rail.rs`), J5b (diff).

**Sources (MIT) :** Orca, commit `aa011193`, « Copyright (c) 2026 Lovecast Inc. » :
- `src/shared/orchestration/dock/worker-dock.ts` (bande : 24 h, 1 h, 4 h, 4 échecs, ordre d'attention) ;
- `src/renderer/src/components/activity/` (fil, regroupement par agent, agents au travail épinglés) ;
- `src/renderer/src/components/orchestration/` (panneau d'exécution) ;
- `src/renderer/src/components/standalone-terminal/open-standalone-terminal.ts` (`answersQueries: false`) ;
- `src/shared/terminal/input/agent-smart-keys.ts` (touches de réponse d'une invite).
T3 Code (MIT) : formes seulement (⇧-clic sur plusieurs modèles, « Ask in side chat », `@<modèle>`), aucun code.

**Écarts avec la spec :**
- Ruling: `agent wait --follow` (report de J8b vers l'ancien J10c T9, amendement C14) est **gardé** en tâche 9, et
  J10c passe de 9 à 10 tâches (J10 de 51 à 52) — décision du propriétaire relayée par le coordinateur (« pas de
  features en moins ») ; la spec du 2026-12-28 range l. 547 « déjà J8b » sans citer ce flux, que le plan de J8b
  renvoie à J10c — coût si faux : une tâche CLI de plus, sans effet sur le démon ni l'app.
- Ruling: deux genres d'activité de plus que la liste du §5.17, `full_access_requested` et `trust_waiting` — §5.17
  dit « une ligne qui attend l'humain ne s'efface pas », et les cartes `full_access` et `trust` (§5.18) attendent
  l'humain — coût si faux : deux valeurs de chaîne de plus dans `activity_events.kind`.
- Ruling: la carte `full_access` n'accorde jamais l'accès par `HumanAnswer` ; « Examiner… » remet devant la modale
  `HumanConfirm` de J8a (empreinte de la requête exacte, §15.2 Q2), et `HumanAnswer` n'y accepte que `deny` — une
  seule voie de consentement pour l'accès complet — coût si faux : un clic de plus.
- Ruling: la carte `trust` n'approuve rien ; « Voir le setup » ouvre `sidebar/trust.rs::prompt_setup` (J3c), et
  `HumanAnswer { deny }` abandonne l'affectation (`WorkerEnd { abandon }` de J10b, au nom de l'humain) — approuver un
  script reste le geste de J3c — coût si faux : aucun.
- Ruling: J10c écrit lui-même les lignes `orch_human_cards` (approve, gate, full_access, trust) aux points où J10a et
  J10b créent la demande ; si le Step 0 trouve que J10b écrit déjà la carte `approve`, J10c la consomme — la spec dit
  « la carte arrive en J10c » (§5.7) — coût si faux : un point d'écriture à déplacer.

## Numéros de J10c (spec §10.1, repris tel quel)

| Ressource | Pris par J10c | Laissé libre |
|---|---|---|
| `Request` (`daemon.proto`) | 243 `activity_list`, 244 `activity_mark`, 245 `human_answer` | — |
| `Response` | 118 `activity` | — |
| `Event` | 36 `activity_changed` | — |
| `AppCommand` (`cli.proto`) | aucun ; 25 `run_show` (J10a) est servi | — |
| Champs ajoutés aux messages partagés | aucun | — |
| Migration | aucune (`activity_events`, `orch_human_cards` : `0015` de J10a) | — |
| Capacité | `activity.v1` (`CAP_ACTIVITY`) | — |
| `daemon_settings` | lit `activity.retentionDays` (écrit par `j10_settings_set`, Request 259, J10a) | — |

Les messages de la section `// J10c` (`ActivityEvent`, `HumanCard`, `ActivityList`, `ActivityMark`, `HumanAnswer`,
`Activity`, `ActivityChanged`, énumérations) sont neufs : leurs champs numérotés n'empiètent sur aucun bloc.

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10**, en série (un seul agent lourd ; J10e à côté).

| Phase | Voie | Tâches | Fichiers touchés (chemins complets dans chaque tâche) |
|---|---|---|---|
| 1 | proto, démon | 1, 2 | `orchestration.proto`, `daemon.proto`, `lib.rs` (protocole), `client.rs`, démon (a) |
| 2 | app, CLI | 3, 4 | app (b), `nyris-cli/src/orchestration.rs` |
| 3 | app | 5, 6, 7 | app (c) |
| 4 | app, démon (test) | 8 | app (d), `nyris-daemon/tests/human_cards.rs` |
| 5 | CLI | 9 | `nyris-cli/src/agent.rs` (J8b), guide `nyris-cli/index.md`, `agent-context.json` |
| 6 | seule | 10 | bout en bout, `THIRD_PARTY_NOTICES.md`, `docs/features.md`, tests `perf_` |

- (a) `nyris-daemon/src/{activity_feed.rs,orch/human.rs,server.rs,lib.rs,orch/*,agents/*,chat/*,
  projects/create.rs}`.
- (b) `nyris-app/src/{activity/*,orch_style.rs,rail.rs,commands.rs,settings_window/*,view_slot.rs,
  app_command.rs,terminal/hyperlink.rs}`, `run_view/{mod,graph,keyboard,cards}.rs`.
- (c) `nyris-app/src/{run_view/mirror.rs,terminal/{view.rs,header.rs},human_cards.rs,notify.rs,team_band.rs,
  chat/view.rs}`.
- (d) `nyris-app/src/{multi_model.rs,agents/launch_dialog.rs,sidebar/new_workspace.rs,chat/{side_chat.rs,chips.rs}}`.

**Fichiers partagés avec J10e** (le second fusionné garde les lignes des deux, règle de J6) :
- `daemon.proto` : bras des `oneof` (numéros disjoints : 243–245/118/36 contre 252–258/122–124/38) ; J10c n'écrit que
  dans `orchestration.proto`, J10e que dans `tasks.proto` ;
- `crates/nyris-protocol/src/lib.rs` (`CAP_*`), `crates/nyris-runtime/src/client.rs` ;
- `crates/nyris-daemon/src/server.rs` : bras de `dispatch` et de `mutates`, `CAPABILITIES`, champs de `ClientCaps` ;
- `crates/nyris-app/src/commands.rs` : chaque tâche qui ajoute une commande de palette met à jour le décompte de sa
  catégorie dans la même tâche ; le second fusionné additionne les deux ;
- `crates/nyris-app/src/settings_window/` (J10c : section « Orchestration » ; J10e : `integrations.rs`) ;
- `crates/nyris-app/src/sidebar/new_workspace.rs` (J10c T8 : ⇧-clic ; J10e : Linear et Jira du dialogue) ;
- `crates/nyris-app/src/orch_style.rs` : liste des surfaces de J10 du test d'ambre (le second fusionné ajoute les
  dossiers de l'autre) ;
- `crates/nyris-cli/tests/fixtures/agent-context.json` (J10c T9 ; CLI de J10e) : le second fusionné le régénère
  (`NYRIS_UPDATE_GOLDENS=1`) une fois les deux CLI présentes ;
- `THIRD_PARTY_NOTICES.md`, `docs/features.md`.

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J10c.

**Protocole et erreurs**
- « Protocole additif » ; « Sans capacité, l'app masque la page et la CLI refuse avec la phrase de J8a (« Ce démon ne
  gère pas <capacité> ») » ; « `ClientCaps::forwards` ne pousse chaque événement neuf qu'aux clients qui ont déclaré sa
  capacité ».
- « Les écritures passent par la `WriteGate` (`mutates`) » : `activity_mark` et `human_answer` y passent,
  `activity_list` non.
- Codes réutilisés : `confirmation_required` (J8), `dispatch_settled`, `gate_human_only` (J10a). Aucun code neuf, sauf
  l'état `expired` d'une carte (une valeur, pas une erreur).
- **Sortie de la CLI** (J8) : objets JSON nus, erreurs sur stderr, codes 0, 1, 2, 3, 124.

**Consentement**
- « Le démon n'accepte `HumanAnswer` que d'une connexion » au **genre effectif `Desktop` de J8a** (§15.2 Q19 : pas de
  « rôle app » dans `Hello`) qui a annoncé `activity.v1` ; sinon `confirmation_required`.
- Carte « Le coordinateur propose d'autoriser : <outil, commande> — <raison> » : « outil et commande sont tirés de la
  demande enregistrée par J6 ou J7, jamais des arguments du coordinateur ». « Le bouton par défaut est « Refuser » ».
- « Autoriser une fois » en terminal (§15.2 Q3) : « touche d'acceptation du catalogue, garde de `deny_stale` (même
  session, même `since_ms`, rien tapé depuis 1 s) ; sinon la carte passe `expired`, et l'humain ouvre le terminal ».
- « Les cartes humaines de J10c sont la seule voie que le démon distingue vraiment » (§8).

**Activité** (§5.17) : « Rien de l'agent n'est gardé en base hors titres » ; aperçu de 200 caractères « lu à
l'affichage », « en mémoire de l'app » ; « Une ligne qui attend l'humain ne s'efface pas » ; « 30 jours et 10 000
lignes (`activity.retentionDays`) » ; regroupés par agent, agents au travail épinglés en tête.

**Miroir** (§5.18) : « jamais client pilote (il ne redimensionne pas le PTY et montre la grille rognée ou avec des
marges) et ne répond à aucune requête du terminal ; il prend le focus au clic seulement, jamais par Tab » ;
« Agrandir » ouvre le vrai onglet ; police à 85 % de celle du terminal.

**Bande d'équipe** (§5.18) : une puce par travailleur vivant (agent, état, tâche) ; échecs récents « 4 h, 4 au
plus » ; « un démarrage ou un arrêt à l'issue inconnue s'efface après 1 h » ; un clic ouvre la carte dans la vue
Exécution ; elle se masque ; 24 px.

**Interface**
- Atelier : graphite `#0e0f11`, barre latérale `#121316` ; textes en français ; dense, clavier d'abord.
- **Ambre `#e0a458` à quatre usages seulement** : focus, pastille non-lu, setup en cours d'un espace de travailleur,
  ligne de dépôt. §15.1 point 5 : « `NyrisTokens.agent_working` vaut `theme.ring`, l'ambre (J6a) » ; les surfaces de
  J10 montrent un état « avec une icône, un mot et des tons neutres ou `agent_done`/`agent_waiting`. **Jamais
  `agent_working`.** »
- Toute taille via `nyris_ui::zoom::scaled` : lignes de 32 px dans le fil, colonnes de graphe de 240 px, bande de
  24 px, miroir à 85 %.
- Clavier (§5.23) : aucun raccourci global neuf ; ⌘F (Ctrl+F) filtre (contextes `Activity`, `Run`, hors `Terminal`) ;
  Entrée ouvre ; Échap ferme le détail ; ↑ et ↓ parcourent ; ⌘-clic (Ctrl-clic hors macOS) sélection multiple ;
  contrôle de conflits de J1 (`keymap/conflicts.rs`) et règles AZERTY de J8.
- Palette : « Activité », « Exécutions d'orchestration… », « Même invite à plusieurs modèles… », « Demander dans un
  chat latéral ».

**Sécurité** : jamais de secret dans journaux, base, `argv` ou environnement ; le démon journalise identifiants et
codes, « jamais le corps d'un message, une consigne, un texte de ticket ni un jeton ». Le titre d'une ligne
d'activité ne porte jamais un corps.

**Budgets (§6)** : fil de 10 000 lignes ouvert en ≤ 100 ms (liste virtualisée) ; vue Exécution de 50 tâches et 16
travailleurs ≤ 100 ms jusqu'au premier dessin ; miroir à la cadence de la vue principale, aucun redimensionnement.
Tests `#[ignore]` `perf_`, lancés à la main (`-- --ignored perf_`).

**Machine et tests**
- Avant toute construction lourde : `uptime` ; charge au-dessus du nombre de cœurs → attendre et prévenir.
- Portes : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` ; `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10
  cargo test -j 3 -p <crates> -- --test-threads=3 <filtres>` ; `nice -n 10 cargo clippy -j 3 --workspace
  --all-targets -- -D warnings` ; **clippy Windows** quand le démon change (tâches 1, 2, 8, 10) : `nice -n 10 cargo
  clippy -j 3 --target x86_64-pc-windows-msvc -p nyris-daemon --all-targets -- -D warnings` (faux compilateur C de
  J9a) ; `cargo fmt --all --check`.
- Tests de l'app sans tête (`TestAppContext`, faux démon de `test_support.rs`) ; aucun implémenteur ne lance
  `nyris-app` ; aucune commande réseau réelle ; aucun `sleep` fixe (échéances réelles ou horloge suspendue).
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, message en français.
- Aucun code GPL lu (crates de Zed terminal, terminal_view, settings, workspace, editor…, Kitty, Ghostty).

## Review Focus

1. **Le miroir qui pilote ou qui répond** : carte de 300 px focalisée, Tab dans la vue, Échap pendant que le miroir a
   le focus, requête DA1 ou DSR émise par l'agent → aucun `TerminalResize` venu du miroir, aucune entrée envoyée en
   réponse, Tab ne s'y arrête jamais. → tâche 5 (`mirror_never_resizes`, `mirror_no_query_reply`,
   `tab_skips_mirror`, `escape_only_after_click`).
2. **Une carte qui dit autre chose que la demande, ou qu'un agent répond** : raison du coordinateur qui contient
   « rm -rf / », `HumanAnswer` venu d'une connexion `Cli` dans un terminal marqué, demande changée avant le clic,
   frappe de l'humain 0,5 s avant → commande tirée de la demande enregistrée, `confirmation_required`, `expired` sans
   touche, rien tapé. → tâche 2 (`human_answer_desktop_only`, `allow_once_guarded`, `approve_card_from_record`),
   tâche 6 (`card_needs_real_click`).
3. **Une ligne qui attend l'humain perdue** : « Effacer » sur une sélection qui la contient, purge à 10 000 lignes,
   30 jours dépassés pendant l'attente → gardée. → tâche 1 (`retention_keeps_needs_human`,
   `clear_ignores_needs_human`), tâche 3 (`clear_skips_needs_human`).
4. **L'ambre qui fuit** : un travailleur `running` peint avec `agent_working`, une puce de la bande en `ring`. →
   tâche 3 (`state_style_never_working`), tâche 10 (`j10_surfaces_amber_only_for_four_uses`).
5. **La bande qui garde des fantômes** : un échec de 5 h, cinq échecs, un `outcome_unknown` de 61 min → absents ;
   quatre échecs les plus récents gardés, ordre d'attention d'Orca. → tâche 7 (`dock_failure_window`,
   `dock_unknown_fenced`, `dock_order_attention_first`).
6. **Même invite à trois modèles dont un échoue** : deux espaces créés et gardés ouverts, l'échec sur sa carte. →
   tâche 8 (`multi_model_partial_failure`).

---

### Task 1 : proto `// J10c`, capacité `activity.v1`, fil d'activité du démon, rétention

**Files :**
- Create `crates/nyris-daemon/src/activity_feed.rs`, `crates/nyris-daemon/tests/activity.rs`.
- Modify `proto/nyris/v1/{orchestration.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`,
  `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,lib.rs,projects/create.rs}`, les points
  de production de `orch/` (J10a : courrier, réveil, portes ; J10b : travailleurs, permissions, silence), `agents/`
  (J6a : `AgentChanged`), `chat/` (J7a : fin de tour d'un chat).
- Test : `#[cfg(test)]` de `activity_feed.rs`, `tests/activity.rs`.

**Interfaces :**
- Consumes : table `activity_events` (J10a, `0015`) ; `daemon_settings` (`activity.retentionDays`) ; `AgentChanged`
  (J6a : `DONE`, `BLOCKED`) ; fin de tour d'un chat (J7a) ; `WorkspaceCreate` (`projects/create.rs`) ; points J10a
  (courrier pour l'humain, plafond de réveils, porte `--human`) ; points J10b (`worker_done` accepté, escalade,
  proposition `approve`, travailleur muet 30 min, attente `repo_trust`, `HumanConfirm` d'accès complet) ; lecture de
  fin de transcription de `workspace ps` (J10a, 256 Kio, nom vérifié au Step 0) et historique de J7.
- Produces :
  - proto, section `// J10c` :
    - `enum ActivityMarkOp { ACTIVITY_MARK_UNSPECIFIED = 0; ACTIVITY_MARK_READ = 1; ACTIVITY_MARK_UNREAD = 2;
      ACTIVITY_MARK_CLEAR = 3; }` ;
    - `ActivityEvent { string id = 1; string kind = 2; string workspace_id = 3; string terminal_id = 4; string chat_id
      = 5; string run_id = 6; string dispatch_id = 7; string title = 8; bool needs_human = 9; int64 created_at = 10;
      int64 read_at = 11; string agent = 12; string card_id = 13; string preview = 14 /* lu à la demande, jamais
      rangé */; }` ;
    - `ActivityList { uint32 limit = 1; int64 before = 2; string run_id = 3; repeated string preview_ids = 4; bool
      cards = 5; }` ;
    - `Activity { repeated ActivityEvent events = 1; uint32 unread = 2; repeated HumanCard cards = 3; bool truncated
      = 4; }` (`HumanCard` : tâche 2 ; vide ici) ;
    - `ActivityMark { repeated string ids = 1; ActivityMarkOp op = 2; }` ;
    - `ActivityChanged { uint32 unread = 1; repeated string ids = 2; repeated string card_ids = 3; }`.
  - `daemon.proto` : `Request` 243 `ActivityList activity_list`, 244 `ActivityMark activity_mark` (245 en tâche 2) ;
    `Response` 118 `Activity activity` ; `Event` 36 `ActivityChanged activity_changed`.
  - `lib.rs` : `pub const CAP_ACTIVITY: &str = "activity.v1";` ; `server.rs` : `CAPABILITIES` la contient,
    `ClientCaps.activity`, `forwards(ActivityChanged) => self.activity`, `mutates` vrai pour `activity_mark`.
  - client : `activity_list(ActivityList) -> Activity`, `activity_mark(ActivityMark) -> Activity`.
  - `activity_feed.rs` :
    - `pub(crate) enum ActivityKind { TurnDone, AgentBlocked, WorkspaceCreated, WorkerDone, Escalation, GateHuman,
      ApproveProposed, MailForHuman, WakeCapped, WorkerSilent, FullAccessRequested, TrustWaiting }`, avec
      `as_str()` (`"turn_done"`, …, `"trust_waiting"`) et `needs_human()` (vrai pour `AgentBlocked`, `GateHuman`,
      `ApproveProposed`, `MailForHuman`, `FullAccessRequested`, `TrustWaiting`) ;
    - `pub(crate) struct EventIds { workspace, terminal, chat, run, dispatch, card: Option<String> }` ;
    - `pub(crate) fn record(state: &State, kind: ActivityKind, ids: EventIds, title: &str) -> Result<String,
      v1::Error>` : titre seul, coupé à 120 caractères (agent, espace, sujet ; jamais de corps), `needs_human` posé
      d'après le genre, `ActivityChanged` publié ;
    - `pub(crate) fn settle(state: &State, card_or_cause: Cause)` : lève `needs_human` (et marque lu) quand la
      cause est réglée (porte résolue, carte répondue ou `expired`, agent sorti de `blocked`) ;
    - `pub(crate) fn purge(state: &State, now_ms: i64) -> usize` : au démarrage et chaque heure ; efface les lignes
      plus vieilles que `activity.retentionDays` (défaut 30, borné 1–365), puis garde les 10 000 plus récentes ;
      une ligne `needs_human` vraie n'est jamais effacée ;
    - `pub(crate) fn list(state: &State, req: v1::ActivityList) -> Result<v1::Activity, v1::Error>` : plus récentes
      d'abord, `limit` 500 par défaut, 10 000 au plus ; `run_id` filtre ; `preview` rempli pour les seuls
      `preview_ids` (dernière réponse de l'agent, 200 caractères ; illisible → vide, sans erreur) ;
    - `pub(crate) fn mark(state: &State, req: v1::ActivityMark) -> Result<v1::Activity, v1::Error>` :
      `ACTIVITY_MARK_CLEAR` pose `cleared_at` sauf sur une ligne `needs_human` vraie.
  - producteurs branchés aux douze points (un appel `record` chacun) ; titre de `mail_for_human` : expéditeur et
    sujet seulement.

- [ ] **Step 0 :** vérifier après fusion :
  - numéros libres : `grep -n " = 24[345];\| = 118;\| = 36;" proto/nyris/v1/daemon.proto` ne rend rien ; aucun
    `activity` dans `orchestration.proto` ; sinon s'arrêter et le signaler (pas de débordement de bloc) ;
  - noms amont : `activity_events` et `orch_human_cards` dans `0015_orchestration.sql` avec les colonnes du §5.21 ;
    `OrchCaller`, `OrchChanged`, `AppCommand.run_show`, `j10_settings_set` (J10a) ; `Worker`, `WorkerPermission`,
    `WorkerEnd`, `prompt_ref`, `AgentHookEvent.tool_input`, la garde de `deny_stale` (J10b) ; `ClientKind::Desktop`
    effectif et `ConnHandle.peer` (J8a) ; `rail.rs` (J8c) ; `notify.rs`, `reveal_terminal` (J6c) ; `chat/fork.rs`,
    `chat/chips.rs`, `chat/quote.rs` (J7b, J7d) ; `agents/launch_dialog.rs` (J6b) ; `confirm_modal.rs` (J8a) ;
  - tout nom changé à la fusion est écrit dans l'en-tête de ce plan (section « Écarts »), puis suivi.
- [ ] **Step 1 : tests rouges** :
  - `activity_feed.rs` : `needs_human_kinds` (six genres vrais, six faux) ; `title_never_has_body`
    (`mail_for_human` d'un corps de 5 000 caractères → titre = « Message de Codex · <sujet> », ≤ 120 caractères,
    aucun mot du corps) ; `retention_days_clamped` (0 → 1, 9 999 → 365, absent → 30).
  - `tests/activity.rs` (démon réel, faux agents) : `events_recorded` (faux agent qui finit son tour, `worker_done`,
    porte `--human`, proposition → quatre lignes dans l'ordre, un `ActivityChanged` par ligne, `unread` = 4) ;
    `retention_keeps_needs_human` (10 005 lignes dont une porte ouverte de 40 jours → 10 000 gardées, la porte
    comprise) ; `clear_ignores_needs_human` (`CLEAR` sur trois ids dont une porte → deux `cleared_at`, la porte
    intacte) ; `needs_human_lifted_on_resolve` (porte résolue → `needs_human` faux, `read_at` posé) ;
    `preview_read_on_demand` (transcription de 1 Mio → aperçu = 200 derniers caractères de la dernière réponse ;
    aucune colonne `preview` en base ; transcription absente → vide) ; `activity_event_needs_cap` (client sans
    `activity.v1` → aucun `ActivityChanged` reçu) ; `activity_logs_no_body` (corps connu absent de `daemon.log`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -- --test-threads=3
  needs_human title_never retention_ events_recorded clear_ignores preview_read activity_event activity_logs` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête de `activity_feed.rs` : Orca `components/activity` (genres, regroupement).
- [ ] **Step 4 :** → PASS ; clippy du workspace, clippy Windows du démon, `cargo fmt --all --check`.
- [ ] **Step 5 :** commit « démon : fil d'activité, rétention, capacité activity.v1 ».

### Task 2 : cartes humaines du démon et `HumanAnswer`

**Files :**
- Create `crates/nyris-daemon/src/orch/human.rs`, `crates/nyris-daemon/tests/human_cards.rs`.
- Modify `proto/nyris/v1/{orchestration.proto,daemon.proto}`, `crates/nyris-runtime/src/client.rs`,
  `crates/nyris-daemon/src/{server.rs,orch/mod.rs}`, points J10a (porte `--human`) et J10b (`WorkerPermission
  { approve }`, `HumanConfirm` d'un `WorkerStart` en accès complet, attente `repo_trust`, affectation réglée).
- Test : `#[cfg(test)]` de `human.rs`, `tests/human_cards.rs`.

**Interfaces :**
- Consumes : table `orch_human_cards` (J10a) ; `prompt_ref = hex(sha256(terminal_id|session_id|since_ms))[..12]` et
  `AgentHookEvent.tool_input` (J10b, §15.1 point 6) ; état `blocked{permission}` de J6 (session, `since_ms`) ;
  cartes de permission des chats et réponse « autoriser une fois » / « refuser une fois » (J7b, J7c) ; garde de
  `deny_stale` et dernière frappe `Desktop` d'un terminal (J10b) ; écriture interne au PTY (hors `term_send_refused`) ;
  `OrchGateResolve` (J10a) ; `WorkerEnd { abandon }` (J10b) ; `HumanConfirm` en attente (J8a) ; `record`, `settle`
  (tâche 1).
- Produces :
  - proto, section `// J10c` :
    - `enum HumanCardKind { HUMAN_CARD_KIND_UNSPECIFIED = 0; HUMAN_CARD_APPROVE = 1; HUMAN_CARD_GATE = 2;
      HUMAN_CARD_FULL_ACCESS = 3; HUMAN_CARD_TRUST = 4; }` ;
    - `enum HumanCardState { HUMAN_CARD_STATE_UNSPECIFIED = 0; HUMAN_CARD_OPEN = 1; HUMAN_CARD_ALLOWED = 2;
      HUMAN_CARD_DENIED = 3; HUMAN_CARD_EXPIRED = 4; }` ;
    - `HumanCard { string id = 1; HumanCardKind kind = 2; string run_id = 3; string dispatch_id = 4; string gate_id =
      5; string prompt_ref = 6; string summary = 7; string reason = 8; repeated string options = 9; HumanCardState
      state = 10; int64 created_at = 11; int64 answered_at = 12; string surface = 13 /* terminal | chat */; string
      agent = 14; string terminal_id = 15; string chat_id = 16; }` ;
    - `HumanAnswer { string card_id = 1; string choice = 2; }` ; `daemon.proto` : `Request` 245 `HumanAnswer
      human_answer` (réponse : `Activity` avec la seule carte) ; `mutates` vrai.
  - `human.rs` :
    - `pub(crate) fn open_card(state: &State, kind: HumanCardKind, src: CardSource) -> Result<String, v1::Error>` :
      `summary` construit **par le démon** (approve : `<outil> — <tool_input>` de la demande enregistrée, « commande
      inconnue » pour Codex ; gate : question ; full_access : agent, espace, consigne coupée à 120 ; trust : espace) ;
      `reason` = raison du coordinateur, gardée à part ; une ligne d'activité `needs_human` liée (`card_id`) ;
    - `pub(crate) const ACCEPT_KEYS: &[(&str, &str)] = &[("claude", "1"), ("codex", "y")];` (touche d'acceptation
      « une fois » ; valeurs à vérifier au plan par l'aide de chaque CLI et `agent-smart-keys.ts`) ;
    - `pub(crate) fn answer(state: &State, conn: &ConnHandle, req: v1::HumanAnswer) -> Result<v1::HumanCard,
      v1::Error>` : connexion au genre effectif non `Desktop`, ou sans `activity.v1` → `confirmation_required` ;
      carte non `open` → la carte telle quelle (idempotent) ; choix permis par sorte :
      - approve : `allow_once` | `deny` ; chat → réponse de J7 ; terminal → `ACCEPT_KEYS` (ou `DENY_KEYS` de J10b)
        **seulement si** J6 voit encore `blocked{permission}` au même `prompt_ref` et qu'aucune frappe `Desktop`
        n'a eu lieu depuis 1 s ; sinon `expired`, rien écrit ; agent hors catalogue → `expired` ;
      - gate : `option:<n>` ou `other:<texte>` → `OrchGateResolve` au nom de l'humain ;
      - full_access : `deny` seul (refuse la `HumanConfirm` en attente : la CLI sort avec 3) ; `allow_once` →
        `invalid_argument` (l'accès passe par la modale de J8a) ;
      - trust : `deny` seul → `WorkerEnd { abandon }`, raison « confiance du dépôt refusée » ;
      - état `allowed` ou `denied`, `answered_at`, `settle`, `ActivityChanged { card_ids }` et `OrchChanged`.
    - `pub(crate) fn expire_stale(state: &State)` : sur `AgentChanged`, porte résolue, affectation réglée,
      `HumanConfirm` close ou setup approuvé, la carte ouverte devient `expired` (ou `allowed` si la cause est levée
      par le geste humain attendu) ; ligne d'activité réglée.
  - `ActivityList { cards: true }` rend les cartes ouvertes (et celles de `run_id`).

- [ ] **Step 1 : tests rouges** :
  - `human.rs` : `choices_by_kind` (table des choix permis par sorte ; `allow_once` sur full_access →
    `invalid_argument`) ; `accept_keys_known` (Claude et Codex présents, aucun autre).
  - `tests/human_cards.rs` (démon réel, faux agents scriptés, faux pair JSON-lines de J7) :
    `approve_card_from_record` (raison « lance rm -rf / » → `summary` = outil et commande du hook, la raison seulement
    en `reason`) ; `human_answer_desktop_only` (connexion `Cli`, connexion `Desktop` déclarée mais marquée par J8a →
    `confirmation_required`, carte `open`) ; `allow_once_guarded` (frappe `Desktop` 0,5 s avant → `expired`, faux agent
    n'a rien reçu ; demande au `since_ms` changé → `expired` ; demande inchangée, 1 s calme → la touche `1` reçue une
    fois, carte `allowed`) ; `chat_allow_once_answers_card` ; `gate_card_resolves` (`option:1` → porte résolue,
    demandeur réveillé) ; `full_access_deny_refuses_confirm` (CLI en attente sort avec 3) ; `trust_deny_abandons` ;
    `card_expires_when_settled` (affectation réglée → `expired`, ligne d'activité levée) ; `answer_twice_idempotent`.
- [ ] **Step 2 :** build du démon et de `nyris-pty-host`, puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test
  -j 3 -p nyris-daemon -- --test-threads=3 choices_by_kind accept_keys approve_card human_answer allow_once chat_allow
  gate_card full_access_deny trust_deny card_expires answer_twice` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête de `human.rs` : Orca `agent-smart-keys.ts` (touches), règle « approve =
  proposition » (spec §5.7).
- [ ] **Step 4 :** → PASS ; clippy du workspace et Windows du démon ; tests de J10b (`deny_stale`) verts.
- [ ] **Step 5 :** commit « démon : cartes humaines et HumanAnswer ».

### Task 3 : app — rail « Activité », fil regroupé par agent, styles d'état sans ambre

**Files :**
- Create `crates/nyris-app/src/activity/{mod.rs,feed.rs,threads.rs}`, `crates/nyris-app/src/orch_style.rs`.
- Modify `crates/nyris-app/src/{rail.rs,commands.rs,daemon_link.rs,main.rs,keymap/defaults.rs}`,
  `crates/nyris-app/src/settings_window/` (section « Orchestration » : champ de rétention).
- Test : `#[cfg(test)]` de `threads.rs`, `feed.rs`, `orch_style.rs`, `rail.rs`, `settings_window/`.

**Interfaces :**
- Consumes : `RailItem`, `visible_items` (J8c) ; `Connection::{activity_list, activity_mark, j10_settings_set}` ;
  `ActivityChanged` ; `reveal_terminal`, `reveal_space` (J6c), ouverture d'un chat (J7a) ; états d'agent (J6a) pour
  l'épinglage ; `NyrisTokens` (J6a) ; `zoom::scaled`.
- Produces :
  - `orch_style.rs` :
    - `pub(crate) enum Accent { Focus, Unread, SetupRunning, DropLine }` et `pub(crate) fn accent(a: Accent, cx:
      &App) -> Hsla` : **seule** fonction des surfaces de J10 qui rend l'ambre ;
    - `pub(crate) enum Tone { Neutral, Muted, Done, Waiting }` ; `pub(crate) fn state_style(state: StateWord) ->
      (IconName, &'static str, Tone)` : tâches (« en attente », « prête », « en cours », « terminée », « échouée »,
      « bloquée »), affectations (« démarre », « prête », « au travail », « réglée », « libérée », « issue
      inconnue »), agents ; `Tone::Waiting` → `agent_waiting`, `Tone::Done` → `agent_done`, jamais `agent_working` ;
    - `pub(crate) const J10_SURFACES: &[&str]` (dossiers et fichiers des surfaces de J10 : `activity/`, `run_view/`,
      `team_band.rs`, `human_cards.rs`, plus ceux de J10d présents au Step 0).
  - `rail.rs` : `RailItem::Activity` (`"activity"`, « Activité », icône Lucide `activity`, capacité `activity.v1`) ;
    pastille non-lu ambre (`Accent::Unread`) ; nom a11y « Activité, 3 non lus ».
  - `activity/mod.rs` : `pub(crate) fn open_activity_page(window: &mut Window, cx: &mut App)` (vue typée
    `activity` par `make_view`) ; commande « Activité » (catégorie Agents, décompte mis à jour).
  - `activity/threads.rs` : `pub(crate) struct Thread { key: String /* terminal_id ou chat_id ; sinon
    "ws:<id>" */, agent: String, workspace: String, working: bool, events: Vec<v1::ActivityEvent> }` ;
    `pub(crate) fn threads(events: &[v1::ActivityEvent], working: impl Fn(&str) -> bool) -> Vec<Thread>` (pur :
    regroupés par agent, fils au travail en tête, puis par dernière date).
  - `activity/feed.rs` : liste virtualisée (`uniform_list`, lignes de 32 px) ; ligne : icône du genre, titre, « il
    y a 2 min », point non-lu ambre, aperçu (200 caractères, gardé en mémoire de l'app, demandé par `preview_ids`
    pour les seules lignes visibles) ; gestes : clic ou Entrée → l'espace et le panneau, ligne lue ; ⌘F / Ctrl+F →
    filtre texte (contexte `Activity`) ; clic droit → « Marquer comme lu », « Marquer comme non lu », « Effacer » ;
    ⌘-clic (Ctrl-clic hors macOS) multi-sélection, ⇧-clic plage ; « Effacer » dit « 1 ligne attend votre réponse :
    gardée » ; nom a11y de ligne « Codex, api-fix, a fini, il y a 2 min, non lu » ; `aria_active_descendant`.
  - Réglages, section « Orchestration » (posée par J10b ; sinon créée ici) : « Garder l'activité (jours) » (30, 1–365)
    → `j10_settings_set { key: "activity.retentionDays" }`.

- [ ] **Step 1 : tests rouges** (`TestAppContext`, faux démon) : `threads_pin_working` ; `threads_group_by_agent` ;
  `rail_badge_counts_unread` (`ActivityChanged { unread: 3 }` → pastille et nom « Activité, 3 non lus ») ;
  `click_reveals_panel_and_reads` ; `ctrl_f_filters_feed` ; `multi_select_platform_modifier` (macOS `cmd`, autres
  `ctrl`) ; `clear_skips_needs_human` ; `missing_preview_is_empty` ; `previews_only_visible` (1 000 lignes, 20
  visibles → `preview_ids` de 20) ; `row_accessible_label` ; `retention_setting_writes` ;
  `state_style_never_working` (chaque `StateWord`, thème Atelier clair et sombre → couleur ≠ `agent_working`, ≠
  `theme.ring`, mot non vide) ; `rail_hidden_without_cap`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 threads_ rail_badge click_reveals
  ctrl_f_filters multi_select clear_skips missing_preview previews_only row_accessible retention_setting state_style
  rail_hidden` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête de `activity/` : Orca `components/activity`.
- [ ] **Step 4 :** → PASS ; tests du rail de J8c et J10d verts (décomptes mis à jour) ; clippy ; fmt.
- [ ] **Step 5 :** commit « app : rail Activité et fil regroupé par agent ».

### Task 4 : app — vue `run` (graphe, liste au clavier, cartes, portes, courrier), `run-show --open`

**Files :**
- Create `crates/nyris-app/src/run_view/{mod.rs,graph.rs,keyboard.rs,cards.rs}`.
- Modify `crates/nyris-app/src/{view_slot.rs,app_command.rs,commands.rs,terminal/hyperlink.rs,activity/feed.rs}`,
  `crates/nyris-cli/src/orchestration.rs` (J10a).
- Test : `#[cfg(test)]` de `graph.rs`, `keyboard.rs`, `mod.rs`, `hyperlink.rs`, `app_command.rs` ;
  `crates/nyris-cli/tests/orchestration.rs` (J10a).

**Interfaces :**
- Consumes : `orch_run_get` (219), `orch_run_list` (218), `orch_task_list` (221), `orch_gate_list` (230),
  `orch_inbox { run }` (226) de J10a ; `worker_list` (237), `worker_get` (235) de J10b ; `OrchChanged { run_ids }` ;
  `AppCommand.run_show` (25) et l'exécuteur de J8a ; détection de liens de `terminal/hyperlink.rs` ; `GitStatusGet`
  (J5) pour le résumé de diff ; `activity_list { run_id, cards: true }` ; `state_style` (tâche 3).
- Produces :
  - `view_slot.rs` : `make_view` gagne `"run" => RunView::new(leaf, &extra /* run_id */, doc, window, cx)`.
  - `run_view/graph.rs` : `pub(crate) fn columns(tasks: &[v1::OrchTask]) -> Vec<Vec<String>>` (pur : colonne =
    profondeur dans le graphe des dépendances ; ordre stable par création) ; `pub(crate) const COLUMN_W: f32 =
    240.0;` (peint par `zoom::scaled`) ; liens de dépendance en traits fins neutres ; état en icône **et** mot.
  - `run_view/keyboard.rs` : `pub(crate) fn task_rows(tasks: &[v1::OrchTask]) -> Vec<TaskRow>` (ordre topologique,
    ligne lue « Tâche <titre>, prête, dépend de <titres> ») ; liste focalisable équivalente au graphe (↑/↓, Entrée
    ouvre la carte, `aria_active_descendant`).
  - `run_view/mod.rs` : `pub(crate) fn open_run_view(run_id: &str, cx: &mut App)` (vue `run` dans la feuille `view`
    de l'espace de l'exécution, sinon de l'espace actif ; une par exécution ; forme de `graph::open_graph_for`) ;
    en-tête : objectif, coordinateur (« parti » s'il a disparu) ; zones : graphe et liste, cartes de travailleurs,
    portes, courrier de l'exécution (expéditeur sur chaque ligne), cartes humaines (tâche 6) ; rafraîchie sur
    `OrchChanged` qui la nomme ; ⌘F filtre (contexte `Run`) ; Échap ferme le détail.
  - `run_view/cards.rs` : carte de travailleur : agent, modèle, espace, état J6 en mot, note (`note`, `note_at`),
    `worker_done` (issue, rapport replié, fichiers touchés), `next` ; place du miroir (tâche 5) ; chat → dernier
    message à la place du miroir.
  - `app_command.rs` : `RunShow { run_id }` → `open_run_view`, `ok: true`.
  - CLI `run-show --open` : relaie `AppCommand.run_show` (J8a) ; app absente → code et phrase de J8a ; plus de
    sortie 1 « La vue Exécution arrive avec J10c ».
  - `hyperlink.rs` : identifiants de tâche et d'affectation (formes de J10a, vérifiées au Step 0 de la tâche 1)
    reconnus comme liens de l'app → `open_run_view` de l'exécution qui les porte.
  - palette « Exécutions d'orchestration… » (liste des exécutions ouvertes ; décompte mis à jour).

- [ ] **Step 1 : tests rouges** : `columns_by_depth` (diamant A→B, A→C, B,C→D → trois colonnes `[A] [B,C] [D]`) ;
  `columns_stable_order` ; `keyboard_list_topological` (ligne « Tâche D, en attente, dépend de B, C ») ;
  `run_show_opens_view` (exécuteur : `RunShow` → vue `run`, `ok: true`) ; CLI `run_show_open_relays` (faux démon et
  fausse app : sortie 0, `AppCommand.run_show` reçu) ; `palette_lists_runs` ; `task_id_link_opens_run` ;
  `view_refreshes_on_change` (`OrchChanged` d'une autre exécution → aucune relecture) ; `gone_coordinator_marked` ;
  `chat_worker_shows_last_message`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-cli -- --test-threads=3 columns_ keyboard_list
  run_show_ palette_lists_runs task_id_link view_refreshes gone_coordinator chat_worker_shows` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête de `run_view/` : Orca `components/orchestration`.
- [ ] **Step 4 :** → PASS ; tests de `view_slot.rs` (sortes existantes) verts ; clippy ; fmt.
- [ ] **Step 5 :** commit « app : vue Exécution et run-show --open ».

### Task 5 : app — terminal miroir (jamais pilote, aucune réponse, focus au clic)

**Files :**
- Create `crates/nyris-app/src/run_view/mirror.rs`.
- Modify `crates/nyris-app/src/terminal/view.rs`, `crates/nyris-app/src/run_view/cards.rs`.
- Test : `#[cfg(test)]` de `mirror.rs`, `view.rs`.

**Interfaces :**
- Consumes : `TerminalView::new`, `with_metrics`, `focus_in` → `schedule_resize` (« Focus gagné : la vue redevient
  pilote ») ; `spawn_link` (« S'attache à `terminal_id` à la taille (0, 0) : jamais pilote à l'attache ») ; masque de
  grille rognée ou à marge (`terminal/element.rs`) ; OSC 52 (`view.rs`) ; `reveal_terminal` (J6c).
- Produces :
  - `view.rs` : `TerminalView` gagne `pub(crate) mirror: bool` (faux par défaut) et `pub(crate) fn new_mirror(…)` ;
    miroir → `schedule_resize` ne part jamais (attache, focus, redimensionnement de la carte) ; aucune entrée émise
    hors frappe de l'humain (OSC 52 ignoré, aucune réponse de palette) ; pas d'arrêt de tabulation (`tab_stop(false)`),
    focus au clic seulement ; après un clic, la frappe part au terminal comme dans la vue principale.
  - `mirror.rs` : `pub(crate) fn mirror(terminal_id: &str, agent: &str, window: &mut Window, cx: &mut App) ->
    Entity<TerminalView>` (police à 85 % de celle du terminal ; nom a11y « Terminal de <agent>, miroir ») ; bouton
    « Agrandir », atteint par Tab → `reveal_terminal(terminal_id)` (le vrai onglet).
  - Note : le démon tient la taille par connexion (`terminals/mod.rs::take_pilot`, `meta.views`) ; une frappe du
    miroir réutilise la taille déjà envoyée par la vue principale de la même connexion, jamais celle de la carte.

- [ ] **Step 1 : tests rouges** (`TestAppContext`, faux démon) : `mirror_never_resizes` (vue principale 120×40 et
  miroir dans une carte de 300 px ; clic dans le miroir ; carte redimensionnée → le faux démon ne reçoit aucun
  `TerminalResize` ; `TerminalAttach` du miroir à (0, 0)) ; `mirror_no_query_reply` (sortie `ESC [ c`, `ESC [ 6 n`,
  OSC 52 → aucune `TerminalInput` du miroir) ; `tab_skips_mirror` (Tab parcourt la vue : « Agrandir » atteint, le
  miroir jamais) ; `click_then_type_reaches_terminal` ; `escape_only_after_click` (Échap, focus dans la vue hors
  miroir → rien au terminal) ; `expand_reveals_real_tab` ; `mirror_font_85` ; `main_view_still_pilots` (tests de
  `view.rs` existants : vue principale focalisée → `TerminalResize` comme avant).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 mirror_ tab_skips click_then_type
  escape_only_after expand_reveals main_view_still` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête de `mirror.rs` : Orca `open-standalone-terminal.ts` (`answersQueries:
  false`).
- [ ] **Step 4 :** → PASS ; tous les tests de `terminal/` verts sans changement ; clippy ; fmt.
- [ ] **Step 5 :** commit « app : terminal miroir des cartes de travailleurs ».

### Task 6 : app — cartes humaines (vue Exécution et fil), région vivante, notifications

**Files :**
- Create `crates/nyris-app/src/human_cards.rs`.
- Modify `crates/nyris-app/src/{run_view/mod.rs,activity/feed.rs,notify.rs,daemon_link.rs}`.
- Test : `#[cfg(test)]` de `human_cards.rs`, `notify.rs`.

**Interfaces :**
- Consumes : `HumanCard`, `human_answer` (tâche 2) ; `ActivityChanged { card_ids }` ; `accepts` (règle du vrai clic de
  la modale de J8a, `confirm_modal.rs`) et la modale `HumanConfirm` ; `sidebar/trust.rs::prompt_setup` (J3c) ;
  `reveal_terminal` ; `Change` de `notify.rs` (J6c, J10a, J10b) ; `orch_style` (tâche 3).
- Produces :
  - `human_cards.rs` : `pub(crate) fn render_card(card: &v1::HumanCard, cx) -> impl IntoElement` :
    - approve : titre « Le coordinateur propose d'autoriser », `summary` **en entier** (monospace), la raison du
      coordinateur en citation (« Raison du coordinateur : … »), boutons « Refuser » (par défaut, focus initial) et
      « Autoriser une fois » ; `expired` → « La demande a changé : ouvrez le terminal » + bouton qui
      `reveal_terminal` ;
    - gate : « Décision requise », la question, un bouton par option, « Autre réponse… » (champ) ;
    - full_access : « Accès complet demandé pour un travailleur », « Refuser » (par défaut) et « Examiner… » (remet
      devant la modale `HumanConfirm` de J8a encore ouverte) ;
    - trust : « Attend l'humain : confiance du dépôt », « Voir le setup » (`prompt_setup`) et « Refuser » ;
    - seul un clic réel compte (`accepts` : rien avant 500 ms, Entrée ne déclenche que « Refuser ») ;
    - bordure et icône d'attention en tons neutres (`Tone::Waiting`), jamais ambre.
  - région vivante : chaque carte neuve annoncée **une fois** (« Décision requise : <question> ») ; relectures
    silencieuses.
  - fil : la ligne d'une carte ouvre la carte (vue `run` si l'exécution est connue, sinon carte en ligne dans le fil).
  - `notify.rs` : les notifications de proposition, porte `--human` et confiance ouvrent la carte (vue `run`, sinon le
    fil) au lieu du terminal.

- [ ] **Step 1 : tests rouges** (faux démon) : `approve_card_shows_record` (raison qui contient « rm -rf / » →
  affichée en citation seulement ; la commande montrée = `summary`) ; `card_needs_real_click` (clic à 0,3 s → rien ;
  Entrée → « Refuser » seulement ; clic à 0,6 s sur « Autoriser une fois » → `HumanAnswer { allow_once }`) ;
  `refuse_is_default` ; `gate_card_buttons_resolve` (`option:1`, `other:<texte>`) ; `full_access_examine_raises_modal`
  ; `trust_card_opens_setup` ; `expired_card_reveals_terminal` ; `live_region_once` (deux `ActivityChanged` pour la
  même carte → une annonce) ; `notification_opens_card` ; `cards_never_amber`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 approve_card card_needs refuse_is
  gate_card full_access_examine trust_card expired_card live_region notification_opens cards_never` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de `notify.rs` de J6c, J10a, J10b verts ; clippy ; fmt.
- [ ] **Step 5 :** commit « app : cartes humaines, région vivante, notifications ».

### Task 7 : app — bande d'équipe sous l'en-tête du coordinateur

**Files :**
- Create `crates/nyris-app/src/team_band.rs`.
- Modify `crates/nyris-app/src/terminal/{view.rs,header.rs}`, `crates/nyris-app/src/chat/view.rs` (J7a).
- Test : `#[cfg(test)]` de `team_band.rs`, `header.rs`.

**Interfaces :**
- Consumes : `orch_run_list` (exécutions dont le coordinateur est ce terminal ou ce chat), `worker_list { run_id }`,
  `OrchChanged` ; états d'affectation de §15.2 Q5 (`starting`, `ready`, `running`, `settled` + `outcome`,
  `released`, `outcome_unknown`) et vie (`live`, `exited`, `unverifiable`) ; `HEADER_HEIGHT` (22 px) ;
  `open_run_view` (tâche 4) ; `state_style` (tâche 3).
- Produces :
  - `team_band.rs` :
    - `pub(crate) const BAND_H: f32 = 24.0;` ; `pub(crate) const FAILURE_MS: i64 = 4 * 3_600_000;` ;
      `pub(crate) const FAILURE_LIMIT: usize = 4;` ; `pub(crate) const UNKNOWN_MS: i64 = 3_600_000;` ;
      `pub(crate) const UNVERIFIED_READY_MS: i64 = 24 * 3_600_000;` (valeurs d'Orca `worker-dock.ts`) ;
    - `pub(crate) struct DockEntry { dispatch_id: String, agent: String, task_title: String, word: &'static str,
      attention: bool, changed_at: Option<i64> }` ;
    - `pub(crate) fn dock_entries(workers: &[v1::Worker], titles: &HashMap<String, String>, now_ms: i64) ->
      Vec<DockEntry>` (pur) : vivants (`starting`, `ready`, `running`) ; `settled` en échec (`failed`, `exited`,
      `lost`, `circuit_broken`) depuis moins de 4 h, 4 au plus, les plus récents ; `outcome_unknown` gardé 1 h après
      son changement ; `ready` à vie `unverifiable` gardé 24 h ; ordre d'Orca : attention d'abord, puis
      `changed_at` décroissant (inconnu en dernier), puis id ;
    - `pub(crate) struct TeamBand` (entité, une par terminal ou chat coordinateur) : se montre seulement s'il a au
      moins une entrée ; puce « <agent> · <mot> · <tâche> » ; clic → `open_run_view` sur la carte ; masquable
      (bouton ✕, mémoire de l'app par coordinateur ; « Afficher la bande d'équipe » dans le menu contextuel de
      l'en-tête) ; chaque puce atteinte par Tab depuis l'en-tête, nom a11y « <agent>, <état>, tâche <titre> ».
  - `terminal/view.rs`, `header.rs` : la bande se peint sous l'en-tête (ou en haut si l'en-tête est caché), prend
    `BAND_H` à la grille (la taille envoyée au démon la retranche) ; `chat/view.rs` : sous l'en-tête du chat.

- [ ] **Step 1 : tests rouges** : `dock_live_workers` ; `dock_failure_window` (échecs de 1 h, 3 h, 5 h → deux) ;
  `dock_failure_limit` (six échecs récents → quatre plus récents) ; `dock_unknown_fenced` (`outcome_unknown` de
  59 min gardé, de 61 min absent) ; `dock_unverified_ready_24h` ; `dock_order_attention_first` ;
  `band_hidden_without_workers` ; `band_click_opens_card` ; `band_hide_and_show` ; `band_chip_label`
  (« Codex, au travail, tâche api-fix ») ; `band_tab_from_header` ; `band_shrinks_grid` (grille de 40 lignes → 39
  à la cellule de 24 px, `TerminalResize` envoyé une fois par la vue pilote) ; `band_in_chat_header`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 dock_ band_` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête de `team_band.rs` : Orca `src/shared/orchestration/dock/worker-dock.ts`.
- [ ] **Step 4 :** → PASS ; tests de `header.rs` et `view.rs` verts ; clippy ; fmt.
- [ ] **Step 5 :** commit « app : bande d'équipe du coordinateur ».

### Task 8 : même invite à plusieurs modèles, puce `@<modèle>`, chat latéral

**Files :**
- Create `crates/nyris-app/src/multi_model.rs`, `crates/nyris-app/src/chat/side_chat.rs`.
- Modify `crates/nyris-app/src/{agents/launch_dialog.rs,sidebar/new_workspace.rs,commands.rs,run_view/mod.rs,
  run_view/cards.rs}`, `crates/nyris-app/src/chat/{chips.rs,view.rs}` (J7d, J7a).
- Test : `#[cfg(test)]` de `multi_model.rs`, `side_chat.rs`, `chips.rs`, des deux dialogues ;
  `crates/nyris-daemon/tests/human_cards.rs` (cas `multi_model_partial_failure`, démon réel).

**Interfaces :**
- Consumes : catalogue et modèles (`nyris_runtime::agents::CATALOG`, `model_flag`, liste des modèles de J8b) ;
  `orch_run_create` (216), `orch_task_create` (220) de J10a ; `worker_start` (234, opération longue,
  `OperationResult.dispatch_id = 11`) de J10b, depuis une connexion `Desktop` (humain) ; `GitStatusGet` (J5) ;
  bifurcation au tour courant (J7b `chat/fork.rs`, J7c), citation (J7d `chat/quote.rs`), split à droite (J4) ; agents
  ACP sans bifurcation (J7e) ; bloc lu par le guide `delegation` (J10a).
- Produces :
  - dialogues « Nouvel agent… » et « Nouvel espace » : ⇧-clic sur un modèle l'ajoute à la sélection (clic simple :
    un seul) ; deux modèles ou plus → bouton « Lancer sur <n> modèles » ;
  - `multi_model.rs` : `pub(crate) fn plan(name: &str, picks: &[(String /* agent */, String /* modèle */)]) ->
    Vec<Launch>` (pur : espace `<nom>-<modèle>`, segment sûr pour une branche, doublons suffixés `-2`) ;
    `pub(crate) async fn launch(conn, project: &str, spec: &str, plan: Vec<Launch>) -> MultiOutcome` : une exécution
    sans coordinateur agent (l'humain), une tâche de même consigne par modèle, un `WorkerStart { placement:
    new-top-level, keep_open: true, model }` par modèle ; un échec n'arrête pas les autres ; puis `open_run_view` ;
    palette « Même invite à plusieurs modèles… » ;
  - vue `run` d'une exécution à plusieurs modèles : cartes côte à côte, chacune avec le résumé de diff de son espace
    (fichiers modifiés, `ahead`) ;
  - `chat/chips.rs` : `@` suivi d'un modèle connu (`@opus`, `@sonnet`, `@gpt-5.4`…) devient une puce ; à l'envoi, la
    puce sort du texte et le bloc « Délègue à : <agent>, modèle <modèle> » est ajouté en fin de message ; inconnu →
    texte tel quel ;
  - `chat/side_chat.rs` : `pub(crate) fn ask_in_side_chat(chat_id: &str, turn_id: &str, passage: &str, window, cx)` :
    agent qui bifurque → session bifurquée au tour courant dans un split à droite, passage cité dans le composer ;
    sans bifurcation → nouveau chat du même agent, citation seule ; menu contextuel d'une sélection « Demander dans un
    chat latéral » et commande de palette du même nom (grisée sans sélection).

- [ ] **Step 1 : tests rouges** : `plan_names_valid` (`opus`, `gpt-5.4 high` → noms sûrs, doublons `-2`) ;
  `shift_click_selects_many` (deux dialogues) ; `launch_button_counts` ; `side_by_side_with_diff` ; démon
  `multi_model_partial_failure` (trois modèles, le faux agent du second échoue → deux espaces gardés ouverts, une
  carte en échec, exécution présente, coordinateur `human`) ; `at_model_becomes_chip` ; `delegate_block_on_send`
  (texte envoyé finit par « Délègue à : Claude, modèle opus ») ; `unknown_at_left_as_text` ;
  `side_chat_forks_into_split` (bifurcation au bon tour, split à droite, citation) ; `acp_side_chat_new_chat` ;
  `side_chat_command_disabled_without_selection`.
- [ ] **Step 2 :** build du démon et de `nyris-pty-host`, puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3
  -p nyris-app -p nyris-daemon -- --test-threads=3 plan_names shift_click launch_button side_by_side multi_model_
  at_model delegate_block unknown_at side_chat acp_side_chat` → FAIL.
- [ ] **Step 3 :** implémenter ; en-têtes : formes de T3 Code (aucun code).
- [ ] **Step 4 :** → PASS ; tests des dialogues de J6b, J3c, J5d et du composer de J7d verts ; clippy et clippy
  Windows du démon ; fmt.
- [ ] **Step 5 :** commit « plusieurs modèles, délégation par @modèle, chat latéral ».

### Task 9 : `nyris agent wait --follow` (CLI seule)

Report de J8b (« `agent wait --follow` (flux) → J10c ») gardé par décision du propriétaire ; reprise de la tâche 9
du plan du 2026-12-24, adaptée (aucun numéro de protocole, aucun changement du démon ni de l'app).

**Files :**
- Modify `crates/nyris-cli/src/agent.rs` (J8b), `crates/nyris-cli/guides/nyris-cli/index.md` (ligne `agent wait`),
  `crates/nyris-cli/tests/fixtures/agent-context.json`.
- Test : `#[cfg(test)]` de `agent.rs`, `crates/nyris-cli/tests/agent.rs` (J8b).

**Interfaces :**
- Consumes : `turn_settled(status, kind, since_ms, after_ms) -> Option<Value>`, `resolve_target`, `Target` (J8b,
  noms vérifiés au Step 0 de la tâche 1) ; abonnement `AgentChanged`, `AgentSendChanged`, `ChatsChanged` (J8b) ;
  `TimeoutArg`, `timed_out` (`wait_timeout`, sortie 124, J8a/J8b) ; `--json` global.
- Produces :
  - `agent wait <cible> --follow [--after MS]` + `TimeoutArg` : même abonnement qu'`agent wait`, sans rendre au
    premier état réglé ; **une ligne JSON par changement d'état réglé** (`{"state": "done"|"blocked"|"error",
    "kind"?, "at_ms"}`, règle J8 des commandes en flux), puis `after` = `at_ms` de la ligne écrite ; deux événements
    au même état réglé de suite → une ligne ; texte : « terminé », « bloqué : permission », « erreur » ;
  - fin : `--timeout` atteint → sortie **124** après les lignes déjà écrites ; cible disparue → dernière ligne
    `{"state": "gone", "at_ms"}`, sortie 0 ; connexion au démon perdue → sortie 1 (code de J8a) ;
  - `--follow` et `--send` s'excluent (clap `conflicts_with`, sortie 2) ;
  - `pub(crate) fn follow_step(prev: Option<&Value>, next: Option<Value>) -> Option<Value>` (pur : `None` si l'état
    n'est pas réglé ou répète `prev`).

- [ ] **Step 1 : tests rouges** : `follow_step_dedups` (même état deux fois → une ligne ; `done` puis `blocked` →
  deux) ; `follow_conflicts_with_send` (sortie 2) ; démon réel, faux agent scripté : `wait_follow_streams` (deux
  tours → deux lignes `done`, puis `--timeout 2` → sortie 124, stdout de deux lignes JSON valides) ;
  `wait_follow_target_gone` (terminal fermé → ligne `gone`, sortie 0) ; `wait_follow_chat` (chat de J7 : même flux) ;
  `agent_context_lists_follow` (golden : `agent wait` porte `--follow`) ; `guide_commands_exist` (J8a) vert.
- [ ] **Step 2 :** build du démon et de `nyris-pty-host`, puis `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3
  -p nyris-cli -- --test-threads=3 follow_ wait_follow agent_context guide_commands` → FAIL.
- [ ] **Step 3 :** implémenter ; `NYRIS_UPDATE_GOLDENS=1` réécrit `agent-context.json` (le second fusionné de
  J10c ∥ J10e le réécrit encore, les deux CLI présentes).
- [ ] **Step 4 :** → PASS ; clippy ; fmt.
- [ ] **Step 5 :** commit « nyris agent wait --follow : une ligne par état réglé ».

### Task 10 : accessibilité, ambre, bout en bout, budgets, notices, `features.md`

**Files :**
- Modify `crates/nyris-app/src/{activity/*,run_view/*,team_band.rs,human_cards.rs,orch_style.rs}`,
  `crates/nyris-daemon/tests/activity.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`.
- Test : `#[cfg(test)]` de `orch_style.rs`, `run_view/mod.rs`, `activity/feed.rs` ; `tests/activity.rs`.

**Interfaces :**
- Consumes : tout ce qui précède ; `a11y_tree`, `a11y_role` (`test_support.rs`) ; `nyris_ui::contrast` (≥ 4,5:1).
- Produces : tests seulement, corrections d'accessibilité, notices, cases.

- [ ] **Step 1 : tests rouges** :
  - accessibilité : `feed_active_descendant` ; `run_tasks_as_keyboard_list` (liste au clavier, mots de dépendance) ;
    `mirror_named` (« Terminal de Codex, miroir ») ; `band_chips_reachable` ; `decision_card_live_region_once` ;
    `j10_text_contrast` (texte des surfaces ≥ 4,5:1 sur `#0e0f11`, clair et sombre).
  - **`j10_surfaces_amber_only_for_four_uses`** : (a) parcours des sources de `J10_SURFACES` : aucune occurrence de
    `agent_working`, `.ring`, `list.active`, `sidebar.primary` ni `#e0a458` hors `orch_style::accent` ; (b) rendu
    sans tête du fil, de la vue `run` (tâches de chaque état, quatre cartes), de la bande : les couleurs peintes égales
    à l'ambre n'apparaissent que sur l'anneau de focus, le point non-lu, l'indicateur de setup en cours et la ligne de
    dépôt.
  - bout en bout `j10c_activity_end_to_end` (démon réel, app sans tête, faux agents) : un coordinateur lance deux
    travailleurs ; le fil montre leurs lignes ; la bande montre deux puces ; la vue Exécution montre graphe, deux
    cartes, deux miroirs (aucun `TerminalResize` du miroir relevé par le démon) ; un travailleur demande une
    permission, le coordinateur `approve` → carte ; clic « Refuser » → touche de refus, ligne levée ; seconde demande,
    clic « Autoriser une fois » → touche d'acceptation, carte `allowed` ; porte `--human` → carte, clic sur une option
    → résolue, coordinateur réveillé.
  - budgets `#[ignore]` : `perf_activity_feed_10k` (10 000 lignes : `activity_list` + premier dessin du fil
    ≤ 100 ms sur démon chaud) ; `perf_run_view_50x16` (50 tâches, 16 travailleurs : ≤ 100 ms jusqu'au premier dessin) ;
    `perf_mirror_same_cadence` (miroir et vue principale reçoivent les mêmes trames, aucun `TerminalResize`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon --
  --test-threads=3 feed_active run_tasks_as mirror_named band_chips decision_card j10_text j10_surfaces_amber
  j10c_activity` → FAIL ; puis implémenter les corrections → PASS ; budgets à la main : `… -- --ignored perf_`.
- [ ] **Step 3 :** `THIRD_PARTY_NOTICES.md`, section Orca : fichiers et valeurs repris (fil d'activité et
  regroupement, panneau d'orchestration, `answersQueries: false`, bande d'équipe 24 h/1 h/4 h/4, touches de réponse
  d'`agent-smart-keys.ts`) ; une ligne T3 Code « formes d'interface, aucun code ».
- [ ] **Step 4 :** `docs/features.md` (table ci-dessous ; lignes retrouvées par leur texte) ; suite complète une fois
  (pty-host construit, `NYRIS_REQUIRE_DAEMON_TESTS=1`), clippy du workspace, clippy Windows du démon,
  `cargo fmt --all --check`.
- [ ] **Step 5 :** commit « J10c : accessibilité, ambre, bout en bout, features.md ».

**Règle des cases** : `[x]` quand toute la ligne est servie après J10c (parties d'autres plans de J10 comprises) ;
`[~]` quand une partie est reportée, avec le report écrit sur la ligne (« → J11 : … ») ; aucune case cochée par un
test `#[ignore]` seul.

| Ligne (`main`) | Après J10c | Tâche |
|---|---|---|
| l. 115 « Standalone terminal window » | `[x]` (miroir des cartes) | 5 |
| l. 395 fil d'activité | `[~]` (entre appareils → J11 ; éléments de bots → J13) | 1, 3 |
| l. 400 même invite à plusieurs modèles | `[x]` | 8 |
| l. 402 délégation | `[~]` (`worker-start` J10b, `@<modèle>` J10c ; autre machine → J11) | 8 |
| l. 407 citer, chat latéral | `[x]` (citer : J7d) | 8 |
| l. 536 terminal autonome (miroir) | `[x]` | 5 |
| l. 543 portes, `approve`/`deny` | `[x]` (portes J10a, verbes J10b, cartes J10c) | 2, 6 |
| l. 545 panneau d'orchestration | `[x]` (vue Exécution, sans interrupteur « expérimental ») | 4 |
| l. 547 `agent send\|read\|wait` | `[x]` (J8b ; expéditeurs J10a ; `wait --follow` J10c) | 9 |

## Reports et règles pour les plans suivants

- J11 : fil synchronisé entre appareils ; cartes humaines relayées (une requête relayée arrive `external`, jamais
  `Desktop` : `HumanAnswer` reste refusé sans preuve de J11).
- J13 : lignes d'activité des bots (`activity_events.kind` neuf, même table).
- J6 (note §14) : `agent_working` sur l'ambre ; `orch_style.rs` reste la seule porte de couleur des surfaces de J10.
- Toute surface neuve de J10 (J10e compris) s'ajoute à `J10_SURFACES` dans la tâche qui la crée.

## Self-review

**(a) Couverture**

| Section ou exigence de la spec | Tâche |
|---|---|
| §5.17 rail, pastille non-lu | 3 |
| §5.17 dix genres d'événements (+ deux, écart) | 1 |
| §5.17 regroupement par agent, épinglage | 3 |
| §5.17 aperçu lu à l'affichage, 200 caractères | 1, 3 |
| §5.17 gestes (clic, ⌘F, clic droit, ⌘-clic), ligne qui attend gardée | 3 |
| §5.17 rétention 30 j / 10 000, `activity.retentionDays` | 1, 3 |
| §5.18 vue `run` : ouvertures (fil, `run-show --open`, palette, liens) | 4 |
| §5.18 contenu : objectif, colonnes, cartes, portes, courrier | 4 |
| §5.18 cartes humaines (quatre sortes) | 2, 6 |
| §5.18 bande d'équipe (puces, 4 h/4, 1 h, clic, masquable) | 7 |
| §5.18 miroir jamais pilote, sans réponse, focus au clic, « Agrandir » | 5 |
| §5.18 `HumanAnswer` app seule, « Refuser » par défaut (§15.2 Q19) | 2, 6 |
| §5.7 approve = proposition, commande de la demande enregistrée | 2, 6 |
| §15.2 Q3 « Autoriser une fois » gardé, sinon `expired` | 2 |
| §15.1 point 6 `prompt_ref`, `tool_input`, Codex « commande inconnue » | 2 |
| §5.5 carte « Décision requise » | 2, 6 |
| §5.6 confiance du dépôt, travailleur muet | 1, 2, 6 |
| §5.4 réveil humain, plafond de réveils | 1 |
| §5.12 plusieurs modèles, `@<modèle>`, chat latéral | 8 |
| §5.23 clavier, palette, aucun raccourci global | 3, 4, 8 |
| §5.24 et §15.1 point 5 ambre, icône et mot, tailles | 3, 7, 10 |
| §6 budgets (fil, vue Exécution, miroir) | 10 |
| §7 accessibilité (fil, liste, cartes, miroir, bande, contrastes) | 3–7, 10 |
| §9 tests App (rails, fil, carte au clic, Tab, bande, chat latéral, ⇧-clic, ambre) | 3–9 |
| §10.1 numéros J10c ; §15.2 Q20 `run-show --open` | 1, 2, 4 |
| §11 lignes 115, 395, 400, 402, 407, 536, 543, 545, 547 | 10 |
| Report J8b → J10c `agent wait --follow` (écart accepté par le coordinateur) | 9 |

**(b) Cohérence** : `ActivityEvent`, `ActivityMarkOp`, `ActivityList`, `Activity`, `ActivityChanged` (T1) en T3, T4,
T6 ; `HumanCard`, `HumanCardKind`, `HumanCardState`, `HumanAnswer` (T2) en T6, T10 ; `ActivityKind`, `record`,
`settle` (T1) en T2 ; `ACCEPT_KEYS` (T2) seule ; `state_style`, `Accent`, `J10_SURFACES` (T3) en T4, T6, T7, T10 ;
`open_run_view` (T4) en T6, T7, T8 ; `TerminalView.mirror` (T5) seule ; `dock_entries` (T7) seule ; `plan` (T8)
seule ; `follow_step` (T9) seule. Numéros : 243, 244, 245, 118, 36, capacité `activity.v1` — tous dans le bloc
J10c, aucun autre.

**(c) Proportion** : deux tâches de démon (fil ; cartes), cinq d'app de taille voisine (fil ; vue ; miroir ; cartes ;
bande), une tâche de fonctions d'appoint (trois petites fonctions sur l'existant), une tâche CLI (`--follow`),
une de clôture. Aucune ne fait tout ; la plus lourde (T2) ne touche que `orch/human.rs` et ses points d'appel.

**(d) À vérifier au plan (par l'implémenteur)** :
- `ACCEPT_KEYS` : `1` pour Claude (première option « Yes » sans dépendre du curseur), `y` pour Codex — par l'aide de
  chaque CLI ; sinon `allow_once` en terminal rend toujours `expired`, et l'humain répond dans le terminal ;
- noms des modules de J10a/J10b (`orch/`, `crates/nyris-cli/src/orchestration.rs`), formes des identifiants de tâche
  et d'affectation pour `hyperlink.rs`, fonction de lecture de fin de transcription ;
- présence de la section « Orchestration » des Réglages (J10b) ;
- `tab_stop(false)` de gpui `=0.3.0` pour le miroir ; région vivante (rôle a11y) disponible dans gpui-kit ;
- `GitStatusGet` suffit au résumé de diff des cartes côte à côte (sinon `GitDiffList`).
