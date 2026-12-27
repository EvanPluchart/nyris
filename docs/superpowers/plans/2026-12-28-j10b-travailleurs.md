# J10b — Travailleurs supervisés : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** deuxième étage de J10, **J10a → (J10b ∥ J10d) → (J10c ∥ J10e)** (spec §10). J10b (ce plan,
**11 tâches**) part de `main` **après la fusion de J10a**. Il tourne en parallèle de J10d, avec un seul agent lourd
chacun. J10c attend J10b.

**Ce plan remplace `2026-12-24-j10b-travailleurs.md`.** L'ancien fichier reste comme historique ; un constructeur ne
le suit plus. Ses numéros (236–253, `TeamRegister`, `OrchLimitsSet`, `CleanupPolicy.orchestration_worker_days`) sont
caducs.

**Goal :** à la fin de J10b, un coordinateur Claude lance trois travailleurs Codex dans trois nouveaux espaces, finit
son tour, et chaque `worker_done` le réveille. Un travailleur qui plante échoue sa tâche au troisième échec. Un
redémarrage du démon ne tue ni ne relance personne. Aucun agent n'obtient l'accès complet, une permission d'outil ou
la confiance d'un dépôt sans geste humain. `nyris claude-teams` ouvre une équipe Claude en panneaux natifs.

**Architecture :**
- **Protocole** : section `// J10b` de `proto/nyris/v1/orchestration.proto` (fichier de J10a) ; bras 234–242 et
  115–117 de `daemon.proto` ; champs `Workspace.created_by_dispatch = 54` (`project.proto`),
  `TerminalInfo.dispatch_id = 28`, `TerminalInfo.team_id = 29` (`terminal.proto`), `OperationResult.dispatch_id = 11`
  (`worktree.proto`), `AgentHookEvent.tool_input = 26` (`agent.proto`) ; capacité `orchestration.workers.v1`
  (`CAP_ORCH_WORKERS`, `crates/nyris-protocol/src/lib.rs`). **Aucune migration** : J10a a posé `0015` pour tout J10.
- **Runtime** (pur) : `crates/nyris-runtime/src/{preamble.rs,tmux.rs}` (neufs) ; `agents.rs` gagne
  `permission_keys` ; `client.rs` gagne une méthode par requête.
- **Démon** :
  - neufs : `orch/workers/{mod.rs,start.rs,launch.rs,item.rs,consent.rs,settle.rs,recover.rs,observe.rs,life.rs,
    limits.rs,permissions.rs}`, `orch/teams.rs`, `agents/codex_prepare.rs`, `db/orch_dispatches.rs` ;
  - modifiés : `server.rs` (bras, `mutates`, `CAPABILITIES`), `projects/create.rs` (`created_by_dispatch`),
    `db/projects.rs`, `upkeep/cleanup/{evidence.rs,rules.rs}`, `agents/mod.rs` (J6a, `tool_input`), `confirm.rs`
    (J8a/J8b, `lifts_permissions`, `describe`), `agents/launch.rs` (J6b, bornes) ; tests `tests/{workers.rs,teams.rs}`
    (neufs), `tests/upkeep.rs`.
- **CLI** : `crates/nyris-cli/src/{orch_workers.rs,claude_teams.rs}` (neufs) ; `orchestration.rs` (J10a) route les
  verbes de J10b ; `agent.rs` (J8b) gagne `hooks prepare-codex` ; `hook.rs` (J6a) remplit `tool_input` ; `main.rs`
  gagne `claude-teams` et `tmux` (caché).
- **App** : une seule touche, tâche 10 : entrée « Claude (équipes) » du menu « Nouvel agent » (J6b,
  `crates/nyris-app/src/agents/menu.rs`).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14 (protox), rusqlite 0.44, clap 4, serde_json, sha2, subtle,
uuid, gpui `=0.3.0`, gpui-kit 1.0.0 ; binaires `git`, `claude`, `codex` (faux en test). **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-28-j10-orchestration-taches-design.md`. Sections utilisées : §2 objectifs 1
et 3 ; §3 (délais, numéros, protocole additif) ; §5.1 ; §5.2 (expéditeur, `OrchCaller`) ; §5.6 en entier ; §5.7 en
entier ; §5.9 (lignes travailleurs) ; §5.10 (`new-child`, `created_by_dispatch`) ; §5.11 ; §5.12 (délégation) ;
§5.13 ; §5.20 (lignes J10b) ; §5.21 (`orch_dispatches`, `orch_human_cards`, `orch_requests`, `workspaces`,
`terminals`) ; §5.22 (J10b, codes) ; §6 (lignes J10b) ; §8 (agents, journaux) ; §9 ; §10, §10.1 ; §11 (l. 540, 541,
543, 146, 267, 268, 402, 478, 479, 484, J5e) ; **§15 entier**, qui prime : §15.1 points 1, 6, 7 ; §15.2 Q1, Q2, Q3,
Q4, Q5, Q12, Q13, Q18 ; §15.3 points 1, 3, 4, 6, 7.

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193` :
- `src/cli/specs/{orchestration,orchestration-worker-specs}.ts` (verbes, options de `dispatch`, `dispatch-show`,
  `brief`, `worker-*`) ;
- `src/main/runtime/orchestration/workers/launch/worker-dispatch-preamble.ts` (forme du préambule) ;
- `src/main/runtime/orchestration/db/dispatch-context/{dispatch-completion,dispatch-circuit-breaker}.ts` ;
- `src/main/runtime/orchestration/coordinator/escalation/coordinator-escalation-triage.ts` ;
- `src/shared/orchestration/{orchestration-timing-budgets,workers/nested-worker-depth}.ts` ;
- `src/shared/terminal/input/agent-smart-keys.ts` (Claude : `1` accepte, Échap refuse ; Codex : `y` accepte, `n`
  refuse « cette demande seule », Échap « drop every queued approval ») ;
- `src/main/runtime/terminal/launch/claude-agent-teams-shim-env.ts`,
  `src/main/runtime/terminal/agent-teams/claude-agent-teams-tmux-dispatcher.ts`,
  `src/shared/agent-launch/startup/claude-agent-teams-tmux-compat.ts` (`isDirectClaudeCommand`,
  `--teammate-mode`) ;
- `src/cli/runtime/connection/runtime-access-denied.ts`, `src/cli/specs/agent-hooks.ts`.

**Écarts avec la spec et décisions du plan :**
1. Ruling: `CodexPrepare` et `TeamTmux` répondent par `WorkerOutput` (champ `items` pour la liste des entrées
   approuvées), `WorkerPermission` et `WorkerEnd` par `OrchReceipt` de J10a — le bloc J10b n'a que trois réponses
   (115–117) et la réserve 125–129 appartient à l'après-J10 — coût si faux : une sortie JSON un peu moins typée pour
   deux commandes.
2. Ruling: `dispatch --task <t> --terminal <id> --inject` est la forme d'Orca de `worker-start --task --terminal` :
   la CLI envoie `WorkerStart` (opération longue) ; `OrchDispatch` ne crée jamais d'affectation. `INJECT` renvoie le
   préambule rangé d'une affectation existante à sa cible (`brief --dispatch <d> --inject`), `SHOW` sert
   `dispatch-show --task` (et l'aperçu de `dispatch` sans `--inject`), `BRIEF` sert `brief --dispatch` — une seule
   voie d'adoption garde un seul jeu de gardes (§5.7) — coût si faux : `dispatch` sans `--inject` ne crée rien (aperçu
   seul, la sortie le dit).
3. Ruling: en J10b, la proposition d'`approve` arrive à l'humain par le chemin « courrier pour l'humain → notification
   de J6c » que J10a a posé (§5.4), avec le `dispatch_id` qui ouvre le terminal du travailleur ; aucune ligne de l'app
   n'est touchée hors de la tâche 10 — la consigne de découpage réserve l'app à l'entrée de menu, et J10c pose la
   carte — coût si faux : un clic de plus pour trouver le travailleur jusqu'à J10c. La mention « Travailleur de
   <exécution> » de la carte d'espace (§5.10) passe à J10c pour la même raison.
4. Ruling: la ligne d'activité du travailleur muet (§5.6 cas 4) est écrite par J10c ; J10b n'envoie que l'escalade
   et publie `OrchChanged` — `activity.v1` est la capacité de J10c — coût si faux : le fil d'activité ne montre les
   muets qu'à partir de J10c.
5. Ruling: la liste blanche de `claude-teams` (§15.3 point 4) est fixée ici :
   - tête : `--model`, `--resume`/`-r`, `--continue`/`-c`, `-p`/`--print`, `--teammate-mode`, `--verbose` ;
   - coéquipier (`split-window`, `respawn-pane`) : les mêmes, plus `--agent-id`, `--agent-name`, `--team-name`,
     `--agent-color`, `--parent-session-id`, `--plan-mode-required` (à vérifier au Step 0 de la tâche 10) ;
   - elle ne s'applique qu'à une équipe ouverte par un appelant non humain ; une équipe ouverte par un humain garde
     ses options ; dans tous les cas, `split-window` n'accepte qu'une commande directe de `claude` (forme
     `isDirectClaudeCommand` d'Orca : aucun `;&|<>` ni accent grave, premier mot `claude`) —
   un agent ne doit rien glisser à Claude qui élargisse ses droits, et l'humain a consenti à l'ouverture — coût si
   faux : une option utile manque à une équipe d'agent ; elle s'ajoute à la liste en une ligne.
6. Ruling: le consentement de l'équipe (`bypass_consented`) vit en mémoire, par `team_id`, et vaut faux après un
   redémarrage — aucune table neuve sans migration, et faux est le côté sûr — coût si faux : une équipe humaine perd
   ses options de contournement sur ses coéquipiers lancés après un redémarrage.
7. Ruling: `tool_input` passe par `projects/redact.rs::redact` avant d'entrer dans le corps d'une escalade (seul
   endroit où il touche la base) — une commande peut porter un jeton — coût si faux : un jeton masqué à tort dans
   une escalade.
8. Ruling: les touches de permission vivent dans `nyris_runtime::agents::permission_keys(id)`, pas dans `AgentDef` —
   deux agents sur 47 en ont, et un champ neuf toucherait 47 entrées du catalogue — coût si faux : une table à côté
   du catalogue.
9. Ruling: `--report-path` est vérifié lexicalement (chemin normalisé sans `..` qui sort, sous la racine du worktree
   de l'affectation), jamais ouvert ni résolu sur disque par le démon (§15.3 point 7) — résoudre un lien symbolique
   serait déjà le lire — coût si faux : un lien symbolique du worktree peut viser dehors ; seul l'humain l'ouvre,
   par l'éditeur de J9 et ses propres gardes.

## Numéros de J10b (recopiés de la spec §10.1 et §15.4)

| Ressource | Numéros de J10b |
|---|---|
| `Request` (`daemon.proto`) | 234 `worker_start`, 235 `worker_get`, 236 `worker_read`, 237 `worker_list`, 238 `worker_end`, 239 `worker_permission`, 240 `orch_dispatch`, 241 `codex_prepare`, 242 `team_tmux` |
| `Response` | 115 `worker`, 116 `workers`, 117 `worker_output` |
| `Event` | — (J10b publie `OrchChanged`, 35, de J10a) |
| `AppCommand` | — |
| `AgentHookEvent` (`agent.proto`, bloc J10 26–35) | 26 `tool_input` |
| `Workspace` (`project.proto`, bloc J10 54–63) | 54 `created_by_dispatch` |
| `TerminalInfo` (`terminal.proto`, bloc J10 28–37) | 28 `dispatch_id`, 29 `team_id` |
| `OperationResult` (`worktree.proto`, bloc J10 11–20) | 11 `dispatch_id` |
| `CleanupPolicy`, `WorkspaceUpdate`, `ProjectSettings` | inchangés |
| Migration | aucune (`0015_orchestration.sql` de J10a porte `orch_dispatches`, `orch_human_cards`, `workspaces.created_by_dispatch`, `terminals.team_id`) |
| Capacité | `orchestration.workers.v1` |

Règles de la spec §10.1 : le Step 0 de la tâche 1 vérifie qu'aucun numéro n'est pris ; un plan qui manque de place
s'arrête et le signale, il ne déborde jamais sur le bloc d'un autre. Les messages de J10b vivent dans la section
`// J10b` de `orchestration.proto` ; leurs requêtes portent `OrchCaller caller = 1` (§5.2).

## Carte du parallélisme

Un seul agent lourd (J10d tourne à côté). Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → (9 ∥ 10) → 11**. Les tâches 9
et 10 ne dépendent que de 1 et 2 ; en série, l'ordre 1 à 11 vaut tel quel.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{orchestration,daemon,project,terminal,worktree,agent}.proto`, `nyris-protocol/src/lib.rs`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/server.rs` |
| 2 | démon puis CLI | 2–4 | `nyris-runtime/src/preamble.rs`, `nyris-daemon/src/{orch/workers/{mod,start,launch,item,consent,limits}.rs,db/orch_dispatches.rs,db/projects.rs,projects/create.rs,agents/launch.rs,confirm.rs,server.rs}`, `nyris-cli/src/{orch_workers.rs,orchestration.rs}` |
| 3 | démon puis CLI | 5–8 | `nyris-daemon/src/orch/workers/{settle,recover,observe,life,permissions}.rs`, `nyris-daemon/src/agents/mod.rs`, `nyris-runtime/src/agents.rs`, `nyris-cli/src/{hook.rs,orch_workers.rs}` |
| 4 | démon, CLI, app | 9, 10 | `nyris-daemon/src/{agents/codex_prepare.rs,upkeep/cleanup/{evidence,rules}.rs,orch/teams.rs}`, `nyris-runtime/src/tmux.rs`, `nyris-cli/src/{agent.rs,claude_teams.rs,main.rs}`, `nyris-app/src/agents/menu.rs` |
| 5 | seule | 11 | `nyris-cli/tests/e2e.rs`, guides `nyris-orchestration`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

**Fichiers partagés avec J10d** (règle de la spec §10 : **le second fusionné garde les lignes des deux**) :
- `proto/nyris/v1/daemon.proto` (oneofs `Request`, `Response` : blocs disjoints) ; `worktree.proto`
  (`OperationResult.dispatch_id = 11` ici, `WorkspaceCreate.from_item = 24` en J10d) ;
- `crates/nyris-protocol/src/lib.rs` (constantes `CAP_*`) ; `crates/nyris-runtime/src/client.rs` ;
- `crates/nyris-daemon/src/server.rs` (`dispatch`, `mutates`, `CAPABILITIES`) ;
- `crates/nyris-daemon/src/projects/create.rs` (ici `created_by_dispatch` ; J10d : espace depuis un élément) et
  `agents/launch.rs` (ici bornes ; J10d : agent d'un élément) ;
- `crates/nyris-cli/src/main.rs` (sous-commandes) ;
- `THIRD_PARTY_NOTICES.md`, `docs/features.md`.

## Global Constraints

**Protocole** (spec §3, §5.22) :
- « Protocole additif » : section `// J10b` de `orchestration.proto` ; capacité `orchestration.workers.v1`. « Sans
  capacité, l'app masque la page et la CLI refuse avec la phrase de J8a (« Ce démon ne gère pas <capacité> »). »
- « Les écritures passent par la `WriteGate` (`mutates`). » Lectures (`worker_get`, `worker_read`, `worker_list`,
  `orch_dispatch` en `SHOW`/`BRIEF`) hors `mutates`.
- Codes de J10b : `worker_limit`, `worker_depth`, `agent_readiness_timeout`, `circuit_broken`, `stop_unknown`,
  `release_unknown`, `deny_unsupported`, `deny_stale`, `placement_unsupported`, `integration_disabled` ; partagés
  avec J10a : `dispatch_not_found`, `dispatch_settled`, `not_dispatch_owner`, `not_run_coordinator`,
  `task_not_ready`, `caller_unknown` ; réutilisés : `bad_agent_token`, `not_an_agent_terminal` (J6a),
  `confirmation_required`, `term_send_refused` (J8).
- États d'une affectation (§15.2 Q5) : `starting`, `ready`, `running`, `settled` (`outcome` : `succeeded`, `failed`,
  `exited`, `lost`, `abandoned`, `circuit_broken`), `released`, `outcome_unknown` ; la vie (`live`, `exited`,
  `unverifiable`) se calcule à l'affichage ; les transitions sont celles de la table de J10a
  (`nyris-runtime/src/orch.rs`).

**Sortie de la CLI** (J8) : objets JSON nus, champs seulement ajoutés ; erreurs sur stderr ; codes 0, 1, 2,
3 (« confirmation ou geste humain requis »), 124 ; `--on` et `--environment` → `placement_unsupported` « Serveurs
appairés : J11 ».

**Consentement** (§5.7, §5.9, §15.2 Q2) :
- « l'accès complet n'est possible que si un humain répond, et `--yes` n'y suffit pas (`confirmation_required`,
  sortie 3) » ; « toujours `HumanConfirm` de J8a (empreinte de la requête exacte, modale de l'app) » ;
  « `worker-start` est confirmé entier, à empreinte égale ».
- « un agent ne peut pas adopter comme travailleur […] un agent que J6 voit en accès complet ou en
  `bypassPermissions` » ; « Mode de permission inconnu […] : refusé à l'adoption par un appelant agent » (§15.3.6).
- « un agent appelant ne satisfait jamais la confiance des scripts de setup […] ni celle d'un chat ».
- « `approve` n'est qu'une proposition » ; « outil et commande sont tirés de la demande enregistrée par J6 ou J7,
  jamais des arguments du coordinateur ».
- « `worker-stop`, `worker-release` » : destructives de J8 (question, ou `--yes`).
- Bornes : « ne s'écrivent que depuis l'app » (par `j10_settings_set`, Request 259 de J10a, §15.2 Q13).

**Sécurité** (§8) :
- « Le pont tmux ne touche que son équipe. » « `claude-teams` venu d'un agent perd ses options de contournement. »
  « Le bac à sable de Codex n'est jamais élargi par Nyris. »
- « Le démon journalise les identifiants (exécution, tâche, affectation) et les codes, jamais le corps d'un message,
  une consigne, un texte de ticket ni un jeton. » `tool_input` n'est jamais journalisé.
- Jamais de secret dans les journaux, le dépôt, `argv` ou l'environnement ; la cale `tmux` n'écrit aucun jeton sur
  disque (elle hérite `NYRIS_AGENT_TOKEN` de l'environnement du terminal, posé par J6a).
- Texte de ticket inséré par `--item` : toujours encadré « Contenu non fiable ».

**Interface** (tâche 10 seulement) : Atelier, graphite `#0e0f11`, barre latérale `#121316` ; un seul accent ambre
`#e0a458`, réservé au focus, au non-lu, à un setup en cours et à la ligne de dépôt ; textes en français ; toute taille
par `zoom::scaled` ; clavier d'abord (l'entrée de menu s'atteint aux flèches).

**Machine et tests** :
- `uptime` avant toute construction lourde ; charge au-dessus du nombre de cœurs → attendre et prévenir.
- `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` avant les tests du démon ;
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p <crates> -- --test-threads=3 <filtres>`.
- Portes de chaque tâche : `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` ; clippy Windows
  du démon (commande de J9a, faux compilateur C) : `nice -n 10 cargo clippy -j 3 --target x86_64-pc-windows-msvc -p
  nyris-daemon --all-targets -- -D warnings` (le démon change dans chaque tâche) ; `cargo fmt --all --check`.
- Faux `claude` et faux `codex` en script, `HOME` et `NYRIS_HOME` temporaires ; aucun implémenteur ne lance
  `nyris-app` ; aucune commande réseau réelle ; aucun `sleep` fixe : horloge suspendue (`tokio::time::pause`) ou
  horloge injectée (`nyris_runtime::clock`) pour 60 s, 2 min, 30 min et 24 h.
- Aucun code GPL lu ; Orca (MIT) seulement.

**Commits** : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, message en français.

## Review Focus

1. **Un coordinateur qui se donne l'accès complet** : `worker-start --full-access --yes` d'un agent ; adoption par
   `--terminal` d'un Claude en `bypassPermissions` ou d'un agent au mode inconnu ; `claude-teams
   --dangerously-skip-permissions` d'un agent ; requête confirmée puis modifiée avant l'envoi. → tâche 4
   (`orch_consent`, `full_access_digest_bound`, `adopt_unknown_mode_refused`), tâche 10 (`teams_allowlist`).
2. **Un travailleur cru mort qui vit** : redémarrage du démon, chat arrêté par le démon, agent muet 30 min, vie
   `unverifiable` : rien arrêté ni relancé ; `lost` garde la tâche `dispatched`. → tâche 6 (`orch_restart_recovery`,
   `silent_worker_escalates_once`).
3. **Une touche qui part sur la mauvaise question** : `deny` ou « Autoriser une fois » après que la demande a changé
   (autre `since_ms`), ou pendant que l'humain tape → `deny_stale`, rien écrit. → tâche 8 (`deny_stale_no_key`,
   `allow_once_same_guard`).
4. **Un compte rendu usurpé** : `worker_done` d'un autre jeton, d'une affectation réglée, d'un coordinateur pour son
   travailleur ; `--report-path` hors du worktree. → tâche 5 (`orch_worker_done_settles`, `report_path_confined`).
5. **Le pont tmux qui sort de son équipe** : `send-keys -t` vers un terminal de l'utilisateur, `kill-pane` étranger,
   `split-window` avec `;` ou une commande autre que `claude`, `send-keys` sur une question de permission. → tâche 10
   (`claude_teams_tmux`, `foreign_pane_refused`, `split_command_direct_only`).
6. **Le nettoyage qui retire un travailleur vivant** : affectation non réglée → bloquant ; libérée depuis 24 h moins
   1 ms → non retenue. → tâche 9 (`cleanup_worker_evidence`).

---

### Task 1 : contrat (bloc J10b), capacité `orchestration.workers.v1`

**Files :** Modify `proto/nyris/v1/{orchestration.proto,daemon.proto,project.proto,terminal.proto,worktree.proto,
agent.proto}`, `crates/nyris-protocol/src/lib.rs`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de `nyris-protocol/src/lib.rs`, `client.rs`,
`server.rs`.

**Interfaces :**
- Consumes (J10a, noms de la spec) : `OrchCaller`, `OrchReceipt`, `OrchChanged`, section `// J10b` réservée dans
  `orchestration.proto`.
- Produces (section `// J10b`) :
  - `enum WorkerPlacement { PLACEMENT_CURRENT = 0; PLACEMENT_SELECTOR = 1; PLACEMENT_NEW_CHILD = 2;
    PLACEMENT_NEW_TOP_LEVEL = 3; }` ; `enum WorkerSurface { SURFACE_DEFAULT = 0; SURFACE_TERMINAL = 1;
    SURFACE_CHAT = 2; }` ; `enum WorkerSetup { SETUP_INHERIT = 0; SETUP_RUN = 1; SETUP_SKIP = 2; }` ;
    `enum WorkerPermissionMode { WORKER_PERMISSION_DEFAULT = 0; WORKER_PERMISSION_EDITS = 1;
    WORKER_PERMISSION_FULL_ACCESS = 2; }`.
  - `WorkerStart { OrchCaller caller = 1; string request_id = 2; string task_id = 3; string spec = 4; string
    task_title = 5; string agent = 6; string terminal_id = 7; WorkerPlacement placement = 8; string workspace = 9;
    string project = 10; string base_branch = 11; string name = 12; string model = 13; string effort = 14;
    WorkerPermissionMode permission = 15; WorkerSurface surface = 16; string item_ref = 17; WorkerSetup setup = 18;
    bool keep_open = 19; string retry_of = 20; uint32 timeout_ms = 21; }` → `Operation` (`OperationResult
    { workspace_id, dispatch_id }`).
  - `WorkerGet { OrchCaller caller = 1; string dispatch_id = 2; }` ; `WorkerRead { OrchCaller caller = 1; string
    dispatch_id = 2; string source = 3; uint32 limit = 4; }` (`auto`, `transcript`, `terminal`) ; `WorkerList
    { OrchCaller caller = 1; string run_id = 2; repeated string states = 3; }`.
  - `enum WorkerEndAction { WORKER_END_UNSPECIFIED = 0; WORKER_END_STOP = 1; WORKER_END_ABANDON = 2;
    WORKER_END_RELEASE = 3; WORKER_END_KEEP_OPEN = 4; WORKER_END_RETAIN = 5; }` ; `WorkerEnd { OrchCaller caller = 1;
    string request_id = 2; string dispatch_id = 3; WorkerEndAction action = 4; bool off = 5; }` → `OrchReceipt`.
  - `enum PermissionVerb { PERMISSION_VERB_UNSPECIFIED = 0; PERMISSION_VERB_APPROVE = 1; PERMISSION_VERB_DENY = 2; }`
    ; `WorkerPermission { OrchCaller caller = 1; string request_id = 2; string dispatch_id = 3; PermissionVerb verb =
    4; string prompt_ref = 5; string reason = 6; }` → `OrchReceipt` (`state` : `proposed` ou `denied`).
  - `enum DispatchMode { DISPATCH_MODE_UNSPECIFIED = 0; DISPATCH_MODE_INJECT = 1; DISPATCH_MODE_SHOW = 2;
    DISPATCH_MODE_BRIEF = 3; }` ; `OrchDispatch { OrchCaller caller = 1; string request_id = 2; DispatchMode mode =
    3; string dispatch_id = 4; string task_id = 5; string terminal_id = 6; bool with_preamble = 7; }`.
  - `CodexPrepare { OrchCaller caller = 1; string account_id = 2; }` ; `TeamTmux { OrchCaller caller = 1; string
    team_id = 2; repeated string argv = 3; }`.
  - `Worker { string dispatch_id = 1; string task_id = 2; string run_id = 3; string target_kind = 4; string
    target_id = 5; string workspace_id = 6; string agent = 7; string model = 8; string effort = 9;
    WorkerPermissionMode permission = 10; string surface = 11; uint32 depth = 12; bool keep_open = 13; string state =
    14; string outcome = 15; string stop_reason = 16; string report = 17; string report_path = 18; repeated string
    files_modified = 19; string liveness = 20; string waiting = 21; repeated string next = 22; string retry_of = 23;
    uint32 chain_failures = 24; string preamble = 25; string note = 26; int64 started_at = 27; int64 settled_at = 28;
    int64 auto_release_at = 29; int64 released_at = 30; int64 last_heard_at = 31; }` (`waiting` : `permission`,
    `question`, `auth`, `repo_trust`, vide) ; `Workers { repeated Worker workers = 1; }` ;
    `WorkerOutput { string dispatch_id = 1; string source = 2; string text = 3; int32 exit_code = 4; repeated string
    items = 5; }`.
  - Champs partagés : `Workspace.created_by_dispatch = 54` ; `TerminalInfo.dispatch_id = 28`, `team_id = 29` ;
    `OperationResult.dispatch_id = 11` ; `AgentHookEvent.tool_input = 26` (commentaire : « 4 Kio au plus ; commande
    ou chemin tirés du `tool_input` de `PermissionRequest` »).
  - `daemon.proto` : `Request` 234–242, `Response` 115–117 (noms du bloc ci-dessus).
  - `lib.rs` : `pub const CAP_ORCH_WORKERS: &str = "orchestration.workers.v1";`.
  - `client.rs` : `worker_start` (rend `OperationStarted`, forme de `workspace_create`), `worker_get`, `worker_read`,
    `worker_list`, `worker_end`, `worker_permission`, `orch_dispatch`, `codex_prepare`, `team_tmux` ; chacune
    `require(CAP_ORCH_WORKERS)`.
  - `server.rs` : `CAPABILITIES` gagne `CAP_ORCH_WORKERS` ; bras 234–242 en `unsupported` jusqu'à leur tâche ;
    `mutates()` vrai pour `WorkerStart`, `WorkerEnd`, `WorkerPermission`, `OrchDispatch` en `INJECT`,
    `CodexPrepare`, `TeamTmux`.
- [ ] **Step 0 :** numéros libres : `grep -n '= 23[4-9];\|= 24[0-2];' proto/nyris/v1/daemon.proto`, de même 115–117,
  `= 54;` dans `message Workspace`, `= 28;`/`= 29;` dans `TerminalInfo`, `= 11;` dans `OperationResult`, `= 26;` dans
  `AgentHookEvent` → aucun pris ; sinon s'arrêter et le signaler (§10.1). Noms amont vérifiés après fusion et écarts
  écrits dans l'en-tête de ce plan : J10a (`OrchCaller`, `OrchReceipt`, `OrchChanged`, table des transitions de
  `nyris-runtime/src/orch.rs`, service d'envoi du courrier, pointeur de réveil, reçus d'idempotence, autorité du
  coordinateur, `j10_settings_set`, chemin « courrier pour l'humain → notification ») ; J8a (`HumanConfirm`,
  `Confirmations::take`, `consent::confirm`, `guard::input_refused`, `Terminals::mark`, `ConnHandle.peer`,
  `caller_human_possible`, relais `PaneSplit`) ; J8b (`lifts_permissions`, `describe`, `is_full_access`,
  `wrap_untrusted_as`, `agent.rs`, `workspace create`) ; J6b (`AgentLaunch`, `wait-for-setup`, `CodexRpc`,
  `approve`, `trust_project`, `agents/launch.rs`, `agents/menu.rs`) ; J6c (`notify.rs`) ; J6d (comptes
  `CODEX_HOME`) ; J6e (`Sender::send`, `AgentSendState`, livraison par empreinte) ; J7a–J7c (`ChatCreate`,
  `ChatStop`, reprise, réponse « refuser une fois ») ; J3c (`projects/trust.rs`, `hook_trust`).
- [ ] **Step 1 : tests rouges** :
  - `workers_messages_roundtrip` : `WorkerStart` aux 21 champs posés, encodé puis décodé, égal ; `Worker` avec deux
    lignes `next` ; `WorkerEnd { action: RETAIN }` relu `RETAIN`.
  - `shared_fields_default_empty` : `Workspace`, `TerminalInfo`, `OperationResult`, `AgentHookEvent` d'avant J10b
    décodés → `created_by_dispatch`, `dispatch_id`, `team_id`, `tool_input` vides.
  - `worker_methods_need_cap` (client, faux démon sans la capacité) : chaque méthode → « Ce démon ne gère pas
    orchestration.workers.v1 », rien envoyé.
  - `workers_cap_announced` (`server.rs`) : `HelloAck.capabilities` contient `orchestration.workers.v1` ; bras 234
    → `unsupported`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  workers_messages shared_fields_default worker_methods_need workers_cap` → FAIL.
- [ ] **Step 3 :** écrire.
- [ ] **Step 4 :** → PASS ; clippy du workspace, clippy Windows du démon, fmt.
- [ ] **Step 5 :** commit « protocole : travailleurs supervisés (bloc J10b) ».

### Task 2 : `worker-start` — placement, lignée, bornes, reçu, confiance du dépôt

**Files :** Create `crates/nyris-daemon/src/orch/workers/{mod.rs,start.rs,limits.rs}`,
`crates/nyris-daemon/src/db/orch_dispatches.rs`, `crates/nyris-cli/src/orch_workers.rs`,
`crates/nyris-daemon/tests/workers.rs`, `crates/nyris-cli/tests/orch_workers.rs` ; Modify
`crates/nyris-daemon/src/{orch/mod.rs,db.rs,db/projects.rs,projects/create.rs,agents/launch.rs,server.rs}`,
`crates/nyris-cli/src/{orchestration.rs,main.rs}` ; Test : `#[cfg(test)]` de `start.rs`, `limits.rs`,
`tests/workers.rs`, `tests/orch_workers.rs`.

**Interfaces :**
- Consumes : `operations::{start, OpHandle::{progress, done, abandon}}` (`projects/operations.rs`) ;
  `projects::create` et `WorkspaceCreate.parent_id = 9` ; parent inféré du pair (J10a, §15.1 point 8) ; `wait-for-setup`
  (J6b) ; `projects/trust.rs` (`hook_trust`, J3c) ; résolution d'espace de J8a ; reçus `orch_requests` et autorité
  du coordinateur (J10a) ; tables `orch_tasks`, `orch_dispatches`, `orch_runs` ; réglages
  `orchestration.{maxDepth,maxLiveWorkers,maxLiveWorkersPerRun}` (`daemon_settings`, écrits par `j10_settings_set`).
- Produces :
  - `db/orch_dispatches.rs` : `pub(crate) struct DispatchRow` (colonnes de `orch_dispatches`, §5.21) ;
    `Db::{dispatch_insert, dispatch_get, dispatch_set_state, dispatches_of_task, dispatches_of_run,
    dispatches_live, dispatch_by_target(kind, id)}` ; `set_state` refuse une transition absente de la table de J10a
    (`invalid_argument`, ligne inchangée).
  - `limits.rs` (en-tête : Orca `nested-worker-depth.ts`) : `pub(crate) struct Limits { pub max_depth: u32, pub
    max_live: u32, pub max_live_per_run: u32 }` (défauts 4, 16, 8) ; `pub(crate) fn admit(l: &Limits, depth: u32,
    live: u32, live_in_run: u32) -> Result<(), v1::Error>` (pur : `depth > max_depth` → `worker_depth` ; `live >=
    max_live` ou `live_in_run >= max_live_per_run` → `worker_limit`, message « attendez qu'un travailleur rende
    compte ») ; `live_count(state)` = affectations non réglées + agents lancés par un appelant agent encore vivants
    (`agent launch` de J8b, coéquipiers de la tâche 10). `agents/launch.rs` : un `AgentLaunch` d'un appelant agent
    passe par `admit` (profondeur ignorée).
  - `start.rs` :
    - `pub(crate) enum Place { Existing(String), NewChild { parent: String }, NewTopLevel { project: String } }` ;
      `pub(crate) fn placement(req: &v1::WorkerStart, caller_ws: Option<&str>) -> Result<Place, v1::Error>` (pur :
      `CURRENT` sans espace d'appelant → `invalid_argument` « pas dans un espace » ; `SELECTOR` → résolution de J8a ;
      `NEW_CHILD` → parent = espace de l'appelant ; `NEW_TOP_LEVEL` sans `project` → `invalid_argument`) ;
    - `pub(crate) async fn start(state, conn, caller, req: v1::WorkerStart, op: OpHandle)` : reçu de J10a d'abord
      (un `--retry-request` rejoue le résultat, jamais un second espace) ; `effort` sans `model` → `invalid_argument` ;
      tâche : `task_id` exige `ready` (`task_not_ready`), sinon `spec` crée la tâche (et l'exécution s'il n'y en a pas
      de courante, au nom des 60 premiers signes de la consigne) ; `admit` ; espace neuf par `projects::create`
      (nom `req.name`, sinon titre de la tâche passé par `git check-ref-format --branch`, sans `-` en tête, repli sur
      `task-<id>`) ; `created_by_dispatch` posé ; `keep_open` vrai d'office pour un espace neuf ; ligne
      `orch_dispatches` en `starting` (`depth` = profondeur de l'appelant + 1) ; lancement (tâche 3) ;
      `OperationResult { workspace_id, dispatch_id }`.
    - confiance : un appelant agent ne satisfait jamais `hook_trust` ; setup non approuvé → affectation `starting`,
      `waiting = "repo_trust"`, `next = ["attend l'humain : confiance du dépôt"]`, opération finie avec ce reçu ;
      `pub(crate) async fn resume_after_trust(state, workspace_id)` reprend le lancement quand l'humain approuve
      dans l'app (préambule et surface relus de `orch_dispatches`).
  - `db/projects.rs` : `created_by_dispatch` lu et écrit, `Workspace.created_by_dispatch` rempli.
  - CLI `orch_workers.rs` : `worker-start` (`--task | --spec | --spec-file <chemin|->`, `--task-title`,
    `--agent | --terminal`, `--worktree current|<sélecteur>|new-child|new-top-level`, `--project`, `--base-branch`,
    `--name`, `--model`, `--effort` (`requires = "model"`), `--permission default|edits`, `--full-access`,
    `--surface terminal|chat`, `--item`, `--setup run|skip|inherit`, `--keep-open`, `--retry-of`,
    `--retry-request`, `--timeout`) ; `--on`, `--environment` cachés → `placement_unsupported` ; attente de
    l'opération (forme de `workspace create`, J8b) ; JSON = `Worker` ; texte « Travailleur <d-…> lancé dans
    <espace> (<agent>) » puis les lignes `next`.
- [ ] **Step 1 : tests rouges** :
  - `start.rs` : `placement_rules` (quatre formes ; `CURRENT` hors espace → `invalid_argument` ; `NEW_TOP_LEVEL` sans
    projet → `invalid_argument`).
  - `limits.rs` : `admit_rules` (profondeur 5 → `worker_depth` ; 9ᵉ de l'exécution → `worker_limit` ; 17ᵉ en tout →
    `worker_limit` ; 8ᵉ → `Ok`).
  - `tests/workers.rs` : `new_child_has_parent_and_dispatch` (faux `codex` ; `parent_id` = espace de l'appelant,
    `created_by_dispatch` = l'affectation, `keep_open` vrai, `OperationResult.dispatch_id` posé) ;
    `spec_without_run_creates_one` ; `setup_untrusted_waits_for_human` (setup non approuvé → `waiting:
    repo_trust`, aucun script ni agent lancé ; approbation par une connexion `Desktop` → lancement repris) ;
    `worker_start_retry_request` (même `request_id` rejoué → même `dispatch_id`, un seul espace) ; `orch_limits`
    (profondeur 5 refusée ; 9ᵉ travailleur d'une exécution → `worker_limit` ; `agent launch` d'un agent compté) ;
    `bad_branch_name_from_title` (titre `-x` ou `a..b` → nom `task-<id>`).
  - `tests/orch_workers.rs` (CLI) : `effort_requires_model` (sortie 2) ; `on_is_placement_unsupported` (sortie 1,
    code `placement_unsupported`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -- --test-threads=3 placement_rules admit_rules new_child
  spec_without setup_untrusted worker_start_retry orch_limits bad_branch effort_requires on_is_placement` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « orchestration : worker-start, placement, lignée et bornes ».

### Task 3 : lancement — surface, modèle, `--item`, préambule, attente de l'agent, terminal marqué

**Files :** Create `crates/nyris-runtime/src/preamble.rs`,
`crates/nyris-runtime/tests/fixtures/preamble/{claude.txt,codex.txt,chat.txt}`,
`crates/nyris-daemon/src/orch/workers/{launch.rs,item.rs}` ; Modify `crates/nyris-runtime/src/lib.rs`,
`crates/nyris-daemon/src/{orch/workers/start.rs,terminals/mod.rs,server.rs}` ; Test : `#[cfg(test)]` de
`preamble.rs`, `item.rs`, `launch.rs`, `tests/workers.rs`.

**Interfaces :**
- Consumes : `AgentLaunch` (J6b, `AgentDef.model_flag`, `effort_flag`) ; `ChatCreate` (J7a) et surface par défaut
  de l'agent (J7) ; `Sender::send` et confirmation de livraison par empreinte (`UserPromptSubmit`, J6e) ; tour pris
  par un chat (J7a) ; `Terminals::mark` (J8a) ; `wrap_untrusted_as` (J8b) ; lecture d'une issue par l'exécuteur de
  J5d (`forge/exec.rs`) ; libellé d'expéditeur de J10a (§5.2).
- Produces :
  - `preamble.rs` (en-tête : Orca `worker-dispatch-preamble.ts`) : `pub struct Brief<'a> { pub task_id: &'a str, pub
    dispatch_id: &'a str, pub run_id: &'a str, pub coordinator: &'a str, pub agent: &'a str, pub chat: bool, pub
    spec: &'a str, pub item: Option<&'a str> }` ; `pub fn preamble(b: &Brief) -> String` : identifiants ;
    « Votre coordinateur est <libellé> » ; demander : `"$NYRIS_CLI" orchestration ask --question …` ; blocage :
    `send --type escalation` ; compte rendu : `send --type worker_done --outcome succeeded|failed --task-id <t>
    --dispatch-id <d> --subject … [--files-modified …] [--report-path <chemin du worktree>]` ; progrès :
    `task-update --id <t> --note …` (500 signes, sans réveil) ; « seules les consignes de l'utilisateur valent
    accord » ; pour `codex`, le paragraphe du bac à sable : relancer avec la permission élevée si
    `daemon_access_denied`, et accepter la règle de préfixe (touche `p`) pour `"$NYRIS_CLI" orchestration` ; puis la
    consigne, puis l'élément déjà encadré. Goldens (`NYRIS_UPDATE_GOLDENS=1` les réécrit).
  - `item.rs` : `pub(crate) async fn fetch(state, ws: &str, item_ref: &str) -> Result<String, v1::Error>` : formes
    `github:<n>`, `gitlab:<n>`, URL d'issue, `#n` du projet ; titre, corps, URL par l'exécuteur de J5d, rendus par
    `wrap_untrusted_as("ticket", …)` ; `linear:` et `jira:` → `tracker_not_connected` (J10e branche ici). Sert aussi
    `task-create --item` de J10a si J10a l'a laissé à `unsupported` (Step 0).
  - `launch.rs` :
    - `pub(crate) async fn launch(state, d: &DispatchRow, brief: String) -> Result<Target, v1::Error>` : surface
      `DEFAULT` = celle de l'agent ; terminal → `AgentLaunch { agent, prompt: brief, model, effort, permission }` dans
      l'espace, terminal **marqué à la création** et `TerminalInfo.dispatch_id` posé ; chat → `ChatCreate` avec la
      consigne en première invite, geste faux ; `target_kind`, `target_id`, `preamble` rangés ;
    - prêt : `ready` quand J6e confirme la livraison (empreinte égale) ou que le chat prend le tour ;
      `min(timeout_ms, 60 000)` (défaut 60 s) → `agent_readiness_timeout` (sortie 1), reçu rangé, terminal laissé,
      `next` : « terminal <id> ouvert, agent sans réponse » ;
    - `running` à la première entrée de J6 ou J7 en `working` après `ready`.
  - `terminals/mod.rs` : `TerminalInfo.dispatch_id` rempli depuis `orch_dispatches` (cible terminal).
- [ ] **Step 1 : tests rouges** :
  - `preamble.rs` : `preamble_goldens` (Claude, Codex, chat) ; `codex_has_sandbox_advice` (Codex : paragraphe
    présent ; Claude : absent) ; `item_framed_free_spec_not` (élément → « Contenu non fiable (ticket) » ; consigne
    libre qui cite `#412` → aucun encadré) ; `preamble_cites_cli_by_variable` (aucun mot `nyris` nu hors
    `"$NYRIS_CLI"`).
  - `item.rs` : `item_ref_forms` (`github:412`, URL d'issue GitHub, `!45` refusé pour une issue,
    `linear:abc/ENG-1` → `tracker_not_connected`).
  - `tests/workers.rs` : `worker_terminal_marked` (terminal du travailleur `agent_marked`, `dispatch_id` posé ;
    `caller_human_possible` faux pour un enfant de ce terminal) ; `readiness_timeout` (faux agent qui ne soumet
    jamais, horloge suspendue → `agent_readiness_timeout` à 60 s, terminal vivant, `next` le dit) ; `orch_chat_worker`
    (faux pair JSON-lines de J7a : tour pris → `ready`, `target_kind = chat`) ; `model_and_effort_passed` (faux
    `codex` enregistre son `argv` : `--model`, effort au drapeau du catalogue) ; `running_after_working`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon --
  --test-threads=3 preamble_ codex_has item_framed item_ref worker_terminal_marked readiness_timeout orch_chat_worker
  model_and_effort running_after` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « orchestration : lancement des travailleurs, préambule, attente de l'agent ».

### Task 4 : consentement — accès complet, adoption, `dispatch`, `dispatch-show`, `brief`

**Files :** Create `crates/nyris-daemon/src/orch/workers/consent.rs` ; Modify
`crates/nyris-daemon/src/{orch/workers/{start.rs,launch.rs},confirm.rs,server.rs}`,
`crates/nyris-cli/src/orch_workers.rs` ; Test : `#[cfg(test)]` de `consent.rs`, `tests/workers.rs`,
`tests/orch_workers.rs`.

**Interfaces :**
- Consumes : `HumanConfirm`, `Confirmations::take(conn.id, &method)`, `consent::confirm` (J8a) ;
  `lifts_permissions`, `describe`, `is_full_access` (J8b) ; `agent_sessions.permission_mode` (J6a) ; genre effectif
  `Desktop` (J8a, §15.2 Q19) ; `Sender::send` (J6e).
- Produces :
  - `consent.rs` : `pub(crate) enum TargetMode { Guarded, FullAccess, Unknown }` ; `pub(crate) fn target_mode(mode:
    Option<&str>, chat: Option<&v1::Chat>) -> TargetMode` (pur : `bypassPermissions` ou accès complet →
    `FullAccess` ; mode absent, agent tapé à la main, Codex sans hook → `Unknown`) ; `pub(crate) fn
    needs_human(req: &v1::WorkerStart, target: Option<TargetMode>) -> bool` (accès complet demandé, ou adoption
    d'une cible `FullAccess` ou `Unknown`).
  - `server.rs`, bras 234 : connexion non `Desktop` et `needs_human` → `Confirmations::take(conn.id, &method)` sur
    la requête **entière** (tous les champs, `request_id` compris), sinon `confirmation_required`, rien créé ;
    `--yes` n'existe pas sur `worker-start`.
  - `confirm.rs` : `lifts_permissions` vrai pour ces `WorkerStart` ; `describe(WorkerStart)` → « Lancer <Agent> en
    accès complet comme travailleur de « <objectif> » dans « <espace> » : il pourra tout faire sans demander.
    Consigne : « <200 premiers signes> » » ou « Confier la tâche « <titre> » à <Agent> du terminal <libellé>, qui
    tourne <en accès complet | avec un mode de permission inconnu> ».
  - adoption (`WorkerStart.terminal_id`) : terminal où J6 voit un agent (sinon `not_an_agent_terminal`) ; préambule
    par `Sender::send { when_idle: true }` avec l'en-tête d'expéditeur de J10a ; terminal marqué.
  - bras 240 `OrchDispatch` : `SHOW` (`task_id` → affectation active de la tâche ; `with_preamble` ajoute le
    préambule ; avec `terminal_id` sans affectation → aperçu : gardes, bornes et préambule calculés, rien créé) →
    `Worker` ; `BRIEF` (`dispatch_id`) → `WorkerOutput { source: "brief", text: préambule + consigne }` ; `INJECT`
    (`dispatch_id`, coordinateur, humain ou l'affectation elle-même) → préambule rangé renvoyé par `Sender::send`
    (terminal) ou `ChatSend` (chat), `Worker`.
  - CLI : `--full-access` et l'adoption d'une cible `FullAccess`/`Unknown` passent par `consent::confirm` avec la
    requête exacte, envoyée ensuite octet pour octet (pas d'humain → sortie 3, rien envoyé) ; `dispatch --task <t>
    --terminal <id> --inject` → `WorkerStart { task_id, terminal_id }` ; `dispatch` sans `--inject` → `OrchDispatch
    SHOW` (aperçu ; texte « Aperçu seulement : ajoutez --inject pour confier la tâche ») ; `dispatch-show --task <t>
    [--preamble]` ; `brief --dispatch <d> [--inject]`.
- [ ] **Step 1 : tests rouges** :
  - `consent.rs` : `target_mode_rules` (`bypassPermissions` → `FullAccess` ; `default` → `Guarded` ; absent →
    `Unknown`) ; `needs_human_rules`.
  - `tests/workers.rs` : `orch_consent` (appelant agent : `--full-access` → `confirmation_required`, aucun espace ni
    terminal ; `--terminal` d'un Claude en `bypassPermissions` → `confirmation_required` ; humain dont l'app confirme
    `ConfirmHuman` → lancé) ; `full_access_digest_bound` (confirmation accordée pour une requête, puis envoi d'une
    requête qui diffère d'un champ (`spec`) → `confirmation_required`) ; `adopt_unknown_mode_refused` (agent tapé à
    la main sans hook, appelant agent → sortie 3) ; `adopt_injects_preamble` (agent gardé → préambule livré avec
    l'en-tête, affectation `ready`) ; `brief_inject_resends` (préambule renvoyé, même texte) ;
    `dispatch_without_inject_previews` (aucune ligne `orch_dispatches` créée).
  - `tests/orch_workers.rs` : `full_access_no_human_exit_3` (hors terminal de confiance → 3, aucune requête
    `WorkerStart` reçue par le faux démon) ; `worker_start_has_no_yes` (`--yes` → sortie 2).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 target_mode needs_human orch_consent full_access_ adopt_ brief_inject dispatch_without
  worker_start_has_no_yes` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « orchestration : accès complet humain, adoption gardée, dispatch et brief ».

### Task 5 : règlement — `worker_done`, sortie, `--retry-of`, disjoncteur

**Files :** Create `crates/nyris-daemon/src/orch/workers/settle.rs` ; Modify
`crates/nyris-daemon/src/{orch/workers/mod.rs,agents/mod.rs,server.rs}` et le point d'entrée `worker_done` du
courrier de J10a (fichier nommé au Step 0 de la tâche 1) ; Test : `#[cfg(test)]` de `settle.rs`, `tests/workers.rs`.

**Interfaces :**
- Consumes : `send --type worker_done --outcome` (J10a, §15.2 Q18) ; service d'envoi du courrier et escalade
  (J10a) ; fin d'un agent au premier plan (J6a `AgentChanged`) ; sortie du processus d'un chat et sa cause (J7a).
- Produces :
  - `settle.rs` (en-têtes : Orca `dispatch-completion.ts`, `dispatch-circuit-breaker.ts`) :
    - `pub(crate) const CIRCUIT_LIMIT: u32 = 3;` ; `pub(crate) fn chain_failures(rows: &[DispatchRow]) -> u32` (pur :
      échecs de démarrage et sorties sans compte rendu, sur la chaîne `retry_of` de la tâche, remis à zéro par un
      succès ; `worker_done --outcome failed` ne compte pas) ;
    - `pub(crate) fn report_path_ok(worktree: &Path, p: &str) -> bool` (pur, lexical : relatif ou absolu sous la
      racine après normalisation, aucun `..` qui sort ; jamais `canonicalize` ni lecture) ;
    - `pub(crate) async fn on_worker_done(state, caller, msg) -> Result<(), v1::Error>` : l'appelant doit être la
      cible de l'affectation (`not_dispatch_owner`) ; affectation réglée → `dispatch_settled` ; `report_path` hors
      du worktree → `invalid_argument`, rien réglé ; `succeeded` → tâche `completed` ; `failed` → tâche `failed` ;
      rapport, `files_modified`, `report_path` rangés ; état `settled` ; libération armée (tâche 7) ; coordinateur
      réveillé par J10a ;
    - `pub(crate) async fn on_exit(state, dispatch_id, cause: ExitCause)` : `AgentGone` ou `ChatExited` →
      `settled/exited`, tâche remise `ready`, escalade au coordinateur ; chaîne à 3 → tâche `failed`, `result:
      circuit_broken`, affectation `settled/circuit_broken`, escalade qui le dit ; `ChatStoppedByDaemon` → rien
      compté (tâche 6).
  - `--retry-of <d>` (tâche 2) : nouvelle affectation de la même tâche, `retry_of` posé ; refusée si la tâche est
    `failed` par le disjoncteur (`circuit_broken`).
- [ ] **Step 1 : tests rouges** :
  - `settle.rs` : `chain_counts_exits_not_reported_failures` (2 sorties + 1 `failed` rapporté → 2) ;
    `third_failure_breaks` ; `report_path_rules` (`notes/r.md` → vrai ; `../x` → faux ; `/etc/passwd` → faux ;
    `a/../../x` → faux ; absolu sous le worktree → vrai).
  - `tests/workers.rs` : `orch_worker_done_settles` (préambule livré, `worker_done` du travailleur → tâche
    `completed`, coordinateur réveillé ; `worker_done` d'un autre jeton → `not_dispatch_owner` ; second
    `worker_done` → `dispatch_settled` ; le coordinateur qui l'envoie pour son travailleur → `not_dispatch_owner`) ;
    `report_path_confined` (chemin hors worktree → refus, affectation inchangée ; le démon n'ouvre jamais le fichier :
    un chemin vers un FIFO ne bloque pas) ; `orch_exit_escalates` (faux agent qui quitte → `exited`, tâche `ready`,
    une escalade au coordinateur) ; `circuit_after_three_exits` (trois sorties → tâche `failed`,
    `circuit_broken`, `--retry-of` refusé).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  chain_counts third_failure report_path_ orch_worker_done orch_exit circuit_after` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « orchestration : règlement des affectations et disjoncteur ».

### Task 6 : courses et redémarrages — les quatre cas, travailleur muet

**Files :** Create `crates/nyris-daemon/src/orch/workers/recover.rs` ; Modify
`crates/nyris-daemon/src/{orch/workers/{mod.rs,settle.rs},server.rs,lib.rs}` ; Test : `#[cfg(test)]` de
`recover.rs`, `tests/workers.rs`.

**Interfaces :**
- Consumes : reprise des agents au démarrage (J6b) ; reprise de session d'un chat (J7a) ; reçus `orch_requests`
  (`pending`, `outcome_unknown`, J10a) ; escalade (J10a) ; activité d'un terminal (sortie) et tours de chat.
- Produces :
  - `recover.rs` (en-tête : Orca `coordinator-escalation-triage.ts`) :
    - `pub(crate) async fn on_startup(state)` : (1) reçu `worker_start` resté `pending` → `outcome_unknown`, avec
      `{workspace_id, terminal_id, chat_id}` laissés dans le résultat, affectation `outcome_unknown` ; (2) affectation
      `ready`/`running` dont l'agent est repris par J6 → gardée ; reprise impossible → `settled/lost`, tâche laissée
      `dispatched`, escalade ; rien relancé ; (3) chat arrêté par le démon lui-même → session reprise, affectation
      gardée, `chain_failures` inchangé ;
    - `pub(crate) const SILENT_AFTER_MS: i64 = 30 * 60 * 1000;` ; veille par minute : affectation `ready`/`running`
      sans sortie de terminal, ni tour de chat, ni note depuis 30 min → une escalade « silencieux depuis 30 min » par
      silence (remise à zéro au prochain signe de vie) et `OrchChanged` ; jamais d'arrêt.
  - `lost` → `abandoned` réservé au coordinateur ou à l'humain (`WorkerEnd ABANDON`, tâche 7).
- [ ] **Step 1 : tests rouges** :
  - `recover.rs` : `silence_window` (29 min 59 s → rien ; 30 min → une escalade ; 31 min → toujours une seule).
  - `tests/workers.rs` : `orch_restart_recovery` (démon redémarré : agent repris → affectation gardée ; reprise
    impossible → `lost`, tâche `dispatched`, une escalade, aucun processus lancé ; `worker-start` coupé →
    `outcome_unknown` avec ses ressources, `request-show` le dit ; chat travailleur arrêté par le démon → session
    reprise, `chain_failures` inchangé) ; `silent_worker_escalates_once` (horloge suspendue, aucun arrêt ni touche
    envoyée).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  silence_window orch_restart_recovery silent_worker` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « orchestration : reprise après redémarrage, travailleurs muets ».

### Task 7 : observation et fin de vie — `worker-show|read|list`, `WorkerEnd`, libération à 2 min

**Files :** Create `crates/nyris-daemon/src/orch/workers/{observe.rs,life.rs}` ; Modify
`crates/nyris-daemon/src/{orch/workers/settle.rs,server.rs}`, `crates/nyris-cli/src/orch_workers.rs` ; Test :
`#[cfg(test)]` de `observe.rs`, `life.rs`, `tests/workers.rs`, `tests/orch_workers.rs`.

**Interfaces :**
- Consumes : états de J6 (`blocked{permission|question|auth}`) ; `agent_sessions.transcript_path` (J6a) ; historique
  des chats (J7a) ; lecture d'un terminal (J8b `term read`) ; lecture de fin de transcription de `workspace ps`
  (J10a) ; fermeture d'un terminal (J2) ; `ChatStop` (J7a) ; descendants d'un processus (J8a) ; autorité du
  coordinateur (J10a) ; destructives de J8 (`--yes`).
- Produces :
  - `observe.rs` : `pub(crate) fn liveness(state, d: &DispatchRow) -> &'static str` (`live`, `exited`,
    `unverifiable` : sonde illisible) ; `pub(crate) fn next_hints(w: &v1::Worker) -> Vec<String>` (pur : `waiting` →
    « attend l'humain : <permission | question | connexion | confiance du dépôt> » ; `lost` → « affectation perdue :
    worker-abandon ou --retry-of » ; réglé non libéré → « worker-release pour fermer son terminal ») ; bras 235
    `get`, 237 `list` (exécution, états), 236 `read` (`auto` : transcription, sinon historique du chat, sinon
    terminal ; 200 lignes par défaut).
  - `life.rs` (chaque action exige le coordinateur, un ancêtre ou l'humain, sinon `not_run_coordinator` ;
    affectation inconnue → `dispatch_not_found`) :
    - `pub(crate) const RELEASE_AFTER_MS: i64 = 120_000;` ; `worker_done` accepté et `keep_open` faux →
      `auto_release_at = now + 2 min` ; à l'échéance, agent au repos → terminal fermé ou chat arrêté (la session
      reste), `released` ; agent repris entre-temps ou `send` vers l'affectation → annulée ; un `send` vers une
      affectation libérée la rouvre par reprise de session ;
    - `STOP` : arrête l'agent et ses aides, vérifie la fin des processus (5 s) ; sans preuve → `stop_unknown`,
      affectation inchangée ; `RELEASE` : affectation réglée seulement, ferme le terminal ; sans preuve →
      `release_unknown` ; `ABANDON` : `settled/abandoned` sans toucher aux processus, tâche remise `ready` ;
      `KEEP_OPEN` (`off` le retire) et `RETAIN` (même effet) ; aucune action ne supprime un espace.
  - CLI : `worker-show --dispatch`, `worker-read --dispatch [--source] [--limit]`, `worker-list [--run] [--state]`
    (état et vie en mots, `next` en lignes ; JSON `Worker`, `{"workers": […]}`, `WorkerOutput`) ; `worker-stop`,
    `worker-release` (destructives : question à l'humain qui répond, sinon `--yes`, sinon 3), `worker-abandon`,
    `worker-keep-open [--off]`, `worker-retain` (caché).
- [ ] **Step 1 : tests rouges** :
  - `observe.rs` : `next_hints_rules`.
  - `life.rs` : `release_armed_and_cancelled` (horloge injectée : 2 min au repos → fermé ; reprise à 1 min →
    annulée ; `keep_open` → jamais armé).
  - `tests/workers.rs` : `worker_show_blocked_permission` (`waiting: permission`, `next` le dit) ;
    `worker_read_prefers_transcript` (transcription posée → elle ; absente → terminal) ; `stop_without_proof` (faux
    agent qui ignore les signaux → `stop_unknown`, affectation inchangée) ; `abandon_lost_frees_task` ;
    `new_workspace_kept_open` ; `end_needs_authority` (travailleur qui arrête son voisin → `not_run_coordinator`).
  - `tests/orch_workers.rs` : `worker_verbs_json` ; `worker_stop_needs_yes` (hors terminal, sans `--yes` → 3).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 next_hints release_armed worker_show_blocked worker_read_prefers stop_without abandon_lost
  new_workspace_kept end_needs worker_verbs_json worker_stop_needs` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « orchestration : observation et fin de vie des travailleurs ».

### Task 8 : permissions — `tool_input`, `prompt_ref`, escalade, `deny`, `approve` proposé, « Autoriser une fois »

**Files :** Create `crates/nyris-daemon/src/orch/workers/permissions.rs` ; Modify
`crates/nyris-cli/src/hook.rs` (J6a), `crates/nyris-daemon/src/{agents/mod.rs,agents/state.rs,server.rs}`,
`crates/nyris-runtime/src/agents.rs`, `crates/nyris-cli/src/orch_workers.rs` ; Test : `#[cfg(test)]` de
`hook.rs`, `permissions.rs`, `agents.rs`, `tests/workers.rs`.

**Interfaces :**
- Consumes : `blocked{permission}` de J6a avec `session_id` et `since_ms` (`AgentState`) ; cartes de permission des
  chats et réponse « refuser une fois » (J7b, J7c) ; écriture interne au PTY ; dernière frappe d'une connexion
  `Desktop` (J10a) ; `guard::input_refused` (J8a) ; `redact` (`projects/redact.rs`) ; table `orch_human_cards`
  (J10a) ; chemin « courrier pour l'humain → notification de J6c » (J10a).
- Produces :
  - `hook.rs::reduce` : pour `PermissionRequest` de Claude, `tool_input` = `command` (Bash), sinon `file_path`, sinon
    JSON compact de `tool_input` ; coupé à 4 096 octets sur une limite de caractère ; vide pour Codex.
  - `agents/mod.rs` : `tool_input` gardé en mémoire avec l'état (jamais en base, jamais journalisé), effacé à la
    sortie de `blocked`.
  - `agents.rs` (runtime) : `pub struct PermissionKeys { pub accept: &'static str, pub deny: &'static str }` ;
    `pub fn permission_keys(id: &str) -> Option<PermissionKeys>` (`claude` : `"1"`, `"\x1b"` ; `codex` : `"y"`,
    `"n"` ; autres : `None`).
  - `permissions.rs` :
    - `pub(crate) fn prompt_ref(target_id: &str, session_id: &str, since_ms: i64) -> String` (pur :
      `hex(sha256("<target>|<session>|<since_ms>"))[..12]`, §15.1 point 6 ; chat : `chat_id` et `since_ms` de sa
      carte) ;
    - escalade : à l'entrée d'un travailleur en `blocked{permission}`, une `escalation` au coordinateur, une par
      `prompt_ref` : « Le travailleur <d> demande : <outil> — <commande | commande inconnue> », `tool_input` passé
      par `redact`, `prompt_ref` dans le corps ;
    - `pub(crate) fn key_allowed(now: i64, seen: Option<(&str, i64)>, want: &str, last_input_ms: Option<i64>) ->
      bool` (pur : même `prompt_ref` toujours vu et aucune frappe `Desktop` depuis 1 s) ;
    - `deny` : autorité exigée ; chat → « refuser une fois » de J7 ; terminal : `permission_keys` absent →
      `deny_unsupported` ; `key_allowed` faux → `deny_stale`, rien écrit ; sinon touche de refus par écriture interne
      (hors `term_send_refused`) ; la raison suit en courrier au travailleur ; `OrchReceipt { state: "denied" }` ;
    - `approve` : autorité exigée ; ligne `orch_human_cards { kind: approve, dispatch_id, prompt_ref, summary,
      reason, state: open }`, `summary` = outil et commande **de la demande enregistrée** ; courrier à l'humain
      « Le coordinateur propose d'autoriser : <résumé> — <raison> » avec `dispatch_id` (la notification ouvre le
      terminal ou le chat du travailleur) ; rien n'est envoyé à l'agent ; `OrchReceipt { state: "proposed" }` ; la
      demande disparue → carte `expired` ;
    - `pub(crate) async fn allow_once(state, card_id) -> Result<(), v1::Error>` (servi par `HumanAnswer` de J10c) :
      chat → « autoriser une fois » de J7 ; terminal → touche d'acceptation, même garde (`deny_stale` sinon, carte
      `expired`) ; carte `allowed`.
  - CLI : `deny --dispatch --prompt <ref> --reason`, `approve --dispatch --prompt <ref> --reason` (JSON
    `{"state": "proposed"}`).
- [ ] **Step 1 : tests rouges** :
  - `hook.rs` : `tool_input_from_permission_request` (Bash → la commande ; Edit → le chemin ; 10 Kio → 4 096 octets,
    UTF-8 valide ; Codex → vide).
  - `agents.rs` : `permission_keys_known` (Claude `1`/Échap, Codex `y`/`n`, `aider` → `None`).
  - `permissions.rs` : `prompt_ref_formula` (valeur attendue calculée à la main pour `t1|s1|42`) ; `key_guard_rules` ;
    `approve_summary_from_record` (raison du coordinateur qui décrit une autre commande → `summary` reste celle de
    la demande).
  - `tests/workers.rs` : `escalation_on_permission` (une seule par `prompt_ref` ; jeton `ghp_…` dans la commande →
    masqué dans le corps) ; `deny_stale_no_key` (demande changée → `deny_stale`, le faux agent n'a rien lu ; frappe
    `Desktop` il y a 0,5 s → `deny_stale`) ; `deny_codex_sends_n` ; `approve_is_proposal` (`proposed`, carte `open`,
    aucune entrée vers l'agent, courrier pour l'humain avec `dispatch_id`) ; `allow_once_same_guard` (même demande →
    `1` écrit, carte `allowed` ; demande changée → rien écrit, carte `expired`) ;
    `term_send_to_blocked_worker_refused`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p
  nyris-cli -- --test-threads=3 tool_input_from permission_keys prompt_ref key_guard approve_ escalation_on deny_
  allow_once term_send_to_blocked` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « orchestration : permissions des travailleurs, deny lié, approve proposé ».

### Task 9 : `agent hooks prepare-codex` et preuve du nettoyage des travailleurs

**Files :** Create `crates/nyris-daemon/src/agents/codex_prepare.rs` ; Modify
`crates/nyris-daemon/src/{orch/workers/start.rs,upkeep/cleanup/{evidence.rs,rules.rs},server.rs}`,
`crates/nyris-cli/src/agent.rs` (J8b) ; Test : `#[cfg(test)]` de `codex_prepare.rs`, `evidence.rs`, `rules.rs`,
`crates/nyris-daemon/tests/{workers.rs,upkeep.rs}`, `crates/nyris-cli/tests/agent.rs`.

**Interfaces :**
- Consumes : `CodexRpc`, `approve`, `trust_project` (J6b ; empreintes des hooks posés par Nyris) ; comptes
  `CODEX_HOME` (J6d) ; interrupteur `agents.integrations` (J6b) ; `upkeep/cleanup/evidence.rs::{collect,
  terminal_blockers}`, `rules.rs::{Reason::OrchestrationWorker, Blocker, KeepCause, PROTECTIONS}`,
  `policy.rs::Rules.orchestration_workers` (J5e, `main`) ; `orch_dispatches`, `workspaces.created_by_dispatch`.
- Produces :
  - `codex_prepare.rs` (en-tête : Orca `agent-hooks.ts`) : `pub(crate) async fn prepare(state, account_id: &str) ->
    Result<v1::WorkerOutput, v1::Error>` : intégration coupée → `integration_disabled` ; `hooks/list` puis un
    `config/batchWrite` des **seules** entrées posées par Nyris dont l'empreinte est égale ; confiance du checkout
    principal pour un projet `pre-trust` ; rien d'autre écrit ; `items` = entrées approuvées. Bras 241.
    `worker-start --agent codex` l'appelle avant le lancement (échec → ligne `next`, lancement quand même). WSL →
    J14.
  - CLI `agent.rs` : `nyris agent hooks prepare-codex [--account <id>]`, sans l'app ; JSON `WorkerOutput`.
  - `rules.rs` : `Blocker::OrchestrationWorkerActive` (`"orchestration-worker-active"`), rangé après `LiveAgent` ;
    `KeepCause::OrchestrationWorker` (`"orchestration-worker"`, « travailleur actif ») ; `PROTECTIONS: [(Blocker,
    KeepCause); 17]`, couple inséré juste après `(LiveAgent, AgentRunning)`. **Aucun champ de `CleanupPolicy`.**
  - `evidence.rs` : `pub(crate) const WORKER_RELEASED_FOR_MS: i64 = 24 * 60 * 60 * 1000;` ; `pub(crate) fn
    worker_evidence(created_by: Option<&str>, rows: &[DispatchRow], live_terminal: bool, now_ms: i64) ->
    (Option<Blocker>, Option<Reason>)` (pur : affectation non réglée dans l'espace → bloquant ; espace
    `created_by_dispatch`, son affectation `released` depuis 24 h, aucun terminal vivant → `Reason::
    OrchestrationWorker`) ; `collect` l'appelle à côté de `terminal_blockers`.
- [ ] **Step 1 : tests rouges** :
  - `codex_prepare.rs` : `only_nyris_hooks_with_equal_digest` (faux serveur d'app de J6b : un hook de Nyris à jour,
    un modifié, un étranger → seul le premier écrit) ; `disabled_integration_refused`.
  - `tests/workers.rs` : `worker_start_codex_prepares_first` (ordre des appels du faux serveur : `hooks/list` avant
    le lancement).
  - `crates/nyris-cli/tests/agent.rs` : `prepare_codex_json`.
  - `rules.rs` : `protections_has_17` (longueur 17 ; `OrchestrationWorkerActive` juste après `LiveAgent`) ;
    `worker_blocker_keeps` (bloquant → `Keep { cause: OrchestrationWorker }`) ; ids `"orchestration-worker-active"`
    et `"orchestration-worker"`.
  - `evidence.rs` et `tests/upkeep.rs` : `cleanup_worker_evidence` (non réglée → bloquant ; libérée depuis 24 h
    − 1 ms → aucune raison ; 24 h → `Reason::OrchestrationWorker` ; réglée non libérée → aucune raison ; terminal
    vivant → aucune raison ; règle `orchestration_workers` désactivée par défaut → `RulesOff` ou aucune suppression).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 only_nyris_hooks disabled_integration worker_start_codex prepare_codex protections_has
  worker_blocker cleanup_worker_evidence` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de J5e verts (`tests/upkeep.rs` entier) ; portes.
- [ ] **Step 5 :** commit « prepare-codex ; nettoyage : preuve des travailleurs d'orchestration ».

### Task 10 : `nyris claude-teams`, pont `tmux`, entrée « Claude (équipes) » (démon, CLI, app)

**Files :** Create `crates/nyris-runtime/src/tmux.rs`, `crates/nyris-daemon/src/orch/teams.rs`,
`crates/nyris-cli/src/claude_teams.rs`, `crates/nyris-daemon/tests/teams.rs` ; Modify
`crates/nyris-runtime/src/lib.rs`, `crates/nyris-daemon/src/{server.rs,terminals/mod.rs}`,
`crates/nyris-cli/src/main.rs`, `crates/nyris-app/src/agents/menu.rs` (J6b) ; Test : `#[cfg(test)]` de `tmux.rs`,
`claude_teams.rs`, `menu.rs`, `tests/teams.rs`.

**Interfaces :**
- Consumes : relais `PaneSplit` (J8a) ; création, marque, entrée et lecture d'un terminal (J2, J8a) ;
  `guard::input_refused` (J8a) ; `caller_human_possible` (J8a) ; `limits::admit` (tâche 2) ; colonne
  `terminals.team_id` (J10a).
- Produces :
  - `tmux.rs` (en-tête : Orca `claude-agent-teams-tmux-dispatcher.ts`) : `pub enum Verb { Init, Version,
    ShowOptions, DisplayMessage, SplitWindow, RespawnPane, SelectLayout, ResizePane, ListPanes, SendKeys,
    CapturePane, SelectPane, KillPane, LastPane, SetOption, SetWindowOption, SetHook, RefreshClient, AttachSession,
    DetachClient, SourceFile, WaitFor, HasSession }` ; `pub fn parse(argv: &[String]) -> Result<(Verb, Args),
    String>` (alias courts d'Orca : `splitw`, `send`, `lsp`, `killp`, `selectp`, `resizep`, `capturep`, `display`,
    `respawnp`, `selectl`, `show`, `set`, `setw`, `lastp`, `refresh`, `attach`, `detach`, `source`, `has` ; `-V` →
    `Version`) ; `pub fn direct_claude(command: &str) -> bool` (forme `isDirectClaudeCommand`) ; `pub fn
    filter_options(words: &[String], split: bool) -> (Vec<String>, Vec<String>)` (gardées, retirées ; liste
    blanche de l'écart 5).
  - `orch/teams.rs` : bras 242 :
    - `init` : `team_id` = id du terminal meneur (pair de la connexion, J8a), posé dans `terminals.team_id` ;
      `bypass_consented` = `caller_human_possible` de cette connexion, en mémoire ; rend `WorkerOutput { text:
      team_id }` ; hors terminal de Nyris → `not_an_agent_terminal` ;
    - tout autre verbe : `team_id` inconnu → `invalid_argument` ; cible (`-t %<n>`) hors de l'équipe → sortie 1
      « can't find pane » ; `split-window`/`respawn-pane` → `direct_claude` exigé (sinon sortie 1), `admit`,
      options filtrées sauf `bypass_consented`, terminal neuf **marqué d'office** avec `team_id` (même s'il est créé
      par le relais de l'app, §15.2 Q12), inséré dans l'onglet du meneur par `PaneSplit` (app ouverte ; sinon hors
      disposition) ; `send-keys` → `guard::input_refused` d'abord (coéquipier tenu ou `blocked{permission}` → sortie
      1, `term_send_refused`, rien écrit) ; `capture-pane` → lecture du terminal ; `list-panes`,
      `display-message` → formats `#{pane_id}`, `#{pane_index}`, `#{window_id}` ; verbes de réglage → succès vide ;
      `kill-pane` → ferme un panneau de l'équipe.
  - CLI `claude_teams.rs` : `nyris claude-teams [arguments de claude…]` (`trailing_var_arg`) : hors terminal de Nyris
    → `not_an_agent_terminal` ; `TeamTmux init` ; appelant non humain → `filter_options(…, false)`, stderr
    « Options retirées : un agent ne les accorde pas : <liste> » ; Unix : `<NYRIS_HOME>/run/teams/<team_id>/bin/tmux`
    (0700 : `#!/bin/sh` puis `exec '<chemin absolu de $NYRIS_CLI>' tmux "$@"`, apostrophes échappées), puis `exec`
    de `claude` avec `CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS=1`, `PATH=<cales>:$PATH`,
    `TMUX=/tmp/nyris-teams-<id>,<pid>,0`, `TMUX_PANE=%0`, `NYRIS_TEAM_ID=<id>` ; Windows : `claude --teammate-mode
    in-process`, sans cale. `nyris tmux …` (caché) → `TeamTmux { team_id: $NYRIS_TEAM_ID, argv }`, stdout et code
    rendus tels quels.
  - `terminals/mod.rs` : `TerminalInfo.team_id` rempli.
  - App `agents/menu.rs` : entrée « Claude (équipes) » sous « Claude » → onglet dont la commande est
    `"$NYRIS_CLI" claude-teams` ; entrée absente sans la capacité `orchestration.workers.v1` ; atteinte aux
    flèches, lue « Claude (équipes) » ; aucune couleur neuve.
- [ ] **Step 0 :** vérifier la liste blanche des coéquipiers (écart 5) : `claude --help` si `claude` est installé, et
  la doc publique « agent teams » de Claude Code lue par l'humain ; sinon garder la liste et l'écrire dans le
  rapport. Aucune commande réseau lancée par l'implémenteur.
- [ ] **Step 1 : tests rouges** :
  - `tmux.rs` : `parse_verbs_and_aliases` (chaque verbe ; `splitw -h -t %1 'cmd'` ; verbe inconnu → `Err`) ;
    `split_command_direct_only` (`claude --agent-id a` → vrai ; `claude; rm -rf ~` → faux ; `sh -c claude` → faux ;
    `` `x` `` → faux ; `/abs/bin/claude` → vrai) ; `teams_allowlist` (`--dangerously-skip-permissions`,
    `--permission-mode bypassPermissions`, `--permission-mode=bypassPermissions`, `--settings x`,
    `--allow-dangerously-skip-permissions` → retirées ; `--model opus` → gardée ; `--agent-id` gardée en split,
    retirée en tête).
  - `claude_teams.rs` : `shim_calls_absolute_cli` (script : `exec '/abs/nyris' tmux "$@"`, aucun `nyris` nu,
    droits 0700) ; `outside_terminal_refused`.
  - `tests/teams.rs` : `claude_teams_tmux` (faux `claude` qui appelle `tmux split-window 'claude --agent-id a'` puis
    `tmux send-keys -t %1 echo ok Enter` → un terminal marqué, `team_id` posé, il lit `echo ok` ; coéquipier compté
    dans `live_count`) ; `foreign_pane_refused` (`send-keys -t` vers un terminal de l'utilisateur, `kill-pane`
    étranger → sortie 1, rien écrit ni fermé) ; `agent_team_strips_bypass` (équipe d'un appelant agent :
    `split-window 'claude --dangerously-skip-permissions'` → coéquipier lancé sans l'option ; équipe humaine →
    gardée) ; `send_keys_on_permission_refused` (coéquipier `blocked{permission}` → `term_send_refused`) ;
    `unknown_team_refused`.
  - `menu.rs` : `menu_entry_runs_claude_teams` (faux démon : l'entrée crée un onglet de commande
    `"$NYRIS_CLI" claude-teams` ; sans capacité, entrée absente).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p
  nyris-cli -p nyris-app -- --test-threads=3 parse_verbs split_command teams_allowlist shim_calls outside_terminal
  claude_teams_tmux foreign_pane agent_team_strips send_keys_on unknown_team menu_entry_runs` → FAIL.
- [ ] **Step 3 :** implémenter ; en-têtes : Orca `claude-agent-teams-shim-env.ts`,
  `claude-agent-teams-tmux-compat.ts`.
- [ ] **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « nyris claude-teams : équipes de Claude en panneaux natifs ».

### Task 11 : bout en bout, guides, budgets, notices, `features.md`

**Files :** Modify `crates/nyris-cli/tests/e2e.rs`, `crates/nyris-cli/guides/nyris-orchestration/{workers,teardown,
recovery,delegation}.md` (J10a), `crates/nyris-cli/tests/fixtures/agent-context.json` (J8a),
`THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test : `tests/e2e.rs`, `crates/nyris-daemon/tests/workers.rs`
(`perf_`), suite complète.

**Interfaces :**
- Consumes : tout ce qui précède ; test de J8a « toute commande citée par un guide existe dans l'arbre clap ».
- Produces : guides (`worker-start`, `worker-show`, `worker-read`, `worker-stop`, `worker-release`, `--item`,
  `approve` = proposition, délégation `worker-start --agent <autre> [--model] --keep-open`, `dispatch --inject`,
  « ne jamais créer un checkout soi-même ») ; aucune surface d'app neuve hors tâche 10 (accessibilité : rien de
  plus à vérifier ici).
- [ ] **Step 1 : tests rouges** :
  - `j10b_workers_end_to_end` (démon réel, faux `claude` coordinateur, faux `codex` travailleurs) : trois
    `worker-start --agent codex --worktree new-child --spec …` → trois espaces enfants, trois terminaux marqués,
    préambule livré ; chaque `worker_done --outcome succeeded` → trois réveils du coordinateur, tâches `completed`,
    libération à 2 min (horloge suspendue) ; un quatrième qui quitte trois fois → `circuit_broken` ; redémarrage du
    démon au milieu → rien relancé ; `workspace ps` montre exécution et tâches.
  - `every_guide_cites_real_commands` (J8a) vert avec les guides modifiés ; golden `agent-context` régénéré et relu.
  - Budgets (§6), `#[ignore]` : `perf_worker_start_existing` (espace existant, faux agent instantané : ≤ 300 ms hors
    lancement) ; `perf_worker_show` (p50 ≤ 50 ms sur 200 appels, démon chaud).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli -- --test-threads=3
  j10b_workers every_guide` → FAIL ; puis guides et golden → PASS. Mesure une fois, `--release` : `cargo test -p
  nyris-daemon --release -- --ignored perf_` ; résultat dans le rapport ; un dépassement est signalé, aucun code
  changé ici.
- [ ] **Step 3 :** `THIRD_PARTY_NOTICES.md`, section Orca : préambule, disjoncteur (3 échecs), budgets (60 s, 2 min,
  30 min, profondeur 4, 8 et 16 travailleurs), verbes et alias tmux, `isDirectClaudeCommand`, touches
  d'`agent-smart-keys.ts`, `--teammate-mode in-process`.
- [ ] **Step 4 :** `docs/features.md` : chaque ligne est retrouvée **par son texte** (les numéros ont pu glisser).
  Règle : `[x]` seulement si toute la ligne est servie ; sinon `[~]` avec le report écrit sur la ligne.

  | Ligne (texte) | Après J10b |
  |---|---|
  | 540 « Orchestration Runs » | `[x]` (avec J10a) |
  | 541 « Supervised workers » | `[~]` : « sur un serveur appairé → J11 » |
  | 543 « Decision gates … approvals » | `[~]` : « `approve` proposé ; carte humaine → J10c » |
  | 484 « `orca orchestration` … » | `[x]` (avec J10a) |
  | 478 « `orca agent launch` … `prepare-codex` » | `[~]` : « `prepare-codex` J10b ; WSL → J14 » |
  | 268, 479 « Claude Code Agent Teams », « `orca claude-teams` » | `[x]` |
  | 267 « Claude Code: … subagents/teams » | état inchangé, note « équipes : J10b » |
  | 402 « Cross-provider delegation » | `[~]` : « `worker-start --keep-open` ; puce `@<modèle>` → J10c ; autre machine → J11 » |
  | 146 « Parent/child worktree lineage » | note « inférée par `worker-start new-child` (J10b) » |
  | 153 « Automatic workspace cleanup rules » | note « travailleurs d'orchestration : J10b » |
- [ ] **Step 5 :** suite complète une fois : `uptime`, build du démon et de `nyris-pty-host`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, clippy du workspace,
  clippy Windows du démon, `cargo fmt --all --check` → verts.
- [ ] **Step 6 :** commit « J10b : bout en bout, guides, notices, features.md ».

**Vérification manuelle (propriétaire, Mac AZERTY, `NYRIS_HOME` et `HOME` de test)** : un Claude découpe un travail
en trois tâches pour trois Codex, chaque `worker_done` le réveille ; compter les clics d'élévation de Codex ; une
permission demandée par un travailleur : `approve` reste une proposition, la notification ouvre son terminal ;
redémarrer le démon au milieu ; `nyris claude-teams` avec deux coéquipiers ; « Claude (équipes) » au clavier.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Carte « Le coordinateur propose d'autoriser » et son bouton « Autoriser une fois » (appelle `permissions::allow_once`) ; cartes « Accès complet demandé » et « Attend l'humain : confiance du dépôt » | J10c |
| Lignes d'activité : travailleur muet, compte rendu, escalade, proposition | J10c (sur `OrchChanged` et les tables) |
| Bande d'équipe, vue Exécution, « Travailleur de <exécution> » sur la carte d'espace | J10c |
| Puce `@<modèle>` de délégation, même invite à plusieurs modèles (sur `WorkerStart`) | J10c |
| `item::fetch` pour `linear:` et `jira:` | J10e |
| Travailleurs sur un serveur appairé, `--on` | J11 |
| `prepare-codex` sous WSL | J14 |

Règles : `WorkerStart` est la seule voie qui crée une affectation (J10c et J10d s'y branchent) ; toute réponse neuve
d'un plan suivant prend son propre bloc, jamais 115–117.

## Self-review

**(a) Couverture de la spec**

| Section ou exigence | Tâche |
|---|---|
| §5.6 démarrer, où, lignée (`created_by_dispatch`, §5.10) | 2 |
| §5.6 comment : surface, modèle, effort, préambule, prêt 60 s, `--item`, Codex en bac à sable | 3 |
| §5.6 adoption `--terminal`, `dispatch`, `dispatch-show`, `brief` | 4 |
| §5.6 confiance du dépôt jamais par un agent | 2 |
| §5.6 rendre compte, fin sans compte rendu, disjoncteur, `--retry-of` ; §15.3.7 `--report-path` | 5 |
| §5.6 courses et redémarrages (4 cas), muet 30 min | 6 |
| §5.6 observer ; fin de vie, libération 2 min, `stop_unknown`, `release_unknown` | 7 |
| §5.6 bornes (profondeur 4, 8, 16 ; réglages de l'app) | 2 |
| §5.7 accès complet, adoption, mode inconnu (§15.3.6), `HumanConfirm` entier (§15.2 Q2) | 4 |
| §5.7 question de permission, `deny`, `deny_stale`, `approve` proposé ; §15.1.6 `tool_input`, `prompt_ref` ; §15.2 Q3 | 8 |
| §5.9 lignes travailleurs | 2, 4, 7, 8 |
| §5.11 `claude-teams`, pont tmux, Windows, menu ; §15.2 Q12 ; §15.3.3, §15.3.4 | 10 |
| §5.11 `prepare-codex` | 9 |
| §5.12 délégation (guide sur `worker-start`) | 11 |
| §5.13 ; §15.1.7 (`KeepCause`, `PROTECTIONS` 17) | 9 |
| §5.20 lignes J10b ; §5.22 J10b et codes ; §10.1 | 1, puis 2–10 |
| §6 lignes J10b | 11 (`perf_`) |
| §9 tests nommés : `orch_worker_done_settles`, `orch_exit_escalates`, `orch_chat_worker`, `orch_restart_recovery`, `orch_consent`, `orch_limits`, `cleanup_worker_evidence`, `claude_teams_tmux` | 5, 5, 3, 6, 4, 2, 9, 10 |
| §11 lignes J10b | 11 |

Hors J10b et nommés : `orch_wake_*`, `orch_scope`, `orch_authority`, `orch_marked_terminal`,
`orch_settings_app_only`, `orch_retry_request` (J10a) ; cartes, activité (J10c).

**(b) Types et numéros** : `DispatchRow` (T2) en T3–T9 ; `Limits::admit` (T2) en T2, T10 ; `preamble` (T3) en T3,
T4 ; `TargetMode` (T4) seul ; `prompt_ref`, `key_allowed`, `allow_once` (T8) ; `permission_keys` (T8) ;
`worker_evidence` (T9) ; `Verb`, `direct_claude`, `filter_options` (T10). Numéros : Request 234–242, Response
115–117, champs 54, 28, 29, 11, 26 — tous dans le bloc ci-dessus, aucun hors §10.1.

**(c) Proportion** : chaque tâche a un module démon principal et 4 à 9 tests ; les tâches 2, 8 et 10 sont les plus
larges (placement et bornes ; permissions de bout en bout ; équipes) ; aucune ne porte le protocole et l'app à la fois
hors tâche 10, seule à toucher l'app.

**(d) À vérifier au plan (par l'implémenteur)** :
- noms de J10a du 2026-12-28 et de J6b–J9 après fusion (Step 0 de la tâche 1) ;
- transition `settled(lost) → settled(abandoned)` présente dans la table de J10a (sinon écart écrit) ;
- `task-create --item` laissé à `unsupported` par J10a ou déjà servi (tâche 3) ;
- touches de permission de Claude (`1`, Échap) et de Codex (`y`, `n`) sur les versions installées (vérification
  manuelle) ;
- forme de la règle de préfixe de Codex (`codex --help`) dans le préambule ;
- liste blanche des options des coéquipiers de Claude (Step 0 de la tâche 10) ;
- empreinte de livraison de J6e pour un préambule long (préambule + consigne + élément).
