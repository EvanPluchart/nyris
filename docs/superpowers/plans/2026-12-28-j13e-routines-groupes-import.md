# J13e — Tour d'horizon, mémoire, groupes, import : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** cinquième des neuf plans de J13 (**… (J13c ∥ J13d) → (J13e ∥ J13f) → …**). J13e (9 tâches) part de
`main` après la fusion de J13d, en parallèle de J13f. Il donne aux bots leurs routines (tour d'horizon en lecture
seule, entretien nocturne de la mémoire avec annulation), les salles de groupe et l'import depuis Orca et d'autres
applications.

**Portées (réconciliation du 2026-12-28, spec §12.1).** Chaque tâche de ce plan qui branche une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J13E`), variante par variante selon la table
du §12.1 de la spec, avec sa ligne de `scope_rule_exhaustive` et un cas de `tests/link.rs` (lien `read` : une lecture
permise, une écriture `scope_denied`).

**Goal :** un tour d'horizon d'un bot lit, propose des suggestions et se voit refuser toute écriture ; un entretien
range `MEMORY.md` et s'annule ; deux bots répondent dans une salle sans boucle ; un bot d'Orca s'importe avec ses
automatisations en pause et sans accord.

**Architecture :**
- **Démon** : `bots/{look_around.rs,suggestions.rs,tidy.rs,memory_history.rs,groups.rs,import/{mod.rs,orca.rs,
  reader.rs,plan.rs}}` ; politique de lecture dans `automations/broker.rs` (rôle `LookAround`) ; analyse de commandes
  du shell dans `automations/shell_words.rs`.
- **App** : `bots/{suggestions.rs,memory.rs,groups.rs,import.rs}` ; onglet de chat « salle » (J7).
- **CLI** : `bot memory forget`, `bot look-around set`, `bot suggest`, `bot import sources|read|plan|done`, `bot group …`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost, rusqlite, gpui, gpui-kit. Aucun crate neuf.

**Spec :** §5.4 (rôles `look_around`, `reply_only`, Codex refusé) ; §5.20 en entier ; §5.21 en entier ; §5.22 en
entier ; §5.16 (mémoire) ; §5.27 (369–371, `BotReply` 30–49, genres de `BotsChanged`) ; §5.30 ; §11 point 2.

**Sources (MIT) :** Orca `src/shared/bots/bot-look-around.ts`, `src/main/bots/bot-look-around-policy.ts` (liste
blanche, arguments refusés, texte de refus), `src/shared/bots/{bot-tidy-up,bot-memory-history}.ts`,
`src/main/bots/bot-memory-*.ts` (25 %, 60 faits, 14 jours, 0,8), `src/shared/bots/bot-group*.ts` (24 000 caractères,
extraits 1 000/3 000), `src/shared/bot-quiet-result.ts`, `src/main/bots/bot-import-sources.ts`,
`bot-import-read-refusal.ts`, `docs/site/content/docs/bots/import.mdx`. Crédit en tâche 9.

**Écarts du plan avec la spec :** aucun.

## Carte du parallélisme

| Phase | Voie | Tâches | Fichiers |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{bots,daemon}.proto` |
| 2 | **D** | 2, 3, 4, 5, 6 | `nyris-daemon/src/{bots/*,automations/{broker,shell_words}.rs}` |
| 3 | **A** + **C** | 7, 8 | `nyris-app/src/bots/*`, `nyris-cli/src/bot.rs` |
| 4 | seule | 9 | bout en bout |

## Numéros

Colonne J13e : `Request` 369 `bot_routine_op`, 370 `bot_group_op`, 371 `bot_import_op` ; `BotReply.result` 30–49 ;
genres `suggestions`, `memory`, `group`, `import` de `BotsChanged` ; capacité `bots.routines.v1`.

## Global Constraints

**Tour d'horizon** (§5.20) : Claude seul (Codex refusé, §5.4) ; préréglages, jours ouvrés, focus 500 ; premier tour un
intervalle après la première conversation ; rattrapage le jour même ; 10 min ; arrêt après 10 échecs ; liste blanche,
arguments refusés, outils refusés et texte de refus mot pour mot ; sortie `BEGIN SUGGESTIONS … END SUGGESTIONS` (JSON) ;
limites et durées des suggestions.
**Entretien** : nuit/semaine/jamais, 03:00, fenêtre 3–8 h, étalé 1 h ; après une journée avec conversations ; chat
`reply_only` (Claude) ; entrées bornées (3 000, 12 000, 6 000) ; règles de validation (25 %, 60, archive, `[garder :
décision du propriétaire]`, aucun secret, 14 jours à 0,8) ; « l'historique de la mémoire vit hors du dossier du bot,
en base (`bot_memory_history` […] 1 000 lignes, 90 jours) » ; « Annuler » écrit l'inverse ; ligne à secret masquée,
non annulable.
**Groupes** (§5.21) : membres ≥ 2 bots du même hôte, noms distincts ; mode de réponse ; mentions ; 24 000 caractères ;
profondeur 3 ; 20 posts de bots par heure et par salle ; marqueur de silence ; automatisation d'une salle refusée si
son membre est parti.
**Import** (§5.22) : sources, détection par noms seuls, 24 par source ; refus du lecteur mot pour mot ; 10 Mio ; plan
« Vient / Change / Reste » accordé par `--approve <empreinte>` dans l'app ; automatisations importées **en pause et
sans accord** ; « Mettre à jour » n'ajoute que le nouveau.
**Machine et tests** : portes de J13a ; faux Claude ; dossiers d'import types en fixtures (aucune donnée réelle).

## Review Focus

1. **Lecture seule imposée** : `git -c`, `gh --method`, redirection, enchaînement, chemin de programme refusés ;
   outils d'écriture refusés. → T2 (`look_around_policy_table`).
2. **Entretien sûr** : perte > 25 % refusée ; secret refusé ; ligne oubliée récente non revenue. → T4
   (`tidy_validation_table`).
3. **Annulation** : inverse exact, historique hors du dossier. → T4 (`undo_restores_exactly`,
   `history_not_in_bot_folder`).
4. **Pas de boucle de groupe**. → T5 (`group_relay_depth_three`, `group_hourly_cap`).
5. **Import** : aucun fichier de clés lu ; automatisations en pause sans accord. → T6 (`import_reader_refusals`,
   `imported_automations_paused_ungranted`).

### Task 1 : messages de J13e

**Files :** Modify `proto/nyris/v1/{bots,daemon}.proto` ; Test : `numbers.rs`.
**Interfaces :** (section `// J13e`) `BotRoutineOp { oneof op { LookAroundSet look_around_set = 1; LookAroundNow
look_around_now = 2; SuggestionsList suggestions = 3; SuggestionAnswer suggestion_answer = 4; TidySet tidy_set = 5;
TidyNow tidy_now = 6; MemoryHistory memory_history = 7; MemoryUndo memory_undo = 8; MemoryForget memory_forget = 9; } }`
; `Suggestion { id, bot_id, title, why, ask, state, created_at }` ; `MemoryChange { id, at, by, added, removed, undoable
}` ; `BotGroup { id, name, members, mode, folder }` ; `BotGroupOp { list, create, update, remove, post, stop }` ;
`GroupPost { id, group_id, author, text, at, parent_id, depth }` ; `BotImportOp { sources, read, plan, apply, done }` ;
`BotImportSource { app, path, bots }` (préfixé : `ImportSource` est le message de J12e, réconciliation du 2026-12-28), `ImportPlan { digest, comes, changes, stays }` ; `BotReply.result` 30–49 ;
`daemon.proto` 369, 370, 371.
- [ ] **Step 1 :** `numbers.rs` → FAIL ; implémenter ; → PASS. Commit « J13e : messages des routines ».

### Task 2 : tour d'horizon

**Files :** Create `crates/nyris-daemon/src/bots/{look_around.rs,suggestions.rs}`, `crates/nyris-daemon/src/
automations/shell_words.rs` ; Modify `automations/{broker.rs,profile.rs,scheduler.rs}` ; Test : `#[cfg(test)]`.
**Interfaces :** planning porté par le planificateur de J13b (automatisation interne `kind = look_around`, accordée
avec le bot) ; `shell_words.rs` : `fn split(cmd) -> Result<Vec<Word>, Refused>` (refuse `;`, `&&`, `||`, `|`, `>`,
`<`, `$(`, `` ` ``, chemin de programme) ; `fn allowed(words) -> bool` (liste de la spec) ; `broker` rôle `LookAround`
→ `Deny` avec le texte de refus ; outils refusés au lancement ; sortie lue dans la réponse finale, validée (titre 80,
pourquoi 400, demande 2 000, 200 au plus) ; arrêt après 10 échecs avec carte.
- [ ] **Step 1 : tests rouges** : `look_around_policy_table` (table : commande → permis/refusé) ; `shell_words_refusals`
  ; `suggestions_parsed_and_bounded` ; `codex_bot_look_around_runs_under_claude_or_skips` ;
  `ten_failures_turn_off`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13e : tour d'horizon en lecture seule ».

### Task 3 : suggestions → éléments

**Files :** Modify `bots/suggestions.rs`, `bots/items.rs` ; Test : `#[cfg(test)]`.
**Interfaces :** `SuggestionAnswer { accept | dismiss }` ; accepter crée un élément `planned` lié ; ignorées cachées 30
jours ; ouvertes 3 jours.
- [ ] **Step 1 : tests rouges** : `accept_creates_item` ; `dismissed_hidden_30_days`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13e : suggestions ».

### Task 4 : entretien de la mémoire et historique

**Files :** Create `crates/nyris-daemon/src/bots/{tidy.rs,memory_history.rs}` ; Test : `#[cfg(test)]`.
**Interfaces :** `fn should_run(bot, now) -> bool` ; chat `ReplyOnly` avec entrées bornées ; `fn parse_reply(text) ->
Result<TidyOutput>` ; `fn validate(old, new, history, filter) -> Result<TidyPlan, TidyRefusal>` ; écriture atomique de
`MEMORY.md` et des sujets, archive ; `memory_history.rs` : `record(bot, by, added, removed)` (lignes à secret masquées,
`undoable = false`), `undo(change_id)` ; `MemoryForget { fact }` (lignes contenant les mots, par l'humain).
- [ ] **Step 1 : tests rouges** : `tidy_validation_table` (perte 30 % refusée ; ligne avec `sk-…` refusée ; ligne oubliée
  il y a 3 jours revenue refusée ; `[garder…]` gardée) ; `undo_restores_exactly` ; `history_not_in_bot_folder` ;
  `secret_line_masked_not_undoable` ; `no_tools_in_tidy_chat`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13e : entretien de la mémoire et annulation ».

### Task 5 : groupes

**Files :** Create `crates/nyris-daemon/src/bots/groups.rs` ; Test : `#[cfg(test)]`.
**Interfaces :** dossier caché `<NYRIS_HOME>/bots/.groups/<id>/` ; un chat de salle par membre (rôle `Conversation`,
lieu partagé : sans mémoire) ; livraison d'un post humain selon le mode ; mention dans une réponse → réveil du
mentionné sous le même post (extraits) ; profondeur 3 ; 20 posts de bots par heure ; marqueur de silence ; posts gardés
(`bot_group_posts`).
- [ ] **Step 1 : tests rouges** : `post_routed_by_mode` ; `mention_wakes_member` ; `group_relay_depth_three` ;
  `group_hourly_cap` ; `quiet_marker_posts_nothing` ; `group_chat_without_memory`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13e : salles de groupe ».

### Task 6 : import

**Files :** Create `crates/nyris-daemon/src/bots/import/{mod.rs,orca.rs,reader.rs,plan.rs}` ; Test : `#[cfg(test)]`,
fixtures `crates/nyris-daemon/tests/fixtures/import/{orca,openclaw,hermes,export}/`.
**Interfaces :** `sources()` (racines de la spec, noms seuls, ligne « Name: ») ; `reader.rs` : `fn read(root, rel) ->
Result<String>` (refus, liens, 10 Mio, lignes à secret masquées) ; `orca.rs` : lecteur typé (`SOUL.md`, `MEMORY.md`,
`memory/`, `skills/`, avatar ; automatisations par `orca automations list --json` si la CLI d'Orca est là, sinon note) ;
autres sources : le nouveau bot lit par `bot import read` dans son premier tour et propose `bot import plan` ;
`plan.rs` : `ImportPlan` avec empreinte ; `apply` exige le genre effectif app (`--approve` de J8c ne suffit pas seul :
confirmation de J8a) ; automatisations créées en pause, sans accord ; `done` ; « Mettre à jour » (`importedFrom`).
- [ ] **Step 1 : tests rouges** : `import_reader_refusals` (un cas par nom et dossier refusés) ; `symlink_out_refused` ;
  `orca_fixture_plan` ; `imported_automations_paused_ungranted` ; `update_adds_only_new`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13e : import de bots ».

### Task 7 : app — suggestions, mémoire, salles, import

**Files :** Create `crates/nyris-app/src/bots/{suggestions.rs,memory.rs,groups.rs,import.rs}` ; Modify
`bots/home_view.rs`, chat de J7 (variante « salle ») ; Test : `#[cfg(test)]`.
**Interfaces :** section « Suggestions » (accepter, ignorer) ; « Prochain tour d'horizon » ; réglages du tour et de
l'entretien ; carte « Mémoire rangée » avec différence et « Annuler » ; historique ; éditeur de mémoire (onglet de J9) ;
salle : posts, réponses sous chaque post, complétion `@` ; assistant d'import (sources, plan, confirmer).
- [ ] **Step 1 : tests rouges** : `memory_card_undo` ; `room_replies_grouped` ; `import_plan_three_columns`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13e : routines dans l'app ».

### Task 8 : CLI

**Files :** Modify `crates/nyris-cli/src/bot.rs` ; Test : `crates/nyris-cli/tests/bot.rs`.
**Interfaces :** `bot memory forget --fact`, `bot look-around set`, `bot suggest`, `bot import sources|read|plan|done`,
`bot group list|create|post|stop`.
- [ ] **Step 1 : tests rouges** : `memory_forget_by_human_only` ; `import_plan_exit_3_for_agent`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13e : CLI des routines ».

### Task 9 : bout en bout, notices (seule)

**Files :** Modify `THIRD_PARTY_NOTICES.md` ; Test : `crates/nyris-daemon/tests/bots.rs`.
- [ ] **Step 1 : test** `e2e_look_around_tidy_import` : tour d'horizon (faux Claude tente `git -c x=y log` → refus,
  rend deux suggestions) ; entretien la nuit (horloge suspendue) → mémoire rangée → « Annuler » → mémoire d'avant ;
  import d'une fixture Orca → bot et automatisation en pause.
- [ ] **Step 2 :** portes ; commit « J13e : bout en bout des routines ».

## Self-review

- **Couverture** : §5.20 → 2, 3, 4, 7 ; §5.21 → 5, 7 ; §5.22 → 6, 7 ; §5.16 mémoire → 4 ; §5.27 → 1 ; §5.30 → 8.
- **Types** : `Suggestion`, `MemoryChange`, `BotGroup`, `ImportPlan` (T1) repris par T2–T8 ; `shell_words` (T2) par
  J13i (triage, lecture seule).
- **Review Focus** : cinq lignes, tests nommés.
- **Proportion** : signatures et assertions.
