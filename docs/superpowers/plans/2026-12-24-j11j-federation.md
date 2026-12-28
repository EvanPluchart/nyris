# J11j — Fédération et CLI distante : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j11*.md` et la spec
> `2026-12-28-j11-relay-distant-mobile-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** onzième plan de J11 (spec §7), **après la fusion de J11g et J11h, en parallèle de J11k** (un agent
lourd chacun). Il fédère l'orchestration de J10 entre machines : un coordinateur lance un travailleur sur une autre
machine (`worker-start --on`), le courrier traverse les tunnels (`dispatch:<id>@<hôte>`), un hôte injoignable rend ses
affectations « invérifiables » sans rien arrêter, un agent délègue à un modèle « sur » une machine, les skills et MCP se
gèrent par machine, et `--host` vaut pour toute la CLI. Ensuite : J11l.

**Goal :** à la fin de J11j, `nyris orch worker-start --agent codex --on mac-mini` lance Codex dans un espace du projet
sur `mac-mini`, son courrier revient au coordinateur avec l'en-tête « … sur mac-mini » posé par le démon qui le reçoit,
un `mac-mini` hors ligne garde le courrier et rend ses affectations `unverifiable`, l'accès complet d'un travailleur
distant se décide par un humain sur `mac-mini`, `nyris skills copy` passe une skill d'une machine à l'autre, et `nyris
host list|name|rm|test` gère toutes les sortes d'hôtes.

**Architecture :**
- **Protocole** : section `// J11j` de `hosts.proto` ; capacité `federation.v1` (`CAP_FEDERATION`) ; genre `peer`
  servi (`CLIENT_KIND_PEER`, posé par J11a1) ; `Request` 348–353, `Response` 166–168, `Event` 59–60, champs 160–169 de
  messages de J10, 70–79 de `Delegation` (table de J11a1).
- **Démon** : module neuf `crates/nyris-daemon/src/orch/federation/{mod.rs,peer.rs,mail.rs,remote.rs}` ;
  `orch/workers/{start.rs,item.rs,settle.rs}` (J10b), `orch/mail.rs` (J10a), `link/scope.rs` (J11a1 : `peer` lié à son
  exécution), `skills/` (J8c : `copy.rs`).
- **CLI** : `crates/nyris-cli/src/{orch_workers.rs,host.rs,skills.rs,agent_context.rs}`, guide `nyris-cli`, skill
  `crates/nyris-runtime/skills/nyris-orchestration/SKILL.md`.
- **App** : puce de délégation « sur <machine> », activité des autres machines, sélecteur de machine des pages Skills et
  MCP (`crates/nyris-app/src/{orch/*,skills/*,settings_window/mcp.rs}`, noms relevés dans J8c, J8d, J10b).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, gpui `=0.3.0`. **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j11-relay-distant-mobile-design.md` : §5.9 (`peer` : lectures, courrier
et portes de son exécution, `WorkerStart`/`WorkerStop` de son exécution, saisie vers les seuls terminaux qu'il a
ouverts) ; §5.11 (délégation) ; §5.22 en entier ; §5.27 (`orch_dispatches.host_id`, `coordinator_host`) ; §5.28 ligne
J11j ; §7 « J11j » ; §8 l. 402, 426, 429, 456, 458, 541, 544, 606, 610, 611. Plans amont :
`2026-12-24-j11a1-lien-portees.md` (genre `peer`, `(nyris.peer)`, table), `2026-12-24-j11a2-appairage-tunnels.md`
(`Tunnels`, `--host`), `2026-12-24-j11f-plusieurs-machines.md` (`Tunnels::request`, `pick_auto`, `ProjectSetupCreate`),
`2026-12-24-j11i-hotes-ssh.md` (hôtes SSH, `host.rs`), `2026-12-24-j10a-socle-orchestration.md` (`orch/mail.rs`,
adresses, `OrchChanged`), `2026-12-24-j10b-travailleurs.md` (`WorkerStart`, `Worker`, `LIVENESS_UNVERIFIABLE`,
`placement_unsupported`, approbations), `2026-12-24-j8c-skills-rail.md` (transaction d'installation, `--approve`),
`2026-12-24-j8d-mcp.md` (`nyris mcp …`), `2026-12-24-j8a-socle-cli.md` (`agent_context.rs`, `guide.rs`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local
`/Users/e-pluchart/projects/perso/.refs/orca` : `src/cli/orchestration` (travailleurs fédérés), `src/cli/hosts/
{host-handler-groups.ts,host-selector-alternatives.ts,execution-host-flag.ts}`, `src/main/skills` (copie entre
hôtes). T3Code (MIT, d'après `docs/features.md`) : délégation entre machines. Aucun code copié tel quel.

**Écart avec la spec §7 :** aucun dans l'ordre (sept tâches). Précisions :
- **`SkillInstall.host`** (§5.28) n'est pas ajouté : `nyris --host <h> skills install …` atteint déjà le démon de
  l'hôte, qui calcule le plan et l'empreinte et attend `--approve` (J8c) ; un champ de plus dirait la même chose.
- **`SkillCopy`** est une requête neuve du bloc (348–353), la spec nomme seulement `skills copy`.
- `placement_unsupported` (J10b) est retiré : le test `on_is_placement_unsupported` devient
  `worker_start_on_remote`.

## Numéros

Table de J11a1, ligne J11j (nombres réels) :
- `Request` **348…353** : 348 `orch_mailbox_sync`, 349 `skill_copy`, 350–353 réserve.
- `Response` **166…168** : 166 `orch_mailbox`, 167–168 réserve.
- `Event` **59…60** : réserve.
- `ProjectSettings` 26–27, `ProjectSettingsSet` 15–16 : réserve.
- Champs de messages de J10 (**160–169**) : `WorkerStart` 160 `on` ; `Worker` 160 `host_id` ; message de courrier de
  J10a (`OrchMessage`, nom relevé dans `orchestration.proto` ; **Amendement (pré-vol J11, C9)** : fichier réel de J10a) 160 `from_host`, 161 `to_host` ; `ActivityEvent` 160 `host_id`.
- `Delegation` (`link.proto`) : **70** `run_id`, **71** `dispatch_id`.
- Aucune migration (`orch_dispatches.host_id`, `coordinator_host` de `0016_link.sql`). Capacité `federation.v1`.
- Codes : `caps_unavailable` (hôte sans `federation.v1`) ; `placement_unsupported` retiré.

**Portées** : `OrchMailboxSync` → `SCOPE_CONTROL` et `(nyris.peer) = true` (lié à l'exécution de la délégation) ;
`SkillCopy` → `SCOPE_CONTROL` (l'installation sur l'hôte de destination garde sa porte `--approve` de J8c).
**Requêtes qu'un verbe `--host` emploie** (vérifiées par la tâche 6, aucune n'est `SCOPE_LOCAL_ONLY`) : `GetStatus`,
`ProjectList`, `McpList`, `McpCheck`, le plan et l'application d'une skill (J8c), `WorkerStart`, `WorkerStop`,
`OrchSend`, `Doctor` (J11k, quand il est fusionné).

## Règles du coordinateur

0. **L'hôte d'un expéditeur vient du tunnel** : le démon qui reçoit un courrier fédéré pose `from_host` et l'en-tête
   d'après l'identité de la session (`conn.link.device_id` → `remote_hosts`), jamais d'après le contenu reçu.
   Propriétaire : **tâche 2**.
1. **Un pair n'agit que sur son exécution** : une session `peer` porte `Delegation.run_id` ; courrier, portes,
   `OrchMailboxSync`, `WorkerStart`, `WorkerStop` hors de cette exécution → `scope_denied` ; saisie seulement vers les
   terminaux qu'il a ouverts (`opened_by = <device_id>:peer`, J11a1). Propriétaire : **tâche 1**.
2. **Rien sans preuve** : un hôte injoignable rend ses affectations `unverifiable` ; aucun arrêt, aucune relance, aucun
   « fini » inventé. Propriétaire : **tâche 3**.
3. **L'accès complet se décide sur la machine du travailleur** : un `peer` ne fait aucun geste humain
   (`human_required`) ; l'approbation passe par un humain sur l'hôte (app locale ou téléphone appairé à cet hôte) ; le
   coordinateur n'adopte jamais un agent distant en accès complet. Propriétaire : **tâche 3**.

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7**, une voie (un agent lourd ; J11k tourne à côté). Fichiers partagés avec J11k :
`proto/nyris/v1/{daemon.proto,hosts.proto}`, `crates/nyris-protocol/src/lib.rs`, `crates/nyris-cli/src/main.rs`,
`crates/nyris-app/src/commands.rs` : lignes ajoutées seulement, le second fusionné garde les deux.

| Tâche | Fichiers touchés |
|---|---|
| 1 | `proto/nyris/v1/{hosts.proto,daemon.proto,link.proto,orchestration.proto}` (Amendement (pré-vol J11, C9)), `nyris-protocol/src/lib.rs`, `nyris-daemon/src/{orch/federation/{mod.rs,peer.rs},link/scope.rs,server.rs}` |
| 2 | `nyris-daemon/src/{orch/federation/mail.rs,orch/mail.rs,orch/workers/start.rs,orch/workers/launch.rs}` |
| 3 | `nyris-daemon/src/{orch/federation/remote.rs,orch/workers/{item.rs,settle.rs}}` |
| 4 | `nyris-app/src/orch/*`, activité de J10c, `nyris-cli/src/orch_workers.rs` |
| 5 | `nyris-daemon/src/skills/copy.rs`, `nyris-cli/src/skills.rs`, pages Skills et MCP de l'app |
| 6 | `nyris-cli/src/{host.rs,agent_context.rs,guide.rs,main.rs}`, guide `nyris-cli`, `nyris-runtime/skills/nyris-orchestration/SKILL.md` |
| 7 | `nyris-daemon/tests/federation.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

## Global Constraints

- Celles de J11a1 valent sans changement (`nice -n 10`, `cargo -j 3`, `--test-threads=3`, `nyris-pty-host` construit
  avant les tests du démon, `NYRIS_REQUIRE_DAEMON_TESTS=1`, clippy Windows du démon ; licences ; aucun code GPL lu).
- Tests à deux ou trois démons sur la boucle locale, appairés en `machine` (aide de J11a2), agents factices de J10b
  (`crates/nyris-fake-agent` ou son équivalent nommé dans J10b) ; aucun vrai agent.
- En-tête de courrier, mot pour mot (§5.22) : « [Nyris] Message de <agent> · terminal <n> · espace <espace> · sur
  <machine> ».
- Textes en français ; commits `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit`, messages en
  français.

## Review Focus

1. **Un hôte d'expéditeur forgé** : un courrier reçu par le tunnel de B qui prétend venir de C → `from_host = B` et
   en-tête « sur <nom de B> ». → tâche 2 (`sender_host_from_tunnel`).
2. **Un pair qui sort de son exécution** : `OrchSend`, `OrchGateResolve`, `WorkerStop` vers une autre exécution →
   `scope_denied` ; `OrchMailboxSync` ne rend que le courrier adressé à **son** exécution ; `TerminalInput` vers un
   terminal ouvert par l'humain → `scope_denied`. → tâche 1 (`peer_bound_to_run`, `mailbox_sync_own_run_only`).
3. **Un accès complet distant sans humain de l'hôte** : `WorkerStart { permission: full }` reçu d'un `peer` → carte
   d'approbation sur l'hôte, rien lancé ; « Autoriser » par le coordinateur → `human_required` ; par l'app de l'hôte →
   lancé. → tâche 3 (`remote_full_access_needs_host_human`).
4. **Un arrêt sans preuve** : hôte coupé → affectations `unverifiable`, aucun `WorkerStop` ni relance émis ; à la
   reconnexion, état relu et courrier relevé. → tâche 3 (`unreachable_host_unverifiable_nothing_stopped`).
5. **Un `--host` qui s'exécute en local** : chaque sous-commande qui ouvre une connexion passe par `connect_host` quand
   `--host` est posé ; aucune requête de la liste « Portées » n'est `SCOPE_LOCAL_ONLY`. → tâche 6
   (`every_cli_command_honours_host`, `host_verbs_not_local_only`).

---

### Task 1 : contrat (blocs J11j), capacité `federation.v1`, genre `peer`

**Files :** Create `crates/nyris-daemon/src/orch/federation/{mod.rs,peer.rs}` ; Modify `proto/nyris/v1/{hosts.proto,
daemon.proto,link.proto}` et le fichier de J10 qui porte `WorkerStart`, `Worker`, le message de courrier et
`ActivityEvent`, `crates/nyris-protocol/src/lib.rs`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/{link/scope.rs,server.rs,orch/mod.rs}` ; Test : `nyris-protocol`,
`crates/nyris-daemon/tests/federation.rs` (neuf).

**Interfaces :**
- Consumes : `admit` et `peer_allowed` (J11a1 T6) ; `Tunnels::request` (J11f T9) ; `Caller` de J10b.
- Produces :
  - `hosts.proto`, section `// J11j` : `OrchMailboxSync { string run_id = 1; int64 since_ms = 2; }` ; `OrchMailbox {
    repeated bytes messages = 1; int64 until_ms = 2; }` (messages de J10a encodés, pour éviter l'import circulaire) ;
    `SkillCopy { string name = 1; string from_host = 2; string to_host = 3; string scope = 4; string project_id = 5; }`.
  - champs : `WorkerStart.on = 160` (sélecteur d'hôte ou `auto`) ; `Worker.host_id = 160` ; message de courrier
    `from_host = 160`, `to_host = 161` ; `ActivityEvent.host_id = 160` ; `Delegation.run_id = 70`, `dispatch_id = 71`.
  - `lib.rs` : `CAP_FEDERATION = "federation.v1"`.
  - `peer.rs` : `pub(crate) fn peer_delegation(run_id: &str, dispatch_id: &str, machine: &str) -> v1::Delegation`
    (`client_kind: PEER`, `scope: CONTROL`, `depth: 0`) ; `pub(crate) fn admit_peer(conn: &ConnHandle, method:
    &request::Method, db: &Db) -> Result<(), v1::Error>` : appelé par `link::scope::admit` pour le genre `Peer`,
    vérifie que l'exécution visée par la requête (`run_id` du courrier, de la porte, du travailleur) est
    `Delegation.run_id` ; sinon `scope_denied` ; le `Caller` d'un pair devient `Caller::Peer { run_id, host }` (J10b).
- [ ] **Step 0 : numéros libres** : `= 3(4[89]|5[0-3]);` (`oneof method`), `= 16[6-8];` (`Response`), `= (59|60);`
  (`Event`), `= 16[0-9];` dans `WorkerStart`, `Worker`, le message de courrier, `ActivityEvent`, `= 7[0-9];` dans
  `Delegation` → aucun pris (sinon renuméroter dans le bloc et mettre à jour la table de J11a1).
- [ ] **Step 1 : tests rouges** : `federation_messages_roundtrip` ; `every_request_has_explicit_scope` ;
  `sensitive_requests_classified` (lignes J11j) ; `tests/federation.rs` : `federation_capability_announced` ;
  `peer_bound_to_run` ; `mailbox_sync_own_run_only` ; `peer_input_only_own_terminals`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host && NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo
  test -j 3 -p nyris-protocol -p nyris-daemon -- --test-threads=3 federation_ every_request sensitive_requests peer_
  mailbox_sync` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « protocole : federation.v1, genre peer lié à son exécution ».

### Task 2 : `worker-start --on`, affectations distantes, courrier `…@<host>`, relève à la reconnexion

**Files :** Create `crates/nyris-daemon/src/orch/federation/mail.rs` ; Modify `crates/nyris-daemon/src/{orch/mail.rs,
orch/workers/start.rs,orch/workers/launch.rs,orch/federation/mod.rs}`, `crates/nyris-cli/src/orch_workers.rs` ; Test :
`#[cfg(test)]` de `mail.rs`, `crates/nyris-daemon/tests/federation.rs`.

**Interfaces :**
- Consumes : `Tunnels::request` (délégation `peer_delegation`) ; `ProjectSetupCreate` (J11f T9 : emplacement créé si
  besoin) ; `pick_auto` (J11f T4) avec `HostPressure` lu par `HostPressureSubscribe` ponctuel ; adresses de J10a.
- Produces :
  - `start.rs` : `WorkerStart.on` : vide → local (inchangé) ; `auto` → `pick_auto` ; un hôte → `remote_hosts` ;
    l'hôte n'annonce pas `federation.v1` → `caps_unavailable` ; sinon ligne `orch_dispatches (host_id,
    coordinator_host)`, `WorkerStart` relayé à l'hôte (sans `on`) par une session `peer` ; l'hôte crée l'espace dans
    l'emplacement du projet (créé par `ProjectSetupCreate` s'il manque) et lance l'agent ; `Worker.host_id` rempli ;
    `placement_unsupported` retiré.
  - `mail.rs` : adresses `dispatch:<id>@<host_id>` et `coordinator@<host_id>` analysées par J10a (suffixe `@`
    optionnel, local par défaut) ; envoi vers un autre hôte par sa session `peer` ; à la réception, `from_host` et
    l'en-tête posés d'après la session (règle 0) ; le courrier d'un travailleur vers le coordinateur reste dans la boîte
    de l'hôte jusqu'à `OrchMailboxSync` (sur `OrchChanged` de la session, et à chaque reconnexion) ; idempotent par
    identifiant de message.
- [ ] **Step 1 : tests rouges** : `mail.rs` : `parse_host_suffix` ; `tests/federation.rs` (démons A coordinateur, B
  travailleur) : `worker_start_on_remote` (espace créé sur B, `Worker.host_id = B`) ; `worker_start_on_auto` (pression
  simulée) ; `caps_unavailable_without_federation` ; `sender_host_from_tunnel` ; `mail_header_text` ;
  `mail_waits_and_syncs_on_reconnect` (B coupé, courrier écrit sur B, reconnexion → relevé une fois).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  parse_host_suffix worker_start_on caps_unavailable sender_host mail_header mail_waits` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; tests de J10b verts (sauf le test retiré, remplacé) ; clippy
  Windows du démon.
- [ ] **Step 5 :** commit « orchestration : travailleurs sur une autre machine, courrier fédéré ».

### Task 3 : consentement et vie des travailleurs distants (`unverifiable`, rien sans preuve)

**Files :** Create `crates/nyris-daemon/src/orch/federation/remote.rs` ; Modify `crates/nyris-daemon/src/orch/workers/
{item.rs,settle.rs}`, approbations de J10b ; Test : `crates/nyris-daemon/tests/federation.rs`.

**Interfaces :**
- Consumes : `LIVENESS_UNVERIFIABLE`, approbations (`orch_approvals`) et règlement de J10b ; `RemoteHostStatus`.
- Produces : `remote.rs` : suivi de l'état de chaque affectation distante par les événements de la session `peer` ;
  hôte hors ligne → affectations `unverifiable` (montré « invérifiable — <machine> hors ligne »), aucune action
  automatique ; à la reconnexion, état relu sur l'hôte, puis règlement normal ; `WorkerStart { permission: full }`
  reçu d'un `peer` → approbation **sur l'hôte** (carte de J10b dans l'app de l'hôte et sur ses téléphones) ; une
  réponse positive par le `peer` → `human_required` ; le coordinateur ne marque jamais adopté un agent distant en
  accès complet.
- [ ] **Step 1 : tests rouges** : `unreachable_host_unverifiable_nothing_stopped` ; `reconnect_rereads_state` ;
  `remote_full_access_needs_host_human` ; `coordinator_never_adopts_remote_full`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  unreachable_host reconnect_rereads remote_full coordinator_never` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « orchestration : travailleurs distants invérifiables, accès complet décidé sur l'hôte ».

### Task 4 : délégation vers une machine (`@<modèle>` sur <machine>), activité des autres machines

**Files :** Modify le composer et la puce de délégation de J10b dans l'app, la page Activité de J10c
(`crates/nyris-app/src/activity/feed.rs`), `crates/nyris-cli/src/orch_workers.rs` ; Test : `#[cfg(test)]` de ces
fichiers, `crates/nyris-daemon/tests/federation.rs`.

**Interfaces :**
- Produces : puce `@<modèle>` du composer avec « sur <machine> » (machines connectées qui annoncent `federation.v1`,
  « Automatique ») → `WorkerStart { on, keep_open: true }` ; CLI `worker-start --agent … --on <hôte>|auto
  --keep-open` ; activité : les lignes d'un travailleur distant portent `ActivityEvent.host_id` et la teinte de la
  machine (J11f) ; filtre par machine de J11c inchangé.
- [ ] **Step 1 : tests rouges** : `delegation_chip_lists_federated_hosts` ; `delegation_chip_sends_on` ;
  `activity_rows_carry_host` ; `cli_on_keep_open`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-daemon -p nyris-cli
  -- --test-threads=3 delegation_chip activity_rows cli_on_keep` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « délégation vers une machine, activité des autres machines ».

### Task 5 : skills sur une autre machine (`install --host`, `copy`), MCP par machine

**Files :** Create `crates/nyris-daemon/src/skills/copy.rs` ; Modify `crates/nyris-daemon/src/skills/mod.rs`,
`crates/nyris-cli/src/skills.rs`, les pages Skills (J8c) et Serveurs MCP (J8d) de l'app ; Test : `#[cfg(test)]` de
`copy.rs`, `crates/nyris-daemon/tests/federation.rs`, `crates/nyris-cli/tests/skills.rs`.

**Interfaces :**
- Consumes : transaction d'installation de J8c (plan, empreinte, `--approve`) ; lectures de J9 (`FileRead`,
  `paths_guard`) ; `Tunnels::request`.
- Produces :
  - `nyris --host <h> skills install …` : J8c sur l'hôte, sans changement (plan et empreinte calculés par l'hôte,
    sortie 3 sans `--approve`) — vérifié par test ;
  - `copy.rs` : bras `skill_copy` : fichiers de la skill lus sur `from_host` (requêtes de J9, gardes de l'hôte source :
    un fichier interdit fait échouer la copie `forbidden_path`), puis transaction J8c sur `to_host` avec ces fichiers
    comme source (plan et empreinte calculés par `to_host`, `--approve` exigé) ; CLI `nyris skills copy <nom> --from
    <h1> --to <h2> [--approve]` ;
  - app : sélecteur de machine des pages Skills et Serveurs MCP (session de l'hôte choisi) ; `nyris mcp
    list|add|rm|check --host` par l'option globale.
- [ ] **Step 1 : tests rouges** : `install_host_plans_on_host` (empreinte de B, sortie 3) ; `skill_copy_between_hosts`
  ; `skill_copy_forbidden_file_fails` ; `skill_copy_needs_approve_on_destination` ; `mcp_list_host`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 install_host_plans skill_copy mcp_list_host` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy Windows du démon.
- [ ] **Step 5 :** commit « skills et MCP par machine, nyris skills copy ».

### Task 6 : `--host` partout, `nyris host list|name|rm|test`, `agent-context`, guide `nyris-cli`, `nyris-orchestration`

**Files :** Modify `crates/nyris-cli/src/{host.rs,main.rs,agent_context.rs,guide.rs}`, le guide `nyris-cli` (fichiers
`--reference` de J8a), `crates/nyris-runtime/skills/nyris-orchestration/SKILL.md` ; Test :
`crates/nyris-cli/tests/{host.rs,agent_context.rs}`, `nyris-protocol`.

**Interfaces :**
- Produces :
  - `host.rs` : `nyris host list [--json]` (appairés, SSH, environnements ; état, chemin, version), `host name <h>
    <surnom>` (`RemoteHostUpdate`), `host rm <h> [--revoke-remote]` (`RemoteHostRemove`, confirmé), `host test <h>`
    (tunnel ouvert, `GetStatus`, temps d'aller-retour, capacités) ; les verbes SSH de J11i restent.
  - `--host` (alias `--environment`) : test qui parcourt l'arbre `clap` et vérifie que chaque sous-commande qui ouvre
    une connexion passe par `connect_host` ; un agent distant qui appelle `nyris --host` est un genre `cli` (J11a2).
  - `agent-context` et le guide `nyris-cli` : `--host`, `nyris host …`, `worker-start --on`, adresses `…@<hôte>` ;
    `nyris-orchestration` : déléguer sur une machine, courrier fédéré, « invérifiable ».
- [ ] **Step 1 : tests rouges** : `every_cli_command_honours_host` ; `host_verbs_not_local_only` (`nyris-protocol` :
  portées des requêtes de la liste « Portées ») ; `host_list_all_kinds` ; `host_test_reports_caps` ;
  `agent_context_mentions_host` ; `guide_mentions_on_and_addresses`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli -p nyris-protocol --
  --test-threads=3 every_cli_command host_verbs host_list host_test agent_context_mentions guide_mentions` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « CLI : --host partout, nyris host, guides et skill d'orchestration ».

### Task 7 : bout en bout, `features.md`

**Files :** Modify `crates/nyris-daemon/tests/federation.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`.

- [ ] **Step 1 : `j11j_end_to_end`** (démons A, B, C) : coordinateur sur A, travailleur sur B (`--on b`), un autre sur
  C (`--on auto`) ; courrier dans les deux sens ; C coupé → `unverifiable`, reconnecté → relevé ; skill copiée de B à C
  avec `--approve` ; `nyris --host c mcp list`.
- [ ] **Step 2 :** `THIRD_PARTY_NOTICES.md` (Orca : travailleurs fédérés, hôtes de la CLI, copie de skills) ;
  `docs/features.md` (table ci-dessous).
- [ ] **Step 3 :** suite complète une fois : build `nyris-daemon` et `nyris-pty-host`, `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, clippy du workspace et Windows du démon, `cargo fmt
  --all --check`.
- [ ] **Step 4 :** commit « J11j : bout en bout, features.md ».

## `docs/features.md` : lignes de J11j

| Ligne | Après J11j | Tâche |
|---|---|---|
| 402 délégation entre fournisseurs et machines | `[x]` (machine, modèle, espace) | 4 |
| 426 installation de skills vers un hôte | `[x]` | 5 |
| 429 skills entre machines | `[x]` | 5 |
| 456 `host list|name|rm` | `[x]` (avec les verbes SSH de J11i) | 6 |
| 458 `mcp list` | `[~]` « `--host` (J11j) ; `connect|env|exec` J14 » | 5 |
| 541 travailleurs locaux ou sur un serveur appairé | `[x]` | 2 |
| 544 travailleurs fédérés | `[x]` | 2, 3 |
| 606 environnements liés | `[~]` « lire (J11f, J11c), déléguer (J11j) ; poursuivre J14 » | 4 |
| 610 agents extérieurs | `[~]` « par la CLI d'une machine appairée (J11j) ; MCP OAuth J14 » | 6 |
| 611 scripts depuis le shell | `[x]` (J8, `--host` J11j) | 6 |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Travailleurs dans un environnement à recette (`--on <environnement>`) | J11l |
| Poursuivre un fil sur une autre machine, MCP OAuth, `mcp connect|env|exec` | J14 |

## Self-review

- **Couverture** : §5.22 → 1 (genre `peer`, liaison à l'exécution), 2 (`--on`, affectations, courrier, relève), 3
  (consentement, `unverifiable`), 4 (puce, activité), 5 (skills, MCP), 6 (`--host`, `host`, guides) ; §5.28 J11j → 1.
  §7 : sept tâches, une pour une.
- **Pas à pas** : chaque tâche a son test rouge nommé, sa commande, un commit ; la tâche 1 vérifie ses numéros.
- **Types** : `peer_delegation`, `admit_peer` (1) repris en 2, 3, 5 ; `Worker.host_id` lu par J11g, J11h.
- **Review Focus** : chaque ligne a son test (2, 1, 3, 3, 6).
- **Proportion** : aucun crate neuf ; un champ (`SkillInstall.host`) évité parce que `--host` le couvre.
