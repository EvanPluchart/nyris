# J11h — Fédération et agents d'ailleurs : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J11 compte seize plans (spec §10, ordre **… → (J11e ∥ J11f) → (J11m ∥ J11n) → (J11g ∥ J11i) → (J11h ∥
J11j)**). **J11h** (ce plan, 8 tâches) dépend de **J11e** (`Hosts`, `pick_auto`, `hosts::remote`, emplacements par
hôte, lecture des fils de toutes les machines) et de **J11f** (`HostTransfer`, verbes `nyris host` des hôtes SSH) ; il
part de `main` **après la fusion de J11e et J11f** et, dans l'ordre du §10, après J11g et J11i. Il tourne **en
parallèle de J11j** (environnements à recettes), un agent lourd chacun. C'est le dernier plan du bureau pour les
machines multiples ; les apps mobiles (J11m, J11n) n'en dépendent que pour « Poursuivre sur <machine> », qu'elles
appellent par `agent_session_export` et `agent_session_import` une fois ce plan fusionné.

**Goal (Livré) :** « un coordinateur fait travailler un agent ailleurs » (spec §1) : `nyris orchestration worker-start
--agent codex --on mac-mini` lance Codex dans un espace du projet sur `mac-mini`, tenu par le démon de `mac-mini` ; son
courrier revient au coordinateur par le tunnel que la machine du coordinateur tient ouvert, l'en-tête dit la machine ; un
`mac-mini` hors ligne garde le courrier et rend ses affectations `unverifiable` sans rien arrêter ; l'accès complet d'un
travailleur distant se décide par un humain **sur** `mac-mini` ; « Poursuivre sur <machine>… » reprend un fil de Claude
ou de Codex sur une autre machine sans arrêter l'original ; les skills et les MCP se gèrent par machine ; `--host` vaut
pour toute la CLI ; `nyris mcp-server` donne aux agents extérieurs (Claude Code, Codex) les machines, espaces, agents et
fils de Nyris, sans aucun geste humain.

**Architecture :**
- **Protocole** : section `// J11h (federation.v1)` de `proto/nyris/v1/hosts.proto` ; champs `on_host` (1010) du départ
  de travailleur et `host_id` (1011) de l'affectation de J10 (`orchestration.proto`, J10, noms à relire sur J10
  fusionné) ; capacité `federation.v1` (`CAP_FEDERATION`) ; genre `peer` (`CLIENT_KIND_PEER` = 14, posé par J11a2).
- **Démon** : module neuf `crates/nyris-daemon/src/orch/federation/{mod.rs,peer.rs,mail.rs,remote.rs,session_move.rs}`
  ; modifiés : le départ des travailleurs de J10b (`orch/workers/start.rs`, nom à relire), le courrier de J10a
  (`orch/mail.rs`, nom à relire), `link/scope.rs` (genre `peer` lié à son exécution), `skills/` (J8c, `copy.rs` neuf),
  `db.rs` (`ensure_j11_columns`).
- **Runtime** : `crates/nyris-runtime/src/federation.rs` (enchaînement « poursuivre sur », sélecteur d'hôte).
- **CLI** : `crates/nyris-cli/src/mcp_server.rs` (neuf) ; modifiés : `host.rs` (J11f T11), `host_opt.rs` (J11b T8),
  `skills.rs` (J8c), la sous-commande `agent` (J8b, fichier à relire), `main.rs`, guide `nyris-cli` et `agent-context`
  (J8a).
- **Fichiers** : `crates/nyris-daemon/src/files/guard.rs` (J9a) : dossier de transfert `<NYRIS_HOME>/transfer/`
  (Écart 8).
- **App** : puce « sur <machine> » du composer (J7d, J10c), « Poursuivre sur <machine>… » (palette, historique de J6e),
  sélecteur de machine des pages Skills (J8c) et Serveurs MCP (J8d).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6, protox 0.10, rusqlite 0.44, `serde_json` (déjà au lock,
déjà dépendance de la CLI), gpui `=0.3.0`, gpui-kit `1.0.0`. **Aucun crate neuf** (le serveur MCP est un petit
JSON-RPC 2.0 sur stdio écrit à la main, sans SDK).

**Spec :** `docs/superpowers/specs/2026-12-28-j11-relay-distant-mobile-design.md`. Sections utilisées : §1 « Plusieurs
machines dans une fenêtre » ; §2 objectif 8 ; §3 (numéros, ruling 1010–1019, capacité `federation.v1`) ; §5.1 (genre
`peer`) ; §5.5 garde 4 (mutations jamais rejouées seules, sauf dédoublonnées) ; §5.10 (portée `peer`, interdits de
lecture) ; §5.11 (gestes humains, récapitulatif) ; §5.12 (délégation) ; §5.25 en entier ; §5.29 (`orchestration`,
`skills`, `agent`, `mcp-server`, `host`, `--host`) ; §5.30 (tables de J10) ; §5.31 ligne J11h, codes ; §5.32
(« Poursuivre sur… ») ; §8 (« Agent d'une autre machine qui s'accorde l'accès complet ») ; §9 (`federation_worker`,
`federation_mailbox_offline`, `agent_session_import_claude`, `mcp_server_stdio_tools`) ; §10 J11h ; §11 (l. 606, 610,
611 ; reports J8 et J10) ; §14 Q8 ; §15 **R5**, **R22**, R26, R35.
Plans amont (`2026-12-28-j11*.md`) : J11a2 (`link/scope.rs`, `Delegation`, `ensure_j11_columns`, colonnes `host_id`,
`coordinator_host` des affectations ; noms à relire), J11b (relu : `RemoteHost`, `RemoteHostUpdate { oneof change }`,
`link::outbound::open_session`, `delegation::effective` qui admet `peer` d'un appareil `machine`, `host_opt::{resolve,
connect}`, `--host` global avec l'alias `--environment`, `selector_ambiguous`, `exit_for("human_required") == 3`),
J11e (relu : `Hosts`, `nyris_runtime::hosts::{pick_auto, Candidate}`, `hosts::remote::{session, call, delegation_of}`,
`Checkout.remote_project_id`, `HostPressureWatch`, `HOST_TONES`), J11f (relu : `HostTransfer { start: TransferStart {
from_host_id, from, to_host_id, to, local_dest } }`, `CHUNK` de 1 Mio, `crates/nyris-cli/src/host.rs`), J11m (relu :
reprend `continue_on` et le chemin de dépôt de la tâche 5), J11j (relu : table de fusion).
Plans de J10 du 2026-12-24 (réécrits en parallèle : **chaque nom de message, de table et de fichier de J10 est « (J10,
nom à relire sur J10 fusionné) »**) : J10a (`orchestration.proto`, `OrchSend`, `OrchMessage`, `OrchChanged`,
`orch_runs`, `orch_dispatches`, `orch_messages`, `orch_requests`, adresses `run:`, `dispatch:`, `terminal:`, `chat:`),
J10b (`WorkerStart`, `Worker`, `Liveness::LIVENESS_UNVERIFIABLE`, `WorkerPermission { approve }`, `WorkerPermission { deny }`, `orch_approvals`,
`placement_unsupported`, `CAP_ORCH_WORKERS`), J10c (activité, puce `@<modèle>`). Plans J6a et J6b (`ResumeSpec`,
`resume_argv`, `agent_sessions`, `AgentResume`), J6e (historique des sessions), J8a (`--json`, sortie 3, test « un
humain répond », `agent-context`, guides), J8b (`agent list|send|wait`), J8c (`SkillPlan`, `SkillApply`, `--approve`),
J8d (`McpList`, `nyris mcp …`), J9 (`FileRead`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone
`/tmp/claude-0/-home-user-nyris/3a01bde6-499f-510e-8503-14e130a67d4a/scratchpad/refs/orca` : `src/cli/orchestration/
{workers,dispatches,messages}/` (travailleurs sur un autre serveur, `--on`), `src/cli/hosts/{execution-host-flag.ts,
host-selector-alternatives.ts,host-handler-groups.ts}` (option d'hôte de la CLI, sélecteurs), `src/main/skills/
{runtime-transfer,runtime-upload,sharing}/` (skills d'un hôte à l'autre). T3Code non lu : délégation entre machines,
poursuite d'un fil, agents extérieurs par MCP conçus d'après `docs/features.md` (l. 606, 610). Aucun code copié ; les
valeurs reprises sont dites dans l'en-tête du fichier qui les porte ; notices en tâche 8.

**Écarts du plan avec la spec :**
1. Ruling: **un démon pair est lié aux exécutions qu'il a ouvertes sur l'hôte par l'identifiant de son appareil :
   colonne `orch_dispatches.coordinator_device` ajoutée par `ensure_j11_columns` (R26) et écrite dans la table du §5.30
   par la tâche 1 ; `coordinator_host` garde le `host_id` déclaré, pour l'affichage seulement** — pourquoi : l'hôte
   connaît l'appareil prouvé (`DeviceProof`) mais pas le `host_id` de la machine qui l'a appairé ; lier une permission à
   une valeur déclarée serait la faire confiance — coût si faux : une colonne de plus, sans donnée à migrer.
2. Ruling: **sur l'hôte du travailleur, l'exécution du coordinateur a une ligne miroir dans `orch_runs` (même
   identifiant, `coordinator_id = peer:<device_id>`) qui porte ses affectations, son courrier et ses portes** —
   pourquoi : J10a lie chaque affectation à une exécution (`REFERENCES orch_runs`) — coût si faux : aucune fusion
   d'exécutions entre machines ; chaque hôte ne voit que ce qui tourne chez lui.
3. Ruling: **un travailleur ne part sur un hôte que si le projet y a un emplacement (`checkouts.host_id`, J11e T10) ;
   sinon `invalid_argument` « Aucun emplacement de <projet> sur <machine> : « Mettre en place sur… » » ; l'espace, lui,
   est créé si besoin** — pourquoi : §5.25 dit « dans un espace de l'emplacement du projet sur cet hôte (créé si
   besoin) » ; cloner en silence utiliserait les identifiants de l'hôte sans geste — coût si faux : un geste de plus la
   première fois.
4. Ruling: **le courrier du coordinateur vers un travailleur distant hors ligne est gardé dans la boîte de la machine du
   coordinateur et poussé à la reconnexion avec le même `request_id` (dédoublonné par `orch_requests` sur l'hôte)** —
   pourquoi : symétrique du courrier qui attend sur l'hôte (§5.25) ; permis par la garde 4 (§5.5 : envois dédoublonnés)
   — coût si faux : un message en retard plutôt que perdu.
5. Ruling: **la transcription exportée est déposée à un chemin fixe sous le dossier de transfert de l'hôte source
   (`agent-sessions/<agent>/<session_id>.jsonl`), que le client connaît sans lire de résultat d'opération** — pourquoi :
   R22 fait de `agent_session_export` une opération longue et `OperationDone` n'a pas de champ pour un chemin ; aucun
   champ partagé de plus — coût si faux : deux exports simultanés de la même session s'écrasent (le second gagne, même
   contenu).
6. Ruling: **`skill_copy` rend le `SkillPlan` de J8c calculé sur l'hôte de destination (bras de réponse existant de
   J8c) ; l'application reste `SkillApply` de J8c sur cet hôte, geste humain** — pourquoi : §5.11 (plan de skill : CLI
   distante → sortie 3, `--approve` garde son sens local) ; aucun numéro de réponse de plus — coût si faux : `nyris
   skills copy` depuis une CLI s'arrête toujours sur 3 et renvoie à l'app.
7. `AgentSessionImport` gagne `workspace_id` (5) en plus des champs de R22 : l'espace de la cible où ouvrir l'onglet de
   reprise (le `cwd` y est réécrit vers son chemin).
8. Ruling: **chaque démon a un dossier de transfert `<NYRIS_HOME>/transfer/` (0700) ; un `FileRef { root: ABSOLUTE }`
   dont le chemin canonique est dessous est la seule écriture absolue admise d'une connexion distante (genres `desktop`,
   `mobile`, `cli` en `control` ; jamais `read` ni `peer`), sans `allow_outside` ; ses fichiers sont purgés après 24 h
   (au démarrage, puis chaque heure)** — pourquoi : R22 parle du « dossier de transfert » que J11f ne nomme pas, et la
   garde de J9a rend toute écriture absolue `outside`, refusée à distance (`files.write_outside`) — coût si faux : une
   exception de plus à la garde, bornée à un dossier que Nyris possède, testée (`transfer_root_only_exception`).

## Numéros (recopiés du §10 de la spec, table fixe)

| Ressource | J11a2 | J11b | J11e | J11f | J11g | **J11h** | J11i | J11j | Réserve |
|---|---|---|---|---|---|---|---|---|---|
| `Request` | 260–262, 319 (champ) | 263–272 | 283–289 | 290–299 | 300–302 | **303–305, 311** | 306–307 | 308–310 | 313–318 |
| `Response` | 130–131 | 132–136 | 140–141 | 142–144 | 145 | **146** | 147 | 148 | 150–154 |
| `Event` | 45 | 46–47 | 48–50 | 51 | — | **—** | — | — | 52–54 |
| `AppCommand` | — | 30 | 31–32 | — | — | **—** | — | — | 33–34 |
| Champs partagés | `ClientKind.PEER` 14, `Hello.delegation` 17, `Error` 16–17, … | `Hello.tunnel` 18 | `TerminalInfo.pilot` 38, `Checkout` 23–24 | `Hello.bridge` 19, `HelloAck.bridge_nonce` 19 | — | **travailleur de J10 1010–1011** | `TerminalInfo.parked` 39 | `Workspace` 64–65, `WorkspaceCreate` 33 | voir §3 |
| Migration | `0016_link_hosts.sql` | — | — | — | — | **— (`ensure_j11_columns`, R26)** | — | — | — |
| Capacité | `link.v1` | `link.v1` | `hosts.v1` | `ssh.v1` | `wsl.v1` | **`federation.v1`** | `load.v1` | `environments.v1` | — |

**Numéros de J11h (§5.31) :** `Request` 303 `orch_mailbox_sync`, 304 `skill_copy`, 305 `agent_session_import`, 311
`agent_session_export` (pris dans la réserve par la spec, §15 R22) ; `Response` 146 `mailbox_batch` ; départ de
travailleur de J10 (`WorkerStart`, J10, nom à relire sur J10 fusionné) : `on_host` **1010** ; affectation de J10
(`Worker`, J10, nom à relire sur J10 fusionné) : `host_id` **1011**. Réponses existantes réutilisées : `SkillPlan` de
J8c (304), `OperationStarted` de J3 (311), la réponse de création de terminal de J2 (305, nom à relire).

**Règles :** un plan qui manque de place prend dans la réserve par un amendement écrit dans la table du §10, dans son
propre plan **et** dans la spec, avant tout code ; il ne déborde jamais sur le bloc d'un autre ; si un numéro a été pris
par un plan amont à sa fusion, la tâche 1 renumérote et met à jour les tables avant tout le reste. Ruling du §3 : un
champ que J11 ajoute à un message né en J10 prend 1010 à 1019 de ce message ; si J10 fusionné a dépassé 1009 dans
`WorkerStart` ou `Worker`, la tâche 1 le signale et s'arrête (aucun débordement).

## Lignes de `docs/features.md` (numéros de `main` à `788e0d1`)

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 606 lire, poursuivre, déléguer | J11e T12 (lire) ; T4 (déléguer), T5 (poursuivre) | T8 `[x]` |
| 610 agents extérieurs par MCP | T7 (`nyris mcp-server` stdio) ; point OAuth public : §14 Q8 | T8 `[~]` « serveur MCP stdio, `--host` (J11h) ; point HTTP OAuth non construit (§14, Q8) » |
| 611 scripts depuis le shell | J8 (CLI), T7 (`--host`) | T8 `[x]` |
| 402 (report J10) délégation vers une machine | J10 (fournisseur, modèle, espace), T4 (machine) | T8 `[x]` si J10 ne laisse que la machine, sinon `[~]` avec le renvoi restant |
| 541 (report J10) travailleurs « local ou sur un serveur appairé » | J10b (local), T2 | T8 `[x]` |
| 544 (report J10) travailleurs fédérés | T2, T3 | T8 `[x]` |
| 426 (report J8) installation de skills vers un hôte | T6 | T8 `[x]` |
| 429 (report J8) skills entre machines | T6 | T8 `[x]` |
| 456 (report J8) `host list|name|rm` | J11f (SSH), T7 (tous les hôtes) | T8 `[x]` |
| 458 (report J8) `mcp list` | J8d, T6 (`--host`) | T8 `[~]` « `--host` (J11h) ; `connect|env|exec` selon J8 et J14 » |

## Fusion avec J11j (plans parallèles ; le second fusionné garde les lignes des deux, règle de J6)

| Fichier | J11h ajoute | J11j ajoute |
|---|---|---|
| `proto/nyris/v1/hosts.proto` | section `// J11h (federation.v1)` | section `// J11j (environments.v1)` |
| `proto/nyris/v1/daemon.proto` | bras 303–305, 311, 146 | bras 308–310, 148 |
| `proto/nyris/v1/orchestration.proto` (J10) | `on_host` 1010, `host_id` 1011 | aucun |
| `crates/nyris-daemon/src/server.rs` | `ClientCaps.federation`, `mutates`, bras | `ClientCaps.environments`, bras |
| `crates/nyris-daemon/src/link/scope.rs` | règles 303–305, 311 ; admission `peer` | règles 308–310 |
| `crates/nyris-daemon/src/db.rs` (`ensure_j11_columns`) | `orch_dispatches.coordinator_device` | `environments.remote_workspace_id` |
| `crates/nyris-protocol/src/lib.rs` | `CAP_FEDERATION` | `CAP_ENVIRONMENTS` |
| `crates/nyris-runtime/src/client.rs` | méthodes de J11h | méthodes de J11j |
| `crates/nyris-cli/src/main.rs` | `agent continue-on`, `skills copy`, `mcp-server` ; refus de `--host` par les commandes locales | `environment create|suspend|resume|destroy`, `vm …` (la sous-commande `environment` et l'alias global `--environment` de J11b coexistent : espaces de noms distincts de `clap`, test `environment_alias_and_subcommand`) |
| `crates/nyris-cli/src/host.rs` (J11f) | `list`, `name`, `rm`, `test` pour toutes les sortes d'hôtes | verbes des environnements à recettes s'il en ajoute |
| `crates/nyris-daemon/src/files/guard.rs` (J9a) | dossier de transfert (Écart 8) | aucun |
| `crates/nyris-app/src/{commands.rs,sidebar/menu.rs}` | « Poursuivre sur… », délégation | « Mettre en veille », « Réveiller », « Détruire la machine… » |
| `crates/nyris-runtime/src/bundled_skills.rs` (J8c) | aucune skill livrée (le guide d'orchestration est mis à jour en T4) | `nyris-per-workspace-env` |
| `THIRD_PARTY_NOTICES.md`, `docs/features.md` | lignes de J11h | lignes de J11j |

Les environnements de J11j sont des hôtes du registre (`remote_hosts.kind = environment`) : `worker-start --on <env>`
les atteint par le même chemin, sans code de plus ici (test `worker_on_any_registry_host` en tâche 2).

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8**, en série ; un seul agent lourd.

| Phase | Tâches | Fichiers touchés |
|---|---|---|
| 1 contrat, pair | 1 | `proto/nyris/v1/{hosts,daemon,orchestration}.proto`, `nyris-protocol/src/lib.rs`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{server.rs,link/scope.rs,db.rs,orch/federation/{mod.rs,peer.rs}}` |
| 2 orchestration | 2, 3, 4 | `nyris-daemon/src/orch/{federation/*,workers/*,mail.rs}`, `nyris-cli/src/main.rs`, composer et activité de l'app |
| 3 fils, skills, CLI | 5, 6, 7 | `nyris-daemon/src/{orch/federation/session_move.rs,skills/copy.rs,agents/*}`, `nyris-runtime/src/federation.rs`, `nyris-cli/src/*`, pages Skills et MCP de l'app |
| 4 fin | 8 | bout en bout, notices, `features.md` |

Les tests d'intégration lancent deux ou trois démons réels (`HOME`, `NYRIS_HOME`, `NYRIS_SECRET_STORE=file`
temporaires, appairés en `machine` par l'aide de J11b), avec les faux agents de J6 (faux `claude`, faux `codex`) ;
l'app teste sur faux démons.

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J11h.

**Pair, portées, gestes**
- « **Pair** : un démon qui agit sur un autre pour l'orchestration ouvre un tunnel de genre `peer` par le registre des
  hôtes ; il n'a aucun geste humain (§5.11). »
- « **Portée `peer`.** Ruling: **un démon pair n'a pas `control` : il a les lectures, le courrier et les portes de son
  exécution (J10), le départ et l'arrêt de ses travailleurs, la saisie dans les seuls terminaux qu'il a ouverts** ».
- « sur un lien ou un tunnel, un geste humain n'est accordé qu'à un genre humain : `mobile` avec une preuve humaine
  fraîche ; `desktop` quand le tunnel vient de l'exécutable de l'app (§5.12). Jamais à `cli` ni à `peer` : sortie 3,
  `human_required`, « Confirmez dans l'app ou sur le téléphone » ; `--yes` et `--approve` n'y changent rien ».
- R5 : `orch_mailbox_sync` → `Control` (« `peer` aussi, pour son exécution ») ; `skill_copy` → `Control` ;
  `agent_session_import`, `agent_session_export` → `ControlHuman`.
- « les chemins absolus de J9 (`FileRef { absolute }`) sont refusés à `read` et `peer` ; pour toute portée, une liste
  d'interdits s'applique après résolution des liens symboliques […] ; `forbidden_path` ; même règle pour la recherche,
  les transferts et `SkillCopy` ».
- Anti-objectifs : « un geste humain de J8 et J10 (accès complet, confiance d'un dépôt, connexion d'une source) accordé
  à une CLI distante, à un démon pair, ou par un `--yes` venu du réseau » ; « une mutation rejouée seule après une
  reconnexion (architecture §13), hors des envois dédoublonnés par identifiant ».

**Fédération**
- « Adresses de courrier `dispatch:<id>@<host_id>` ; l'en-tête d'expéditeur dit la machine. Ruling: **le courrier d'un
  travailleur distant revient par le tunnel que la machine du coordinateur tient ouvert ; hors ligne, il attend dans la
  boîte de l'hôte, relevée à la reconnexion (`OrchMailboxSync`)** ».
- « **Consentement** : l'accès complet d'un travailleur distant exige un humain **sur l'hôte du travailleur** (app
  connectée à cet hôte, téléphone avec preuve humaine) ; un hôte injoignable rend ses affectations `unverifiable` ; rien
  n'est relancé ni arrêté sans preuve ».
- R22 : « `agent_session_export { agent, session_id }` (311, pris dans la réserve, opération longue) sur l'hôte source
  dépose la transcription dans son dossier de transfert ; le démon local la copie en morceaux vers l'hôte cible par le
  mécanisme de `host_transfer` (budget §5.7), puis appelle `agent_session_import { agent, session_id, cwd,
  staged_path }` ; aucune trame ne dépasse 16 Mio ». « l'agent d'origine n'est pas arrêté ».
- « Nyris expose un serveur MCP en stdio, `nyris mcp-server [--host <h>]` […] ; il parle au démon avec les règles de
  `cli` (aucun geste humain) ; le point HTTP avec OAuth pour un client hébergé (ChatGPT) n'est pas construit sans
  décision du propriétaire ».
- Codes : `session_import_unsupported`, `host_offline`, `host_not_served`, `host_unknown`, `scope_denied`,
  `human_required`, `forbidden_path`, `transfer_too_large` ; `placement_unsupported` (J10) « retiré quand
  `federation.v1` est là ».
- Sécurité : aucun secret en base, journal, argument ou variable d'environnement ; secrets par le magasin de
  `link/secrets.rs` (`nyris_link::secrets`, trousseau, repli fichier dit) — J11h n'en crée aucun ; les transcriptions
  d'agents ne passent jamais par un journal.

**Interface**
- Direction « Atelier » : graphite `#0e0f11`, barre de gauche `#121316`, **un seul accent ambre `#e0a458`** (focus,
  non-lu, setup en cours, ligne de dépôt) ; la puce « sur <machine> » porte la teinte de la machine (`HOST_TONES`,
  J11e), jamais l'ambre ; textes en français ; **toute taille fixe par `nyris_ui::zoom::scaled`** ; aucun raccourci
  global.

**Machine et tests** : portes de J9a (`nice -n 10`, `-j 3`, `--test-threads=3`, clippy `-D warnings`, `cargo fmt
--all --check`), porte Windows du démon (faux compilateur C, `clippy --target x86_64-pc-windows-msvc -p nyris-daemon`),
aucun implémenteur ne lance l'app, aucun processus laissé, attentes à échéance (`test_support::until`, horloge simulée),
**jamais de `sleep` fixe**, aucun code GPL lu, aucune commande réseau.

## Review Focus

1. **Un expéditeur forgé** : un courrier reçu par la session pair de B qui prétend venir de C, ou dont le corps dit
   « sur mac-mini » → l'en-tête est posé par le démon qui reçoit, d'après l'appareil de la session (« sur b »). →
   tâche 2 (`sender_host_from_tunnel`).
2. **Un pair qui sort de son exécution** : `OrchSend`, `OrchGateResolve`, `WorkerEnd { stop }` vers une exécution que ce pair
   n'a pas ouverte ; `TerminalInput` vers un terminal ouvert par l'humain ; `OrchMailboxSync` qui demande le courrier
   d'un autre → `scope_denied`. → tâche 1 (`peer_bound_to_run`, `peer_input_only_own_terminals`,
   `mailbox_sync_own_only`).
3. **Un accès complet distant sans humain de l'hôte** : `WorkerStart { permission: full }` reçu d'un pair → carte sur
   B, rien lancé ; `WorkerPermission { approve }` par le pair ou par une CLI distante → `human_required` ; par l'app d'un autre
   ordinateur connectée à B par tunnel de l'app → lancé. → tâche 3 (`remote_full_access_needs_host_human`).
4. **Un arrêt sans preuve** : B coupé → affectations `unverifiable`, aucun `WorkerEnd { stop }`, aucune relance ; à la
   reconnexion, état relu, courrier relevé une fois. → tâche 3 (`unreachable_host_unverifiable_nothing_stopped`),
   tâche 2 (`federation_mailbox_offline`).
5. **Une transcription qui écrit hors de son dossier** : `session_id` `../../.ssh/authorized_keys`, `cwd` qui sort de
   l'emplacement, lien symbolique dans le dossier des sessions → `session_import_unsupported` ou `path_invalid`, rien
   écrit hors du dossier de sessions de l'agent. → tâche 5 (`session_import_path_confined`).
6. **Un agent extérieur qui obtient un geste humain** par `nyris mcp-server` (outil « lancer un agent » en accès complet,
   texte d'un ticket injecté) → `human_required`, sortie d'outil en erreur ; les textes rendus portent l'encadré
   « Contenu non fiable ». → tâche 7 (`mcp_server_no_human_gesture`).

---

### Task 1 : contrat `federation.v1`, champs de J10, genre `peer` lié à son exécution

**Files :** Create `crates/nyris-daemon/src/orch/federation/{mod.rs,peer.rs}`, `crates/nyris-daemon/tests/federation.rs`
; Modify `proto/nyris/v1/{hosts.proto,daemon.proto,orchestration.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/{server.rs,link/scope.rs,db.rs,orch/mod.rs}`,
`docs/superpowers/specs/2026-12-28-j11-relay-distant-mobile-design.md` (§5.30 : colonne `coordinator_device`, R26) ;
Test : `#[cfg(test)]` de `nyris-protocol/src/lib.rs`, `client.rs`, `link/scope.rs`, `peer.rs`, `tests/federation.rs`.

**Interfaces :**
- Consumes : `ClientKind.PEER` (14), `Delegation`, identité de lien de la connexion (`ConnHandle`, J11a2, noms à relire)
  ; `link::scope::{rule, Rule}`, `scope_rule_exhaustive` (J11a2 T4) ; `ensure_j11_columns` (J11a2 T2) ; colonnes
  `host_id`, `coordinator_host` des affectations (`0016`) ; `TerminalInfo.opened_by` (40, J11a2) ; `OrchMessage`,
  `WorkerStart`, `Worker`, `Caller`, `orch_dispatches`, `orch_runs` (J10, noms à relire sur J10 fusionné).
- Produces :
  - `hosts.proto`, section `// J11h (federation.v1)` (`import "nyris/v1/orchestration.proto";` en tête) :
    - `OrchMailboxSync { string after = 1; uint32 limit = 2; }` (curseur : identifiant du dernier message reçu ; `limit`
      0 → 200, plafonné à 500) ; `MailboxBatch { repeated OrchMessage messages = 1; string next_after = 2; bool more =
      3; }` ;
    - `SkillCopy { string name = 1; string from_host = 2; string to_host = 3; string scope = 4; string project_id = 5;
      }` (`scope` : `global`, `project`) ;
    - `AgentSessionExport { string agent = 1; string session_id = 2; }` ; `AgentSessionImport { string agent = 1;
      string session_id = 2; string cwd = 3; string staged_path = 4; string workspace_id = 5; }`.
  - `orchestration.proto` (J10) : `WorkerStart { … string on_host = 1010; }` (`""` = local, `auto`, ou un sélecteur
    d'hôte : `host_id`, nom, surnom) ; `Worker { … string host_id = 1011; }` (machine du travailleur ; vide = local).
  - `daemon.proto` : `Request` 303 `OrchMailboxSync orch_mailbox_sync`, 304 `SkillCopy skill_copy`, 305
    `AgentSessionImport agent_session_import`, 311 `AgentSessionExport agent_session_export` ; `Response` 146
    `MailboxBatch mailbox_batch`.
  - `nyris-protocol` : `pub const CAP_FEDERATION: &str = "federation.v1";`.
  - `client.rs` (`require(CAP_FEDERATION)`) : `orch_mailbox_sync(&self, after: &str, limit: u32) ->
    Result<v1::MailboxBatch, ClientError>` ; `skill_copy(&self, req: v1::SkillCopy) -> Result<v1::SkillPlan, _>` ;
    `agent_session_export(&self, agent: &str, session_id: &str) -> Result<v1::OperationStarted, _>` ;
    `agent_session_import(&self, req: v1::AgentSessionImport) -> Result<String /* terminal_id */, _>`.
  - `server.rs` : `CAPABILITIES` gagne `CAP_FEDERATION` ; `ClientCaps.federation` ; `mutates()` gagne 304, 305, 311 ;
    bras → `orch::federation::dispatch` (`unsupported` jusqu'à leur tâche).
  - `link/scope.rs` : règles R5 de 303, 304, 305, 311 ; pour le genre `peer`, `peer::admit` appelée après `rule`.
  - `db.rs` : `ensure_j11_columns` gagne `ALTER TABLE orch_dispatches ADD COLUMN coordinator_device TEXT` (idempotent,
    test `j11_columns_idempotent` de J11a2 vert).
  - `peer.rs` : `pub(crate) fn peer_delegation(label: &str) -> v1::Delegation` (`client_kind: PEER`, portée `control`
    bornée par l'appareil ; aucune clé humaine) ; `pub(crate) fn admit(conn: &ConnHandle, method: &Method, db: &Db) ->
    Result<(), v1::Error>` : genre autre que `peer` → `Ok` ; lectures (`Rule::Read`) → `Ok` ; courrier, portes, départ,
    arrêt et vie des travailleurs → `Ok` seulement si l'exécution visée a une affectation dont `coordinator_device` est
    l'appareil de la connexion (Écart 1), ou si la requête crée cette exécution miroir (`WorkerStart` d'une exécution
    neuve) ; `OrchMailboxSync` → `Ok` (le résultat est filtré, tâche 2) ; saisie de terminal → `Ok` seulement si
    `TerminalInfo.opened_by` est cet appareil ; tout le reste → `scope_denied`.
- [ ] **Step 0 : numéros libres.** `grep -nE "= (30[345]|311);" proto/nyris/v1/daemon.proto` (oneof `method`), `grep -nE
  "= 146;" proto/nyris/v1/daemon.proto` (`Response`), `grep -nE "= 101[01];" proto/nyris/v1/orchestration.proto` →
  aucun pris ; relever le plus grand numéro de `WorkerStart` et `Worker` sur J10 fusionné (doit rester < 1010) ;
  relever les noms réels de J10 (`WorkerStart`, `Worker`, `OrchMessage`, tables, fichiers) et remplacer dans ce plan
  ceux qui diffèrent avant tout code.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `federation_messages_roundtrip` (`MailboxBatch` à deux `OrchMessage`, `AgentSessionImport`
    complet, `WorkerStart { on_host: "auto" }`, `Worker { host_id }` → identiques) ; `worker_without_j11h_fields_reads`.
  - `link/scope.rs` : `scope_rule_exhaustive` vert ; `j11h_rules` (R5 ligne à ligne).
  - `client.rs` : `federation_methods_need_cap`.
  - `tests/federation.rs` (A coordinateur, B hôte ; A appairé à B en `machine`) : `federation_capability_announced` ;
    `peer_bound_to_run` (session pair de A sur B : `OrchSend` vers l'exécution qu'il a ouverte → accepté ; vers une
    exécution locale de B → `scope_denied` ; `WorkerEnd { stop }` d'une affectation d'une autre exécution → `scope_denied`) ;
    `peer_input_only_own_terminals` (terminal ouvert par le pair → saisie acceptée ; ouvert par l'humain →
    `scope_denied`) ; `peer_never_human` (`human_challenge`, `pair_decision`, `quick_command_edit` → refusés) ;
    `coordinator_device_column_added` (base ouverte deux fois → colonne présente une fois).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3 federation_
  worker_without scope_rule j11h_rules peer_ coordinator_device` → FAIL.
- [ ] **Step 3 :** écrire le contrat, la colonne, l'admission ; ajouter `coordinator_device` à la table du §5.30.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « protocole : federation.v1, genre peer lié à son exécution ».

### Task 2 : travailleurs sur une autre machine (`--on <hôte>|auto`) et courrier fédéré

**Files :** Create `crates/nyris-daemon/src/orch/federation/{mail.rs,remote.rs}` ; Modify
`crates/nyris-daemon/src/{orch/workers/start.rs,orch/workers/launch.rs,orch/mail.rs,orch/federation/mod.rs}` (J10,
noms à relire), la commande `orchestration worker-start` de la CLI (J10b, `crates/nyris-cli/src/orch_workers.rs`, nom à
relire) ; Test : `#[cfg(test)]` de `mail.rs`, `tests/federation.rs`, `crates/nyris-cli/tests/orchestration.rs` (J10, nom
à relire).

**Interfaces :**
- Consumes : `hosts::remote::{session, call}` (J11e T10, sur `link::outbound::open_session` de J11b T6) avec
  `peer_delegation` (tâche 1 ; admis côté hôte par `delegation::effective` de J11b T7) ; `nyris_runtime::hosts::{
  pick_auto, Candidate}` (J11e T5) et `HostPressureWatch` (J11e T1, T7) ; `RemoteHostList` (J11b) ; `checkouts.host_id`,
  `remote_project_id` (J11e T10) ; `WorkerStart`, `Worker`, `OrchSend`, `OrchMessage`, `OrchChanged`, `orch_requests`
  (reçus idempotents), préambule du travailleur (J10b, `orch_dispatches.preamble`) ; `placement_unsupported` (J10b).
- Produces :
  - `remote.rs` (sessions pair) : `pub(crate) struct PeerLinks` (dans `State`) : une session pair par hôte qui a au moins
    une affectation vivante de cette machine, ouverte par `hosts::remote::session`, rouverte de 0,5 s à 30 s (§5.14) ;
    abonnée à `OrchChanged` de l'hôte ; à chaque ouverture : relève du courrier (`OrchMailboxSync` jusqu'à `more:
    false`), relecture de chaque affectation (`WorkerGet`), envoi des messages gardés (Écart 4).
  - `start.rs` : `on_host` vide → local (inchangé) ; `auto` → `pick_auto` sur les hôtes connectés qui annoncent
    `federation.v1` et où le projet a un emplacement (égalité → local) ; sélecteur → hôte du registre (inconnu →
    `host_unknown`) ; hôte sans `federation.v1` → `host_not_served` « federation.v1 » ; projet sans emplacement →
    Écart 3 ; sinon ligne `orch_dispatches` miroir (`host_id = B`, `coordinator_host` = cette machine,
    `coordinator_device` vide) et `WorkerStart` relayé à B par la session pair (`on_host` vide, projet traduit par
    `remote_project_id`, adresse du coordinateur suffixée `@<host_id de A>`) ; `Worker.host_id` rempli ;
    `placement_unsupported` n'est plus rendu quand `federation.v1` est servie.
  - sur B : `WorkerStart` venu d'un pair → exécution miroir créée si besoin (Écart 2), affectation avec
    `coordinator_device` = appareil de la session, `coordinator_host` déclaré ; espace créé dans l'emplacement local du
    projet si besoin ; lancement et cycle de vie de J10b sur B ; préambule : « Votre coordinateur est sur <machine A> ».
  - `mail.rs` : `pub(crate) fn split_host(address: &str) -> (&str, Option<&str>)` (`dispatch:x@h` → `("dispatch:x",
    Some("h"))` ; sans `@` → local ; `@` vide ou deux `@` → `invalid_argument`) ; envoi vers `…@<autre hôte>` : par la
    session pair de cet hôte (A → B), ou gardé dans `orch_messages` de l'expéditeur jusqu'à la relève (B → A) ;
    réception : l'en-tête d'expéditeur « <expéditeur> sur <machine> » est calculé d'après l'appareil de la session, jamais
    d'après le message ; bras 303 sur B : rend les messages adressés `@<host>` dont la session pair est l'appareil
    coordinateur, après `after`, par ordre de création ; insertion idempotente par identifiant de message sur A.
  - CLI : `nyris orchestration worker-start … --on <hôte>|auto` (l'option cachée de J10b devient visible) ; sortie JSON
    `{"dispatch_id", "host_id", …}`.
- [ ] **Step 1 : tests rouges** :
  - `mail.rs` : `split_host_rules`.
  - `tests/federation.rs` (A, B, C) : `federation_worker` (§9 : `worker-start --on b` → espace créé sur B dans
    l'emplacement du projet, faux agent lancé sur B, `Worker.host_id == B` sur A, affectation sur B avec
    `coordinator_device` = appareil de A ; le travailleur écrit `worker_done` → reçu par le coordinateur de A, en-tête
    « sur b ») ; `worker_start_on_auto` (pressions simulées : C moins chargé → C ; égalité → local) ;
    `host_not_served_without_federation` ; `no_checkout_on_host_refused` ; `sender_host_from_tunnel` ;
    `federation_mailbox_offline` (§9 : A coupé de B, le travailleur écrit deux messages → gardés sur B ; reconnexion →
    relevés une fois, curseur avancé ; une seconde relève ne rend rien) ; `coordinator_mail_waits_for_offline_worker`
    (Écart 4 : B coupé, A écrit → gardé ; reconnexion → remis une fois, même `request_id`) ;
    `worker_on_any_registry_host` (un hôte du registre d'une autre sorte que `paired`, faux, est accepté de même).
  - CLI : `worker_start_on_json` (remplace `on_is_placement_unsupported` de J10b, retiré).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 split_host federation_worker worker_start_on host_not_served no_checkout sender_host
  federation_mailbox coordinator_mail worker_on_any` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; tests de J10 verts (sauf le test retiré, remplacé) ; portes ; porte
  Windows.
- [ ] **Step 5 :** commit « orchestration : travailleurs sur une autre machine, courrier fédéré ».

### Task 3 : consentement et vie des travailleurs distants (`unverifiable`, rien sans preuve)

**Files :** Modify `crates/nyris-daemon/src/orch/federation/remote.rs`, le règlement et les approbations de J10b
(`orch/workers/{settle.rs,approve.rs}`, noms à relire), `crates/nyris-daemon/src/link/scope.rs` ; Test :
`tests/federation.rs`.

**Interfaces :**
- Consumes : `Liveness::LIVENESS_UNVERIFIABLE`, `WorkerPermission { approve }`, `WorkerPermission { deny }`, `orch_approvals`, `lifts_permissions`
  (J8b règle 9, repris par J10b) (J10, noms à relire) ; règles de geste humain de J11a2 et J11b (`desktop` par tunnel de
  l'app, `mobile` avec preuve) ; `PeerLinks` (tâche 2).
- Produces :
  - sur l'hôte : `WorkerStart { permission: full }` venu d'un pair → affectation `starting`, `waiting = "full_access"`,
    carte d'approbation « Lancer <agent> en accès complet dans <espace>, demandé par <machine A> » (dans l'app de B,
    dans l'app de tout ordinateur connecté à B par tunnel de l'app, sur les téléphones appairés à B) ; rien n'est lancé ;
    `WorkerPermission { approve }` qui lève une permission est un geste humain (`HumanGesture`) : `desktop` par tunnel de l'app ou
    local, `mobile` avec preuve → lancé ; pair, `cli` distante → `human_required` (sortie 3) ; `WorkerPermission { deny }` →
    affectation `failed`, `stop_reason = "full_access_denied"`.
  - sur le coordinateur : session pair perdue → chaque affectation miroir vivante passe `LIVENESS_UNVERIFIABLE`
    (« invérifiable — <machine> hors ligne ») ; **aucun** `WorkerEnd { stop }`, aucune relance, aucun règlement automatique
    (ni l'auto-libération de J10b) tant qu'elle l'est ; reconnexion → `WorkerGet` sur l'hôte, état recopié, puis
    règlement ordinaire ; le coordinateur ne marque jamais adopté un agent distant en accès complet.
- [ ] **Step 1 : tests rouges** (`tests/federation.rs`) : `remote_full_access_needs_host_human` (carte sur B ;
  `WorkerPermission { approve }` par le pair → `human_required` ; par une CLI distante → `human_required`, sortie 3 ; par l'app de test
  de A connectée à B par tunnel de l'app → lancé) ; `remote_full_access_denied` ;
  `unreachable_host_unverifiable_nothing_stopped` (B coupé : `unverifiable`, journal de B sans `WorkerEnd { stop }`, aucune
  relance, horloge simulée au-delà de l'auto-libération → rien) ; `reconnect_rereads_state` (le travailleur a fini
  pendant la coupure → réglé `done` à la reconnexion, une seule fois).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  remote_full_access unreachable_host reconnect_rereads` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « orchestration : accès complet décidé sur l'hôte, invérifiable sans arrêt ».

### Task 4 : délégation « sur <machine> » (puce du composer, CLI, activité)

**Files :** Modify la puce `@<modèle>` du composer (J7d, J10c ; `crates/nyris-app/src/chat/composer.rs`, nom à relire),
la vue d'activité (J10c, J11e T12), `crates/nyris-app/src/commands.rs`, le guide `nyris-cli` et la skill d'orchestration
(J8a, J10, chemins à relire) ; Test : `#[cfg(test)]` de ces fichiers, `tests/federation.rs`.

**Interfaces :**
- Consumes : `Hosts` (J11e T2), `HOST_TONES` (J11e T4), bloc « Délègue à : <agent>, modèle <modèle> » de J10c (nom à
  relire), `WorkerStart.on_host` (tâche 1).
- Produces :
  - puce `@<modèle>` : menu « sur <machine> » (machines connectées qui annoncent `federation.v1`, « Automatique », « Cette
    machine » par défaut) ; le bloc devient « Délègue à : <agent>, modèle <modèle>, sur <machine> » et le guide dit au
    coordinateur de passer `--on <machine>` ; pastille de la teinte de la machine (jamais ambre) ; accessibilité : « sur
    mac-mini » lu avec la puce.
  - activité : une ligne d'un travailleur distant porte la machine et sa teinte (lue sur l'affectation miroir) ;
    « invérifiable » dit en mot.
  - guide `nyris-cli` et skill d'orchestration : `--on <hôte>|auto`, adresses `…@<hôte>`, « invérifiable », courrier
    relevé à la reconnexion.
- [ ] **Step 1 : tests rouges** : `delegation_chip_lists_federated_hosts` (faux démons : B avec `federation.v1`, C
  sans → B seul, plus « Automatique ») ; `delegation_block_names_machine` ; `activity_rows_carry_machine` ;
  `guide_mentions_on_and_addresses` ; `tests/federation.rs` : `delegated_worker_runs_on_named_host` (bloc lu par un faux
  coordinateur qui lance `worker-start --on b` → travailleur sur B).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-app -p nyris-cli -p nyris-daemon
  -- --test-threads=3 delegation_ activity_rows guide_mentions delegated_worker` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « délégation vers une machine : puce, guide, activité ».

### Task 5 : poursuivre un fil sur une autre machine (export, transfert, import, reprise)

**Files :** Create `crates/nyris-daemon/src/orch/federation/session_move.rs`, `crates/nyris-runtime/src/federation.rs`
; Modify `crates/nyris-daemon/src/{orch/federation/mod.rs,agents/sessions.rs,files/guard.rs,main.rs}` (J6b, J9a ;
purge du dossier de transfert), `crates/nyris-runtime/src/lib.rs`,
la sous-commande `agent` de la CLI (J8b), l'historique des sessions de l'app (J6e) et `crates/nyris-app/src/commands.rs`
; Test : `#[cfg(test)]` de `session_move.rs`, `federation.rs`, `tests/federation.rs`, `crates/nyris-cli/tests/agent.rs`
(nom à relire).

**Interfaces :**
- Consumes : `agent_sessions`, `ResumeSpec`, `resume_argv`, définitions d'agents de J6a (drapeau de reprise par fichier,
  nom à relire) ; `AgentResume` (J6b) ; `HostTransfer { start: TransferStart { from_host_id, from, to_host_id, to } }` (J11f T1, T10 :
  inventaire, gardes des deux côtés, morceaux de `CHUNK` = 1 Mio) ; `files::guard::{resolve, write_allowed}` (J9a) ;
  budget §5.7 (2 Gio, 20 Mio/s) ; `files.write_outside` refusé à distance (J11a2) ; `Hosts`, `link_of` (J11e T2) ;
  `OperationStarted/Progress/Done` (J3).
- Produces :
  - `session_move.rs` : `pub(crate) fn transcript_path(agent: &str, session_id: &str, home: &Path, cwd: &Path) ->
    Result<PathBuf, v1::Error>` (Claude : `~/.claude/projects/<cwd encodé>/<session_id>.jsonl` ; Codex : fichier
    `rollout-…-<session_id>.jsonl` sous `~/.codex/sessions/` ; autre agent → `session_import_unsupported` sauf si son
    adaptateur déclare la reprise par fichier ; formes à relire sur J6) ; `pub(crate) fn valid_session_id(id: &str) ->
    bool` (`[A-Za-z0-9-]{1,128}`) ; `pub(crate) fn rewrite_cwd(line: &str, from: &Path, to: &Path) -> String` (champ
    `cwd` des lignes JSON seulement, jamais le texte des messages) ; `pub(crate) const STAGED_DIR: &str =
    "agent-sessions";` (Écart 5).
  - `guard.rs` (J9a, Écart 8) : `pub(crate) fn transfer_root(home: &Path) -> PathBuf` (`<NYRIS_HOME>/transfer`, créé en
    0700) ; `write_allowed` admet une cible canonique sous `transfer_root` pour les genres et portées de l'Écart 8 ;
    `pub(crate) fn purge_transfer(home: &Path, now: SystemTime)` (fichiers de plus de 24 h).
  - bras 311 (`ControlHuman`, opération longue) : session inconnue → `not_found` ; agent non pris en charge →
    `session_import_unsupported` ; copie de la transcription vers `<transfert>/agent-sessions/<agent>/<session_id>.jsonl`.
  - bras 305 (`ControlHuman`) : `valid_session_id`, `staged_path` sous le dossier de transfert (sinon `path_invalid`) ;
    chemin de destination calculé par `transcript_path` avec le `cwd` de l'emplacement de `workspace_id` ; déjà
    présent → `already_exists` ; écriture par fichier voisin puis `rename`, `O_NOFOLLOW`, dossier parent canonique sous
    le dossier des sessions de l'agent (sinon `session_import_unsupported`) ; `cwd` réécrit ; reprise de J6 dans un
    nouvel onglet de l'espace ; rend son `terminal_id`. L'agent d'origine n'est pas touché.
  - `runtime/federation.rs` : `pub async fn continue_on(local: &Connection, source: &Connection, target: &Connection,
    req: ContinueOn) -> Result<String /* terminal_id */, ClientError>` (export, attente de `OperationDone`,
    `HostTransfer { start: TransferStart { from_host_id: source, from: <transfert>/agent-sessions/…, to_host_id:
    cible, to: même chemin relatif sous le dossier de transfert de la cible } }` envoyé au démon local, import ; J11m et
    J11n jouent le même ordre, la source tenant le rôle du démon local) ; `pub struct ContinueOn { pub agent: String, pub session_id: String, pub
    source_host: String, pub target_host: String, pub workspace_id: String }`.
  - app : « Poursuivre sur <machine>… » (palette, historique des sessions de J6e, menu de l'onglet d'agent) : choix de la
    machine et de l'espace (emplacements du projet sur la cible), progression, onglet ouvert sur la cible.
  - CLI : `nyris agent continue-on <machine> [--terminal <id> | --session <id>] [--workspace <id>]` (genre `cli` local :
    permis en local ; à travers `--host`, `ControlHuman` → sortie 3).
- [ ] **Step 1 : tests rouges** :
  - `session_move.rs` : `transcript_path_per_agent` ; `session_id_rules` (`../x`, `a/b`, vide → faux) ;
    `rewrite_cwd_only_cwd_field` (un message qui contient le chemin source reste inchangé).
  - `tests/federation.rs` (A, B ; faux Claude de J6) : `agent_session_import_claude` (§9 : session de A poursuivie sur B
    → transcription écrite à l'endroit attendu sous le `HOME` de B, `cwd` réécrit vers l'emplacement de B, faux Claude
    relancé avec `--resume <id>`, l'onglet de A vit toujours) ; `session_import_path_confined` (`session_id` piégé,
    `staged_path` hors du dossier de transfert, lien symbolique dans le dossier des sessions → refus, rien écrit) ;
    `session_import_unsupported_agent` ; `continue_on_needs_human_kind` (pair ou `cli` distante → refusé ; app par
    tunnel → accepté) ; `continue_on_frames_under_16mib` (transcription de 40 Mio → passée par morceaux, aucune trame
    > 16 Mio) ; `transfer_root_only_exception` (écriture distante sous `<NYRIS_HOME>/transfer/` → admise ; à côté, dans
    `<NYRIS_HOME>/link/` ou ailleurs en absolu → refusée ; appareil `read` ou pair → refusé) ;
    `transfer_root_purged_24h`.
  - CLI : `agent_continue_on_json`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-runtime -p
  nyris-cli -- --test-threads=3 transcript_path session_id_rules rewrite_cwd agent_session_import session_import
  continue_on transfer_root agent_continue_on` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « poursuivre un fil sur une autre machine ».

### Task 6 : skills et MCP par machine (`install --host`, `skills copy`, sélecteurs)

**Files :** Create `crates/nyris-daemon/src/skills/copy.rs` ; Modify `crates/nyris-daemon/src/skills/mod.rs` (J8c),
`crates/nyris-cli/src/skills.rs` (J8c), les pages Skills (J8c) et Serveurs MCP (J8d) de l'app (chemins à relire) ;
Test : `#[cfg(test)]` de `copy.rs`, `tests/federation.rs`, `crates/nyris-cli/tests/skills.rs`.

**Interfaces :**
- Consumes : transaction de J8c (`SkillPlan`, `SkillApply { plan, digest }`, empreinte, `--approve`) ; `McpList` et
  `nyris mcp list|add|rm|check` (J8d) ; `FileRead` et `DirList` (J9) par `hosts::remote::call` ; interdits de lecture
  (J11a2) ; dossier de transfert (tâche 5, Écart 8) et `HostTransfer` (J11f T10) ; `--host` global (J11b T8, `host_opt::connect`).
- Produces :
  - `nyris --host <h> skills install …` : la transaction de J8c tourne sur l'hôte (plan et empreinte calculés par lui) ;
    `--approve` à travers un tunnel `cli` → sortie 3, plan et empreinte imprimés, « Confirmez dans l'app ou sur le
    téléphone » (§5.11 ; `--approve` garde son sens en local).
  - `copy.rs` : bras 304 (`Control`) : la skill est lue sur `from_host` (dossier de la skill seulement, interdits
    appliqués : un fichier interdit → `forbidden_path`, rien copié ; budget §5.7 → `transfer_too_large`), déposée dans
    le dossier de transfert de `to_host`, puis le `SkillPlan` de J8c est calculé **sur `to_host`** avec ce dossier pour
    source et rendu (Écart 6) ; l'application est `SkillApply` sur `to_host`.
  - CLI : `nyris skills copy <nom> --from <h1> --to <h2> [--scope global|project] [--project <p>] [--approve] [--json]`
    : affiche le plan ; `--approve` depuis la CLI → sortie 3 sauf si `--to` est la machine locale (alors J8c local).
  - app : sélecteur de machine des pages Skills et Serveurs MCP (le `Link` de l'hôte choisi) ; « Copier vers… » sur une
    skill ; « Appliquer » sur un plan d'une autre machine passe par le tunnel de l'app (genre `desktop`).
  - `nyris --host <h> mcp list|add|rm|check` : J8d sur l'hôte, sans changement (vérifié).
- [ ] **Step 1 : tests rouges** :
  - `tests/federation.rs` : `install_host_plans_on_host` (empreinte calculée par B ; `--approve` par CLI → 3) ;
    `skill_copy_between_hosts` (B → C : plan de C rendu ; `SkillApply` par l'app de test par tunnel → skill installée
    sur C, pas sur A) ; `skill_copy_forbidden_file_fails` (lien symbolique vers `~/.ssh/id_ed25519` dans la skill →
    `forbidden_path`) ; `mcp_list_host` (`McpList` sur B par `--host`).
  - `cli/tests/skills.rs` : `skills_copy_cli_exit_3` ; `skills_copy_json_plan`.
  - app : `skills_page_machine_selector` (faux démons : liste de B montrée quand B est choisi).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -p nyris-app
  -- --test-threads=3 install_host_plans skill_copy mcp_list_host skills_copy skills_page_machine` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; porte Windows.
- [ ] **Step 5 :** commit « skills et MCP par machine, nyris skills copy ».

### Task 7 : `--host` partout, `nyris host list|name|rm|test`, `nyris mcp-server`

**Files :** Create `crates/nyris-cli/src/mcp_server.rs`, `crates/nyris-cli/tests/{mcp_server.rs,host_all.rs}` ; Modify
`crates/nyris-cli/src/{main.rs,host.rs,host_opt.rs}` (J11f T11, J11b T8), `agent-context` et le guide `nyris-cli` (J8a) ; Test : ces fichiers,
`crates/nyris-cli/tests/fixtures/agent-context.json` (régénéré).

**Interfaces :**
- Consumes : option globale `--host <sélecteur>` (alias `--environment`), `host_opt::{resolve, connect}`,
  `selector_ambiguous` (J11b T8) ; verbes SSH de `nyris host` (`crates/nyris-cli/src/host.rs`, J11f T11) ; `RemoteHostList`, `RemoteHostUpdate { nickname | forget }` (J11b) ;
  `GetStatus` ; requêtes de J3 (`ProjectList`), J6 et J8b (`AgentStatesGet`, `TerminalList`, `ChatList`, `agent send`
  par `AgentMessage`, `agent wait`), J7 (`ChatSend`), J10c (activité), J10b (`WorkerStart`) ; encadré « Contenu non
  fiable » (J8).
- Produces :
  - `main.rs` : `--host` et son alias `--environment` existent (J11b T8) ; J11h vérifie « partout » par un test qui
    parcourt l'arbre de `clap` : chaque sous-commande qui ouvre une connexion passe par `host_opt::connect` ; les
    commandes purement locales (`agent-context`, `profile`, `serve`, `pair`, `bridge`, `askpass`) refusent `--host` (sortie
    2, « --host ne s'applique pas à <commande> »).
  - `host.rs` : `nyris host list [--json]` (toutes les sortes du registre : appairés, SSH, WSL, environnements ; état,
    chemin, version, capacités), `host name <h> <surnom>` (`RemoteHostUpdate { nickname }`), `host rm <h> [--yes]`
    (`RemoteHostUpdate { forget }`, destructif : `--yes` exigé hors humain, sortie 3 sinon), `host test <h>` (tunnel
    ouvert, `GetStatus`, aller-retour en ms, capacités) ; hôte hors ligne → `host_offline`, sortie 1.
  - `mcp_server.rs` : `nyris mcp-server [--host <h>]` : JSON-RPC 2.0 sur stdio, un message par ligne ; `initialize`
    (version de protocole `2025-06-18`, à relire contre la spec MCP en vigueur ; `serverInfo { name: "nyris", version
    }`, capacité `tools`), `notifications/initialized`, `tools/list`, `tools/call` ; outils : `list_machines`,
    `list_workspaces`, `list_agents`, `list_threads`, `launch_agent { workspace_id, agent, prompt?, model? }`,
    `send_message { target, text }`, `read_activity { since_ms? }`, `wait_event { target, timeout_ms ≤ 600 000 }` ;
    connexion au démon en `ClientKind::Cli` (genre `cli`, jamais de geste humain : `launch_agent` en accès complet →
    erreur d'outil `human_required` « Confirmez dans l'app ou sur le téléphone ») ; textes d'agents et de tickets rendus
    dans l'encadré « Contenu non fiable » ; aucun journal sur stdout (stderr seulement) ; `--host` ouvre le tunnel une
    fois au démarrage. Step 0 : si J8 a posé un serveur MCP de Nyris, ce fichier l'étend à `--host` au lieu d'en écrire
    un (§5.25).
  - `agent-context` et guide `nyris-cli` : `--host`, `--environment`, `nyris host …`, `worker-start --on`, adresses
    `…@<hôte>`, `nyris mcp-server` (déclaration dans Claude Code et Codex : `claude mcp add nyris -- nyris mcp-server`).
- [ ] **Step 1 : tests rouges** :
  - `cli/tests/host_all.rs` : `every_cli_command_honours_host` (arbre de `clap`) ; `local_commands_refuse_host` ;
    `environment_alias_and_subcommand` ; `host_list_all_kinds` (texte et `--json`) ; `host_test_reports_caps` ;
    `host_rm_needs_yes` ; `host_offline_exit` (`--host` vers un hôte hors ligne → `host_offline`).
  - `cli/tests/mcp_server.rs` : `mcp_server_stdio_tools` (§9 : `initialize`, `tools/list` → les huit outils ;
    `list_machines` → machines du registre ; `launch_agent` → agent lancé, identifiant rendu ; `send_message` → texte
    reçu par le faux agent, encadré) ; `mcp_server_no_human_gesture` (accès complet → erreur `human_required`, rien
    lancé) ; `mcp_server_host` (`--host b` → espaces de B) ; `mcp_server_stdout_only_jsonrpc` (chaque ligne de stdout
    est un JSON-RPC valide).
  - `agent_context_mentions_host` (fixture régénérée, diff relu).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-cli -- --test-threads=3
  every_cli_command local_commands environment_alias host_ mcp_server agent_context_mentions` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes.
- [ ] **Step 5 :** commit « CLI : --host partout, nyris host pour tous les hôtes, nyris mcp-server ».

### Task 8 : bout en bout, notices, `features.md`

**Files :** Create `crates/nyris-daemon/tests/federation_e2e.rs` ; Modify `THIRD_PARTY_NOTICES.md`, `docs/features.md`
; Test : `tests/federation_e2e.rs`, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces : un scénario qui suit le « Livré », démons A (coordinateur), B et C.
- [ ] **Step 1 : test `j11h_end_to_end`** : coordinateur sur A ; `worker-start --on b` et `--on auto` (C moins chargé) ;
  courrier dans les deux sens, en-têtes « sur b », « sur c » ; C coupé → affectations `unverifiable`, rien arrêté ;
  reconnecté → courrier relevé une fois, état relu ; accès complet demandé sur B → carte, approuvé par l'app de test par
  tunnel → lancé ; session de Claude de A poursuivie sur B (onglet sur B, l'original vit) ; skill copiée de B à C et
  appliquée par l'app ; `nyris --host c mcp list` ; `nyris mcp-server --host b` liste les espaces de B.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon --test federation_e2e -- --test-threads=3` → PASS (sinon corriger la tâche
  en cause, pas le test).
- [ ] **Step 3 :** `THIRD_PARTY_NOTICES.md`, section Orca (MIT, `aa011193`) : travailleurs sur un autre serveur
  (`src/cli/orchestration/`), option d'hôte et sélecteurs de la CLI (`src/cli/hosts/`), skills d'un hôte à l'autre
  (`src/main/skills/`). `docs/features.md` : table « Lignes » de ce plan (`[x]` et `[~]` avec leur renvoi).
- [ ] **Step 4 :** suite complète une fois : build du démon et du pty-host, `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10
  cargo test -j 3 --workspace -- --test-threads=3`, clippy du workspace, porte Windows, `cargo fmt --all --check` →
  verts.
- [ ] **Step 5 :** commit « J11h : bout en bout, notices, features.md ».

**Vérification manuelle (propriétaire, non faite par les agents) :** le portable et le Mac mini appairés ; depuis un
Claude du portable, `nyris orchestration worker-start --agent codex --on mac-mini --keep-open` : un onglet Codex
s'ouvre dans l'espace du projet sur le Mac mini (barre de gauche, section du Mac mini) ; le portable en veille pendant
que Codex écrit son rapport : au réveil, le courrier arrive au coordinateur, en-tête « sur mac-mini » ; « Poursuivre sur
mac-mini… » sur un fil de Claude : le fil reprend sur le Mac mini avec son historique ; `claude mcp add nyris -- nyris
mcp-server` puis demander à Claude Code « liste mes machines Nyris ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| « Poursuivre sur <machine> » et sélecteur de machine des skills et MCP sur les téléphones | J11m, J11n |
| Point MCP HTTP avec OAuth pour un client hébergé (ChatGPT) | §14 Q8 (non construit sans décision) |
| `mcp connect|env|exec`, `skills share`, artefacts | leur spec J8 ou J14 |
| Fédération entre deux coordinateurs (une exécution répartie sur plusieurs machines de coordinateurs) | hors J11 (non demandé) |

## Self-review

- **Couverture de la spec** : §5.25 Pair → 1 ; travailleurs sur une autre machine, `on_host`, adresses, courrier relevé
  → 2 ; consentement, `unverifiable` → 3 ; délégation « sur <machine> » → 4 ; poursuivre un fil (R22) → 5 ; skills entre
  machines → 6 ; MCP par machine → 6 ; CLI `--host` partout, `nyris host` → 7 ; agents extérieurs, `nyris mcp-server` →
  7 ; §5.10 portée `peer`, interdits pour `SkillCopy` → 1, 6 ; §5.11 récapitulatif (plan de skill, accès complet,
  commandes humaines) → 3, 5, 6, 7 ; §5.29 lignes J11h (`orchestration worker-start --on`, `skills install --host`,
  `skills copy`, `agent continue-on`, `mcp-server`, `host list|name|rm|test`) → 2, 5, 6, 7 ; §5.30 (colonnes des
  affectations, `coordinator_device`) → 1, 2 ; §5.32 « Poursuivre sur… » → 5. Tests du §9 de J11h :
  `federation_worker` (2), `federation_mailbox_offline` (2), `agent_session_import_claude` (5),
  `mcp_server_stdio_tools` (7) ; CLI : verbes en texte et JSON (2, 5, 6, 7), `--host` hors ligne → `host_offline` (7).
- **Types** : `peer_delegation`, `admit` (T1) repris en T2, T3 ; `PeerLinks`, `split_host` (T2) en T3, T4 ;
  `WorkerStart.on_host`, `Worker.host_id` (T1) en T2, T4 ; `transcript_path`, `continue_on` (T5) repris par J11m et
  J11n ; `MailboxBatch` (T1) en T2. Consommés de J11e : `Hosts`, `link_of`, `pick_auto`, `hosts::remote::{session,
  call, delegation_of}`, `HOST_TONES`, `remote_project_id`, `HostPressureWatch` (noms du plan J11e du 2026-12-28).
  Noms de J10 tous marqués « à relire sur J10 fusionné » et relus en Step 0 de la tâche 1.
- **Review Focus** : six scénarios, chacun avec sa tâche et son test.
- **Proportion** : signatures, valeurs, ordres de contrôle et assertions ; aucun corps de fonction.
