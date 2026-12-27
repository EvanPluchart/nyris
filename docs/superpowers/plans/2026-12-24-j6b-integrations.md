# J6b — Intégrations, lancement, reprise : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J6 compte cinq plans, **J6a → (J6b ∥ J6c) → (J6d ∥ J6e)** (spec §7). **J6b** (ce plan, 12 tâches) pose
les intégrations chez Claude et Codex (hooks, `statusLine`, fonction `codex` du shell), tient les sessions, relance les
agents après un redémarrage et lance un agent depuis Nyris (⌘⌥T, « Nouvel agent… », « Nouvel espace », commandes
rapides, `issueCommand`, `wait-for-setup`). J6b démarre **après la fusion de J6a** et tourne **en même temps que J6c** :
numéros disjoints fixés par le coordinateur, une seule voie lourde à la fois (section « Merge notes »).

**Goal :** l'intégration activée, un `claude` ou un `codex` tapé dans un terminal Nyris donne son état et sa session
sans casser ni les hooks d'Orca ni le `statusLine` de l'utilisateur ; après un redémarrage du Mac, chaque agent non
quitté repart sur sa session sans clic, avec le badge « relancé » ; ⌘⌥T, le dialogue « Nouvel agent… », la section
« Agent » de « Nouvel espace » et une commande rapide d'invite lancent un agent avec invite, modèle, effort et
permission.

**Architecture :** le démon pose et retire les intégrations (`agents/{json_file,claude,codex,codex_rpc}.rs`), tient
`agent_sessions` (`agents/sessions.rs`), écrit les commandes de reprise et de lancement au premier OSC 133 A
(`agents/{resume,launch}.rs`, au-dessus de `default_tabs::wait_ready` de J4b) ; la fonction `codex` vit dans
l'intégration au shell de J2. Le lancement passe par `TerminalCreate.agent` et `WorkspaceCreate.agent` ; l'app ne
construit jamais d'`argv`. Côté app : dialogue `agents/launch_dialog.rs`, section de `sidebar/new_workspace.rs`, page
Réglages > Agents, bandeaux dans `terminal/header.rs`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, `serde_json` (`preserve_order` activé dans
`nyris-daemon`, tâche 2), `uuid` (`v4`, J6a), gpui `=0.3.0`, gpui-kit `1.0.0` (`Dialog`, `Input` multiligne,
`InputEvent::PressEnter { secondary }`, `Select`, `Switch`, `Popover`). **Aucun crate nouveau.**

**Spec :** `docs/superpowers/specs/2026-12-24-j6-agents-design.md` (commit `ab642a6`) : §2 objectifs 3–5, §3, §5.3
(enfants du démon, agents imbriqués), §5.4 (`SessionEnd`), §5.5 en entier, §5.6 en entier, §5.7 en entier, §5.17
(`agent_sessions`), §5.18 (ligne J6b, codes d'erreur), §5.19 (`agentStatusHooksEnabled`), §5.20 (⌘⌥T, palette,
menus), §5.21, §5.23, §6 (lignes J6b), §7 « J6b », §8 (lignes J6b), §9 décisions 3–10, 20, 23. Contrôle du
constructeur : `.superpowers/sdd/j6-spec-builder-check.md` (questions 1–5, 7, 12, 13, 15). Plan précédent :
`2026-12-24-j6a-socle-agents.md` (interfaces consommées ci-dessous).

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`)** : `src/main/claude/hooks/{hook-settings,
claude-managed-hook-events,statusline-install}.ts`, `src/main/agent-hooks/managed-hook-command-ownership.ts`,
`src/main/codex/{codex-shell-function,codex-user-hook-trust-moves,codex-real-home-hook-install}.ts`,
`src/shared/agent-launch/startup/{agent-resume-argv,agent-resume-launch-command}.ts`,
`src/shared/agent-session/lifecycle/agent-session-resume.ts`, `src/main/pty/server-pane-exit.ts`,
`src/shared/keybindings/definitions-core-2.ts` (`tab.newAgent`), `src/shared/terminal/quick-commands/
terminal-quick-command-types.ts`. Codex (Apache-2.0, documentation publique) : `codex-rs/app-server-protocol/src/
protocol/v2/{config,hooks}.rs`, `codex-rs/tui/src/hooks_rpc.rs`, `codex-rs/hooks/src/lib.rs` (`hook_key`),
`codex-rs/git-utils/src/trust.rs`.

## Carte du parallélisme

Ordre : **1 → voie D (2 → 3 → 4 → 5 → 6 → 7 → 8) → voie A (9 → 10 → 11 → 12a) → 12b.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{agent.proto,daemon.proto,terminal.proto,worktree.proto}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/server.rs` |
| 2 | **D** | 2–8 | `nyris-daemon/src/{agents/{json_file,claude,codex,codex_rpc,sessions,resume,launch,mod}.rs,db/agents.rs,terminals/{mod.rs,restore.rs,shell.rs},projects/{create.rs,delete.rs,default_tabs.rs},server.rs}`, `nyris-daemon/shell-integration/{zsh/.zshrc,bash/rcfile.bash,fish/nyris.fish}`, `nyris-daemon/Cargo.toml`, tests |
| 3 | **A** | 9–11, 12a | `nyris-app/src/{agents/*,sidebar/new_workspace.rs,terminal/{header.rs,quick_commands.rs},tab_title.rs,tab_bar.rs,settings_window/{mod.rs,agents.rs},commands.rs,keymap/defaults.rs,menus.rs,shell.rs}` |
| 4 | seule | 12b | bout en bout, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- **Plafond machine** : J6c tourne à côté ; J6b n'a donc qu'**un agent lourd à la fois** (spec §7) : la voie A suit la
  voie D. La voie A travaille sur faux démon (`test_support::fake_daemon_with`) contre le contrat de la tâche 1.
- **Tâche 1 seule** : elle fige le contrat J6b avant tout.

**Numéros** (fixés par le coordinateur, disjoints de J6c ; J6a finit à `Request` 88, `Response` 45, `Event` 14,
`TerminalInfo` 12, migration `0011`) :

| Message | Bloc J6b | J6b prend | Restent libres dans le bloc |
|---|---|---|---|
| `Request` (oneof) | 89–99 | 89 `agent_integration_get`, 90 `agent_integration_set`, 91 `agent_launch_now`, 92 `agent_resume`, 93 `agent_banner_dismiss` | 94–99 |
| `Response` (oneof) | 46–51 | 46 `agent_integrations` | 47–51 |
| `Event` (oneof) | 15–16 | 15 `agent_integrations_changed` | 16 |
| `Workspace` | 41–44 | aucun | 41–44 |
| `WorkspaceUpdate` | 14–16 | aucun | 14–16 |
| `WorkspaceCreate` (`worktree.proto`) | 13–15 | 14 `agent` (`AgentLaunch`) ; 13 pris par J5d (`approved_issue_hash`) | 15 |
| `TerminalCreate` | 10–12 | 10 `agent` (`AgentLaunch`) | 11–12 |
| `TerminalInfo` | 13–15 | 13 `pending_launch`, 14 `banner` (`AgentBanner`) | 15 |
| Migration | aucune | — (`agent_sessions` et `daemon_settings` existent : `0011` de J6a, `0009` de J5a) | — |
| Capacité | aucune nouvelle | tout sous `agent.v1` (J6a) | — |

Les numéros non pris restent libres dans le bloc de J6b ; aucun n'est réservé par `reserved` (J6c a son propre bloc).

**Fichiers que J6b crée** : `crates/nyris-daemon/src/agents/{json_file.rs,claude.rs,codex.rs,codex_rpc.rs,
sessions.rs,resume.rs,launch.rs}`, `crates/nyris-daemon/tests/{integrations.rs,resume.rs}` ;
`crates/nyris-app/src/agents/{mod.rs,launch_dialog.rs,menu.rs}`, `crates/nyris-app/src/settings_window/agents.rs`.

## Global Constraints

Repris de la spec (mot pour mot pour ce qui touche J6b) :

- **Commande des hooks, figée** :
  `[ -z "$NYRIS_HOOK" ] || "$NYRIS_HOOK" hook claude >/dev/null 2>&1 || : # nyris-agent-hook` (`codex` pour Codex).
  Le commentaire final est la **marque** de Nyris. Texte, `timeout` (5 s), `async`, `statusMessage` (aucun) et matcher
  (aucun) ne changent plus : Codex les hache. `UserPromptSubmit`, `PreToolUse` et `PostToolUse` en `async`, les
  autres synchrones. Windows : intégrations désactivées, « Hooks sous Windows : J14 ».
- **Écriture sûre** de `settings.json` de Claude et `hooks.json` de Codex : fichier illisible jamais réécrit (état
  `illisible`) ; seules les entrées marquées touchées ; entrées d'Orca reconnues au chemin `~/.orca/agent-hooks/` de
  leur commande ; lien symbolique résolu, écriture à côté de la cible ; mode recopié ; `<fichier>.nyris-bak` en 0600 à
  la première écriture ; fichier voisin puis `rename`, octets relus et comparés juste avant, une seule nouvelle
  tentative ; `preserve_order` ; garantie : **égalité JSON des entrées tierces, ordre des clés gardé** ; vérifié au
  démarrage du démon et à chaque `AgentDetect`, entrée retirée remise si l'interrupteur est actif.
- **Claude** : événements posés selon la version (table d'Orca) — `SessionStart`, `UserPromptSubmit`, `Stop`,
  `StopFailure`, `SubagentStart`, `SubagentStop`, `TeammateIdle`, `PreToolUse`, `PostToolUse`, `PostToolUseFailure`,
  `PostToolBatch`, `PermissionRequest`, `PostCompact`, `Notification`, `SessionEnd`, `Elicitation`,
  `ElicitationResult`, `Interrupt` ; version lue sans lancer le binaire (cible du lien, ou `version` du `statusLine`),
  inconnue → la liste la plus courte d'Orca. **Nyris n'écrit pas la confiance de Claude.**
- **`statusLine`** : script `$NYRIS_HOME/agents/nyris-claude-statusline.sh` (POSIX, 0700) ; commande posée
  `f='<script>'; if [ -n "$NYRIS_HOOK" ] && [ -x "$f" ]; then exec "$f" '<original cité>'; else <original>; fi`
  (chemin cité) ; place vide : `else` n'affiche rien ; retrait = original relu dans la commande ; commande changée par
  l'utilisateur → Nyris n'y touche plus.
- **Codex** : `hooks.json` en **ajout seul en fin de tableau** ; événements `SessionStart`, `UserPromptSubmit`,
  `PreToolUse`, `PermissionRequest`, `PostToolUse`, `Stop`, `SessionEnd`, `PostCompact`, `SubagentStart`,
  `SubagentStop`, `Interrupt` ; approbation par le serveur d'app (`hooks/list` puis `config/batchWrite` sur
  `hooks.state`, `trusted_hash` = `currentHash`, entrées marquées seulement) ; approbations tierces décalées déplacées
  (ancienne clé → nouvelle, même `trusted_hash`) dans le même `config/batchWrite`, avant celles de Nyris ;
  **`expectedVersion` toujours passé**, conflit → relire et recommencer une fois ; échec `-32601` → `à approuver`,
  « Ouvrez Codex : il proposera d'approuver les hooks de Nyris ». Confiance de projet (`agent_trust = pre-trust`) :
  `keyPath: "projects"`, valeur objet `{ "<racine du checkout principal>": { "trust_level": "trusted" } }`.
- **Fonction `codex`** (zsh, bash, fish) : définie seulement sans fonction `codex` existante ; ajoute `--no-daemon`
  à la TUI seulement (pas de sous-commande, ou `resume` / `fork`, dont le `--help` montre ce drapeau) ; jamais devant
  une autre sous-commande (`app-server`, `exec`, `agents`, `queue`…), ni avec `--remote` ou un `--no-daemon` déjà là ;
  teste une fois par shell que `command codex --help` contient `--no-daemon`.
- **Fin d'une session** : `SessionEnd` avec `reason` ∈ {`prompt_input_exit`, `logout`, `clear`, `resume`} ; OSC 133 A
  avec sonde `IDLE`, PTY vivant ; fermeture du terminal par l'utilisateur. `other` suivi de la mort du PTY =
  interrompue, reprenable. Une session close n'est jamais relancée.
- **Reprise** : au premier OSC 133 A d'un terminal restauré, `cd -- '<dossier>' && <commande>` (`cd` seulement si le
  dossier diffère) ; `claude [--model m] [--effort e] [--permission-mode p] --resume <id>` (modèle et effort du
  lancement par Nyris ou de `effort` du `statusLine`, jamais d'un événement avec `agent_id` ; permission seulement si
  choisie dans le dialogue, jamais `default`, jamais `bypassPermissions` : bandeau « Accès complet non rejoué ») ;
  `codex resume --no-daemon <id>` ; `omp --resume <id>` ; identifiant UUID, dossier existant dans l'espace ou son
  dépôt, sinon bandeau « Session non reprise : <raison> » ; démon redémarré sans perte du pty-host → rien ; garde-fou :
  retour à l'invite en moins de 10 s → pas de seconde relance, bandeau « Reprise échouée » avec « Réessayer ».
- **Lancement** : l'agent démarre dans un shell, commande + Entrée au premier OSC 133 A (sinon après 2 s), citée pour
  le shell (J2c1) ; `argv` construit par le catalogue (J6a `launch_argv`), jamais depuis un texte libre hors
  `agents.<id>.command` ; Claude et omp reçoivent `--session-id` choisi par Nyris ; permission par défaut = celle de la
  CLI, « Accès complet » avec avertissement, dernier choix retenu par agent.
- **`wait-for-setup`** : l'agent d'un nouvel espace **et** les `defaultTabs` attendent `setup_state = succeeded` ; échec
  → commande non lancée et toast « Setup en échec : agent non lancé » avec « Lancer quand même ».
- **Titre d'onglet** : `session_title` (ou `session_name` du `statusLine`), sinon les 48 premiers caractères de la
  première invite coupés au mot ; aucun appel à un modèle ; un titre choisi par l'utilisateur gagne toujours.
- **Raccourci** : `cmd-alt-t` sous macOS seulement, aucun défaut ailleurs ; testé sous AZERTY.
- **Codes d'erreur stables** de J6b : `agent_not_installed`, `agent_disabled`, `integration_unreadable`,
  `integration_needs_approval`, `resume_invalid`, `codex_app_server_failed`, `invalid_argument`, `not_found`.
- **Licences** : événements, gabarit de la fonction `codex`, règle de déplacement des approbations, arguments de
  reprise, règle de fin choisie et ⌘⌥T crédités à Orca dans `THIRD_PARTY_NOTICES.md`.

Règles du dépôt et de la machine : celles de J6a, sans changement (fichiers jamais lus, gpui `=0.3.0`, démon vérité,
`WriteGate`, tests sans `sleep`, anti-code-mort C6, interface en français, `nice -n 10 … -j 3`, portes, commits).
En plus :

- **Aucun test ne touche les vrais `~/.claude`, `~/.codex`, ni la configuration de l'utilisateur** : chaque test pose
  `HOME`, `CLAUDE_CONFIG_DIR` et `CODEX_HOME` dans un dossier temporaire. Aucun vrai `claude`, `codex` ni `omp` lancé ;
  le serveur d'app de Codex est un faux (script JSON-RPC ligne par ligne).
- **Jamais lus** : `~/.claude.json`, `auth.json`, trousseau, transcriptions de l'utilisateur.

## Review Focus

1. **Un `settings.json` de Claude qui est un lien de dotfiles, en mode 0644, avec une entrée d'Orca, un `env` et un
   `statusLine`** : après activation puis retrait, le lien reste un lien, le mode est gardé, l'entrée d'Orca et `env`
   sont égaux en JSON, le `statusLine` d'origine revient, la sauvegarde est en 0600 →
   `claude_roundtrip_preserves_user_file` (Task 3).
2. **`NYRIS_HOME` effacé (ou Nyris supprimé) sans couper l'intégration** : la commande du `statusLine` lancée seule
   rend la sortie de l'original → `statusline_survives_missing_script` (Task 3).
3. **Un `hooks.json` de Codex où l'utilisateur a un hook approuvé** : après pose puis retrait des entrées de Nyris, le
   hook de l'utilisateur est toujours `Trusted` dans `hooks/list` → `third_party_approval_survives` (Task 4).
4. **Redémarrage du Mac pendant que Claude travaille** (Claude envoie `SessionEnd{other}` au SIGTERM) : la session
   reste ouverte et repart au retour ; un `/exit` avant l'arrêt ne repart pas → `resume_after_sigterm`,
   `exited_session_not_resumed` (Task 7).
5. **Reprise d'un Claude lancé en mode « Manual » ou en « Accès complet »** : jamais `--permission-mode default`, jamais
   `bypassPermissions` ; bandeau « Accès complet non rejoué » → `resume_never_replays_risky_permission` (Task 7).

---

### Task 1 : contrat J6b — lancement, intégrations, bandeaux (seule)

**Files :** Modify `proto/nyris/v1/{agent.proto,daemon.proto,terminal.proto,worktree.proto}`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de `client.rs`,
`server.rs`, `nyris-protocol`.

**Interfaces :**
- Consumes : `agent.proto` de J6a, `CAP_AGENT`.
- Produces :
  - `agent.proto` (bloc « J6b ») :
    - `enum Permission { PERMISSION_DEFAULT = 0; PERMISSION_ACCEPT_EDITS = 1; PERMISSION_FULL_ACCESS = 2; }` ;
      `AgentLaunch { string agent = 1; string prompt = 2; string model = 3; string effort = 4; Permission permission
      = 5; string account_id = 6; }` (`agent` vide = agent par défaut ; `account_id` rempli en J6d).
    - `enum IntegrationState { INTEGRATION_STATE_UNSPECIFIED = 0; POSED = 1; ABSENT = 2; UNREADABLE = 3;
      NEEDS_APPROVAL = 4; UNSUPPORTED = 5; }` ; `AgentIntegration { string agent = 1; string account_id = 2; bool
      enabled = 3; IntegrationState hooks = 4; IntegrationState statusline = 5; IntegrationState shell_function = 6;
      string path = 7; string detail = 8; }` ; `AgentIntegrations { repeated AgentIntegration items = 1; }`.
    - Requêtes : `AgentIntegrationGet {}` ; `AgentIntegrationSet { string agent = 1; string account_id = 2; bool
      enabled = 3; }` ; `AgentLaunchNow { string terminal_id = 1; }` (« Lancer quand même ») ; `AgentResume { string
      terminal_id = 1; }` (« Réessayer ») ; `AgentBannerDismiss { string terminal_id = 1; }`.
    - `enum BannerKind { BANNER_KIND_NONE = 0; NOT_RESUMED = 1; RESUME_FAILED = 2; FULL_ACCESS_NOT_REPLAYED = 3;
      SETUP_FAILED = 4; }` ; `AgentBanner { BannerKind kind = 1; string text = 2; }` (texte français prêt à
      afficher). Événement `AgentIntegrationsChanged {}`.
  - `terminal.proto` : `TerminalCreate.agent = 10` (`AgentLaunch`), `TerminalInfo.pending_launch = 13` (`bool` :
    commande d'agent en attente, de l'invite du shell ou du setup), `TerminalInfo.banner = 14` (`AgentBanner`).
    `worktree.proto` : `import "nyris/v1/agent.proto";`, `WorkspaceCreate.agent = 14` (13 pris par J5d). `daemon.proto` : oneofs 89–93,
    46, 15.
  - `client.rs` : `agent_integrations(&self) -> Result<Vec<v1::AgentIntegration>, ClientError>`,
    `agent_integration_set(&self, agent: &str, account_id: &str, enabled: bool) -> Result<Vec<v1::AgentIntegration>,
    _>`, `agent_launch_now(&self, terminal_id: &str) -> Result<(), _>`, `agent_resume(&self, terminal_id: &str) ->
    Result<(), _>`, `agent_banner_dismiss(&self, terminal_id: &str) -> Result<(), _>` ; toutes exigent `CAP_AGENT`.
  - `server.rs` : bras 89–93 → `unsupported` (« not implemented yet »), remplacés par les tâches 3, 7, 8 ; `mutates()`
    gagne 90–93 ; `forwards` passe `AgentIntegrationsChanged` aux clients `agent.v1`.
- [ ] **Step 1 : tests rouges** : `agent_launch_roundtrip` (`TerminalCreate` et `WorkspaceCreate` avec `agent` relus à
  l'identique ; anciens messages sans `agent` relus) ; `j6b_requests_routed_but_unsupported` ;
  `integrations_changed_only_to_agent_clients`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « contrat J6b : lancement d'agent, intégrations, bandeaux ».

### Task 2 : écriture sûre des fichiers de réglages d'agents (voie D)

**Files :** Create `crates/nyris-daemon/src/agents/json_file.rs` ; Modify `crates/nyris-daemon/Cargo.toml`
(`serde_json = { workspace = true, features = ["preserve_order"] }`), `crates/nyris-daemon/src/agents/mod.rs` ; Test :
`#[cfg(test)]` de `json_file.rs`.

**Interfaces :**
- Produces :
  - `pub(crate) const MARK: &str = "# nyris-agent-hook";` ; `pub(crate) fn hook_command(agent: &str) -> String` (texte
    figé de la spec ; test d'égalité au caractère).
  - `pub(crate) enum Read { Missing, Unreadable(String /* raison */), Json { value: serde_json::Value, bytes: Vec<u8>,
    target: PathBuf, mode: Option<u32> } }` ; `pub(crate) fn read(path: &Path) -> Read` (lien résolu par
    `fs::canonicalize` ; `target` = fichier réel).
  - `pub(crate) fn write(read: &Read, path: &Path, new: &serde_json::Value) -> io::Result<()>` : refuse `Unreadable` ;
    relit `target` et compare ses octets à `bytes` (différents → `ErrorKind::WouldBlock`) ; première écriture →
    `<target>.nyris-bak` (0600, jamais remplacée) ; fichier voisin `.<nom>.nyris-tmp` au mode d'origine (0600 si
    absent), `rename` sur `target` ; JSON indenté de deux espaces suivi d'un saut de ligne.
  - `pub(crate) fn update(path: &Path, edit: impl FnMut(&mut serde_json::Value) -> bool) -> Result<bool, v1::Error>`
    (lit, applique, écrit si `edit` rend `true` ; `WouldBlock` → une seule nouvelle tentative ; `Unreadable` →
    `integration_unreadable` avec le chemin).
  - `pub(crate) fn is_ours(command: &str) -> bool` (finit par `MARK`) ; `pub(crate) fn is_orca(command: &str) -> bool`
    (contient `/.orca/agent-hooks/`).
- [ ] **Step 1 : tests rouges** : `hook_command_frozen` (égalité exacte pour `claude` et `codex`) ;
  `symlink_kept` (lien `settings.json` → `dot/settings.json` : après `write`, le lien existe et `dot/settings.json` a
  changé) ; `mode_kept` (0644 reste 0644) ; `backup_0600_once` (deux écritures → une sauvegarde, contenu de la
  première lecture, mode 0600) ; `changed_bytes_abort` (octets modifiés entre `read` et `write` → aucune écriture) ;
  `unreadable_never_rewritten` (`{` → `integration_unreadable`, fichier intact) ; `key_order_kept` (`{"z":1,"a":2}`
  relu, une clé ajoutée → `z` avant `a`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : écriture sûre des réglages d'agents ».

### Task 3 : intégration Claude — hooks selon la version, `statusLine` autonome, interrupteur (voie D)

**Files :** Create `crates/nyris-daemon/src/agents/claude.rs` ; Modify `crates/nyris-daemon/src/{agents/mod.rs,
server.rs,main.rs}` ; Test : `#[cfg(test)]` de `claude.rs`, `crates/nyris-daemon/tests/integrations.rs` (créé).

**Interfaces :**
- Consumes : `json_file::*` (tâche 2), détection (J6a `Detection.found`), `Db::setting_get` / `setting_put`
  (`daemon_settings`), import d'Orca (`agents.orca.agentStatusHooksEnabled`, J6a).
- Produces :
  - `pub(crate) fn claude_version(binary: &Path, statusline: Option<&str>) -> Option<(u32, u32, u32)>` (cible du lien
    `…/versions/…/<x.y.z>@…`, sinon `version` du dernier `StatusLine` reçu ; jamais de lancement).
  - `pub(crate) fn events_for(version: Option<(u32,u32,u32)>) -> &'static [&'static str]` (table de versions recopiée
    de `claude-managed-hook-events.ts` ; inconnue → liste la plus courte ; en-tête : Orca, MIT).
  - `pub(crate) fn apply_hooks(settings: &mut Value, events: &[&str], enable: bool) -> bool` : pour chaque événement,
    ajoute (ou retire) un groupe `{ "hooks": [ { "type": "command", "command": hook_command("claude"), "timeout": 5 }
    ] }` avec `"async": true` pour `UserPromptSubmit`, `PreToolUse`, `PostToolUse` ; jamais un groupe dont la commande
    n'est pas `is_ours` ; retire aussi les entrées marquées d'événements que la version ne connaît plus.
  - `pub(crate) fn chain_statusline(settings: &mut Value, script: &Path, enable: bool) -> bool` : gabarit de la
    spec, original cité avec la citation POSIX de J2c1 ; `parse_chained(command: &str) -> Option<String /* original */>`
    (inverse exact du gabarit ; `None` = commande changée par l'utilisateur, on n'y touche plus).
  - `pub(crate) const STATUSLINE_SCRIPT: &str` (texte du script : lit stdin dans une variable, en passe une copie en
    arrière-plan à `"$NYRIS_HOOK" hook claude statusline`, puis `printf '%s' "$in" | sh -c "$1"`) ; écrit en 0700 dans
    `$NYRIS_HOME/agents/nyris-claude-statusline.sh` à chaque démarrage du démon.
  - `Agents::integrations(&self) -> Vec<v1::AgentIntegration>` ; `Agents::set_integration(&self, agent, account_id,
    enabled)` (rangé dans `daemon_settings` clé `agents.integrations` ; défaut : actif si installé, sauf si l'import
    d'Orca dit `agentStatusHooksEnabled: false`) ; `Agents::verify_integrations(&self)` (au démarrage et à chaque
    `AgentDetect` : remet une entrée manquante si actif ; publie `AgentIntegrationsChanged` si un état change).
  - `server.rs` : bras 89, 90 ; réponse 46. Sous Windows : `UNSUPPORTED`, détail « Hooks sous Windows : J14 ».
- [ ] **Step 1 : tests rouges** :
  - `claude.rs` : `version_from_symlink` ; `events_gated_by_version` (une version antérieure au seuil de `SessionEnd` →
    pas de `SessionEnd`) ; `apply_hooks_idempotent` (deux applications = une) ; `async_only_on_three_events` ;
    `orca_entry_untouched` (groupe `~/.orca/agent-hooks/x.sh` dans `Stop` : égal en JSON après pose et retrait) ;
    `chain_roundtrip` (original `bunx ccstatus --x 'a b'` → chaîné → `parse_chained` rend l'original au caractère) ;
    `user_changed_statusline_left_alone`.
  - `tests/integrations.rs` (`HOME` et `NYRIS_HOME` temporaires) : `claude_roundtrip_preserves_user_file` (Review
    Focus 1) ; `statusline_survives_missing_script` (commande posée lancée par `sh -c` avec et sans `NYRIS_HOOK`, script
    effacé → sortie de l'original, code 0) ; `statusline_forwards_once_per_15s` (faux `nyris` à la place de
    `NYRIS_HOOK` qui compte ses appels ; deux rafraîchissements à 10 s → un appel, horloge de fichier simulée par
    `touch`) ; `removed_entry_restored_on_detect`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : intégration Claude (d'après Orca), statusLine enchaîné ».

### Task 4 : intégration Codex — `hooks.json`, serveur d'app, approbations, confiance (voie D)

**Files :** Create `crates/nyris-daemon/src/agents/{codex.rs,codex_rpc.rs}` ; Modify `crates/nyris-daemon/src/{agents/
mod.rs,projects/create.rs}` ; Test : `#[cfg(test)]` de `codex.rs`, `codex_rpc.rs`, `tests/integrations.rs`.

**Interfaces :**
- Consumes : `json_file::*`, `scrub_nyris_env` (J6a), `projects` (`agent_trust`, racine du checkout principal).
- Produces :
  - `codex_rpc.rs` : `pub(crate) struct CodexRpc` ; `CodexRpc::spawn(codex: &Path, codex_home: &Path) ->
    Result<CodexRpc, v1::Error>` (`codex app-server --listen stdio://`, `CODEX_HOME` posé, `NYRIS_*` retirées, stderr
    jeté ; `initialize { clientInfo: { name: "nyris", title: "Nyris", version } }` puis notification `initialized`) ;
    `async fn call(&mut self, method: &str, params: Value) -> Result<Value, RpcError>` (JSON-RPC ligne par ligne, délai
    10 s ; `RpcError { code: i64, message }`) ; arrêt au `Drop` (`kill` permis : aucun réseau en jeu). J6d le reprend pour
    les limites.
  - `codex.rs` :
    - `pub(crate) fn apply_hooks(hooks: &mut Value, enable: bool) -> bool` : groupes de Nyris **ajoutés en fin** du
      tableau de chaque événement de la liste, retirés en place ; `async` sur les trois événements.
    - `pub(crate) fn key(file: &Path, event: &str, group: usize, handler: usize) -> String` (format
      `file:<chemin>:<événement>:<groupe>:<handler>`, `hook_key` de Codex).
    - `pub(crate) fn shifted(before: &Value, after: &Value, file: &Path) -> Vec<(String /* ancienne */, String /*
      nouvelle */)>` : entrées tierces dont la position a changé (même événement, même handler en JSON).
    - `pub(crate) async fn approve(rpc: &mut CodexRpc, file: &Path, moves: &[(String, String)]) -> Result<(),
      v1::Error>` : `config/read` (version de la couche utilisateur → `expectedVersion`) ; `hooks/list { cwds: [] }` ;
      un seul `config/batchWrite { edits, expectedVersion }` : d'abord, pour chaque déplacement, `hooks.state.<nouvelle>`
      = l'état de l'ancienne (`trusted_hash` lu dans `config/read`) et `hooks.state.<ancienne>` retirée ; puis, pour
      chaque entrée marquée, `hooks.state.<clé>.trusted_hash = currentHash` ; conflit de version → une relecture et un
      nouvel essai ; `-32601` → `integration_needs_approval`. Le nom exact du champ de version de `config/read` est lu
      dans `v2/config.rs` au moment de la tâche (le fichier publié fait foi).
    - `pub(crate) async fn trust_project(rpc: &mut CodexRpc, root: &Path) -> Result<(), v1::Error>` : `keyPath:
      "projects"`, `mergeStrategy` de fusion, valeur `{ "<root>": { "trust_level": "trusted" } }`, `expectedVersion`.
    - `Agents::set_integration` (tâche 3) gagne le bras `codex` : `json_file::update` sur `$CODEX_HOME/hooks.json`,
      puis `approve` avec les déplacements ; `create.rs` appelle `trust_project` pour un projet `pre-trust` à sa
      première ouverture et à chaque espace (racine du checkout principal seulement).
- [ ] **Step 1 : tests rouges** :
  - `codex.rs` : `append_only` (tableau `Stop` à deux groupes tiers → Nyris en troisième) ; `shifted_detects_moves`
    (retrait d'un groupe de Nyris placé avant un tiers → un déplacement) ; `key_format`.
  - `codex_rpc.rs` (faux serveur `sh` : lit une ligne, répond selon `method`) : `handshake_then_call` ;
    `error_code_surfaces`.
  - `tests/integrations.rs` (`CODEX_HOME` temporaire, faux `codex` dont `app-server` est le faux serveur, qui garde
    l'état des approbations dans un fichier et simule `hooks/list`) : `codex_trust_via_app_server` (après pose : entrées
    marquées `Trusted` ; `config/batchWrite` reçu avec `expectedVersion`) ; `third_party_approval_survives` (Review
    Focus 3) ; `version_conflict_retried_once` ; `old_codex_needs_approval` (`-32601` → état `NEEDS_APPROVAL`, détail
    exact) ; `project_trust_is_object_value` (chemin contenant un `.` → une seule clé `projects`, valeur objet, racine du
    checkout principal, aucune entrée par worktree).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : intégration Codex par son serveur d'app, approbations déplacées (d'après Orca) ».

### Task 5 : fonction `codex` dans l'intégration au shell (voie D)

**Files :** Modify `crates/nyris-daemon/shell-integration/{zsh/.zshrc,bash/rcfile.bash,fish/nyris.fish}`,
`crates/nyris-daemon/src/agents/codex.rs` (état `shell_function`) ; Test : `crates/nyris-daemon/tests/integrations.rs`.

**Interfaces :**
- Consumes : intégration au shell de J2 (fichiers sourcés seulement quand l'intégration est active).
- Produces : dans chaque fichier, un bloc commenté « d'après Orca `codex-shell-function.ts` (MIT) » :
  - définie seulement si `NYRIS_HOOK` est posé et qu'aucune fonction `codex` n'existe (`typeset -f codex` /
    `declare -F codex` / `functions -q codex`) ;
  - au premier appel, `command codex --help 2>/dev/null` est lu une fois : contient-il `--no-daemon` (gardé dans
    `__nyris_codex_nd`) et quelles sous-commandes liste sa section `Commands:` (gardées dans `__nyris_codex_cmds`) ;
  - ajoute `--no-daemon` en tête des arguments seulement si le premier argument est absent, n'est pas une
    sous-commande listée, ou est `resume` ou `fork` ; jamais si `--remote` ou `--no-daemon` figure déjà ; puis
    `command codex "$@"`. `codex app-server` passe donc inchangé (`codex app-server --help` n'a pas ce drapeau).
  - `AgentIntegration.shell_function` : `POSED` si l'intégration au shell est active (J2 `integration_enabled`), sinon
    `ABSENT` avec le détail « Intégration au shell désactivée : Codex sans état par hook ».
- [ ] **Step 1 : tests rouges** (`tests/integrations.rs`, un faux `codex` qui écrit ses arguments ; chaque shell
  présent sur la machine, sinon ignoré avec un message) : `codex_function_adds_no_daemon` (`codex fix` → `--no-daemon
  fix`) ; `codex_function_exceptions` (`codex agents`, `codex queue x`, `codex app-server --listen stdio://`, `codex exec x`,
  `codex --remote h`, `codex --no-daemon x` → inchangés ; `codex resume <id>` → `--no-daemon resume <id>`) ; `codex_function_old_cli` (faux `--help` sans `--no-daemon` → inchangé) ; `user_function_wins`
  (fonction `codex` définie avant → la nôtre absente) ; `outside_nyris_absent` (`NYRIS_HOOK` vide → aucune fonction).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « shell : fonction codex sans démon partagé (d'après Orca) ».

### Task 6 : sessions — ouverture, fin choisie, `/clear`, seconde source, suppression d'un espace (voie D)

**Files :** Create `crates/nyris-daemon/src/agents/sessions.rs` ; Modify `crates/nyris-daemon/src/{agents/{mod.rs,
state.rs},db/agents.rs,projects/delete.rs,terminals/mod.rs}` ; Test : `#[cfg(test)]` de `sessions.rs`,
`db/agents.rs`, `crates/nyris-daemon/tests/resume.rs` (créé).

**Interfaces :**
- Consumes : `Agents::accept` et `Tracker` (J6a), `agent_sessions` (`0011`), `ForegroundCache` (J6a).
- Produces :
  - `db/agents.rs` : `pub(crate) struct SessionRow { id, terminal_id, workspace_id: Option<String>, agent, session_id,
    transcript_path: Option<String>, cwd, account_id: Option<String>, model: Option<String>, effort: Option<String>,
    permission_mode: Option<String>, title: Option<String>, state, started_at, last_event_at, last_session_end_reason:
    Option<String>, ended_at: Option<i64>, end_reason: Option<String>, resumed_at: Option<i64>, resume_count: i64 }` ;
    `Db::session_open(&self, row: &SessionRow)` ; `Db::session_touch(&self, id, state, at, title: Option<&str>,
    end_reason_seen: Option<&str>)` ; `Db::session_close(&self, id, at, reason: &str)` ; `Db::session_current(&self,
    terminal_id) -> Option<SessionRow>` (dernière non close) ; `Db::sessions_open_for_workspace(&self, ws) ->
    Vec<SessionRow>`.
  - `sessions.rs` : `pub(crate) enum EndReason { Chosen(&'static str), Prompt, TerminalClosed, WorkspaceDeleted }` ;
    `pub(crate) fn closes(reason: &str) -> bool` (`prompt_input_exit`, `logout`, `clear`, `resume`) ;
    `Agents::on_session_event(&self, terminal: &str, ev: &v1::AgentHookEvent)` :
    - `SessionStart` : session différente de la courante → l'ancienne close (`clear`, `fork` : `end_reason` = source),
      nouvelle ligne ; même identifiant (`resume`, `compact`) → touchée ;
    - `StatusLine` avec un `session_id` différent de la courante → même traitement (seconde source, hooks coupés) ;
    - `SessionEnd` : raison rangée ; close seulement si `closes(reason)` ;
    - titre : `session_title`, sinon `session_name` du `StatusLine`, sinon le premier `prompt_title` ;
    - modèle, effort, permission : jamais pris d'un événement qui porte `agent_id` ; `effort` du `StatusLine` gardé ;
      ceux du lancement (tâche 8) priment.
  - Fin sur OSC 133 A (`Input::Prompt` de J6a, sonde `IDLE`) → `EndReason::Prompt` ; `TerminalKill` d'un client →
    `TerminalClosed` ; mort du PTY sans `kill` (SIGTERM, redémarrage) → rien.
  - `delete.rs` (J3c) : suppression d'un espace → sessions closes `workspace_deleted`.
  - `AgentState.session_id` et `AgentState.title` (J6a) remplis depuis la session courante.
- [ ] **Step 1 : tests rouges** : `sessions.rs` `chosen_reasons_only` (`other` → ouverte ; `prompt_input_exit`,
  `logout`, `clear`, `resume` → close) ; `clear_opens_new_session` ; `statusline_second_source` (pas de hook,
  `StatusLine` avec un nouvel identifiant → nouvelle ligne) ; `nested_event_not_used_for_model` (`agent_id` posé →
  modèle et effort inchangés) ; `title_precedence` ; `tests/resume.rs` `prompt_closes_only_when_idle` (OSC 133 A forgé
  par un faux agent au premier plan → session ouverte ; vrai retour au shell → close) ; `workspace_delete_closes`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : sessions d'agents, fin choisie seulement (d'après Orca) ».

### Task 7 : reprise après restauration — commande, validation, garde-fou, bandeaux (voie D)

**Files :** Create `crates/nyris-daemon/src/agents/resume.rs` ; Modify `crates/nyris-daemon/src/{agents/mod.rs,
terminals/{mod.rs,restore.rs},server.rs}` ; Test : `#[cfg(test)]` de `resume.rs`, `tests/resume.rs`.

**Interfaces :**
- Consumes : `resume_argv` et `find` (J6a), `Db::session_current`, `default_tabs::wait_ready` (J4b, premier OSC 133 A),
  citation `nyris_runtime::quote::quote_word` (J5d, règle de J2c1, `windows: bool`), `TerminalInfo.banner` (tâche 1).
- Produces :
  - `resume.rs` :
    - `pub(crate) enum Plan { Run(String /* ligne écrite au shell */), Refused(String /* raison */), Nothing }` ;
      `pub(crate) fn plan(row: &SessionRow, current_cwd: &str, workspace_root: Option<&Path>, repo_root:
      Option<&Path>, windows: bool) -> (Plan, Option<v1::AgentBanner>)` (pure) : identifiant UUID (sinon `Refused
      "identifiant invalide"`) ; dossier existant et sous l'espace ou son dépôt (sinon `Refused "dossier introuvable"`)
      ; argv par `resume_argv` avec modèle, effort et permission rangés (permission seulement si choisie au lancement ;
      `FULL_ACCESS` → pas de permission et bandeau `FULL_ACCESS_NOT_REPLAYED` « Relancé en mode par défaut : accès
      complet non rejoué ») ; `cd -- '<dossier>' && ` seulement si le dossier diffère ; agent sans reprise → `Nothing`.
    - `Agents::resume_restored(&self, terminal_id)` : appelé par la restauration de J2 pour chaque terminal restauré
      **dont le pty-host a été perdu** (pas pour un démon redémarré seul) ; attend `wait_ready` ; écrit la ligne et `\r`
      ; `resumed_at`, `resume_count + 1`, `AgentState.resumed_at` ; compte du garde-fou : si l'invite revient (sonde
      `IDLE`) en moins de 10 s, bandeau `RESUME_FAILED` « Reprise échouée » et aucune nouvelle tentative.
    - `Refused(r)` → bandeau `NOT_RESUMED` « Session non reprise : <r> ».
  - `server.rs` : bras 92 `AgentResume` (refait le plan, même garde-fou ; `not_found` sans session ouverte) et 93
    `AgentBannerDismiss` ; `TerminalInfo.banner` rempli.
- [ ] **Step 1 : tests rouges** :
  - `resume.rs` : `plan_claude` (modèle, effort → `claude --model m --effort high --resume <uuid>`) ;
    `resume_never_replays_risky_permission` (Review Focus 5 : `permission_mode` `default` rapporté par les hooks →
    aucun `--permission-mode` ; lancé en `FULL_ACCESS` → aucun drapeau et bandeau ; lancé en `ACCEPT_EDITS` →
    `--permission-mode acceptEdits`) ; `plan_codex_no_daemon` ; `plan_cd_only_when_needed` ; `bad_uuid_refused` ;
    `dir_outside_workspace_refused` ; `quoting_per_shell` (dossier avec `'` sous zsh et fish).
  - `tests/resume.rs` (faux `claude` : script qui note ses arguments puis attend ; pty-host tué pour simuler le
    redémarrage) : `resume_after_sigterm` (Review Focus 4 : faux Claude qui envoie `SessionEnd{other}` au SIGTERM puis
    meurt avec le PTY → relancé, arguments `--resume <id>`) ; `exited_session_not_resumed` (`SessionEnd
    {prompt_input_exit}` avant → rien) ; `daemon_only_restart_resumes_nothing` ; `failed_resume_not_retried`
    (le faux Claude sort aussitôt → bandeau « Reprise échouée », une seule relance ; `AgentResume` relance une fois de
    plus).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : reprise des agents après un redémarrage ».

### Task 8 : lancement — `AgentLaunch`, invite du shell, `wait-for-setup`, `issueCommand` (voie D)

**Files :** Create `crates/nyris-daemon/src/agents/launch.rs` ; Modify `crates/nyris-daemon/src/{agents/mod.rs,
terminals/mod.rs (create),projects/{create.rs,default_tabs.rs,config.rs},server.rs}` ; Test : `#[cfg(test)]` de
`launch.rs`, `tests/resume.rs` (lancement), `crates/nyris-daemon/tests/worktrees.rs`.

**Interfaces :**
- Consumes : `launch_argv`, `new_session_id`, `find` (J6a) ; `AgentSettings`, catalogue effectif (J6a) ;
  `default_tabs::{open, wait_ready}` (J4b) ; `setup_agent_startup_policy` (J3c `config.rs`) ; `from_issue` et
  `issueCommand` (J5d `create.rs`).
- Produces :
  - `launch.rs` : `pub(crate) fn command_line(launch: &v1::AgentLaunch, def: &AgentDef, settings: &AgentSettings,
    session_id: Option<&str>, windows: bool) -> Result<String, v1::Error>` (pure ; `agent_disabled` si désactivé ;
    permission : `ACCEPT_EDITS` → `--permission-mode acceptEdits` (Claude) / `-s workspace-write` (Codex) ;
    `FULL_ACCESS` → `--permission-mode bypassPermissions` / `--dangerously-bypass-approvals-and-sandbox` ; `DEFAULT` →
    rien) ; `session_id` posé pour les agents qui ont `session_flag` (Claude, omp).
  - `TerminalCreate.agent` : `create` vérifie l'installation (`agent_not_installed`), choisit l'identifiant de session,
    ouvre la ligne `agent_sessions` (modèle, effort et permission choisis), crée le terminal de shell et écrit
    `command_line` + `\r` au premier OSC 133 A (sinon après 2 s) ; `pending_launch` vrai jusque-là.
  - `WorkspaceCreate.agent` : un terminal d'agent ouvert après les `defaultTabs`. `issueCommand` : quand `from_issue`
    et `agent` sont posés ensemble, l'agent remplace la commande du dépôt, invite = URL de l'issue (validée par J5d).
  - **`wait-for-setup`** : politique = `setupAgentStartupPolicy` d'`orca.yaml` (J3c) sinon `agents.setupStartup` de
    `settings.json` (`"start-immediately"` par défaut, ou `"wait-for-setup"`) ; avec `wait-for-setup`, l'agent **et**
    les `defaultTabs` (J4b) attendent `setup_state = succeeded` ; échec → `pending_launch` reste vrai, bandeau
    `SETUP_FAILED` « Setup en échec : agent non lancé » ; `AgentLaunchNow` (bras 91) écrit la commande tout de suite.
- [ ] **Step 1 : tests rouges** :
  - `launch.rs` : `command_line_claude` (`--session-id` présent, invite après `--`, citée) ; `command_line_codex`
    (`codex --no-daemon … -- 'fix it'`) ; `permission_flags` ; `disabled_agent_refused` ; `override_used`.
  - `tests/resume.rs` : `launch_types_after_prompt` (faux `claude` : arguments notés après l'invite du shell, session
    ouverte avec le même identifiant) ; `not_installed_refused`.
  - `tests/worktrees.rs` : `wait_for_setup_holds_agent_and_tabs` (setup qui attend un fichier témoin → ni l'agent ni
    les `defaultTabs` lancés ; témoin posé → les deux lancés) ; `setup_failure_keeps_pending` (setup en échec → bandeau,
    rien lancé ; `AgentLaunchNow` → lancé) ; `issue_agent_replaces_issue_command`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : lancement d'agents, attente du setup ».

### Task 9 : app — ⌘⌥T, menu ▾ du « + », dialogue « Nouvel agent… » (voie A)

**Files :** Create `crates/nyris-app/src/agents/{mod.rs,launch_dialog.rs,menu.rs}` ; Modify
`crates/nyris-app/src/{tab_bar.rs,commands.rs,keymap/defaults.rs,menus.rs,shell.rs,main.rs}`,
`crates/nyris-runtime/src/client.rs` (méthode `terminal_create` inchangée : `TerminalCreate.agent` posé par l'appelant) ;
Test : `#[cfg(test)]` de `launch_dialog.rs`, `menu.rs`, `keymap/defaults.rs`, `shell.rs`.

**Interfaces :**
- Consumes : `Connection::agent_catalog` (J6a), `terminal_create`, `SpaceDoc::create(Placement::Tab)` (J4a).
- Produces :
  - `commands.rs` : `NewAgentTab` « Nouvel onglet d'agent », `NewAgentDialog` « Nouvel agent… » (catégorie « Agents ») ;
    `keymap/defaults.rs` : `cmd-alt-t` → `NewAgentTab` par `pick(Some("cmd-alt-t"), None)`, ligne `SPEC`.
  - `menu.rs` : menu ▾ à côté du « + » de la barre d'onglets : un élément par agent installé et activé (nom du
    catalogue), séparateur, « Nouvel agent… ».
  - `launch_dialog.rs` : `pub fn open(workspace_id: Option<String>, window: &mut Window, cx: &mut App)` ; champs :
    « Agent » (`Select`, agents installés et activés, défaut du catalogue), « Invite » (multiligne), « Modèle » (liste
    tirée du catalogue d'Orca pour l'agent, champ libre accepté), « Effort » (masqué si l'agent n'a pas d'effort),
    « Permission » (« Défaut », « Modifications acceptées », « Accès complet » ; ce dernier montre « L'agent pourra
    tout faire sans demander. »), dernier choix retenu par agent dans `settings.json` `agents.<id>.lastPermission` ;
    ⌘↩ (`PressEnter { secondary: true }`) et « Lancer » → `terminal_create` avec `agent` ; Entrée seule = saut de ligne.
  - Démon sans `agent.v1` : commandes masquées de la palette, ⌘⌥T sans effet, menu sans section agents.
- [ ] **Step 1 : tests rouges** : `launch_dialog.rs` `secondary_enter_launches` (requête `TerminalCreate` avec
  `agent.prompt` multiligne exact) ; `enter_inserts_newline` ; `full_access_warns` ; `last_permission_remembered` ;
  `menu.rs` `menu_lists_installed_enabled` ; `keymap/defaults.rs` `cmd_alt_t_mac_only` et
  `cmd_alt_t_azerty` (frappe ⌘⌥T avec la disposition AZERTY simulée, comme le test de ⌥Z de J5) ; `shell.rs`
  `every_command_is_wired` (décomptes mis à jour) ; `hidden_without_agent_cap`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : nouvel onglet d'agent et dialogue Nouvel agent ».

### Task 10 : app — section « Agent » de « Nouvel espace », agent depuis une issue (voie A)

**Files :** Modify `crates/nyris-app/src/sidebar/new_workspace.rs`, `crates/nyris-app/src/agents/launch_dialog.rs`
(champs partagés extraits en `fn agent_fields`) ; Test : `#[cfg(test)]` de `new_workspace.rs`.

**Interfaces :**
- Consumes : `new_workspace::open` (J3c, modes de J5d), `agent_fields` (tâche 9).
- Produces : section repliable « Agent » (fermée par défaut ; case « Lancer un agent », puis agent, invite, modèle,
  effort) → `WorkspaceCreate.agent` ; en mode issue (J5d), choix « Lancer un agent » ou « Commande du dépôt » (radio,
  défaut : agent si l'agent par défaut est installé, sinon la commande) ; l'invite se préremplit de l'URL de l'issue.
- [ ] **Step 1 : tests rouges** : `agent_section_sends_launch` ; `agent_section_closed_sends_nothing` ;
  `issue_mode_agent_choice` (choix « Lancer un agent » → `agent` avec l'URL ; « Commande du dépôt » → pas d'`agent`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : agent dans Nouvel espace et depuis une issue ».

### Task 11 : app — commandes rapides d'invite, titre d'onglet, bandeaux, menu d'onglet (voie A)

**Files :** Modify `crates/nyris-app/src/{terminal/{quick_commands.rs,header.rs},tab_title.rs,tab_bar.rs}` ; Test :
`#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : `AgentStates` (J6a `daemon_link.rs`), `TerminalInfo.{banner, pending_launch}`, `agent_launch_now`,
  `agent_resume`, `agent_banner_dismiss`.
- Produces :
  - `quick_commands.rs` : `QuickCommand` gagne `agent: Option<String>` et `prompt: Option<String>` (Orca `action:
    'agent-prompt'`) ; une entrée avec `"agent"` et `"prompt"` (sans `"command"`) ouvre un onglet d'agent dans l'espace
    actif ; bornes de J2c1 (libellé 80, invite 4 000) ; `"command"` et `"prompt"` ensemble → avertissement « quick_commands :
    command et prompt à la fois, entrée ignorée ».
  - `tab_title.rs` (J4a) : ordre titre choisi par l'utilisateur > `AgentState.title` > titre OSC.
  - `header.rs` : bandeau au-dessus du terminal quand `banner` est posé : texte, boutons « Réessayer »
    (`RESUME_FAILED` → `agent_resume`), « Lancer quand même » (`SETUP_FAILED` → `agent_launch_now`), « Fermer »
    (`agent_banner_dismiss`) ; `pending_launch` : ligne atténuée « Agent en attente… ».
  - `tab_bar.rs` : style « relancé » de J1 (fond ambre sourd, texte ambre) tant que `AgentState.resumed_at` est posé et
    que l'onglet n'a pas été montré ; infobulle « Relancé après le redémarrage du <date> » ; menu contextuel d'un onglet
    d'agent : « Copier l'identifiant de session ».
- [ ] **Step 1 : tests rouges** : `quick_commands.rs` `agent_prompt_entry` et `command_and_prompt_rejected` ;
  `tab_title.rs` `user_title_beats_session_title` ; `header.rs` `banner_buttons_send_requests` (trois boutons, trois
  requêtes) ; `tab_bar.rs` `resumed_style_until_shown` ; `copy_session_id`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : invites rapides, titres de session, bandeaux de reprise ».

### Task 12 : Réglages > Agents (12a, voie A) ; bout en bout, notices, `features.md` (12b)

**Files :** Create `crates/nyris-app/src/settings_window/agents.rs` ; Modify `crates/nyris-app/src/settings_window/
mod.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test : `#[cfg(test)]` de `agents.rs`,
`crates/nyris-daemon/tests/{integrations.rs,resume.rs}`.

**Interfaces :**
- Consumes : `agent_catalog`, `agent_detect`, `agent_integrations`, `agent_integration_set`, `AgentIntegrationsChanged`.
- Produces : page « Agents » : liste du catalogue (installés d'abord ; « Activé », « Par défaut ») ; « Redétecter » ;
  pour Claude et Codex, l'interrupteur « Intégration » et les états « Hooks », « Ligne d'état », « Fonction du shell »
  en texte (« posés », « absents », « illisible : <chemin> », « à approuver : ouvrez Codex », « Windows : J14 ») ;
  surcharges `agents.<id>.command` et `.args` (champs écrits par `save_settings`) ; `agents.setupStartup` (« Lancer
  aussitôt » / « Attendre le setup »). Ouverte par la palette « Agents : intégrations ».
- [ ] **Step 1 (12a) : tests rouges** : `integration_switch_sends_set` ; `states_rendered_as_text` (chaque état, texte
  exact) ; `override_saved_to_settings`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes ; **Step 5 :** commit « app : réglages
  des agents ».
- [ ] **Step 6 (12b, après la voie A) :** `tests/integrations.rs` `enable_then_disable_restores_files` (Claude et Codex
  dans un `HOME` temporaire : fichiers égaux en JSON à la sauvegarde après retrait) ; `tests/resume.rs`
  `launch_then_restart_resumes` (faux `claude` lancé par `TerminalCreate.agent`, pty-host tué, démon relancé → relancé
  avec `--resume` et l'identifiant choisi au lancement) ; `THIRD_PARTY_NOTICES.md` (Orca : événements et versions,
  `statusLine`, fonction `codex`, déplacements d'approbations, arguments de reprise, fin choisie, ⌘⌥T ; Codex :
  format de `hook_key`) ; `docs/features.md` : lignes 248, 251, 258, 259 (pose) cochées « J6b » ; 267 et 269 annotées
  « hooks J6b » ; 296 annotée « J6b : `--session-id`, reprise » ; reports entrants de J3 (agent dans « Nouvel
  espace », `wait-for-setup`, fermeture des sessions), de J4 (titre depuis la session) et de J5 (`issueCommand`)
  cochés. Portes complètes.
- [ ] **Step 7 :** commit « J6b : bout en bout, notices, features.md ».

## Merge notes

J6b commence sur `j3-projets` **après** la fusion de J6a ; J6c avance en même temps sur son propre bloc de numéros.

- **`agent.proto`, `daemon.proto`, `terminal.proto`, `worktree.proto`** : J6c y ajoute ses blocs (`AgentSeen`,
  `muted`…) aux numéros qui suivent ceux de J6b ; le second plan fusionné garde les lignes des deux.
- **`server.rs`** : bras 89–93 ici ; J6c ajoute les siens ; `mutates()` et `forwards` additionnés.
- **`keymap/defaults.rs`, `commands.rs`, `menus.rs`, `shell.rs`** : J6c ajoute ses commandes (« Agents »,
  Affichage) ; décomptes de `every_command_is_wired` additionnés à la fusion.
- **`tab_bar.rs`** : J6a (pastille), J6b (style « relancé », menu contextuel), J6c (non-lu, titre de fenêtre) ; chacun
  ne touche que sa fonction nommée.
- **`agents/state.rs`** (J6a) : la tâche 6 n'y ajoute que l'appel à `on_session_event` et le remplissage de
  `session_id` et `title` ; J6c y ajoute `Seen`.
- **`projects/delete.rs`** : J5e (bloquant `live-agent`, produit par J6c) ; la tâche 6 n'ajoute que la clôture des
  sessions.
- **Intégration au shell** : J5a T13 (historique) a touché `.zshrc` et `rcfile.bash` ; la tâche 5 ajoute un bloc en fin
  de fichier.

## Reports : où ils vont

| Report (source) | Sort |
|---|---|
| `AgentSeen`, badge « relancé » effacé à la vue par tous les clients, carte, section Agents, notifications | J6c |
| Compte d'un lancement (`AgentLaunch.account_id`), intégrations par compte (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`) | J6d T4 (le champ existe ; J6b passe `""`, le compte système) |
| Lectures de limites du `statusLine`, client `CodexRpc` pour `account/rateLimits/read` | J6d T2–T3 |
| Panneau Sessions (reprise depuis le panneau) | J6e T10 (s'appuie sur `Db::session_*` et `AgentResume`) |
| Extension omp, hooks des 44 autres agents, hooks sous Windows | J14 |
| Numéros 94–99, 47–51, 16, `Workspace` 41–44, `WorkspaceUpdate` 14–16, `WorkspaceCreate` 14–15, `TerminalCreate` 11–12, `TerminalInfo` 15 | libres dans le bloc de J6b, non réservés |

## Décisions du planificateur

1. **12 tâches, contrat en tâche 1** : la spec comptait 12 tâches sans contrat ; « `wait-for-setup` » (spec tâche 8) est
   fondu dans le lancement (tâche 8), qui en est le seul appelant, et « écriture sûre » garde sa tâche (un relecteur peut
   la refuser seule).
2. **`codex app-server --listen stdio://`, sans `--no-daemon`** : `codex app-server --help` n'a pas ce drapeau (la spec
   §5.5 l'écrit) ; le serveur lancé ainsi est déjà propre à Nyris, le démon partagé ne concerne que la TUI.
3. **Politique `wait-for-setup` : `orca.yaml` (déjà lu par J3c) puis `agents.setupStartup` de `settings.json`** : la
   « réglage par projet » de la spec est la clé d'`orca.yaml` du projet ; aucun champ de projet ni de requête.
4. **Bandeaux portés par `TerminalInfo.banner`** (un par terminal, texte prêt) plutôt que par des événements : un client
   qui se connecte après la reprise les voit ; « Fermer » les efface pour tous.
5. **`AgentResume` et `AgentLaunchNow` comme requêtes** : « Réessayer » et « Lancer quand même » agissent dans le démon,
   seul à connaître la commande et la session.
6. **Fonction `codex` seulement si `NYRIS_HOOK` est posé** : sans lui, elle ne sert à rien (aucun hook ne parlerait à
   Nyris) et changerait `codex` pour rien.
7. **Dernière permission retenue dans `settings.json` (`agents.<id>.lastPermission`)** : préférence d'interface, écrite
   par l'app comme les autres réglages.
8. **Aucune migration** : `agent_sessions` (`0011`) et `daemon_settings` (`0009`) suffisent ; aucun ajout à J6a.

## Vérification manuelle : non vérifiée, à faire par le propriétaire

À ajouter à la note du coffre « Nyris - J6 vérifications manuelles (à faire) ». Mac AZERTY, `NYRIS_HOME`, `HOME` pour
Claude et Codex via `CLAUDE_CONFIG_DIR` et `CODEX_HOME` temporaires (un compte de test connecté dans chacun), jamais les
vrais `~/.claude` ni `~/.codex` ; Nyris lancé depuis `target/Nyris.app`.

- Copier d'abord un `settings.json` avec une entrée de type Orca et un `statusLine`, et un `hooks.json` avec une entrée
  approuvée ; activer Claude et Codex ; entrées tierces intactes, entrées Nyris en fin, entrée tierce de Codex
  toujours approuvée ; ouvrir Codex : aucune demande d'approbation.
- ⌘⌥T, dialogue « Nouvel agent… » (⌘↩), « Nouvel espace » avec agent, invite et `wait-for-setup`, commande rapide
  d'invite, agent depuis une issue.
- Deux Claude et un Codex en cours, un omp lancé par Nyris : redémarrer le Mac ; chacun repart sur sa session, badge
  « relancé » ; un agent quitté avant l'arrêt ne repart pas.
- Couper chaque intégration ; effacer le `NYRIS_HOME` temporaire avant : le `statusLine` d'origine s'affiche encore.
