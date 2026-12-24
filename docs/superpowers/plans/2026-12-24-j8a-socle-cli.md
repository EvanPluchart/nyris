# J8a — Socle de la CLI et relais d'interface : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J8 compte cinq plans, **J8a → (J8b ∥ J8c) → (J8d ∥ J8e)** (spec §7). **J8a** (ce plan, 13 tâches)
part de `j3-projets` **après la fusion des six plans J7** (et donc de J3d, J4, J5, J6). Il pose le socle commun :
- les contrats `cli.proto` et `extend.proto`, la table des numéros de tout J8 et la migration `0013` de tout J8 ;
- les terminaux marqués, la garde de la frappe venue de la CLI et l'identité de l'appelant, décidée par le démon
  (pid du pair au socket, ascendance, terminal de contrôle) et jamais par la parole du client, et la confirmation
  humaine faite dans l'app plutôt que dans le terminal (voir « Règles du coordinateur ») ;
- l'option globale `--json`, les erreurs JSON, les codes de sortie, le test « un humain répond », `--yes`,
  `--approve` et l'accès complet ;
- les sélecteurs d'espace et `WorkspaceResolve` ;
- le relais `AppCommand` (démon, app, garde du focus) ;
- `nyris open`, `nyris status` enrichi, `NYRIS_CLI` dans les terminaux et les chats ;
- `nyris agent-context`, la sous-commande `skills` vide et le chargeur des guides ;
- `nyris diagnostics memory`.

**Goal :** à la fin de J8a, `nyris open`, `nyris status --json`, `nyris diagnostics memory` et `nyris agent-context`
marchent ; toute commande accepte `--json` et rend une erreur JSON stable avec un code de sortie stable ; un agent ne
peut ni confirmer une suppression sans `--yes`, ni installer sans `--approve`, ni accorder l'accès complet ; un relais
du démon ouvre un espace, un diff ou un chat dans l'app sans voler le focus.

**Architecture :**
- **Protocole** : `proto/nyris/v1/cli.proto` (blocs J8a, J8b), `proto/nyris/v1/extend.proto` (vide, sections J8c à
  J8e), tous deux importés par `daemon.proto`. Capacité `app.command.v1` (`CAP_APP_COMMAND`).
- **Runtime** : `nyris-runtime/src/selector.rs` (sélecteurs, pur), `nyris-runtime/src/windows.rs` (document
  `ui.windows`, sorti de l'app), `nyris-runtime/src/proc.rs` (J6a) gagne la mémoire et les descendants d'un pid.
- **Démon** : `app_relay.rs` (registre des clients de bureau, commandes en vol), `diagnostics.rs`,
  `projects/resolve.rs`, `terminals/guard.rs` (marque « agent », garde de la frappe).
- **CLI** : `crates/nyris-cli/src/{output.rs,consent.rs,select.rs,relay.rs,open.rs,agent_context.rs,guide.rs,
  skills.rs,diagnostics.rs}`, `build.rs` (guides embarqués), dossier `guides/` (vide en J8a).
- **App** : `crates/nyris-app/src/app_command.rs` (exécuteur, garde du focus), `dock.rs` (demande d'attention).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, `clap` 4.6.10 (derive), `serde_json`,
`uuid` 1, `libc` 0.2, `std::io::IsTerminal`, gpui `=0.3.0`, gpui-kit `1.0.0`, `objc2-app-kit` 0.3.2 (déjà là par J6c).
**Aucun crate nouveau** (spec §3) ; pas d'`insta` : les goldens se régénèrent par variable d'environnement.

**Spec :** `docs/superpowers/specs/2026-12-24-j8-skills-mcp-cli-design.md`. Sections utilisées : §2 objectif 1 ; §3
en entier ; §4 « Commandes d'interface depuis la CLI » ; §5.1 ; §5.2 en entier (dont « Accès complet ») ; §5.3 ; §5.4 ;
§5.8 « Un fichier de guide par plan » (chargeur et test seulement) ; §5.15 ; §5.16 ligne J8a et codes ; §5.19 lignes
CLI ; §6 lignes J8a ; §7 « J8a » ; §8 l. 445, 449, 450, 483, 495 et J10 l. 549 ; §9 décisions 2, 3, 4, 5, 5 bis, 6, 7,
19, 22. Contrôle du constructeur : `.superpowers/sdd/j8-spec-builder-check.md` (Q3, Q4, Q5, Q6, Q13, Q14). Plan modèle :
`2026-12-24-j7a-socle-chat.md`.

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local donné au dispatch :
`src/cli/workspace-selection/workspace-selector.ts` (formes des sélecteurs), `src/cli/output/cli-exit-code.ts`
(sortie 3), `src/cli/specs/core.ts` (`open`, `status`), `src/cli/specs/introspection.ts` (`agent-context`),
`src/cli/specs/file.ts` (règle « sans changer ce que vous regardez »), `skills/orca-cli/SKILL.md`
(`runtime_access_denied`). Chaque fichier qui reprend une forme le dit dans son en-tête ; notices en tâche 13.

**Écart de numérotation avec la spec §7 :** les tâches 3 et 4 de la spec (sélecteurs, socle) sont échangées, car le
sélecteur côté CLI rend ses erreurs par `Failure` ; les tâches 3 (terminaux marqués, garde de la frappe), 4 (identité
du pair) et 9 (confirmation par l'app) sont ajoutées par les règles du coordinateur. Correspondance : plan 1 = spec 1,
2 = 2, 3 = neuf, 4 = neuf, 5 = spec 4, 6 = spec 3, 7 = 5, 8 = 6, 9 = neuf, 10 = 7, 11 = 8, 12 = 9, 13 = 10.

## Numéros de tout J8 (table fixe, reprise telle quelle par J8b à J8e)

Points de départ, relevés dans les plans J4 à J7 et `j7-preflight.md` (S1, S2) puis vérifiés par recherche dans
tous les plans : `Request` 146 (J7f finit à 145), `Response` 73 (J7d finit à 72), `Event` 24 (J7a a 23), migration
`0013` (J7a a `0012`), `Status` 9 (J4a a 7–8), `TerminalCreate` 21 et `TerminalInfo` 27 (J7f a 19–20 et 25–26),
`OperationResult` 10 (J7f a 9), `ReviewNote` 12 (J5b a 1–11 ; J6e n'ajoute qu'une valeur de `state`), `CleanupPlan` 6
(J5e a 1–5), `HelloAck` 5, `HostHello` 5 (1–4), `Project` 16 (J3d 13, J5d 14, J6 15 ;
J7 n'ajoute aucun champ, seulement des colonnes).

| Message ou ressource | J8a | J8b | J8c | J8d | J8e | Libre après J8 (J9a part de là) |
|---|---|---|---|---|---|---|
| `Request` (oneof de `daemon.proto`) | 146–151 | 152–157 | 158–165 | 166–175 | 176–191 | 192 |
| `Response` (oneof) | 73–76 | 77–79 | 80–83 | 84–87 | 88–92 | 93 |
| `Event` (oneof) | 24–25 | — | 26–27 | 28–29 | 30–31 | 32 |
| `Status` (`daemon.proto`) | 9 `app_connected`, 10 `pty_host_pid`, 11 `pty_host_version` | — | — | — | — | 12 |
| `HostHello` (`pty_host.proto`) | 5 `pid`, 6 `version` | — | — | — | — | 7 |
| `TerminalInfo` (`terminal.proto`) | 27 `agent_marked` | — | — | — | — | 28 |
| `TerminalInput` (`terminal.proto`) | 3 `caller_human` | — | — | — | — | 4 |
| `HelloAck` (`daemon.proto`) | 5 `caller_terminal_id`, 6 `caller_human_possible`, 7 `caller_tty_trusted` | — | — | — | — | 8 (J11 : `link`) |
| `TerminalCreate` | — | 21–22 (réserve : `term new --command`, `--focus`) | — | — | — | 23 |
| `ReviewNote` (`git.proto`) | — | 12 `replies` | — | — | — | 13 |
| `CleanupPlan` (`upkeep.proto`) | — | 6 `last_run_at`, 7 `next_run_at` | — | — | — | 8 |
| `OperationResult` (`worktree.proto`) | — | — | — | 10 `mcp_check` | — | 11 |
| `AppCommand` (`cli.proto`, créé par J8a ; champs et variantes du `oneof`) | 1–12 | 13–16 | 17–18 | 19–20 | 21–22 | 23 (J9b : `open_file`) |
| Autres messages et enums que J8a crée dans `cli.proto` | 1–9 | — | — | — | — | 10 |
| Messages créés par J8b (`cli.proto`) | — | les siens, en entier | — | — | — | — |
| Messages créés par J8c (`extend.proto`) | — | — | 1–19 | — | 20–29 (source `plugin`, J8e T7) | 30 |
| Messages créés par J8d (`extend.proto`) | — | — | — | 1–19 | 20–29 (« Des plugins », J8e T8) | 30 |
| Messages créés par J8e (`extend.proto`) | — | — | — | — | les siens, en entier | — |
| `Project`, `Workspace`, `WorkspaceUpdate`, `WorkspaceCreate`, `AgentHookEvent`, `AgentSeen` | aucun | aucun | aucun | aucun | aucun | 16, 54, 26, 23, 26, 3 |
| Migration | `0013_extend.sql` : toutes les tables de J8 et `terminals.agent_marked` | aucune | aucune | aucune | aucune | `0014` |
| Capacité | `app.command.v1` (`CAP_APP_COMMAND`) | `cli.v1` | `skills.v1` | `mcp.v1` | `plugin.v1` | — |

**Requêtes, réponses et événement de J8a :** `Request` 146 `app_command_send`, 147 `app_command_done`, 148
`workspace_resolve`, 149 `diagnostics_get`, 150 `human_prompt_hold`, 151 `human_confirm` ; `Response` 73 `app_command_result`, 74
`workspace_resolved`, 75 `diagnostics`, 76 `human_confirmed` ; `Event` 24 `app_command` (25 libre).

**Règles de la table :**
- Une case vide n'ajoute rien à ce message. Un plan qui manque de place dans son bloc s'arrête et le signale ; il ne
  déborde jamais sur le bloc d'un autre.
- Dans `cli.proto` et `extend.proto`, chaque plan écrit ses messages et ses champs dans une section commentée
  « J8x » à la fin du fichier ou du message. Deux plans parallèles ne touchent donc pas les mêmes lignes. Les `import`
  s'ajoutent en tête par ordre alphabétique ; deux ajouts identiques se fondent à la fusion.
- Si un plan amont a pris l'un de ces numéros à sa fusion, la tâche 1 renumérote à la valeur libre suivante et met à
  jour cette table **avant tout le reste**, dans ce fichier.
- Les specs J9 et J10 partent de la colonne « Libre après J8 ».

## Règles du coordinateur (spec §5.2 « Terminaux marqués » et « Taper à la place de l'humain », 5 bis)

0. **Le démon décide qui appelle ; la parole du client ne compte jamais.** À chaque connexion locale, il lit le pid
   du pair au socket, refuse un uid autre que le sien, remonte l'ascendance du pair (64 niveaux au plus, heure de
   départ de chaque pid comparée contre la réutilisation) et en tire : le terminal hébergé dont le pair descend
   (`NYRIS_TERMINAL_ID` ignoré), la présence d'un agent connu parmi les ancêtres, et le genre effectif (`Desktop`
   gardé seulement pour le binaire de l'app à côté du démon, hors de tout terminal hébergé ; sinon `Cli`). Le test
   humain de la CLI (terminaux, `--json`, `CLAUDECODE`, `CODEX_SANDBOX*`) n'est qu'une condition de plus.
   Propriétaire : **tâche 4**. *Coût* : une app lancée depuis un terminal de Nyris (`cargo run -p nyris-app`) est une
   CLI pour le démon (pas de relais, terminaux marqués) ; on la lance par `nyris open` ou le Dock.
1. **Le test « un humain répond » échoue toujours dans un terminal marqué.** Le démon marque
   (`terminals.agent_marked`, `TerminalInfo.agent_marked`, jamais effacé) tout terminal ouvert par une connexion dont
   le genre effectif n'est pas `Desktop` (`term new` ; `term split` en J8b ; coéquipiers et travailleurs en J10), et
   tout terminal où J6 a vu un agent depuis son ouverture. *Coût* (spec) : un terminal ouvert par `nyris term new`
   tapé à la main ne pose jamais de question. Le démon refuse le test humain (`HelloAck.caller_human_possible` faux)
   quand le pair descend d'un terminal marqué ou d'un terminal où J6 voit un agent actif, quand un ancêtre est un
   agent connu, quand son pid est illisible, ou (Linux) quand l'ascendance atteint le pty-host, devenu
   `PR_SET_CHILD_SUBREAPER` : un orphelin d'un terminal hébergé y est rattaché. Il refuse en plus la confiance au
   terminal (`HelloAck.caller_tty_trusted` faux) quand le terminal de contrôle du pair ou l'un de ses fd 0, 1 et 2 est
   l'esclave d'un PTY hébergé (comparaison par périphérique `rdev`), sur tous les systèmes. Propriétaires :
   **tâches 3 et 4** (démon), **tâche 5** (CLI).
2. **`term send` est refusé (`term_send_refused`, sortie 1) à un appelant qui ne passe pas le test humain quand le
   terminal visé attend une question de Nyris ou que J6 y voit `blocked{permission}`.** La CLI qui pose une question
   le déclare par `HumanPromptHold {}` : le démon tient le terminal **du pair**, le temps de la connexion. Le champ
   `terminal_id` de la spec est retiré : le démon ne le croirait pas. `term send` déclare le résultat de son test
   (`TerminalInput.caller_human`), que le démon ne retient qu'avec son propre verdict. La garde ne lit que de la
   mémoire du démon (aucune inspection, aucun délai) et ne s'applique pas à une connexion `Desktop` effective.
   Propriétaires : **tâche 3** (tenues, garde), **tâche 5** (CLI).
3. **`agent send`** appartient à **J8b, tâche 10** (spec §5.5, « `agent launch|…|send|wait` »). Ce que J8b doit y
   mettre : appelant classé par `consent::human` (tâche 5) et `ConnHandle.peer` (tâche 4) ; refus `term_send_refused`
   par `guard::input_refused` (tâche 3) vers un terminal tenu ou en `blocked{permission}` ; venu d'un agent,
   l'encadré « Contenu non fiable » toujours posé vers un agent en accès complet ou en `bypassPermissions` ; d'un
   agent, il n'atteint que sa propre exécution (`not_in_run` sinon) à la fusion de J10a, qui porte cette règle. J8a
   ne livre pas `agent send`.
   **Amendement (J10)** : la spec J10 (décision 26, *Coût* : « `agent send` reste ») borne par `not_in_run` le seul
   courrier `orchestration send`, pas `agent send`. J10a n'ajoute à `agent send` que l'en-tête d'expéditeur ; l'encadré
   vers un agent en accès complet et le refus `term_send_refused` restent ceux de J8b.

4. **L'app confirme, pas le terminal.** Quand une fenêtre de l'app est ouverte, la CLI ne pose jamais la question dans
   le terminal : elle envoie l'action exacte au démon (`HumanConfirm { action }`, `Request` encodé), qui en calcule
   l'empreinte, en rédige lui-même le résumé en français (jamais repris du client) et pousse `AppCommand
   ConfirmHuman { digest, summary }` à l'app. L'app montre une fenêtre modale ; seul un clic ou une touche réels dans
   cette modale comptent. Le démon lie le oui à l'empreinte et à la connexion (`Confirmations`, usage unique, 5 min) :
   la requête qui suit n'est exécutée par un appelant qui exige la preuve que si son empreinte recalculée est celle du
   oui (contre le TOCTOU). La question dans le terminal n'est que le repli **sans fenêtre de l'app**, et seulement
   avec `caller_human_possible` **et** `caller_tty_trusted` ; dans un terminal de Nyris, app fermée, elle n'est donc
   jamais posée (sortie 3 : `--yes`, ou ouvrir l'app). Les contrôles locaux de la CLI et `caller_human_possible`
   restent la porte de la modale (un agent qui obéit à ses consignes ne fait pas surgir de modale). Le téléphone de
   J11 confirme la même empreinte (biométrie et clé humaine) par ce même point. Propriétaire : **tâche 9**. *Coût* :
   une question coûte un aller-retour vers l'app ; l'humain répond dans l'app, pas dans son terminal.

**Ce qui reste ouvert** (noté par `// ponytail:` en tête de `peer.rs` et de `app_command.rs`) :
- **Code natif du même utilisateur.** Un programme natif qui tourne sous l'uid de l'utilisateur avec la permission
  Accessibilité de macOS (ou l'équivalent ailleurs) peut piloter n'importe quelle interface, modale comprise. La garde
  arrête les agents qui suivent des consignes, pas un code natif malveillant. Pour J12 (« computer use ») : Nyris ne
  prête jamais sa propre autorisation TCC / Accessibilité aux processus de ses terminaux ; J12 pilote l'écran depuis
  un assistant séparé.
- **Repli sans app.** Hors de Nyris (Terminal.app), app fermée, un agent qui se détache (`setsid`, `script`) et retire
  `CLAUDECODE` passe encore la question du terminal ; sous macOS aucun sous-moissonneur ne retient ses orphelins.
- Plus petit : un agent hors de tout terminal de Nyris sous un binaire renommé (ou un `node` sans marqueur connu) ;
  sous Windows, l'`argv` d'un autre processus n'est pas lu (agents `node` reconnus par le seul nom de l'exécutable) ;
  un démon de debug lancé par un agent avec `TMPDIR` choisi lit des `test-seams` posés par lui (son démon à lui, pas
  celui de l'utilisateur).

## Carte du parallélisme

Ordre : **(1 → 2) → (voie D : 3 → 4 → 6 → 7 → 12d ∥ voie C : 5 → 10 → 11 → 12c) → 8 → 9 → 13.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2 | `proto/nyris/v1/{cli.proto,extend.proto,daemon.proto,terminal.proto,pty_host.proto}`, `nyris-protocol/{build.rs,src/lib.rs}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{server.rs,db.rs}`, `migrations/0013_extend.sql`, `nyris-daemon/tests/db.rs` |
| 2 | **D** (démon, runtime) | 3, 4, 6, 7, 12 (démon) | `nyris-runtime/src/{endpoint.rs,agents.rs}`, `nyris-daemon/src/{peer.rs,terminals/{mod.rs,guard.rs},agents/mod.rs,app_relay.rs,diagnostics.rs,projects/{resolve.rs,mod.rs},server.rs,pty_host.rs,lib.rs}`, `nyris-runtime/src/{selector.rs,proc.rs,lib.rs}`, `nyris-pty-host/src/server.rs`, `nyris-daemon/tests/{common/mod.rs,peer.rs,terminals.rs,app_relay.rs,projects.rs}` |
| 2 | **C** (CLI) | 5, 10, 11, 12 (CLI) | `nyris-cli/{build.rs,Cargo.toml,src/*,guides/,tests/*}` |
| 3 | **A** (app) | 8, puis 9 (app, démon, CLI) | `nyris-runtime/src/windows.rs`, `nyris-app/src/{app_command.rs,windows/*,daemon_link.rs,dock.rs,main.rs,diff/mod.rs,chat/mod.rs,usage/stats_view.rs}` |
| 4 | seule | 13 | bout en bout, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- **Plafond machine** : deux agents lourds au plus. Les voies D et C vont ensemble, chacune dans son worktree et son
  `target/` ; l'app (voie A) passe après leur fusion, sur faux démon. Exécution pilotée par sous-agents : un seul
  implémenteur à la fois suffit ; l'ordre ci-dessus vaut alors tel quel, en série.
- Dépendances croisées : la tâche 6 (sélecteur CLI) prend `Failure` de la tâche 5 ; la tâche 5 lit
  `TerminalInfo.agent_marked` (tâches 1 et 3) ; la tâche 10 lit `Status.app_connected` (tâche 7) ; la tâche 12 lit
  `HostHello.pid` (tâche 4) et `AppRelay::app_pids` (tâche 7) ; les tâches 3, 5 et 7 lisent `ConnHandle.peer` et le
  genre effectif (tâche 4 ; avant elle, `PeerIdentity::unknown()` ferme tout). En série dans l'ordre 1 à 13, aucune
  ne manque.

**Fichiers que J8a crée :**
- protocole : `proto/nyris/v1/{cli.proto,extend.proto}` ;
- runtime : `crates/nyris-runtime/src/{selector.rs,windows.rs}` ;
- démon : `crates/nyris-daemon/src/{app_relay.rs,confirm.rs,diagnostics.rs,peer.rs,projects/resolve.rs,terminals/guard.rs}`,
  `crates/nyris-daemon/migrations/0013_extend.sql`, `crates/nyris-daemon/tests/{app_relay.rs,peer.rs}` ;
- CLI : `crates/nyris-cli/build.rs`, `crates/nyris-cli/src/{output.rs,consent.rs,select.rs,relay.rs,open.rs,
  agent_context.rs,guide.rs,skills.rs,diagnostics.rs}`, `crates/nyris-cli/tests/{agent_context.rs,e2e.rs}`,
  `crates/nyris-cli/tests/fixtures/{agent-context.json,guides/bad.md}` ;
- app : `crates/nyris-app/src/{app_command.rs,confirm_modal.rs}`.

## Global Constraints

Repris de la spec, mot pour mot pour ce qui touche J8a.

**Protocole**
- **Numéros** : la table ci-dessus.
- « **Protocole additif**, deux fichiers neufs importés par `daemon.proto` : `proto/nyris/v1/cli.proto` (relais
  d'interface, résolution des sélecteurs, réponses aux notes, recherche de références) et `proto/nyris/v1/extend.proto`
  (skills, MCP, plugins). » Capacité de J8a : « `app.command.v1` (J8a) : relais des commandes d'interface, résolution
  des sélecteurs, diagnostics ».
- « Un client sans ces capacités ne voit rien de nouveau. La CLI face à un démon plus ancien refuse la commande avec
  « Ce démon ne gère pas <capacité> : l'arrêter (nyris daemon stop) pour lancer la version installée ». »
- Messages du démon en anglais (convention), texte français côté CLI.

**Sortie de la CLI**
- `--json` global (`#[arg(global = true)]`), accepté partout ; « les sorties JSON actuelles (`{"terminal_id": …}`,
  `{"project_id": …, "already_known": …}`) ne changent pas » ; « pas d'enveloppe `result` » ; « champs ajoutés
  seulement, jamais renommés ni retirés ; un changement de forme est une nouvelle commande ».
- Erreurs : « Texte français sur stderr (existant). Avec `--json`, stderr reçoit `{"error": {"code":
  "workspace_ambiguous", "message": "…", "candidates": […]}}` ; stdout reste vide. » « Les erreurs d'usage de clap
  (sortie 2) restent en texte, même avec `--json`. »
- Codes de sortie : « 0 réussi, 1 échec, 2 usage (clap), 3 approbation ou confirmation humaine requise (toute forme),
  124 seulement pour le `--timeout` d'une commande `wait` ; un délai interne de la CLI (`REQUEST_TIMEOUT`, 5 s) sort
  avec 1 et `daemon_timeout` ».
- Codes d'erreur de J8a : `app_unavailable`, `selector_not_found`, `selector_ambiguous`, `confirmation_required`,
  `plan_approval_required`, `capability_missing`, `daemon_not_running`, `daemon_start_timeout`,
  `daemon_access_denied`, `daemon_version`, `daemon_timeout` (spec) ; plus, par ce plan, `app_timeout`,
  `term_send_refused`, `tab_busy`, `cancelled`, `wait_timeout` (sortie 124), `daemon_rejected` et `failed` (erreur
  sans code propre, jamais lue par un script).
- « `daemon_access_denied` (`PermissionDenied` sur le socket ou sur le jeton), sortie 1, message « Le bac à sable de
  l'agent bloque l'accès au démon Nyris : relancez la commande avec la permission élevée de l'agent » ».
- « Couleurs seulement sur un terminal, jamais avec `NO_COLOR` ; texte de l'appelant échappé (`printable`, déjà là) ».

**Consentement**
- Suppressions : « une question si un humain répond ; sinon `--yes` est exigé et son absence sort avec 3
  (`confirmation_required`) ». « `project rm`, déjà livré sans question, la gagne quand un humain répond. »
- Installations : « sans `--approve <empreinte>`, la commande montre le plan et sort avec 3 et `plan_approval_required`
  […] ; `--yes` ne vaut jamais pour ces commandes ».
- « La question n'est posée que si stdin et stdout sont des terminaux, `--json` est absent, `CLAUDECODE` et les
  `CODEX_SANDBOX*` ne sont pas posés, et J6 ne voit aucun agent actif dans le terminal `NYRIS_TERMINAL_ID` » ; plus le
  verdict du démon (`HelloAck.caller_human_possible`, règles 0 et 1 du coordinateur), où le terminal est celui de
  l'ascendance du pair et non `NYRIS_TERMINAL_ID`.
- Confirmation : app ouverte, toute question à l'humain se pose dans une modale de l'app (`ConfirmHuman`), jamais dans
  le terminal ; le oui est lié par le démon à l'empreinte de l'action et à la connexion. Repli dans le terminal sans
  app seulement, avec `caller_tty_trusted`.
- Identité : le démon tient le pid du pair au socket pour seule source ; un `ClientKind`, un `NYRIS_TERMINAL_ID` ou un
  résultat de test déclarés par le client ne lui accordent jamais rien.
- Accès complet : « seul un humain l'accorde […] ; sinon sortie 3 et `confirmation_required` ; `--yes` n'accorde
  jamais l'accès complet, et `--approve` non plus ».
- « `nyris hook` reste hors de ce socle : sous-commande cachée qui lit ses arguments elle-même et sort toujours avec 0
  […]. Le test `hook_never_fails` de J6a est une condition d'acceptation de J8a. » `--yes` et `--approve` sont donc
  des options **par commande**, jamais globales (une option globale à valeur ferait de `nyris hook --approve` une
  erreur clap, sortie 2).

**Relais**
- « le démon pousse `AppCommand { id, command }` aux seuls clients de bureau qui annoncent `app.command.v1`, au plus
  récemment actif s'il y en a plusieurs ; […] Sans client : `app_unavailable`, « L'app Nyris n'est pas ouverte (nyris
  open) ». Délai 5 s par défaut. »
- « sans `--focus`, l'app ouvre l'onglet sans changer la vue de l'utilisateur » ; « l'app n'applique `--focus` que si
  l'utilisateur n'a rien tapé depuis 1 s ; sinon elle ouvre sans changer le focus et rend `focused: false` ; Nyris en
  arrière-plan ne passe jamais au premier plan, il fait une demande d'attention du système à la place ; le démon
  n'accepte `AppCommandDone` que de la connexion à laquelle il a envoyé la commande ».

**Environnement des enfants**
- « J8a pose `NYRIS_CLI` (chemin absolu de `nyris`) dans l'environnement des terminaux et des chats ». Les autres
  enfants du démon gardent `scrub_nyris_env` tel quel : restent verts sans changement J6d `no_nyris_env_in_server`, J6e
  `generation_cannot_act`, J7a `child_env_has_no_nyris_vars`.

**Données**
- « une seule migration pour tout J8, numéro suivant celle de J7 » ; tables de la spec §5.15 ; « Aucun secret ».

**Machine et tests**
- Tout processus long sous `nice -n 10` ; `cargo … -j 3` ; tests `--test-threads=3` ; au plus deux agents lourds ;
  aucun implémenteur ne lance `nyris-app` ni `Nyris.app` (tests sans tête) ; aucun processus laissé derrière soi.
- Les tests de la CLI retirent de l'environnement du binaire testé `CLAUDECODE`, `CODEX_SANDBOX`,
  `CODEX_SANDBOX_NETWORK_DISABLED`, `NYRIS_TERMINAL_ID`, `NYRIS_WORKSPACE_ID`, `NYRIS_AGENT_TOKEN`, `NO_COLOR` : ils
  tournent souvent sous Claude Code ou dans un terminal Nyris.
- Aucun code GPL lu ; aucune commande réseau.

## Review Focus

1. **`nyris hook` appelé avec les options du socle** (`nyris hook --json`, `nyris --json hook claude`, `nyris hook
   --approve x`, `nyris hook --yes`) : sortie 0, stdout et stderr vides. → tâche 5, test `hook_never_fails` étendu.
2. **Un agent qui se fait passer pour un humain ou pour l'app** : `Hello` de bureau envoyé depuis un terminal
   hébergé, environnement vidé (`env -i`, sans `NYRIS_TERMINAL_ID` ni `CLAUDECODE`), PTY d'un agent, ancêtre nommé
   `claude`, pid réutilisé dans la chaîne, détachement par `setsid` avec les fd sur un PTY hébergé, orphelin adopté
   par le pty-host, terminal marqué, démon trop ancien : genre rabaissé à `Cli`, terminal retrouvé par l'ascendance,
   aucune question (sortie 3) ; app ouverte, la question ne vit que dans la modale, liée à l'empreinte ; `--yes`
   n'accorde jamais l'accès complet ; `term send` vers un terminal tenu ou en `blocked{permission}` refusé. → tâche 4
   (`desktop_hello_from_pty_is_cli`, `stripped_env_still_found`, `fake_agent_ancestor_not_human`, `classify_rules`,
   `tty_of_hosted_pty_not_trusted`, `orphan_adopted_by_pty_host_not_human`), tâche 9 (`grant_is_single_use_and_bound`,
   `tty_fallback_only_without_app`, `accepts_rules`), tâche 3 (`cli_input_refused_*`),
   tâche 5 (`human_only_when_all_hold`, `daemon_verdict_fails_closed`, `term_send_refused_while_held`).
3. **`active` résolu depuis un chat (sans `NYRIS_WORKSPACE_ID`), un sous-dossier imbriqué, un dossier voisin au même
   préfixe, un chemin par lien symbolique ou un `NYRIS_WORKSPACE_ID` périmé** : l'ancêtre réel le plus profond, comparé
   composant par composant (`/a/b` ne couvre jamais `/a/bc`) ; un identifiant périmé retombe sur le dossier courant.
   → tâche 6 (`deepest_wins_component_wise`, `stale_caller_falls_back_to_cwd`, `resolve_through_symlink`).
4. **L'app qui se ferme ou se fige pendant un relais ; `AppCommandDone` venu d'une autre connexion** : `app_unavailable`
   aussitôt à la déconnexion, `app_timeout` au délai, réponse du démon avant le délai de la CLI ; une réponse étrangère
   est refusée et ne résout rien. → tâche 7 (`target_disconnect_is_immediate`, `timeout_is_app_timeout`,
   `foreign_done_ignored`).
5. **Démon injoignable avec `--json`** (binaire absent, jeton illisible comme sous un bac à sable) : erreur JSON sur
   stderr avec son code, stdout vide, sortie 1, aucun second démon lancé. → tâche 5 (`json_error_on_stderr_stdout_empty`,
   `access_denied_is_coded`).

---

### Task 1 : contrat `cli.proto` / `extend.proto`, capacité, champs partagés, client (seule)

**Files :** Create `proto/nyris/v1/cli.proto`, `proto/nyris/v1/extend.proto` ; Modify `proto/nyris/v1/{daemon.proto,
terminal.proto,pty_host.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de `nyris-protocol/src/lib.rs`, `client.rs`, `server.rs`.

**Interfaces :**
- Consumes : `DiffSource` (`git.proto`, J5b), `Error` (`worktree.proto`), `require` du client (J5a), `ClientCaps`,
  `CAPABILITIES`, `dispatch`.
- Produces :
  - `cli.proto` (`package nyris.v1` ; `import "nyris/v1/git.proto"; import "nyris/v1/worktree.proto";` ; en-tête :
    capacité `app.command.v1`, crédit Orca ; section `// J8a`, puis `// J8b` vide) :
    - `AppCommandSend { AppCommand command = 1; uint32 timeout_ms = 2; }` (0 → 5 000 ; plafonné à 60 000) ;
    - `AppCommand { string id = 1; bool focus = 2; oneof kind { WorkspaceShow workspace_show = 3; WindowFocus
      window_focus = 4; DiffOpen diff_open = 5; ChatOpen chat_open = 6; PageOpen page_open = 7; TabCommand tab = 8;
      PaneSplit pane_split = 9; TerminalFocus terminal_focus = 10; } }` (variante 11 `ConfirmHuman confirm_human`, servie par
      la tâche 9 ; 12 libre) avec le commentaire des blocs 13–16 J8b, 17–18 J8c, 19–20 J8d, 21–22 J8e, 23+ J9 (`id`
      vide à l'envoi, posé par le démon) ;
    - `WorkspaceShow { string workspace_id = 1; }` ; `WindowFocus { string window_id = 1; }` (vide = fenêtre de
      devant) ; `DiffOpen { DiffSource source = 1; string path = 2; }` ; `ChatOpen { string chat_id = 1; }` ;
      `PageOpen { string workspace_id = 1; string page = 2; }` (`stats` ; `skills` J8c ; `plugins` J8e) ;
      `TabCommand { string workspace_id = 1; string tab_id = 2; TabAction action = 3; string title = 4; }` ;
      `enum TabAction { TAB_ACTION_UNSPECIFIED = 0; TAB_ACTION_ACTIVATE = 1; TAB_ACTION_RENAME = 2; TAB_ACTION_CLOSE =
      3; }` ; `PaneSplit { string terminal_id = 1; string new_terminal_id = 2; SplitDirection direction = 3; }` ;
      `enum SplitDirection { SPLIT_DIRECTION_UNSPECIFIED = 0; SPLIT_DIRECTION_RIGHT = 1; SPLIT_DIRECTION_DOWN = 2; }` ;
      `TerminalFocus { string terminal_id = 1; }` ;
    - `AppCommandDone { string id = 1; bool ok = 2; bool focused = 3; Error error = 4; }` ; `AppCommandResult { bool
      focused = 1; }` ;
    - `WorkspaceResolve { string selector = 1; string cwd = 2; string caller_workspace_id = 3; }` ;
      `WorkspaceCandidate { string workspace_id = 1; string name = 2; string branch = 3; string project_id = 4; string
      project_name = 5; string path = 6; }` ; `WorkspaceResolved { string workspace_id = 1; repeated
      WorkspaceCandidate candidates = 2; }` (unique : `workspace_id` posé, un candidat ; ambigu : `workspace_id` vide,
      deux candidats ou plus) ;
    - `DiagnosticsGet {}` ; `ProcessMemory { string role = 1; uint32 pid = 2; uint64 resident_bytes = 3; uint32
      children = 4; uint64 children_bytes = 5; string terminal_id = 6; string label = 7; }` (`role` : `daemon`,
      `pty_host`, `app`, `terminal` ; 0 = illisible) ; `Diagnostics { repeated ProcessMemory processes = 1; }`.
  - `extend.proto` : `syntax`, `package nyris.v1;`, en-tête (capacités `skills.v1`, `mcp.v1`, `plugin.v1`, règle des
    blocs de la table), trois sections vides `// J8c (skills.v1)`, `// J8d (mcp.v1)`, `// J8e (plugin.v1)`, aucun
    message ni `import`.
  - `daemon.proto` : `import "nyris/v1/cli.proto"; import "nyris/v1/extend.proto";` ; oneofs aux numéros de la table ;
    `Status { … bool app_connected = 9; uint32 pty_host_pid = 10; string pty_host_version = 11; }` (0 / vide =
    inconnu) ; `HelloAck { … string caller_terminal_id = 5; bool caller_human_possible = 6; bool caller_tty_trusted = 7; }`
    (verdict du démon sur
    l'appelant, rempli en tâche 4 ; d'ici là vide et faux) ; commentaire de `HelloAck.capabilities` pour
    `app.command.v1`. Aucun champ de `Hello` : le pid de l'appelant se lit au socket.
  - `terminal.proto` : `TerminalInfo.agent_marked = 27` (`bool`) ; `TerminalInput { … bool caller_human = 3; }`
    (test humain de la CLI, que le démon ne retient qu'avec son propre verdict ; l'app ne le pose pas).
  - `cli.proto` : `HumanPromptHold {}` (réponse `Empty` ; le démon tient le terminal du pair jusqu'à la fermeture de
    la connexion ; le `terminal_id` de la spec §5.16 est retiré, voir règle 2).
  - `cli.proto`, pour la tâche 9 : `ConfirmHuman { string digest = 1; string summary = 2; }` ; `HumanConfirm { bytes
    action = 1; bool tty_confirmed = 2; uint32 timeout_ms = 3; }` (`action` = `Request` encodé, méthode seule ;
    0 → 120 000 ms, plafond 300 000) ; `HumanConfirmed { string digest = 1; bool via_app = 2; }`.
  - `pty_host.proto` : `HostHello { … uint32 pid = 5; string version = 6; }` (vides dans la requête du démon, posés
    par l'hôte dans sa réponse en tâche 4 ; un hôte plus ancien les laisse à 0, lu « inconnu »).
  - `build.rs` : compile `cli.proto` et `extend.proto`. `lib.rs` : `pub const CAP_APP_COMMAND: &str =
    "app.command.v1";`.
  - `client.rs` (chacune `require(CAP_APP_COMMAND)`, `unsupported` local sinon, rien d'envoyé) :
    `app_command_send(&self, command: v1::AppCommand, timeout_ms: u32) -> Result<v1::AppCommandResult, ClientError>` ;
    `app_command_done(&self, done: v1::AppCommandDone) -> Result<(), ClientError>` ;
    `workspace_resolve(&self, req: v1::WorkspaceResolve) -> Result<v1::WorkspaceResolved, ClientError>` ;
    `diagnostics(&self) -> Result<v1::Diagnostics, ClientError>` ; `human_prompt_hold(&self) -> Result<(), ClientError>` ;
    `terminal_input_from(&self, id: &str, data: &[u8], caller_human: bool)` ; `caller(&self) -> (Option<&str>,
    bool)` (champs 5–6 du `HelloAck` ; démon sans la capacité → `(None, false)`) ; `caller_tty_trusted(&self) -> bool` (champ 7 ;
    démon d'avant J8a → faux ; lu par `ask_held` en tâche 5 et `confirm` en tâche 9 — Amendement (pré-vol J8, C2)). `handshake` : un client `ClientKind::Desktop` annonce `CAP_APP_COMMAND` (là où J6a et J7a ajoutent `agent.v1` et `chat.v1` pour
    l'app) ; `ClientKind::Cli` ne l'annonce jamais.
  - `server.rs` : `CAPABILITIES` gagne `CAP_APP_COMMAND` ; `ClientCaps.app_command: bool` lu du `Hello` ; bras de
    `dispatch` 146–151 qui rendent `unsupported` (« not yet ») jusqu'aux tâches 3, 6, 7, 9, 12.
- [ ] **Step 0 : numéros libres.** `grep -nE "= (14[6-9]|15[01]);|= (7[3-6]);|= 2[45];" proto/nyris/v1/daemon.proto`
  dans les oneofs ; puis, message par message, aucun des numéros à prendre : `Status` 9–11, `TerminalInfo` 27,
  `TerminalInput` 3, `HelloAck` 5–7, `HostHello` 5–6 (Amendement (pré-vol J8, C10) : pas `Hello`, dont le 5 est
  `local_token`) → aucun pris. Sinon : renuméroter, mettre à jour la table de ce fichier, puis continuer.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `cli_messages_roundtrip` (`AppCommand { focus: true, diff_open: { source: { workspace_id: "w",
    kind: STAGED }, path: "README.md" } }` ; `WorkspaceResolved` à deux candidats ; `Diagnostics` à deux processus →
    décodés à l'identique) ; `status_without_j8_fields_reads` (un `Status` de J4 encodé → `app_connected == false`,
    `pty_host_pid == 0`).
  - `client.rs` : `app_command_methods_need_cap` (faux démon sans la capacité → les quatre méthodes rendent
    `unsupported`, aucune trame reçue par le faux) ; `hello_caps_by_kind` (`Desktop` → `Hello.capabilities` contient
    `app.command.v1` ; `Cli` → absent) ;
    `caller_absent_is_not_human` (`HelloAck` d'un démon d'avant J8a → `caller() == (None, false)` et `caller_tty_trusted() == false`, Amendement (pré-vol J8, C2)).
  - `server.rs` : `hello_ack_announces_app_command` ; `client_caps_reads_app_command`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  cli_messages status_without hello_ app_command client_caps` → FAIL (types absents).
- [ ] **Step 3 :** écrire les protos, les constantes, les méthodes et les bras.
- [ ] **Step 4 :** même commande → PASS ; `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`.
- [ ] **Step 5 :** commit « protocole : cli.proto et extend.proto, relais d'interface, champs de J8a ».

### Task 2 : migration `0013` (toutes les tables de J8) (seule)

**Files :** Create `crates/nyris-daemon/migrations/0013_extend.sql` ; Modify `crates/nyris-daemon/src/db.rs`
(`MIGRATIONS` gagne `(13, include_str!("../migrations/0013_extend.sql"))`) ; Test : `crates/nyris-daemon/tests/db.rs`.

**Interfaces :**
- Consumes : tables `projects` (J3a), `review_notes` (J5a), `terminals` (J2a) ; `PRAGMA foreign_keys = ON` (déjà posé
  par `db.rs`).
- Produces (dates en millisecondes Unix, comme `review_notes.created_at`) :
  - `review_note_replies (id TEXT PRIMARY KEY, note_id TEXT NOT NULL REFERENCES review_notes(id) ON DELETE CASCADE,
    author TEXT NOT NULL, text TEXT NOT NULL, at INTEGER NOT NULL)` + index `(note_id, at)` ; `author` :
    `agent:<terminal ou chat>` ou `cli`.
  - `skill_installs (id INTEGER PRIMARY KEY, name TEXT NOT NULL, scope TEXT NOT NULL CHECK (scope IN ('global',
    'project')), project_id TEXT REFERENCES projects(id) ON DELETE CASCADE, source_kind TEXT NOT NULL CHECK
    (source_kind IN ('bundled','folder','git','plugin')), source TEXT NOT NULL, rev TEXT, digest TEXT NOT NULL,
    canonical_path TEXT NOT NULL, links TEXT NOT NULL DEFAULT '[]', installed_at INTEGER NOT NULL, updated_at INTEGER
    NOT NULL, CHECK ((scope = 'global') = (project_id IS NULL)))` + `CREATE UNIQUE INDEX skill_installs_key ON
    skill_installs(name, scope, ifnull(project_id, ''))` (SQLite tient deux `NULL` pour distincts : sans
    l'expression, deux lignes globales du même nom passeraient).
  - `mcp_project_choices (project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE, server TEXT NOT NULL,
    enabled INTEGER NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (project_id, server))`.
  - `plugin_catalogs (id TEXT PRIMARY KEY, url TEXT NOT NULL, ref TEXT NOT NULL, commit_sha TEXT, builtin INTEGER NOT
    NULL DEFAULT 0, added_at INTEGER NOT NULL, refreshed_at INTEGER)` — `commit` de la spec devient `commit_sha`
    (`COMMIT` est un mot réservé de SQLite).
  - `plugins (key TEXT PRIMARY KEY, version TEXT NOT NULL, previous_version TEXT, source_kind TEXT NOT NULL, source TEXT NOT NULL,
    catalog_id TEXT REFERENCES
    plugin_catalogs(id) ON DELETE SET NULL, enabled INTEGER NOT NULL DEFAULT 1, dev INTEGER NOT NULL DEFAULT 0,
    auto_update INTEGER NOT NULL DEFAULT 1, granted TEXT NOT NULL DEFAULT '[]', pending_version TEXT, installed_at
    INTEGER NOT NULL, updated_at INTEGER NOT NULL)`.
  - `ALTER TABLE terminals ADD COLUMN agent_marked INTEGER NOT NULL DEFAULT 0` (règle 1 du coordinateur).
  - Aucune ligne de `daemon_settings` : `plugins.enabled`, `plugins.autoUpdate`, `skills.autoUpdateBundled` y sont lus
    par leur plan, absents = défaut.
- [ ] **Step 1 : tests rouges** (`tests/db.rs`) :
  - `migration_0013_tables` (`PRAGMA table_info` de chaque table → noms de colonnes exactement ceux ci-dessus, dans
    l'ordre ; `terminals` a `agent_marked` à 0 pour une ligne d'avant) ;
  - `migration_0012_upgrades` (base à la version 12 avec un terminal et un projet → ouverte → version 13, lignes
    intactes) ;
  - `skill_install_global_unique` (deux `global` nommées `x` → erreur de contrainte ; `x` en `project` pour deux
    projets → acceptées ; `scope = 'project'` sans `project_id` → refusée) ;
  - `project_delete_cascades_j8_rows` (projet supprimé → ses `mcp_project_choices` et `skill_installs` de projet
    partis, les globales restent) ;
  - `review_note_delete_cascades_replies` ; `catalog_delete_nulls_plugin` (`plugins.catalog_id` → `NULL`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon --test db -- --test-threads=3` → FAIL.
- [ ] **Step 3 :** écrire `0013_extend.sql`, l'enregistrer.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « démon : migration 0013, tables de J8 ».

### Task 3 : démon — terminaux marqués, tenues de question, garde de la frappe venue de la CLI (voie D)

**Files :** Create `crates/nyris-daemon/src/terminals/guard.rs`, `crates/nyris-daemon/src/peer.rs` (type seul) ; Modify
`crates/nyris-daemon/src/{terminals/mod.rs,agents/mod.rs,server.rs,db.rs,lib.rs}` ; Test : `#[cfg(test)]` de
`guard.rs`, `crates/nyris-daemon/tests/terminals.rs`.

**Interfaces :**
- Consumes : `ConnHandle { id, kind }`, `Terminals::create`, `TerminalInfo.agent_marked`, `TerminalInput.caller_human`,
  `HumanPromptHold` (tâche 1), état d'agent de J6a en mémoire (`AgentState { status, kind }`, `AgentStatus::Blocked`,
  `BlockKind::Permission`), `TerminalCreate.agent` (J6b).
- Produces :
  - `peer.rs` : `pub(crate) struct PeerIdentity { pub pid: Option<u32>, pub terminal_id: Option<String>, pub
    agent_ancestor: bool }` ; `PeerIdentity::unknown()` (`None`, `None`, `true` : fermé) ; `ConnHandle.peer:
    Arc<PeerIdentity>`, posé à `unknown()` jusqu'à la tâche 4.
  - `db.rs` : `Db::terminal_mark(&self, id: &str) -> rusqlite::Result<()>` (pose 1, jamais 0) ; la ligne lue des
    terminaux porte `agent_marked`.
  - `terminals/mod.rs` : `Terminals::create` reçoit le genre de la connexion ; marqué à la création si ce genre n'est
    pas `ClientKind::Desktop`, ou si `TerminalCreate.agent` est posé ; `TerminalInfo.agent_marked` rempli ;
    `Terminals::mark(&self, id)` (base puis mémoire) ; `Terminals::is_marked(&self, id) -> Option<bool>` (`None` =
    terminal inconnu).
  - `agents/mod.rs` : au premier état d'agent appliqué à un terminal (hook accepté, OSC, titre ou processus, quelle
    que soit la source), `Terminals::mark(id)`.
  - `guard.rs` :
    - `pub(crate) struct PromptHolds` (terminal → connexions qui le tiennent) : `hold(&self, conn_id: u64,
      terminal_id: &str)`, `release_conn(&self, conn_id: u64)`, `held(&self, terminal_id: &str) -> bool`.
    - `pub(crate) fn human_possible(peer: &PeerIdentity, caller_marked: Option<bool>, caller_agent_active: bool) ->
      bool` (pur : `pid` connu, pas d'agent parmi les ancêtres, terminal du pair ni marqué ni occupé par un agent actif
      selon J6 ; terminal du pair inconnu → faux).
    - `pub(crate) fn input_refused(human: bool, held: bool, agent: Option<&v1::AgentState>) -> bool` (pur : `human` →
      faux ; sinon `held` ou état `BLOCKED` de sorte `PERMISSION` → vrai). Humain = `caller_human` déclaré **et**
      `human_possible`. J8b l'appelle pour `agent send`.
  - `server.rs` : `State.holds: PromptHolds` ; bras 150 → `holds.hold(conn.id, terminal du pair)` (pair sans terminal
    → rien) → `Empty` ; `serve` appelle `release_conn` à la sortie ; dans la boucle de lecture, un `TerminalInput`
    d'une connexion dont le genre n'est pas `Desktop` passe par `human_possible` puis `input_refused` (lectures en
    mémoire seulement, sans attente) avant `terminals.input` ; refus → `Error { code: "term_send_refused", message:
    "terminal is waiting on a Nyris question or an agent permission prompt" }` à cette requête, rien d'écrit.
- [ ] **Step 1 : tests rouges** :
  - `guard.rs` : `human_possible_rules` (pair connu, sans agent, terminal vide → vrai ; `unknown()` → faux ; agent
    ancêtre → faux ; terminal marqué → faux ; terminal inconnu → faux ; agent actif → faux) ; `input_refused_rules`
    (humain → jamais ; non humain : tenu → vrai ; `BLOCKED`/`PERMISSION` → vrai ; `BLOCKED`/`QUESTION` → faux ;
    `WORKING` → faux ; aucun état, non tenu → faux) ; `holds_release_with_connection`.
  - `tests/terminals.rs` (démon réel) : `cli_created_terminal_is_marked` (`TerminalCreate` par une connexion `Cli` →
    `agent_marked` vrai ; par une connexion `Desktop` → faux ; survit au redémarrage du démon) ;
    `agent_seen_marks_for_good` (hook `SessionStart` accepté dans un terminal de l'app → marqué ; agent sorti →
    toujours marqué) ; `cli_input_refused_on_permission_prompt` (état J6 `BLOCKED`/`PERMISSION` posé par un hook →
    `TerminalInput` d'une connexion `Cli`, même `caller_human` vrai → refus, rien lu ; état `WORKING` → accepté ; une
    connexion `Desktop` → acceptée). Les tenues et le cas humain se testent en tâche 4, où le pair est lu.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 input_refused human_possible holds_
  marked cli_input` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; les tests de `tests/terminals.rs` et `tests/agents.rs` restent verts.
- [ ] **Step 5 :** commit « démon : terminaux marqués, frappe de la CLI refusée devant une question ».

### Task 4 : démon — identité du pair : pid au socket, ascendance, genre effectif, verdict humain (voie D)

**Files :** Modify `crates/nyris-runtime/src/{endpoint.rs,proc.rs,agents.rs,paths.rs}`, `crates/nyris-runtime/Cargo.toml`
(fonction `Win32_System_Diagnostics_ToolHelp` de `windows-sys`, déjà dépendance), `crates/nyris-daemon/src/{peer.rs,
server.rs,terminals/mod.rs,pty_host.rs}`, `crates/nyris-pty-host/src/{main.rs,server.rs}`, les assistants de test qui lancent un démon (`crates/nyris-daemon/tests/common/mod.rs`,
`crates/nyris-cli/tests/cli.rs` `Home`, et les `Home` locaux de `tests/{persistence,shell,terminals,projects,
worktrees}.rs`) ; Create `crates/nyris-daemon/tests/peer.rs` ; Test : `#[cfg(test)]` de `proc.rs`, `agents.rs`,
`peer.rs`, `tests/peer.rs`.

**Interfaces :**
- Consumes : `Listener::accept` (J1), `proc::parent_pid` (J6a), `agents::{CATALOG, by_process}` (J6a),
  `TerminalInfo.pid` (shell du PTY, J2a), `PeerIdentity`, `PromptHolds`, `human_possible`, `Terminals::is_marked`
  (tâche 3), `HelloAck` 5–7 (tâche 1 ; Amendement (pré-vol J8, C2)).
- Produces :
  - `endpoint.rs` : `pub struct Peer { pub pid: Option<u32>, pub uid: Option<u32> }` ; `Listener::accept(&mut self)
    -> io::Result<(Box<dyn Stream>, Peer)>` : Unix par `tokio::net::UnixStream::peer_cred()` (tokio lit
    `LOCAL_PEEREPID` et `getpeereid` sous macOS, `SO_PEERCRED` sous Linux : aucun `getsockopt` écrit à la main) ;
    Windows par `GetNamedPipeClientProcessId` sur le tube avant de l'emballer, `uid: None` (le DACL du tube de J1 le
    limite déjà à l'utilisateur).
  - `proc.rs` : `pub struct ProcInfo { pub pid: u32, pub ppid: u32, pub start: u64, pub name: String, pub tty:
    Option<(u32, u32)> }` (terminal de contrôle en `(majeur, mineur)`) ; `pub fn info(pid: u32) -> Option<ProcInfo>`
    (macOS `proc_pidinfo(PROC_PIDTBSDINFO)` : `pbi_ppid`, `pbi_start_tvsec` et `_tvusec`, `pbi_name` sinon `pbi_comm`,
    `e_tdev` ; Linux `/proc/<pid>/stat` : nom entre la première `(` et la dernière `)`,
    champ 4, champ 22 ; Windows `CreateToolhelp32Snapshot` pour le parent et le nom, `GetProcessTimes` pour le départ) ;
    `parent_pid` de J6a devient `info(pid).map(|i| i.ppid)` ; `pub fn exe_path(pid: u32) -> Option<PathBuf>`
    (`proc_pidpath`, `/proc/<pid>/exe`, `QueryFullProcessImageNameW`) ; `pub fn argv(pid: u32) -> Option<Vec<String>>`
    (macOS `sysctl` `KERN_PROCARGS2`, Linux `/proc/<pid>/cmdline` ; Windows `None`, `// ponytail:` lecture du PEB
    quand un agent `node` sous Windows comptera) ; `pub const MAX_DEPTH: usize = 64` ; `pub fn ancestry(pid: u32,
    stop: Option<u32>) -> Vec<ProcInfo>` (commence par le pair ; s'arrête au pid 0 ou 1, à `stop`, à 64 niveaux, à un
    pid déjà vu, ou quand un parent a démarré après son enfant : pid réutilisé) ; `pub fn std_fd_devs(pid: u32) -> Vec<(u32, u32)>`
    (périphériques des fd 0, 1 et 2 qui sont des périphériques caractère : macOS `proc_pidfdinfo(PROC_PIDFDVNODEINFO)`
    `vst_rdev`, constante déclarée localement si `libc` ne l'a pas ; Linux `stat` de `/proc/<pid>/fd/{0,1,2}`
    `st_rdev` ; Windows vide). Linux : `tty_nr` (champ 7 de `stat`) se décode en `majeur = (n >> 8) & 0xfff`,
    `mineur = (n & 0xff) | ((n >> 12) & 0xfff00)`, `st_rdev` par `libc::major` / `minor` : les deux se comparent en
    `(majeur, mineur)`.
  - `agents.rs` (J6a) : `pub const AGENT_ARGV_MARKERS: &[&str] = &["claude-code", "@openai/codex"];` ; `pub fn
    is_agent_process(name: &str, argv: impl FnOnce() -> Option<Vec<String>>) -> bool` (`.exe` retiré ;
    `by_process(name)` du catalogue de J6a, seule liste des noms ; ou `node` / `bun` dont un argument contient un
    marqueur). Les noms `claude`, `codex`, `gemini`, `opencode`, `omp`, `aider`, `cursor-agent` doivent y répondre ;
    il en manque un → il s'ajoute au champ `process` de son entrée du catalogue.
  - `paths.rs` : `#[doc(hidden)] pub fn write_test_seams(home: &Path, app_exe: &Path, peer_root: u32)` (fichier
    `<NYRIS_HOME>/test-seams`, deux lignes).
  - `peer.rs` :
    - `pub(crate) fn classify(chain: &[ProcInfo], hosted: &HashMap<u32, (u64, String)>, is_agent: impl Fn(&ProcInfo)
      -> bool) -> PeerIdentity` (pur : remonte la chaîne depuis le pair ; le premier maillon dont `(pid, start)` est le
      shell d'un terminal hébergé donne `terminal_id` et arrête la remontée ; un agent rencontré avant lui →
      `agent_ancestor`) ;
    - `pub(crate) fn effective_kind(declared: v1::ClientKind, peer_exe: Option<&Path>, app_exe: &Path, peer:
      &PeerIdentity) -> v1::ClientKind` (pur : `Desktop` gardé si les chemins canoniques sont égaux et
      `terminal_id` est `None` ; sinon `Cli` ; les autres genres inchangés) ;
    - `pub(crate) fn uid_allowed(peer: Option<u32>, own: u32) -> bool` (Unix : `Some(own)` seulement ; Windows : vrai) ;
    - `pub(crate) fn app_exe(daemon_exe: &Path) -> PathBuf` (`nyris-app` + `EXE_SUFFIX` à côté du démon : c'est le
      `CFBundleExecutable` du paquet de J6c, rangé dans `Contents/MacOS` avec `nyris-daemon`, et le voisin de
      `target/<profil>/nyris-daemon` en développement ; `NYRIS_APP_BIN` n'y entre pas) ;
    - `pub(crate) async fn identify(state: &State, peer: Peer, declared: v1::ClientKind) -> Option<(v1::ClientKind,
      PeerIdentity)>` (en `spawn_blocking` ; `None` = uid refusé, connexion fermée avant `HelloAck`, avertissement
      journalisé ; pid illisible → `PeerIdentity::unknown()`) ;
    - `Seams` lues de `test-seams` seulement si **les deux** tiennent : `cfg(debug_assertions)`, et le dossier du
      démon (`NYRIS_HOME` canonique) est sous `std::env::temp_dir()` canonique, ce que font tous les assistants de test
      (`tempfile`). Le démon réel de l'utilisateur n'ouvre donc jamais ce fichier, même construit en debug.
      `app_exe` remplace celui d'à côté du démon, `peer_root` arrête l'ascendance (exclu).
  - `terminals/mod.rs` : chaque terminal vivant garde `(pid du shell, start, tty)` lu par `proc::info` à la création
    et au rattachement (le terminal de contrôle du shell est l'esclave de son PTY) ; `Terminals::hosted(&self) ->
    HashMap<u32, (u64, String)>` ; `Terminals::slave_devs(&self) -> HashSet<(u32, u32)>`.
  - pty-host : `main.rs` sous Linux, `prctl(PR_SET_CHILD_SUBREAPER, 1)` au démarrage, et les orphelins adoptés sont
    récoltés sans voler le statut de ses propres enfants (`waitid(P_ALL, WNOHANG | WNOWAIT)` pour regarder, puis
    `waitpid` du seul pid qui n'est pas dans sa table) ; `server.rs` répond `HostHello { pid: std::process::id(),
    version: env!("CARGO_PKG_VERSION") }`. Démon `pty_host.rs` : garde `(pid, version)` de la dernière réponse (remis
    à zéro au détachement) ; `status()` remplit `Status` 10–11.
  - `peer.rs`, verdicts : `caller_human_possible` faux aussi quand l'ascendance atteint le pid du pty-host sans passer
    par un shell hébergé (orphelin adopté) ; `pub(crate) fn tty_trusted(possible: bool, peer: &ProcInfo, fds:
    &[(u32, u32)], slaves: &HashSet<(u32, u32)>) -> bool` (pur : `possible`, et ni `peer.tty` ni un fd 0–2 parmi
    `slaves`).
  - `server.rs` : après `Hello`, `identify` ; `ConnHandle.kind` = genre effectif (tous les contrôles existants sur le
    genre le lisent donc sans changement), `ConnHandle.peer` = identité ; `HelloAck.caller_terminal_id`,
    `caller_human_possible` (`human_possible` de la tâche 3) et `caller_tty_trusted` remplis.
  - Assistants de test : chaque `Home` qui lance un démon appelle `write_test_seams(home, current_exe(),
    std::process::id())`.
- [ ] **Step 1 : tests rouges** :
  - `peer.rs` : `seams_only_for_temp_debug_homes` (dossier sous `temp_dir()` → lues ; dossier hors de `temp_dir()` avec
    un `test-seams` valide → ignoré) ; `app_exe_is_bundle_sibling` (`/x/Nyris.app/Contents/MacOS/nyris-daemon` →
    `/x/Nyris.app/Contents/MacOS/nyris-app`).
  - `proc.rs` : `info_of_self` (`ppid` = `getppid`, nom non vide, départ non nul) ; `ancestry_stops` (chaîne du test :
    premier maillon = soi, au plus 64, s'arrête à `stop`) ; `exe_path_of_self` (= `current_exe()` canonique).
  - `agents.rs` : `known_agents_detected` (les sept noms → vrai, `claude.exe` → vrai ; `node` avec `[…,
    "/x/@anthropic-ai/claude-code/cli.js"]` → vrai ; `node` sans marqueur → faux ; `zsh` → faux).
  - `peer.rs` : `classify_rules` (chaîne `nyris ← sh ← zsh(T)` → terminal T, pas d'agent ; `nyris ← node(claude-code)
    ← zsh(T)` → T et agent ; `zsh` au bon pid mais d'un autre départ → pas de terminal ; agent au-dessus du terminal
    hébergé → ignoré) ; `effective_kind_rules` (exécutable égal hors terminal → `Desktop` ; égal mais sous T → `Cli` ;
    autre exécutable → `Cli` ; `Cli` déclaré → `Cli`) ; `uid_rules`.
  - `tests/peer.rs` (`#[cfg(all(test, unix))]`, démon réel, enfants réels) :
    - `desktop_hello_from_pty_is_cli` : un terminal du démon lance l'exécutable du test en mode enfant
      (`--exact peer_child --ignored`, arguments dans l'environnement du terminal), qui se connecte en `Desktop` et
      crée un terminal → `GetStatus.app_connected` faux pendant sa connexion, le terminal créé est `agent_marked`,
      `caller_terminal_id` de l'enfant = le terminal hôte ;
    - `stripped_env_still_found` : même enfant lancé par `env -i` (sans `NYRIS_TERMINAL_ID`, `NYRIS_HOME` passé en
      argument) → `caller_terminal_id` = le terminal hôte ;
    - `prompt_hold_by_ancestry` : l'enfant tient sa question (`HumanPromptHold {}`) ; `TerminalInput` de la connexion `Cli`
      du test vers ce terminal avec `caller_human` faux → `term_send_refused`, rien lu ; l'enfant fermé → accepté ;
    - `fake_agent_ancestor_not_human` : une copie du shell du système nommée `claude` (`/bin/bash` sous macOS, dont
      `/bin/sh` n'est qu'un lanceur ; `/bin/sh` ailleurs) lance `claude -c '<enfant>; exit $?'` (pas d'`exec` final)
      → `caller_human_possible` faux ; le même enfant lancé sans elle → vrai ;
    - `human_input_accepted` : connexion du test elle-même (hors terminal, sous `peer_root`) avec `caller_human` vrai
      vers un terminal tenu → acceptée ;
    - `tty_of_hosted_pty_not_trusted` : l'enfant lancé dans un terminal hébergé par `setsid` (nouvelle session, sans
      terminal de contrôle) garde ses fd 0–2 sur l'esclave → `caller_tty_trusted` faux ; la connexion du test (hors
      PTY) → vrai ;
    - `status_reports_pty_host` : `Status.pty_host_pid > 0`, `pty_host_version == CARGO_PKG_VERSION`.
  - `tests/peer.rs` (`#[cfg(target_os = "linux")]`) : `orphan_adopted_by_pty_host_not_human` (un enfant de terminal
    hébergé se détache par double fork puis se connecte → `ppid` = pty-host, `caller_human_possible` faux).
  - `peer.rs` : `tty_trusted_rules` (`tty` parmi les esclaves → faux ; fd 1 parmi eux → faux ; aucun → `possible`).
  - `tests/peer.rs` (`#[cfg(windows)]`) : `pipe_peer_is_self` (le pid lu au tube = `std::process::id()`) ;
    `ancestry_has_parent` (`info(self).ppid` présent dans `ancestry`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -- --test-threads=3 info_of_self
  ancestry_ exe_path known_agents classify_ effective_kind uid_ desktop_hello stripped_env prompt_hold fake_agent
  human_input tty_ orphan_ status_reports` → FAIL.
- [ ] **Step 3 :** implémenter ; poser les `test-seams` dans chaque assistant ; `// ponytail:` de « Ce qui reste
  ouvert » en tête de `peer.rs`.
- [ ] **Step 4 :** → PASS ; toute la suite du démon et de la CLI une fois (`nice -n 10 cargo test -j 3 -p
  nyris-daemon -p nyris-cli -- --test-threads=3`) : les tests qui se connectent en `Desktop` doivent rester verts
  grâce aux `test-seams`.
- [ ] **Step 5 :** commit « démon : identité de l'appelant lue au socket et par l'ascendance ».

### Task 5 : CLI — `--json` global, erreurs, codes de sortie, consentement (voie C)

**Files :** Create `crates/nyris-cli/src/{output.rs,consent.rs}` ; Modify `crates/nyris-cli/src/main.rs`,
`crates/nyris-cli/tests/{cli.rs,project.rs,term.rs,hook.rs}` ; Test : `#[cfg(test)]` de `output.rs`, `consent.rs`,
`tests/cli.rs`, `tests/hook.rs`.

**Interfaces :**
- Consumes : `ClientError` (variantes `NotRunning`, `DaemonBinaryMissing`, `Rejected`, `StartTimeout`, `Protocol`,
  `Daemon`, `Io`), `Connection::{supports, caller, human_prompt_hold, terminal_input_from}` (tâche 1),
  `HelloAck.caller_human_possible` rempli par le démon (tâche 4).
- Produces :
  - `main.rs` : `struct Cli { #[arg(long, global = true)] json: bool, #[command(subcommand)] command: Command }` ;
    **tous** les champs `json: bool` des sous-commandes retirés, les gestionnaires reçoivent `json` ; le bras `Hook`
    reste le premier, avant `Paths::resolve`, et rend `ExitCode::SUCCESS` quoi qu'il arrive ; `main` :
    `Err(e)` → `let f = output::classify(e.as_ref())` → `output::emit(&f, cli.json)` → `ExitCode::from(f.exit)`.
    Aide de `term send` : « Pour envoyer le texte « --json » : nyris term send <id> -- --json ». Avec `--json`, une
    commande sans résultat écrit `{}` (`term send`, `term kill`, `project rm`) et `daemon stop` écrit
    `{"was_running": bool}` ; sans `--json`, sorties inchangées.
  - `output.rs` :
    - `pub(crate) struct Failure { pub code: String, pub message: String, pub extra: serde_json::Map<String, Value>,
      pub exit: u8 }` (`Display`, `Error`) ; `Failure::new(code: &str, message: impl Into<String>) -> Failure` (exit
      par `exit_for`) ; `Failure::with(self, key: &str, value: Value) -> Failure`.
    - `pub(crate) fn exit_for(code: &str) -> u8` : `confirmation_required`, `plan_approval_required`,
      `plugin_approval_required`, `plan_changed` → 3 ; `wait_timeout` → 124 ; tout le reste → 1.
    - `pub(crate) fn classify(e: &(dyn Error + 'static)) -> Failure` : `Failure` → elle-même ; `NotRunning` et
      `DaemonBinaryMissing` → `daemon_not_running` ; `StartTimeout` → `daemon_start_timeout` ;
      `Rejected(UnsupportedVersion)` → `daemon_version` ; autre `Rejected` → `daemon_rejected` ;
      `Io(PermissionDenied)` → `daemon_access_denied` ; `Io(TimedOut)` → `daemon_timeout` ; autre `Io` et `Protocol` →
      `failed` ; `Daemon(e)` → `e.code` ; tout autre → `failed`. Le message est le texte français.
    - `pub(crate) fn french(code: &str, detail: &str) -> String` : la table d'`in_french` (déplacée ici), plus
      `daemon_access_denied` « Le bac à sable de l'agent bloque l'accès au démon Nyris : relancez la commande avec la
      permission élevée de l'agent », `app_unavailable` « L'app Nyris n'est pas ouverte (nyris open) »,
      `app_timeout` « L'app Nyris n'a pas répondu », `selector_not_found` « Aucun espace ne correspond »,
      `selector_ambiguous` « Plusieurs espaces correspondent », `term_send_refused` « Ce terminal attend une réponse
      humaine : tapez-la vous-même », `tab_busy` « Un panneau de l'onglet est occupé », `daemon_timeout` « Le démon
      ne répond pas ».
    - `pub(crate) fn emit(f: &Failure, json: bool)` : `json` → une ligne `{"error": {"code", "message", …extra}}` sur
      stderr ; sinon `nyris : <message> (<code>)` passé par `printable`. Rien sur stdout.
    - `pub(crate) async fn within<T>(limit: Duration, request) -> Result<T, Box<dyn Error>>` (déplacée ; délai →
      `Failure daemon_timeout` « Le démon ne répond pas après N s »).
    - `pub(crate) fn need_cap(conn: &Connection, cap: &str) -> Result<(), Failure>` : `capability_missing`, « Ce démon
      ne gère pas <cap> : l'arrêter (nyris daemon stop) pour lancer la version installée » ; remplace le texte
      `layout.workspace.v1` de `term new`.
    - `pub(crate) fn use_color(stdout_tty: bool, no_color: Option<&OsStr>) -> bool` : terminal et `NO_COLOR` absent ou
      vide.
  - `consent.rs` :
    - `#[derive(Args)] pub(crate) struct YesArg { #[arg(long)] pub yes: bool }` (aide : « Confirme sans question ;
      exigé quand personne ne peut répondre ») ; `#[derive(Args)] pub(crate) struct ApproveArg { #[arg(long,
      value_name = "EMPREINTE")] pub approve: Option<String> }`. Options **par commande**, aplaties (`#[command(flatten)]`)
      dans les seules commandes qui en ont besoin.
    - `pub(crate) struct Caller { pub stdin_tty: bool, pub stdout_tty: bool, pub json: bool, pub claudecode: bool,
      pub codex_sandbox: bool }` ; `Caller::from_env(json: bool) -> Caller` (`IsTerminal` ; `CLAUDECODE` présent ;
      une variable dont le nom commence par `CODEX_SANDBOX`). `NYRIS_TERMINAL_ID` n'y entre pas : le démon trouve le
      terminal par l'ascendance.
    - `pub(crate) fn human_answers(c: &Caller, daemon_says: bool) -> bool` (pur : stdin et stdout terminaux, `json`
      faux, ni `claudecode` ni `codex_sandbox`, et `daemon_says` vrai ; le verdict du démon est nécessaire, jamais
      suffisant).
    - `pub(crate) fn human(conn: &Connection, json: bool) -> bool` : `human_answers(&Caller::from_env(json),
      conn.caller().1)` (démon d'avant J8a → faux, fermé).
    - `pub(crate) async fn ask_held(conn: &Connection, question: &str) -> bool` : `caller_tty_trusted` faux → faux
      sans question ; sinon `HumanPromptHold {}` sur la connexion (erreur → faux), puis `ask_stdin` ; la tenue dure
      jusqu'à la fin de la commande (connexion fermée). En tâche 9, elle devient le repli de `consent::confirm`
      (question dans l'app d'abord).
    - `pub(crate) fn confirm_destructive(yes: bool, human: bool, question: &str, ask: impl FnOnce(&str) -> bool) ->
      Result<(), Failure>` : `yes` → `Ok` sans question ; `human` → `ask` (non → `cancelled`, « Annulé », sortie 1) ;
      sinon `confirmation_required`, « Commande destructive : ajoutez --yes pour confirmer » (sortie 3).
    - `pub(crate) fn approve_plan(approve: Option<&str>, human: bool, digest: &str, plan: &str, ask: impl FnOnce(&str)
      -> bool) -> Result<String, Failure>` : `Some(d)` → `Ok(d)` (le démon refait le plan, `plan_changed` si
      différent) ; `None` et `human` → `ask(plan)` → `Ok(digest)` ou `cancelled` ; sinon `plan_approval_required`,
      extra `"digest"`, « Relancez avec --approve <empreinte> après avoir lu le plan » (sortie 3). **Aucun paramètre
      `yes`.**
    - `pub(crate) fn grant_full_access(human: bool, ask: impl FnOnce(&str) -> bool) -> Result<(), Failure>` : pas
      d'humain → `confirmation_required`, « L'accès complet ne s'accorde qu'en personne : lancez la commande vous-même
      dans un terminal de l'app » (sortie 3) ; humain → `ask` → `Ok` ou `cancelled`. **Ni `yes` ni `approve` en
      paramètre** (spec 5 bis) ; J8b `agent launch --full-access` l'appelle.
    - `pub(crate) fn ask_stdin(question: &str) -> bool` : `<question> [o/N] ` sur stderr, une ligne de stdin, vrai pour
      `o`, `oui`, `y`, `yes` sans casse ni blancs.
  - `project rm` gagne `YesArg` : `confirm_destructive(yes, human, "Oublier le projet <nom> ? Ses terminaux seront
    fermés.", …)`, la question passant par `ask_held`.
  - `term send` envoie par `terminal_input_from(id, data, consent::human(conn, json))` (`terminal_input` de l'app
    inchangée) ; `term_send_refused` du démon → sortie 1.
- [ ] **Step 1 : tests rouges** :
  - `output.rs` : `exit_codes` (`confirmation_required` 3, `plan_approval_required` 3, `plan_changed` 3,
    `wait_timeout` 124, `daemon_timeout` 1, `busy` 1) ; `classify_connection_errors` (chaque variante → son code ;
    `Io(PermissionDenied)` → message exact de la spec ; `Failure` en boîte → inchangée ; `"x".into()` → `failed`) ;
    `error_json_shape` (`Failure::new("selector_ambiguous", "…").with("candidates", json!([{"id":"a"},{"id":"b"}]))`
    → `{"error":{"code":"selector_ambiguous","message":"…","candidates":[…]}}`) ; `color_rules` (tty sans `NO_COLOR`
    → vrai ; `NO_COLOR=""` → vrai ; `NO_COLOR=1` → faux ; pas de tty → faux).
  - `consent.rs` : `human_only_when_all_hold` (cas de base vrai ; puis un seul défaut à la fois : stdin, stdout,
    `json`, `claudecode`, `codex_sandbox`, `daemon_says` → faux) ; `destructive_needs_yes_without_human` (sortie
    3, `ask` jamais appelé) ; `yes_skips_question` ; `human_no_cancels` (`cancelled`, sortie 1) ;
    `plan_needs_approve` (`None`, pas d'humain → sortie 3, `extra["digest"] == "abc"`) ; `approve_passes_digest`
    (`Some("abc")` → `Ok("abc")`, `ask` jamais appelé) ; `full_access_never_without_human` (pas d'humain → sortie 3,
    `ask` jamais appelé) ; `daemon_verdict_fails_closed` (faux démon : `caller_human_possible` faux → `human_answers` faux
    même quand `Caller` passe ; démon sans `app.command.v1` → faux ; vrai → vrai).
  - `tests/cli.rs` (`Home::nyris` retire les variables listées aux Global Constraints) :
    `json_error_on_stderr_stdout_empty` (`NYRIS_DAEMON_BIN` absent, `nyris --json status` → sortie 1, stdout vide,
    stderr = JSON de code `daemon_not_running`) ; `usage_error_stays_text` (`nyris --json term send` → sortie 2,
    stderr non JSON) ; `access_denied_is_coded` (Unix : démon lancé, jeton `chmod 000`, `nyris --json status` → sortie
    1, code `daemon_access_denied` ; mode rendu ; `status` montre le même `pid` qu'avant : aucun second démon) ;
    `json_flag_anywhere` (`nyris --json term list` et `nyris term list --json` → même sortie).
  - `tests/project.rs` : `project_rm_needs_yes_off_tty` (sans terminal : `project rm <id>` → sortie 3, projet toujours
    listé ; `--yes` → retiré, stdout vide) ; les appels existants de `rm` gagnent `--yes`.
  - `tests/term.rs` : `term_send_double_dash_sends_json_text` (`term send <id> -- --json` → le terminal lit
    `--json`) ; `term_send_json_writes_empty_object` (`nyris --json term send <id> x` → stdout `{}`) ;
    `term_send_refused_while_held` (une connexion du test tient le terminal par `HumanPromptHold` ; `nyris --json term
    send <id> y`, hors terminal donc sans humain → sortie 1, code `term_send_refused`, le terminal n'a rien lu).
  - `tests/hook.rs` (J6a) : la liste de `hook_never_fails` gagne `["hook","--json"]`, `["--json","hook","claude"]`,
    `["hook","--approve","x"]`, `["hook","--yes"]` → sortie 0, stdout et stderr vides.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-cli -- --test-threads=3` → FAIL.
- [ ] **Step 3 :** implémenter ; les sorties JSON existantes ne changent pas (tests de `term.rs`, `project.rs`).
- [ ] **Step 4 :** → PASS, `hook_never_fails` compris.
- [ ] **Step 5 :** commit « cli : --json global, erreurs et codes de sortie stables, consentement ».

### Task 6 : sélecteurs d'espace — runtime, `WorkspaceResolve`, aide CLI (voie D puis C)

**Files :** Create `crates/nyris-runtime/src/selector.rs`, `crates/nyris-daemon/src/projects/resolve.rs`,
`crates/nyris-cli/src/select.rs` ; Modify `crates/nyris-runtime/src/lib.rs`, `crates/nyris-daemon/src/{server.rs,
projects/mod.rs}`, `crates/nyris-cli/src/main.rs` ; Test : `#[cfg(test)]` de `selector.rs`,
`crates/nyris-daemon/tests/projects.rs`, `crates/nyris-cli/tests/project.rs`.

**Interfaces :**
- Consumes : instantané des projets (`ProjectList` côté démon), `Workspace.{id, display_name, path, branch,
  project_id, gone_at, linked_review, linked_issue}`, `Project.{name, forge}` (`ForgeRef { provider, host, repo }`,
  J5d), `Failure`, `need_cap` (tâche 5).
- Produces :
  - `selector.rs` (en-tête : Orca `workspace-selector.ts`) :
    - `pub enum Selector { Id(String), Name(String), Branch(String), Path(PathBuf), Pr(u64), Issue(IssueRef), Active,
      Bare(String) }` ; `pub enum IssueRef { Number(u64), Key(String), Url { linked: String, host: String, repo:
      Option<String> } }`.
    - `pub fn parse(text: &str) -> Result<Selector, String>` : `id:`, `name:`, `branch:` (`refs/heads/` retiré),
      `path:`, `pr:` (`#` ou `!` retiré, `[1-9][0-9]{0,9}`), `issue:` (numéro ; clé `^[A-Z][A-Z0-9]+-[1-9][0-9]*$` ;
      URL `https` : GitHub `…/<o>/<r>/issues/<n>` → `github:<n>`, GitLab `…/<chemin>/-/issues/<n>` → `gitlab:<n>`,
      `linear.app/<espace>/issue/<CLÉ>` → `linear:<espace>/<CLÉ>`, `<site>/browse/<CLÉ>` → `jira:<site>/<CLÉ>`),
      `active` et `current` ; vide ou forme invalide → `Err` ; autre texte → `Bare`.
    - `pub struct WsView { pub id: String, pub name: String, pub branch: String, pub path: PathBuf, pub project_id:
      String, pub project_name: String, pub linked_review: String, pub linked_issue: String, pub forge:
      Option<(String, String, String)>, pub gone: bool }` (`name` = `display_name`, sinon nom du dossier ; `path` déjà
      canonique).
    - `pub enum Resolution { One(usize), Many(Vec<usize>), None }` ; `pub fn resolve(sel: &Selector, views: &[WsView],
      cwd: &Path, caller: Option<&str>) -> Resolution` : règles — espaces `gone` ignorés sauf par `Id` ; `Bare` essaie
      `Id`, puis `Name`, puis `Branch`, la première forme qui trouve gagne ; `Pr(n)` → `linked_review` `github:n` ou
      `gitlab:n` ; `Issue::Number(n)` → `linked_issue` `github:n` ou `gitlab:n` ; `Key(k)` → `linked_issue` qui finit
      par `/<k>` sous `linear:` ou `jira:` ; `Url` → `linked_issue == linked` et, si le projet a une `forge`, même
      hôte et même dépôt ; `Path(p)` et `Active` par `deepest` ; `Active` : `caller` s'il désigne un espace vivant,
      sinon `deepest(cwd)`.
    - `pub fn deepest(views: &[WsView], path: &Path) -> Resolution` : espaces dont le dossier est un ancêtre ou égal
      de `path` **composant par composant** (`Path::starts_with`), le plus long gagne, égalité → `Many`.
  - `projects/resolve.rs` : `pub(crate) async fn workspace_resolve(projects: &Projects, req: v1::WorkspaceResolve) ->
    Result<v1::WorkspaceResolved, v1::Error>` : vues construites avec `fs::canonicalize` (dans `spawn_blocking` ;
    échec → chemin tel quel), `cwd` et `path:` canonisés de même ; `parse` en erreur → `invalid_argument` ; `None` →
    `selector_not_found` (« no workspace matches the selector ») ; `Many` → `workspace_id` vide et candidats ; `One` →
    identifiant et son candidat. `server.rs` : bras 148.
  - `select.rs` : `#[derive(Args)] pub(crate) struct WorkspaceArg { #[arg(long = "workspace", visible_alias =
    "worktree", value_name = "SÉLECTEUR")] pub workspace: Option<String> }` ; `pub(crate) async fn workspace(conn:
    &Connection, selector: Option<&str>) -> Result<String, Failure>` : défaut `active` ; `path:` rendu absolu
    (`std::path::absolute`) ; `cwd` = dossier courant ; `caller` = `NYRIS_WORKSPACE_ID` ; ambigu → `selector_ambiguous`
    avec `candidates` (`[{"id","name","branch","project"}]`) et, en texte, une ligne par candidat ; `active` introuvable
    → `selector_not_found`, « Pas dans un espace Nyris : passez --workspace » ; démon sans `app.command.v1` et valeur
    nue → rendue telle quelle comme identifiant (repli), sinon `capability_missing`.
  - `term new --workspace` prend `WorkspaceArg` (une valeur nue reste un identifiant valable).
- [ ] **Step 1 : tests rouges** :
  - `selector.rs` : `parse_forms` (chaque préfixe ; `pr:#12` → `Pr(12)` ; `pr:abc` → `Err` ; `issue:412` ;
    `issue:ABC-123` → `Key` ; `issue:https://github.com/o/r/issues/412` → `Url { linked: "github:412", host:
    "github.com", repo: Some("o/r") }` ; `https://gl.example.com/g/sub/r/-/issues/45` → `gitlab:45`, dépôt `g/sub/r` ;
    `https://linear.app/acme/issue/ABC-12/titre` → `linear:acme/ABC-12` ; `https://acme.atlassian.net/browse/PROJ-7` →
    `jira:acme.atlassian.net/PROJ-7` ; `current` → `Active` ; `branch:refs/heads/x` → `Branch("x")` ; `""` → `Err`) ;
    `bare_tries_id_then_name_then_branch` (valeur égale au nom de A et à la branche de B → A) ; `ambiguous_name` ;
    `active_prefers_caller_then_cwd` ; `stale_caller_falls_back_to_cwd` ; `deepest_wins_component_wise` (`/src/app` et
    `/src/app/sub`, cwd `/src/app/sub/x` → sub ; cwd `/src/app-2` → `None`) ; `gone_only_by_id` ;
    `pr_on_two_forges_is_ambiguous` (`github:12` et `gitlab:12`) ; `issue_key_under_two_sources_is_ambiguous` ;
    `issue_url_checks_forge` (forge `github.com` `o/r`, URL de `o/autre` → `None`).
  - `tests/projects.rs` (démon réel) : `resolve_through_symlink` (espace ajouté par un chemin qui passe par un lien,
    `cwd` donné en chemin réel → trouvé) ; `resolve_error_codes` (`name:absent` → `selector_not_found` ; `pr:x` →
    `invalid_argument`).
  - `tests/project.rs` (CLI) : `term_new_workspace_accepts_selector` (`term new --workspace name:<nom>` → terminal dans
    cet espace) ; `ambiguous_selector_lists_candidates` (deux espaces de même nom, `--json` → sortie 1, code
    `selector_ambiguous`, deux candidats).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p nyris-cli -- --test-threads=3
  selector parse_ resolve deepest ambiguous term_new_workspace` → FAIL.
- [ ] **Step 3 :** implémenter (runtime, démon, puis CLI).
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « sélecteurs d'espace : formes d'Orca, résolution par le démon ».

### Task 7 : démon — relais `AppCommand` (voie D)

**Files :** Create `crates/nyris-daemon/src/app_relay.rs`, `crates/nyris-daemon/tests/app_relay.rs` ; Modify
`crates/nyris-daemon/src/{server.rs,lib.rs}` ; Test : `#[cfg(test)]` de `app_relay.rs`, `tests/app_relay.rs`.

**Interfaces :**
- Consumes : `ConnHandle { tx, id, kind, peer }` (genre effectif et pid du pair, tâche 4), `ClientCaps.app_command`,
  `uuid`.
- Produces :
  - `pub(crate) struct AppRelay` : `register(&self, conn: &ConnHandle, relays: bool)` (genre effectif `Desktop`
    seulement ; le pid vient de `conn.peer`) ; `touch(&self, conn_id: u64)` ; `disconnected(&self, conn_id: u64)` ; `connected(&self) ->
    bool` (au moins un client de bureau, capacité ou non) ; `app_pids(&self) -> Vec<u32>` ;
    `async fn send(&self, cmd: v1::AppCommand, timeout_ms: u32) -> Result<v1::AppCommandResult, v1::Error>` ;
    `fn done(&self, conn_id: u64, done: v1::AppCommandDone) -> Result<(), v1::Error>`.
  - Règles de `send` : cible = client de bureau qui annonce `app.command.v1` et dont la **dernière requête reçue**
    (n'importe laquelle, frappe comprise ; l'enregistrement compte pour la première) est la plus récente ; `id` =
    `ac-` + UUID v4 ; `timeout_ms` 0 → 5 000, plafond 60 000 ; aucune cible → `app_unavailable` (« Nyris app is not
    open ») ; envoi par `conn.tx.send(Event(AppCommand))` **directement**, jamais par la diffusion de `push_events` ;
    attente d'un `oneshot` ou du délai → `app_timeout` ; déconnexion de la cible → la commande en vol rend
    `app_unavailable` aussitôt ; `done.ok` faux → l'`Error` de l'app telle quelle (`unsupported` si absente) ; vrai →
    `AppCommandResult { focused }`.
  - Règles de `done` : `id` inconnu ou connexion autre que la cible → `not_found`, la commande en vol reste en
    attente.
  - `server.rs` : `State.relay: Arc<AppRelay>` ; `serve` enregistre un client `Desktop`, appelle `touch` à chaque
    requête lue, `disconnected` à la sortie ; bras 146 → `relay.send` ; 147 → `relay.done(conn.id, …)` → `Empty` ;
    `status()` remplit `app_connected = relay.connected()`.
- [ ] **Step 1 : tests rouges** (`tests/app_relay.rs`, démon réel ; faux clients de bureau par
  `client::connect(…, ClientKind::Desktop)`, qui annoncent la capacité depuis la tâche 1 ; le démon de test reconnaît
  l'exécutable du test comme l'app par le fichier `test-seams` de la tâche 4) :
  - `relay_round_trip` (le bureau reçoit `AppCommand` avec un `id` non vide et le `DiffOpen` envoyé, répond `{ok,
    focused: true}` → l'appelant `Cli` reçoit `focused: true`) ;
  - `no_app_unavailable` (seulement des connexions `Cli` → `app_unavailable` en moins de 100 ms) ;
  - `most_recent_desktop_wins` (bureaux A puis B ; B envoie un `GetStatus` → commande vers B ; puis A en envoie un →
    vers A) ;
  - `foreign_done_ignored` (B répond à l'`id` envoyé à A → B reçoit `not_found` ; la réponse de A, ensuite, fait le
    résultat) ;
  - `target_disconnect_is_immediate` (A reçoit puis se ferme → `app_unavailable` en moins de 1 s, `timeout_ms` 5 000) ;
  - `timeout_is_app_timeout` (A ne répond pas, `timeout_ms` 200 → `app_timeout`, entre 200 et 1 000 ms) ;
  - `status_app_connected` (aucun bureau → faux ; un bureau → vrai ; fermé → faux).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon --test app_relay -- --test-threads=3` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « démon : relais des commandes d'interface vers l'app ».

### Task 8 : app — exécuteur des commandes d'interface, garde du focus ; `windows/doc.rs` dans le runtime (voie A)

**Files :** Create `crates/nyris-app/src/app_command.rs`, `crates/nyris-runtime/src/windows.rs` ; Modify
`crates/nyris-app/src/{windows/doc.rs,windows/*.rs (appelants de bounds),daemon_link.rs,dock.rs,main.rs,diff/mod.rs,
chat/mod.rs,usage/stats_view.rs}`, `crates/nyris-runtime/src/lib.rs` ; Test : `#[cfg(test)]` de `app_command.rs`,
`windows.rs` (runtime).

**Interfaces :**
- Consumes : `LinkEvent::Event`, `Link::{global, connection, window_showing}` (J4a, J4c), `SpaceDoc::update`,
  `Doc::{insert_tab, activate, remove_tab, set_title, tab_of}`, `Node::insert_subtree` (J4a, J4b),
  `close_guard::probe` (J4a), `reveal_terminal`, `reveal_space` (J6c), `open_diff` (J5b), `open_chat` (J7a), vue
  `stats` (J6d), `Connection::app_command_done` (tâche 1).
- Produces :
  - `nyris-runtime/src/windows.rs` : `WinKind`, `WinState`, `WinRecord`, `WindowsDoc`, `parse_windows`,
    `to_json_windows` passés tels quels en `pub` (J4c), sauf `WinRecord.bounds: WinBounds` avec `pub struct WinBounds
    { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }` (le runtime, lié par la CLI, ne tire pas gpui) ; JSON
    inchangé ; leurs tests partent avec eux. `new_window_id` reste dans l'app.
  - `windows/doc.rs` de l'app : `pub(crate) use nyris_runtime::windows::*;` + `pub(crate) fn to_px(b: WinBounds) ->
    Bounds<Pixels>` et `pub(crate) fn from_px(b: Bounds<Pixels>) -> WinBounds` ; chaque lecture ou écriture de
    `rec.bounds` dans `windows/` passe par elles.
  - `open_diff(spec, activate: bool, window, cx)`, `open_chat(chat_id, workspace_id, activate: bool, window, cx)` et
    l'ouverture de la vue `stats` gagnent `activate` : `false` insère l'onglet (`insert_tab(tab, false)`) sans toucher
    l'onglet actif ; les appelants existants passent `true`.
  - `dock.rs` : `pub(crate) fn request_attention()` : macOS `NSApplication::sharedApplication(mtm)
    .requestUserAttention(NSRequestUserAttentionType::InformationalRequest)` ; ailleurs rien (`// ponytail:` indice
    d'urgence X11 et clignotement Windows quand un utilisateur Linux ou Windows le demandera) ; un compteur de test
    (`#[cfg(test)]`) relève les appels.
  - `app_command.rs` :
    - `pub(crate) struct LastKey(pub Option<Instant>)` (global), posé par `cx.observe_keystrokes` dans `init(cx)` avec
      `cx.background_executor().now()` (horloge pilotée par `advance_clock` en test).
    - `pub(crate) const FOCUS_QUIET: Duration = Duration::from_secs(1);` ; `pub(crate) enum Gate { Allow, Typing,
      Background }` ; `pub(crate) fn gate(last_key: Option<Instant>, now: Instant, frontmost: bool) -> Gate` (pur :
      pas au premier plan → `Background` ; frappe depuis moins de 1 s → `Typing` ; sinon `Allow`).
    - `pub(crate) fn execute(cmd: v1::AppCommand, cx: &mut App) -> v1::AppCommandDone` (même `id` ; `focused` = focus
      demandé et `Gate::Allow`). Fenêtre visée : `WindowFocus.window_id`, sinon `window_showing` de l'espace, sinon la
      fenêtre active, sinon la première fenêtre complète ; aucune → `not_found`. Premier plan =
      `window.is_window_active()` de la fenêtre visée. Par variante :

      | Variante | Toujours | Focus demandé et `Allow` | Focus demandé et `Background` |
      |---|---|---|---|
      | `WorkspaceShow` | — | `reveal_space`, focus dans son panneau actif | `request_attention()` |
      | `TerminalFocus` | — | `reveal_terminal` | `request_attention()` |
      | `WindowFocus` | — | `activate_window` | `request_attention()` |
      | `DiffOpen`, `ChatOpen`, `PageOpen("stats")` | onglet inséré sans activation (ou onglet existant laissé tel quel) | onglet activé, focus dedans | onglet inséré, `request_attention()` |
      | `TabCommand` `ACTIVATE` | — | onglet activé | `request_attention()` |
      | `TabCommand` `RENAME` | `set_title` | — | — |
      | `TabCommand` `CLOSE` | sonde `close_guard::probe` : panneau occupé → `tab_busy`, sinon `remove_tab`, sans dialogue | — | — |
      | `PaneSplit` | feuille `new_terminal_id` insérée à droite ou en bas de `terminal_id` dans son onglet | panneau neuf focalisé | `request_attention()` |

      `Typing` : rien de ce qui change l'onglet actif, le panneau actif ou la fenêtre active ; le reste de la ligne
      « Toujours » a lieu. Cible inconnue → `not_found` ; `PageOpen` autre que `stats` (dont `skills`, `plugins`) et
      `kind` absent → `unsupported` (J8c et J8e ajoutent leurs pages).
    - `daemon_link.rs` : `LinkEvent::Event` portant `Event::AppCommand` → `execute` → `app_command_done` lancé en
      tâche (une réponse par commande, même en erreur).
- [ ] **Step 1 : tests rouges** :
  - runtime `windows.rs` : les tests de `windows/doc.rs` de J4c, déplacés, verts à l'identique (JSON de `bounds`
    inchangé).
  - `app_command.rs` (`TestAppContext`, faux démon `test_support::fake_daemon_with`) : `gate_rules` (aucune frappe →
    `Allow` ; frappe à 0,5 s → `Typing` ; à 1,2 s → `Allow` ; fenêtre inactive → `Background`) ;
    `diff_opens_without_stealing` (`DiffOpen` sans focus → onglet `diff` ajouté, onglet actif inchangé, `focused:
    false`) ; `focus_refused_while_typing` (`simulate_keystrokes("a")`, `advance_clock(500 ms)`, `TerminalFocus` avec
    focus → panneau actif inchangé, `focused: false` ; `advance_clock(1,1 s)` puis même commande → panneau changé,
    `focused: true`) ; `background_requests_attention` (fenêtre inactive, `WindowFocus` avec focus → compteur
    d'attention à 1, fenêtre non activée, `focused: false`) ; `tab_close_refuses_busy` (sonde occupée → `ok: false`,
    `tab_busy`, onglet présent ; libre → retiré) ; `unknown_target_not_found` ; `skills_page_unsupported` ;
    `one_done_per_command` (le faux démon relève exactement un `AppCommandDone` portant le même `id`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-app -- --test-threads=3 windows app_command
  gate_rules` → FAIL.
- [ ] **Step 3 :** déplacer `windows/doc.rs`, implémenter l'exécuteur.
- [ ] **Step 4 :** → PASS ; tests J4c, J5b, J6c, J7a de l'app verts.
- [ ] **Step 5 :** commit « app : commandes d'interface relayées, focus gardé ; ui.windows dans le runtime ».

### Task 9 : confirmation humaine par l'app (`ConfirmHuman`), empreinte liée, repli dans le terminal (après 8)

**Files :** Create `crates/nyris-daemon/src/confirm.rs`, `crates/nyris-app/src/confirm_modal.rs` ; Modify
`crates/nyris-daemon/src/{server.rs,app_relay.rs,lib.rs}`, `crates/nyris-app/src/{app_command.rs,main.rs}`,
`crates/nyris-cli/src/{consent.rs,main.rs}`, `crates/nyris-runtime/src/client.rs` ; Test : `#[cfg(test)]` de
`confirm.rs`, `confirm_modal.rs`, `consent.rs`, `crates/nyris-daemon/tests/app_relay.rs`.

**Interfaces :**
- Consumes : `HumanConfirm`, `HumanConfirmed`, `ConfirmHuman` (tâche 1), `ConnHandle.peer`, `caller_human_possible`,
  `caller_tty_trusted` (tâche 4), `AppRelay::send` (tâche 7), l'exécuteur et `dock::request_attention` (tâche 8),
  `consent::{human, ask_held, confirm_destructive, approve_plan, grant_full_access}` (tâche 5).
- Produces :
  - `confirm.rs` (démon) :
    - `pub(crate) fn action_digest(method: &request::Method) -> String` (SHA-256 hexadécimal de l'encodage `prost` de
      la méthode, recalculé par le démon ; les méthodes confirmables n'ont aucun champ `map`, dont l'ordre
      d'encodage varierait) ;
    - `pub(crate) fn describe(method: &request::Method, state: &State) -> Option<String>` : résumé en français rédigé
      par le démon (exception à la règle « messages du démon en anglais » : ce texte est montré à l'humain) ; J8a :
      `ProjectRemove` → « Oublier le projet « <nom> » : <n> espaces, ses terminaux seront fermés » ; méthode inconnue
      → `None` → `unsupported` (jamais de oui en aveugle). J8b ajoute l'accès complet, J8c à J8e les installations.
      Amendement (pré-vol J8, C16) : le commentaire de `describe` pose la règle « une méthode confirmable n'a aucun
      champ `map` » ; J8e T12 la vérifie pour tout J8.
    - `pub(crate) struct Confirmations` : `grant(&self, conn_id: u64, digest: String)` (usage unique, 5 min) ;
      `take(&self, conn_id: u64, method: &request::Method) -> bool` (vrai seulement pour la même connexion et
      l'empreinte recalculée de cette méthode ; consommée) ; nettoyée à la fermeture de la connexion. Aucune requête
      de J8a ne l'exige (une suppression accepte `--yes`) ; J8b la demande pour l'accès complet.
    - bras 151 `HumanConfirm` : décode `action` (échec → `invalid_argument`) ; `caller_human_possible` faux →
      `confirmation_required` ; une fenêtre de l'app disponible (`AppRelay`) → `ConfirmHuman { digest, summary }`
      relayé avec `timeout_ms` (défaut 120 s, plafond 300 s) : oui → `grant` et `HumanConfirmed { digest, via_app:
      true }` ; non → `cancelled` ; délai → `app_timeout` ; sans app : `tty_confirmed` vrai et `caller_tty_trusted`
      vrai → `grant`, `via_app: false` ; sinon `app_unavailable`. Le résumé ne vient jamais du client.
  - `app_relay.rs` : `send` accepte le plafond propre à `ConfirmHuman` ; pas de garde du focus pour elle (la modale
    ne prend pas le focus : demande d'attention si l'app n'est pas devant).
  - `confirm_modal.rs` (app) : fenêtre modale sur la fenêtre de devant (« Nyris demande votre accord », résumé du
    démon, empreinte abrégée à 12 signes, boutons « Annuler » par défaut et « Confirmer ») ; seuls comptent un clic sur
    « Confirmer » ou `⌘↩` / `Ctrl+Entrée` dans la modale, et rien pendant les 500 premières ms après son affichage
    (une frappe déjà en vol ne confirme pas) ; `Échap`, fermeture ou fenêtre fermée → refus ; une modale à la fois,
    les suivantes attendent leur tour. `pub(crate) fn accepts(shown_at: Instant, now: Instant, source: Input) -> bool`
    (pur). `app_command.rs` : `ConfirmHuman` → modale, puis `AppCommandDone { ok: oui }` (refus : `ok` faux,
    `cancelled`).
  - `client.rs` : `human_confirm(&self, action: &request::Method, tty_confirmed: bool, timeout_ms: u32) ->
    Result<v1::HumanConfirmed, ClientError>`.
  - `consent.rs` : `pub(crate) async fn confirm(conn: &Connection, human: bool, action: &request::Method, question:
    &str, ask: impl FnOnce(&str) -> bool) -> Result<(), Failure>` (`human` = `consent::human(conn, json)`, `ask` =
    `ask_stdin` hors test) : `human` faux → `confirmation_required` (sortie 3), rien d'envoyé ; `human_confirm(…,
    false)` → oui : `Ok` ; `cancelled` → sortie 1 ; `app_unavailable` → repli : `caller_tty_trusted` vrai, tenue
    `HumanPromptHold`, `ask(question)`, puis
    `human_confirm(…, true)` (refusé par le démon → `confirmation_required`). Amendement (pré-vol J8, C1) : les
    fonctions pures de la tâche 5 (`confirm_destructive`, `approve_plan`, `grant_full_access`) restent la décision des
    branches `--yes`, `--approve` et « personne pour répondre », testées telles quelles ; elles ne joignent pas l'app
    (ni connexion ni action). Tout chemin où un humain répond passe par `confirm` ou par :
    `pub(crate) async fn approve(conn: &Connection, approve: Option<&str>, human: bool, action: &request::Method,
    digest: &str, plan: &str, ask: impl FnOnce(&str) -> bool) -> Result<String, Failure>` : `Some(d)` → `Ok(d)` sans
    question ; `None` et `human` → `confirm(conn, true, action, plan, ask)` → `Ok(digest)` ; `None` sans humain →
    `plan_approval_required`, extra `"digest"` (même texte qu'`approve_plan`). `project rm` : `yes` → `Ok`, sinon
    `confirm(conn, human, &Method::ProjectRemove(req), …)`. J8c et J8e passent par `approve` avec la requête exacte
    (`SkillApply`, `PluginInstall`) ; test `approve_asks_app_with_action` (faux démon : `HumanConfirm.action` égale la
    méthode passée ; sans humain → `plan_approval_required`, rien d'envoyé).
- [ ] **Step 1 : tests rouges** :
  - `confirm.rs` : `digest_is_stable` (même `ProjectRemove` encodé deux fois → même empreinte ; autre identifiant →
    autre) ; `grant_is_single_use_and_bound` (`take` par une autre connexion → faux ; méthode différente → faux ;
    même → vrai puis faux ; au-delà de 5 min → faux) ; `describe_unknown_is_none`.
  - `confirm_modal.rs` : `accepts_rules` (clic à 0,6 s → vrai ; `⌘↩` à 0,2 s → faux ; `Entrée` seul → faux ;
    `Échap` → faux) ; `modal_click_confirms` (`TestAppContext` : `ConfirmHuman` → modale visible avec le résumé ;
    `advance_clock(600 ms)`, clic sur « Confirmer » → `AppCommandDone { ok: true }`) ; `modal_escape_refuses`.
  - `tests/app_relay.rs` (démon réel, bureau du test) : `confirm_via_app_grants_digest` (connexion `Cli` humaine
    (sous `peer_root`) → `HumanConfirm` de `ProjectRemove` → le bureau reçoit `ConfirmHuman` dont `summary` cite le
    nom du projet, répond oui → `HumanConfirmed { via_app: true }` et `take` vrai pour cette méthode) ;
    `confirm_refused_is_cancelled` ; `confirm_needs_human_possible` (enfant sous un faux `claude` → refus immédiat,
    aucun `ConfirmHuman` reçu par le bureau) ; `tty_fallback_only_without_app` (bureau connecté : `tty_confirmed`
    vrai ne donne rien sans la modale ; aucun bureau et `caller_tty_trusted` vrai → `via_app: false` ; aucun bureau
    et terminal hébergé → `app_unavailable`).
  - `consent.rs` (faux démon) : `confirm_paths` (`human` faux → sortie 3, aucune requête reçue ; `HumanConfirmed` →
    `Ok`, `ask` jamais appelé ; `cancelled` → sortie 1 ; `app_unavailable` et `caller_tty_trusted` faux → sortie 3,
    `ask` jamais appelé ; `app_unavailable`, confiance, `ask` oui, second `HumanConfirm` avec `tty_confirmed` →
    `Ok`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -p nyris-cli -- --test-threads=3 digest_
  grant_ describe_ accepts_ modal_ confirm_ tty_fallback approve_asks` → FAIL (`approve_asks` : Amendement (pré-vol
  J8, C1)).
- [ ] **Step 3 :** implémenter ; `// ponytail:` en tête de `confirm_modal.rs` sur le code natif doté de
  l'Accessibilité (voir « Ce qui reste ouvert »).
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « confirmation humaine dans l'app, liée à l'empreinte de l'action ».

### Task 10 : `nyris open`, `nyris status` enrichi, `NYRIS_CLI` (après 7)

**Files :** Create `crates/nyris-cli/src/{open.rs,relay.rs}` ; Modify `crates/nyris-cli/src/main.rs`,
`crates/nyris-daemon/src/{terminals/mod.rs,agents/mod.rs}`,
l'appel `process::spawn` des trois adaptateurs de chat (J7a `chat/claude/launch.rs`, J7c, J7e) ; Test : `#[cfg(test)]`
de `open.rs`, `crates/nyris-cli/tests/cli.rs`, `crates/nyris-daemon/tests/{terminals.rs,chat.rs}`, test J7c
`codex_env_and_home`.

**Interfaces :**
- Consumes : `Status.app_connected` (tâche 7), `client::spawn_detached`, `Failure`, `need_cap`, `within` (tâche 5),
  `hook_binary()` (J6a), `SpawnSpec.extra_env` (J7a).
- Produces :
  - `relay.rs` : `pub(crate) const NEEDS_APP: &str = "Demande l'app Nyris ouverte (nyris open).";` (posé en
    `after_help` des commandes qui relaient ; `agent-context` le lit en tâche 11) ; `pub(crate) const
    RELAY_TIMEOUT_MS: u32 = 5_000;` ; `pub(crate) async fn send(conn: &Connection, kind: v1::app_command::Kind, focus:
    bool) -> Result<v1::AppCommandResult, Failure>` (`need_cap`, puis `within(RELAY_TIMEOUT_MS + 2 s)` : la réponse
    du démon arrive avant le délai de la CLI).
  - `open.rs` : `pub(crate) enum AppTarget { Bin(PathBuf), Bundle(PathBuf) }` ; `pub(crate) fn app_target(exe: &Path,
    app_bin: Option<&OsStr>) -> AppTarget` (`NYRIS_APP_BIN` non vide → `Bin` absolu ; sous macOS, `exe` dans
    `<X>.app/Contents/MacOS/` → `Bundle(<X>.app)` ; sinon `Bin(exe.with_file_name("nyris-app" + EXE_SUFFIX))`) ;
    `pub(crate) fn launch(paths: &Paths, t: &AppTarget) -> Result<(), Failure>` (`Bin` → lancé par un intermédiaire qui
    sort aussitôt, attendu : Unix `/bin/sh -c '"$0" </dev/null >/dev/null 2>&1 &' <bin>`, Windows `cmd /c start ""
    <bin>` ; l'app est ainsi rattachée à `init` / `launchd` et ne descend pas du terminal de l'appelant, sans quoi le
    démon la rabaisserait en CLI (tâche 4) ; absent →
    `app_unavailable` « Binaire de l'app introuvable : <chemin> (NYRIS_APP_BIN pour un autre chemin) » ; `Bundle` →
    `/usr/bin/open [--env NYRIS_HOME=<dossier>] <paquet>`, `--env` seulement si la CLI a `NYRIS_HOME`) ;
    `pub(crate) const APP_WAIT: Duration = Duration::from_secs(10);` ; `pub(crate) async fn run(paths: &Paths, focus:
    bool, json: bool) -> Result<(), Box<dyn Error>>` : app connectée → rien, ou `relay::send(WindowFocus { "" },
    true)` avec `--focus` ; sinon `launch`, puis `GetStatus` toutes les 100 ms jusqu'à `app_connected` (10 s au plus,
    sinon `app_unavailable` « L'app lancée ne s'est pas connectée en 10 s (le démon n'accepte comme app que <nyris-app à
    côté du démon>) » : `NYRIS_APP_BIN` choisit ce que `open` lance, jamais ce que le démon tient pour l'app). JSON `{"launched": bool, "focused":
    bool}` ; texte « app ouverte », « app déjà ouverte », « fenêtre mise devant », « demande d'attention faite ».
  - `main.rs` : `Command::Open { #[arg(long)] focus: bool }` (« Ouvre l'app Nyris et attend sa connexion au démon ») ;
    `status` : JSON gagne `app_connected`, `pty_host_pid`, `pty_host_version` (`null` si inconnus) ; texte gagne
    « app : connectée » ou « app : fermée » et « pty-host : pid <n> · version <v> » (« inconnu » sinon).
  - `NYRIS_CLI` : `terminals/mod.rs` pose `NYRIS_CLI=<hook_binary()>` à côté de `NYRIS_HOOK` (même règle : absent si
    le binaire manque) ; `agents/mod.rs` : `pub(crate) fn cli_env() -> Option<(String, String)>` ; les trois
    adaptateurs de chat l'ajoutent à `extra_env`. `scrub_nyris_env` ne change pas.
- [ ] **Step 1 : tests rouges** :
  - `open.rs` : `launched_app_is_orphaned` (Unix : `Bin` vers un script qui écrit son `ppid` puis dort → le `ppid`
    lu n'est pas le pid du test ; le script est tué à la fin) ; `app_target_rules` (`NYRIS_APP_BIN=rel/app` → `Bin` absolu ; `/x/Nyris.app/Contents/MacOS/nyris` →
    `Bundle("/x/Nyris.app")` sous macOS ; `/x/target/debug/nyris` → `Bin("/x/target/debug/nyris-app")`).
  - `tests/cli.rs` : `status_json_has_fields` gagne les trois clés ; `status_text_and_json` (`pty_host_pid > 0`,
    `pty_host_version == CARGO_PKG_VERSION`, `app_connected == false`, texte « pty-host : pid ») ; `open_launches_and_waits` (`NYRIS_APP_BIN` =
    script qui crée un fichier témoin ; le test attend le témoin puis se connecte en `Desktop` → `nyris --json open`
    sort avec 0 et `{"launched": true, "focused": false}`) ; `open_is_noop_when_connected` (bureau déjà connecté → `{
    "launched": false }`, témoin absent) ; `open_focus_relays_window_focus` (le bureau du test reçoit `WindowFocus {
    window_id: "" }` avec `focus` vrai, répond `focused: false` → JSON `focused: false`).
  - `tests/terminals.rs` : `terminal_env_has_nyris_cli` (le shell écrit `env` : `NYRIS_CLI` absolu, fichier existant,
    égal à `NYRIS_HOOK`).
  - `tests/chat.rs` (J7a) : `chat_children_env` affirme en plus `NYRIS_CLI` présent et absolu. J7c `codex_env_and_home`
    devient « aucune `NYRIS_*` hormis `NYRIS_CLI` » (même règle pour les chats, spec §5.2 ; Amendement (pré-vol J8,
    C17) : J10a y ajoutera `NYRIS_CHAT_ID` et `NYRIS_AGENT_TOKEN`, déjà admis par J7a — report J10 du pré-vol J7). Inchangés et verts : J7a
    `child_env_has_no_nyris_vars`, J6d `no_nyris_env_in_server`, J6e `generation_cannot_act`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-cli -p nyris-daemon -- --test-threads=3 status_ open_
  app_target nyris_cli chat_children_env codex_env` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS, avec les trois tests inchangés.
- [ ] **Step 5 :** commit « cli : nyris open, état de l'app et du pty-host ; NYRIS_CLI dans terminaux et chats ».

### Task 11 : `nyris agent-context`, sous-commande `skills` vide, chargeur des guides (voie C)

**Files :** Create `crates/nyris-cli/{build.rs,src/agent_context.rs,src/guide.rs,src/skills.rs,
tests/agent_context.rs,tests/fixtures/agent-context.json,tests/fixtures/guides/bad.md}` ; Modify
`crates/nyris-cli/src/main.rs` ; Test : `#[cfg(test)]` de `guide.rs`, `agent_context.rs`, `tests/agent_context.rs`.

**Interfaces :**
- Consumes : `Cli::command()` (`clap::CommandFactory`), `YesArg` (tâche 5), `relay::NEEDS_APP` (tâche 10).
- Produces :
  - `build.rs` : parcourt `guides/<sujet>/*.md` (dossier absent ou vide accepté) et écrit `$OUT_DIR/guides.rs` :
    `pub(crate) static GUIDES: &[Guide] = &[Guide { topic: "<sujet>", reference: None | Some("<nom>"), text:
    include_str!("<chemin absolu>") }, …];` trié ; `index.md` → `reference: None`, `<nom>.md` → `Some("<nom>")` ;
    `cargo:rerun-if-changed=guides`. J8b dépose `guides/nyris-cli/index.md`, J8c `guides/nyris-cli/skills.md`, J8d
    `mcp.md`, J8e `plugin.md` : aucune ligne partagée.
  - `guide.rs` : `pub(crate) struct Guide { pub topic: &'static str, pub reference: Option<&'static str>, pub text:
    &'static str }` ; `include!(concat!(env!("OUT_DIR"), "/guides.rs"))` ; `pub(crate) fn find(topic: &str, reference:
    Option<&str>) -> Option<&'static Guide>` ; `pub(crate) fn cited_commands(text: &str) -> Vec<Vec<String>>` (chaque
    code en ligne ou ligne de bloc de code qui commence par `nyris ` ou `$NYRIS_CLI ` : les mots suivants jusqu'au
    premier qui commence par `-` ou `<`, ou qui sort de `[a-z0-9-]`) ; `pub(crate) fn check_command(root:
    &clap::Command, words: &[String]) -> Result<(), String>` (descend par nom ou alias tant que le nœud a des
    sous-commandes ; mot inconnu → `Err("nyris <chemin> : sous-commande inconnue")` ; s'arrête à une feuille).
  - `skills.rs` : `#[derive(Subcommand)] pub(crate) enum SkillsCommand {}` (vérifié : clap 4.6.10 accepte l'enum vide ;
    `nyris skills` seul sort avec 2). `main.rs` : `#[command(hide = true)] Skills { #[command(subcommand)] action:
    SkillsCommand }`, bras `match action {}`. J8b ajoute `get|list` et retire `hide`, J8c le reste.
  - `agent_context.rs` (en-tête : Orca `introspection.ts`) : `pub(crate) fn schema(root: &clap::Command) -> Value` :
    `{"cli": "nyris", "version": "<CARGO_PKG_VERSION>", "json": "<règle d'évolution du JSON, texte de la spec>",
    "exit_codes": {"0": "réussi", "1": "échec", "2": "usage", "3": "confirmation ou approbation humaine requise",
    "124": "--timeout d'une commande wait dépassé"}, "global_args": [...], "commands": [...]}` ; une entrée par
    commande non cachée (groupes et feuilles) : `path` (noms canoniques), `about`, `aliases`, et pour une feuille
    `args` (`name`, `long`, `short`, `value_name`, `help`, `required`, `positional`, `takes_value`, `multiple`,
    `possible_values` ; `help`, `version` et le `--json` global exclus), `destructive` (la feuille a l'argument `yes`),
    `needs_app` (`get_after_help()` égal à `NEEDS_APP`), `json` (vrai : avec `--json`, toute commande écrit un objet,
    `{}` sans résultat).
  - `main.rs` : `Command::AgentContext` (« Schéma des commandes, pour les agents (JSON) ») ; `Term` gagne
    `visible_alias = "terminal"` (`workspace`/`worktree` arrive avec J8b) ; `agent-context` est servi **avant**
    `Paths::resolve`, sans démon.
- [ ] **Step 1 : tests rouges** :
  - `guide.rs` : `cited_commands_extracts` (« `nyris term new --json` puis `$NYRIS_CLI project list <id>` » →
    `[["term","new"],["project","list"]]`) ; `check_command_accepts_alias` (`terminal list`) ;
    `bad_guide_fails` (texte de `tests/fixtures/guides/bad.md`, qui cite `nyris term nope` → `Err` contenant
    « nope ») ; `every_guide_cites_real_commands` (chaque entrée de `GUIDES`, vide en J8a, passe `check_command` ;
    J8b à J8e le gardent vert) ; `find_unknown_is_none`.
  - `agent_context.rs` : `marks_from_clap` (commande synthétique : feuille avec `YesArg` → `destructive` vrai ; feuille
    `after_help(NEEDS_APP)` → `needs_app` vrai ; autre → faux) ; `hidden_commands_absent` (`hook`, `skills` absents).
  - `tests/agent_context.rs` : `agent_context_golden` (sortie de `nyris agent-context`, `version` retiré, égale à
    `tests/fixtures/agent-context.json` ; `NYRIS_UPDATE_GOLDENS=1` la réécrit ; chaque plan J8b à J8e régénère le
    golden et relit le diff) ; `agent_context_without_daemon` (`NYRIS_DAEMON_BIN` absent, `NYRIS_HOME` vide → sortie 0,
    aucun socket créé) ; `project_rm_is_destructive` (entrée `project rm` : `destructive` vrai ; `term list` faux).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-cli -- --test-threads=3 guide agent_context marks_ hidden_
  bad_guide` → FAIL.
- [ ] **Step 3 :** implémenter ; générer le golden une fois (`NYRIS_UPDATE_GOLDENS=1`) et le relire.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « cli : agent-context tiré de clap, sous-commande skills, guides embarqués ».

### Task 12 : `nyris diagnostics memory` (voies D puis C)

**Files :** Create `crates/nyris-daemon/src/diagnostics.rs`, `crates/nyris-cli/src/diagnostics.rs` ; Modify
`crates/nyris-runtime/src/proc.rs` (J6a), `crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/main.rs` ; Test :
`#[cfg(test)]` de `proc.rs`, `crates/nyris-daemon/tests/app_relay.rs`, `crates/nyris-cli/tests/cli.rs`.

**Interfaces :**
- Consumes : pid et version du pty-host (tâche 4), `AppRelay::app_pids` (tâche 7), `Terminals` (pid et titre de
  chaque terminal vivant), `memory::resident_bytes` (J4a, pour comparaison).
- Produces :
  - `proc.rs` : `pub fn resident_bytes(pid: u32) -> Option<u64>` (macOS `proc_pidinfo(PROC_PIDTASKINFO)`
    `pti_resident_size`, comme `memory.rs` de J4a ; Linux `/proc/<pid>/statm` 2ᵉ champ × `sysconf(_SC_PAGESIZE)` ;
    Windows `None`, `// ponytail: GetProcessMemoryInfo quand Windows sera visé`) ; `pub fn descendants(pid: u32) ->
    Vec<u32>` (macOS `proc_listchildpids` en profondeur ; Linux une lecture de `/proc/*/stat` en table des parents ;
    Windows vide ; ensemble des vus contre les boucles).
  - `diagnostics.rs` (démon) : `pub(crate) async fn collect(state: &State) -> v1::Diagnostics` (en `spawn_blocking`) :
    `daemon` (pid propre), `pty_host` (si pid connu), une ligne `app` par pid de `app_pids`, une ligne `terminal` par
    terminal vivant (`terminal_id`, `label` = titre sinon dossier, `children` et `children_bytes` de ses
    descendants) ; illisible → 0. `server.rs` : bras 149.
  - CLI `diagnostics.rs` : `Command::Diagnostics { #[command(subcommand)] action: DiagnosticsCommand }` avec
    `Memory` ; texte : une ligne par processus (`rôle  pid  <x,y> Mo` ; terminal : identifiant, libellé passé par
    `printable`, « + n enfants <x,y> Mo »), puis « total <x,y> Mo » (Mo = octets / 1 048 576, une décimale) ; JSON
    `{"processes": [{"role", "pid", "resident_bytes", "children", "children_bytes", "terminal_id", "label"}],
    "total_bytes": n}`.
- [ ] **Step 1 : tests rouges** :
  - `proc.rs` : `resident_of_self_plausible` (entre 1 Mio et 64 Gio) ; `descendants_of_tree` (`sh -c 'sleep 30 &
    wait'` lancé par le test → `descendants(pid)` contient le `sleep` ; tués à la fin) ; `dead_pid_reads_none`.
  - `tests/app_relay.rs` : `diagnostics_lists_roles` (un terminal et un bureau connecté → rôles `daemon`, `pty_host`,
    `app` (pid = celui du test), `terminal` (son identifiant, `resident_bytes > 0`)).
  - `tests/cli.rs` : `diagnostics_memory_json` (clés exactes ; `total_bytes` = somme des `resident_bytes` et
    `children_bytes`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -p nyris-cli -- --test-threads=3
  resident_ descendants dead_pid diagnostics` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « diagnostics : mémoire du démon, du pty-host, de l'app et des terminaux ».

### Task 13 : bout en bout, notices, `features.md` (seule)

**Files :** Create `crates/nyris-cli/tests/e2e.rs` ; Modify `THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test :
`tests/e2e.rs`, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces : un scénario qui suit la promesse « Livré » de la spec : démon réel, un client de bureau du test qui joue
  l'app (répond aux `AppCommand` par `focused: false`).
- [ ] **Step 1 : test** `j8a_socle_end_to_end` :
  - `nyris --json status` → `app_connected` vrai, `pty_host_pid > 0` ;
  - `nyris --json term new --workspace name:<espace>` → `terminal_id` ; `nyris --json term list` le montre
    `agent_marked: true` ;
  - un `WorkspaceShow` avec focus envoyé par `app_command_send` depuis une connexion `Cli` arrive au bureau, avec le
    bon identifiant d'espace ; résultat `focused: false` ;
  - `nyris --json project rm <id>` hors terminal → sortie 3, `confirmation_required` ; avec `--yes` → `{}` ;
  - `nyris --json diagnostics memory` → une ligne `app` au pid du test ;
  - `nyris agent-context` → JSON valide, sans démon nécessaire ;
  - le bureau se ferme : `app_command_send` → `app_unavailable`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-cli --test e2e -- --test-threads=3` → PASS (sinon corriger la
  tâche en cause, pas le test).
- [ ] **Step 3 :** `THIRD_PARTY_NOTICES.md` : section Orca (MIT, `aa011193`) : formes des sélecteurs
  (`workspace-selector.ts`), sortie 3 d'une approbation (`cli-exit-code.ts`), `agent-context` (`introspection.ts`),
  règle « sans changer ce que vous regardez » (`file.ts`), `open` / `status` (`core.ts`), consigne d'accès refusé
  (`skills/orca-cli/SKILL.md`). `docs/features.md` : l. 445 (`open | status`) `[x]` ; l. 449 (`diagnostics memory`)
  `[x]` ; l. 450 (`agent-context`) `[x]` ; l. 483 (`terminal-daemon status`) `[~]` → `nyris status`, `restart` en J14 ;
  l. 495 `[~]` (`--json` et sélecteurs ; `--environment`, `--pairing-code` en J11) ; J10 l. 549 notée « fait par
  J8a ».
- [ ] **Step 4 :** suite complète une fois : `nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, puis
  `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` et `cargo fmt --check` → verts.
- [ ] **Step 5 :** commit « J8a : bout en bout, notices, features.md ».

**Vérification manuelle (propriétaire, non faite par les agents) :** Mac AZERTY, `NYRIS_HOME` de test, Nyris lancé
depuis `target/Nyris.app` : `nyris open` ouvre l'app ; `nyris open --focus` pendant une frappe → demande d'attention,
pas de changement de focus ; un Codex en `workspace-write` qui lance `nyris status` reçoit `daemon_access_denied` ;
dans un terminal de l'app, `nyris project rm <id>` pose la question ; dans un terminal créé par `nyris term new`, elle
n'est pas posée (sortie 3) ; `nyris term send` dans un terminal qui affiche une question de Nyris → `term_send_refused`.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Commandes du §5.5 (`workspace`, `tab`, `window`, `file diff`, `term focus|split|wait`…) sur `select::workspace`, `relay::send`, `consent::*` | J8b |
| `agent send` : règle 3 du coordinateur (`ConnHandle.peer`, `guard::input_refused`, cadre « Contenu non fiable » ; en-tête d'expéditeur avec J10a, sans `not_in_run` : Amendement (J10)) | J8b tâche 10 |
| Terminaux ouverts par `term split`, coéquipiers et travailleurs : marqués par le genre effectif de la tâche 4 | J8b, J10 |
| Accès complet : `consent::confirm` puis `Confirmations::take` exigé par le démon ; `describe` de `AgentLaunch` | J8b tâche 10 |
| `describe` des installations (skills, MCP, plugins) | J8c, J8d, J8e |
| Confirmation de la même empreinte par le téléphone (biométrie, clé humaine) au point `HumanConfirm` | J11 |
| Jamais l'autorisation TCC / Accessibilité de Nyris prêtée aux processus de ses terminaux ; pilotage par un assistant séparé | J12 |
| `agent launch --full-access` par `consent::grant_full_access` | J8b tâche 10 |
| Tronc du guide `nyris-cli`, `skills get|list`, alias `workspace`/`worktree` | J8b |
| Pages `skills` et `plugins` dans l'exécuteur (`PageOpen`) | J8c, J8e |
| `plan_changed` porte la nouvelle empreinte (sortie 3 déjà réglée) | J8c, J8e |
| Golden `agent-context` régénéré à chaque plan | J8b à J8e |
| `nyris` dans le `PATH`, `terminal-daemon restart` | J14 |

## Self-review

- **Couverture de la spec** : §5.2 (forme, `--json`, évolution, erreurs, codes de sortie, bac à sable, `hook`,
  `NYRIS_CLI`, suppressions, installations, qui répond, accès complet, sortie lisible, `open`, `status`, `diagnostics
  memory`, `agent-context`) → tâches 5, 10, 11, 12 ; §5.3 → 6 ; §5.4 (relais, focus, garde, connexion visée,
  `windows/doc.rs`) → 1, 7, 8 ; §5.8 Q14 → 11 ; §5.15 → 2 ; §5.16 ligne J8a → 1 (sauf `HumanPromptHold.terminal_id`,
  retiré : règle 2) ; §6 lignes J8a (sélecteurs, codes, accès complet, humain ou agent, `agent-context`, guide,
  `app_command_relay`) → 5, 6, 7, 11. Règles du coordinateur : 0 → 4 ; 1 → 3, 4, 5 ; 2 → 3, 4, 5 ; 4 → 9 ;
  `agent send` → J8b tâche 10, nommé. Hors J8a et nommés : commandes du §5.5 (J8b), lectures sans l'app (J8b, sur
  `windows.rs` posé ici).
- **Types** : `Failure`, `need_cap`, `within` (T5) repris en T6, T10, T12 ; `AppRelay::{connected, app_pids}` (T7)
  repris en T10, T12 ; `NEEDS_APP` (T10) repris en T11 ; `TerminalInfo.agent_marked` (T1, T3) et `PeerIdentity` (T3, rempli en T4) repris en
  T4, T5, T7, T9 ; `HelloAck` 5–7 (T1, rempli en T4) lu en T5 et T9 ; `AppRelay::send` (T7) et `consent::*` (T5)
  repris en T9 ; `HostHello` 5–6 rempli en T4, lu en T10 et T12 ;
  `open_diff(…, activate, …)` et `open_chat(…, activate, …)` changent de signature en T8 seulement.
- **Review Focus** : les cinq lignes ont leur test dans la tâche propriétaire.
- **Proportion** : signatures, valeurs et assertions ; aucun corps de fonction hormis les règles que les tests ne
  fixent pas (ordre `Bare`, table de l'exécuteur).
