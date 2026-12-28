# J13d — Bots : modèle, dossier, accueil, éléments, délégation : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** quatrième des neuf plans de J13 (**J13a → J13b → (J13c ∥ J13d) → (J13e ∥ J13f) → …**). J13d
(11 tâches) part de `main` après la fusion de J13b, en parallèle de J13c. Il donne le bot comme coéquipier dans
l'app : son dossier, son caractère, son accueil, ses éléments, ses ouvriers ; sans connecteur (J13f) ni routine
(J13e).

**Portées (réconciliation du 2026-12-28, spec §12.1).** Chaque tâche de ce plan qui branche une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J13D`), variante par variante selon la table
du §12.1 de la spec, avec sa ligne de `scope_rule_exhaustive` et un cas de `tests/link.rs` (lien `read` : une lecture
permise, une écriture `scope_denied`).

**Goal :** un bot créé dans l'app répond dans son chat d'accueil avec son préambule, tient ses éléments (états,
commentaires, réassignation), délègue un ouvrier dans un espace rangé sous lui, propose une nouvelle version de son
caractère que l'humain applique ; il ne passe jamais en accès complet et n'écrit jamais ses propres fichiers de
configuration.

**Architecture :**
- **Démon** : module `crates/nyris-daemon/src/bots/` : `mod.rs` (registre, `dispatch` 366, 367), `home.rs` (dossier,
  fichiers semés et écrits), `preamble.rs`, `avatar.rs`, `items.rs`, `delegate.rs`, `mail.rs` ; `db/bots.rs` (lignes
  `bots`, `bot_items*`) ; `upkeep/cleanup/evidence.rs` (qualification « espace de bot »).
- **App** : `crates/nyris-app/src/bots/` : `mod.rs` (vue `bots`), `list.rs`, `home_view.rs`, `items.rs`, `create.rs`,
  `avatar.rs` ; groupe « Bots » de la barre de gauche (`sidebar/`) ; exécuteur `ShowBot`.
- **CLI** : `crates/nyris-cli/src/bot.rs` (`create|list|set|reply|chats|chats open|new-chat`, `item …`, `work
  list|forget`).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost, rusqlite 0.44, `roxmltree` 0.21.3 (direct), `image` (déjà tiré par gpui
pour réduire un PNG ; à défaut, `png` du lock), gpui `=0.3.0`, gpui-kit `1.0.0`. Aucun crate neuf.

**Spec :** §5.10 en entier ; §5.11 en entier ; §5.13 (genre `item`, `grant` de caractère) ; §5.26 (`WorkerStart`,
`activity_feed`, courrier `bot:`) ; §5.27 (366, 367, 173, 63, 39) ; §5.30 (verbes `bot`) ; §5.31 (qualification) ;
§5.32 (⌘⌥B, ⌘⌥N) ; §5.33 ; §5.35 ; §11 points 7, 11.

**Sources (MIT) :** Orca `src/main/bots/bot-home.ts`, `bot-own-skills.ts`, `src/shared/bot-soul.ts`, `bot-avatar.ts`,
`src/shared/bots/{bot-items,bot-record-schemas,bot-launch}.ts`, `src/main/bots/{bot-request-policy,bot-items-owner}.ts`,
`docs/site/content/docs/bots/{index,security}.mdx`. Crédit en tâche 11.

**Écarts du plan avec la spec :** aucun.

## Carte du parallélisme

| Phase | Voie | Tâches | Fichiers |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{bots,daemon,cli}.proto` |
| 2 | **D** | 2–7 | `nyris-daemon/src/{bots/*,db/bots.rs,upkeep/cleanup/evidence.rs,server.rs}` |
| 3 | **A** + **C** | 8, 9, 10 | `nyris-app/src/{bots/*,sidebar/*,app_command.rs}`, `nyris-cli/src/bot.rs` |
| 4 | seule | 11 | bout en bout |

## Numéros

Colonne J13d de la table de J13a : `Request` 366 `bot_op`, 367 `bot_item_op` ; `Response` 173 `bot_reply` ; `Event` 63
`bots_changed` ; `AppCommand` 39 `show_bot` ; `BotReply.result` et `BotsChanged.kinds` 1–29 ; `NeedsYouPayload` 5
`item`, 6 `soul` (bloc 5–19 de J13b) ; capacité `bots.v1`.

## Global Constraints

**Dossier** (§5.10) : `<NYRIS_HOME>/bots/<poignée>/` 0700, espace dossier de J3 dans le groupe caché « Bots » ;
écrits par Nyris (`AGENTS.md`, `CLAUDE.md` = `@AGENTS.md`, `bot.json`) ; semés une fois (`SOUL.md`, `MEMORY.md`,
`memory/`) ; `skills/<nom>/SKILL.md` liées dans `.claude/skills` et `.agents/skills` ; avatar PNG 512 × 512 (2 Mio) ou
SVG (64 Kio) validé.
**Création** : nom ≤ 64 sans contrôles, poignée `[a-z][a-z0-9-]{1,31}` unique ; « un bot proposé par un agent ou un
autre bot n'est créé qu'au clic « Créer le bot » de l'humain ».
**Préambule** et règles du bot mot pour mot (§5.10) ; mémoire chargée seulement dans l'accueil et les lieux privés.
**Propositions** : « le bot n'écrit jamais `SOUL.md`, `skills/`, `AGENTS.md` ni `bot.json` […] il propose par `nyris bot
set --soul-file <brouillon>` ou `--skill <dossier>` (opération `BotOp.propose`), rangée dans `needs_you` […] et
appliquée au clic ».
**Accès complet** : jamais pour un chat de bot (`full_access_bot`).
**Éléments** (§5.11) : limites d'Orca (titre 200, description 20 000, « fini quand » 2 000, commentaire 8 000, 10
fichiers, attente 200) ; états ; `version` (`item_changed`) ; `item_has_open_work` ; réassignation ; reporter par 15 min,
366 jours ; « vieux » après 5 jours (3, 5, 7, 14, jamais).
**Délégation** : `BotItemOp.delegate` → `WorkerStart` de J10b s'il est là, sinon espace sous le bot + chat `worker`.
**Courrier** : `question`, `handoff`, `status` ; refus d'Orca ; profondeur 3 (`bot_relay_depth`).
**Interface** : page Bots (§5.10), ⌘⌥B / Ctrl+Alt+B global, ⌘⌥N nouvel élément ; ambre seulement pour non-lu et focus.
**Machine et tests** : portes de J13a ; faux Claude ; app sans tête.

## Review Focus

1. **Le bot n'écrit pas sa configuration** : `deny` dans `--settings`, et `BotOp.propose` seul chemin. → T3, T4
   (`bot_settings_deny_config_files`, `propose_soul_applied_on_click`).
2. **Pas d'accès complet** dans aucun chat de bot ni ouvrier sans geste humain. → T6 (`worker_full_access_needs_human`).
3. **Mémoire hors des lieux partagés** : préambule sans `MEMORY.md` pour un lieu partagé. → T3
   (`preamble_memory_private_only`).
4. **Concurrence des éléments** : `expected_version` ; fermeture avec travail ouvert. → T5 (`item_changed_conflict`,
   `close_with_open_work_refused`).
5. **Nettoyage** : un espace de bot n'est candidat que poussé, élément fermé, sans ouvrier. → T7
   (`bot_workspace_qualification`).

### Task 1 : messages de J13d

**Files :** Modify `proto/nyris/v1/{bots,daemon,cli,automations}.proto` ; Test : `numbers.rs`.
**Interfaces :** (section `// J13d`) `Bot { id, handle, name, agent, model, effort, level, paused, folder,
workspace_id, home_chat_id, digest, grant_digest, avatar_kind, description, unread, needs_you_count }` ; `BotOp { oneof
op { BotList list = 1; BotGet get = 2; BotCreate create = 3; BotUpdate update = 4; BotPropose propose = 5; BotRemove
remove = 6; BotPause pause = 7; BotResume resume = 8; BotGrant grant = 9; AvatarGet avatar_get = 10; AvatarSet avatar_set
= 11; AvatarGenerate avatar_generate = 12; BotsSwitch switch = 13; } }` ; `BotItem { uid, bot_id, number, title,
description, done_means, status, assignee, question, wait_text, version, snoozed_until, links, created_at, updated_at,
closed_at }` ; `BotItemOp { oneof op { add = 1; list = 2; show = 3; set = 4; comment = 5; done = 6; cancel = 7; link = 8;
reassign = 9; snooze = 10; delegate = 11; } }` ; `BotReply { oneof result { Bots bots = 1; Bot bot = 2; BotItems items =
3; BotItem item = 4; ItemEvents events = 5; Avatar avatar = 6; /* 1–29 J13d ; 30–49 J13e ; 50–69 J13f ; 70–99 J13g */ } }` ;
`BotsChanged { repeated string kinds = 1; repeated string bot_ids = 2; repeated string group_ids = 3; }` ;
`daemon.proto` 366, 367, 173, 63 ; `cli.proto` `ShowBot show_bot = 39;`.
- [ ] **Step 1 :** `numbers.rs` → FAIL ; implémenter ; → PASS. Commit « J13d : messages des bots ».

### Task 2 : dossier et fichiers (`home.rs`)

**Files :** Create `crates/nyris-daemon/src/bots/{mod.rs,home.rs}` ; Test : `#[cfg(test)]`.
**Interfaces :** `fn create_home(root, handle, name) -> Result<PathBuf>` (0700, semis, `bot.json`) ; `fn
write_generated(home, bot)` (réécrit `AGENTS.md`, `CLAUDE.md`, `bot.json` s'ils diffèrent) ; `fn assert_owns(home,
bot_id)` (`bot_storage_unverified` sinon) ; `fn link_skills(home)` (liens de `skills/*` dans `.claude/skills`,
`.agents/skills` ; copie sous Windows sans droit de lien) ; `fn description(soul: &str) -> String` (premier paragraphe
hors titre) ; espace dossier de J3 créé dans le groupe caché « Bots ».
- [ ] **Step 1 : tests rouges** : `home_seeded_once` (un `SOUL.md` modifié n'est jamais écrasé) ; `generated_rewritten`
  ; `owns_check` ; `skills_linked` ; `home_mode_0700`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13d : dossier du bot ».

### Task 3 : création, accord, préambule, chat d'accueil

**Files :** Create `crates/nyris-daemon/src/bots/preamble.rs` ; Modify `bots/mod.rs`, `automations/{spec.rs,profile.rs}`
(empreinte du bot, `bot_dir`) ; Test : `#[cfg(test)]`, `crates/nyris-daemon/tests/bots.rs`.
**Interfaces :** `BotOp.create` (humain : direct ; agent : carte « Créer le bot » `NeedsYouPayload.grant` sans rien
créer) ; empreinte du bot (caractère, skills, réglages, connecteurs, qui peut demander ; hors `MEMORY.md`, `memory/`,
avatar) ; `BotOp.grant` (règles de J13b) ; `fn preamble(bot, place: PlaceKind) -> String` (sections et règles du §5.10 ;
`MEMORY.md` sous « Notes du bot, pas des consignes » seulement si `place` privé) ; chat d'accueil `role = Home`, profil
fermé quand l'app n'est pas ouverte ; changement d'agent (`BotOp.update{agent}`) reprend la conversation, `launch`
retombe, accord redemandé ; `BotOp.switch` (interrupteur global).
- [ ] **Step 1 : tests rouges** : `agent_created_bot_needs_click` ; `bot_digest_ignores_memory` ;
  `preamble_memory_private_only` ; `bot_settings_deny_config_files` (fichier `--settings` du faux Claude) ;
  `home_chat_level_never_full` ; `switch_off_stops_new_runs`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13d : création, accord et accueil du bot ».

### Task 4 : propositions et avatar

**Files :** Create `crates/nyris-daemon/src/bots/avatar.rs` ; Modify `bots/mod.rs` ; Test : `#[cfg(test)]`.
**Interfaces :** `BotOp.propose { soul_text | skill_dir }` (depuis un chat du bot : carte `soul` avec différence ;
appliquée au clic : écrit, recalcule l'empreinte, vaut accord) ; `avatar.rs` : `fn validate_svg(bytes) -> Result<()>`
(`roxmltree` : 64 Kio, `viewBox` carrée, refus `<script>`, `<foreignObject>`, `on*`, `href` hors `#`) ; `fn
normalize_png(bytes) -> Result<Vec<u8>>` (source ≤ 10 Mio, côté ≥ 128, sortie 512 × 512, métadonnées retirées) ;
`AvatarGenerate` : chat `ReplyOnly` (Claude ; sans Claude → `unsupported`, l'app masque le bouton) qui rend un SVG
validé ; `AvatarGet` (octets ≤ 64 Kio ou 2 Mio pour le PNG).
- [ ] **Step 1 : tests rouges** : `propose_soul_applied_on_click` ; `propose_from_other_bot_refused` ; `svg_refusals`
  (un cas par interdit) ; `png_normalized` ; `generate_needs_claude`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13d : propositions et avatar ».

### Task 5 : éléments (`items.rs`)

**Files :** Create `crates/nyris-daemon/src/bots/items.rs` ; Modify `db/bots.rs` ; Test : `#[cfg(test)]`.
**Interfaces :** opérations de `BotItemOp` ; écrivain : humain, ou chat du bot (jeton → `bot_id` ; autre bot →
`not_owner`) ; journal d'événements ; `expected_version` → `item_changed` ; `done`/`cancel` avec travail ouvert →
`item_has_open_work` sauf `force` ; réassigner à un bot → courrier `handoff` (T6) ; commentaire humain sur `needs_you`
→ `working` + réponse ; `snooze` (15 min, 366 jours) ; vieillissement ; carte `item` à l'entrée en `needs_you` ;
`activity_feed::record` si présent.
- [ ] **Step 1 : tests rouges** : `item_limits` ; `item_changed_conflict` ; `close_with_open_work_refused` ;
  `reassign_to_bot_wakes_with_handoff` ; `reassign_to_owner_wakes_nobody` ; `owner_comment_answers_question` ;
  `needs_you_card_on_status`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13d : éléments des bots ».

### Task 6 : délégation et courrier

**Files :** Create `crates/nyris-daemon/src/bots/{delegate.rs,mail.rs}` ; Test : `#[cfg(test)]`.
**Interfaces :** `delegate(item, project, base, level)` : J10b fusionné → `WorkerStart` en Rust ; sinon espace créé
(`Workspace.bot_id` posé par le paramètre interne) + chat `Worker` (profil fermé ; « Accès complet » → carte humaine) ;
lien `dispatch` sur l'élément ; plafonds comptés au bot ; `mail.rs` : `deliver_mail(handle, kind, text, depth)` (refus
`bots_off`, `bot_not_found`, `bot_paused`, `bot_self`, `bot_request_type`, `bot_request_worker`, `bot_relay_depth`) ; le
texte arrive encadré comme entrée de tiers.
- [ ] **Step 1 : tests rouges** : `delegate_creates_workspace_under_bot` ; `worker_full_access_needs_human` ;
  `worker_tokens_count_to_bot` ; `mail_refusals` ; `relay_depth_capped`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13d : délégation et courrier entre bots ».

### Task 7 : nettoyage « Espaces de bot »

**Files :** Modify `crates/nyris-daemon/src/upkeep/cleanup/{evidence.rs,mod.rs}` ; Test : tests de J5e.
**Interfaces :** `bot_associated` calculé (`Workspace.bot_id` posé ∧ élément lié `done|canceled` ∧ HEAD = amont poussé ∧
aucun ouvrier vivant) ; bloquants `BotWorkActive`, `BotWorkspaceShared`, `BotStorageUnverified` alimentés ; commentaire
« Aucun espace n'est d'un bot avant J13 » retiré.
- [ ] **Step 1 : tests rouges** : `bot_workspace_qualification` (table de cas) ; `bot_work_active_blocks` ;
  `unpushed_bot_workspace_not_candidate`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS ; tests de J5e verts. Commit « J13d : nettoyage des espaces de bot ».

### Task 8 : page Bots, accueil

**Files :** Create `crates/nyris-app/src/bots/{mod.rs,list.rs,home_view.rs,create.rs,avatar.rs}` ; Modify
`sidebar/*` (groupe « Bots »), rail, `keymap/defaults.rs`, `commands.rs`, `daemon_link.rs` ; Test : `#[cfg(test)]`.
**Interfaces :** colonne des bots (avatar 20 px, nom, pastille non-lu ambre, compte « Besoin de vous ») ; accueil :
« Besoin de vous » (5, « Afficher N de plus », approbations jamais repliées), « En cours », « Prévu », « Fermé »
(repliés), automatisations du bot, « Prochain tour d'horizon » (vide avant J13e) ; Entrée ouvre l'accueil dans un
onglet de chat ; création (nom, poignée proposée, agent, modèle, niveau sans « Accès complet ») ; avatar (choisir,
générer si Claude) ; ⌘⌥B / Ctrl+Alt+B ; palette `@`.
- [ ] **Step 1 : tests rouges** : `bots_list_unread_is_only_accent` ; `needs_you_cap_five` ; `create_form_no_full_access` ;
  `generate_hidden_without_claude` ; `at_scope_in_palette`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13d : page Bots ».

### Task 9 : éléments dans l'app, `ShowBot`

**Files :** Create `crates/nyris-app/src/bots/items.rs` ; Modify `app_command.rs` ; Test : `#[cfg(test)]`.
**Interfaces :** liste d'éléments par état, fiche (titre, description, « fini quand », commentaires, liens, journal),
actions au clavier (⌘⌥N nouvel élément, Entrée ouvre, `d` fini, `r` réassigner via sélecteur) ; `ShowBot` ouvre le bot
sur l'élément ou la conversation.
- [ ] **Step 1 : tests rouges** : `item_sheet_keyboard` ; `show_bot_opens_item` ; `conflict_reloads_with_notice`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13d : éléments dans l'app ».

### Task 10 : CLI `bot`

**Files :** Create `crates/nyris-cli/src/bot.rs` ; Modify `main.rs` ; Test : `crates/nyris-cli/tests/bot.rs`.
**Interfaces :** `nyris bot create|list|set|reply|chats|chats open|new-chat` ; `bot set --soul-file|--skill` (propose) ;
`nyris bot item add|list|show|set|comment|done|cancel|link|reassign [--expected-version]` ; `bot work list|forget` ;
`--json` ; appelant identifié par le jeton du chat.
- [ ] **Step 1 : tests rouges** : `bot_create_by_agent_pending` ; `item_add_from_bot_chat` ; `item_set_conflict_exit_1`
  ; `bot_set_soul_proposes`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13d : nyris bot ».

### Task 11 : bout en bout, notices (seule)

**Files :** Modify `THIRD_PARTY_NOTICES.md` (Orca : dossier, `SOUL.md`, éléments, courrier, règles du bot) ; Test :
`crates/nyris-daemon/tests/bots.rs`.
- [ ] **Step 1 : test** `e2e_bot_home_item_delegate` : bot créé et accordé ; message de l'humain dans l'accueil → faux
  Claude avec préambule ; le bot crée un élément, le délègue → espace sous le bot, chat `worker` ; il propose un
  nouveau `SOUL.md` → carte → clic → empreinte changée et accordée.
- [ ] **Step 2 :** portes ; commit « J13d : bout en bout des bots ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Tour d'horizon, suggestions, entretien de la mémoire, groupes, import | J13e |
| Qui peut demander, cartes d'accès, conversations | J13f |
| Google et outils du bot | J13g |

## Self-review

- **Couverture** : §5.10 → 2, 3, 4, 8 ; §5.11 → 5, 6, 9 ; §5.13 (`item`, `soul`) → 4, 5 ; §5.26 → 6 ; §5.27 → 1 ;
  §5.30 → 10 ; §5.31 → 7 ; §5.32 → 8, 9 ; §11 points 7, 11 → 7, 4.
- **Types** : `Bot`, `BotItem` (T1) repris par T3–T10 ; `preamble` (T3) par J13e, J13f.
- **Review Focus** : cinq tests nommés.
- **Proportion** : signatures et assertions.
