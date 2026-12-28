# J13c — Page Automatisations, déclencheurs GitHub, attentes : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** troisième des neuf plans de J13 (**J13a → J13b → (J13c ∥ J13d) → …**). J13c (10 tâches) part de `main`
après la fusion de J13b, en parallèle de J13d (un agent lourd chacun). Il donne la page Automatisations et fait
réagir les automatisations aux événements GitHub vus par la cadence de J5d.

**Portées (réconciliation du 2026-12-28, spec §12.1).** Chaque tâche de ce plan qui branche une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J13C`), variante par variante selon la table
du §12.1 de la spec, avec sa ligne de `scope_rule_exhaustive` et un cas de `tests/link.rs` (lien `read` : une lecture
permise, une écriture `scope_denied`).

**Goal :** une PR dont la CI échoue (faux `gh`) lance l'automatisation qui l'écoute, une seule fois par clé ; la page
liste, filtre, édite, teste un déclencheur et accorde une version au clavier, avec la différence fichier par fichier.

**Architecture :**
- **Démon** : `automations/triggers/{mod.rs,github.rs,once.rs,ledger.rs}` ; couture `forge::cadence::on_fetched` dans
  `forge/cadence.rs` ; champs `--json` ajoutés aux lectures de PR de `forge/github.rs` (et `gitlab.rs` quand le champ
  existe) ; lectures de timeline en priorité basse dans `forge/poll.rs`.
- **App** : module `crates/nyris-app/src/automations/` : `mod.rs` (vue typée `automations`), `list.rs`, `detail.rs`,
  `runs.rs`, `editor.rs`, `grant_modal.rs`, `events.rs` ; icône du rail (J8 §5.14) ; exécuteur de `ShowAutomation`
  (`app_command.rs`).
- **CLI** : `automation trigger-options` et `watch-pr` (cachés).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost, rusqlite 0.44, gpui `=0.3.0`, gpui-kit `1.0.0` (liste virtualisée,
`Tree` non utilisé, `MessageScroller` non utilisé ; `Select`, `Input`, `Switch`, `Modal`). Aucun crate neuf.

**Spec :** §5.3 (modale) ; §5.5 (attentes) ; §5.8 en entier ; §5.9 en entier ; §5.27 (365, `watch_pr`, 61 genres
`trigger`) ; §5.32 ; §5.33 ; §5.34 (page) ; §5.35 ; §11 points 3, 12, 15.

**Sources (MIT) :** Orca `src/shared/automation-event-triggers.ts`, `automation-github-triggers.ts`, `automation-once.ts`
(7 jours, 360 jours, reprises 2/5/15/30 min), `src/renderer/src/components/automations/` (filtres, tri, J/K, « Relancer »).
Crédit en tâche 10.

**Écarts du plan avec la spec :** aucun.

## Carte du parallélisme

| Phase | Voie | Tâches | Fichiers |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/automations.proto`, `daemon.proto` |
| 2 | **D** | 2, 3, 4, 5 | `nyris-daemon/src/{automations/triggers/*,forge/{cadence,github,gitlab,poll}.rs}` |
| 2 | **A** | 6, 7, 8, 9 | `nyris-app/src/{automations/*,app_command.rs,rail.rs,keymap/defaults.rs}` (faux démon) |
| 3 | seule | 10 | bout en bout, notices |

## Numéros

Colonne J13c de la table de J13a : `Request` 365 `trigger_op` ; `AutomationOp.op` 30 `watch_pr` ;
`AutomationReply.result` 30–49 (`TriggerTestResult`, `TriggerEvents`, `TriggerKinds`) ; genres `trigger`, `event` de
`AutomationsChanged` ; capacité `automations.triggers.v1`.

## Global Constraints

**Déclencheurs** (§5.8) : « J13 ne lance aucun second scrutateur ; il tient sa propre table `trigger_snapshots` […] la
cadence lui passe, par la couture `forge::cadence::on_fetched(&RepoKey, &[PrRow])` appelée juste avant la réécriture
du cache, les lignes lues ; […] sur `Lagged` ou au démarrage, il recalcule sans rien déclencher » ; champs ajoutés
« sans appel de plus » : `author { login, id }`, `isDraft`, `mergeable`, `labels`, `assignees`, `headRefOid` ; lectures
de timeline « seulement pour les dépôts qu'un déclencheur actif vise » ; la liste des 17 événements ; filtres et
règles d'Orca (événements à état exigent `subject` et refusent `from`) ; 20 déclencheurs, 4 096 caractères ; clé de
dédoublonnage ; « ses propres actions ne déclenchent rien, sauf `pr_opened` avec `from_owner` » ; registre 7 jours,
2 000 lignes, aucun corps.
**Entrée de tiers** : texte d'un événement dans l'encadré « Contenu non fiable » ; un déclencheur GitHub interdit
l'accès complet (`full_access_untrusted_trigger`, déjà en J13b) et Codex (J13b).
**Page** (§5.9) : liste 28 px, pastilles avec texte et icône, filtres, tri, `/` ; détail ; éditeur en feuille
modale ; états vide, chargement, erreur, sans capacité.
**Clavier** (§5.32) : ⌘⌥R / Ctrl+Alt+R global ; ⌘⌥N / Ctrl+Alt+N nouvelle ; ⌘↩ exécuter ; ⌘E modifier ; J/K ; modale :
Échap annule, ⌘↩ autorise.
**Apparence** : Atelier ; l'ambre n'est jamais une alerte (« À confirmer » par texte et icône) ; `zoom::scaled`.
**Machine et tests** : portes de J13a ; faux `gh` de J5d (`nyris-fake-forge`) étendu ; tests de l'app sans tête,
faux démon.

## Review Focus

1. **Aucun double déclenchement** : même clé deux fois, redémarrage, `Lagged`. → T3 (`same_key_once`,
   `restart_reseeds_without_firing`, `lagged_reseeds`).
2. **Budget de J5d tenu** : aucun appel `gh` neuf pour les champs ajoutés ; timeline lue seulement pour un dépôt visé.
   → T2 (`no_extra_call_for_fields`, `timeline_only_for_targeted_repos`).
3. **Actions du propriétaire** ignorées sauf `pr_opened` + `from_owner`. → T3 (`owner_actions_ignored`).
4. **Modale d'accord** : différence fichier par fichier, Annuler par défaut, empreinte montrée envoyée. → T8
   (`grant_modal_sends_shown_digest`, `modal_default_cancel`).
5. **Clavier** de bout en bout sur la page. → T6, T7 (`page_keyboard_only`).

### Task 1 : messages de J13c

**Files :** Modify `proto/nyris/v1/{automations,daemon}.proto` ; Test : `numbers.rs`.
**Interfaces :** Produces (section `// J13c`) : `Trigger { string id = 1; string source = 2 /* github|gmail|calendar */;
string event = 3; repeated string in = 4; string subject = 5; repeated string from = 6; repeated string except_from =
7; string text_contains = 8; string label = 9; bool from_owner = 10; GoogleFilter google = 11 /* J13g remplit */; }` ;
`Once { int64 by = 1; }` ; `TriggerOp { oneof op { TriggerTest test = 1; TriggerEventsList events = 2; TriggerKinds kinds =
3; } }` ; `TriggerEvent { string id = 1; string source = 2; string key = 3; string subject = 4; string actor = 5; int64 at
= 6; string automation_id = 7; string decision = 8; }` ; `AutomationWatchPr { string subject = 1; int64 until = 2; string
prompt = 3; string agent = 4; }` (`AutomationOp.op` 30) ; `daemon.proto` : `TriggerOp trigger_op = 365;`.
- [ ] **Step 1 :** `numbers.rs` → FAIL ; implémenter ; → PASS. Commit « J13c : messages des déclencheurs ».

### Task 2 : couture de la cadence, champs, timeline

**Files :** Modify `crates/nyris-daemon/src/forge/{cadence.rs,github.rs,gitlab.rs,poll.rs}`,
`crates/nyris-fake-forge/src/main.rs` ; Test : `crates/nyris-daemon/tests/forge.rs`.
**Interfaces :**
- Produces : `pub(crate) type FetchedHook = Arc<dyn Fn(&RepoKey, &[PrRow]) + Send + Sync>` ;
  `cadence::set_on_fetched(FetchedHook)` appelé **avant** la réécriture de `review_cache` ; `PrRow` gagne
  `author_login`, `author_id`, `draft`, `mergeable`, `labels`, `assignees`, `head_sha` (champs `--json` de la même
  commande `gh pr list`) ; `poll.rs` : file `Priority::Trigger` (la plus basse) pour `gh api
  repos/<o>/<r>/issues/<n>/timeline` depuis le dernier curseur, et pour les vérifications d'un `subject` non lié à un
  espace ; `fn targeted_repos() -> HashSet<RepoKey>` fourni par J13c (T3).
- [ ] **Step 1 : tests rouges** : `no_extra_call_for_fields` (compte des appels du faux `gh` identique avant/après) ;
  `on_fetched_called_before_cache_write` ; `timeline_only_for_targeted_repos` ; `trigger_priority_lowest` (le budget
  de fond passe d'abord).
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS ; tests de J5d verts. Commit « J13c : couture de la cadence pour les
  déclencheurs ».

### Task 3 : moteur des déclencheurs GitHub

**Files :** Create `crates/nyris-daemon/src/automations/triggers/{mod.rs,github.rs,ledger.rs}` ; Test : `#[cfg(test)]`.
**Interfaces :**
- Produces : `fn diff(old: Option<&Snapshot>, new: &PrRow, owner_id: u64) -> Vec<GhEvent>` (pure ; `pr_pushed` sur
  `head_sha`, `pr_ready` sur `draft` vrai→faux, `pr_conflicted` sur `mergeable` → `CONFLICTING`, `ci_*` sur l'état
  agrégé, `labeled`, `assigned`, `pr_merged`, `pr_closed`) ; `fn from_timeline(items) -> Vec<GhEvent>` (`comment`,
  `review`, `review_requested`, `mentioned`) ; `fn matches(t: &Trigger, e: &GhEvent) -> bool` ; `fn key(e) -> String` ;
  `ledger.rs` : `trigger_events` (7 jours, 2 000) ; `fn dispatch(e)` : pour chaque automatisation active qui l'écoute
  → `run::start(…, Trigger::Event(e))` ou ajout à l'exécution non finie du même `subject` (50 clés) ; réamorçage au
  démarrage et sur `Lagged` (snapshots mis à jour, rien lancé).
- [ ] **Step 1 : tests rouges** : `diff_events_table` (une ligne par événement) ; `owner_actions_ignored` ;
  `from_owner_pr_opened` ; `state_events_need_subject` ; `same_key_once` ; `fold_into_unfinished_run` ;
  `restart_reseeds_without_firing` ; `lagged_reseeds` ; `event_text_fenced_untrusted` (consigne du faux Claude
  contient l'encadré et le texte coupé à 4 096).
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13c : déclencheurs GitHub ».

### Task 4 : attentes et `watch-pr`

**Files :** Create `crates/nyris-daemon/src/automations/triggers/once.rs` ; Modify `automations/scheduler.rs` ;
Test : `#[cfg(test)]`.
**Interfaces :** Produces : `Once { by }` : échéance comme planning (jamais étalée) ; sans échéance, expiration à 7 jours ;
au plus 360 jours ; une exécution au plus, puis suppression ; reprises de départ 2, 5, 15, 30 min, 5 essais ; un saut
(`skipped_*`) ne consomme pas l'unique exécution ; `watch_pr(subject, until, prompt)` = attente sur `ci_finished`,
`pr_merged`, `pr_closed` du sujet ; soumise à l'accord comme toute automatisation.
- [ ] **Step 1 : tests rouges** : `once_runs_once_then_deleted` ; `once_expires_after_7_days` ; `once_retry_backoff` ;
  `skip_does_not_claim_once` ; `watch_pr_needs_grant`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13c : attentes et surveillance de PR ».

### Task 5 : `TriggerOp`, CLI cachée

**Files :** Modify `automations/mod.rs`, `server.rs`, `crates/nyris-cli/src/automation.rs` ; Test : `#[cfg(test)]`,
`crates/nyris-cli/tests/automation.rs`.
**Interfaces :** `TriggerOp.test` (rejoue sur les 50 derniers événements en cache, ne lance rien), `events` (registre),
`kinds` (liste des événements, filtres permis) ; `mutates_op` faux pour les trois ; `CAP_AUTOMATIONS_TRIGGERS` ;
`nyris automation trigger-options [--json]`, `nyris automation watch-pr <sujet> --until HH:MM --prompt …`,
`nyris automation create … --on github:ci_failed --in acme/web` (forme d'Orca `--on`).
- [ ] **Step 1 : tests rouges** : `trigger_test_never_runs` ; `on_flag_parses` ; `watch_pr_cli`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13c : test de déclencheur et CLI ».

### Task 6 : page — liste et rail

**Files :** Create `crates/nyris-app/src/automations/{mod.rs,list.rs}` ; Modify `rail.rs` (J8c), `view_slot.rs`,
`keymap/defaults.rs`, `commands.rs`, `daemon_link.rs` ; Test : `#[cfg(test)]` (faux démon).
**Interfaces :** vue `automations` ; liste virtualisée (28 px × `zoom::scaled`) : pastille (texte + icône), nom,
prochaine exécution (`describe_fr` relatif), dernier résultat, agent ; filtres état, agent, bot, résultat ; tri nom /
dernière exécution ; `/` recherche ; `AutomationsChanged` → relecture ; action `OpenAutomations` (⌘⌥R / Ctrl+Alt+R,
global) ; démon sans `automations.v1` → icône absente.
- [ ] **Step 1 : tests rouges** : `list_renders_states_with_text` ; `filters_and_sort` ; `search_slash_focuses` ;
  `no_cap_no_rail_icon` ; `open_shortcut_global_in_terminal`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13c : page Automatisations, liste ».

### Task 7 : détail, exécutions, événements externes

**Files :** Create `crates/nyris-app/src/automations/{detail.rs,runs.rs,events.rs}` ; Test : `#[cfg(test)]`.
**Interfaces :** en-tête (Exécuter maintenant ⌘↩, Pause, Modifier ⌘E, Supprimer) ; carte « Confirmer la nouvelle
version » ; consigne ; déclencheurs en mots ; exécutions paginées (J/K, Entrée ouvre le chat, « Relancer » pour un
échec avant départ, « Annuler » sur une en cours) ; événements externes (registre) ; états vide, chargement, erreur.
- [ ] **Step 1 : tests rouges** : `runs_jk_navigation` ; `enter_opens_run_chat` ; `rerun_only_prestart_failures` ;
  `page_keyboard_only` (parcours complet sans souris).
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13c : détail et historique ».

### Task 8 : éditeur et modale d'accord

**Files :** Create `crates/nyris-app/src/automations/{editor.rs,grant_modal.rs}` ; Test : `#[cfg(test)]`.
**Interfaces :** éditeur en feuille modale (champs du §5.9 ; aperçu des 5 prochaines occurrences par
`nyris_runtime::schedule` ; « Accès complet » grisé avec sa raison ; déclencheurs avec « Tester ») ; « Enregistrer » →
`save` puis modale ; modale : contenu du §5.3 (auteur de la version, consigne, niveau réel, cible, déclencheurs,
prévérification en avertissement, plafonds, différence fichier par fichier tirée de `<NYRIS_HOME>/grants/<id>/` par
`AutomationOp.get{with_diff}`), caractères cachés montrés `⟦U+200B⟧`, boutons « Annuler » (défaut, Échap),
« Autoriser cette version » (⌘↩) qui envoie `{id, digest montré}`.
- [ ] **Step 1 : tests rouges** : `editor_preview_next_five` ; `full_access_disabled_with_reason` ;
  `grant_modal_sends_shown_digest` ; `modal_default_cancel` ; `hidden_chars_visible`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13c : éditeur et modale d'accord ».

### Task 9 : `ShowAutomation`, panneau « Besoin de vous », plafonds, jetons

**Files :** Create `crates/nyris-app/src/needs_you_panel.rs`, `crates/nyris-app/src/settings_window/automations.rs` ;
Modify `crates/nyris-app/src/{app_command.rs,right_bar.rs,keymap/defaults.rs}`, `crates/nyris-ui/src/tokens.rs` ;
Test : `#[cfg(test)]`, tests de contraste de `nyris-ui`.
**Interfaces :** `AppCommand.show_automation` ouvre la page sur l'automatisation (et l'exécution) sans voler le focus
(garde de J8a) ; ⌘⌥N / Ctrl+Alt+N dans la page ouvre l'éditeur ; palette « Automatisations : … » ; **panneau « Besoin
de vous »** de la barre de droite (⌘⌥Y / Ctrl+Alt+Y, global) : cartes de `NeedsYouOp.list` par genre (accord →
modale de T8 ; permission : « Oui une fois », « Non » + raison ; question ; `setup` ; `send`, `held`, `access` rendus
par les vues de J13f et J13g quand elles existent, sinon résumé texte et « Ouvrir ») ; pastille sur l'icône du rail
(compte, texte lisible au lecteur d'écran ; non-lu en ambre) ; **Réglages ▸ Automatisations** : plafonds du §5.7
(`LimitsOp.set`, app seule), interrupteur « Activer les bots » ; **jetons** `needs_you`, `automation_paused`,
`run_skipped` dans `NyrisTokens` (tirés du thème, contraste AA dans les deux thèmes) ; animations courtes coupées par
« Réduire les animations ».
- [ ] **Step 1 : tests rouges** : `show_automation_selects_run` ; `focus_guard_respected` ; `new_shortcut_in_page` ;
  `needs_you_panel_answers_permission` ; `rail_badge_count_accessible` ; `limits_form_writes_via_app` ;
  `new_tokens_contrast_aa`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13c : ouverture depuis la CLI ».

### Task 10 : bout en bout, notices (seule)

**Files :** Modify `THIRD_PARTY_NOTICES.md` (liste des événements et filtres d'Orca, attentes) ; Test :
`crates/nyris-daemon/tests/automations.rs`.
- [ ] **Step 1 : test** `e2e_ci_failed_triggers_once` : automatisation accordée sur `ci_failed` de `acme/web` ; faux `gh`
  fait passer la CI d'une PR à « échec » ; une exécution, consigne encadrée ; même état relu → rien ; redémarrage du
  démon → rien.
- [ ] **Step 2 :** portes ; commit « J13c : bout en bout des déclencheurs ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Filtres Gmail et Agenda (`Trigger.google`) | J13g |
| Onglet Workflows de la page | J13h |

## Self-review

- **Couverture** : §5.8 → 2, 3, 5 ; §5.5 attentes → 4 ; §5.9 → 6–9 ; §5.13 réponse dans l'app, §5.7 réglages,
  §5.33 jetons → 9 ; §5.3 modale → 8 ; §5.32 → 6, 9 ; §5.35 → 7
  (`page_keyboard_only`) ; §11 points 3, 12, 15 → 2, 3, 8, 6.
- **Types** : `Trigger` (T1) repris par T3, T5, T8 ; `PrRow` étendu (T2) par T3.
- **Review Focus** : cinq lignes, cinq tests.
- **Proportion** : signatures et assertions ; aucun corps.
