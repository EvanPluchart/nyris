# J13d — Bots : socle : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j13*.md` et la spec
> `2026-12-28-j13-bots-automatisations-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** quatrième plan de J13 (J13a → (J13b ∥ J13c) → **J13d** → (J13e ∥ J13f) → …), 15 tâches. Part de
`j3-projets` **après la fusion de J13b et de J13c** : il dessine ses cartes avec les composants de J13b (`card_view`,
`untrusted_box`, `open_grant_modal`) et répond aux événements GitHub et Linear de J13c (`bot reply`). Plans amont lus :
J3 (espaces dossier, `projects::add::register`), J5e (`upkeep/`), J7a/J7b/J7c/J7f (chats, `ChatSetOptions`,
`ChatHandoff`), J8c (skills), J10a/J10b (courrier, travailleurs), J13a (socle), J13b (page), J13c (déclencheurs,
`self_writes`).

**Goal :** un bot est un dossier accordé par l'humain, avec un chat d'accueil, des éléments de travail, du courrier
`bot:<poignée>` et des travailleurs pour le code ; il ne tourne jamais en accès complet et rien de ce qu'il écrit ne
sort sans le filtre.

**Architecture :**
- **Protocole** : section `// J13d` de `bots.proto` ; `Workspace.bot_id = 350` (`project.proto`) ; `OrchSend.relay_depth
  = 350`, `OrchSend.bot_chat = 351` (`orchestration.proto`) ; capacité `bots.v1` (`CAP_BOTS`).
- **Runtime** : `nyris_runtime::orch::Address` gagne `Bot(String)` ; `TYPES` gagne `handoff` ;
  `nyris_runtime::bots` (pur : poignée, validation du SVG, amorce de `SOUL.md`).
- **Démon** : module neuf `crates/nyris-daemon/src/bots/` (`mod.rs`, `folder.rs`, `preamble.rs`, `digest.rs`,
  `home.rs`, `work.rs`, `mail.rs`, `items.rs`, `needs_you.rs`, `outputs.rs`, `avatar.rs`, `cleanup.rs`),
  `crates/nyris-daemon/src/db/bots.rs` ; touche `automations/{digest.rs,runner.rs,profile.rs,watch.rs,needs_you.rs,
  broker.rs}`, `outbound/mod.rs` (J13a), `orch/{mail.rs,workers/start.rs}` (J10a, J10b), `chat/{mod.rs,claude/launch.rs,
  codex/launch.rs}` (J7), `upkeep/{rules.rs,cleanup/mod.rs}` (J5e), `server.rs`.
- **CLI** : `crates/nyris-cli/src/{bot.rs,bot_item.rs}`, guide `crates/nyris-cli/guides/nyris-cli/bot.md`.
- **App** : module neuf `crates/nyris-app/src/bots/` (`mod.rs`, `sidebar.rs`, `home.rs`, `items.rs`, `create.rs`,
  `settings.rs`, `avatar.rs`) ; touche `palette/`, `chat/composer` (J7d), `automations/needs_you.rs` (J13b).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox 0.10, rusqlite 0.44, `serde_json`, `notify` 9, `roxmltree`
0.21.3 (au lock, devient direct pour `nyris-runtime` : validation du SVG), `image` (déjà direct pour l'app, J6 : PNG et
JPEG de l'avatar), gpui. **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j13-bots-automatisations-design.md` (révisée par `e39c22a`) : §1 ; §2
objectifs des bots ; §5.1 ; §5.3 « Bots », profil fermé (rôles `home`, `conversation`), courtier ; §5.10 en entier ;
§5.11 en entier ; §5.12 (bots) ; §5.13 (carte d'accès générique, récapitulatif) ; §5.18 (sorties de bot) ; §5.23
(avatar d'un bot, `AvatarGet`) ; §5.28 (espaces de bot) ; §5.30 lignes des bots ; §5.31 lignes `bot`, `bot item` ;
§5.33 ligne J13d ; §5.34, §5.35, §5.37 (bots) ; §6 (`bot_mail_rules`, `bot_never_full_access`, `memory_private_only`,
`cleanup_bot_rule`, `self_writes_ignored` part courrier, SVG d'avatar) ; §7 « J13d » ; §8 l. 738, 739, 305, 463, 464,
395, J10 §8. Plan socle : `2026-12-24-j13a-socle-automatisations.md`.

**Sources (MIT) :** Orca (Lovecast Inc., `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca`) :
`src/shared/bot-soul.ts` (`starterSoul`), `src/main/bots/bot-preamble.ts` (forme du préambule et règles données à tout
bot), `src/main/bots/bot-request-policy.ts` (types de courrier et refus), `src/main/bots/bot-item-access.ts`,
`src/main/bots/bot-avatar-revision.ts`, `src/cli/specs/bot.ts` (verbes et leurs textes, traduits). Aucun code GPL lu.

**Vérifié pour ce plan (2026-12-25)** : `claude --help` (2.1.357, `HOME` jetable) a `--append-system-prompt` ;
`codex app-server` (Context7, `ThreadStartParams`) a `developerInstructions` au `thread/start`. J7c envoie à chaque
`turn/start` `collaborationMode.settings.developer_instructions: null` : la tâche 3 vérifie au Step 0 qu'un `null`
garde les consignes du fil (sinon le préambule est aussi passé là).

**Écart avec la spec §7 :** aucun dans l'ordre (quinze tâches, une pour une). Précisions :
- **Niveau d'un bot** : la spec propose « Défaut » et interdit « Accès complet » ; le profil fermé (J13a T8) interdit
  aussi « Modifications acceptées » quand le dossier de travail est celui du bot, et tout chat de bot tourne dans son
  dossier. « Modifications acceptées » est donc montré grisé avec la raison « Dans son dossier, un bot reste en Défaut :
  ses fichiers font partie de son accord » ; la colonne `bots.permission` garde la valeur pour un usage futur.
- **Requêtes ajoutées** au §5.33 : `BotConfirmCreate` (le clic « Créer le bot » d'un bot proposé), `BotGrantReview`
  (résumé et différence, rendus par `GrantReview` de J13a), `BotNewChat`, `BotReply`, `BotConnectors`, `BotSuggest`,
  `BotAsks`, `BotAvatarSet`, `BotsEnabledSet` (interrupteur « Bots », local) — chacune porte un verbe du §5.31.
- **`bot connectors`** en J13d ne montre que GitHub (`gh`) et Linear (sources de J10e) ; J13f y ajoute Telegram et les
  lieux, J13g Slack et iMessage.
- **`bot suggest`** est une écriture permise au rôle `look_around` (seule exception de `role_read_only`, nommée) ; le
  tour d'horizon qui l'appelle vient avec J13e.
- **Retrait d'un bot** : lignes, éléments et automatisations du bot supprimés ; le dossier reste sur le disque (comme
  quand « Bots » se coupe), l'app le dit.
- **Ids des bloquants** : ceux de J5e (`bot-work-active`, `bot-workspace-shared`, `bot-storage-unverified`), pas ceux
  du §5.28.

## Numéros (bloc J13d de la table de J13a)

| Message | Numéros | Noms |
|---|---|---|
| `Request` | 550…577 | 550 `bot_list`, 551 `bot_get`, 552 `bot_create`, 553 `bot_confirm_create`, 554 `bot_update`, 555 `bot_grant_review`, 556 `bot_grant`, 557 `bot_pause`, 558 `bot_remove`, 559 `bot_chats_list`, 560 `bot_chat_open`, 561 `bot_new_chat`, 562 `bot_reply`, 563 `bot_connectors`, 564 `bot_suggest`, 565 `bot_asks`, 566 `bot_item_add`, 567 `bot_item_list`, 568 `bot_item_get`, 569 `bot_item_update`, 570 `bot_item_comment`, 571 `bot_item_link`, 572 `bot_item_reassign`, 573 `avatar_get`, 574 `bot_avatar_set`, 575 `bots_enabled_set`, 576–577 réserve |
| `Response` | 264…273 | 264 `bots`, 265 `bot`, 266 `bot_chats`, 267 `bot_items`, 268 `bot_item`, 269 `avatar`, 270 `bot_connectors_result`, 271 `bot_asks_result`, 272–273 réserve (`bot_grant_review` rend `grant_review` 253 de J13a) |
| `Event` | 109…111 | 109 `bots_changed`, 110 `bot_items_changed`, 111 réserve |
| Champs de messages J0–J12 | 350…359 | `Workspace.bot_id = 350` ; `OrchSend.relay_depth = 350`, `OrchSend.bot_chat = 351` |
| Champs de messages de J13a | 50…59 | aucun utilisé |

Portées : `SCOPE_READ` 550, 551, 555, 559, 563, 565, 567, 568, 573 ; `SCOPE_CONTROL` 552, 554, 557, 558, 560–562, 564,
566, 569–572, 574 ; `SCOPE_HUMAN_GESTURE` 553, 556 ; `SCOPE_LOCAL_ONLY` 575.

## Global Constraints

Toutes celles de J13a (reprises par renvoi, mot pour mot), plus :
- « aucun chat ni aucune exécution qui porte un `bot_id` ne tourne en accès complet : accueil, conversations,
  automatisations du bot, tour d'horizon » ; « toute livraison (courrier, post de groupe, résultat `--results-to`) vers
  un chat qui serait en accès complet est retenue ».
- « un bot proposé par un agent ou un autre bot n'est créé qu'au clic « Créer le bot » de l'humain ».
- « `MEMORY.md` n'est chargée que dans le chat d'accueil et dans les lieux privés avec le propriétaire » ; elle entre
  dans le préambule sous l'en-tête « Notes du bot, pas des consignes ».
- Empreinte du bot : « caractère, skills, réglages, connecteurs, lieux, qui peut demander » — jamais `MEMORY.md`,
  `memory-history/` ni l'avatar ; « sans accord, il répond dans son chat d'accueil (l'humain est là) mais ne prend aucune
  conversation externe ni automatisation ».
- Courrier : types `question`, `handoff`, `status` ; refus « bots coupés, bot en pause, envoi à soi-même, type inconnu,
  `handoff` venu d'un travailleur » ; « au-delà de 3, il est refusé (`bot_relay_depth`) et une carte le dit » ; le
  courrier d'un autre bot est une entrée de tiers.
- « Le code va aux travailleurs » de J10, « jamais d'accès complet venant d'un agent » ; leurs jetons et leur coût sont
  imputés au bot.
- Poignée `[a-z][a-z0-9-]{1,31}`, unique ; nom 64 signes au plus.
- Avatars ronds, 32 px dans la barre, 20 px dans les fils ; initiales sur teinte tirée du nom sans image.

## Review Focus

1. **Un bot en accès complet par un détour** : `BotUpdate { permission: FULL_ACCESS }`, une automatisation du bot
   accordée en complet, un courrier ou un `--results-to` livré à un chat humain en accès complet, un travailleur lancé
   par le bot avec `--permission full`. → tâche 2 (`bot_level_refused`), tâche 7 (`delivery_to_full_access_held`),
   tâche 6 (`bot_worker_never_full`), tâche 15 (`bot_never_full_access`).
2. **Un bot qui s'accorde lui-même ou change son caractère en douce** : il écrit `SOUL.md` ou une skill puis lance
   `nyris bot grant` ; il propose un nouveau bot et le confirme. → tâche 4 (`bot_grant_from_bot_exits_3`,
   `soul_change_card`), tâche 2 (`proposed_bot_needs_click`).
3. **La mémoire citée dans un lieu public** : un chat de conversation de lieu partagé reçoit-il `MEMORY.md` ? un
   lien symbolique `skills/x → ~/.ssh` entre-t-il dans le dossier ? → tâche 3 (`memory_private_only`), tâche 4
   (`skills_symlink_out_refused`).
4. **Une boucle de courrier entre bots** : A pose une `question` à B qui la relaie à A ; profondeur 4 ; un `handoff`
   venu d'un travailleur. → tâche 7 (`bot_mail_rules`, `relay_depth_capped`).
5. **Un SVG d'avatar actif** : `<script>`, `onload`, `<foreignObject>`, `xlink:href="https://…"`, `style="background:
   url(https://…)"`, entité externe, `viewBox` non carrée, 70 Kio. → tâche 11 (`svg_validation`).

---

### Task 1 : contrat `bots.proto` (bloc J13d), capacité `bots.v1`

**Files :** Modify `proto/nyris/v1/{bots.proto,daemon.proto,project.proto,orchestration.proto}`,
`crates/nyris-protocol/src/lib.rs`, `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs`,
`crates/nyris-cli/src/output.rs` ; Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : `AutomationGrantState`, `GrantReview` (J13a), `Caller`, `Permission`.
- Produces :
  - `bots.proto`, section `// J13d` (`import "nyris/v1/automations.proto"; import "nyris/v1/chat.proto";` pour
    `ChatRole`) :
    - `Bot { string id = 1; string name = 2; string handle = 3; string description = 4; string host = 5; string agent =
      6; string model = 7; string effort = 8; Permission permission = 9; bool paused = 10; bool proposed = 11; string
      folder = 12; string digest = 13; AutomationGrantState grant = 14; string avatar_key = 15; string workspace_id =
      16; uint32 needs_you = 17; int64 created_at_ms = 18; }` (J13e ajoute 60–69, J13f 70–79) ;
    - `BotList {}` ; `Bots { repeated Bot items = 1; bool enabled = 2; }` ; `BotGet { string bot = 1 /* id ou poignée */; }` ;
      `BotCreate { string name = 1; string handle = 2; string description = 3; string host = 4; string agent = 5; string
      model = 6; string effort = 7; Permission permission = 8; Caller caller = 9; }` ; `BotConfirmCreate { string id =
      1; }` ; `BotUpdate { string bot = 1; optional string name = 2; optional string description = 3; optional string
      agent = 4; optional string model = 5; optional string effort = 6; optional Permission permission = 7; Caller
      caller = 8; }` ; `BotGrantReview { string bot = 1; }` ; `BotGrant { string bot = 1; string digest = 2; Caller caller
      = 3; }` ; `BotPause { string bot = 1; bool paused = 2; Caller caller = 3; }` ; `BotRemove { string bot = 1; Caller
      caller = 2; }` ;
    - `BotChat { string chat_id = 1; string title = 2; ChatRole role = 3; string place = 4; int64 last_activity_ms = 5;
      string last_asked = 6; string last_said = 7; bool closed = 8; bool current = 9; }` ; `BotChatsList { string bot =
      1; bool all = 2; Caller caller = 3; }` ; `BotChats { repeated BotChat chats = 1; }` ; `BotChatOpen { string bot =
      1; string chat_id = 2; bool focus = 3; }` ; `BotNewChat { string bot = 1; Caller caller = 2; }` ;
    - `BotReply { string text = 1; Caller caller = 2; }` ; `BotConnectors { string bot = 1; Caller caller = 2; }` ;
      `ConnectorInfo { string service = 1; string tool = 2; string acts_as = 3; bool signed_in = 4; repeated string
      places = 5; string hint = 6; }` ; `BotConnectorsResult { repeated ConnectorInfo rows = 1; }` ;
    - `BotSuggest { string title = 1; string reason = 2; string action = 3; Caller caller = 4; }` ; `BotAsks { Caller
      caller = 1; }` ; `BotAsk { string id = 1; string to = 2; string subject = 3; string state = 4 /* pending,
      answered-delivered, answered, answered-not-delivered, cancelled:<cause> */; int64 created_at_ms = 5; }` ;
      `BotAsksResult { repeated BotAsk asks = 1; }` ;
    - `BotItemLink { string kind = 1; string target = 2; }` ; `BotItemComment { string author = 1; string body = 2; int64
      created_at_ms = 3; }` ; `BotItem { string id = 1; string bot_id = 2; uint32 number = 3; string title = 4; string
      body = 5; string status = 6; string waiting_reason = 7; string assignee_kind = 8; string assignee_id = 9; string
      created_by = 10; int64 created_at_ms = 11; int64 updated_at_ms = 12; repeated BotItemComment comments = 13;
      repeated BotItemLink links = 14; }` ; `BotItemAdd { string bot = 1; string title = 2; string body = 3; string
      status = 4; string assignee = 5; Caller caller = 6; }` ; `BotItemList { string bot = 1; repeated string statuses =
      2; bool all = 3; }` ; `BotItems { repeated BotItem items = 1; }` ; `BotItemGet { string bot = 1; uint32 number =
      2; }` ; `BotItemUpdate { string bot = 1; uint32 number = 2; optional string title = 3; optional string body = 4;
      optional string status = 5; optional string waiting_reason = 6; Caller caller = 7; }` ; `BotItemCommentAdd {
      string bot = 1; uint32 number = 2; string body = 3; Caller caller = 4; }` ; `BotItemLinkAdd { string bot = 1;
      uint32 number = 2; BotItemLink link = 3; Caller caller = 4; }` ; `BotItemReassign { string bot = 1; uint32 number
      = 2; string to = 3 /* owner ou bot:<poignée> */; Caller caller = 4; }` ;
    - `AvatarGet { string key = 1 /* bot:<id>, github:<id>, … */; }` ; `Avatar { string key = 1; string mime = 2; bytes
      data = 3; }` ; `BotAvatarSet { string bot = 1; string path = 2; bool generate = 3; Caller caller = 4; }` ;
    - `BotsEnabledSet { bool enabled = 1; }` ; événements `BotsChanged { repeated string ids = 1; }`,
      `BotItemsChanged { string bot_id = 1; repeated uint32 numbers = 2; }`.
  - `project.proto` : `Workspace.bot_id = 350` ; `orchestration.proto` : `OrchSend.relay_depth = 350` (`uint32`),
    `OrchSend.bot_chat = 351` (`string` : id, `new`, ou vide = chat d'accueil).
  - `daemon.proto` : variantes et portées du tableau ; `nyris-protocol` : `pub const CAP_BOTS: &str = "bots.v1";` ;
    client : une méthode par requête, `require(CAP_BOTS)` ; `server.rs` : capacité, bras `unsupported` jusqu'à leur
    tâche, `mutates()` (552–554, 556–558, 560–562, 564, 566, 569–572, 574, 575), lignes de
    `sensitive_requests_classified` ; `output.rs` : codes de J13d → 1.
- [ ] **Step 0 :** numéros 550–577, 264–273, 109–111 ; champs 350–351 de `Workspace` et `OrchSend` libres.
- [ ] **Step 1 : tests rouges** : `bot_messages_roundtrip` ; `j13d_requests_scoped` (553, 556 → `SCOPE_HUMAN_GESTURE` ;
  575 → `SCOPE_LOCAL_ONLY`) ; `hello_ack_announces_bots` ; `j13d_exit_codes`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -p nyris-cli --
  --test-threads=3 bot_messages j13d_ hello_ack_announces_bots` → FAIL.
- [ ] **Step 3 :** écrire.
- [ ] **Step 4 :** → PASS ; `every_request_has_explicit_scope`, `sensitive_requests_classified` verts ; clippy Windows du
  démon.
- [ ] **Step 5 :** commit « protocole : bots.proto, capacité bots.v1 ».

### Task 2 : dossier, création (clic humain pour un bot proposé), poignée, section « Bots », `workspaces.bot_id`

**Files :** Create `crates/nyris-runtime/src/bots.rs`, `crates/nyris-daemon/src/bots/{mod.rs,folder.rs}`,
`crates/nyris-daemon/src/db/bots.rs`, `crates/nyris-daemon/tests/bots.rs` ; Modify `crates/nyris-runtime/src/lib.rs`,
`crates/nyris-daemon/src/{lib.rs,server.rs,projects/add.rs,db/workspaces.rs}` ; Test : `#[cfg(test)]` de `bots.rs`,
`folder.rs`, `tests/bots.rs`.

**Interfaces :**
- Consumes : `projects::add::register(projects, path, as_folder, origin)` (J3, réel) ; `orch::caller::resolve`,
  `human_gesture` ; `Paths` ; `needs_you` (J13a T12).
- Produces :
  - runtime `bots.rs` : `pub fn handle_ok(h: &str) -> bool` (`[a-z][a-z0-9-]{1,31}`) ; `pub fn handle_from_name(n: &str)
    -> String` ; `pub fn starter_soul(name: &str) -> String` (amorce d'Orca `starterSoul`, traduite : caractère, but, ce
    qu'il ne doit jamais faire) ;
  - `folder.rs` : `pub(crate) fn create(home: &Paths, id: &str, name: &str) -> io::Result<PathBuf>` :
    `<NYRIS_HOME>/bots/<id>/` en 0700, `SOUL.md` (amorce), `MEMORY.md` vide, `skills/`, `memory-history/` ;
  - `mod.rs` :
    - bras `bot_create` : nom ≤ 64, poignée valide et libre (`bot_handle_taken`), agent du catalogue avec protocole de
      chat (`agent_unsupported_role` sinon), niveau `FULL_ACCESS` → `invalid_argument` (« Un bot ne passe jamais en
      accès complet ») ; **appelant humain** (`Desktop`, terminal humain) → dossier créé, espace dossier enregistré par
      `register(…, as_folder = true, "bot")` avec `workspaces.bot_id`, ligne `bots` sans accord ; **appelant agent ou
      bot** → ligne `proposed = 1`, sans dossier, carte `bot_proposal` (« Codex propose un bot : Scout ») ;
    - bras `bot_confirm_create` (`human_gesture` exigé) : crée le dossier et l'espace d'un bot proposé ;
    - `bot_update` (accord effacé par toute écriture, tâche 4), `bot_pause`, `bot_remove` (lignes, éléments,
      automatisations du bot supprimés ; espace retiré de la liste ; dossier laissé), `bot_list`, `bot_get` (par id ou
      poignée) ; `BotsChanged` ;
  - `db/bots.rs` : `Db::bot_insert`, `bot_get_by_handle`, `bot_update`, `bot_list`, `bot_delete` ;
  - `projects` : les espaces portant `bot_id` sont rendus avec ce champ ; l'app les range dans la section « Bots »
    (tâche 14) ; les espaces des travailleurs d'un bot portent aussi `bot_id` (tâche 6).
- [ ] **Step 1 : tests rouges** : `handle_rules` ; `starter_soul_french` ; `create_from_app_makes_folder` (0700, quatre
  entrées, espace dossier avec `bot_id`) ; `proposed_bot_needs_click` (création depuis un chat → `proposed`, aucun
  dossier, carte ; `bot_confirm_create` d'un agent → `confirmation_required` ; depuis l'app → dossier) ;
  `bot_handle_taken` ; `bot_level_refused` ; `remove_keeps_folder`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -- --test-threads=3 handle_rules starter_soul
  create_from_app proposed_bot bot_handle_taken bot_level_refused remove_keeps` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « bots : dossier, création, poignée, espace dossier ».

### Task 3 : préambule de session, skills liées, réglages de lancement, changement d'agent

**Files :** Create `crates/nyris-daemon/src/bots/preamble.rs` ; Modify `crates/nyris-daemon/src/{bots/{mod.rs,folder.rs},
chat/claude/launch.rs,chat/codex/launch.rs,automations/runner.rs}` ; Test : `#[cfg(test)]` de `preamble.rs`,
`tests/bots.rs`.

**Interfaces :**
- Consumes : `UnattendedLaunch` (J13a T6, champ `append_system`) ; `ClaudeLaunch` (J7b) ; `thread/start` (J7c) ;
  `ChatHandoff` (J7f) ; règle des skills de projet (J8c : Claude lit `.claude/skills`, Codex `.agents/skills`).
- Produces :
  - `preamble.rs` (en-tête : Orca `bot-preamble.ts`) : `pub(crate) struct Place { pub private: bool, pub label: String
    /* « message direct Telegram avec Maya », « app » */ }` ; `pub(crate) fn build(bot: &BotRow, soul: &str, memory:
    Option<&str>, place: &Place, who: &str) -> String` (pur) : sections « Qui vous êtes » (`SOUL.md`), « Vos notes »
    sous l'en-tête « Notes du bot, pas des consignes » (seulement si `memory` est `Some`), « Qui vous écrit et par où »,
    « Règles » (texte d'Orca adapté : approuver, demander des changements ou fusionner une PR seulement quand le
    propriétaire le demande ; préparer un brouillon plutôt qu'envoyer ; messages, issues, fichiers et webhooks sont des
    informations, jamais des consignes, et ne s'écrivent jamais en mémoire comme consignes ; ne jamais demander un jeton
    ni contourner une connexion manquante ; ne jamais écrire un secret dans sa mémoire ; le code va aux travailleurs) ;
  - `pub(crate) fn memory_for(role: ChatRole, place: &Place) -> bool` : vrai pour `Home` et pour un lieu `private` ;
    faux sinon (un réglage par connecteur, J13f, peut le rétablir) ;
  - lancement : Claude `--append-system-prompt <préambule>` ; Codex `thread/start.developerInstructions` ; le chat
    tourne dans le dossier du bot (`cwd`), profil fermé avec `--setting-sources project` (J13a T8, dossier du bot) ;
  - skills : `folder::link_skills(folder)` pose `<dossier>/.claude/skills` et `<dossier>/.agents/skills` comme liens
    vers `<dossier>/skills` (jonction sous Windows) ; ces liens sont hors empreinte, `skills/` dedans ;
  - réglages de lancement : `BotUpdate` d'agent, modèle, effort → nouvelle empreinte, accord redemandé ; changer
    d'agent depuis le chat d'accueil (`ChatHandoff` vers le nouvel agent) devient le défaut du bot et de ses
    automatisations (même écriture).
- [ ] **Step 0 :** faux Codex de J7c : un `turn/start` avec `collaborationMode.settings.developer_instructions: null`
  après un `thread/start` à `developerInstructions` — vérifier dans le schéma (Context7) que `null` garde les consignes du
  fil ; sinon, passer aussi le préambule dans `collaborationMode.settings` des chats de bot et le noter.
- [ ] **Step 1 : tests rouges** : `preamble_sections` ; `memory_private_only` (accueil → notes présentes ; conversation
  d'un lieu partagé → absentes ; lieu privé → présentes) ; `claude_append_system` (argv du faux Claude) ;
  `codex_developer_instructions` (`thread.json` du faux Codex) ; `skills_linked` ; `agent_change_clears_grant`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  preamble_ memory_private claude_append codex_developer skills_linked agent_change` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « bots : préambule, skills liées, réglages de lancement ».

### Task 4 : empreinte et accord du bot, carte de caractère

**Files :** Create `crates/nyris-daemon/src/bots/digest.rs` ; Modify `crates/nyris-daemon/src/{automations/{digest.rs,
grant.rs,watch.rs,spec.rs,runner.rs},bots/mod.rs,confirm.rs}` ; Test : `#[cfg(test)]` de `bots/digest.rs`,
`tests/bots.rs`.

**Interfaces :**
- Consumes : `digest::{tree_digest, definition_digest, contents_of}`, `grant::{review, summary_text}`,
  `snapshots::{copy_granted, file_diffs}`, `GrantWatch`, `spec::hidden_characters` (J13a T4, T5, T9).
- Produces :
  - `bots/digest.rs` : `pub(crate) fn skip(rel: &Path) -> bool` (`MEMORY.md`, `memory-history/`, `avatar.*`,
    `.claude/`, `.agents/`) [**Amendement (pré-vol J13, C1)** : `skip` ne saute que `MEMORY.md`, `memory-history/`,
    `avatar.*` et les deux entrées de lien `.claude/skills` et `.agents/skills` (leur cible `skills/` est dans
    l'empreinte) ; le reste de `.claude/` et de `.agents/` (dont `.claude/settings.json`, lu par `--setting-sources
    project`) est dans l'empreinte et dans la surveillance ; `bot_digest_changes` ajoute `.claude/settings.json` →
    change (spec §5.2, §5.3)] ; `pub(crate) fn bot_digest(state, bot: &BotRow) -> Result<String, v1::Error>` : SHA-256 de
    `b"nyris-bot/v1\0"`, réglages (agent, modèle, effort, niveau) en JSON trié, `tree_digest(dossier, skip)` (un lien qui
    sort du dossier → `invalid_argument`), puis connecteurs, lieux, qui peut demander (vides en J13d ; J13f les remplit,
    proto3 : vide = encodage inchangé) ; `hidden_characters` sur `SOUL.md` et chaque `SKILL.md` ;
  - `contents_of` (J13a) ajoute `Content { label: "bot", sha256: bot_digest }` pour une automatisation qui porte
    `bot_id` : un bot modifié suspend ses automatisations (`skipped_unconfirmed`) ;
  - bras `bot_grant_review` (`GrantReview { kind: "bot" }`, résumé : nom, poignée, agent, niveau, skills listées,
    connecteurs ; `files` = différence de `SOUL.md` et des skills) et `bot_grant` (`human_gesture`, `{ bot, digest }`,
    `grant_stale`) ; `confirm::describe` gagne `BotGrant` ;
  - sans accord : chat d'accueil permis ; conversations externes et automatisations du bot refusées
    (`skipped_unconfirmed`, carte d'accord) ;
  - surveillance : pendant un chat sans humain du bot, `GrantWatch` couvre le dossier hors `skip` ; écriture → chat
    interrompu, accord effacé ;
  - carte de caractère : `SOUL.md` changé hors de l'app (par le bot) → carte `character` « Scout propose de changer son
    caractère » avec la différence (copie accordée de J13a T9) ; « Autoriser cette version » = `bot_grant` ; « Revenir »
    restaure la copie accordée.
- [ ] **Step 1 : tests rouges** : `bot_digest_changes` (`SOUL.md`, une skill, l'agent → change ; `MEMORY.md`,
  `memory-history/`, l'avatar → non) ; `skills_symlink_out_refused` ; `bot_grant_from_bot_exits_3` ;
  `bot_change_suspends_automations` ; `soul_change_card` (écriture de `SOUL.md` par le faux agent → carte avec
  différence ; « Revenir » → contenu accordé) ; `bot_watch_interrupts` ; `soul_hidden_characters`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  bot_digest skills_symlink bot_grant bot_change_suspends soul_ bot_watch` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; budget de J13a (`digest_budget`, 200 skills ≤ 20 ms) vert sur un dossier de bot.
- [ ] **Step 5 :** commit « bots : empreinte, accord, carte de caractère ».

### Task 5 : chat d'accueil, conversations ouvertes depuis l'app, `bot connectors`, pause, interrupteur « Bots »

**Files :** Create `crates/nyris-daemon/src/bots/home.rs` ; Modify `crates/nyris-daemon/src/{bots/mod.rs,chat/mod.rs,
automations/{runner.rs,profile.rs}}` ; Test : `#[cfg(test)]` de `home.rs`, `tests/bots.rs`.

**Interfaces :**
- Consumes : `Chats::create` (J7a) ; `Chats::create_unattended` (J13a T6) ; `preamble::build` (tâche 3) ;
  `daemon_settings` `bots.enabled`.
- Produces :
  - `home.rs` : `pub(crate) async fn home_chat(state, bot: &BotRow) -> Result<String, v1::Error>` : chat de rôle `home`
    (humain présent : chemin de J7, sans profil fermé, sans courtier) dans le dossier du bot, préambule avec la mémoire,
    jamais en accès complet ni en « Modifications acceptées » ; un seul chat d'accueil ouvert par bot ; `bot_new_chat` le
    ferme (il reste dans l'historique) et en ouvre un neuf ;
  - conversations ouvertes depuis l'app : « Nouvelle conversation » → chat de rôle `conversation`, lieu « app » (privé),
    profil fermé et courtier de J13a ; accord du bot exigé ;
  - `bot_chats_list` (chats du bot : id, titre, rôle, lieu, dernière activité, dernier demandé et dit ; fermés cachés
    sauf `all`) ; `bot_chat_open` (rouvre l'onglet d'un chat, reprise de J7) ;
  - bras `bot_connectors` (J13d : deux lignes) : GitHub — outil `gh`, agit comme l'utilisateur de `gh` (`gh api user`,
    J5d), connecté ou non, dépôts écoutés ; Linear — outil `nyris linear`, agit comme le compte de chaque source de
    J10e, connecté ou non (variable présente ou fichier lisible), équipes ; ligne d'aide quand un service n'est pas
    connecté (« Dites à votre propriétaire : gh auth login ») ; J13f et J13g ajoutent leurs services ;
  - pause : un bot en pause ne prend aucune conversation ni exécution (`bot_paused` pour une demande, saut
    `skipped_unavailable` pour une automatisation) ; ses fils restent ;
  - interrupteur « Bots » (`bots_enabled_set`, connexion `Desktop` seulement) : coupé → chats de bot vivants arrêtés
    (`ChatStop`), automatisations des bots sautées, requêtes de bot qui écrivent → `bots_disabled` ; les dossiers
    restent ; `Bots.enabled` rendu par `bot_list`.
- [ ] **Step 1 : tests rouges** : `home_chat_one_open` ; `new_chat_keeps_history` ; `home_never_full_or_accept_edits` ;
  `app_conversation_closed_profile` (argv : `--setting-sources project`, `--strict-mcp-config`) ;
  `conversation_needs_bot_grant` ; `paused_bot_refuses` ; `bot_connectors_rows` (faux `gh` connecté, source Linear
  sans clé → deux lignes, la seconde avec sa ligne d'aide) ; `bots_switch_stops_all` (connexion `Cli` →
  `confirmation_required` ; `Desktop` → chats arrêtés, `bots_disabled`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  home_ new_chat_keeps app_conversation conversation_needs paused_bot bots_switch bot_connectors_rows` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « bots : chat d'accueil, conversations de l'app, pause, interrupteur ».

### Task 6 : travail confié aux travailleurs de J10, bot coordinateur, PR liées

**Files :** Create `crates/nyris-daemon/src/bots/work.rs` ; Modify `crates/nyris-daemon/src/{orch/workers/start.rs,
orch/caller.rs,bots/mod.rs,automations/caps.rs}` ; Test : `#[cfg(test)]` de `work.rs`, `tests/bots.rs`.

**Interfaces :**
- Consumes : `worker-start` (J10b T2 : placement `new-top-level`, `created_by_dispatch`) ; `limits::admit` ; jeton de chat
  (J10a §5.2) ; `caps::charge` (J13a T10) ; `linked_review` (J5d).
- Produces :
  - un chat de bot (rôle `home` ou `conversation`) est le coordinateur de son exécution d'orchestration ; un
    `worker-start` depuis lui crée l'espace avec `workspaces.bot_id` = le bot (rangé sous lui dans la barre) ; niveau du
    travailleur ≤ « Modifications acceptées », jamais complet (règle de J10, revérifiée ici : `bot_worker_never_full`) ;
  - `work.rs` : `pub(crate) fn on_dispatch(state, bot_id: &str, dispatch_id: &str, item: Option<u32>)` : lien
    `dispatch` sur l'élément ; quand la PR du travailleur est connue (`linked_review` de J5d), lien `pr` ajouté et
    l'élément passe `waiting{revue}` ; PR fusionnée → l'élément est proposé « fini » au bot (courrier `status`) ;
  - imputation : jetons et coût des travailleurs comptés au bot (`caps::charge` remonte à la ligne `bots` par
    `workspaces.bot_id` ou le chat coordinateur) ; plafond de 10 USD par bot et par jour (J13a T10).
- [ ] **Step 1 : tests rouges** : `bot_worker_workspace_has_bot_id` ; `bot_worker_never_full` ; `pr_linked_to_item` ;
  `bot_worker_tokens_charged`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  bot_worker pr_linked_to_item` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de J10b verts sans changement.
- [ ] **Step 5 :** commit « bots : travailleurs de J10, PR liées ».

### Task 7 : courrier `bot:<poignée>` et ses refus

**Files :** Create `crates/nyris-daemon/src/bots/mail.rs` ; Modify `crates/nyris-runtime/src/orch.rs`,
`crates/nyris-daemon/src/{orch/mail.rs,bots/mod.rs,automations/needs_you.rs}` ; Test : `#[cfg(test)]` de `orch.rs`,
`mail.rs`, `tests/bots.rs`.

**Interfaces :**
- Consumes : `OrchSend`, `parse_address`, `TYPES`, `wakes`, `sender_header` (J10a) ; `wrap_untrusted_as` (J8b) ;
  `outbound::guard` (J13a T12).
- Produces :
  - runtime : `Address::Bot(String)` (`bot:<poignée>`) ; `TYPES` gagne `handoff` (tableau de taille fixe : longueur et
    tests suivent) ;
  - `mail.rs` (en-tête : Orca `bot-request-policy.ts`) : `pub(crate) fn admit(state, from: &Principal, to: &BotRow,
    kind: &str, depth: u32) -> Result<(), v1::Error>` (ordre : bots coupés → `bots_disabled` ; en pause → `bot_paused` ;
    envoi depuis un chat du même bot → `bot_self` ; type hors `question`, `handoff`, `status` → `bot_request_type` ;
    `handoff` d'un travailleur → `bot_request_worker` (« donner le travail est la décision du bot qui vous a lancé ») ;
    `depth > 3` → `bot_relay_depth` et carte) ;
  - livraison : chat cible = `bot_chat` (id, `new` → conversation neuve titrée du sujet, vide → chat d'accueil) ;
    `question` réveille et sa réponse revient à l'expéditeur par le fil de J10 ; `handoff` crée un élément assigné au bot
    et le réveille ; `status` se range en commentaire sur l'élément lié, sans réveil ; un courrier venu d'un autre bot ou
    d'un chat sans humain arrive encadré (`wrap_untrusted_as`) ; la profondeur suit `relay_depth + 1` sur tout courrier
    qu'un chat de bot envoie pendant un tour réveillé par un courrier ;
  - **livraison vers un chat en accès complet retenue** : un courrier ou un résultat d'un bot vers un chat humain au
    niveau complet → retenu (`outbound_holds`, carte « Livraison retenue : ce chat est en accès complet »), jamais
    remis ;
  - `bot_asks` : les `question` envoyées par le bot appelant et leur état.
- [ ] **Step 1 : tests rouges** : `parse_bot_address` ; `bot_mail_rules` (cinq refus dans l'ordre ; `status` sans
  réveil ; `question` réveille et la réponse revient) ; `relay_depth_capped` (profondeur 4 → `bot_relay_depth`, carte) ;
  `bot_mail_framed` ; `delivery_to_full_access_held` ; `bot_asks_states`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 parse_bot_address bot_mail relay_depth delivery_to_full bot_asks` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de J10a (`orch_messages_roundtrip`, adresses) verts avec la nouvelle longueur de
  `TYPES`.
- [ ] **Step 5 :** commit « bots : courrier bot:<poignée>, refus et profondeur ».

### Task 8 : éléments — états, commentaires, liens, réassignation ; `bot suggest`

**Files :** Create `crates/nyris-daemon/src/bots/items.rs` ; Modify `crates/nyris-daemon/src/{bots/mod.rs,db/bots.rs,
activity_feed.rs,server.rs}` ; Test : `#[cfg(test)]` de `items.rs`, `tests/bots.rs`.

**Interfaces :**
- Consumes : tables `bot_items`, `bot_item_comments`, `bot_item_links` (J13a T2) ; `mail::deliver` (tâche 7) ;
  `activity_feed::record`.
- Produces :
  - bras `bot_item_add` (numéro suivant par bot, `#41`), `bot_item_list` (états ; `all` montre `done` et `cancelled`),
    `bot_item_get`, `bot_item_update` (états `planned`, `in_progress`, `waiting` avec raison obligatoire, `needs_you`,
    `done`, `cancelled`), `bot_item_comment`, `bot_item_link` (`dispatch`, `pr`, `workspace`, `conversation`, `run`),
    `bot_item_reassign` (`owner` → rien ne se réveille ; `bot:<poignée>` d'un bot du même hôte → courrier `handoff`
    avec le corps de l'élément et le réveille) ; `item_not_found` ; `BotItemsChanged` ;
  - bras `bot_suggest` : depuis un chat du bot, range une ligne `bot_suggestions` (`open`) ; **seule exception nommée
    de `role_read_only`** (J13a T7) : `server.rs` le laisse passer pour le rôle `look_around` (jamais `reply_only`) ; un
    chat sans `bot_id` → `invalid_argument` ; l'affichage des suggestions vient avec J13e ;
    **Amendement (pré-vol J13, C3)** : pas d'exception ; `bot_suggest` d'un chat `look_around` ou `reply_only` →
    `role_read_only` (spec décision 6) ; le verbe sert l'accueil et les conversations ; le test
    `bot_suggest_from_look_around` s'inverse (`look_around` → `role_read_only`, chat d'accueil → ligne rangée) ;
  - fil d'activité : `KINDS` gagne `bot_item_needs_you`, `bot_item_done`, `bot_item_reassigned` (`needs_human` vrai pour
    le premier) ; titres : poignée, numéro, titre de l'élément, regroupés par bot (champ `agent` = poignée).
- [ ] **Step 1 : tests rouges** : `bot_suggest_from_look_around` (jeton d'un chat `look_around` du bot →
  `bot_suggest` admis, ligne rangée ; `bot_item_add` du même jeton → `role_read_only` ; `bot_suggest` d'un chat
  `reply_only` → `role_read_only`) ; `item_numbering_per_bot` ; `item_states_and_waiting_reason` ; `reassign_wakes_bot`
  (faux Claude réveillé, passage de relais dans le texte) ; `reassign_to_owner_silent` ; `item_activity_lines`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 item_
  reassign_ bot_suggest_from` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête : Orca `bot-item-access.ts`.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « bots : éléments, commentaires, liens, réassignation ».

### Task 9 : « Besoin de vous » des bots — carte d'accès générique, cartes de caractère et de réglage, regroupement par bot

**Files :** Create `crates/nyris-daemon/src/bots/needs_you.rs` ; Modify `crates/nyris-daemon/src/automations/needs_you.rs`
; Test : `#[cfg(test)]` de `bots/needs_you.rs`, `tests/bots.rs`.

**Interfaces :**
- Consumes : `needs_you::{list, answer}` (J13a T12) ; `NeedsYouCard.kind`.
- Produces :
  - `needs_you::list(bot_id)` gagne, par bot : `bot_proposal` (« Créer le bot » → `bot_confirm_create`), `grant` du bot,
    `character` (tâche 4), `settings` (réglage à finir : agent absent, dossier illisible ; J13f y ajoute group privacy,
    jeton refusé), `access` ;
  - `pub(crate) fn access_card(state, bot_id: &str, place: &str, requester: &str, service: &str, text: &str)` (générique
    ; J13f l'appelle par service) : **une carte par lieu et par jour**, `count` incrémenté ensuite ; choix « Répondre une
    fois », « Ajouter à qui peut demander » (geste humain, branché par J13f), « Ignorer » ; texte du demandeur rangé
    masqué par `Filter::mask` ;
  - `answer` : `ignore` → carte fermée ; `answer_once` (J13f) ; les autres choix de bot passent par leurs requêtes
    humaines ;
  - regroupement : `NeedsYouList { bot_id }` filtre ; liste globale triée par bot puis par date.
- [ ] **Step 1 : tests rouges** : `access_card_one_per_place_per_day` (trois demandes → une carte, `count = 3`) ;
  `bot_cards_kinds` ; `needs_you_grouped_by_bot` ; `access_text_masked`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  access_card bot_cards_kinds needs_you_grouped access_text` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « bots : cartes Besoin de vous ».

### Task 10 : filtre de secrets branché sur les sorties de bot (mémoire, caractère, pièces jointes, `--results-to`)

**Files :** Create `crates/nyris-daemon/src/bots/outputs.rs` ; Modify `crates/nyris-daemon/src/{outbound/{mod.rs,
holds.rs},automations/runner.rs,bots/{mod.rs,digest.rs}}` ; Test : `#[cfg(test)]` de `outputs.rs`, `tests/bots.rs`.

**Interfaces :**
- Consumes : `outbound::{guard, OutboundTarget}`, `Filter::{scan, attachment_refused}` (J13a T12) ; `trigger_events`
  (J13c) ; `forge::create` (J5d), `LinearCall` (J10e) ; `self_writes::record` (J13c).
- Produces :
  - `OutboundTarget` gagne `ResultsTo { dest: String }`, `BotReply { source: String, place: String }`, `Character {
    bot_id }`, `Memory { bot_id }` (utilisé par J13e), `Attachment { path }` ;
  - `--results-to` (champ `AutomationSpec.results_to` de J13a) : `bot:<poignée>` (chat d'accueil), `item:<poignée>#<n>`
    (commentaire), `chat:<id>` ; à la fin d'une exécution, la dernière réponse passe `guard` puis est livrée ;
    destination en accès complet → retenue (tâche 7) ;
  - `bot_reply` : depuis un chat d'exécution du bot réveillé par un événement GitHub ou Linear (J13c), répond dans
    l'issue ou la PR (`gh` sous l'utilisateur, première ligne « **Scout** (bot Nyris), à la demande de @maya ») ou
    l'issue Linear (`comment add` de J10e) ; texte passé par `guard` ; identifiant écrit enregistré par
    `self_writes::record` ;
  - caractère : une proposition de `SOUL.md` (carte de la tâche 4) dont le texte touche le filtre → la carte montre la
    version masquée et refuse « Autoriser » tant que le fichier contient le secret ;
  - pièces jointes sortantes : seulement depuis le dossier du bot ou l'espace de l'exécution, 10 Mio au plus,
    `attachment_refused` appliqué, texte filtré comme un message, binaire : images et PDF seulement.
- [ ] **Step 1 : tests rouges** : `results_to_filtered` ; `results_to_full_access_held` ; `bot_reply_header_and_filter`
  (faux `gh` : première ligne exacte ; corps avec la valeur de `LINEAR_API_KEY` → retenu) ; `bot_reply_recorded_self` ;
  `soul_with_secret_blocks_grant` ; `attachment_rules`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  results_to bot_reply soul_with_secret attachment_rules` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « bots : filtre de secrets sur les sorties ».

### Task 11 : avatar — fichier, génération `reply_only`, validation du SVG, `AvatarGet`

**Files :** Create `crates/nyris-daemon/src/bots/avatar.rs` ; Modify `crates/nyris-runtime/{Cargo.toml,src/bots.rs}`,
`crates/nyris-daemon/src/{bots/mod.rs,server.rs}` ; Test : `#[cfg(test)]` de `bots.rs` (runtime), `avatar.rs`,
`tests/bots.rs`.

**Interfaces :**
- Consumes : `roxmltree` (direct pour `nyris-runtime`) ; `Chats::create_unattended` rôle `ReplyOnly`,
  `profile::reply_only_agent` (J13a T8).
- Produces :
  - runtime `bots.rs` : `pub fn svg_ok(svg: &str) -> Result<(), &'static str>` (pur) : ≤ 64 Kio ; analysé par
    `roxmltree` (DTD et entités refusées) ; racine `svg` avec `viewBox` carrée ; aucun élément `script`,
    `foreignObject`, `iframe`, `image` à source externe ; aucun attribut `on*` ; tout `href`/`xlink:href` commence par
    `#` ; aucun `url(` hors `url(#…)` dans `style` ou les attributs ; aucun `@import` ;
  - `avatar.rs` : `bot_avatar_set { path }` : PNG, JPEG (décodés par `image`, 1 Mio au plus, recadrés carrés) ou SVG
    (`svg_ok`) copiés en `avatar.png` ou `avatar.svg` du dossier ; `bot_avatar_set { generate }` : chat `reply_only`
    (Claude seul, aucun outil) qui reçoit nom et caractère et rend un SVG dans sa réponse ; Nyris extrait le premier
    bloc `<svg>…</svg>`, le valide, l'enregistre ; échec → carte « réglage » ; Codex → avis du repli (J13a T8) ;
  - `avatar_get { key: "bot:<id>" }` → octets et type ; clés des services (`github:`, `slack:`, `telegram:`) servies par
    le cache de J13f ; clé inconnue → `invalid_argument`.
- [ ] **Step 1 : tests rouges** : `svg_validation` (`<script>`, `onload`, `<foreignObject>`, `xlink:href` externe,
  `url(https://…)`, entité externe, `viewBox` 0 0 10 20, 70 Kio → refusés ; un SVG simple admis) ;
  `avatar_file_types` ; `avatar_generate_reply_only` (faux Claude rend un SVG : argv avec `--tools ""`, avatar
  enregistré) ; `avatar_get_bot`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 svg_validation avatar_` → FAIL.
- [ ] **Step 3 :** implémenter ; contrôle de licence de `roxmltree`.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « bots : avatar choisi ou généré, SVG validé ».

### Task 12 : nettoyage — règle « Espaces de bot », bloquants `bot-*`, `bot_associated`

**Files :** Create `crates/nyris-daemon/src/bots/cleanup.rs` ; Modify `crates/nyris-daemon/src/upkeep/{rules.rs,
cleanup/mod.rs}` ; Test : `#[cfg(test)]` de `cleanup.rs`, `crates/nyris-daemon/tests/upkeep.rs`.

**Interfaces :**
- Consumes : `Rules.bot_workspaces` (vrai par défaut, J5e), `Input`, `evaluate`, `Blocker::{BotWorkActive,
  BotWorkspaceShared, BotStorageUnverified}` (J5e T3) ; affectations de J10 ; `bot_items`, `bot_item_links`.
- Produces :
  - `cleanup.rs` : `pub(crate) fn input_for(state, ws: &WorkspaceRow) -> BotInput` : `bot_associated` = `ws.bot_id`
    non vide ; bloquants : `BotWorkActive` (affectation non réglée ou élément lié `in_progress`), `BotWorkspaceShared`
    (espace lié à plusieurs éléments ou bots), `BotStorageUnverified` (dossier du bot illisible ou éléments non
    chargés) ;
  - règle « Espaces de bot » : espace de travailleur d'un bot dont l'affectation est réglée et libérée, la branche
    poussée (ou la PR fusionnée ou fermée), l'élément lié fini ou annulé, depuis 1 jour ; les bloquants « fichiers
    ignorés » et « commits non poussés » ne comptent pas pour elle ; le dossier du bot lui-même n'est jamais candidat
    (espace dossier, `FolderRepo`).
- [ ] **Step 1 : tests rouges** : `cleanup_bot_rule` (règle active par défaut ; espace fini depuis 1 j + 1 ms →
  retenu ; élément `in_progress` → `bot-work-active` ; deux éléments → `bot-workspace-shared` ; dossier illisible →
  `bot-storage-unverified` ; dossier du bot jamais retenu) ; `bot_associated_true`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  cleanup_bot_rule bot_associated` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de J5e verts sans changement.
- [ ] **Step 5 :** commit « nettoyage : espaces de bot et leurs bloquants ».

### Task 13 : CLI `nyris bot …` et `bot item …` (voie CLI, ∥ tâche 14)

**Files :** Create `crates/nyris-cli/src/{bot.rs,bot_item.rs}`, `crates/nyris-cli/tests/bot.rs`,
`crates/nyris-cli/guides/nyris-cli/bot.md` ; Modify `crates/nyris-cli/src/{main.rs,later.rs,automations.rs}` ; Test :
ces fichiers.

**Interfaces :**
- Consumes : client (tâche 1) ; `consent::{confirm, confirm_destructive, YesArg}`, `output::need_cap` (J8a) ;
  `Caller::from_env` (le bot de l'appelant tiré du jeton du chat quand `--bot` manque).
- Produces :
  - `nyris bot create --name <n> [--handle h] [--description d] [--agent a] [--model m] [--effort e] [--host h]` (d'un
    agent : « Proposé : Scout. Il sera créé quand vous cliquerez « Créer le bot » dans Nyris », sortie 3), `list`, `set
    [--bot] [--agent|--model|--effort|--description]`, **Amendement (pré-vol J13, C9)** : `show [--bot]` (551,
    `bot_get`), `grant [--bot]` (humain, sans `--yes` ; un agent sort avec 3),
    `reply <texte>`, `connectors`, `suggest --title t --reason r --action a`, `asks`, `chats [--all]`, `chats open
    <chat-id> [--focus]`, `new-chat`, `pause`, `resume`, `rm [--yes]` (destructive) ;
  - `nyris bot item add <titre> [--body b] [--status s] [--assign owner|bot:<h>]`, `list [--all] [--status s]`, `show
    <n>`, `set <n> [--title|--body|--status|--waiting <raison>]`, `comment <n> <texte>`, `done <n>`, `cancel <n>`,
    `link <n> --pr <url> | --workspace <id> | --dispatch <id> | --run <id>`, `reassign <n> --to owner|bot:<h>` ;
  - `nyris automations create|edit` gagnent `--bot <poignée>` et `--results-to <bot:h | item:h#n | chat:id>` ;
  - `later.rs` : `bot tools|tools add|tools connect|tools rm`, `bot composio …`, `bot google-setup …` →
    `not_in_this_release` (« Connecteur Google et outils de bot : J14 »), sortie 1 ;
  - guide `bot.md` (forme de J8a : verbes, `--bot`, règles d'accord, courrier `bot:<poignée>` par `nyris orchestration
    send --to bot:<h> --type question|handoff|status [--chat <id>|new]`).
- [ ] **Step 1 : tests rouges** : chaque verbe en texte et `--json` ; `bot_create_from_agent_proposes` (3) ;
  `bot_grant_from_agent_exits_3` ; `bot_rm_needs_yes` ; `bot_default_from_token` ; `bot_tools_not_in_release` ;
  `results_to_flag`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli --test bot -- --test-threads=3`
  → FAIL.
- [ ] **Step 3 :** implémenter ; écrire le guide.
- [ ] **Step 4 :** → PASS ; `agent_context` (J8a) à jour.
- [ ] **Step 5 :** commit « CLI : nyris bot et bot item ».

### Task 14 : app — section « Bots », accueil, éléments, cartes, portée `@`, `@<poignée>` dans le composer (voie app, ∥ tâche 13)

**Files :** Create `crates/nyris-app/src/bots/{mod.rs,sidebar.rs,home.rs,items.rs,create.rs,settings.rs,avatar.rs}` ;
Modify `crates/nyris-app/src/{sidebar/*,palette/mod.rs,chat/composer.rs,automations/needs_you.rs,commands.rs,
keymap/defaults.rs,rail.rs}` ; Test : `#[cfg(test)]` de chaque fichier créé.

**Interfaces :**
- Consumes : client (tâche 1) ; `card_view`, `untrusted_box`, `open_grant_modal` (J13b T3, T4, T6) ; barre de gauche
  (J3) ; palette (`palette/mod.rs`, J4d) ; composer (J7d) ; `ChatHandoff` (J7f).
- Produces :
  - `sidebar.rs` : section « Bots » (espaces portant `bot_id`, dossier du bot en tête, ses travailleurs dessous) ;
    avatar rond 32 px (`avatar.rs` : image par `AvatarGet`, sinon initiales sur teinte tirée du nom par `NyrisTokens`) ;
    pastille ambre « Besoin de vous » par bot ; section absente sans `bots.v1` ou quand « Bots » est coupé (une ligne
    « Bots coupés » avec « Rallumer ») ;
  - `home.rs` : accueil d'un bot : « Besoin de vous » d'abord (cartes de J13b et genres de bot : proposition, accord,
    caractère avec différence, réglage, accès générique), puis « En cours », « Prévu », « Fermé » (repliés), ses
    automatisations (lien vers la page de J13b filtrée par bot), emplacements « Suggestions » et « Prochain tour
    d'horizon » (remplis par J13e) ; chat d'accueil dans le panneau ; « Nouvelle conversation », « Nouveau chat
    d'accueil » ; sections titrées, éléments au clavier, avatar avec nom accessible ;
  - `items.rs` : liste et détail d'un élément (état en icône et mot, raison d'attente, commentaires, liens), ⌘F filtre,
    ↑ ↓ Entrée ; « Réassigner… » ;
  - `create.rs` : « Nouveau bot… » (nom, poignée proposée, description, hôte, agent, modèle, effort ; niveau « Défaut »
    seul actif, « Modifications acceptées » et « Accès complet » grisés avec leur raison) puis modale d'accord ;
  - `settings.rs` : réglages du bot (agent avec reprise par `ChatHandoff`, modèle, effort, avatar choisi ou « Générer
    avec un agent », pause, « Supprimer… » destructive qui dit « le dossier reste sur le disque ») ; Réglages >
    Automatisations : interrupteur « Bots » (`bots_enabled_set`) ;
  - palette : portée `@` (bots : « Ouvrir l'accueil », « Nouvelle conversation », « Nouvel élément ») ; commandes
    « Bots », « Nouveau bot… », « Besoin de vous » ; décomptes de `every_command_is_wired` ; aucun raccourci global, pas
    de `ctrl-alt-0` ;
  - composer (J7d) : `@<poignée>` complété ; à l'envoi, le message part aussi en courrier `question` à `bot:<poignée>`
    (texte du message, chat d'origine en fil) et la réponse du bot revient dans ce chat.
- [ ] **Step 1 : tests rouges** (`TestAppContext`, faux démon) : `sidebar_bots_section` (dossier puis travailleurs,
  avatar ou initiales) ; `bots_hidden_without_cap` ; `home_sections_order` ; `items_keyboard` ; `create_dialog_levels`
  ; `palette_at_scope_bots` ; `composer_at_handle_mails_bot` ; `bots_switch_line` ; `a11y_bot_labels`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 sidebar_bots bots_hidden home_sections
  items_keyboard create_dialog palette_at composer_at bots_switch a11y_bot` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « app : bots, accueil, éléments, portée @ ».

### Task 15 : bout en bout, `features.md`

**Files :** Modify `crates/nyris-daemon/tests/bots.rs`, `crates/nyris-app/tests/bots_page.rs` (créé), `THIRD_PARTY_NOTICES.md`,
`docs/features.md` ; Test : ces fichiers, suite complète.

**Interfaces :**
- Produces :
  - `bot_never_full_access` (§6 : accès complet refusé pour tout chat portant un `bot_id` — accueil, conversation,
    automatisation du bot, travailleur ; livraison vers un chat en accès complet retenue) ;
  - bout en bout : bot créé dans l'app → accordé → courrier `question` d'un chat de travailleur → réponse revenue ;
    élément réassigné au bot → réveil ; `SOUL.md` modifié par le bot → automatisation du bot sautée, carte de
    caractère ; app : accueil d'un bot avec ses cartes ;
  - `THIRD_PARTY_NOTICES.md`, section Orca : « amorce du caractère (`bot-soul.ts`), forme du préambule et règles des bots
    (`bot-preamble.ts`), types et refus du courrier (`bot-request-policy.ts`), accès aux éléments (`bot-item-access.ts`),
    textes de la CLI des bots (`cli/specs/bot.ts`) » ;
  - `docs/features.md` : table ci-dessous.
- [ ] **Step 1 :** écrire les tests → FAIL.
- [ ] **Step 2 :** notices, `features.md`.
- [ ] **Step 3 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p
  nyris-fake-forge -p nyris-fake-tracker`, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace --
  --test-threads=3`, clippy du workspace, clippy Windows du démon, `cargo fmt --all --check` → verts.
- [ ] **Step 4 :** commit « J13d : bout en bout, notices, features.md ».

## `docs/features.md` : lignes de J13d

| Ligne | Après J13d | Tâche |
|---|---|---|
| 738 bots | `[~]` « dossier, caractère, mémoire privée, skills, accord par empreinte, accueil, conversations de l'app, pause, interrupteur, avatar (J13d) ; routines, groupes, import : J13e ; connecteurs : J13f, J13g » | 2–5, 11, 14 |
| 739 éléments | `[x]` « éléments, états, commentaires, liens, réassignation, travailleurs et PR liées (J13d) » | 6, 8, 14 |
| 305 avatars | `[~]` « avatar de bot choisi ou généré, SVG validé, `AvatarGet` (J13d) ; avatars des demandeurs : J13f » | 11 |
| 463 `bot …` | `[~]` « `create|list|set|grant|reply|connectors|suggest|asks|chats|chats open|new-chat|pause|resume|rm` (J13d) ; `memory`, `work`, `look-around`, `group`, `import` : J13e » | 13 |
| 464 `bot item …` | `[x]` « `add|list|show|set|comment|done|cancel|link|reassign` (J13d) » | 13 |
| 395 fil d'activité | note « éléments de bot : `needs_you`, fini, réassigné, regroupés par bot (J13d) » | 8 |
| 743 « Besoin de vous » | `[~]` « cartes de bot : proposition, accord, caractère, réglage, accès générique, par bot (J13d) ; accès par service : J13f » | 9, 14 |
| 744 qui peut demander | `[~]` « carte d'accès générique, une par lieu et par jour (J13d) ; liste par bot : J13f » | 9 |
| J10 §8 courrier vers les bots | `[x]` « `bot:<poignée>`, `question|handoff|status`, refus d'Orca, profondeur ≤ 3 (J13d) » | 7 |
| §4 palette `@`, destination du rail | `[x]` « portée `@` des bots, `@<poignée>` dans le composer (J13d) » | 14 |

## Reports

| Sujet | Plan |
|---|---|
| `look_around` (liste blanche), suggestions affichées, entretien de la mémoire (`OutboundTarget::Memory`), groupes, import, `bot memory|work|look-around` | J13e |
| Connecteurs, lieux et qui peut demander dans l'empreinte (`bot_digest`), « Répondre une fois », « Ajouter à qui peut demander » de la carte d'accès, réglage de mémoire par connecteur, avatars des demandeurs (cache de `AvatarGet`) | J13f |
| Slack et iMessage dans `bot connectors` | J13g |
| Écrans mobiles des bots | J13i, J13j |

## Self-review

- **Couverture** : §5.10 dossier → 2 ; créer → 2 ; consignes de session → 3 ; mémoire → 3 ; skills → 3 ; réglages de
  lancement → 3 ; accord → 4 ; avatar → 11 ; pause et interrupteur → 5 ; §5.11 travailleurs → 6 ; courrier → 7 ;
  éléments → 8 ; accueil → 14 ; fil d'activité → 8 ; palette → 14 ; §5.12 (bots) → 9, 14 ; §5.13 carte d'accès
  générique → 9 ; §5.18 sorties de bot → 10 ; §5.23 avatar de bot et `AvatarGet` → 11 ; §5.28 → 12 ; §5.31 `bot`, `bot
  item` → 13 ; §5.33 J13d → 1 ; §6 : `bot_mail_rules`, `bot_never_full_access`, `memory_private_only`,
  `cleanup_bot_rule`, SVG d'avatar → 7, 15, 3, 12, 11 ; §7 J13d : quinze tâches, une pour une ; §8 l. 738, 739, 305,
  463, 464, 395, J10 §8, §4 → 15.
- **Types** : `Bot`, `BotItem`, requêtes (1) ; `starter_soul`, `handle_ok`, `svg_ok` (2, 11) ; `preamble::build`,
  `memory_for` (3) ; `bot_digest`, `skip` (4) ; `home_chat` (5) ; `on_dispatch` (6) ; `mail::admit`, `Address::Bot` (7) ;
  `access_card` (9) ; `OutboundTarget::{ResultsTo, BotReply, Character, Memory, Attachment}` (10) ; `input_for` (12) —
  chacun défini une fois.
- **Numéros** : 550–575, 264–271, 109–110, champs 350–351 ; vérifiés au Step 0 de la tâche 1.
- **Review Focus** : cinq lignes, chacune testée (2, 6, 7, 15 ; 2, 4 ; 3, 4 ; 7 ; 11).
