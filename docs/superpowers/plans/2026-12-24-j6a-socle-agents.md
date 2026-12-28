# J6a — Socle agents : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J6 compte cinq plans, **J6a → (J6b ∥ J6c) → (J6d ∥ J6e)** (spec §7). **J6a** (ce plan, 12 tâches) donne
l'état de chaque agent sans rien installer chez lui : catalogue et détection, identité des terminaux, sous-commande
cachée `nyris hook`, OSC 7501 protégé contre la contrefaçon, machine d'état, nom du processus au premier plan, import
des réglages d'agent d'Orca, pastille d'onglet. J6a démarre **après la fusion des cinq plans J5** sur `j3-projets` ;
chaque implémenteur relit les fichiers partagés avant de les toucher (section « Merge notes »).

**Goal :** dans un terminal Nyris, un agent du catalogue (Claude, Codex, omp…) est reconnu et son état (au repos,
travaille, a besoin de vous, a fini, en échec) s'affiche sur l'onglet, que l'état vienne d'un hook posé à la main
(`nyris hook`), d'OSC 7501, du titre ou du seul processus au premier plan ; une sortie de programme ne peut ni forger
cet état ni faire écrire une réponse dans la ligne de commande ; un hook ne fait jamais échouer un agent.

**Architecture :** nouveau module `crates/nyris-daemon/src/agents/` (catalogue effectif, détection, jetons, réception
des hooks, dossier d'attente, machine d'état, OSC 7501) ; le catalogue lui-même et la construction d'`argv` vivent dans
`crates/nyris-runtime/src/agents.rs` (partagés par le démon, la CLI et, en J6b, l'app). Le scanner OSC existant
(`terminals/osc.rs`) gagne des repères ; la session (`terminals/session.rs`) retient ses réponses le temps de décider de
la sonde 7501. La CLI gagne `nyris hook`, cachée. L'état vit dans `TerminalInfo.agent` et se relit par
`AgentStatesGet` à chaque `AgentChanged`. Côté app, une pastille dans `tab_bar.rs` (J4a).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, `serde_json`, `sha2` 0.11, `uuid` 1 (fonction
`v4` activée, tâche 3), `libc` 0.2, clap 4, gpui `=0.3.0`, gpui-kit `1.0.0`. **Aucun crate nouveau** (spec §3).
`crates/nyris-protocol/build.rs` gagne `nyris/v1/agent.proto`. `nyris-cli` gagne `sha2` et `libc` (unix) en
dépendances (déjà dans le workspace).

**Spec :** `docs/superpowers/specs/2026-12-24-j6-agents-design.md` (commit `ab642a6`) : §2 objectifs 1–2, §3 en entier,
§4 « source de l'état » et « transport », §5.1, §5.2, §5.3 en entier, §5.4 en entier, §5.5 (commande des hooks seulement :
texte figé), §5.17 (toutes les tables), §5.18 (ligne J6a, codes d'erreur), §5.19, §5.21, §5.22 (lignes `nyris hook`,
détection, événement → pastille), §5.23 (pastille), §6 (lignes J6a), §7 « J6a », §8 (lignes J6a), §9 décisions 1, 2,
19, 24, 25. Contrôle du constructeur : `.superpowers/sdd/j6-spec-builder-check.md` (questions 3, 6, 9, 10, 11, 13 en
partie, 15 « pty-host ancien »). Plans modèles : `2026-12-24-j5a-socle-git.md`, `2026-12-24-j4a-socle-onglets.md`.

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`)** : clone local (chemin donné au
dispatch). Utiles : `src/shared/agent-launch/catalog/{tui-agent-config,tui-agent-config-types}.ts` (catalogue),
`src/shared/program-status/{protocol,query-responder}.ts` (OSC 7501), `src/shared/agent-status/contracts/
agent-status-types.ts`, `src/main/agent-hooks/server-claude-status-rules.ts`, `src/main/agent-hooks/hook-precedence.ts`,
`src/shared/agent-status/agent-title-status.ts`, `src/shared/agent-launch/startup/agent-resume-argv.ts`,
`src/shared/settings/default-global-settings.ts` (clés d'agent). Chaque fichier qui reprend une valeur ou une règle le
dit dans son en-tête ; notices en tâche 12.

## Carte du parallélisme

Ordre : **(1 → 2) → (voie D : 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10 → 11 ∥ voie A : 12a) → 12b.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1, 2 | `proto/nyris/v1/{agent.proto,daemon.proto,terminal.proto,pty_host.proto}`, `nyris-protocol/{build.rs,src/lib.rs}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{server.rs,db.rs}`, `migrations/0011_agents.sql` |
| 2 | **D** (démon, CLI, pty-host) | 3–11 | `nyris-runtime/src/{agents.rs,proc.rs,lib.rs}`, `nyris-daemon/src/{agents/*,terminals/{mod.rs,session.rs,osc.rs,restore.rs},projects/{orca_import.rs,runner.rs},pty_host.rs,server.rs,db/agents.rs}`, `nyris-pty-host/src/{process_inspect.rs,server.rs}`, `nyris-cli/src/{main.rs,hook.rs}`, tests |
| 2 | **A** (app) | 12a | `nyris-app/src/{tab_bar.rs,daemon_link.rs,agent_badge.rs}`, `nyris-runtime/src/client.rs` (une ligne du `Hello`) |
| 3 | seule | 12b | bout en bout, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- **Plafond machine** : J6a tourne seul, les voies D et A vont donc ensemble, chacune dans son worktree et son
  `target/` ; deux agents lourds au plus. Fusion D puis A avant 12b.
- **Tâches 1 et 2 seules** : elles figent le contrat et le schéma ; la voie A travaille ensuite sur faux démon
  (`test_support::fake_daemon_with`), la voie D ne touche jamais l'app.

**Numéros** (spec §3 ; recoupés avec les en-têtes des plans J4a, J5d et J5e : J5e finit à `Request` 84, `Response` 43,
`Event` 13, `Workspace` 40, sans migration ; J5d a `0010` ; J4a prend `TerminalCreate` 8–9 et `TerminalInfo` 10–11) :

| Message | J6a | Libre après J6a (J6b et J6c partent de là) |
|---|---|---|
| `Request` (oneof) | 85 `agent_catalog_get`, 86 `agent_detect`, 87 `agent_states_get`, 88 `agent_hook_event` | 89 |
| `Response` (oneof) | 45 `agent_reply` (`AgentReply { oneof catalog, states }` ; 44 est pris par J5e, `cleanup_started`) | 46 |
| `Event` (oneof) | 14 `agent_changed` | 15 |
| `Workspace` / `WorkspaceUpdate` / `WorkspaceCreate` | aucun | 41 / 14 / 13 |
| `TerminalCreate` | aucun | 10 |
| `TerminalInfo` | 12 `agent` (`AgentState`) | 13 |
| `Probe` (`terminal.proto`) | 2 `command` | 3 |
| `InspectOk` (`pty_host.proto`) | 3 `name` | 4 |
| `OperationResult` | aucun | 8 |
| Migration | `0011_agents.sql` (toutes les tables de J6) | `0012` (après J6) |
| Capacité | `agent.v1` (`CAP_AGENT`), annoncée en tâche 10 | `agent.usage.v1`, `agent.assist.v1` |

Si un plan J5 a pris l'un de ces numéros à sa fusion, la tâche 1 renumérote à la valeur libre suivante et met à jour
cette table avant tout le reste (spec §3).

**Fichiers que J6a crée** : `proto/nyris/v1/agent.proto` ; `crates/nyris-runtime/src/{agents.rs,proc.rs}` ;
`crates/nyris-daemon/src/agents/{mod.rs,settings.rs,detect.rs,token.rs,hooks.rs,spool.rs,state.rs,status_osc.rs,
foreground.rs}`, `crates/nyris-daemon/src/db/agents.rs`, `crates/nyris-daemon/migrations/0011_agents.sql`,
`crates/nyris-daemon/tests/agents.rs` ; `crates/nyris-cli/src/hook.rs`, `crates/nyris-cli/tests/hook.rs` ;
`crates/nyris-app/src/agent_badge.rs`.

## Global Constraints

Repris de la spec (mot pour mot pour ce qui touche J6a) :

- **Numéros** : la table ci-dessus ; « Protocole additif, nouveau fichier `proto/nyris/v1/agent.proto` (feuille sans
  import) importé par `daemon.proto`, `terminal.proto` et `worktree.proto` ». J6a n'importe que dans `daemon.proto` et
  `terminal.proto` (`worktree.proto` en J6e).
- Face à un démon sans `agent.v1`, `Connection` refuse localement les quatre requêtes d'agent par `unknown_method`,
  sans rien envoyer ; une seule réponse, 45 `AgentReply`, sert le catalogue et les états.
- « Un client sans ces capacités ne voit rien de nouveau. Une app J6 face à un démon plus ancien masque pastilles,
  section Agents et éléments d'usage, avec le toast « Démon trop ancien » de J4 §5.3. »
- « **Taille de trame : 16 Mio.** Un hook de Claude peut porter un fichier entier (`Write`) : `nyris hook` réduit
  l'événement avant l'envoi, plafonné à 64 Kio. » Stdin lu sur 8 Mio au plus.
- « **Pas de serveur HTTP, pas de client HTTP** » ; « **Aucun crate nouveau** ».
- **Commande des hooks, figée** (spec §5.5 ; J6a n'installe rien, mais `nyris hook` doit l'honorer et les tests
  l'emploient telle quelle) :
  `[ -z "$NYRIS_HOOK" ] || "$NYRIS_HOOK" hook claude >/dev/null 2>&1 || : # nyris-agent-hook` (`codex` pour Codex).
- **`nyris hook`** : lit ses arguments sans jamais échouer (argument inconnu ignoré) ; sort aussitôt avec 0 si
  `NYRIS_TERMINAL_ID` est vide ou n'est pas un UUID ; sort **toujours** avec 0 ; **n'écrit rien sur stdout** ; se
  connecte par `client::connect`, **jamais `ensure_daemon`** ; délai 300 ms, puis dossier d'attente ; ni l'invite ni
  le code ne quittent son processus.
- **Environnement des terminaux** : `NYRIS_TERMINAL_ID`, `NYRIS_AGENT_TOKEN` (128 bits, renouvelé à chaque lancement du
  shell), `NYRIS_HOOK` (chemin absolu du binaire `nyris` livré avec le démon), `NYRIS_WORKSPACE_ID`. Le démon garde
  l'**empreinte SHA-256** du jeton (`terminals.agent_token_hash`) et rejette `bad_agent_token`. Le démon **retire
  toutes les variables `NYRIS_*`** de l'environnement de chaque processus qu'il lance hors d'un terminal.
- **Dossier d'attente** : `$NYRIS_HOME/agents/spool/<terminal>.jsonl`, nom validé comme UUID, 0600, `O_NOFOLLOW`,
  1 Mio par terminal, 16 Mio pour le dossier ; vidé au démarrage, à chaque `AgentHookEvent` du même terminal et toutes
  les 5 s tant qu'il n'est pas vide ; lignes de plus de 24 h jetées ; `transcript_path` accepté seulement sous
  `~/.claude`, `CLAUDE_CONFIG_DIR` ou `CODEX_HOME`.
- **Ordre** : par session, tout événement dont `stamp_ms` est inférieur au dernier appliqué est jeté. **Agents
  imbriqués** : un changement de session (`SessionStart`, `SessionEnd`) n'est accepté que si le pid joint est le groupe
  au premier plan du terminal ; les autres événements de ce pid sont ignorés.
- **États** : `idle`, `working`, `blocked{permission|question|auth}`, `done`, `error` ; priorité hooks > OSC 7501 >
  titre > processus ; repli 7501 quand un hook est muet depuis 2 min sur un état que le programme a quitté.
- **OSC 7501** : réponse exacte à la sonde `ESC]7501;?:states=idle,working,done,blocked,error:kinds=permission,
  question,auth ESC\` (sans espace ; `ESC` = 0x1b, `ESC\` = ST), jamais pendant le rejeu d'une restauration ; bornes
  d'Orca (4 096 octets, `msg` décodé ≤ 2 048, contrôles C0 refusés) ; `app=claude-code` → `claude`. Sonde répondue et
  rapports acceptés **seulement si le processus au premier plan est un agent du catalogue** ; réponse placée **avant
  celle à DA1**. Un pty-host d'avant J6 ne rend pas `InspectOk.name` : nom inconnu, sans erreur, 7501 ignoré.
- **OSC 9 et 777** : `OSC 9 ; <texte>` (hors `9;4`) et `OSC 777 ; notify ; <titre> ; <texte>`, bornés à 256 caractères,
  contrôles C0, C1 et bidi retirés. J6a les lit et les range dans l'état (`AgentState.line` pour un agent, `notice`
  sinon) ; leur notification système est J6c.
- **Titre** : glyphe tournant (`⠁`–`⣿`) = `working`, `✳` = `idle` (Orca `agent-title-status.ts`), seulement sans hook
  ni 7501 pour ce terminal.
- **Détection** : recherche dans le `PATH` de l'environnement de connexion, **sans lancer le binaire** ; relancée à la
  connexion d'une app, au plus toutes les 5 min, et sur `AgentDetect { force: true }`.
- **Réglages** : `agents.default`, `agents.disabled`, `agents.<id>.command`, `agents.<id>.args` dans `settings.json` ;
  **pas de variables d'environnement par agent** ; `agentDefaultEnv` d'Orca jamais importé (noms seuls, au rapport).
- **Budgets** : `nyris hook` hors Nyris = aucun lancement ; dans Nyris ≤ 20 ms p50, ≤ 500 ms au pire (200 ms d'attente de stdin, puis 300 ms d'envoi) ; événement →
  pastille ≤ 150 ms (regroupement de 100 ms compris) ; détection des 47 agents ≤ 50 ms.
- **Codes d'erreur stables** de J6a : `bad_agent_token`, `not_an_agent_terminal`, `invalid_argument`, `unsupported`.
  Messages anglais (convention du démon), passés par `redact` (J5a).
- **Licences** : catalogue, événements, correspondances d'états, sonde et grammaire 7501, règles de titre crédités
  dans `THIRD_PARTY_NOTICES.md` ; aucun fichier d'Orca repris tel quel.

Règles du dépôt et de la machine :

- **Jamais ouverts ni lus** : les crates `terminal`, `terminal_view`, `settings`, `workspace`, `pane`, `git`, `git_ui`
  et les crates d'agent de Zed (GPL), ni aucune autre crate GPL, ni Kitty, ni Ghostty, ni rien sous
  `~/Library/Application Support/orca`, `~/.claude`, `~/.codex`, ni aucun fichier d'identifiant ou d'usage. Aucune
  commande réseau ; les CLI d'agents ne se consultent que par `--help`. Le dire à chaque sous-agent.
- `gpui`, `gpui_platform`, `gpui_util` `=0.3.0` ; `gpui-kit = "1.0.0"`, jamais la feature `gpui-fast`.
- **Démon vérité** : l'app n'écrit que par `nyris_runtime::client::Connection`. `AgentHookEvent` passe par la
  `WriteGate` (`mutates()`) ; un refus (démon qui s'arrête) fait écrire l'événement au dossier d'attente par la CLI.
  Jamais `projects.db()` tenu pendant un `await` d'inspection du pty-host.
- **Tests** : `nyris-app` est un binaire, tests dans le crate ; tests au démon réel `#[cfg(all(test, unix))]`, binaires
  construits avant (`nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host -p nyris-cli`),
  `NYRIS_REQUIRE_DAEMON_TESTS=1`. **Aucun `sleep` dans un test** : attente d'un état réel avec échéance
  (`harness::wait`, `test_support::until`), horloge simulée (`tokio::time::pause`) pour les délais. Un faux agent
  (script `sh` dans le processus enfant) peut dormir. Aucun vrai `claude`, `codex` ni `omp` lancé par un test.
- **Anti-code-mort (C6)** : tout item `pub(crate)` ajouté a un appelant hors test à la porte de sa tâche ; les items
  `pub` de `nyris-runtime` en sont exemptés.
- **Interface en français**, libellés exacts donnés par la tâche 12 ; couleurs par `NyrisTokens` (J1) : `agent_working`
  premier plan (`foreground`, jamais l'ambre du focus et du non-lu) + icône d'activité, `agent_waiting` danger, `agent_done` succès, `agent_idle` atténué. L'état ne passe jamais par la seule couleur
  (icône du motif, libellé accessible).
- **Machine** : `uptime` avant un build complet ; `nice -n 10 cargo … -j 3`, tests `-- --test-threads=3` ; les
  implémenteurs ne lancent jamais `nyris-app` (tests sans tête) ; aucun processus laissé derrière soi.
- Portes par tâche : `cargo fmt --all`, `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`. CI verte sur macOS,
  Linux, Windows.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit -F <fichier>`, message en
  français dont la dernière ligne est la ligne `Claude-Session:` fournie au dispatch.

## Review Focus

1. **Un `claude` tapé hors de Nyris, ou avec un `nyris` plus ancien que l'entrée posée** : le hook ne lance rien
   (variable vide), ou sort avec 0 sur un argument inconnu, sans rien écrire sur stdout ni bloquer Claude →
   `hook_inert_outside_nyris`, `hook_never_fails` (Task 7).
2. **`cat` d'un fichier qui contient une sonde et un rapport 7501, dans un simple shell** : aucune réponse n'arrive dans
   la ligne de commande, aucun état ni texte de notification n'apparaît → `forged_status_in_shell_ignored` (Task 9).
3. **Démon redémarré seul pendant qu'un agent travaille** : ses hooks suivants sont acceptés (empreinte du jeton en
   base), le dossier d'attente écrit pendant l'arrêt est rejoué → `token_survives_daemon_restart` (Task 8),
   `spool_replayed_after_restart` (Task 8).
4. **Un `claude -p` lancé par l'outil Bash d'un agent** (même `NYRIS_TERMINAL_ID`, même jeton) : son `SessionStart` ne
   remplace pas la session du terminal → `nested_agent_session_ignored` (Task 8).
5. **`NYRIS_TERMINAL_ID=../../x` ou un lien symbolique posé à la place du fichier d'attente** : rien n'est écrit hors
   du dossier, rien n'est suivi → `spool_rejects_traversal_and_symlink` (Task 7).

---

### Task 1 : contrat — `agent.proto`, capacité, champs de terminal et de sonde, méthodes du client (seule)

**Files :** Create `proto/nyris/v1/agent.proto` ; Modify `proto/nyris/v1/{daemon.proto,terminal.proto,pty_host.proto}`,
`crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs`
; Test : `#[cfg(test)]` de `client.rs`, `server.rs`.

**Interfaces :**
- Produces :
  - `agent.proto` (en-tête : capacité `agent.v1`, chaînes vides = absent, feuille sans import ; crédit Orca pour les
    états et les motifs) :
    - `enum AgentStatus { AGENT_STATUS_UNSPECIFIED = 0; IDLE = 1; WORKING = 2; BLOCKED = 3; DONE = 4; ERROR = 5; }` ;
      `enum BlockKind { BLOCK_KIND_NONE = 0; PERMISSION = 1; QUESTION = 2; AUTH = 3; }` ; `enum StateSource {
      STATE_SOURCE_NONE = 0; HOOK = 1; OSC = 2; TITLE = 3; PROCESS = 4; }` (préfixes complets dans le fichier).
    - `AgentState { string agent = 1; AgentStatus status = 2; BlockKind kind = 3; string line = 4; string session_id =
      5; string title = 6; int64 resumed_at = 7; bool seen = 8; StateSource source = 9; uint32 subagents = 10; int64
      since_ms = 11; string notice = 12; }` (`agent` : identifiant du catalogue ; `line` : `msg` 7501 ou message de
      hook ; `resumed_at` rempli en J6b ; `notice` : dernier OSC 9 / 777, J6c le notifie).
    - `AgentInfo { string id = 1; string name = 2; bool installed = 3; bool enabled = 4; string command = 5; }`
      (`command` : commande effective après surcharge) ; `AgentCatalog { repeated AgentInfo agents = 1; string
      default_agent = 2; int64 detected_at = 3; }`.
    - Requêtes : `AgentCatalogGet {}` ; `AgentDetect { bool force = 1; }` ; `AgentStatesGet {}` ; `LineHashes {
      string path = 1; repeated fixed64 hashes = 2; }` ; `AgentHookEvent { string terminal_id = 1; bytes token = 2;
      string agent = 3; string event = 4; int64 stamp_ms = 5; uint32 agent_pid = 6; string session_id = 7; string
      transcript_path = 8; string cwd = 9; string permission_mode = 10; string model = 11; string source = 12; string
      reason = 13; string notification_type = 14; string message = 15; string session_title = 16; string tool_name =
      17; string agent_id = 18; bytes prompt_hash = 19; string prompt_title = 20; string effort = 21; string
      config_dir = 22; string version = 23; repeated LineHashes lines = 24; /* 25 réservé à J6d : StatusLineUsage
      usage */ }` (`event` : nom de l'agent tel quel, ou
      `StatusLine` pour `nyris hook <agent> statusline` ; `prompt_hash` : SHA-256 de l'invite normalisée ;
      `config_dir` : `CLAUDE_CONFIG_DIR` ou `CODEX_HOME`).
    - Réponses : `TerminalAgent { string terminal_id = 1; AgentState state = 2; }` ; `AgentStates { repeated
      TerminalAgent items = 1; }`. Événement : `AgentChanged { repeated string terminal_ids = 1; }`.
  - `daemon.proto` : `import "nyris/v1/agent.proto";` ; oneofs aux numéros de la table. `terminal.proto` :
    `import "nyris/v1/agent.proto";`, `TerminalInfo.agent = 12` (`AgentState`, absent hors agent), `Probe.command = 2`
    (`string`, vide = inconnu). `pty_host.proto` : `InspectOk.name = 3` (`string`, nom court du processus au premier
    plan, vide = inconnu). `build.rs` liste `agent.proto`.
  - `nyris-protocol` : `pub const CAP_AGENT: &str = "agent.v1";`.
  - `client.rs` : `agent_catalog(&self) -> Result<v1::AgentCatalog, ClientError>`, `agent_detect(&self, force: bool)
    -> Result<v1::AgentCatalog, _>`, `agent_states(&self) -> Result<Vec<v1::TerminalAgent>, _>`,
    `agent_hook_event(&self, ev: v1::AgentHookEvent) -> Result<(), _>` ; chacune exige `CAP_AGENT` (erreur locale
    `unsupported`, aucune requête envoyée, comme `require` de `CAP_LAYOUT_WORKSPACE`). Le `Hello` de l'app **n'annonce
    pas encore** `CAP_AGENT` (tâche 12a).
  - `server.rs` : bras 85–88 → erreur `unsupported` (« not implemented yet »), remplacés tâche par tâche ; `mutates()`
    gagne `AgentHookEvent` (pas les trois autres) ; `CAPABILITIES` **inchangé** (la tâche 10 annonce `CAP_AGENT`) ;
    `forwards` ne transmet `AgentChanged` qu'aux clients qui annoncent `agent.v1` (`ClientCaps.agent`).
- [ ] **Step 1 : tests rouges** :
  - `client.rs` : `agent_methods_need_agent_cap` (faux démon sans `agent.v1` → `agent_states` en `unsupported` local,
    aucune requête reçue ; avec la capacité → la requête 87 part).
  - `server.rs` : `agent_requests_routed_but_unsupported` (85–88 → `unsupported` ; `AgentHookEvent` passe par
    `mutates`, `AgentStatesGet` non) ; `agent_changed_only_to_agent_clients` ; `capabilities_unchanged_before_states`.
  - `nyris-protocol` : `agent_messages_roundtrip` (un `TerminalInfo` avec `agent` encodé, relu à l'identique ; un
    `TerminalInfo` d'avant J6 relu avec `agent` absent).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « contrat agent.v1 : catalogue, états, hooks ».

### Task 2 : migration `0011` — toutes les tables de J6 (seule, après 1)

**Files :** Create `crates/nyris-daemon/migrations/0011_agents.sql`, `crates/nyris-daemon/src/db/agents.rs` ; Modify
`crates/nyris-daemon/src/db.rs` (`MIGRATIONS`, `mod agents`) ; Test : `#[cfg(test)]` de `db/agents.rs`,
`crates/nyris-daemon/tests/db.rs`.

**Interfaces :**
- Produces :
  - `0011_agents.sql` (spec §5.17, mot pour mot pour les colonnes) : `agent_sessions (id TEXT PRIMARY KEY, terminal_id
    TEXT /* NULL : session de chat de J7, sans terminal */, workspace_id TEXT, agent TEXT NOT NULL, session_id TEXT NOT NULL, transcript_path TEXT, cwd TEXT NOT
    NULL, account_id TEXT, model TEXT, effort TEXT, permission_mode TEXT, title TEXT, state TEXT NOT NULL, started_at
    INTEGER NOT NULL, last_event_at INTEGER NOT NULL, last_session_end_reason TEXT, ended_at INTEGER, end_reason TEXT,
    resumed_at INTEGER, resume_count INTEGER NOT NULL DEFAULT 0)` + index `(terminal_id, ended_at)` ; `agent_lines
    (workspace_id TEXT NOT NULL, path TEXT NOT NULL, hash INTEGER NOT NULL, agent TEXT NOT NULL, at INTEGER NOT NULL,
    PRIMARY KEY (workspace_id, path, hash))` + index `(workspace_id, at)` ; `agent_generated (key TEXT PRIMARY KEY,
    kind TEXT NOT NULL, text TEXT NOT NULL, created_at INTEGER NOT NULL)` ; `agent_accounts (id TEXT PRIMARY KEY,
    provider TEXT NOT NULL, label TEXT NOT NULL, home TEXT NOT NULL, position INTEGER NOT NULL, paused INTEGER NOT NULL
    DEFAULT 0, is_default INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL)` ; `usage_readings (provider,
    account_id, window, used_percent REAL, resets_at INTEGER, observed_at INTEGER NOT NULL, source TEXT NOT NULL,
    PRIMARY KEY (provider, account_id, window))` ; `usage_scan (path TEXT PRIMARY KEY, size INTEGER, mtime INTEGER,
    offset INTEGER, bad_lines INTEGER NOT NULL DEFAULT 0, provider TEXT, account_id TEXT, session_id TEXT, cwd TEXT,
    started_at INTEGER, title TEXT)` + index `(cwd)` (colonnes de session : amendement de J6d, découverte des sessions
    pour J6e) ; `usage_keys (provider TEXT, account_id TEXT, key TEXT, path TEXT, day TEXT, model TEXT, input INTEGER,
    output INTEGER, cache_read INTEGER, cache_write INTEGER, PRIMARY KEY (provider, account_id, key))` (amendement de
    J6d : dédoublonnage de Claude entre fichiers, comme Orca `claude-usage/scanner.ts`) ; `usage_daily (day TEXT, provider TEXT, account_id TEXT,
    model TEXT, input INTEGER, output INTEGER, cache_read INTEGER, cache_write INTEGER, cost_micros INTEGER, PRIMARY
    KEY (day, provider, account_id, model))` ; `ALTER TABLE workspaces ADD COLUMN muted INTEGER NOT NULL DEFAULT 0` ;
    `ALTER TABLE terminals ADD COLUMN agent_token_hash BLOB`. Ajoutée à `MIGRATIONS` en `(11, …)`.
  - `db/agents.rs` (seules les fonctions dont J6a a l'usage) : `Db::agent_token_set(&self, terminal_id: &str, hash:
    &[u8; 32]) -> rusqlite::Result<()>` ; `Db::agent_token_hash(&self, terminal_id: &str) -> rusqlite::Result<Option<[u8;
    32]>>` ; `Db::agent_lines_add(&self, ws: &str, path: &str, hashes: &[u64], agent: &str, at: i64) ->
    rusqlite::Result<()>` (insert or replace, puis garde les 200 000 lignes les plus récentes de l'espace). Les autres
    tables n'ont pas de code en J6a.
- [ ] **Step 1 : tests rouges** : `tests/db.rs` `migration_0011_applies_on_j5_base` (une base au schéma `0010` avec un
  terminal et un espace → `0011` appliquée, colonnes `muted` = 0 et `agent_token_hash` NULL ; `agent_sessions`, `agent_lines`, `agent_generated`,
  `agent_accounts`, `usage_readings`, `usage_scan`, `usage_daily` et `usage_keys` présentes ; une ligne
  `agent_sessions` sans `terminal_id` acceptée (chat de J7) ; `usage_scan` porte `provider`, `account_id`,
  `session_id`, `cwd`, `started_at`, `title` et l'index `(cwd)` ; `usage_keys` refuse un second `(provider,
  account_id, key)`) ;
  `db/agents.rs` `token_hash_roundtrip`, `agent_lines_capped` (200 001 empreintes en deux appels → 200 000 gardées, la
  plus ancienne partie ; même `(path, hash)` remplacé, pas doublé).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « base : migration 0011 des agents ».

### Task 3 : catalogue, construction d'`argv`, identifiants de session (voie D)

**Files :** Create `crates/nyris-runtime/src/agents.rs` ; Modify `crates/nyris-runtime/src/lib.rs`, `Cargo.toml`
(workspace : `uuid` features `["v7", "v4"]`), `crates/nyris-runtime/Cargo.toml` (`uuid.workspace = true`) ; Test :
`#[cfg(test)]` de `agents.rs`.

**Interfaces :**
- Produces (tout `pub`, en-tête : Orca `tui-agent-config.ts`, `tui-agent-config-types.ts`, `agent-resume-argv.ts`,
  `default-global-settings.ts`, MIT, commit `aa011193`) :
  - `pub enum PromptMode { Argv, Flag(&'static str), StdinAfterStart, None }` ; `pub enum Resume { None, Flag(&'static
    str) /* claude --resume <id> */, Sub(&'static str) /* codex resume <id> */ }`.
  - `pub struct AgentDef { pub id: &'static str, pub name: &'static str, pub detect: &'static [&'static str], pub
    launch: &'static [&'static str], pub process: &'static [&'static str], pub prompt: PromptMode, pub separator: bool,
    pub model_flag: Option<&'static str>, pub effort_flag: Option<&'static str>, pub session_flag: Option<&'static
    str>, pub resume: Resume, pub default_disabled: bool, pub osc_app: Option<&'static str> }`.
  - `pub static CATALOG: &[AgentDef]` : les 47 entrées d'Orca, dans son ordre, transcrites depuis
    `tui-agent-config.ts` (identifiant, nom, commande et alias de détection, processus attendu, mode d'invite, `--`,
    désactivé par défaut). Les champs Windows, WSL et collage d'Electron ne sont pas repris. Valeurs fixées par la
    spec, qui priment sur Orca : `claude` (`launch ["claude"]`, `session_flag "--session-id"`, `effort_flag
    "--effort"`, `model_flag "--model"`, `Resume::Flag("--resume")`, `osc_app "claude-code"`, `Argv` avec `--`) ;
    `codex` (`launch ["codex", "--no-daemon"]`, `model_flag "-m"`, effort par `-c model_reasoning_effort=<e>`,
    `Resume::Sub("resume")`, `Argv` avec `--`) ; `omp` (`launch ["omp"]`, `session_flag "--session-id"`, `model_flag
    "--model"`, `effort_flag "--thinking"`, `Resume::Flag("--resume")`).
  - `pub fn find(id: &str) -> Option<&'static AgentDef>` ; `pub fn by_process(name: &str) -> Option<&'static AgentDef>`
    (comparaison exacte du nom court ; `node` n'identifie jamais un agent seul) ; `pub fn by_osc_app(app: &str) ->
    Option<&'static AgentDef>`.
  - `pub struct LaunchSpec<'a> { pub command: Option<&'a [String]> /* surcharge */, pub extra_args: &'a [String], pub
    prompt: Option<&'a str>, pub model: Option<&'a str>, pub effort: Option<&'a str>, pub session_id: Option<&'a str>,
    pub permission: Option<&'a str> }` ; `pub fn launch_argv(def: &AgentDef, spec: &LaunchSpec) -> Vec<String>` ;
    `pub struct ResumeSpec<'a> { pub session_id: &'a str, pub model: Option<&'a str>, pub effort: Option<&'a str>, pub
    permission: Option<&'a str> }` ; `pub fn resume_argv(def: &AgentDef, spec: &ResumeSpec) -> Option<Vec<String>>`
    (`None` pour `Resume::None` ; `permission` `default` ou `bypassPermissions` jamais émise, spec §5.7).
  - `pub fn new_session_id() -> String` (UUID v4 en minuscules).
- [ ] **Step 1 : tests rouges** :
  - `catalog_has_47_entries` (47 identifiants uniques ; chacun a `detect` et `launch` non vides) ;
    `catalog_spec_values` (`claude`, `codex`, `omp` comme ci-dessus).
  - `launch_argv_claude` (`session_id "abc"`, modèle `opus`, invite `-x help` → `["claude", "--session-id", "abc",
    "--model", "opus", "--", "-x help"]`) ; `launch_argv_codex_no_daemon` (`["codex", "--no-daemon", "-m", "o3",
    "-c", "model_reasoning_effort=high", "--", "fix"]`) ; `launch_argv_override` (surcharge `["/opt/c", "--x"]` +
    `extra_args` → la surcharge remplace `launch`, arguments à la suite).
  - `resume_argv_rules` (`claude` modèle et effort → `["claude", "--model", "m", "--effort", "high", "--resume",
    "<id>"]` ; permission `default` et `bypassPermissions` jamais émises, `plan` émise ; `codex` → `["codex",
    "resume", "--no-daemon", "<id>"]` (ordre de la spec §5.7) ; agent sans reprise → `None`).
  - `session_ids_are_lowercase_v4` (version 4, aucune majuscule).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « runtime : catalogue des agents (d'après Orca) et arguments de lancement ».

### Task 4 : réglages `agents.*`, détection, `AgentCatalogGet`, `AgentDetect` (voie D)

**Files :** Create `crates/nyris-daemon/src/agents/{mod.rs,settings.rs,detect.rs}` ; Modify
`crates/nyris-daemon/src/{lib.rs (mod agents),server.rs,main.rs}` ; Test : `#[cfg(test)]` de `settings.rs`,
`detect.rs`, `server.rs`.

**Interfaces :**
- Consumes : `nyris_runtime::agents::{CATALOG, AgentDef}`, `terminals::login_env::LoginEnv` (environnement de
  connexion résolu), `Db::setting_get` (J5d/J5e, `daemon_settings`), `Terminals::settings_path()`.
- Produces :
  - `settings.rs` : `pub(crate) struct AgentSettings { pub default: Option<String>, pub disabled: Option<Vec<String>>,
    pub commands: HashMap<String, Vec<String>>, pub args: HashMap<String, Vec<String>> }` ; `pub(crate) fn
    read(settings: &Path, imported: Option<&serde_json::Value>) -> AgentSettings` : clé par clé, `settings.json`
    l'emporte sur l'import d'Orca (`daemon_settings` clé `agents.orca`, tâche 11), qui l'emporte sur le défaut ; une
    valeur mal typée est ignorée avec un `tracing::warn!`, jamais une erreur ; `agents.<id>.env` est ignoré (décision 18
    de la spec).
  - `detect.rs` : `pub(crate) fn which(cmd: &str, path_var: &OsStr) -> Option<PathBuf>` (fichier régulier exécutable
    sous Unix ; `PATHEXT` sous Windows ; jamais lancé) ; `pub(crate) struct Detection { pub at: i64, pub found:
    HashMap<&'static str, PathBuf> }` ; `pub(crate) fn detect(path_var: &OsStr, now: i64) -> Detection`.
  - `mod.rs` : `pub(crate) struct Agents` (dans `State`) ; `Agents::catalog(&self, force: bool) ->
    v1::AgentCatalog` (redétecte si `force`, si jamais détecté, ou si la dernière détection a plus de 5 min ; défaut :
    `agents.default` s'il est installé et activé, sinon `claude` s'il l'est, sinon le premier installé et activé ;
    désactivés : `agents.disabled` sinon ceux d'Orca `default_disabled`) ; `Agents::on_app_connected(&self)` (appelée
    par `server.rs` à un `Hello` de `ClientKind::App`, redétection si la dernière a plus de 5 min).
  - `server.rs` : bras 85 (`AgentCatalogGet` → `catalog(false)`) et 86 (`AgentDetect` → `catalog(force)`) ; réponse 45 (`AgentReply::Catalog`).
- [ ] **Step 1 : tests rouges** :
  - `settings.rs` : `settings_win_over_orca_import` (`settings.json` `{"agents":{"default":"codex"}}` + import
    `{"default":"claude","disabled":["gemini"]}` → défaut `codex`, désactivés `["gemini"]`) ; `bad_types_ignored`
    (`"default": 3` → `None`, pas d'erreur) ; `env_is_ignored`.
  - `detect.rs` : `which_finds_executable_only` (dossier temporaire : `claude` exécutable trouvé, `codex` sans bit
    d'exécution ignoré, un dossier nommé `omp` ignoré) ; `detect_runs_nothing` (un faux `claude` qui écrit un témoin
    s'il est lancé → aucun témoin) ; `detection_budget` (`PATH` de 30 dossiers de 200 fichiers → `detect` en moins de
    50 ms, mesuré une fois, horloge réelle, seuil large ×4 en CI).
  - `server.rs` : `catalog_redetects_after_five_minutes` (`tokio::time::pause` ; deux `AgentCatalogGet` à 4 min
    d'écart → même `detected_at` ; à 6 min → nouveau) ; `detect_force_redetects`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : détection des agents et réglages agents.* ».

### Task 5 : nom du processus au premier plan, sonde enrichie (voie D)

**Files :** Modify `crates/nyris-pty-host/src/{process_inspect.rs,server.rs}`, `crates/nyris-daemon/src/{pty_host.rs,
terminals/mod.rs}` ; Create `crates/nyris-daemon/src/agents/foreground.rs` ; Test : `#[cfg(test)]` de
`process_inspect.rs`, `foreground.rs`, `terminals/mod.rs`.

**Interfaces :**
- Consumes : `foreground_pgrp`, `process_cwd` (J2), `Terminals::foreground` (J2c1), `agents::by_process` (tâche 3).
- Produces :
  - `process_inspect.rs` : `pub fn process_name(pid: i32) -> Option<String>` (macOS : `libc::proc_name` ; Linux :
    `/proc/<pid>/comm` sans le saut de ligne ; autres : `None`). Le serveur du pty-host remplit `InspectOk.name`.
  - `pty_host.rs` : `Inspected { pid: u32, cwd: String, name: Option<String> }` rendu par `client.inspect` (nom vide →
    `None`, cas d'un pty-host d'avant J6).
  - `terminals/mod.rs` : `Terminals::foreground_name(&self, id: &str) -> Option<(u32, String)>` (groupe au premier
    plan et son nom ; `None` sans shell, sans capacité, sans nom) ; `probe` rend aussi le nom : `Probe { state,
    command }` (nom vide si inconnu). La confirmation de fermeture de J4a lit `Probe.command`
    (`close_guard::probe` → `terminal_probe_full`) : « Claude travaille » pour un agent du catalogue, sinon la commande.
  - `foreground.rs` : `pub(crate) struct ForegroundCache` (par terminal : `(pid, nom, lu_à)`) ;
    `ForegroundCache::agent(&self, terms: &Terminals, id: &str, max_age: Duration) -> Option<(u32, &'static
    AgentDef)>` (relit si plus vieux que `max_age`) ; `ForegroundCache::schedule_after_command(&self, id)` (relecture
    à +500 ms et +3 s après un OSC 133 C ; effacé sur 133 A et à la sortie du terminal).
- [ ] **Step 1 : tests rouges** :
  - `process_inspect.rs` : `reads_own_name` (le nom du processus de test, non vide, sans `\n`).
  - `foreground.rs` (faux `Terminals` par fermeture) : `cache_refreshes_when_stale` ; `node_is_not_an_agent` ;
    `old_host_without_name_is_unknown` (`name` vide → `None`, aucune erreur journalisée en `warn`).
  - `terminals/mod.rs` (démon réel, unix) : `probe_reports_foreground_command` (`sleep 30` lancé au shell → `Busy` et
    `command == "sleep"`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « pty-host : nom du processus au premier plan dans la sonde ».

### Task 6 : identité des terminaux — variables, jeton, enfants du démon sans `NYRIS_*` (voie D)

**Files :** Create `crates/nyris-daemon/src/agents/token.rs` ; Modify `crates/nyris-daemon/src/{terminals/mod.rs
(command et ses deux appelants),terminals/restore.rs,projects/runner.rs,main.rs}` et chaque lancement de processus hors
terminal du démon (relevé : `projects/{runner,git,clone,bases}.rs`, `scm/exec.rs` de J5a, exécuteurs de J5d) ; Test :
`#[cfg(test)]` de `token.rs`, `terminals/mod.rs`, `crates/nyris-daemon/tests/agents.rs` (créé).

**Interfaces :**
- Consumes : `Db::agent_token_set`, `Db::agent_token_hash` (tâche 2), `getrandom`, `sha2`.
- Produces :
  - `token.rs` : `pub(crate) fn new_token() -> ([u8; 16], String /* hex */)` ; `pub(crate) fn hash(token: &[u8]) ->
    [u8; 32]` ; `pub(crate) fn check(stored: &[u8; 32], got: &[u8]) -> bool` (comparaison à temps constant,
    `nyris_runtime::token::matches`).
  - `terminals/mod.rs` : `command(&self, terminal_id: &str, argv, env)` (paramètre ajouté) pose dans l'environnement
    du shell `NYRIS_TERMINAL_ID=<id>`, `NYRIS_AGENT_TOKEN=<hex>` (nouveau à chaque appel, empreinte rangée par
    `agent_token_set` **avant** le `Spawn`), `NYRIS_HOOK=<chemin absolu du binaire nyris>`, `NYRIS_WORKSPACE_ID` quand
    le terminal a un espace, et `NYRIS_HOME` seulement si le démon l'a reçu dans son propre environnement. Les mêmes
    variables héritées du démon sont d'abord retirées (un démon lancé depuis un terminal Nyris).
  - `pub(crate) fn hook_binary() -> Option<PathBuf>` (`main.rs` ou `agents/mod.rs`) : `nyris` à côté de l'exécutable du
    démon (`nyris.exe` sous Windows), `None` s'il manque (alors `NYRIS_HOOK` n'est pas posé, journalisé une fois).
  - `pub(crate) fn scrub_nyris_env(cmd: &mut tokio::process::Command)` (ou `std::process::Command`, les deux) :
    `env_remove` de chaque variable `NYRIS_*` présente dans l'environnement du démon ; appelé par chaque lancement hors
    terminal relevé ci-dessus.
- [ ] **Step 1 : tests rouges** :
  - `token.rs` : `token_is_128_bits_hex` ; `check_rejects_other_token`.
  - `terminals/mod.rs` (démon réel, unix) : `terminal_env_has_identity` (`env` lancé dans un terminal → les quatre
    variables, `NYRIS_HOOK` absolu et existant ; l'empreinte en base égale `hash` du jeton vu) ;
    `relaunch_rotates_token` (`TerminalRelaunch` → nouveau jeton, nouvelle empreinte) ;
    `inherited_nyris_vars_replaced` (démon lancé avec `NYRIS_TERMINAL_ID=vieux` → le terminal voit le sien).
  - `tests/agents.rs` : `daemon_children_env` (démon lancé avec `NYRIS_TERMINAL_ID=x` et `NYRIS_AGENT_TOKEN=y` ; un
    script de setup de projet (J3c) qui écrit son `env` dans un fichier → aucune variable `NYRIS_TERMINAL_ID` ni
    `NYRIS_AGENT_TOKEN`, `NYRIS_WORKSPACE_ID` de J3c gardée).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : identité des terminaux pour les hooks d'agents ».

### Task 7 : `nyris hook` — lecture, réduction, empreintes, envoi, dossier d'attente (voie D)

**Files :** Create `crates/nyris-cli/src/hook.rs`, `crates/nyris-runtime/src/proc.rs`, `crates/nyris-cli/tests/hook.rs` ;
Modify `crates/nyris-cli/{src/main.rs,Cargo.toml}`, `crates/nyris-runtime/src/lib.rs` ; Test : `#[cfg(test)]` de
`hook.rs`, `tests/hook.rs`.

**Interfaces :**
- Consumes : `client::connect` (jamais `ensure_daemon`), `Connection::agent_hook_event` (tâche 1), `Paths::resolve`.
- Produces :
  - `proc.rs` : `pub fn parent_pid(pid: u32) -> Option<u32>` (macOS `proc_pidinfo(PROC_PIDTBSDINFO)` ; Linux
    `/proc/<pid>/stat` champ 4 ; Windows `None`).
  - `main.rs` : `Command::Hook { args: Vec<OsString> }` caché (`#[command(hide = true)]`, `trailing_var_arg`,
    `allow_hyphen_values` : clap n'échoue jamais sur ses arguments) ; le bras appelle `hook::run(args)` **avant**
    `Paths::resolve` et renvoie `ExitCode::SUCCESS` quoi qu'il arrive (panique attrapée par `catch_unwind`).
  - `hook.rs` :
    - `pub fn run(args: Vec<OsString>)` : agent = premier argument (`claude`, `codex`, `omp`, sinon ignoré : sortie) ;
      `statusline` en second → mode `StatusLine` ; le reste ignoré.
    - `fn reduce(agent: &str, mode: Mode, raw: &[u8], env: &impl Fn(&str) -> Option<String>) -> Option<v1::AgentHookEvent>`
      (pure) : champs de la table de `AgentHookEvent` ; `message` 512 caractères ; `effort` lu de `effort.level`
      (affichage seulement) ; `prompt_hash` = SHA-256 de `prompt` normalisé (CRLF → LF, espaces de fin de ligne
      retirés) ; `prompt_title` = 48 premiers caractères de la première ligne non vide, coupés au mot ; aucun autre texte
      de l'invite ; pour `PostToolUse` d'un outil d'écriture, `lines` (voir `line_hashes`) ; événement encodé plafonné à
      64 Kio (au-delà : `lines` vidé, puis `message` et `session_title` vidés).
    - `fn line_hashes(tool: &str, input: &serde_json::Value) -> Vec<(String /* chemin */, Vec<u64>)>` : Claude `Write`
      (`content`), `Edit` (`new_string`), `MultiEdit` (`edits[].new_string`) avec `file_path` ; Codex `apply_patch`
      (lignes `+` de chaque fichier du patch ; forme exacte de `tool_input` capturée en fixture depuis la doc publique de
      Codex) ; empreinte = 64 premiers bits du SHA-256 de la ligne sans espaces de fin ; lignes de moins de 4 caractères
      non blancs ignorées.
    - `fn statusline_due(dir: &Path, terminal: &str, now: SystemTime) -> bool` : au plus un envoi toutes les 15 s par
      terminal (date d'un fichier `<terminal>.at` dans `$NYRIS_HOME/agents/statusline/`).
    - `fn spool(dir: &Path, terminal: &str, ev: &v1::AgentHookEvent) -> io::Result<()>` : `terminal` validé UUID ;
      création du dossier en 0700 ; fichier `<terminal>.jsonl` ouvert `O_APPEND | O_CREAT | O_NOFOLLOW`, 0600 ; une ligne
      JSON (`serde_json` du message, `token` en hex) ; refus si le fichier dépasse 1 Mio ou le dossier 16 Mio.
    - Séquence : `NYRIS_TERMINAL_ID` vide ou non UUID → sortie ; stdin lu (8 Mio au plus, au-delà : sortie) ;
      `reduce` ; `stamp_ms` = horloge au lancement ; `agent_pid` = `parent_pid(getppid())` ; envoi par
      `client::connect` + `agent_hook_event` sous `timeout(300 ms)` ; échec ou délai → `spool`. Rien sur stdout, rien
      sur stderr.
- [ ] **Step 1 : tests rouges** :
  - `hook.rs` : `reduce_claude_fixtures` (payloads de la doc de Claude : `SessionStart{source: resume,
    session_title}`, `Notification{notification_type: permission_prompt}`, `UserPromptSubmit` → `prompt_hash` égal à
    celui de `"a\r\nb  \n"` normalisé en `"a\nb\n"`, aucun texte d'invite hors `prompt_title`) ;
    `reduce_codex_fixtures` (schéma de `codex-rs/hooks/src/schema.rs` : `SessionStart`, `PermissionRequest`,
    `Interrupt`) ; `write_of_5_mib_is_reduced` (`PreToolUse` `Write` de 5 Mio → encodé ≤ 64 Kio, aucun octet du
    contenu) ; `line_hashes_rules` (`}` et `*/` ignorés, `let x = 1;  ` égal à `let x = 1;`, `MultiEdit` à deux
    éditions, patch Codex à deux fichiers) ; `statusline_throttled` (deux appels à 10 s → un seul dû ; à 16 s → dû).
  - `tests/hook.rs` (binaire `nyris` réel) : `hook_inert_outside_nyris` (commande figée de la spec lancée par `sh -c`
    sans `NYRIS_HOOK` → code 0, stdout vide, et le binaire n'est pas lancé : `NYRIS_HOOK` pointé sur un script témoin
    absent de l'environnement) ; `hook_never_fails` (`nyris hook`, `nyris hook claude --inconnu x`, `nyris hook
    inconnu`, stdin vide, JSON invalide, `NYRIS_TERMINAL_ID` posé sans démon → code 0, stdout et stderr vides) ;
    `spool_when_no_daemon` (`NYRIS_HOME` temporaire sans démon → une ligne dans `agents/spool/<id>.jsonl`, mode 0600) ;
    `spool_rejects_traversal_and_symlink` (`NYRIS_TERMINAL_ID=../../x` → rien écrit nulle part ; `<id>.jsonl` lien vers
    un fichier témoin → témoin inchangé) ; `spool_capped` (fichier de 1 Mio → ligne refusée).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « CLI : nyris hook, réduction des événements d'agents et dossier d'attente ».

### Task 8 : réception — `AgentHookEvent`, jeton, ordre, pid, dossier d'attente, lignes d'agent (voie D)

**Files :** Create `crates/nyris-daemon/src/agents/{hooks.rs,spool.rs}` ; Modify `crates/nyris-daemon/src/{agents/mod.rs,
server.rs,main.rs}` ; Test : `#[cfg(test)]` de `hooks.rs`, `spool.rs`, `crates/nyris-daemon/tests/agents.rs`.

**Interfaces :**
- Consumes : `token::check`, `Db::agent_token_hash`, `Db::agent_lines_add`, `ForegroundCache` (tâche 5),
  `agents::find`, `redact` (J5a).
- Produces :
  - `hooks.rs` : `pub(crate) enum Accepted { Applied, Stale, NotForeground, Ignored }` ;
    `Agents::accept(&self, ev: v1::AgentHookEvent, now_ms: i64) -> Result<Accepted, v1::Error>` :
    1. terminal inconnu → `not_an_agent_terminal` ; empreinte absente ou différente → `bad_agent_token` ;
    2. `stamp_ms` plus de 24 h avant `now_ms` → `Ignored` ;
    3. `SessionStart` / `SessionEnd` dont `agent_pid` n'est pas le groupe au premier plan (`ForegroundCache`, relu si
       plus vieux que 1 s) → `NotForeground` ; tout autre événement de ce même pid → `NotForeground` ;
    4. par `(terminal, session_id)`, `stamp_ms` inférieur au dernier appliqué → `Stale` ;
    5. `transcript_path` hors de `~/.claude`, de `CLAUDE_CONFIG_DIR` ou de `CODEX_HOME` (venus de `config_dir`) → vidé ;
    6. `lines` : chemin absolu relativisé contre le dossier de l'espace du terminal (hors espace ou hors dossier :
       jeté) puis `agent_lines_add` ;
    7. l'événement passe à la machine d'état (tâche 10 ; jusque-là, rangé dans `last_event`).
  - `spool.rs` : `pub(crate) fn drain(dir: &Path, only: Option<&str>) -> Vec<v1::AgentHookEvent>` (lit puis efface
    chaque `<uuid>.jsonl` ; nom non UUID, lien ou fichier de plus de 1 Mio → effacé sans lecture ; ligne illisible
    sautée) ; `Agents::spool_tick(&self)` : vidé au démarrage, à chaque `AgentHookEvent` accepté du même terminal, et
    toutes les 5 s tant que le dossier n'est pas vide (tâche du démon, arrêtée à l'arrêt) ; chaque événement relu passe
    par `accept`.
  - `server.rs` : bras 88 → `accept` (passe par `WriteGate` : `mutates()`), réponse `Ok` vide ; `NotForeground`,
    `Stale` et `Ignored` sont des succès (journalisés en `debug`).
- [ ] **Step 1 : tests rouges** :
  - `hooks.rs` (faux terminaux) : `stale_event_dropped` (`PermissionRequest` à t=10 puis `PreToolUse` à t=9 → le second
    `Stale`) ; `nested_agent_session_ignored` (`SessionStart` avec `agent_pid` ≠ premier plan → `NotForeground`, la
    session du terminal inchangée) ; `transcript_outside_config_dropped` ; `lines_relativized` (chemin dans l'espace →
    rangé relatif ; `/etc/passwd` → jeté) ; `old_events_ignored` (25 h).
  - `spool.rs` : `drain_skips_bad_files` (nom `x.jsonl`, lien, fichier de 2 Mio → effacés, rien relu).
  - `tests/agents.rs` (démon réel) : `hook_end_to_end` (un faux agent `sh` lancé au premier plan d'un terminal, qui lance chaque
    hook comme un vrai agent, par `sh -c '<commande figée>'` avec un événement de fixture sur stdin → événements
    acceptés dans l'ordre, `agent_pid` égal au groupe au premier plan ; le jeton d'un autre terminal → `bad_agent_token`) ; `token_survives_daemon_restart` (démon
    arrêté, pty-host gardé, démon relancé → un hook du même shell accepté) ; `spool_replayed_after_restart` (démon
    arrêté, deux hooks → dossier d'attente ; démon relancé → appliqués, fichier effacé) ;
    `spool_drained_while_running` (ligne déposée à la main pendant que le démon tourne → appliquée en moins de 6 s,
    horloge simulée).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : réception des hooks d'agents, ordre et dossier d'attente ».

### Task 9 : OSC 7501, OSC 9 et 777, titre — lecture, sonde retenue avant DA1, contrefaçon (voie D)

**Files :** Create `crates/nyris-daemon/src/agents/status_osc.rs` ; Modify `crates/nyris-daemon/src/terminals/{osc.rs,
session.rs,restore.rs,mod.rs}` ; Test : `#[cfg(test)]` de `osc.rs`, `status_osc.rs`, `session.rs`,
`crates/nyris-daemon/tests/agents.rs`.

**Interfaces :**
- Consumes : `ForegroundCache::agent` (tâche 5), `agents::by_osc_app`.
- Produces :
  - `osc.rs` : `Mark` gagne `StatusQuery`, `Status(StatusReport)`, `Notify { title: Option<String>, body: String }` ;
    `pub(crate) struct StatusReport { pub state: Option<String>, pub kind: Option<String>, pub progress: Option<u8>,
    pub app: Option<String>, pub msg: Option<String> }` (grammaire et bornes d'Orca `protocol.ts` ; contrôles C0
    refusés) ; `OSC 9 ; 4 ; …` ne donne aucun repère ; `pub(super) fn clean_notice(s: &str, max: usize) -> String`
    (retire C0, C1 et les caractères de direction `U+061C`, `U+200E`–`U+200F`, `U+202A`–`U+202E`, `U+2066`–`U+2069`,
    borne à `max` caractères).
  - `status_osc.rs` : `pub(crate) const PROBE_REPLY: &[u8] =
    b"\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\";` (en-tête : Orca
    `query-responder.ts`) ; `pub(crate) fn report_to_state(r: &StatusReport) -> Option<(v1::AgentStatus,
    v1::BlockKind)>`.
  - `session.rs` : **sonde retenue** — à `Mark::StatusQuery`, l'émulateur étant nourri jusqu'à elle, la session entre en
    retenue : les réponses de l'émulateur (`take_replies`) s'accumulent dans `held` au lieu de partir, et un
    `Event::StatusQuery(terminal_id)` part vers le côté asynchrone ; la réponse arrive par `Cmd::StatusVerdict(bool)` :
    `true` → `Op::Reply(PROBE_REPLY)` puis `Op::Reply(held)` ; `false` → `Op::Reply(held)` seul. Échéance 250 ms
    (vérifiée au bloc suivant et par une commande de minuterie) → traité comme `false`. Les repères `Status` et `Notify`
    partent vers l'asynchrone sans retenue. Le chemin de rejeu (`restore.rs`) ne produit jamais `StatusQuery`.
  - `terminals/mod.rs` : côté asynchrone, `StatusQuery` → `ForegroundCache::agent(id, 0)` (relecture forcée) → verdict ;
    `Status` → accepté seulement si `ForegroundCache::agent(id, 2 s)` est un agent du catalogue, puis transmis à la
    machine d'état ; `Notify` → `clean_notice(…, 256)` puis machine d'état ; titre (`TerminalTitle`, J2) transmis à la
    machine d'état.
- [ ] **Step 1 : tests rouges** :
  - `osc.rs` : `status_grammar_and_bounds` (cas d'Orca : rapport complet, `msg` en percent-encoding, 4 097 octets
    ignoré, contrôle C0 refusé, coupé entre deux blocs) ; `notify_osc` (`9;texte` → `Notify`, `9;4;1;50` → rien,
    `777;notify;T;B` → titre et corps) ; `clean_notice_strips_c1_and_bidi`.
  - `session.rs` : `probe_reply_precedes_da1` (octets `ESC]7501;?ESC\` puis `ESC[c` dans le même bloc, verdict `true`
    → l'ordre écrit est `PROBE_REPLY` puis la réponse DA1) ; `probe_timeout_releases_replies` (aucun verdict en 250 ms,
    horloge simulée → DA1 seul) ; `no_probe_reply_during_replay`.
  - `tests/agents.rs` (démon réel) : `forged_status_in_shell_ignored` (`cat` d'un fichier qui contient la sonde et
    `7501;state=blocked;kind=permission;msg=x` dans un shell → aucun octet de réponse dans l'entrée du shell, aucun
    `AgentState`) ; `probe_answered_for_catalog_agent` (un faux agent nommé `claude` — script copié sous ce nom — envoie
    la sonde puis lit sa réponse → `PROBE_REPLY` exact).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : OSC 7501 (d'après Orca), retenue des réponses, notifications OSC 9 et 777 ».

### Task 10 : machine d'état, `AgentChanged`, `AgentStatesGet`, capacité `agent.v1` (voie D)

**Files :** Create `crates/nyris-daemon/src/agents/state.rs` ; Modify `crates/nyris-daemon/src/{agents/mod.rs,
terminals/mod.rs (list remplit TerminalInfo.agent),server.rs}` ; Test : `#[cfg(test)]` de `state.rs`, `server.rs`,
`crates/nyris-daemon/tests/agents.rs`.

**Interfaces :**
- Consumes : événements acceptés (tâche 8), repères OSC et titres (tâche 9), `ForegroundCache` (tâche 5).
- Produces :
  - `state.rs` (en-tête : Orca `server-claude-status-rules.ts`, `hook-precedence.ts`, `agent-title-status.ts`) :
    `pub(crate) enum Input { Hook(v1::AgentHookEvent), Status(StatusReport), Title(String), Notify(String),
    Foreground(Option<&'static AgentDef>), Prompt /* OSC 133 A, shell au premier plan */, Exited, Seen }` ;
    `pub(crate) struct Tracker` (un par terminal) ; `Tracker::step(&mut self, input: Input, now_ms: i64) -> bool`
    (changé ?) ; `Tracker::state(&self) -> Option<v1::AgentState>`. Règles :
    - hooks → états : table de la spec §5.4 (Claude et Codex, colonnes « oui / — »), `SubagentStart` / `SubagentStop`
      comptent `subagents` ; `SessionEnd` → `idle` et `last_session_end_reason` (la clôture est J6b) ;
    - précédence : une source n'écrase un état venu d'une source plus forte que si cette dernière est muette depuis
      2 min **et** que l'état qu'elle porte a été quitté selon la source plus faible ;
    - titre : seulement sans hook ni 7501 vus pour ce terminal ;
    - `Foreground(Some(def))` sans autre source → agent nommé, `idle`, source `Process` ; `Foreground(None)` ou
      `Prompt` (vérifié `IDLE` par le côté asynchrone) → plus d'état, sauf un `done` non vu gardé jusqu'à `Seen`.
  - `mod.rs` : `Agents::states(&self) -> Vec<v1::TerminalAgent>` ; publication de `AgentChanged` regroupée sur 100 ms ;
    `TerminalInfo.agent` rempli par `Terminals::list`.
  - `server.rs` : bras 87 → `states()`, réponse 45 (`AgentReply::States`) ; `CAPABILITIES` gagne `CAP_AGENT`.
- [ ] **Step 1 : tests rouges** :
  - `state.rs` : `hook_table` (une ligne par ligne de la table §5.4, dont `PostToolBatch` qui libère un `blocked` et
    `Interrupt` → `idle`) ; `hooks_beat_osc` (`blocked` par hook puis rapport 7501 `working` → reste `blocked` ; après
    2 min de silence des hooks et un rapport `working` → `working`) ; `title_only_without_other_sources` ;
    `process_only_names_agent` ; `done_kept_until_seen` (`Stop` puis `Prompt` → `done` reste ; `Seen` → plus d'état).
  - `server.rs` : `agent_changed_batched` (dix événements en 50 ms → un `AgentChanged` avec le terminal une fois) ;
    `capabilities_announce_agent`.
  - `tests/agents.rs` : `states_end_to_end` (faux agent `claude` : hook `UserPromptSubmit` → `working` lu par
    `AgentStatesGet` et dans `TerminalList` ; `PermissionRequest` → `blocked{permission}` ; `Stop` → `done`) ;
    `event_to_state_budget` (hook envoyé → `AgentChanged` reçu en moins de 150 ms, médiane sur 20).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : états des agents (d'après Orca), capacité agent.v1 ».

### Task 11 : import des réglages d'agent d'Orca (voie D)

**Files :** Modify `crates/nyris-daemon/src/projects/orca_import.rs`, `crates/nyris-daemon/src/agents/settings.rs` ;
Test : `#[cfg(test)]` de `orca_import.rs`.

**Interfaces :**
- Consumes : domaine `settings` déjà lu par `orca_import` ; `Db::setting_get`, `Db::setting_put` (J5d/J5e).
- Produces :
  - `fn agent_settings(settings: &serde_json::Value) -> (serde_json::Value, Vec<String> /* noms de variables */)` :
    garde `defaultTuiAgent` → `default`, `disabledTuiAgents` → `disabled`, `agentCmdOverrides` → `commands`,
    `agentDefaultArgs` → `args`, et range pour J6b et J6c, sans code ici, `agentStatusHooksEnabled`, `notifications.{
    enabled, agentTaskComplete, agentNeedsInput, terminalBell, suppressWhenFocused, dockUnreadBadge}`,
    `keepComputerAwakeWhileAgentsRun`, `autoRenameBranchFromWork` ; de `agentDefaultEnv`, seulement les **noms**.
  - À l'import (pas en `dry_run`) : `daemon_settings` clé `agents.orca` posée **si elle n'existe pas** (ajout seul) ; un
    `OrcaImportItem { kind: "agent_settings", name: "Réglages des agents", bucket: NEW | KNOWN }` ; si des variables
    existaient, un avertissement « Variables d'environnement des agents non importées : A, B » (noms seuls).
  - `setupAgentStartupPolicy` par dépôt : déjà gardé par J3c, inchangé.
- [ ] **Step 1 : tests rouges** : `imports_agent_settings` (profil synthétique avec les clés ci-dessus et
  `agentDefaultEnv {"ANTHROPIC_API_KEY":"sk-…","FOO":"1"}` → `agents.orca` sans aucune valeur de variable, avertissement
  avec `ANTHROPIC_API_KEY, FOO`, aucune occurrence de `sk-` dans la base ni dans le rapport) ;
  `agent_settings_not_overwritten` (deuxième import → `KNOWN`, valeur inchangée) ; `dry_run_writes_nothing`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « import d'Orca : réglages des agents, sans variables d'environnement ».

### Task 12 : app — pastille d'onglet (12a, voie A) ; bout en bout, notices, `features.md` (12b, après fusion)

**Files :** Create `crates/nyris-app/src/agent_badge.rs` ; Modify `crates/nyris-app/src/{tab_bar.rs,daemon_link.rs,
main.rs}`, `crates/nyris-runtime/src/client.rs` (le `Hello` de l'app annonce `agent.v1`), `THIRD_PARTY_NOTICES.md`,
`docs/features.md` ; Test : `#[cfg(test)]` de `agent_badge.rs`, `tab_bar.rs`, `daemon_link.rs`,
`crates/nyris-daemon/tests/agents.rs`.

**Interfaces :**
- Consumes : `Connection::agent_states`, événement `AgentChanged`, `TerminalInfo.agent`, `NyrisTokens`, `render_bar`
  (J4a `tab_bar.rs`).
- Produces :
  - `daemon_link.rs` : `AgentStates` (modèle gpui, `HashMap<terminal_id, v1::AgentState>`), relu par `agent_states()` à
    la connexion et à chaque `AgentChanged` (une relecture en vol à la fois, la suivante regroupée) ; vide si le démon
    n'annonce pas `agent.v1`.
  - `agent_badge.rs` : `pub fn badge(state: &v1::AgentState, tokens: &NyrisTokens) -> Option<Badge>` (`Badge { color,
    icon: Option<IconName>, label: SharedString }`) : `working` → `agent_working` + icône d'activité ; `blocked` → `agent_waiting` + icône
    cadenas (`permission`), point d'interrogation (`question`), clé (`auth`) ; `done` non vu → `agent_done` ; `idle` et
    `error` → `agent_idle` (`error` avec l'icône d'avertissement). Libellés exacts : « <Nom> travaille », « <Nom> attend
    votre permission », « <Nom> attend votre réponse », « <Nom> attend une connexion », « <Nom> a fini », « <Nom> au
    repos », « <Nom> : tour en échec » (`<Nom>` du catalogue).
  - `tab_bar.rs` : point de 6 px à gauche du titre de l'onglet, icône du motif à droite du point ; le libellé accessible
    de l'onglet devient « <titre>, <libellé> ».
- [ ] **Step 1 (12a) : tests rouges** : `agent_badge.rs` `badge_mapping` (chaque statut et motif → couleur, icône,
  libellé exact) ; `tab_bar.rs` `tab_shows_agent_badge` (faux démon avec `agent.v1` : `AgentChanged` puis
  `AgentStates` `working` → point `agent_working`, libellé « api, Claude travaille ») ; `no_badge_without_capability` (faux démon
  sans `agent.v1` → aucune requête 87, aucun point).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes ; **Step 5 :** commit « app : pastille
  d'état des agents sur les onglets ».
- [ ] **Step 6 (12b, après fusion de D et A) :** test `tab_badge_end_to_end` (démon réel, app sans tête : faux agent
  `claude` qui envoie un rapport 7501 `working` → pastille « travaille » ; puis hook `Stop` → `done`) ; `THIRD_PARTY_NOTICES.md`
  (section Orca : catalogue, grammaire et sonde 7501, règles d'états et de titre, clés d'agent importées) ;
  `docs/features.md` : lignes 255, 259 (réception), 260 (règles intégrées), 264, 303 cochées « J6a » ; 256 et 257
  annotées « J6a, sans WSL ni variables d'environnement » ; 271–302 annotées « état J6a ». Portes complètes.
- [ ] **Step 7 :** commit « J6a : bout en bout, notices, features.md ».

## Merge notes

J6a commence sur `j3-projets` **après** la fusion des cinq plans J5 ; ces notes disent ce qu'ils auront changé dans les
fichiers que J6a touche. Chaque implémenteur relit le fichier avant d'y toucher et ne vise que des fonctions nommées.

- **`daemon.proto`** : J5a à J5e prennent `Request` 47–84, `Response` 23–43, `Event` 12–13. `terminal.proto` : J4a
  `TerminalCreate` 8–9, `TerminalInfo` 10–11. `pty_host.proto` : rien de J4 ni J5 après `InspectOk` 1–2.
- **`server.rs`** : J5 ajoute ses bras, `CAP_GIT`, `forge.v1`, `workspace.upkeep.v1`, `ClientCaps.git` et leurs
  conditions dans `forwards`. J6a n'ajoute que des bras, `CAP_AGENT`, `ClientCaps.agent`, une condition dans
  `forwards` et l'appel `on_app_connected`.
- **`terminals/mod.rs`** : J4a T4 (`Meta.{tab_title, tab_color}`), J5a T13 (historique du shell : `command` et ses deux
  appelants). La tâche 6 change encore la signature de `command` : relire les deux appelants (création et relance).
- **`terminals/session.rs`** : rien de J5 ; la tâche 9 ne touche que `apply` (retenue), `note_mark` et les `Cmd`.
- **`projects/orca_import.rs`** : J5d importe les liens de PR (`daemon_settings` clé `forge.orca_links_copied`) ; la
  tâche 11 n'ajoute qu'une fonction et un appel.
- **`db.rs`** : J5a `0009`, J5d `0010` ; `Db::setting_get` / `setting_put` unifiés à la fusion de J5d et J5e.
- **Lancements hors terminal** (tâche 6) : `scm/exec.rs` (J5a), exécuteurs d'hébergeurs (J5d), nettoyage (J5e) : relever
  au moment de la tâche chaque `Command::new` du démon hors `terminals/`.
- **App** : `tab_bar.rs` (J4a, retouché par J4b et J5), `daemon_link.rs` (J4a, J4c, J4d, J5). La voie A ne touche que
  ces deux fichiers et `agent_badge.rs`.
- **À la fusion de J6b et J6c** (après J6a) : tous deux ajoutent des blocs à `agent.proto` et des bras à `server.rs` ;
  le second additionne (spec §7).

## Reports : où ils vont

| Report (source) | Sort |
|---|---|
| Pose des hooks, `statusLine`, fonction `codex`, approbations de Codex, omp `--session-id` | J6b T1–T4 |
| Sessions (`agent_sessions`), fin choisie, reprise, titre d'onglet depuis la session | J6b T5–T6, T11 |
| `AgentSeen`, `◌`, carte, section Agents, ⌘J, notifications système (dont OSC 9 / 777 rangés ici dans `notice`) | J6c |
| Lectures du `statusLine` pour les limites (J6a ne garde que session, titre, version) | J6d T2 |
| `AttributionGet` et marqueurs du diff (J6a remplit déjà `agent_lines`) | J6e T7–T8 |
| Clés d'Orca rangées dans `agents.orca` sans code (`agentStatusHooksEnabled`, notifications, éveil, renommage) | J6b, J6c, J6e |

## Décisions du planificateur

1. **Le catalogue vit dans `nyris-runtime`, en données Rust `pub`** (spec : « recopié en table Rust dans
   `nyris-runtime` ») ; l'implémenteur le transcrit depuis le fichier d'Orca, les valeurs de la spec primant pour
   `claude`, `codex` et `omp`.
2. **J6a remplit `agent_lines` dès la réception** (spec : J6e « attribution : `agent_lines`, `AttributionGet` ») : le
   hook calcule les empreintes en J6a (spec §7, tâche 7) ; les jeter jusqu'à J6e serait du code mort, et les ranger
   tout de suite donne une attribution dès la fusion de J6e. J6e ne garde que `AttributionGet` et la gouttière.
3. **Les réglages d'agent importés d'Orca vont dans `daemon_settings` (`agents.orca`), jamais dans `settings.json`** :
   le démon n'écrit pas le fichier de l'utilisateur ; `settings.json` l'emporte clé par clé.
4. **`agent.v1` est annoncé en tâche 10**, quand les états se lisent ; avant, les tests de réception passent par
   `dispatch` et par un faux démon.
5. **Sonde 7501 retenue dans la session, 250 ms au plus** : savoir si le premier plan est un agent demande une
   inspection asynchrone du pty-host ; retenir les réponses de l'émulateur jusqu'au verdict garde la réponse 7501
   avant celle à DA1 (spec §5.4 c) sans bloquer le fil de l'émulateur.
6. **Nom du premier plan en cache** (relu à +500 ms et +3 s après un OSC 133 C, à chaque sonde, et si plus vieux que
   2 s à un rapport 7501, 1 s pour un changement de session) : une inspection par octet de rapport serait trop chère.
7. **`agent_pid` = grand-parent du hook** (`parent_pid(getppid())`) : la commande figée finit par `|| :`, le shell ne
   s'efface donc pas et le parent direct du hook est le `sh -c`. `parent_pid` vit dans `nyris-runtime` (`libc` y est
   déjà).
8. **`NYRIS_HOME` posé dans les terminaux seulement si le démon l'a reçu** : sinon le chemin par défaut suffit, et un
   `NYRIS_HOME` toujours posé changerait la cible du `nyris` de l'utilisateur.
9. **Le hook se connecte en `ClientKind::Cli`** ; la redétection « à la connexion d'un client » ne vaut que pour une
   app, sinon chaque hook la déclencherait.
10. **Uuid `v4` activé en J6a** (spec §5.6) avec `new_session_id()` dans le catalogue ; J6b s'en sert au lancement.

## Vérification manuelle : non vérifiée, à faire par le propriétaire

À ajouter à la note du coffre « Nyris - J6 vérifications manuelles (à faire) ». Mac AZERTY, `NYRIS_HOME`,
`CLAUDE_CONFIG_DIR` et `CODEX_HOME` temporaires, jamais les vrais `~/.claude` ni `~/.codex`.

- `claude` tapé dans un terminal Nyris, sans hook posé : pastille par OSC 7501 (travaille, permission, fini).
- Même chose avec la commande figée posée à la main dans le `settings.json` temporaire : la pastille suit les hooks ;
  `claude` dans un terminal hors Nyris marche comme avant.
- `cat` d'un fichier qui contient une sonde 7501 dans un terminal Nyris : rien ne s'écrit dans la ligne de commande.
- Redémarrer le démon seul (`nyris daemon stop`, relance par l'app) pendant qu'un agent travaille : la pastille
  revient avec le hook suivant.
- VoiceOver sur un onglet d'agent : « api, Claude travaille ».
