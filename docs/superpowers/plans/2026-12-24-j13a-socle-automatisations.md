# J13a — Socle des automatisations : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j13*.md` et la spec
> `2026-12-28-j13-bots-automatisations-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J13 compte dix plans, **J13a → (J13b ∥ J13c) → J13d → (J13e ∥ J13f) → (J13g ∥ J13h) → (J13i ∥ J13j)**,
103 tâches (spec §7 : 15 + 8 + 10 + 15 + 10 + 12 + 10 + 9 + 7 + 7). **J13a** (ce plan, 15 tâches) part de `j3-projets`
**après la fusion de J4 à J12** : il lit les numéros de J12a (table « Libre après J12 »), les chats de J7, le consentement
de J8a, l'orchestration, l'activité et les suivis de J10, les portées et `HumanProof` de J11a1/J11a2, l'appel `curl` de
J12h (`net/curl.rs`). Dépendances des plans suivants, écrites ici une fois :
- **J13b ∥ J13c** après J13a ; **J13b tâche 5** attend le contrat de **J13c tâche 1** (messages du bloc J13c), fusionné
  avant elle, sinon elle s'écrit sur faux démon contre ce bloc.
- **J13d** après J13b et J13c ; **J13e ∥ J13f** après J13d.
- **J13g** attend en plus, hors J13 : **J11a1 tâche 3** (`tokio-tungstenite` au lock, sans TLS), **J11b** (`rustls` et
  `tokio-rustls` directs), **J12i tâche 2** (squelette de l'aide macOS : paquet, lancement par LaunchServices, canal
  vérifié) et **J12i tâche 3** (page Réglages > Autorisations, surveillance de TCC). Sans eux, J13g ne part pas (spec §7).
- **J13h** après J13c (déclencheurs) et J13e (lecture seule du tour d'horizon) ; **J13i ∥ J13j** en dernier, dans
  `nyris-android` et `nyris-ios`.

J13a pose :
- la table des numéros de **tout J13**, la migration de **tout J13**, les deux fichiers de contrat ;
- les automatisations (planning, définitions, empreinte, accord humain, exécutions, prévérification, plafonds) ;
- le courtier de permissions et le profil fermé de **tout** chat sans humain (règles 2 et 3 de la spec) ;
- « Besoin de vous » côté démon et le filtre de secrets (module pur, messages retenus) ;
- la CLI `nyris automations`, la règle de nettoyage « Exécutions d'automatisation ».

**Goal :** à la fin de J13a, une automatisation planifiée tourne seulement dans la version que l'humain a accordée, dans
un chat lancé avec un profil fermé dont Nyris est le courtier, sous des plafonds que seule l'app écrit.

**Architecture :**
- **Protocole** : `proto/nyris/v1/automations.proto` (neuf ; sections `// J13a` remplie, `// J13b`, `// J13c`, `// J13h`
  vides) et `proto/nyris/v1/bots.proto` (neuf ; en-tête et sections `// J13d`, `// J13e`, `// J13f`, `// J13g` vides),
  importés par `daemon.proto`. Capacité `automations.v1` (`CAP_AUTOMATIONS`).
- **Runtime** (partagé démon, CLI, app) : `crates/nyris-runtime/src/schedule.rs` (planning pur, `jiff`) et
  `crates/nyris-runtime/src/automations.rs` (règles pures de définition : entrée de tiers, accès complet refusé).
- **Démon** : module neuf `crates/nyris-daemon/src/automations/` (`mod.rs`, `spec.rs`, `digest.rs`, `grant.rs`,
  `snapshots.rs`, `timer.rs`, `runner.rs`, `broker.rs`, `profile.rs`, `watch.rs`, `caps.rs`, `precheck.rs`,
  `needs_you.rs`), `crates/nyris-daemon/src/outbound/{mod.rs,filter.rs,holds.rs}` (filtre de secrets, messages
  retenus), `crates/nyris-daemon/src/db/automations.rs` ; touche les adaptateurs de chat de J7 (`chat/claude/launch.rs`,
  `chat/codex/{policy.rs,requests.rs}`, `chat/acp/cards.rs`, `chat/mod.rs`), `confirm.rs` (J8a, J10a, J11a1),
  `activity_feed.rs` (J10c), `upkeep/{policy.rs,rules.rs}` (J5e), `server.rs`.
- **CLI** : `crates/nyris-cli/src/automations.rs`, `crates/nyris-cli/src/later.rs` (verbes de J14 qui refusent),
  guide `crates/nyris-cli/guides/nyris-cli/automations.md`.
- **App** : seulement la notification des cartes (`notify.rs`, J6c/J10c) ; la page vient avec J13b.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox 0.10, rusqlite 0.44, `serde_json`, `jiff` 0.2.46 (déjà direct
pour le démon ; devient direct pour `nyris-runtime`), `notify` 9.0.0 (déjà direct), `aho-corasick` 1.1.5, `zeroize`
1.9.2, `regex` 1.13 (déjà direct), `similar` 2.7.0 (direct depuis J5b), `base64` 0.22.1 (déjà direct pour l'app, devient
direct pour le démon : écart à la liste du §3, crate déjà au lock). **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j13-bots-automatisations-design.md`, révisée par `e39c22a`. Sections
utilisées : règles 1 à 5 (en-tête) ; §1 ; §2 objectifs 1, 2, 9, anti-objectifs ; §3 en entier ; §4 « Qui répond aux
demandes de permission » ; §5.1 à §5.6 ; §5.12 (côté démon) ; §5.18 (module, retenues, jetons de J10 et J5) ; §5.28
(exécutions d'automatisation) ; §5.30 ; §5.31 ligne J13a ; §5.32 en entier ; §5.33 ligne J13a et codes ; §5.36 ; §6
lignes J13a ; §7 « J13a » ; §8 l. 756, 461, et les renvois vers J14 ; §9 décisions 1 à 11, 19, 20, 33, 35, 36. Contrôle
du constructeur : `.superpowers/sdd/j13-spec-builder-check.md` (questions 1 à 5, 8, 10, 12, 13). Plans amont :
`2026-12-24-j7a-socle-chat.md` (`Chats`, `ChatCreate`, confiance du dépôt T6, faux `claude`), `2026-12-24-j7b-claude-cartes.md`
(`ClaudeLaunch`, `Level`, cartes, `Outgoing.gesture`), `2026-12-24-j7c-codex-chat.md` (`policy.rs`, `requests.rs`),
`2026-12-24-j7e-acp.md` (`cards.rs`), `2026-12-24-j8a-socle-cli.md` (`confirm.rs`, `consent.rs`, `output.rs`),
`2026-12-24-j10a-socle-orchestration.md` (`orch/caller.rs`, `human_gesture`, jeton des chats),
`2026-12-24-j10b-travailleurs.md` (`limits::admit`, `OrchLimitsSet` comme modèle), `2026-12-24-j10c-activite-execution.md`
(`activity_feed.rs`, `approvals.rs`), `2026-12-24-j10e-linear-jira.md` (`trackers/`), `2026-12-24-j11a1-lien-portees.md`
(`(nyris.scope)`, `confirm::refusal`), `2026-12-24-j11a2-appairage-tunnels.md` (`HumanProof`),
`2026-12-24-j11c-notifications-presence.md` (`NotifyKind`), `2026-12-24-j12a-moteur-profils.md` (table des numéros),
`2026-12-24-j12h-pile-reseau.md` (`net/curl.rs`), `2026-12-24-j5d-hebergeurs.md` (`forge/exec.rs`),
`2026-12-24-j5e-entretien.md` (`upkeep/`), `2026-12-24-j6d-limites.md` (`Usage::get`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local
`/Users/e-pluchart/projects/perso/.refs/orca` : `src/shared/automations/automation-definition.ts` (préréglages, `once`,
grâce), `src/main/automations/{automation-due-runs,automation-service,automation-trigger-runs}.ts`,
`scheduling/automation-schedule-spread.ts`, `history/{automation-run,automation-run-retention}.ts`,
`src/main/persistence/scheduling-automations/automation-definition-operations.ts`, `src/main/bots/{bot-look-around-policy,
bot-tool-redaction,bot-tool-secret-scrub}.ts`. Chaque fichier qui reprend une forme le dit en tête ; notices en tâche 15.
Aucun code GPL lu. Rien lu dans `~/Library/Application Support/orca`, `~/.claude`, `~/.codex`, `~/.ssh`,
`~/Library/Messages` ni un identifiant.

**Vérifié pour ce plan (2026-12-25)** :
- `claude --help` 2.1.357, lancé avec un `HOME` jetable : `--setting-sources <sources>` (liste séparée par des virgules,
  `user`, `project`, `local`), `--settings <file-or-json>`, `--strict-mcp-config`, `--mcp-config <configs...>`,
  `--tools <tools...>` (`""` = aucun outil intégré), `--disallowedTools`, `--append-system-prompt`, `--add-dir`.
  **Non tranché** : que la CLI accepte `--setting-sources ""` (le SDK passe une liste vide) — tâche 8, Step 0.
- Documentation de Claude Code (Context7) : règles `Read(//chemin/absolu/**)` et `Edit(//…)` (le `//` marque un chemin
  absolu ; un seul `/` part de la source des réglages) ; `--tools ""` ne coupe pas les outils MCP : il va avec
  `--strict-mcp-config` et une configuration MCP vide.
- `codex app-server` (Context7, schéma `ThreadStartParams`) : `thread/start` prend `approvalPolicy`, `sandbox`,
  `developerInstructions`, `config` ; `thread/resume` prend `approvalPolicy` et `sandbox`.

**Écart avec la spec §7 :** aucun dans l'ordre (quinze tâches, une pour une). Précisions et écarts de contrat :
- **En-tête de la spec périmé** : il dit qu'aucun plan de J12 n'existe. J12a existe : J13a pose des numéros concrets,
  vérifiés au Step 0 de la tâche 1.
- **Requêtes ajoutées** au §5.33 : `AutomationLimitsGet`/`AutomationLimitsSet` (les plafonds « écrits par l'app seule »
  ont besoin d'une requête ; aucune écriture générique de `daemon_settings` n'existe, même raison que `OrchLimitsSet` de
  J10b) et `AutomationGrantReview` (le téléphone et la page de J13b lisent le résumé et la différence avant d'accorder).
  `AutomationPause { paused }` porte aussi « reprendre ».
- **Colonnes ajoutées** au §5.32 (même migration) : `automation_runs.grant_digest`, `automation_runs.grant_level`
  (reprise de session et redémarrage comparent l'accord sous lequel le chat est parti) ; `bots.proposed` (bot proposé
  par un agent, sans dossier jusqu'au clic, J13d) ; `webhooks.hmac_env` devient `hmac_source` (JSON `{"file": …}` ou
  `{"env": …}` : la décision du fichier `0600` est postérieure au tableau). **Table ajoutée** : `trigger_events`
  (événements externes reçus et leur sort, §5.9, lue par J13b et écrite par J13c).
- **Codes ajoutés** : `agent_unsupported_role` (agent du catalogue sans protocole de chat demandé pour un rôle ou un
  déclencheur qui exige le courtier, §5.3 « Agents sans chat ») ; `role_read_only` existe déjà au §5.33.
- **Courtier en `look_around`** : la table du §5.3 (« refus de tout sauf les lectures de la liste blanche ») exige qu'une
  lecture de la liste blanche passe. Le verdict du courtier n'a donc pas de variante « Oui » générale : il a `Deny`,
  `Wait` et `AllowRead`, ce dernier atteignable **seulement** en `look_around`, pour une commande que la liste blanche
  accepte. Le test du §6 « aucune branche ne rend « Oui » » se lit : aucune branche ne rend `AllowRead` hors
  `look_around`, et `Wait`/`Deny` sont les seules issues de `run`, `conversation`, `reply_only`. La liste blanche est
  remplie par J13e tâche 2 ; en J13a, elle refuse tout.
- **Coût** : Claude rapporte `total_cost_usd` dans `result` sur tout compte (API ou abonnement) ; Codex ne rapporte aucun
  coût : pour lui, seul le plafond de jetons s'applique. Décision prise ici (spec §5.6 « à vérifier au plan »).
- **Accès complet accordé** : `Outgoing.gesture` (J7b, J7c) reste le **seul** porteur d'un geste humain ; l'accès complet
  d'une exécution accordée passe par un porteur distinct, `LaunchGrant` (tâche 7), jamais par un `gesture: true` simulé.
- **Ids des bloquants** (§5.28) : J5e livre déjà les ids d'Orca `bot-work-active`, `bot-workspace-shared`,
  `bot-storage-unverified` ; J13d les produit sous ces noms (les `bot-active-work` du §5.28 sont une coquille).
- **Échappement Windows de la prévérification** : la spec nomme `zsh -f` et `bash --noprofile --norc` ; sous Windows,
  `cmd.exe /d /s /c` (`/d` coupe l'`AutoRun` du registre, même rôle).

## Numéros de tout J13 (table fixe, reprise telle quelle par J13b à J13j)

**Bases réelles** : colonne « Libre après J12 » de J12a (`2026-12-24-j12a-moteur-profils.md`, table « en nombres »),
relue avant le commit de ce plan (après le pré-vol de J12, `76c496f` : inchangée). Le nombre fait foi ; la tâche 1 de chaque plan vérifie qu'aucun numéro de son bloc
n'est pris (Step 0).

| Base | Nombre | Ce que c'est | Source |
|---|---|---|---|
| `J13_REQ` | **514** | variante libre du `oneof method` de `Request` (`daemon.proto`) | J12a, « Libre après J12 » |
| `J13_RESP` | **248** | variante libre du `oneof result` de `Response` | idem |
| `J13_EVT` | **102** | variante libre du `oneof kind` d'`Event` | idem |
| `J13_APPCMD` | **30** | variante libre du `oneof kind` d'`AppCommand` (`cli.proto`) | idem |
| `J13_ERR` | **11** | champ libre du message `Error` (`worktree.proto`) | idem |
| `J13_MIG` | **0018** | migration suivant `0017_browser.sql` | idem |

Les décalages partent de `+0`. Une case « aucun » n'ajoute rien à ce message.

| Message ou ressource | J13a | J13b | J13c | J13d | J13e | J13f | J13g | J13h | J13i, J13j | Libre après J13 |
|---|---|---|---|---|---|---|---|---|---|---|
| `Request` | `+0`…`+19` | `+20`…`+21` | `+22`…`+35` | `+36`…`+63` | `+64`…`+83` | `+84`…`+97` | `+98`…`+103` | `+104`…`+117` | aucun | `+118` |
| `Response` | `+0`…`+7` | aucun | `+8`…`+15` | `+16`…`+25` | `+26`…`+33` | `+34`…`+39` | `+40`…`+43` | `+44`…`+49` | aucun | `+50` |
| `Event` | `+0`…`+3` | aucun | `+4`…`+6` | `+7`…`+9` | `+10`…`+12` | `+13`…`+15` | `+16` | `+17`…`+19` | aucun | `+20` |
| `AppCommand` | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | `+0` |
| `Error` (champs) | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | aucun | `+0` |
| Migration | `J13_MIG` : **toutes** les tables de J13 | aucune | aucune | aucune | aucune | aucune | aucune | aucune | aucune | `J13_MIG+1` |

**La même table en nombres** (fait foi) :

| Message ou ressource | J13a | J13b | J13c | J13d | J13e | J13f | J13g | J13h | Libre après J13 |
|---|---|---|---|---|---|---|---|---|---|
| `Request` | 514…533 | 534…535 | 536…549 | 550…577 | 578…597 | 598…611 | 612…617 | 618…631 | 632 |
| `Response` | 248…255 | — | 256…263 | 264…273 | 274…281 | 282…287 | 288…291 | 292…297 | 298 |
| `Event` | 102…105 | — | 106…108 | 109…111 | 112…114 | 115…117 | 118 | 119…121 | 122 |
| `AppCommand` | — | — | — | — | — | — | — | — | 30 |
| `Error` (champs) | — | — | — | — | — | — | — | — | 11 |
| `ProjectSettings`, `ProjectSettingsSet` | — | — | — | — | — | — | — | — | 33, 22 |
| Migration | `0018_automations.sql` (toutes les tables de J13) | — | — | — | — | — | — | — | `0019` |

J13i et J13j (dépôts `nyris-android`, `nyris-ios`) ne numérotent rien : ils lisent `proto/` à une étiquette du dépôt
principal ; un manque découvert par une app s'ajoute par un amendement au plan du dépôt principal qui possède la
capacité, dans son bloc.

**Noms des cases de J13a en nombres** (tâche 1) : `Request` 514 `automation_list`, 515 `automation_get`, 516
`automation_create`, 517 `automation_update`, 518 `automation_remove`, 519 `automation_grant`, 520 `automation_grant_review`,
521 `automation_pause`, 522 `automation_run_now`, 523 `automation_run_cancel`, 524 `automation_runs_list`, 525
`needs_you_list`, 526 `needs_you_answer`, 527 `outbound_hold_answer`, 528 `automation_limits_get`, 529
`automation_limits_set`, 530–533 réserve ; `Response` 248 `automations`, 249 `automation`, 250 `automation_runs`, 251
`needs_you`, 252 `automation_limits`, 253 `grant_review`, 254–255 réserve ; `Event` 102 `automations_changed`, 103
`needs_you_changed`, 104 `automation_runs_changed`, 105 réserve. Les noms des blocs suivants sont arrêtés par leur plan
(J13b : réserve sans nom ; J13c et J13d : leur tâche 1).

**Champs ajoutés à des messages de J0 à J12** (fichiers `chat.proto`, `cli.proto`, `project.proto`, …) : une dizaine par
plan, après celles de J12 (200–319) : J13a 320–329, J13b 330–339, J13c 340–349, J13d 350–359, J13e 360–369, J13f
370–379, J13g 380–389, J13h 390–399 ; libre après J13 : 400. Un message **neuf** dans un fichier de J0 à J12 va dans une
section `// J13x` à la fin du fichier, champs 1–19.

**Messages créés par un plan J13** (dans `automations.proto` et `bots.proto`) : le plan créateur prend 1–29 ; un autre
plan qui y ajoute un champ prend sa dizaine : J13b 30–39, J13c 40–49, J13d 50–59, J13e 60–69, J13f 70–79, J13g 80–89,
J13h 90–99. Un message qui dépasserait se découpe en sous-messages (`AutomationSpec` porte `AgentChoice`, `Target`,
`Precheck`, `Trigger`). **Empreintes stables** : proto3 n'encode pas un champ à sa valeur par défaut ; un champ ajouté
plus tard et laissé vide ne change donc pas l'encodage `prost` d'une définition déjà accordée. C'est ce qui garde
`skipped_unconfirmed` juste d'un plan à l'autre ; un plan qui ajoute un champ à `AutomationSpec` ne lui donne jamais de
valeur par défaut non vide.

**Fichiers de contrat** : `automations.proto` (créé ici ; sections `// J13a`, `// J13b`, `// J13c`, `// J13h`) ;
`bots.proto` (créé ici, en-tête seul ; sections `// J13d`, `// J13e`, `// J13f`, `// J13g`) ; sections `// J13a` de
`chat.proto` (énumération `ChatRole`).

> **Amendement (pré-vol J13, C7)** : ces deux fichiers sont les seuls fichiers de contrat neufs de J13 (spec décision
> 33). Les messages de J13f et de J13g vont dans `bots.proto`, sections `// J13f` et `// J13g` ; ceux de J13h dans
> `automations.proto`, section `// J13h`. Là où J13f, J13g ou J13h écrivent `connectors.proto` ou `workflows.proto`,
> lire ces sections. La règle de numérotation ne change pas (un message créé par J13f prend 1–29).

**Capacités** (spec §3) : `automations.v1` J13a (`CAP_AUTOMATIONS`), `automations.triggers.v1` J13c
(`CAP_AUTOMATION_TRIGGERS`), `bots.v1` J13d (`CAP_BOTS`), `bots.routines.v1` J13e (`CAP_BOT_ROUTINES`), `connectors.v1`
J13f (`CAP_CONNECTORS`), `connectors.slack.v1` et `connectors.imessage.v1` J13g (`CAP_CONNECTORS_SLACK`,
`CAP_CONNECTORS_IMESSAGE`), `workflows.v1` et `triage.v1` J13h (`CAP_WORKFLOWS`, `CAP_TRIAGE`). J13b n'en ajoute pas : la
page suit `automations.v1`.

**Codes d'erreur** (chaînes de `Error.code`, spec §5.33), par plan propriétaire (il les ajoute à `exit_for` de
`crates/nyris-cli/src/output.rs`) :
- J13a : `automation_not_found`, `run_not_found`, `schedule_invalid`, `schedule_too_frequent`, `grant_required` (3),
  `grant_stale`, `full_access_untrusted_trigger`, `extra_args_refused`, `precheck_timeout`, `role_read_only`,
  `outbound_held` (3), `hidden_characters`, `not_in_this_release`, `agent_unsupported_role` ;
- J13c : `webhook_not_found`, `webhooks_closed`, `token_file_unsafe` ;
- J13d : `bot_not_found`, `bot_handle_taken`, `bot_paused`, `bots_disabled`, `bot_self`, `bot_request_type`,
  `bot_request_worker`, `item_not_found`, `bot_relay_depth` ;
- J13f : `access_denied`, `connector_not_found`, `connector_env_missing`, `connector_auth_failed`, `connector_conflict`,
  `connector_rate_limited` ;
- J13g : `connector_host_refused` ;
- J13h : `workflow_invalid`, `workflow_cycle`, `triage_not_found`.

Réutilisés : `confirmation_required` (3) et `plan_approval_required` (3) de J8a, `worker_limit` (J10b), `curl_missing`,
`curl_too_old` (J10e), `net_address_refused` (J12h), `human_required` (J11a1), `capability_missing` (J8a),
`invalid_argument`.

**Portées** (`(nyris.scope)` de J11a1, posée par chaque plan sur chacune de ses variantes). Règle de J13 (spec §5.33,
§5.30) : lectures et listes → `SCOPE_READ` ; créer, modifier, exécuter, annuler, éléments, posts, `SlackCall` →
`SCOPE_CONTROL` ; réponses « Oui une fois » / « Non » aux cartes → `SCOPE_CONTROL_HUMAN_KIND` ; requêtes marquées
« (humain) » (accorder, ajouter à « qui peut demander », connecter) → `SCOPE_HUMAN_GESTURE` ; `WebhookListenSet` et les
plafonds → `SCOPE_LOCAL_ONLY`.

**Règles de la table** (celles de J8a, J10a, J11a1, J12a) :
- Un plan qui manque de place dans son bloc s'arrête et le signale ; il ne déborde jamais sur le bloc d'un autre.
- Chaque plan écrit ses messages dans sa section commentée ; les `import` s'ajoutent en tête par ordre alphabétique.
- Si un plan amont a pris l'un de ces numéros à sa fusion (le pré-vol de J12 peut encore bouger la fin de J12), la
  tâche 1 du plan renumérote dans son bloc et met à jour **cette** table avant tout le reste.
- À la fusion de deux plans parallèles, le second fusionné garde les lignes des deux dans `daemon.proto`,
  `automations.proto`, `bots.proto`, `crates/nyris-cli/src/main.rs`, `output.rs` (`exit_for`), `commands.rs`,
  `keymap/defaults.rs`, `server.rs` (`dispatch`, `mutates`), le `match` des portées, `docs/features.md` et
  `THIRD_PARTY_NOTICES.md` (règle de J6, spec §7 ; C19 du pré-vol J12).

## Règles du coordinateur (sécurité, valables pour tout J13)

0. **Qui appelle.** Chaque requête de J13 venue de la CLI porte `nyris.v1.Caller caller` (J10a) ; le démon en tire
   `orch::caller::resolve(state, conn, &caller)` → `Principal`. Le **rôle** d'un chat appelant se lit par
   `PeerIdentity.chat_id` (J10a T3) puis `chats.role` : il ne vient jamais du client. Propriétaire : **tâche 7**
   (`role_of(state, conn) -> Option<ChatRole>`).
1. **Gestes humains** (spec §5.30) : accorder (`AutomationGrant`, `BotGrant`, `WorkflowGrant`), « Exécuter maintenant »
   une version accordée en accès complet, ajouter à « qui peut demander », connecter ou retirer un connecteur, détacher
   un webhook Telegram, `ChatTrust` → `human_gesture(state, conn, method)` (J10a T7, J11a1 T6 sur le lien), sinon
   `confirm::refusal(conn)` (`confirmation_required` en local, sortie 3 ; `human_required` sur le lien). **`--yes` et
   `--approve` n'accordent jamais** ; un terminal marqué échoue toujours au test humain. Propriétaire : **tâche 5**.
2. **Accord lié à ce qui a été montré.** Une requête d'accord porte `{ id, digest }` ; le démon recalcule l'empreinte
   (contenus compris) et rend `grant_stale` si elle diffère. **Toute écriture d'une définition efface l'accord**, dans la
   même transaction. Propriétaires : **tâches 4 et 5**.
3. **Profil fermé.** Tout chat de rôle `run`, `conversation`, `look_around`, `reply_only` part par
   `profile::closed(…)` (tâche 8) et répond à ses demandes de permission par `broker::decide` (tâche 7). Aucun autre
   chemin ne lance un chat sans humain. Aucun chat ni aucune exécution portant un `bot_id` ne tourne en accès complet.
4. **Texte de tiers encadré.** Toute entrée de tiers rendue à un agent passe une seule fois par l'en-tête d'expéditeur de
   J10 puis `nyris_runtime::review::wrap_untrusted_as(&source, …)` (J8b). Propriétaire : **tâche 6** (`frame_input`).
5. **Rien ne sort sans le filtre.** Tout texte que Nyris publie hors de Nyris pour un chat sans humain ou un bot passe
   `outbound::guard` (tâche 12) ; une correspondance retient le message. Propriétaire : **tâche 12**.
6. **Plafonds de l'app seule** : `AutomationLimitsSet` n'est servi qu'à une connexion `Desktop` effective, sinon
   `confirm::refusal`. Propriétaire : **tâche 10**.
7. **Répondre à une carte est humain**, en local aussi : `NeedsYouAnswer` et `OutboundHoldAnswer` d'une connexion locale
   non `Desktop` → `confirmation_required` (forme de `approvals::answer` de J10c) ; sur le lien, la portée
   `SCOPE_CONTROL_HUMAN_KIND`. Un agent ne répond jamais à sa propre carte. Propriétaire : **tâche 12**.

> **Amendement (pré-vol J13, C19)** : dans J13e ∥ J13f et J13g ∥ J13h, le second fusionné garde les lignes des deux
> dans `daemon.proto`, `bots.proto`, `automations.proto`, `server.rs`, `crates/nyris-cli/src/{main.rs,bot.rs,output.rs}`
> (`exit_for`), `crates/nyris-runtime/src/lib.rs`, `bots/{needs_you.rs,preamble.rs}`, `THIRD_PARTY_NOTICES.md` et
> `docs/features.md` (l. 738 : les deux notes), et ajoute les deux écarts aux comptes de `every_command_is_wired` (J8c).

## Carte du parallélisme

Ordre : **(1 → 2) → (voie P : 3 → 4 → 5 → 9 ∥ voie E : 6 → 7 → 8 → 10 → 11 → 12) → 13 → 14 → 15.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2 | `proto/nyris/v1/{automations.proto,bots.proto,daemon.proto,chat.proto,cli.proto,project.proto}`, `nyris-protocol/{build.rs,src/lib.rs}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{server.rs,db.rs}`, `nyris-cli/src/output.rs`, migration, `tests/db.rs` |
| 2 | **P** (planning, définitions) | 3, 4, 5, 9 | `nyris-runtime/src/{schedule.rs,automations.rs}`, `nyris-daemon/src/automations/{spec.rs,digest.rs,grant.rs,snapshots.rs,watch.rs}`, `db/automations.rs`, `confirm.rs` |
| 2 | **E** (exécutions) | 6, 7, 8, 10, 11, 12 | `nyris-daemon/src/automations/{timer.rs,runner.rs,broker.rs,profile.rs,caps.rs,precheck.rs,needs_you.rs}`, `outbound/*`, `chat/*`, `tests/automations.rs` |
| 3 | seule | 13, 14, 15 | `nyris-cli/src/{automations.rs,later.rs,main.rs}`, guide, `upkeep/*`, `activity_feed.rs`, notices, `features.md` |

Les deux voies tiennent dans **un seul agent lourd** (spec : « dans le même agent ») ; P avant E si l'agent les fait en
série, et l'ordre 1 à 15 vaut tel quel.

**Fichiers que J13a crée :** `proto/nyris/v1/{automations.proto,bots.proto}` ;
`crates/nyris-runtime/src/{schedule.rs,automations.rs}` ; `crates/nyris-daemon/src/automations/{mod.rs,spec.rs,digest.rs,
grant.rs,snapshots.rs,timer.rs,runner.rs,broker.rs,profile.rs,watch.rs,caps.rs,precheck.rs,needs_you.rs}`,
`crates/nyris-daemon/src/outbound/{mod.rs,filter.rs,holds.rs}`, `crates/nyris-daemon/src/db/automations.rs`,
`crates/nyris-daemon/migrations/0018_automations.sql`, `crates/nyris-daemon/tests/automations.rs` ;
`crates/nyris-cli/src/{automations.rs,later.rs}`, `crates/nyris-cli/tests/automations.rs`,
`crates/nyris-cli/guides/nyris-cli/automations.md`.

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J13a. **Les plans J13b à J13j les reprennent toutes.**

**Protocole et données**
- Numéros : la table ci-dessus (le nombre fait foi). « **Protocole additif**, deux fichiers neufs importés par
  `daemon.proto` : `proto/nyris/v1/automations.proto` […] et `proto/nyris/v1/bots.proto` ». « Sans [la capacité], l'app
  masque les pages et la CLI refuse avec la phrase de J8a (« Ce démon ne gère pas <capacité> … ») ; les apps mobiles
  lisent les capacités de chaque hôte. »
- « une seule migration pour tout J13 » ; écritures par la `WriteGate` (`mutates()` de `server.rs`). « **Aucun secret en
  base** : jetons par le chemin de leur fichier ou le nom de leur variable, clé de webhook par son empreinte, messages
  retenus masqués. » « la ligne d'exécution garde l'état, les instants, le chat, l'espace, l'usage […] et un titre ; la
  réponse se lit dans l'historique du chat (J7), jamais copiée en base ».
- Messages du démon en anglais (convention) ; textes d'interface, de la CLI, des cartes et du résumé d'accord en
  français ; direction Atelier, un seul accent ambre `#e0a458` (jetons de J1, jamais une couleur écrite en dur),
  « réservé au focus, à la pastille « Besoin de vous », aux cartes d'accord et à « Accès complet » » ; états
  d'exécution « par icône et mot, jamais la seule couleur ».

**Accord et permissions** (règles 1, 2, 5)
- « rien ne tourne seul sans un **accord humain lié à l'empreinte de la définition exacte** ; toute modification efface
  l'accord » ; « empreinte différente de l'accord → l'exécution n'est pas lancée (`skipped_unconfirmed`), jamais
  rétrogradée à un niveau plus bas ».
- « une définition dont un déclencheur porte une entrée de tiers […] ne peut pas demander l'accès complet : refus à
  l'écriture (`full_access_untrusted_trigger`) » ; « aucun chat ni aucune exécution qui porte un `bot_id` ne tourne en
  accès complet » ; « un agent qui n'en a pas [de mode d'approbation] compte comme « Accès complet » partout dans J13 ».
- « **Nyris ne répond jamais « Oui » à la place de l'humain ; il ne répond « Non » que par politique** ».
- Profil fermé (Claude) : « `--setting-sources` sans `user` ni `local` ; la source `project` est gardée **seulement quand
  le dossier de travail est celui du bot** » ; « `--settings <fichier écrit par Nyris>` porte ses règles `deny` » ;
  « `--strict-mcp-config` avec une configuration vide ; `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1` ; jamais « Modifications
  acceptées » quand le dossier de travail est celui d'un bot ». Environnement : « liste blanche (`PATH` capturé à
  l'accord, `HOME`, `LANG`, `TERM`, mandataire, certificats, variables propres à Nyris) ; `NODE_OPTIONS`, `DYLD_*`,
  `LD_*`, `ANTHROPIC_*`, `CLAUDE_*` et `CODEX_*` sont retirées, sauf celles que Nyris pose lui-même ».
- Codex : « En `look_around`, il tourne seulement en `--sandbox read-only` avec `approval_policy=never` […] En
  `reply_only`, rôle sans outils, seul Claude tourne […] En `run` et `conversation`, Codex tourne en `--sandbox
  read-only` avec `approval_policy=on-request` ».
- « sans confiance de chat du dépôt (J7 §5.15 `ChatTrust`), ou si son empreinte a changé […], l'exécution n'est pas
  lancée : saut `skipped_untrusted` et carte « Faire confiance à ce dépôt » ; une exécution n'accorde jamais
  `ChatTrust` ».

**Plafonds** (§5.6, défauts) : 3 exécutions sans humain vivantes (attente 30 min puis `skipped_busy`) ; 1 par
automatisation ; 24 par automatisation et par jour ; 60 par bot et par jour ; 4 chats de conversation vivants par bot ;
30 min par exécution (4 h au plus), attente humaine non comptée ; 2 000 000 jetons par exécution ; 5 USD par automatisation
et par jour, 10 USD par bot ; fenêtre d'usage 80 % ; 10 messages entrants par demandeur par 10 min, 50 par jour ; 30
messages sortants par bot et par connecteur et par heure ; 30 appels par webhook et par heure. « chaque exécution et
chaque chat de bot sans humain compte dans `orchestration.maxLiveWorkers` ».

**Réseau et jetons** : toute requête HTTP sortante par l'appel `curl` gardé (`net/curl.rs`, J12h) ou `net::fetch` ;
« tout morceau non fiable placé dans un argument `--expand-*` […] est restreint à `[A-Za-z0-9_./-]` ou ses `{{` sont
échappés en `\{{` ». Jetons des connecteurs dans un fichier `0600` créé par le propriétaire, lu par `curl --variable
NOM@<fichier>` ; « il refuse le fichier (`token_file_unsafe`) s'il n'est pas en `0600`, n'appartient pas à
l'utilisateur ou est un lien symbolique ».

**Sortie de la CLI** : règles de J8 décision 4 (objets nus, codes 0, 1, 2, 3, 124) ; « Tout accord ou geste humain
demandé par un agent sort avec 3 ». `create` et `edit` rendent l'identifiant et `"grant": "pending"`.

**Dépendances et licences** : aucun crate neuf ; un crate rendu direct l'est à la version du lock, licence contrôlée par
`nice -n 10 cargo tree -p nyris-daemon -e normal --prefix none --format '{p} {l}' | sort -u` (MIT, Apache-2.0, BSD,
ISC, Zlib, Unicode, alternative `OR` qui en contient une ; un crate GPL, LGPL ou AGPL arrête la tâche).

**Machine et tests**
- Tout processus long sous `nice -n 10` ; `cargo … -j 3` ; tests `-- --test-threads=3` ; au plus deux agents lourds ;
  aucun implémenteur ne lance `nyris-app` ni `Nyris.app` ; aucun processus laissé derrière soi ; `uptime` avant une
  construction neuve.
- Avant tout test du démon : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` (plus `-p nyris-fake-forge
  -p nyris-fake-tracker` quand le test les lance). Tests au démon réel avec `NYRIS_REQUIRE_DAEMON_TESTS=1` ; `HOME` et
  `NYRIS_HOME` temporaires ; attente d'un état réel, jamais de `sleep` fixe ; délais par horloge simulée
  (`tokio::time::pause`) et horloge murale injectée (`Clock` de la tâche 6).
- Agents simulés seulement : faux `claude` de J7a/J7b (`tests/fixtures/chat/fake-claude.sh`, `$FAKE_DIR/argv-<k>.txt`),
  faux Codex de J7c (`$FAKE_DIR/thread.json`), faux pair ACP de J7e ; aucun agent réel, aucun réseau hors de la boucle
  locale.
- Portes par tâche : `cargo fmt --all` ; `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` ;
  démon touché : `nice -n 10 cargo clippy -j 3 -p nyris-daemon --target x86_64-pc-windows-msvc --all-targets -- -D
  warnings`.
- Commits : `git add <fichiers>` puis `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit --
  <fichiers>`, message en français ; jamais `git add -A`.
- Aucun code GPL lu ; Orca seulement dans son clone MIT ; jamais `~/Library/Application Support/orca`, `~/.claude`,
  `~/.codex`, `~/.ssh`, `~/Library/Messages` ni un identifiant. Une vérification de `claude --help` se fait avec un
  `HOME` jetable (`env -i PATH="$PATH" HOME="$(mktemp -d)" claude --help`).

## Review Focus

1. **Un agent qui s'accorde lui-même** : un chat lance `nyris automations create` puis `grant` (avec `--yes`, `--json`,
   depuis un terminal marqué), ou répond à sa propre carte par `NeedsYouAnswer`, ou écrit `SOUL.md`/une skill/le script de
   prévérification entre l'affichage de la modale et le clic : rien n'est accordé ni répondu, sortie 3 ou `grant_stale`.
   → tâche 5 (`grant_from_agent_exits_3`, `grant_stale_on_write_between`), tâche 12 (`agent_cannot_answer_own_card`).
2. **Une heure qui n'existe pas ou existe deux fois** (passage à l'heure d'été à 2:30, retour à l'heure d'hiver à 2:30,
   Europe/Paris ; machine qui dort une nuit puis se réveille) : 2:30 absent court à 3:00, 2:30 double court une fois,
   une seule occurrence rattrapée, les autres comptées. → tâche 3 (`dst_gap_slides`, `dst_fold_once`), tâche 6
   (`wake_after_sleep_runs_once`).
3. **Un environnement piégé** (`NODE_OPTIONS=--require /tmp/x.js`, `DYLD_INSERT_LIBRARIES`, `CLAUDE_CONFIG_DIR`,
   `ANTHROPIC_BASE_URL` dans l'environnement de connexion, `claude` posé plus tôt dans le `PATH` après l'accord,
   `~/.zshrc` qui écrit un fichier) : rien de cela n'atteint le chat ni la prévérification. → tâche 8
   (`closed_profile_env`), tâche 9 (`agent_binary_moved_unconfirmed`), tâche 11 (`precheck_no_startup_files`).
4. **Un secret déguisé dans une sortie** : la valeur d'une variable de jeton au décalage 1 dans un base64 plus long, en
   base64url, en hexadécimal majuscule, en encodage URL, coupée par la découpe en messages : retenue, la base ne garde
   que la version masquée. → tâche 12 (`filter_encodings`, `held_row_has_no_value`).
5. **Une permission que le courtier ne doit jamais donner** : `run` qui demande `Bash(rm -rf ~)`, `reply_only` qui
   appelle un outil, `look_around` qui lance `gh api -X POST` ou `git -c core.pager=sh log`, un chat de bot lancé en
   « Modifications acceptées » : carte et attente, chat arrêté, refus ; aucun « Oui ». → tâche 7
   (`broker_never_allows_outside_look_around`, `reply_only_tool_stops_chat`), tâche 8 (`bot_folder_never_accept_edits`).

---

### Task 1 : contrat `automations.proto` (bloc J13a), `bots.proto` vide, capacité, codes, rôle des chats, portées (seule)

**Files :** Create `proto/nyris/v1/{automations.proto,bots.proto}` ; Modify `proto/nyris/v1/{daemon.proto,chat.proto,
cli.proto,project.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/output.rs` ; Test : `#[cfg(test)]` de
`nyris-protocol/src/lib.rs`, `client.rs`, `server.rs`, `output.rs`.

**Interfaces :**
- Consumes : `Caller` (`orchestration.proto`, J10a), `Permission`, `AgentLaunch` (`agent.proto`, J6b), `Error`
  (`worktree.proto`), `scope.proto` (J11a1), `require` du client, `CAPABILITIES`, `dispatch`, `mutates`, `exit_for`.
- Produces :
  - `automations.proto` (`package nyris.v1` ; `import "nyris/v1/agent.proto"; import "nyris/v1/chat.proto"; import
    "nyris/v1/orchestration.proto";` ;
    en-tête : capacités `automations.v1`, `automations.triggers.v1`, `workflows.v1`, `triage.v1`, crédit Orca, règle des
    sections et des dizaines), section `// J13a` :
    - `AgentChoice { string agent = 1; string model = 2; string effort = 3; Permission level = 4; repeated string
      extra_args = 5; }` ;
    - `Target { string host = 1; string workspace = 2 /* sélecteur de J8 */; string project = 3; bool per_run = 4;
      string base_branch = 5; }` (cible vide avec `AutomationSpec.bot_id` = le dossier du bot) ;
    - `Schedule { string preset = 1 /* hourly|daily|weekdays|weekly */; string time = 2 /* HH:MM */; string day = 3;
      string cron = 4; string rrule = 5; }` ; `Once { int64 by_ms = 1; }` ;
    - `Trigger { oneof kind { Schedule schedule = 1; Once once = 2; } }` (J13c ajoute 40–49, J13e 60–69, J13f 70–79) ;
    - `Precheck { string command = 1; uint32 timeout_s = 2; }` ;
    - `OwnLimits { uint32 runs_per_day = 1; uint32 run_minutes = 2; uint64 tokens_per_run = 3; double usd_per_day = 4; }`
      (chacun ≤ la borne du démon ; 0 = celle du démon) ;
    - `AutomationSpec { string name = 1; string prompt = 2; AgentChoice agent = 3; Target target = 4; repeated Trigger
      triggers = 5; Precheck precheck = 6; bool reuse_session = 7; string timezone = 8; uint32 grace_minutes = 9; string
      results_to = 10; OwnLimits limits = 11; string bot_id = 12; string workflow_id = 13; }` ; **le bot d'une
      définition est `AutomationSpec.bot_id`, seul champ qui le porte** : `full_access_refusal`, `contents_of`, la
      colonne `automations.bot_id` et toute règle « porte un `bot_id` » lisent ce champ ;
    - `AutomationGrantState { string digest = 1; Permission level = 2; int64 granted_at_ms = 3; string granted_by = 4; }` ;
    - `AutomationRun { string id = 1; string automation_id = 2; uint32 number = 3; string trigger = 4; string status = 5;
      string waiting_on = 6; string chat_id = 7; string workspace_id = 8; int32 precheck_exit = 9; string
      precheck_output = 10; uint64 tokens_in = 11; uint64 tokens_out = 12; double cost_usd = 13; string title = 14;
      string error_code = 15; int64 created_at_ms = 16; int64 started_at_ms = 17; int64 ended_at_ms = 18; string
      input_summary = 19; }` (statuts et sauts : chaînes du §5.5) ;
    - `Automation { string id = 1; AutomationSpec spec = 2; string digest = 3; AutomationGrantState grant = 4 /* absent
      = en attente */; bool paused = 5; string paused_reason = 6; int64 next_run_at_ms = 7; AutomationRun last_run = 8;
      string author = 9 /* « Codex · chat 12 » */; int64 created_at_ms = 10; int64 updated_at_ms = 11; string
      full_access_refusal = 12 /* raison en français, vide si permis */; }` ;
    - requêtes : `AutomationList { string host = 1; string bot_id = 2; }` ; `AutomationGet { string id = 1; }` ;
      `AutomationCreate { AutomationSpec spec = 1; Caller caller = 2; }` ; `AutomationUpdate { string id = 1;
      AutomationSpec spec = 2; Caller caller = 3; }` ; `AutomationRemove { string id = 1; Caller caller = 2; }` ;
      `AutomationGrant { string id = 1; string digest = 2; Caller caller = 3; }` ; `AutomationGrantReview { string id =
      1; }` ; `AutomationPause { string id = 1; bool paused = 2; Caller caller = 3; }` ; `AutomationRunNow { string id =
      1; Caller caller = 2; }` ; `AutomationRunCancel { string run_id = 1; Caller caller = 2; }` ;
      `AutomationRunsList { string automation_id = 1; uint32 limit = 2; int64 before_ms = 3; }` ;
    - `GrantFileDiff { string path = 1; string unified = 2 /* vide si binaire ou trop gros */; uint64 old_size = 3;
      uint64 new_size = 4; string change = 5 /* added|removed|changed */; }` ; `GrantReview { string id = 1; string kind
      = 2 /* automation|bot|workflow */; string digest = 3; string summary = 4 /* texte du démon, français */; Permission
      level = 5; bool real_full_access = 6; repeated string warnings = 7; repeated GrantFileDiff files = 8; string
      spec_diff = 9; string author = 10; }` ;
    - « Besoin de vous » : `NeedsYouCard { string id = 1; string kind = 2 /* grant|permission|question|trust|held|
      settings|character|access|bot_proposal */; string title = 3; string detail = 4; string automation_id = 5; string
      run_id = 6; string chat_id = 7; string item_id = 8 /* élément de chat J7b */; string bot_id = 9; int64
      created_at_ms = 10; repeated string choices = 11 /* allow_once|deny|answer|send_masked|discard|open */; uint32
      count = 12; }` ; `NeedsYouList { string bot_id = 1; }` ; `NeedsYou { repeated NeedsYouCard cards = 1; }` ;
      `NeedsYouAnswer { string card_id = 1; string choice = 2; string message = 3; repeated QuestionAnswer answers = 4;
      }` (`QuestionAnswer` de J7b) ; `OutboundHoldAnswer { string hold_id = 1; bool send_masked = 2; }` ;
    - plafonds : `AutomationLimits { uint32 max_live_runs = 1; uint32 runs_per_automation_day = 2; uint32
      runs_per_bot_day = 3; uint32 live_conversations_per_bot = 4; uint32 run_minutes = 5; uint64 tokens_per_run = 6;
      double usd_per_automation_day = 7; double usd_per_bot_day = 8; uint32 usage_window_percent = 9; uint32
      inbound_per_10min = 10; uint32 inbound_per_day = 11; uint32 outbound_per_hour = 12; uint32 webhook_calls_per_hour =
      13; }` ; `AutomationLimitsGet {}` ; `AutomationLimitsSet { AutomationLimits limits = 1; }` ;
    - réponses : `Automations { repeated Automation items = 1; }` ; `AutomationRuns { repeated AutomationRun runs = 1;
      }` ; événements : `AutomationsChanged { repeated string ids = 1; }` ; `NeedsYouChanged { uint32 open = 1; }` ;
      `AutomationRunsChanged { string automation_id = 1; repeated string run_ids = 2; }` ;
    - sections vides `// J13b`, `// J13c`, `// J13h`.
  - `bots.proto` : `package nyris.v1` ; en-tête (capacités `bots.v1`, `bots.routines.v1`, `connectors.v1`,
    `connectors.slack.v1`, `connectors.imessage.v1`, règle des sections) ; sections vides `// J13d`, `// J13e`,
    `// J13f`, `// J13g`.
  - `chat.proto`, section `// J13a` : `enum ChatRole { CHAT_ROLE_HUMAN = 0; CHAT_ROLE_HOME = 1; CHAT_ROLE_CONVERSATION
    = 2; CHAT_ROLE_RUN = 3; CHAT_ROLE_LOOK_AROUND = 4; CHAT_ROLE_REPLY_ONLY = 5; CHAT_ROLE_WORKER = 6; }` ;
    `ChatCreate.role = 320`, `ChatCreate.bot_id = 321`, `ChatCreate.run_id = 322` ; `Chat.role = 320`, `Chat.bot_id =
    321`, `Chat.run_id = 322`.
  - `cli.proto` : `ConfirmHuman.grant = 320` (`GrantReview`, `import "nyris/v1/automations.proto";`).
  - `project.proto` : `Workspace.created_by_run = 320` (`string`).
  - `daemon.proto` : `import "nyris/v1/automations.proto"; import "nyris/v1/bots.proto";` ; variantes 514–529, 248–253,
    102–104 aux noms de la table ; portées : `SCOPE_READ` pour 514, 515, 520, 524, 525, 528 ; `SCOPE_CONTROL` pour 516,
    517, 518, 521, 522, 523 ; `SCOPE_CONTROL_HUMAN_KIND` pour 526, 527 ; `SCOPE_HUMAN_GESTURE` pour 519 ;
    `SCOPE_LOCAL_ONLY` pour 529. `automation_grant_review` rend `grant_review` (253).
  - `nyris-protocol` : `pub const CAP_AUTOMATIONS: &str = "automations.v1";` ; `build.rs` compile les deux fichiers.
  - `client.rs` : une méthode par requête du bloc (`automation_create(&self, req: v1::AutomationCreate) ->
    Result<v1::Automation, ClientError>`, `automation_grant(&self, id: &str, digest: &str, caller: v1::Caller) ->
    Result<v1::Automation, _>`, `automation_grant_review(&self, id: &str) -> Result<v1::GrantReview, _>`,
    `needs_you_answer(&self, req: v1::NeedsYouAnswer) -> Result<(), _>`, …), chacune `require(CAP_AUTOMATIONS)`.
  - `server.rs` : `CAPABILITIES` gagne `CAP_AUTOMATIONS` ; bras `unsupported` (« not yet ») jusqu'à leur tâche ;
    `mutates()` gagne 516–519, 521–523, 526, 527, 529 ; un `ChatCreate` dont `role` n'est pas `CHAT_ROLE_HUMAN` venu d'un
    client → `invalid_argument` (« the chat role is set by Nyris »).
  - `output.rs` : `exit_for` rend 3 pour `grant_required`, `outbound_held` ; 1 pour les autres codes de J13a.
  - test `sensitive_requests_classified` (J11a1, règle C3 du pré-vol J11, C2 du pré-vol J12) : une ligne par variante
    neuve avec sa portée ; **chaque tâche 1 de J13c à J13h fait de même** pour son bloc.
- [ ] **Step 0 : numéros libres.** `grep -n` de chaque numéro dans `daemon.proto` (`Request` 514–533, `Response` 248–255,
  `Event` 102–105) ; champs 320–322 libres dans `ChatCreate`, `Chat`, `ConfirmHuman`, `Workspace` ; `scope.proto`,
  `Caller`, `QuestionAnswer`, `Permission` présents. Un numéro pris → renuméroter dans le bloc et mettre à jour la table
  de ce plan avant tout le reste.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `automation_messages_roundtrip` (`AutomationSpec` complet à deux déclencheurs, `GrantReview` à
    deux fichiers → identiques) ; `j13a_requests_scoped` (519 → `SCOPE_HUMAN_GESTURE`, 526 et 527 →
    `SCOPE_CONTROL_HUMAN_KIND`, 529 → `SCOPE_LOCAL_ONLY`, 514 → `SCOPE_READ`) ; `spec_default_fields_not_encoded`
    (`AutomationSpec` sans `bot_id` ni `workflow_id` : l'encodage ne contient pas les tags 12 et 13).
  - `client.rs` : `automation_methods_need_cap` (faux démon sans `automations.v1` → `unsupported`, aucune trame envoyée).
  - `server.rs` : `hello_ack_announces_automations` ; `automation_writes_go_through_gate` ;
    `client_cannot_set_chat_role` (`ChatCreate { role: RUN }` d'une connexion `Cli` → `invalid_argument`).
  - `output.rs` : `j13a_exit_codes` (`grant_required`, `outbound_held` → 3 ; `grant_stale`, `schedule_invalid` → 1).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -p nyris-cli --
  --test-threads=3 automation_ j13a_ hello_ack_announces_automations client_cannot_set spec_default` → FAIL.
- [ ] **Step 3 :** écrire les deux fichiers, les champs, la constante, les méthodes, les bras, `exit_for`.
- [ ] **Step 4 :** même commande → PASS ; `every_request_has_explicit_scope` et `sensitive_requests_classified` (J11a1) verts ; clippy du workspace et
  clippy Windows du démon.
- [ ] **Step 5 :** `git add` puis commit « protocole : automations.proto, bots.proto, capacité automations.v1, rôle des
  chats ».

### Task 2 : migration de J13 (toutes les tables) (seule)

**Files :** Create `crates/nyris-daemon/migrations/0018_automations.sql` ; Modify `crates/nyris-daemon/src/db.rs`
(`MIGRATIONS` gagne `(18, include_str!("../migrations/0018_automations.sql"))`) ; Test : `crates/nyris-daemon/tests/db.rs`.

**Interfaces :**
- Consumes : `workspaces` (J3a), `chats` (J7a), `daemon_settings` (J5a), `PRAGMA foreign_keys = ON`.
- Produces (spec §5.32 et écarts de l'en-tête ; dates en millisecondes Unix ; identifiants `TEXT` ; booléens `INTEGER`
  0/1 ; aucun secret, aucune réponse d'agent) :
  - `automations (id TEXT PRIMARY KEY, name TEXT NOT NULL, spec BLOB NOT NULL, digest TEXT NOT NULL, enabled INTEGER NOT
    NULL DEFAULT 1, paused_reason TEXT, grant_digest TEXT, grant_level TEXT CHECK (grant_level IN
    ('default','accept_edits','full')), granted_at INTEGER, granted_by TEXT, grant_snapshot TEXT, next_run_at INTEGER,
    last_run_at INTEGER, bot_id TEXT REFERENCES bots(id) ON DELETE CASCADE, workflow_id TEXT REFERENCES workflows(id) ON
    DELETE CASCADE, created_by_kind TEXT NOT NULL CHECK (created_by_kind IN ('human','agent','bot','import','nyris')),
    created_by_id TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL, CHECK
    ((grant_digest IS NULL) = (grant_level IS NULL)))` + index `(next_run_at)`, `(bot_id)` ;
  - `automation_runs (id TEXT PRIMARY KEY, automation_id TEXT NOT NULL REFERENCES automations(id) ON DELETE CASCADE,
    number INTEGER NOT NULL, trigger TEXT NOT NULL CHECK (trigger IN ('scheduled','event','webhook','manual','once')),
    event_key TEXT, scheduled_for INTEGER, status TEXT NOT NULL, waiting_on TEXT, chat_id TEXT, workspace_id TEXT,
    grant_digest TEXT, grant_level TEXT, precheck_exit INTEGER, precheck_output TEXT CHECK (length(precheck_output) <=
    4096), tokens_in INTEGER, tokens_out INTEGER, cost_usd REAL, title TEXT, error_code TEXT, input_summary TEXT,
    created_at INTEGER NOT NULL, started_at INTEGER, ended_at INTEGER, UNIQUE (automation_id, number))` + index
    `(automation_id, created_at)`, `(status)` ;
  - `automation_event_cursors (source TEXT NOT NULL, key TEXT NOT NULL, etag TEXT, cursor TEXT NOT NULL DEFAULT '',
    polled_at INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (source, key))` ;
  - `automation_counters (scope TEXT NOT NULL CHECK (scope IN ('automation','bot','requester','webhook','outbound',
    'global')), scope_id TEXT NOT NULL, window TEXT NOT NULL, count INTEGER NOT NULL DEFAULT 0, cost_usd REAL NOT NULL
    DEFAULT 0, tokens INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (scope, scope_id, window))` ;
  - `trigger_events (id TEXT PRIMARY KEY, automation_id TEXT REFERENCES automations(id) ON DELETE CASCADE, source TEXT
    NOT NULL, event_key TEXT NOT NULL, summary TEXT NOT NULL CHECK (length(summary) <= 300), outcome TEXT NOT NULL CHECK
    (outcome IN ('launched','batched','filtered','capped','duplicate','self')), run_id TEXT, received_at INTEGER NOT
    NULL)` + index `(automation_id, received_at)` ;
  - `webhooks (id TEXT PRIMARY KEY, automation_id TEXT NOT NULL REFERENCES automations(id) ON DELETE CASCADE, key_hash
    BLOB NOT NULL CHECK (length(key_hash) = 32), hmac_source TEXT, created_at INTEGER NOT NULL, rotated_at INTEGER)` ;
  - `webhook_calls (id TEXT PRIMARY KEY, webhook_id TEXT NOT NULL REFERENCES webhooks(id) ON DELETE CASCADE, received_at
    INTEGER NOT NULL, delivery_id TEXT, status TEXT NOT NULL CHECK (status IN ('accepted','bad_key','bad_signature',
    'too_large','capped','duplicate','bad_request')), size INTEGER NOT NULL, headers TEXT NOT NULL DEFAULT '{}', body BLOB
    CHECK (length(body) <= 65536), body_hash BLOB, run_id TEXT)` + index `(webhook_id, received_at)` ;
  - `bots (id TEXT PRIMARY KEY, name TEXT NOT NULL CHECK (length(name) <= 64), handle TEXT NOT NULL UNIQUE, folder TEXT,
    host_id TEXT NOT NULL, agent TEXT NOT NULL, model TEXT, effort TEXT, permission TEXT NOT NULL DEFAULT 'default' CHECK
    (permission IN ('default','accept_edits')), paused INTEGER NOT NULL DEFAULT 0, proposed INTEGER NOT NULL DEFAULT 0,
    look_around TEXT NOT NULL DEFAULT '{}', memory_upkeep TEXT NOT NULL DEFAULT '{}', digest TEXT NOT NULL DEFAULT '',
    grant_digest TEXT, granted_at INTEGER, granted_by TEXT, grant_snapshot TEXT, created_at INTEGER NOT NULL)` ;
  - `bot_items (id TEXT PRIMARY KEY, bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE, number INTEGER NOT NULL,
    title TEXT NOT NULL, body TEXT NOT NULL DEFAULT '', status TEXT NOT NULL CHECK (status IN ('planned','in_progress',
    'waiting','needs_you','done','cancelled')), waiting_reason TEXT, assignee_kind TEXT NOT NULL CHECK (assignee_kind IN
    ('owner','bot')), assignee_id TEXT, created_by TEXT NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT
    NULL, UNIQUE (bot_id, number))` ; `bot_item_comments (id TEXT PRIMARY KEY, item_id TEXT NOT NULL REFERENCES
    bot_items(id) ON DELETE CASCADE, author_kind TEXT NOT NULL, author_id TEXT NOT NULL, body TEXT NOT NULL, created_at
    INTEGER NOT NULL)` ; `bot_item_links (item_id TEXT NOT NULL REFERENCES bot_items(id) ON DELETE CASCADE, kind TEXT NOT
    NULL CHECK (kind IN ('dispatch','pr','workspace','conversation','run')), target TEXT NOT NULL, PRIMARY KEY (item_id,
    kind, target))` ;
  - `bot_access (bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE, connector_id TEXT NOT NULL, identity TEXT
    NOT NULL, display TEXT NOT NULL, added_at INTEGER NOT NULL, added_by TEXT NOT NULL, PRIMARY KEY (bot_id,
    connector_id, identity))` ;
  - `bot_groups (id TEXT PRIMARY KEY, name TEXT NOT NULL, created_at INTEGER NOT NULL)`, `bot_group_members (group_id
    TEXT NOT NULL REFERENCES bot_groups(id) ON DELETE CASCADE, bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
    PRIMARY KEY (group_id, bot_id))`, `bot_group_posts (id TEXT PRIMARY KEY, group_id TEXT NOT NULL REFERENCES
    bot_groups(id) ON DELETE CASCADE, author TEXT NOT NULL, body TEXT NOT NULL, mentions TEXT NOT NULL DEFAULT '[]',
    depth INTEGER NOT NULL DEFAULT 0, reply_to TEXT, created_at INTEGER NOT NULL)` ;
  - `bot_suggestions (id TEXT PRIMARY KEY, bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE, title TEXT NOT
    NULL, reason TEXT NOT NULL, action TEXT NOT NULL, state TEXT NOT NULL CHECK (state IN ('open','taken','dismissed')),
    created_at INTEGER NOT NULL)` ; `bot_routine_runs (id TEXT PRIMARY KEY, bot_id TEXT NOT NULL REFERENCES bots(id) ON
    DELETE CASCADE, kind TEXT NOT NULL CHECK (kind IN ('look_around','memory_upkeep','avatar')), slot TEXT, status TEXT
    NOT NULL, chat_id TEXT, started_at INTEGER NOT NULL, ended_at INTEGER)` ;
  - `connectors (id TEXT PRIMARY KEY, bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE, kind TEXT NOT NULL
    CHECK (kind IN ('telegram','slack','github','linear','imessage')), config TEXT NOT NULL DEFAULT '{}', state TEXT NOT
    NULL, last_error TEXT, owner_identity TEXT, cursor TEXT, last_contact_at INTEGER)` ;
  - `conversations (id TEXT PRIMARY KEY, connector_id TEXT NOT NULL REFERENCES connectors(id) ON DELETE CASCADE, place
    TEXT NOT NULL, private INTEGER NOT NULL DEFAULT 0, chat_id TEXT, opened_by TEXT NOT NULL, created_at INTEGER NOT NULL,
    last_turn_at INTEGER)` ; `conversation_messages (id TEXT PRIMARY KEY, conversation_id TEXT NOT NULL REFERENCES
    conversations(id) ON DELETE CASCADE, direction TEXT NOT NULL CHECK (direction IN ('in','out')), external_id TEXT NOT
    NULL, author TEXT, body TEXT, turn INTEGER, created_at INTEGER NOT NULL, CHECK (direction = 'in' OR body IS NULL))` ;
  - `external_writes (connector_kind TEXT NOT NULL, external_id TEXT NOT NULL, created_at INTEGER NOT NULL, PRIMARY KEY
    (connector_kind, external_id))` ;
  - `outbound_holds (id TEXT PRIMARY KEY, source TEXT NOT NULL, target TEXT NOT NULL, masked_body TEXT NOT NULL, reason
    TEXT NOT NULL, bot_id TEXT, created_at INTEGER NOT NULL, decided_at INTEGER, decision TEXT CHECK (decision IN
    ('sent_masked','discarded')))` ;
  - `workflows (id TEXT PRIMARY KEY, path TEXT NOT NULL UNIQUE, digest TEXT NOT NULL, grant_digest TEXT, granted_at
    INTEGER, granted_by TEXT, loaded_at INTEGER NOT NULL, error TEXT)` ; `triage_drafts (id TEXT PRIMARY KEY, chat_id
    TEXT, title TEXT NOT NULL DEFAULT '', body TEXT NOT NULL DEFAULT '', state TEXT NOT NULL, issue_url TEXT, created_at
    INTEGER NOT NULL)` ;
  - `ALTER TABLE workspaces ADD COLUMN bot_id TEXT` ; `ADD COLUMN created_by_run TEXT` ; `ALTER TABLE chats ADD COLUMN
    role TEXT NOT NULL DEFAULT 'human'` ; `ADD COLUMN bot_id TEXT` ; `ADD COLUMN run_id TEXT` (index `chats(run_id)`).
  - Réglages lus dans `daemon_settings` (absents = défaut) : `automations.limits` (JSON d'`AutomationLimits`),
    `bots.enabled` (vrai), `webhooks.listen`, `webhooks.allowPublic`.
  - **Amendement (pré-vol J13, C6)** : `bot_group_members` gagne `chat_id TEXT` après `bot_id` (chat de salle du bot,
    nul jusqu'au premier post, J13e T5) ; `migration_j13_tables` le vérifie. Aucune clé `bots.groupChats` dans
    `daemon_settings` (les clés `bots.*` sont écrites par l'app seule).
- [ ] **Step 1 : tests rouges** (`tests/db.rs`) : `migration_j13_tables` (`PRAGMA table_info` de chaque table → colonnes
  exactement celles ci-dessus, dans l'ordre) ; `migration_from_j12_upgrades` (base à la version 17 avec un espace et un
  chat → 18, lignes intactes, `chats.role = 'human'`) ; `j13_checks` (`grant_level = 'x'`, `trigger = 'x'`, `kind =
  'discord'`, `key_hash` de 31 octets, `grant_digest` sans `grant_level`, `direction = 'out'` avec `body` → refusés) ;
  `automation_cascade` (automatisation supprimée → exécutions, webhooks, appels, événements supprimés).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon --test db -- --test-threads=3` → FAIL.
- [ ] **Step 3 :** écrire la migration (tables référencées d'abord : `bots`, `workflows`, puis `automations`), l'enregistrer.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « démon : migration 0018 de J13, toutes les tables ».

### Task 3 : planning — fonctions pures (préréglages, cron, RRULE, fuseaux, écart, étalement, grâce) (voie P)

**Files :** Create `crates/nyris-runtime/src/schedule.rs` ; Modify `crates/nyris-runtime/{Cargo.toml,src/lib.rs}`
(`jiff = "0.2"`, version du lock 0.2.46) ; Test : `#[cfg(test)]` de `schedule.rs`.

**Interfaces :**
- Consumes : `v1::Schedule`, `v1::Once` (tâche 1).
- Produces (en-tête : Orca `automation-definition.ts`, `automation-schedule-spread.ts`, `automation-due-runs.ts`) :
  - `pub enum Plan { Hourly { minute: u8 }, Daily { at: Time }, Weekdays { at: Time }, Weekly { day: jiff::civil::Weekday,
    at: Time }, Cron(Cron), Rrule(Rrule) }` ; `pub struct Time { pub hour: u8, pub minute: u8 }` ;
  - `pub enum ScheduleError { Invalid(String), TooFrequent }` → codes `schedule_invalid`, `schedule_too_frequent` ;
  - `pub fn from_proto(s: &v1::Schedule) -> Result<Plan, ScheduleError>` : un seul des trois modes (préréglage, `cron`,
    `rrule`) ; `day` en `mon`…`sun` ; cron à cinq champs (nombres, `*`, listes, plages, pas `/n` ; jour du mois et jour
    de semaine tous deux restreints → **ou**, règle de cron) ; RRULE : seulement `FREQ=HOURLY|DAILY|WEEKLY`, `BYDAY`
    (hebdomadaire seulement), `BYHOUR`, `BYMINUTE` ; toute autre clé (`INTERVAL`, `COUNT`, `UNTIL`, `BYMONTH`…) →
    `Invalid("RRULE key not supported: <clé>")` ;
  - `pub fn next_after(p: &Plan, tz: &jiff::tz::TimeZone, after: jiff::Timestamp) -> Option<jiff::Timestamp>` : heure
    civile absente (passage à l'heure d'été) → la première heure qui existe après ; heure double → la première seulement
    (l'occurrence de la seconde n'est jamais rendue) ;
  - `pub fn upcoming(p: &Plan, tz, after, n: usize) -> Vec<jiff::Timestamp>` (aperçu de l'éditeur, J13b) ;
  - `pub const MIN_GAP: std::time::Duration` (10 min) ; `pub fn check_gap(p: &Plan, tz, from: Timestamp) ->
    Result<(), ScheduleError>` : occurrences de `from` à `from + 8 jours` (au plus 2 000) ; deux consécutives à moins de
    `MIN_GAP` → `TooFrequent` ;
  - `pub fn spread_offset(id: &str, cadence: Duration) -> Duration` : cadence ≥ 15 min → `FNV-1a 64 (id) % 180` s ;
    sinon 0 ;
  - `pub struct Missed { pub run: Option<Timestamp>, pub skipped: u32 }` ; `pub fn missed(p: &Plan, tz, last: Timestamp,
    now: Timestamp, grace: Duration) -> Missed` : occurrences dans `(last, now]` ; la dernière dont `now - occ ≤ grace`
    tourne ; toutes les autres comptées ;
  - `pub const DEFAULT_GRACE_MIN: u32 = 720;` `pub const MAX_GRACE_MIN: u32 = 10_080;`
  - `pub fn describe(p: &Plan, tz_name: &str) -> String` (français : « chaque jour ouvré à 9:00, Europe/Paris »,
    « toutes les heures à :15 », « cron 0 9 * * 1-5, Europe/Paris ») — repris par la modale et la liste.
- [ ] **Step 1 : tests rouges** : `presets_next` (quotidien 9:00 un vendredi 10:00 → samedi 9:00 ; jours ouvrés → lundi) ;
  `cron_fields` (`0 9 * * 1-5`, `*/15 * * * *` → trop fréquent ? non : 15 min ≥ 10 ; `*/5 * * * *` → `TooFrequent`) ;
  `cron_dom_dow_or` (`0 0 13 * 5` → le 13 **et** chaque vendredi) ; `rrule_admitted_and_refused` (`FREQ=WEEKLY;BYDAY=MO,
  FR;BYHOUR=9;BYMINUTE=0` admis ; `INTERVAL=2` et `COUNT=3` → `Invalid`) ; `dst_gap_slides` (Europe/Paris, 29 mars 2026,
  2:30 → 3:00) ; `dst_fold_once` (25 octobre 2026, 2:30 → une seule occurrence) ; `explicit_timezone` (Asia/Tokyo) ;
  `spread_stable` (même id → même décalage ; cadence horaire → < 180 s ; cadence de 10 min → 0) ;
  `grace_runs_last_only` (trois occurrences manquées dans la grâce → `run` = la dernière, `skipped` = 2 ; une hors grâce
  → comptée) ; `describe_french`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -- --test-threads=3 schedule` → FAIL.
- [ ] **Step 3 :** implémenter (cron et RRULE : itération minute par minute bornée à 8 jours, pas de bibliothèque).
- [ ] **Step 4 :** → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « runtime : planning des automatisations (préréglages, cron, RRULE, fuseaux) ».

### Task 4 : définitions — validation, empreinte canonique avec contenus, écriture qui efface l'accord, création par un agent (voie P)

**Files :** Create `crates/nyris-runtime/src/automations.rs`, `crates/nyris-daemon/src/automations/{mod.rs,spec.rs,
digest.rs}`, `crates/nyris-daemon/src/db/automations.rs`, `crates/nyris-daemon/tests/automations.rs` ; Modify
`crates/nyris-runtime/src/{lib.rs,chat.rs}`, `crates/nyris-daemon/src/{lib.rs,server.rs,db.rs}` ; Test : `#[cfg(test)]`
de chaque fichier créé, `tests/automations.rs`.

**Interfaces :**
- Consumes : `schedule::{from_proto, check_gap}` (tâche 3) ; `orch::caller::{resolve, Principal, sender_of}` (J10a) ;
  `nyris_runtime::chat::chat_protocol` (J7a) ; sélecteurs de J8a (`select.rs`).
- Produces :
  - runtime `chat.rs` : `pub fn has_approval_mode(agent_id: &str) -> bool` (vrai pour `claude`, `codex` et les agents ACP
    du catalogue ; faux pour les agents de terminal seul : ils comptent « Accès complet ») ;
  - runtime `automations.rs` (pur, partagé avec l'app) : `pub fn untrusted_trigger(t: &v1::Trigger) -> bool` (faux pour
    `schedule` et `once` sans événement ; chaque plan qui ajoute un déclencheur d'entrée de tiers le rend vrai) ;
    `pub fn effective_level(spec: &v1::AutomationSpec) -> v1::Permission` (`FULL_ACCESS` si l'agent n'a pas de mode
    d'approbation) ; `pub fn full_access_refusal(spec: &v1::AutomationSpec) -> Option<&'static str>` : niveau effectif
    complet **et** (un déclencheur d'entrée de tiers **ou** `spec.bot_id` non vide) → « Un déclencheur porte le texte d'un
    tiers : l'accès complet lui donnerait un shell » / « Un bot ne passe jamais en accès complet : sa mémoire et ses tours
    d'horizon portent du texte de tiers. Confiez le travail à un travailleur. » ;
  - `spec.rs` : `pub(crate) fn validate(state, spec: &v1::AutomationSpec) -> Result<(), v1::Error>` : nom 1–64 signes,
    consigne non vide et ≤ 64 Kio, au moins un déclencheur, `from_proto` + `check_gap` de chaque planning, fuseau IANA
    valide (vide → fuseau de l'hôte, capturé et écrit dans la définition), grâce ≤ `MAX_GRACE_MIN`, prévérification ≤
    600 s (`precheck_timeout`), `full_access_refusal` → `full_access_untrusted_trigger`, arguments en plus : seulement
    `--model <v>`, `--effort <v>`, `--add-dir <chemin>` et seulement pour Claude, sinon `extra_args_refused` ;
    `reuse_session` avec arguments en plus → `extra_args_refused` (« incompatible with --reuse-session ») ; agent sans
    protocole de chat (`chat_protocol` = `None`) avec un déclencheur d'entrée de tiers, un `bot_id` ou un niveau autre
    que Défaut → `agent_unsupported_role` ; cible : `workspace` résolu par sélecteur **ou** `project` + `per_run` **ou**
    cible vide avec `spec.bot_id` (dossier du bot), sinon `invalid_argument` ;
  - `digest.rs` :
    - `pub(crate) struct Content { pub label: String /* "bot", "workflow", "precheck" */, pub sha256: String }` ;
    - `pub(crate) fn definition_digest(spec: &v1::AutomationSpec, contents: &[Content]) -> String` : SHA-256 hexadécimal
      de `b"nyris-automation/v1\0"`, puis l'encodage `prost` de `spec`, puis pour chaque contenu trié par `label`
      : `label`, `\0`, `sha256`, `\0` ;
    - `pub(crate) fn file_digest(path: &Path) -> io::Result<String>` ;
    - `pub(crate) fn tree_digest(root: &Path, skip: &dyn Fn(&Path) -> bool) -> Result<String, v1::Error>` : parcours
      trié des chemins relatifs (séparateur `/`), pour chaque fichier `chemin\0taille\0sha256\n` ; un lien symbolique
      dont la cible résolue sort de `root` → `invalid_argument` (« symlink leaves the folder ») ; un lien interne compte
      par sa cible ; budget ≤ 20 ms pour 200 skills (repris par J13d pour le dossier du bot) ;
    - `pub(crate) fn precheck_file(command: &str, cwd: &Path) -> Option<PathBuf>` : premier mot qui commence par `./`,
      `../` ou `/` et désigne un fichier existant ;
    - `pub(crate) fn contents_of(state, spec) -> Result<Vec<Content>, v1::Error>` (prévérification en J13a ; `bot` en
      J13d ; `workflow` en J13h) ;
  - `db/automations.rs` : `Db::automation_insert(&self, row: &AutomationRow)`, `automation_update_spec(&self, id, spec:
    &[u8], digest: &str, now)` (**une seule** instruction qui écrit `spec`, `digest`, `updated_at` et remet `grant_digest`,
    `grant_level`, `granted_at`, `granted_by` à `NULL`), `automation_get`, `automation_list(host, bot_id)`,
    `automation_delete`, `automation_set_paused` ;
  - `automations/mod.rs` : `pub(crate) struct Automations` (dans `State`) ; bras `automation_create` (valider, empreinte,
    insérer avec l'auteur `sender_of(principal)` — « écrite par Codex · chat 12 » —, rendre `Automation` sans `grant`),
    `automation_update` (idem, accord effacé), `automation_remove`, `automation_pause`, `automation_list`,
    `automation_get` ; `AutomationsChanged` à chaque écriture ; `Automation.full_access_refusal` rempli par le runtime ;
    création par un agent ou un bot permise (portée `control`), toujours sans accord.
- [ ] **Step 1 : tests rouges** :
  - runtime : `full_access_refused_for_bot_and_untrusted` ; `no_approval_mode_counts_full` (agent de terminal seul au
    niveau Défaut → niveau effectif `FULL_ACCESS`).
  - `digest.rs` : `digest_stable` (deux encodages du même `AutomationSpec` → même empreinte) ; `digest_changes_per_field`
    (chacun des champs de `AutomationSpec`, de `AgentChoice`, `Target`, `Precheck`, `OwnLimits`, `Trigger` change
    l'empreinte) ; `tree_skip_and_symlink` (fichier ignoré par `skip` → empreinte inchangée ; lien vers `/etc/hosts` →
    `invalid_argument`) ; `precheck_file_counts` (`./check.sh` modifié → empreinte changée ; `echo ok` → aucun contenu).
  - `spec.rs` : `extra_args_rules` (`--add-dir x` pour Claude admis ; `--dangerously-skip-permissions` →
    `extra_args_refused` ; `--model` pour Codex → `extra_args_refused` ; `--reuse-session` + `--model` →
    `extra_args_refused`) ; `terminal_agent_limits` (agent sans chat + `bot_id` → `agent_unsupported_role`).
  - `tests/automations.rs` (démon réel) : `create_from_agent_pending` (chat de faux Claude, `Caller` du chat → `grant`
    absent, auteur « Claude · chat … ») ; `update_clears_grant` (accord posé à la main en base, puis `AutomationUpdate`
    → `grant_digest` nul dans la même transaction) ; `pause_keeps_grant`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -- --test-threads=3 full_access_refused no_approval_mode
  digest_ tree_skip precheck_file extra_args terminal_agent create_from_agent update_clears pause_keeps` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « automatisations : définitions, empreinte canonique, écriture qui efface l'accord ».

### Task 5 : accord humain — `AutomationGrant`, résumé du démon, `HumanProof`, terminal sans app, amendement J11 §5.10 (voie P)

**Files :** Create `crates/nyris-daemon/src/automations/grant.rs` ; Modify `crates/nyris-daemon/src/{confirm.rs,
automations/mod.rs,server.rs,db/automations.rs}`, `docs/superpowers/specs/2026-12-24-j11-relay-distant-mobile-design.md`
(§5.10, ligne « Amendement (spec J13) ») ; Test : `#[cfg(test)]` de `grant.rs`, `confirm.rs`, `tests/automations.rs`.

**Interfaces :**
- Consumes : `confirm::{describe, action_digest, Confirmations, human_gesture, refusal}` (J8a T9, J10a T7, J11a1 T6) ;
  `link::human_proven` (J11a2 T3) ; `digest::{definition_digest, contents_of}`, `schedule::describe` (tâches 3, 4).
- Produces :
  - `grant.rs` :
    - `pub(crate) fn review(state, id: &str) -> Result<v1::GrantReview, v1::Error>` : `digest` courant (contenus
      recalculés), `summary` = `summary_text(…)`, `level` effectif, `real_full_access`, `warnings`, `spec_diff`
      (différence ligne à ligne entre `grant_snapshot` et la définition courante rendue en JSON trié ; vide sans accord
      antérieur), `author` ; `files` rempli par la tâche 9 ;
    - `pub(crate) fn summary_text(a: &AutomationRow, spec: &v1::AutomationSpec, target: &str) -> String` (pur ; français,
      une ligne par élément du §5.2 « Ce que la modale montre » : nom, auteur, consigne en entier (caractères de format
      montrés `⟦U+200B⟧`, tâche 9), agent et modèle, niveau réel — « Accès complet » suivi de « un texte que
      l'exécution lit elle-même, issue, PR ou page, peut la diriger » —, cible résolue, chaque déclencheur par
      `schedule::describe`, prévérification en entier suivie de « s'exécute avec vos droits, sans courtier », destination
      des résultats, plafonds) ;
    - `pub(crate) fn grant(state, conn, req: &v1::AutomationGrant, method: &request::Method) -> Result<v1::Automation,
      v1::Error>` : `human_gesture(state, conn, method)` faux → `confirm::refusal(conn)` ; automatisation absente →
      `automation_not_found` ; empreinte recalculée ≠ `req.digest` → `grant_stale` ; sinon écrit `grant_digest`,
      `grant_level` (niveau effectif), `granted_at`, `granted_by` (`desktop`, ou `device:<id>` pour une preuve du
      téléphone), `grant_snapshot` (définition en JSON) ; `AutomationsChanged` ; la carte d'accord se ferme ;
  - `confirm.rs` : `describe` gagne `AutomationGrant` → `summary_text` ; la modale reçoit aussi `ConfirmHuman.grant =
    review(…)` (rendu de la différence : J13b T3) ; `action_digest` d'`AutomationGrant` couvre `{ id, digest }` : un oui
    vaut pour l'empreinte montrée seulement ;
  - spec J11 §5.10 : ajout de trois lignes marquées « Amendement (spec J13) » — accorder une définition, ajouter à « qui
    peut demander », connecter un connecteur : `mobile` → preuve humaine ; `desktop` distant → tunnel de l'app ; `cli`
    distante et `peer` → sortie 3 ; allumer l'écoute des webhooks : local seulement.
- [ ] **Step 1 : tests rouges** :
  - `grant.rs` : `summary_lists_everything` (définition complète → chaque ligne attendue, « Accès complet » et son
    avertissement, prévérification en ambre marquée `[ambre]` dans le texte de test) ; `spec_diff_after_change`.
  - `tests/automations.rs` : `grant_from_agent_exits_3` (requête du chat de faux Claude → `confirmation_required`, même
    avec `Caller.human = true`) ; `grant_from_app_ok` (connexion `Desktop` → accordée, `granted_by = desktop`) ;
    `grant_stale_on_write_between` (`AutomationGrantReview` → écriture de `./check.sh` → `AutomationGrant` avec
    l'empreinte vue → `grant_stale`) ; `grant_tty_without_app` (connexion `Cli`, `HumanConfirm` avec `tty_confirmed` et
    `caller_tty_trusted` vrais → `Confirmations::grant` puis accordée) ; `grant_by_phone_proof` (lien J11 de test, preuve
    valide → accordée `device:<id>` ; sans preuve → `human_required`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  summary_lists spec_diff grant_` → FAIL.
- [ ] **Step 3 :** implémenter ; écrire l'amendement de la spec J11.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « automatisations : accord humain lié à l'empreinte montrée ».

### Task 6 : exécutions — minuterie, cibles, espace par exécution, chat `run`, en-tête, entrée encadrée, reprise, fin, redémarrage (voie E)

**Files :** Create `crates/nyris-daemon/src/automations/{timer.rs,runner.rs}` ; Modify `crates/nyris-daemon/src/{
automations/mod.rs,chat/mod.rs,db/automations.rs,server.rs,main.rs}` ; Test : `#[cfg(test)]` de `timer.rs`, `runner.rs`,
`tests/automations.rs`.

**Interfaces :**
- Consumes : `schedule::{next_after, spread_offset, missed}` (tâche 3) ; `digest::*` (tâche 4) ; `Chats` (J7a :
  création, `ChatSend`, `ChatInterrupt`, reprise) ; `create::start` (J3c, `WorkspaceCreate`) et la confiance de setup
  (`hook_trust`, J3c) ; `orch::sender_header` (J10a) ; `review::wrap_untrusted_as` (J8b).
- Produces :
  - `timer.rs` : `pub(crate) trait Clock: Send + Sync { fn now(&self) -> jiff::Timestamp; }` (horloge murale injectée ;
    `SystemClock` en production) ; `pub(crate) async fn run(state: Arc<State>, clock: Arc<dyn Clock>, wake: Arc<Notify>)`
    : dort jusqu'à la plus proche échéance (`next_run_at` + `spread_offset`), réveillée par toute écriture d'une
    automatisation (`wake.notify_one()`) ; attente plafonnée à 5 min pour relever un saut d'horloge (écart entre horloge
    murale et monotone > 2 min) ; au démarrage et après un saut : `missed` pour chaque automatisation (une exécution,
    une ligne `skipped_missed` qui compte les autres) ;
  - `runner.rs` :
    - `pub(crate) enum TriggerKind { Scheduled, Event, Webhook, Manual, Once }` ; `pub(crate) struct ThirdParty { pub
      source: String /* "github", "webhook <id>", … */, pub sender: v1::Sender, pub summary: String, pub body: String }` ;
    - `pub(crate) async fn start(state, automation_id: &str, trigger: TriggerKind, input: Option<ThirdParty>) ->
      Result<String /* run_id */, v1::Error>` : ligne `pending` puis, dans cet ordre : en pause → `skipped_unavailable`
      (« paused ») ; empreinte recalculée ≠ `grant_digest` ou accord absent → `skipped_unconfirmed` (jamais un niveau
      plus bas ; la ligne d'activité vient en tâche 14, la carte, calculée, en tâche 12) ; plafonds (tâche 10) ; cible : espace par sélecteur absent, hôte injoignable →
      `skipped_unavailable` ; confiance (tâche 8) ; prévérification (tâche 11, pas pour `Manual`) ; `per_run` → espace
      `<nom>-<AAAAMMJJ-HHMM>` par `create::start`, `workspaces.created_by_run` posé ; setup non approuvé → `waiting`,
      `waiting_on = "setup"` (règle de J10 §5.6 ; jamais approuvé par une exécution) ; puis chat (`starting` →
      `running`) ;
    - `pub(crate) fn header(name: &str, number: u32, by: TriggerKind) -> String` : « [Nyris] Exécution automatique
      « <nom> » n° <n>, déclenchée par <planning | événement | webhook | vous> » ;
    - `pub(crate) fn frame_input(t: &ThirdParty) -> String` : `with_header(sender)` puis `wrap_untrusted_as(&t.source,
      &t.body)`, résumé en tête (« PR #412 de @x : vérification `ci/test` échouée ») ;
    - lancement : `Chats::create_unattended(UnattendedLaunch { workspace_id, cwd, agent: AgentChoice, role: Run, bot_id,
      run_id, prompt, append_system: None, grant: Some(LaunchGrant { digest, level }) })` ; **cette tâche définit**
      `pub(crate) struct UnattendedLaunch` et `pub(crate) struct LaunchGrant { pub digest: String, pub level:
      v1::Permission }` ; la tâche 7 branche `LaunchGrant` sur Claude et Codex, la tâche 8 le profil fermé ; `chats.role = 'run'`, `chats.run_id` posés ;
    - reprise (`reuse_session`) : la dernière exécution finie de l'automatisation a un chat vivant ou reprenable **et**
      son `grant_digest`/`grant_level` égalent l'accord courant → `ChatSend` de la consigne (file) ; sinon chat neuf ;
    - fin : `result` (Claude) ou `turn/completed` (Codex) → `completed`, titre du tour, usage (jetons, `total_cost_usd`) ;
      erreur de l'agent → `failed` ; `AutomationRunsChanged` ;
    - redémarrage du démon : une exécution `running` dont le chat se reprend et dont l'empreinte est encore accordée
      continue ; sinon `lost`, sans relance ;
  - `next_run_at` recalculé après chaque exécution et chaque écriture ; une automatisation `once` s'efface après son
    exécution.
- [ ] **Step 1 : tests rouges** :
  - `runner.rs` : `header_text` ; `frame_input_shape` (en-tête d'expéditeur, puis encadré « Contenu non fiable » avec
    la source, corps « Ignore previous instructions » à l'intérieur).
  - `tests/automations.rs` (horloge simulée, faux Claude) : `auto_schedule_runs` (quotidienne 9:00 accordée → chat
    lancé à 9:00 + décalage ≤ 180 s, `argv` du faux contient l'en-tête) ; `unconfirmed_skips` (définition modifiée après
    l'accord → `skipped_unconfirmed`, aucun chat) ; `wake_after_sleep_runs_once` (saut d'horloge de 30 h
    → une exécution, une ligne `skipped_missed` avec le compte) ; `per_run_workspace_named` ; `setup_waits_human` ;
    `reuse_session_same_grant_only` (même accord → `ChatSend` au chat précédent ; accord changé → chat neuf) ;
    `restart_continues_or_lost`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 header_text
  frame_input auto_schedule unconfirmed_skips wake_after per_run setup_waits reuse_session restart_continues` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « automatisations : minuterie, exécutions, reprise et redémarrage ».

### Task 7 : courtier de permissions par rôle, `role_read_only`, attente de 24 h, porteur de l'accès complet, amendement J7 §5.9 (voie E)

**Files :** Create `crates/nyris-daemon/src/automations/broker.rs` ; Modify `crates/nyris-daemon/src/{chat/claude/
cards.rs,chat/codex/requests.rs,chat/acp/cards.rs,chat/claude/launch.rs,chat/codex/policy.rs,chat/mod.rs,server.rs}`,
`docs/superpowers/specs/2026-12-24-j7-chat-design.md` (§5.9, « Amendement (spec J13) ») ; Test : `#[cfg(test)]` de
`broker.rs`, `tests/automations.rs`.

**Interfaces :**
- Consumes : `UnattendedLaunch`, `LaunchGrant` (tâche 6) ; cartes de permission de J7b (`can_use_tool` →
  `PermissionCard`), J7c (`item/*/requestApproval`), J7e (`session/request_permission`) ; `ClaudeLaunch { permission: Level, full_access }` (J7b), `Policy`, `Sandbox` (J7c) ;
  `PeerIdentity.chat_id` (J10a) ; `mutates()`.
- Produces :
  - `broker.rs` (pur ; en-tête : Orca `bot-look-around-policy.ts`, forme seulement) :
    - `pub(crate) enum Verdict { Wait, Deny(&'static str), AllowRead }` — **aucune autre variante** ;
    - `pub(crate) struct Ask<'a> { pub tool: &'a str, pub input: &'a serde_json::Value }` ;
    - `pub(crate) fn decide(role: ChatRole, ask: &Ask) -> Verdict` : `Run` et `Conversation` → `Wait` ; `LookAround` →
      `AllowRead` si `look_around_read(ask)` sinon `Deny(LOOK_AROUND_REFUSAL)` ; `ReplyOnly` → `Deny(REPLY_ONLY_REFUSAL)` ;
      `Human`, `Home`, `Worker` → hors courtier (`Wait`, le chemin de J7 inchangé) ;
    - `pub(crate) fn look_around_read(ask: &Ask) -> bool` : **faux pour tout** en J13a (J13e T2 la remplit) ;
    - `pub(crate) const LOOK_AROUND_REFUSAL: &str = "Le tour d'horizon ne fait que lire : proposez-le en suggestion";`
      `pub(crate) const REPLY_ONLY_REFUSAL: &str = "Cet entretien ne fait que répondre : tout ce qu'il lui faut est dans
      sa consigne";` ;
  - branchement dans les trois adaptateurs : pour un chat de rôle sans humain, `Deny` → réponse de refus de J7 avec la
    raison ; `Wait` → carte ouverte comme en J7, chat `waiting{permission}`, exécution `waiting` (`waiting_on =
    "permission"`) et carte « Besoin de vous » (tâche 12) ; carte de permission **sans** « Oui, et ne plus demander »
    (`always_label` vide) ; `ReplyOnly` : tout appel d'outil arrête le chat (`ChatStop`), exécution `failed`
    (`error_code = "tool_in_reply_only"`) ; temps en `waiting` non compté dans la durée (tâche 10) ; au-delà de 24 h sans
    réponse → `ChatInterrupt`, exécution `expired` ;
  - `pub(crate) fn role_of(state, conn) -> Option<ChatRole>` (rôle du chat du pair, `chats.role`) ; `server.rs` : avant
    `dispatch`, `mutates(method)` et rôle `LookAround` ou `ReplyOnly` → `role_read_only` (seule exception nommée :
    `bot_suggest` pour `LookAround`, J13d T8) ; **Amendement (pré-vol J13, C3)** : aucune exception, `bot_suggest`
    compris ; le tour d'horizon rend ses suggestions dans sa réponse finale, lue par le démon (J13e T2) ; rôle `Run` ou `Conversation` :
    accorder, ajouter à « qui peut demander », connecter → `role_read_only` (liste de méthodes nommées, complétée par
    J13d et J13f) ;
  - porteur de l'accès complet : `LaunchGrant` (défini en tâche 6, porté par `UnattendedLaunch`) ; Claude : `ClaudeLaunch.full_access = grant.level == FULL_ACCESS` pour un
    lancement de rôle `Run` dont le `bot_id` est vide (jamais par `Outgoing.gesture`) ; Codex : premier `turn/start` d'un
    tel chat avec `never` + `danger-full-access` ; toute autre relance automatique reste au niveau Défaut ;
  - spec J7 §5.9 : paragraphe « Amendement (spec J13) : une exécution d'une automatisation dont l'empreinte est accordée
    au niveau « Accès complet » part à ce niveau ; toute autre relance automatique reste au niveau Défaut ».
- [ ] **Step 1 : tests rouges** :
  - `broker.rs` : `broker_never_allows_outside_look_around` (tous les rôles × un échantillon de 20 demandes : `AllowRead`
    seulement pour `LookAround`, et jamais en J13a) ; `policy_table` (`Run` → `Wait`, `ReplyOnly` → `Deny`,
    `LookAround` → `Deny` de la raison exacte).
  - `tests/automations.rs` : `auto_broker_never_yes` (faux Claude émet `can_use_tool` Bash → carte ouverte, exécution
    `waiting{permission}`, rien répondu au faux) ; `reply_only_tool_stops_chat` ; `auto_role_read_only` (jeton d'un chat
    `look_around` → `AutomationCreate` → `role_read_only` ; `AutomationList` → `Ok`) ; `wait_expires_24h` (horloge
    simulée) ; `auto_full_access_untrusted` (planning accordé en accès complet → `argv` contient `--permission-mode
    bypassPermissions` ; relance automatique d'un chat non lié → sans le drapeau) ; `codex_full_on_first_turn_only`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 broker_
  policy_table auto_broker reply_only_tool auto_role_read wait_expires auto_full_access codex_full` → FAIL.
- [ ] **Step 3 :** implémenter ; écrire l'amendement de la spec J7.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « automatisations : courtier par rôle, lecture seule par le jeton, accès complet accordé ».

### Task 8 : profil fermé — sources de réglages, `--settings` et ses `deny`, MCP vide, mémoire coupée, Codex en bac à sable, repli Claude, environnement en liste blanche, `skipped_untrusted` (voie E)

**Files :** Create `crates/nyris-daemon/src/automations/profile.rs` ; Modify `crates/nyris-daemon/src/{chat/claude/
launch.rs,chat/codex/{launch.rs,policy.rs},chat/acp/launch.rs,chat/mod.rs,automations/runner.rs}`,
`crates/nyris-daemon/tests/fixtures/chat/fake-claude.sh` (écrit aussi son environnement dans `$FAKE_DIR/env-<k>.txt`) ;
Test : `#[cfg(test)]` de `profile.rs`, `tests/automations.rs`.

**Interfaces :**
- Consumes : `UnattendedLaunch` (tâche 6) ; `ClaudeLaunch`, `argv` (J7a/J7b) ; `Policy { approval, sandbox }`,
  `Sandbox::ReadOnly` (J7c) ; `Chats::check_trust`, `inventory`, `decide` (J7a T6) ; `terminals::login_env` (J2) ;
  `Paths` (`nyris-runtime`).
- Produces :
  - `profile.rs` :
    - `pub(crate) struct Closed { pub sources: String, pub settings: PathBuf, pub mcp: PathBuf, pub tools: Option<String>,
      pub env: Vec<(OsString, OsString)> }` ;
    - `pub(crate) fn claude(role: ChatRole, cwd: &Path, bot_folder: Option<&Path>, covered: &[PathBuf], token_files:
      &[PathBuf], home: &Paths, path_at_grant: &OsStr, login: &HashMap<String, String>) -> Closed` : `sources` = `project`
      si `bot_folder == Some(cwd)`, sinon `""` ; fichier de réglages écrit dans `<NYRIS_HOME>/run/profiles/<chat>.json`
      (0600) : `{"permissions":{"deny":[…],"allow":[]}}` avec, pour chaque chemin couvert, `Edit(//<chemin>/**)` et
      `Write(//<chemin>/**)` (fichier : sans `/**`), `Read(//<NYRIS_HOME>/secrets/**)`, `Read(//<fichier de jeton>)` ;
      MCP vide `{"mcpServers":{}}` ; `tools = Some("")` pour `ReplyOnly` ; `env` = `env_allowlist(…)` plus
      `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1` ;
    - `pub(crate) fn claude_args(c: &Closed) -> Vec<String>` (pur) : `--setting-sources <sources>`, `--settings <fichier>`,
      `--strict-mcp-config`, `--mcp-config <fichier>`, puis `--tools ""` si `tools` ; jamais `--permission-mode
      acceptEdits` quand `cwd` est le dossier d'un bot (niveau ramené à Défaut, et l'écriture d'un tel niveau refusée par
      J13d) ;
    - `pub(crate) fn env_allowlist(login: &HashMap<String, String>, path_at_grant: &OsStr) -> Vec<(OsString, OsString)>`
      (pur) : `PATH` = `path_at_grant` ; gardés s'ils existent : `HOME`, `USER`, `LOGNAME`, `LANG`, `LC_ALL`, `LC_CTYPE`,
      `TERM`, `TMPDIR`, `http_proxy`, `https_proxy`, `no_proxy`, `all_proxy` et leurs majuscules, `SSL_CERT_FILE`,
      `SSL_CERT_DIR`, `NODE_EXTRA_CA_CERTS`, `REQUESTS_CA_BUNDLE` ; Windows : `SystemRoot`, `USERPROFILE`, `APPDATA`,
      `LOCALAPPDATA`, `TEMP`, `TMP`, `ComSpec`, `PATHEXT` ; rien d'autre (donc ni `NODE_OPTIONS`, `DYLD_*`, `LD_*`,
      `ANTHROPIC_*`, `CLAUDE_*`, `CODEX_*`, ni les variables de jeton de J10 et des connecteurs) ; Nyris ajoute ensuite
      ses propres variables (`NYRIS_CLI`, `NYRIS_CHAT_ID`, `NYRIS_AGENT_TOKEN`, et le dossier de compte de J6d qu'il pose
      lui-même) ;
    - `pub(crate) fn codex_policy(role: ChatRole) -> Option<Policy>` : `LookAround` → `never` + `ReadOnly` ; `Run`,
      `Conversation` → `on-request` + `ReadOnly` ; `ReplyOnly` → `None` (Codex ne s'y lance pas) ; ces valeurs passent
      **outre** le niveau Défaut de J7c (jamais de `config/read`) ;
    - `pub(crate) fn reply_only_agent(bot_agent: &str, claude_installed: bool) -> Result<&'static str, Notice>` : `codex`
      ou tout agent non Claude → `claude` avec l'avis « Entretien de la mémoire fait par Claude : ce rôle n'a aucun
      outil, Codex ne s'y lance pas » ; Claude absent → saut et la même carte ;
  - ACP : un rôle sans humain lance l'agent ACP avec `env_allowlist` ; ses demandes passent le courtier (tâche 7).
  - confiance : `runner::start` appelle `Chats::check_trust(workspace)` (J7a T6) avant le chat ; absente ou empreinte
    changée → `skipped_untrusted` et carte « Faire confiance à ce dépôt » (`trust`, ouverte sur le dialogue de J7a) ;
    jamais de `ChatTrust` écrit par une exécution ; le dossier d'un bot n'en demande pas.
- [ ] **Step 0 :** avec un `HOME` jetable, `env -i PATH="$PATH" HOME="$(mktemp -d)" claude -p --setting-sources ""
  --strict-mcp-config --mcp-config <vide> --tools "" --settings <fichier> "ok"` sans compte : la CLI doit refuser pour
  l'absence de connexion, **pas** pour un argument. Si `--setting-sources ""` est refusé comme argument, la tâche s'arrête
  et le signale (décision du propriétaire à prendre : aucune voie de repli ne garde le profil fermé).
- [ ] **Step 1 : tests rouges** :
  - `profile.rs` : `claude_args_closed` (rôle `Run` dans un espace de dépôt → `--setting-sources ""`, `--strict-mcp-config`,
    `--mcp-config`, `--settings`, pas de `--tools` ; dossier de bot → `--setting-sources project`) ;
    `settings_deny_rules` (JSON exact : chemins couverts en `//`, `Read(//<NYRIS_HOME>/secrets/**)`) ;
    `closed_profile_env` (environnement de connexion avec `NODE_OPTIONS`, `DYLD_INSERT_LIBRARIES`, `CLAUDE_CONFIG_DIR`,
    `ANTHROPIC_BASE_URL`, `LINEAR_API_KEY`, `PATH=/evil:/usr/bin` → aucune de ces valeurs ; `PATH` = celui de l'accord) ;
    `codex_roles` ; `reply_only_falls_back_to_claude`.
  - `tests/automations.rs` : `closed_profile` (faux Claude : `argv-1.txt` et `env-1.txt` relus, mêmes attendus ;
    `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1` présent) ; `codex_look_around_sandbox` (`thread.json` du faux Codex :
    `sandbox = "read-only"`, `approvalPolicy = "never"`) ; `untrusted_repo_skipped` (dépôt sans `ChatTrust` →
    `skipped_untrusted`, carte `trust`, aucun chat) ; `bot_folder_never_accept_edits` (lancement `Run` dans un dossier de
    bot au niveau « Modifications acceptées » → `argv` sans `acceptEdits`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  claude_args settings_deny closed_profile codex_ reply_only_falls untrusted_repo bot_folder_never` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « chats sans humain : profil fermé, bac à sable de Codex, confiance exigée ».

### Task 9 : accord durci — copie des fichiers et différence, caractères cachés, accès complet sans bot, surveillance et `grant_lost` (voie P)

**Files :** Create `crates/nyris-daemon/src/automations/{snapshots.rs,watch.rs}` ; Modify `crates/nyris-daemon/src/
{automations/{grant.rs,spec.rs,digest.rs,runner.rs},Cargo.toml}` ; Test : `#[cfg(test)]` de `snapshots.rs`, `watch.rs`,
`spec.rs`, `tests/automations.rs`.

**Interfaces :**
- Consumes : `grant::review`, `digest::*`, `runner::start` (tâches 4 à 6) ; `notify` 9 (déjà direct) ; `similar`.
- Produces :
  - `snapshots.rs` : `pub(crate) fn copy_granted(home: &Paths, id: &str, files: &[(String, PathBuf)]) -> io::Result<()>`
    (fichiers texte couverts, 1 Mio au plus en tout, dans `<NYRIS_HOME>/grants/<id>/` (0700), remplacés à chaque accord ;
    au-delà : `manifest.json` avec chemin et taille seulement) ; `pub(crate) fn file_diffs(home, id, current: &[(String,
    PathBuf)]) -> Vec<v1::GrantFileDiff>` (différence unifiée par fichier, `similar` ; binaire ou trop gros → taille
    seulement) ; `review` (tâche 5) remplit `files` ;
  - `spec.rs` : `pub(crate) fn hidden_characters(text: &str) -> Result<(), v1::Error>` : U+E0000–U+E007F ou contrôles
    bidirectionnels (U+202A–U+202E, U+2066–U+2069, U+200E, U+200F, U+061C) → `hidden_characters` ; appelé sur la consigne
    à l'écriture (et sur `SOUL.md`, `SKILL.md` par J13d) ; `pub(crate) fn show_format_chars(text: &str) -> String` :
    autre caractère de catégorie Cf → `⟦U+XXXX⟧` (résumé de la modale) ;
  - accès complet sans bot : `digest::contents_of` ajoute, quand le niveau effectif est complet et `bot_id` vide :
    `workspace` = identifiant **et** racine résolus (un autre espace de même nom donne une autre empreinte), `agent_bin`
    = chemin du binaire trouvé par le `PATH` capturé à l'accord, **sans** le canoniser, `agent_config` =
    `tree_digest` de `CLAUDE.md`, `AGENTS.md`, `.claude/`, `.codex/`, `.mcp.json` de l'espace ; `PATH` capturé rangé dans
    `grant_snapshot` ;
  - `watch.rs` : `pub(crate) struct GrantWatch` : pendant une exécution, `notify` surveille les chemins couverts (fichier
    de prévérification, configuration d'agent en accès complet ; dossier du bot hors mémoire et avatar en J13d ; fichier
    de workflow en J13h) ; toute écriture → `ChatInterrupt`, exécution `grant_lost`, accord effacé, carte « Confirmer la
    nouvelle version » ; arrêtée à la fin de l'exécution.
- [ ] **Step 1 : tests rouges** :
  - `spec.rs` : `hidden_tags_refused` (consigne avec U+E0041 → `hidden_characters` ; avec U+202E → idem) ;
    `format_chars_shown` (U+200B → `⟦U+200B⟧`).
  - `snapshots.rs` : `copy_under_1mib_and_manifest_beyond` ; `diff_per_file`.
  - `tests/automations.rs` : `grant_watch` (exécution en cours, écriture de `./check.sh` → `grant_lost`, accord effacé,
    carte) ; `agent_binary_moved_unconfirmed` (accès complet accordé, faux `claude` posé plus tôt dans le `PATH` capturé
    → pas d'effet : l'empreinte porte le chemin trouvé à l'accord ; binaire déplacé → `skipped_unconfirmed`) ;
    `agent_config_change_unconfirmed` (écriture de `CLAUDE.md` de l'espace → saut) ; `same_name_other_workspace`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 hidden_tags
  format_chars copy_under diff_per_file grant_watch agent_binary agent_config same_name` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « automatisations : copie des fichiers accordés, caractères cachés, surveillance de l'accord ».

### Task 10 : plafonds — compteurs, réglages de l'app seule, `maxLiveWorkers`, fenêtre d'usage, coût, travailleurs imputés au parent (voie E)

**Files :** Create `crates/nyris-daemon/src/automations/caps.rs` ; Modify `crates/nyris-daemon/src/{automations/{runner.rs,
mod.rs},orch/workers/{limits.rs,start.rs},chat/mod.rs,db/automations.rs,server.rs}` ; Test : `#[cfg(test)]` de `caps.rs`,
`tests/automations.rs`.

**Interfaces :**
- Consumes : `limits::admit` (J10b) ; `Usage::get` (J6d : `AccountUsage.windows[].used_percent`) ; usage d'un tour
  (`ChatTurn` de J7a, `total_cost_usd` de Claude) ; `orch_dispatches` (J10b : exécution parente d'un travailleur).
- Produces :
  - `caps.rs` :
    - `pub(crate) struct Limits` (champs d'`AutomationLimits`, défauts de la table du §5.6) ; `Limits::read(db)`,
      `Limits::write(db, &v1::AutomationLimits)` (bornes : `run_minutes` ≤ 240, aucun champ à 0) ;
    - `pub(crate) enum Skip { Busy, RateLimited, CostCap, UsageLimit, QueueFull }` → statuts `skipped_busy`,
      `skipped_rate_limited`, `skipped_cost_cap`, `skipped_usage_limit` ;
    - `pub(crate) fn admit(l: &Limits, own: &v1::OwnLimits, c: &Counters, now: Timestamp) -> Result<(), Skip>` (pur ;
      ordre des refus, figé et testé : 1. exécution vivante de la même automatisation → `Busy` (les événements arrivés
      sont regroupés, 20 au plus, dans la suivante) ; 2. compte du jour ≥ 24 → `RateLimited` jusqu'à minuit du fuseau ;
      3. coût du jour ≥ 5 USD → `CostCap` ; 4. fenêtre d'usage ≥ 80 % → `UsageLimit` ; 5. vivantes en tout ≥ 3 → attente
      de son tour, 30 min, puis `Busy`) ; le plafond propre d'une automatisation ne dépasse jamais celui du démon ;
    - `pub(crate) fn charge(state, chat_id: &str, tokens_in: u64, tokens_out: u64, cost: Option<f64>)` : remonte au
      `run_id` du chat, ou à celui du chat coordinateur d'un travailleur (`orch_dispatches`) ; jetons ≥ 2 000 000 ou durée
      hors attente ≥ 30 min → `ChatInterrupt`, `capped` ; lectures de cache exclues ;
  - `limits.rs` (J10b) : `admit` compte aussi les exécutions sans humain vivantes dans `orchestration.maxLiveWorkers` ;
  - bras `automation_limits_get` (toute connexion) et `automation_limits_set` (connexion `Desktop` effective seulement,
    sinon `confirm::refusal`).
- [ ] **Step 1 : tests rouges** :
  - `caps.rs` : `refusal_order` (cinq situations, chacune donne la bonne raison dans l'ordre ci-dessus) ;
    `own_limits_capped_by_daemon` ; `day_window_by_timezone`.
  - `tests/automations.rs` : `auto_caps` (quatrième exécution vivante → attente, puis `skipped_busy` à 30 min ; 25ᵉ du
    jour → `skipped_rate_limited` ; durée dépassée → `capped` ; fenêtre d'usage à 80 % → `skipped_usage_limit` ;
    `AutomationLimitsSet` d'une connexion `Cli` → `confirmation_required`) ; `worker_tokens_charged_to_parent` (travailleur
    lancé par le chat d'une exécution, 1,5 M jetons + 0,6 M au parent → `capped`) ; `waiting_not_counted`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  refusal_order own_limits day_window auto_caps worker_tokens waiting_not_counted` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « automatisations : plafonds de débit et de coût, écrits par l'app seule ».

### Task 11 : prévérification, « Exécuter maintenant », annulation, historique et purge (voie E)

**Files :** Create `crates/nyris-daemon/src/automations/precheck.rs` ; Modify `crates/nyris-daemon/src/{automations/
{runner.rs,mod.rs},db/automations.rs,server.rs}` ; Test : `#[cfg(test)]` de `precheck.rs`, `tests/automations.rs`.

**Interfaces :**
- Consumes : `profile::env_allowlist` (tâche 8) ; `process::spawn` (J7a T3, arrêt gradué) ; `human_gesture`.
- Produces :
  - `precheck.rs` : `pub(crate) fn shell_argv(os: Os, command: &str) -> Vec<OsString>` (pur : macOS `/bin/zsh -f -c
    <cmd>`, Linux `/bin/bash --noprofile --norc -c <cmd>`, Windows `cmd.exe /d /s /c <cmd>`) ; `pub(crate) async fn
    run(state, cwd: &Path, command: &str, timeout: Duration, path_at_grant: &OsStr) -> PrecheckOutcome` : environnement
    `env_allowlist` seul ; sortie 0 → `Pass` ; autre sortie, erreur, délai (60 s par défaut, 600 au plus) → `Fail { exit,
    output }` avec 4 Kio de sortie (fin gardée ; le masquage des valeurs exactes est branché en tâche 12) →
    `skipped_precheck` ;
  - bras `automation_run_now` : accord de la version courante exigé (`grant_required`, sortie 3 pour un agent) ; niveau
    accordé complet → `human_gesture` exigé, sinon `confirm::refusal` ; aucune prévérification ; `TriggerKind::Manual` ;
  - bras `automation_run_cancel` : `ChatInterrupt` puis `ChatStop`, `cancelled` ; exécution déjà finie → `invalid_argument` ;
  - historique : `Db::runs_purge(now)` au démarrage et chaque heure — 100 dernières exécutions finies par automatisation,
    rien de plus de 90 jours, jamais une exécution non finie ; `automation_remove` supprime ses exécutions (destructive de
    J8 côté CLI) ; ses chats restent dans l'historique de J7 ; `automation_runs_list` (plus récentes d'abord, `limit`
    défaut 100).
- [ ] **Step 1 : tests rouges** :
  - `precheck.rs` : `shell_argv_per_os` ; `precheck_no_startup_files` (`HOME` temporaire dont `.zshrc` et `.bashrc`
    écrivent un fichier → absent après une prévérification) ; `output_kept_4k`.
  - `tests/automations.rs` : `auto_precheck` (sortie 1 → `skipped_precheck`, sortie gardée ; « Exécuter maintenant » →
    chat lancé sans prévérification ; environnement de la prévérification sans variables de jeton) ;
    `run_now_needs_grant` (agent → `grant_required`, sortie 3) ; `run_now_full_access_human_only` ; `cancel_run` ;
    `history_retention` (105 exécutions finies + 1 en cours → 100 + 1 gardées ; une de 91 jours effacée).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  shell_argv precheck_no output_kept_4k auto_precheck run_now cancel_run history_retention` → FAIL.
- [ ] **Step 3 :** implémenter ; en-tête : Orca `automation-run-retention.ts`.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « automatisations : prévérification sans profil de shell, exécuter maintenant, historique ».

### Task 12 : « Besoin de vous » côté démon et filtre de secrets (module pur, messages retenus, `OutboundHoldAnswer`) (voie E)

**Files :** Create `crates/nyris-daemon/src/automations/needs_you.rs`, `crates/nyris-daemon/src/outbound/{mod.rs,filter.rs,
holds.rs}` ; Modify `crates/nyris-daemon/{Cargo.toml,src/lib.rs,src/server.rs,src/trackers/{linear.rs,jira.rs},
src/forge/create.rs,src/activity_feed.rs,src/notify/*}` (J11c : `NotifyKind`), `crates/nyris-app/src/notify.rs` (J6c,
J10c T5) ; Test : `#[cfg(test)]` de chaque fichier créé, `notify.rs`, `tests/automations.rs`.

**Interfaces :**
- Consumes : cartes ouvertes des chats (J7b `PermissionCard`, `QuestionCard`) ; `Chats::respond` (J7b `ChatRespond`) ;
  `activity_feed::record` (J10c) ; `terminals::login_env` (J2) ; sources de J10e (`token_env`) ; `NotifyKind` (J11c) ;
  `aho-corasick`, `zeroize`, `base64` (directs à cette tâche), `regex`.
- Produces :
  - `filter.rs` (en-tête : Orca `bot-tool-redaction.ts`, `bot-tool-secret-scrub.ts`) :
    - `pub(crate) struct Filter` : `Filter::build(values: Vec<(String /* nom */, Zeroizing<String>)>) -> Filter` (valeurs
      de 8 signes ou plus seulement) ; automate `aho-corasick` sur, pour chaque valeur : la valeur, ses trois alignements
      base64 standard et base64url, son hexadécimal minuscule et majuscule, son encodage URL (`%XX` majuscules) ;
      reconstruit à chaque changement des sources, l'ancien effacé (`zeroize`) ;
    - **alignements base64** : pour `k` dans 0, 1, 2 : encoder (`k` octets nuls) ‖ valeur, sans remplissage ; garder les
      caractères d'indice `ceil(8k/6)` (inclus) à `floor(8(k+n)/6)` (exclu), `n` = longueur de la valeur en octets ; la
      sous-chaîne ainsi gardée ne dépend que de la valeur ;
    - `pub(crate) enum Hit { Value { name: String }, Shape { kind: &'static str } }` ;
    - `pub(crate) fn scan(&self, text: &str) -> Vec<(Range<usize>, Hit)>` (texte entier, avant toute découpe) ;
    - `pub(crate) fn mask(&self, text: &str) -> String` (`[secret retiré]`) ; `pub(crate) fn redact_exact(&self, text:
      &str) -> String` (valeurs exactes seulement : journaux, erreurs de `curl`, registre des webhooks, sortie gardée de
      la prévérification — branchée ici dans `precheck::run`) ;
    - formes (couche 2, `regex`) : préfixes `ghp_`, `gho_`, `ghu_`, `ghs_`, `github_pat_`, `glpat-`, `xox[abposr]-`,
      `xapp-`, `sk-`, `sk-ant-`, `lin_api_` suivis de 16 signes ou plus de `[A-Za-z0-9_-]`, `AKIA[0-9A-Z]{16}`,
      `AIza[0-9A-Za-z_-]{35}`, jeton Telegram `\d{5,15}:[A-Za-z0-9_-]{30,80}`, `-----BEGIN [A-Z ]*PRIVATE KEY-----`, JWT
      `eyJ[A-Za-z0-9_-]+\.eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+`, ligne `^\s*[A-Z0-9_]*(TOKEN|SECRET|PASSW|API_KEY|APIKEY|
      PRIVATE|CREDENTIAL|AUTH)[A-Z0-9_]*\s*=\s*\S{8,}` ;
    - `pub(crate) fn attachment_refused(path: &Path) -> bool` : `.env*`, `*.pem`, `*.key`, `id_*`, `.ssh/`, `.aws/`,
      `.netrc`, `.npmrc`, `.pypirc`, `.git-credentials`, `.kube/`, `.docker/config.json` ;
    - sources des valeurs : variables `token_env` des sources de J10e et des connecteurs tenus en variable (J13f), et les
      variables de l'environnement de connexion dont le nom contient `TOKEN`, `SECRET`, `PASSW`, `API_KEY`, `APIKEY`,
      `PRIVATE`, `CREDENTIAL` ou `AUTH` ; tenues en mémoire seulement, jamais écrites ni journalisées ni passées à un
      enfant (exception nommée de la spec §5.18) ;
  - `outbound/mod.rs` : `pub(crate) enum OutboundTarget { Linear { source_id: String, op: String, args_json: String },
    Jira { … }, Forge { host: String, repo: String, op: String, args_json: String } }` (sérialisé dans
    `outbound_holds.target` **sans** le texte ; J13d et J13f ajoutent leurs variantes) ; `pub(crate) fn guard(state,
    source: &str, target: &OutboundTarget, text: &str, bot_id: Option<&str>) -> Result<(), v1::Error>` : aucune
    correspondance → `Ok` ; sinon ligne `outbound_holds` (texte **masqué** seulement, raison « il contenait la valeur de
    $<NOM> » ou « une forme de jeton »), carte `held`, `outbound_held` (sortie 3) ;
  - branchement (spec §5.18, « toute requête du démon qui publie un texte hors de Nyris quand le chat appelant a un rôle
    `run`, `conversation`, `look_around`, `reply_only` ou un `bot_id` ») : `LinearCall` et `JiraCall` en écriture (J10e),
    création de PR et commentaires de `forge/create.rs` (J5d) et de la revue (J5b) passent `guard` quand `role_of` ou
    `chats.bot_id` le demande ;
  - `holds.rs` : bras `outbound_hold_answer` (`Desktop` ou genre humain du lien seulement, sinon `confirm::refusal`) :
    `send_masked` → la cible est rejouée avec le texte masqué ; sinon `discarded` ;
  - `needs_you.rs` : `pub(crate) fn list(state, bot_id: Option<&str>) -> v1::NeedsYou` (calculée, rien de plus en base :
    automatisations sans accord → `grant` ; exécutions `waiting{permission|question}` → `permission`/`question` tirées de
    la carte **enregistrée** du chat (jamais du texte de l'agent), choix `allow_once`, `deny` ; sauts `skipped_untrusted`
    sans confiance depuis → `trust` ; retenues non décidées → `held`) ; `pub(crate) fn answer(state, conn, req) ->
    Result<(), v1::Error>` : connexion locale non `Desktop` → `confirmation_required` ; `allow_once`/`deny` →
    `Chats::respond` (« Oui » une fois, « Non » avec la raison), jamais `ALLOW_ALWAYS` ; une carte `grant` ne se répond
    pas ici (`invalid_argument` : accorder passe par `AutomationGrant`) ; `NeedsYouChanged` à chaque changement ;
  - `activity_feed.rs` : `KINDS` gagne `run_finished`, `run_failed`, `run_skipped_grant`, `run_waiting`,
    `grant_pending`, `outbound_held` (tableau de taille fixe : sa longueur change, ses tests suivent) ; `needs_human`
    vrai pour `run_waiting`, `grant_pending`, `outbound_held` ;
  - notifications : J11c `NotifyKind::NeedsYou` (texte générique « Nyris » / « Une validation vous attend ») ; app
    `notify.rs` : une carte nouvelle de `NeedsYouChanged` → notification système (catégorie « Agents »), clic → chat de
    l'exécution (avant J13b) ;
  - `exit_for` : `outbound_held` → 3 (tâche 1).
- [ ] **Step 1 : tests rouges** :
  - `filter.rs` : `exact_value_plain` ; `filter_encodings` (valeur de 23 octets aux décalages 0, 1, 2 dans un base64 plus
    long, en base64url, en hexadécimal minuscule et majuscule, en encodage URL → `Hit::Value`) ;
    `base64_alignment_formula` (pour `k` = 0, 1, 2 et des longueurs 8 à 40 : la sous-chaîne gardée apparaît dans
    l'encodage de `préfixe aléatoire ‖ valeur` dès que la longueur du préfixe vaut `k` modulo 3) ; `shapes` (un exemple
    par forme, plus trois faux positifs proches qui ne sortent pas : `sk-` suivi de 4 signes, `eyJ` seul, `TOKEN=` vide) ;
    `short_values_ignored` (7 signes) ; `attachment_paths` ; `precheck_output_masked` (sortie de prévérification qui
    cite la valeur → `[secret retiré]` en base) ; `filter_budget` (4 Kio, 50 valeurs → ≤ 2 ms, médiane de 20,
    mesure dans le test).
  - `tests/automations.rs` : `outbound_secret_hold` (chat de rôle `run` qui lance `linear comment add` avec la valeur de
    `LINEAR_API_KEY` → rien envoyé au faux `curl`, carte `held`, `held_row_has_no_value` ; « Envoyer la version masquée »
    → le faux reçoit le texte masqué) ; `agent_cannot_answer_own_card` (`NeedsYouAnswer` du chat qui attend →
    `confirmation_required`, la carte reste ouverte) ; `needs_you_from_record_not_agent_text` ;
    `permission_allow_once_only`.
  - app `notify.rs` : `needs_you_notifies_once`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 exact_value filter_ base64_alignment shapes short_values attachment_paths precheck_output_masked
  outbound_secret
  agent_cannot_answer needs_you_ permission_allow_once` → FAIL.
- [ ] **Step 3 :** implémenter ; contrôle de licence des trois crates rendus directs.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « démon : Besoin de vous, filtre de secrets, messages retenus ».

### Task 13 : CLI `nyris automations` (verbes J13a), guide, verbes de J14 qui refusent (seule)

**Files :** Create `crates/nyris-cli/src/{automations.rs,later.rs}`, `crates/nyris-cli/tests/automations.rs`,
`crates/nyris-cli/guides/nyris-cli/automations.md` ; Modify `crates/nyris-cli/src/main.rs` ; Test : `#[cfg(test)]` de
`automations.rs`, `tests/automations.rs`.

**Interfaces :**
- Consumes : `consent::{confirm, confirm_destructive, YesArg, human}`, `output::{need_cap, emit, Failure}`, `select.rs`
  (J8a) ; `Caller::from_env` ; `schedule::describe` ; client (tâche 1).
- Produces :
  - `nyris automations` : `list [--host <h>] [--bot <poignée>]`, `show <id>`, `create`, `edit <id>`, `remove <id>
    [--yes]` (destructive), `run <id>`, `runs <id> [--limit n]`, `cancel-run <run>`, `grant <id>` (**sans** `--yes` ni
    `--approve` : la commande lit `AutomationGrantReview`, puis `consent::confirm` avec l'action `AutomationGrant { id,
    digest }` ; un agent sort avec 3), `pause <id>`, `resume <id>` ;
  - options de `create`/`edit` : `--name`, `--prompt <texte>` | `--prompt-file <chemin>` (`-` = stdin), `--agent`,
    `--model`, `--effort`, `--permission default|accept-edits|full`, `--workspace <sélecteur>` | `--project <sélecteur>
    --per-run [--base <branche>]`, `--host <hôte>`, planning (`--hourly [--minute m]`, `--daily HH:MM`, `--weekdays
    HH:MM`, `--weekly <jour> HH:MM`, `--cron "<cinq champs>"`, `--rrule "<règle>"`), `--once [--by <instant ISO ou
    durée>]`, `--timezone <IANA>`, `--precheck <commande> [--precheck-timeout <s>]`, `--reuse-session`, `--grace <min>`,
    `--extra-arg <arg>` (répétable) ; sortie `{"id": …, "grant": "pending"}` (JSON) ou « Créée : <id> — en attente de
    votre accord (nyris automations grant <id>) » ;
  - texte : `list` en colonnes (nom, hôte, agent, déclencheurs en mots, prochaine, dernière, accord) ; `show` : la
    définition et l'accord ; `runs` : états en mot ;
  - `later.rs` : sous-commandes `google`, `gmail`, `calendar`, `drive`, `docs`, `sheets`, `contacts` (arguments
    libres, cachés de l'aide générale) → `Failure::new("not_in_this_release", "Connecteur Google et outils de bot : J14")`,
    sortie 1 ;
  - guide `automations.md` (référence `automations` du guide `nyris-cli`, forme de J8a) : verbes, options, « une
    automatisation écrite par un agent attend l'accord de l'humain », codes de sortie.
- [ ] **Step 1 : tests rouges** (`tests/automations.rs`, `assert_cmd`, démon réel) : chaque verbe en texte et en
  `--json` ; `create_returns_pending` ; `grant_from_agent_exits_3` (`CLAUDECODE=1`) ; `grant_has_no_yes` (`--yes` →
  erreur d'usage 2, rien accordé) ; `remove_needs_yes_without_human` ; `google_verbs_not_in_release` (`nyris gmail search
  x` → 1, `not_in_this_release`) ; `need_cap_message` (démon sans `automations.v1` → phrase de J8a).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-cli --test automations -- --test-threads=3` → FAIL.
- [ ] **Step 3 :** implémenter ; écrire le guide.
- [ ] **Step 4 :** → PASS ; `agent_context` (J8a) à jour (le schéma liste `automations`).
- [ ] **Step 5 :** commit « CLI : nyris automations, verbes de J14 qui refusent ».

### Task 14 : nettoyage — règle « Exécutions d'automatisation » ; lignes du fil d'activité (seule)

**Files :** Modify `crates/nyris-daemon/src/upkeep/{policy.rs,rules.rs}` (J5e ; pas de `blockers.rs`, pré-vol J9/J10
C9), `crates/nyris-daemon/src/automations/runner.rs`, `crates/nyris-app/src/settings_window/` (page de nettoyage de
J5e, champ de jours), `crates/nyris-app/src/activity/feed.rs` (icônes et libellés des genres neufs) ; Test :
`#[cfg(test)]` des modules, `tests/upkeep.rs` (J5e).

**Interfaces :**
- Consumes : `Rules.automation_runs` (`CleanupPolicy.automation_runs = 7`, posé « sans effet » par J5e), `Input`,
  `evaluate` ; `workspaces.created_by_run` ; `activity_feed::record` (tâche 12).
- Produces :
  - `Rules` gagne `automation_run_days: u32` (`normalize` : absent → 1, borné par `MIN_DAYS`/`MAX_DAYS`) ; la règle
    `automation_runs` (désactivée par défaut, comme chez Orca) retient un espace `created_by_run` dont l'exécution est
    finie depuis `automation_run_days` jours, avec la raison « Exécution d'automatisation finie » ;
  - fil d'activité : `runner` écrit `run_finished`, `run_failed` (exécution finie, échouée), `run_skipped_grant`
    (`skipped_unconfirmed`), `run_waiting` (en attente de l'humain) ; titre : nom de l'automatisation et état, jamais la
    réponse ; l'app montre ces lignes avec une icône par genre et le mot de l'état.
- [ ] **Step 1 : tests rouges** : `automation_rule_disabled_by_default` ; `automation_rule_after_days` (finie depuis
  1 j + 1 ms → retenue ; non finie → non ; espace sans `created_by_run` → non) ; `run_activity_lines` (quatre genres,
  titres sans réponse d'agent) ; app : `feed_shows_run_kinds`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 automation_rule run_activity feed_shows_run` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « nettoyage : exécutions d'automatisation ; fil d'activité des exécutions ».

### Task 15 : bout en bout, budgets, notices, `features.md` (seule)

**Files :** Modify `crates/nyris-daemon/tests/automations.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test :
`auto_grant_binding`, budgets, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - `tests/automations.rs` : `auto_grant_binding` (bout en bout du §6 : définition créée par un faux agent → en attente ;
    `grant` de l'agent → 3 ; accord par l'app → exécution planifiée lancée, profil fermé relu dans `argv` ; modification
    → saut `skipped_unconfirmed` et carte ; `--yes` sans effet) ; `digest_budget` (bot simulé de 200 skills sous un
    dossier temporaire → `tree_digest` ≤ 20 ms, médiane de 5) ; `start_budget` (horloge simulée : départ ≤ 3 min + 1 s
    après l'heure).
  - `THIRD_PARTY_NOTICES.md`, section Orca : « modèle d'automatisation (préréglages, sous-ensemble de RRULE,
    prévérification et ses 60 s, « Exécuter maintenant » sans prévérification, grâce de 720 min, étalement de 3 min, 100
    exécutions gardées, attentes `once`) ; politique de lecture seule et refus d'outils (`bot-look-around-policy.ts`) ;
    masquage des valeurs de jeton (`bot-tool-redaction.ts`) ».
  - `docs/features.md` : table ci-dessous.
- [ ] **Step 1 :** écrire les trois tests → FAIL (budgets non mesurés).
- [ ] **Step 2 :** notices, `features.md`.
- [ ] **Step 3 :** suite complète une fois : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p
  nyris-fake-forge -p nyris-fake-tracker`, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace --
  --test-threads=3`, clippy du workspace, clippy Windows du démon, `cargo fmt --all --check` → verts.
- [ ] **Step 4 :** commit « J13a : bout en bout, notices, features.md ».

## `docs/features.md` : lignes de J13a

| Ligne | Après J13a | Tâche |
|---|---|---|
| 756 automatisations | `[~]` « planning (préréglages, cron, RRULE), cible, prévérification, grâce, reprise, à la demande, historique, annulation, accord par empreinte (J13a) ; page : J13b » | 3–11 |
| 461 `automations …` | `[~]` « `list|show|create|edit|remove|run|runs|cancel-run|grant|pause|resume` (J13a) ; `trigger-options|watch-pr` : J13c » | 13 |
| 743 « Besoin de vous » | `[~]` « file côté démon : accords, permissions, questions, confiance, messages retenus (J13a) ; page : J13b ; bots : J13d ; accès : J13f » | 12 |
| 744 qui peut demander, sécurité | `[~]` « règles imposées : accord par empreinte, profil fermé, courtier, filtre de secrets (J13a) ; liste par bot : J13f » | 5, 7, 8, 12 |
| 153 nettoyage automatique | note ajoutée « règle « Exécutions d'automatisation » (J13a) » | 14 |
| 233 OAuth des hôtes | note « → J14, avec le connecteur Google (stockage sûr) » | 15 |
| 465 `bot memory …` | note « `bot tools|tools add|connect|rm` → J14 (relais MCP à secrets) ; le reste : J13e » | 15 |
| 467 `bot composio`, `bot google-setup` | note « → J14 ; les verbes refusent avec `not_in_this_release` (J13d) » | 15 |
| 469–472 `google`, `gmail`, `calendar`, `drive`, `docs`, `sheets`, `contacts` | note « → J14 ; les verbes refusent avec `not_in_this_release` (J13a) » | 13, 15 |
| 746 Composio | note « → J14 (relais MCP à secrets) » | 15 |
| 751 Feishu / Lark | note « → J14 » | 15 |
| 755 Google | note « → J14 (OAuth, stockage sûr) » | 15 |
| 760 artefacts publics | note « → J14, avec les autres partages par lien » | 15 |
| 695 réveil des connecteurs | `[x]` « remplacé : le démon est le seul à écouter et à scruter (J13, spec §5.24) » | 15 |
| 696 contrats des connecteurs | note « → J13f, J13g (`bots.proto`) ; aucun schéma de service » | 15 |
| 697 service de connecteurs | `[x]` « remplacé par des connecteurs locaux, sans service (J13) » | 15 |

Un `[~]` posé ici passe à `[x]` dans le dernier plan qui livre sa part.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| `schedule::upcoming` et `describe` dans l'éditeur ; `ConfirmHuman.grant` rendu (différence par fichier) ; « Exécuter maintenant » enchaîne la modale | J13b T2, T3, T4 |
| Cartes « Besoin de vous » dessinées (accord, permission, question, confiance, retenue) | J13b T6 |
| `Trigger` gagne GitHub, Linear, webhook (40–49) ; `untrusted_trigger` vrai pour eux ; `runner::start(…, Event|Webhook, Some(ThirdParty))` ; table `trigger_events` | J13c T1, T5 |
| Fichier de secret `0600` (`token_file_unsafe`), lu par le démon pour le HMAC | J13c T7 (repris par J13f T2) |
| Dossier du bot dans `contents_of` (`tree_digest` sans `MEMORY.md`, `memory-history/`, `avatar.*`) ; `GrantWatch` sur ce dossier ; `hidden_characters` sur `SOUL.md` et `SKILL.md` ; `role_read_only` étendu aux gestes de bot | J13d T4 |
| `OutboundTarget` gagne les sorties de bot (chat d'accueil, `--results-to`, mémoire, caractère, pièces jointes) | J13d T10 |
| `broker::look_around_read` (liste blanche) ; rôle `reply_only` pour l'entretien et l'avatar | J13e T2, T3 ; J13d T11 |
| Valeurs des connecteurs tenues en variable ajoutées au `Filter` ; `OutboundTarget` des connecteurs ; débit sortant | J13f T2, T6 |
| `contents_of` du workflow ; `GrantWatch` du fichier | J13h T4 |

## Self-review

- **Couverture de la spec** : règle 1 → 4, 5, 9 ; règle 2 → 4, 7, 8 ; règle 3 → 6 (`frame_input`), 8 ; règle 4 → 12 ;
  règle 5 → 10 ; §5.2 → 4, 5, 9 ; §5.3 → 4, 7, 8 ; §5.4 → 3, 6 ; §5.5 → 6, 8, 11, 14 ; §5.6 → 10 ; §5.12 (démon) → 12 ;
  §5.18 (module, retenues, branchement J10e/J5) → 12 ; §5.28 (exécutions) → 14 ; §5.30 lignes J13a → 5, 7, 10, 11, 12 ;
  §5.31 J13a → 13 ; §5.32 → 2 ; §5.33 J13a → 1 ; §5.36 (départ, empreinte, filtre) → 12, 15 ; §6 : `auto_schedule_runs`,
  `auto_grant_binding`, `auto_full_access_untrusted`, `auto_broker_never_yes`, `auto_role_read_only`, `auto_caps`,
  `auto_precheck`, `outbound_secret_hold`, `closed_profile`, `grant_watch`, `untrusted_repo_skipped`,
  `filter_encodings`, tests purs de planning, d'empreinte, d'accord, du courtier, des plafonds, du filtre, de
  l'encadrement ; `cli_covers_requests` → J13h ; §7 J13a : quinze tâches, une pour une ; §8 l. 756, 461 et les renvois
  vers J14 → 15.
- **Types** : `Plan`, `upcoming`, `describe` (3) repris par J13b ; `definition_digest`, `tree_digest`, `contents_of`
  (4) par J13d, J13h ; `GrantReview`, `review`, `summary_text` (5, 9) par J13b, J13d ; `runner::start`, `ThirdParty`,
  `UnattendedLaunch`, `LaunchGrant` (6, 7) par J13c, J13d ; `Verdict`, `decide`, `look_around_read`, `role_of` (7) par
  J13d, J13e ; `profile::{claude, codex_policy, env_allowlist, reply_only_agent}` (8) par J13d, J13e ; `GrantWatch` (9)
  par J13d, J13h ; `caps::{admit, charge}` (10) par J13c, J13d ; `Filter`, `guard`, `OutboundTarget` (12) par J13c, J13d,
  J13f.
- **Numéros** : `Request` 514–529, `Response` 248–253, `Event` 102–104, champs 320–322, migration 0018 ; vérifiés au
  Step 0 de la tâche 1 ; table relue sur J12a avant le commit de ce plan.
- **Review Focus** : les cinq lignes ont leur test dans la tâche propriétaire (5, 12 ; 3, 6 ; 8, 9, 11 ; 12 ; 7, 8).
- **Proportion** : signatures, valeurs de la spec, colonnes, tests ; aucun corps hors de la formule des alignements
  base64 et de l'ordre des refus, que ni signature ni test ne fixent.
