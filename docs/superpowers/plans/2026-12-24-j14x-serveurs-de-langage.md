# J14x — Serveurs de langage (LSP) : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** voie de parité, paire **(J14v ∥ J14x)**, après **(J14r ∥ J14u)**. J14x (9 tâches) part de `j3-projets`
**après la fusion de J14m** (éditeur : remplacer partout, sélection multiple) et donc de J9 (éditeur, explorateur,
veilleur), de J7a (confiance du dépôt) et de J14t (gestionnaire de ressources). Il tourne en parallèle de J14v (dépôt
`nyris-ios`, aucun fichier commun). Numéros, codes, portées et **Global Constraints** de base :
`2026-12-24-j14a-empaquetage-signature.md`.

**Goal :** l'éditeur de J9 gagne diagnostics, survol, aide de signature, complétion, aller à la définition et à
l'implémentation, références, renommer, formater, actions de code et symboles, fournis par les serveurs de langage que
l'utilisateur a installés. Le démon les lance **seulement pour un dépôt approuvé**, avec des commandes venues du seul
`settings.json` de l'utilisateur ou du catalogue compilé, résolues hors du dépôt. Les agents lisent les mêmes
diagnostics et définitions par la CLI.

**Architecture :**
- **Démon** : `crates/nyris-daemon/src/lsp/{mod.rs,codec.rs,client.rs,registry.rs,catalog.rs,command.rs,sync.rs,
  position.rs,diagnostics.rs,features.rs,server_requests.rs}`. Un serveur par (espace, langage) est un enfant durable
  du démon (règle de `provider-exec` de J12). Sur un hôte distant (J11), l'app parle au démon de l'hôte par sa session
  habituelle : le serveur tourne là-bas, avec les mêmes gardes et les réglages de cet hôte.
- **App** : `crates/nyris-app/src/editor/lsp/{mod.rs,diagnostics.rs,hover.rs,signature.rs,completion.rs,snippet.rs,
  navigation.rs,rename.rs,code_actions.rs}`, panneau `crates/nyris-app/src/problems.rs`, page
  `crates/nyris-app/src/settings_window/lsp.rs`.
- **CLI** : `crates/nyris-cli/src/lsp.rs`.
- **Contrat** : `proto/nyris/v1/lsp.proto`, créé ici (`// J14x`), importé par `daemon.proto`.

**Tech Stack :** Rust 1.100.1. **Crate neuf nommé par la spec §3** : `lsp-types` (MIT ; 0.97 déjà au lock en
transitif, version vérifiée au Step 0 de T1). Aucun autre. Rien n'est livré : aucun serveur, donc aucune licence de
serveur à tenir.

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) : §5.34 en
entier, §5.33, §6 (`lsp_trust`, `lsp_roundtrip`), §7 J14x, §8.2 J9 (LSP), §8.5 (J9 décision 5), §9 décisions 29 et 36.
Contrôle du constructeur : question 7 (garde de confiance, lignes de lancement). Spec de J7 §5.15 (confiance du dépôt),
de J9 §4 et décision 5. Plans amont : J7a (`chat/trust.rs` : `inventory`, `decide`, `Chats::check_trust`,
`ChatTrust`), J9a (`files/watch.rs`), J9b (`editor/`, tampons), J9c (liste de références, ⌘K), J14m (aperçu de
« Remplacer partout »), J14t (`resources.rs` : enfants du démon, seuil de 4 Gio), J14p (`profiles::home_for`), J14c
(`PageId`), J2 (`terminals::login_env`).

**Sources :** spécification LSP 3.17 (Microsoft, licence MIT pour le texte et les schémas) ; documentation de chaque
serveur pour sa ligne de lancement. Orca n'a pas de client LSP à reprendre. Aucun code GPL lu (ni Zed, ni Helix).

**Écart avec la spec §7 :** aucun dans l'ordre (neuf tâches). Précisions :
- **Confiance** : la garde réutilise la décision de J7 §5.15 (`Chats::check_trust`). La bannière « Activer les serveurs
  de langage pour ce dépôt » montre l'inventaire de J7a, ajoute la phrase sur le code que les serveurs exécutent, et
  enregistre la même confiance (`ChatTrust` avec l'empreinte affichée).
- **Raccourcis** des actions de code : macOS `⌘.` et `⌥↩` en second ; Windows `Ctrl+.` et `Alt+Entrée` ; Linux
  `Alt+Entrée` seulement (`Ctrl+.` est le sélecteur d'emoji d'IBus) ; aucun `Ctrl+Alt+…`.
- **Page de réglages neuve** : `PageId::Lsp` (« Serveurs de langage »), après Terminal (pages ajoutées par leurs
  plans, J14c).

## Numéros (bloc de J14x dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 800 `lsp_status` (READ), 801 `lsp_diagnostics` (READ), 802 `lsp_sync` (CONTROL), 803 `lsp_restart` (CONTROL), 804 `lsp_hover` (READ), 805 `lsp_signature_help` (READ), 806 `lsp_completion` (READ), 807 `lsp_goto` (READ), 808 `lsp_rename` (READ, aperçu), 809 `lsp_format` (READ, aperçu), 810 `lsp_code_actions` (READ), 811 `lsp_code_action_resolve` (CONTROL), 812 `lsp_symbols` (READ) | 813 |
| `Response` | 383 `lsp_status`, 384 `lsp_diagnostics`, 385 `lsp_hover`, 386 `lsp_signature`, 387 `lsp_completion`, 388 `lsp_locations` (références, définitions, symboles), 389 `lsp_workspace_edit`, 390 `lsp_code_actions` | — |
| `Event` | 152 `lsp_diagnostics_changed`, 153 `lsp_server_state`, 154 `lsp_apply_edit` | — |
| Champs ajoutés (J0–J13) | aucun | 610…619 |
| Migration | aucune | — |

Capacité : `lsp.v1` (`CAP_LSP`). Codes (sortie 1) : `lsp_untrusted`, `lsp_server_missing`, `lsp_command_in_repo`,
`lsp_command_not_allowed`, `lsp_server_stopped`, `lsp_no_server`, `lsp_timeout`, `lsp_request_failed`,
`lsp_stale_version`. Ils s'ajoutent à `exit_for`.

## Global Constraints

Toutes celles de J14a, et en plus (spec, mot pour mot pour les décisions) :
- « **un serveur ne démarre que pour un dépôt approuvé par la confiance de J7 §5.15, aussi sur un hôte distant ; avant,
  une bannière « Activer les serveurs de langage pour ce dépôt »** » — `rust-analyzer` lance `build.rs` et les macros
  procédurales, `typescript-language-server` charge `node_modules/typescript` et les greffons du `tsconfig`, `jdtls`
  importe Gradle ou Maven, `gopls` peut télécharger une chaîne d'outils.
- « **seules les commandes du `settings.json` utilisateur (ou du catalogue compilé) sont admises, avec un chemin résolu
  hors de la racine du dépôt** ». Une entrée de réglage de projet n'est jamais lue pour une commande.
- **Nyris n'installe aucun serveur.** « Installer <serveur> » ouvre un terminal avec la commande documentée **tapée
  mais non lancée** : l'humain appuie sur Entrée.
- **Aucun débogueur** (non-objectif).
- **La saisie n'attend jamais un serveur** : complétion affichée si elle arrive en moins de 300 ms après la frappe,
  sinon à l'arrivée ; réponse d'une version de tampon dépassée jetée.
- Arrêt 10 min après la fermeture du dernier fichier du langage dans l'espace ; 3 redémarrages au plus par 5 min, puis
  « Serveur de langage arrêté — Relancer ».
- Les agents n'ont que des lectures (`lsp diagnostics`, `lsp definition`) ; ils ne démarrent un serveur que dans un
  dépôt déjà approuvé.
- **Profil** (J14p) : `settings.json` et `<NYRIS_HOME>/lsp/` se lisent sous `profiles::home_for(profil servi)`.
- Textes en français, direction Atelier, accent `#e0a458` ; soulignés de diagnostics par les jetons d'erreur,
  d'avertissement et d'information de J1, jamais une couleur écrite en dur.

## Review Focus

1. **Un serveur lancé depuis le dépôt.** `rust-analyzer` trouvé dans `./bin` par le `PATH` de connexion (direnv), dans
   `node_modules/.bin` du dépôt, par un lien symbolique du `settings.json` qui pointe dans le dépôt, ou réglage de
   projet `lsp.command` : refusé (`lsp_command_in_repo`, `lsp_command_not_allowed`). → T3
   (`command_in_repo_refused`, `command_symlink_into_repo_refused`, `project_setting_ignored`).
2. **Un dépôt cloné qui exécute avant l'approbation.** Ouverture d'un `.rs` dans un dépôt non approuvé, par l'app, par
   `nyris lsp diagnostics` d'un agent, ou sur un hôte distant : aucun processus lancé. Empreinte changée (nouveau
   `.mcp.json`) : la bannière revient. → T2 (`lsp_trust`, `lsp_trust_remote`, `lsp_trust_rehash`).
3. **Positions fausses sur du texte non ASCII.** Emoji, CJK, `é` décomposé, fin de ligne CRLF : diagnostics, complétion
   et renommage au bon endroit, en UTF-16 comme en UTF-8 négocié. → T4 (`position_utf16_emoji`, `position_crlf`).
4. **Un serveur qui inonde ou meurt.** 50 000 diagnostics, messages de 200 Mio, serveur qui meurt au démarrage en boucle
   : plafonds, arrêt après le 4e essai, aucune croissance de la mémoire du démon. → T2 (`codec_message_cap`,
   `restart_cap_then_stopped`), T5 (`diagnostics_capped`).
5. **Une modification de serveur non demandée.** `workspace/applyEdit` reçu hors d'une action de code de l'humain, ou
   qui touche un fichier hors de l'espace : refusé. → T8 (`apply_edit_only_during_action`,
   `apply_edit_outside_workspace_refused`).

---

### Task 1 : contrat `lsp.v1`

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14x T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14x' crates/nyris-cli/tests/app_only.txt` vaut 0.
>
> **Amendement (pré-vol J14, C2)** : les lignes de portée vont dans la table unique `sensitive_requests_classified`
> (J11a1, règle de J14a) ; le nom `j14x_requests_classified` du plan n'est que le filtre `cargo test` de ces lignes.

**Files :** Create `proto/nyris/v1/lsp.proto`, `crates/nyris-daemon/src/lsp/mod.rs` ; Modify
`proto/nyris/v1/daemon.proto`, `crates/nyris-daemon/{Cargo.toml,src/server.rs}`, `crates/nyris-cli/src/output.rs` ;
Test : tests de `nyris-protocol`.

**Interfaces :**
- Consumes : table de J14a ; `(nyris.scope)`.
- Produces (`lsp.proto`, `package nyris.v1`, en-tête : capacité `lsp.v1`) :
  - `LspPos { uint32 line = 1; uint32 col = 2; }` (colonnes en octets UTF-8 du tampon de J9 ; conversion au démon) ;
    `LspRange { LspPos start = 1; LspPos end = 2; }` ; `LspFile { string workspace_id = 1; string path = 2; }` (chemin
    relatif à l'espace) ;
  - `enum ServerState { SERVER_STATE_UNSPECIFIED = 0; UNTRUSTED = 1; MISSING = 2; STARTING = 3; READY = 4; STOPPED =
    5; }` ; `LspServer { string language = 1; string name = 2; ServerState state = 3; string detail = 4; string
    install_hint = 5; uint32 restarts = 6; }` ;
  - `LspStatus { string workspace_id = 1; }` → `LspStatusResult { repeated LspServer servers = 1; uint32 errors = 2;
    uint32 warnings = 3; string trust_hash = 4; repeated string trust_items = 5; }` ;
  - `LspDiagnostic { string path = 1; LspRange range = 2; uint32 severity = 3; string message = 4; string source = 5;
    string code = 6; }` ; `LspDiagnostics { string workspace_id = 1; string path = 2; }` (vide = tout l'espace) →
    `LspDiagnosticsResult { repeated LspDiagnostic items = 1; bool truncated = 2; }` ;
  - `LspSync { LspFile file = 1; uint32 version = 2; oneof op { string open_text = 3; LspChanges change = 4; bool save
    = 5; bool close = 6; } }`, `LspChanges { repeated LspChange changes = 1; }`, `LspChange { LspRange range = 1;
    string text = 2; }` ;
  - `LspRestart { string workspace_id = 1; string language = 2; }` ;
  - `LspAt { LspFile file = 1; uint32 version = 2; LspPos pos = 3; }` ; `LspHover { LspAt at = 1; }` →
    `LspHoverResult { string markdown = 1; LspRange range = 2; }` ; `LspSignatureHelp { LspAt at = 1; }` →
    `LspSignatureResult { repeated string signatures = 1; uint32 active = 2; uint32 active_param = 3; repeated
    LspRange param_ranges = 4; }` ;
  - `LspCompletion { LspAt at = 1; string trigger = 2; uint32 resolve_index = 3; bool resolve = 4; }` →
    `LspCompletionResult { repeated LspItem items = 1; bool incomplete = 2; uint32 version = 3; }`, `LspItem { string
    label = 1; uint32 kind = 2; string detail = 3; string insert = 4; bool snippet = 5; LspRange replace = 6; string
    doc_markdown = 7; repeated LspEdit extra = 8; }` ;
  - `enum GotoKind { GOTO_KIND_UNSPECIFIED = 0; DEFINITION = 1; IMPLEMENTATION = 2; TYPE_DEFINITION = 3; REFERENCES =
    4; }` ; `LspGoto { LspAt at = 1; GotoKind kind = 2; }` → `LspLocations { repeated LspLocation items = 1; }`,
    `LspLocation { string path = 1; LspRange range = 2; string name = 3; uint32 symbol_kind = 4; string container =
    5; string preview = 6; }` ;
  - `LspEdit { string path = 1; LspRange range = 2; string text = 3; }` ; `LspRename { LspAt at = 1; string new_name =
    2; }`, `LspFormat { LspFile file = 1; uint32 version = 2; LspRange range = 3; }` → `LspWorkspaceEdit { repeated
    LspEdit edits = 1; repeated string files_created = 2; repeated string files_renamed = 3; }` ;
  - `LspCodeActions { LspFile file = 1; uint32 version = 2; LspRange range = 3; }` → `LspCodeActionsResult { repeated
    LspCodeAction actions = 1; }`, `LspCodeAction { uint32 index = 1; string title = 2; string kind = 3; bool
    preferred = 4; }` ; `LspCodeActionResolve { LspFile file = 1; uint32 index = 2; }` → `LspWorkspaceEdit` ;
  - `LspSymbols { string workspace_id = 1; string path = 2; string query = 3; }` (avec `path` : symboles du document ;
    sans : de l'espace) → `LspLocations` ;
  - événements : `LspDiagnosticsChanged { string workspace_id = 1; string path = 2; uint32 errors = 3; uint32 warnings
    = 4; }`, `LspServerState { string workspace_id = 1; LspServer server = 2; }`, `LspApplyEdit { string request_id =
    1; LspWorkspaceEdit edit = 2; string label = 3; }` ;
  - `daemon.proto` : `import "nyris/v1/lsp.proto";` ; variantes 800…812, 383…390, 152…154 ; `CAPABILITIES` gagne
    `lsp.v1` ; `output.rs` : codes de la section Numéros ; `lsp-types` direct (version du lock).
- [ ] **Step 0 :** `grep -n` de 800…812, 383…390, 152…154 → libres ; version et licence de `lsp-types`.
- [ ] **Step 1 : tests rouges** : `j14x_requests_classified` (lectures READ, `lsp_sync`, `lsp_restart` et
  `lsp_code_action_resolve` CONTROL).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -- --test-threads=3 j14x_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; `every_request_has_explicit_scope` ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « LSP : contrat lsp.v1 ».

### Task 2 : client JSON-RPC, cycle de vie des serveurs, garde de confiance

**Files :** Create `crates/nyris-daemon/src/lsp/{codec.rs,client.rs,registry.rs,server_requests.rs}`,
`crates/nyris-fake-lsp/{Cargo.toml,src/main.rs}`, `crates/nyris-daemon/tests/lsp.rs` ; Modify
`crates/nyris-daemon/src/{lib.rs,server.rs}`, `crates/nyris-daemon/src/resources.rs` (J14t : libellé « Serveur de
langage <nom> »), `Cargo.toml` racine (membre) ; Test : `#[cfg(test)]`, `tests/lsp.rs`.

**Interfaces :**
- Consumes : `Chats::check_trust` (J7a) ; enfants durables (J12) ; `resources.rs` (J14t).
- Produces :
  - `codec.rs` (pur) : `pub(crate) fn encode(msg: &serde_json::Value) -> Vec<u8>` (`Content-Length: <n>\r\n\r\n`) ;
    `pub(crate) struct Decoder` : `push(&mut self, bytes) -> Result<Vec<Value>, CodecError>` (en-têtes ≤ 8 Kio,
    `Content-Type` toléré, message ≤ 64 Mio sinon `CodecError::TooLarge` et serveur arrêté) ;
  - `client.rs` : `pub(crate) struct LspClient` : enfant lancé avec `env_clear()` puis l'environnement de connexion
    (`login_env`), dossier courant = racine de l'espace ; `request(method, params, timeout) -> Result<Value,
    v1::Error>` (ids croissants, `$/cancelRequest` à l'abandon, délai par méthode : 5 s, `initialize` 60 s) ;
    `notify(method, params)` ; boucle de lecture qui répond aux requêtes du serveur (`server_requests.rs`) et diffuse
    les notifications ; `initialize` avec `general.positionEncodings = ["utf-8", "utf-16"]`, `workspaceFolders`,
    capacités client des fonctions de T5–T8 ; `shutdown` puis `exit`, arrêt dur à 5 s ;
  - `server_requests.rs` : `workspace/configuration` (section des options du réglage), `client/registerCapability`
    (motifs de `didChangeWatchedFiles` gardés), `window/workDoneProgress/create` (accepté, progrès relayé dans
    `LspServerState.detail`), `window/showMessageRequest` (`null`), `workspace/workspaceFolders`, `workspace/applyEdit`
    (T8) ; toute autre méthode → erreur `MethodNotFound` ;
  - `registry.rs` : `pub(crate) struct Registry` : clé `(workspace_id, language)` ; `ensure(state, file) ->
    Result<Arc<LspClient>, v1::Error>` : **d'abord** `check_trust(workspace_id)` (`chat_repo_untrusted` → `lsp_untrusted`
    ; état `UNTRUSTED` avec `trust_hash` et `trust_items` pour la bannière), puis commande (T3), puis lancement ;
    minuterie de 10 min à la fermeture du dernier fichier ; mort → redémarrage avec reprise des fichiers ouverts, 3 par 5
    min, puis `STOPPED` ; `LspRestart` remet le compteur ; `LspServerState` à chaque changement.
- [ ] **Step 1 : tests rouges** :
  - `codec_roundtrip`, `codec_split_frames`, `codec_message_cap` ;
  - `lsp_trust` (dépôt non approuvé → aucun processus lancé, état `UNTRUSTED` ; après `ChatTrust` → lancé) ;
    `lsp_trust_rehash` (nouveau `.mcp.json` → `UNTRUSTED` de nouveau) ; `lsp_trust_remote` (démon de test joint par un
    tunnel de J11 : même règle) ; `lsp_agent_cli_untrusted` (CLI d'un terminal marqué dans un dépôt non approuvé →
    `lsp_untrusted`, aucun processus) ;
  - `restart_cap_then_stopped` (faux serveur qui meurt 4 fois → `STOPPED`) ; `idle_stop_10min` (horloge de test) ;
    `server_requests_answered` ; `unknown_server_request_refused`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon -p nyris-fake-lsp` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 codec_ lsp_trust
  lsp_agent restart_cap idle_stop server_requests unknown_server` → FAIL.
- [ ] **Step 3 :** implémenter ; `nyris-fake-lsp` : serveur de test piloté par un script JSON (réponses, diagnostics,
  morts provoquées).
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « LSP : client JSON-RPC, cycle de vie, garde de confiance ».

### Task 3 : catalogue, détection, entrées du `settings.json` utilisateur

**Files :** Create `crates/nyris-daemon/src/lsp/{catalog.rs,command.rs}`, `crates/nyris-app/src/settings_window/
lsp.rs` ; Modify `crates/nyris-daemon/src/lsp/registry.rs`, `crates/nyris-app/src/settings_window/{mod.rs,
registry.rs}` (`PageId::Lsp`), `crates/nyris-app/src/editor/mod.rs` (bannière) ; Test : `#[cfg(test)]`,
`tests/lsp.rs`, fenêtre headless.

**Interfaces :**
- Consumes : `settings.json` de l'utilisateur (sous `profiles::home_for`, clé `lsp`, lue par le démon de la machine
  qui porte l'espace) ; `login_env` ; racines de l'espace et de son dépôt (J3).
- Produces :
  - `catalog.rs` : `pub(crate) fn language_of(path: &Path) -> Option<&'static str>` (pur : `rs` → `rust` ; `ts tsx js
    jsx mjs cjs` → `typescript` ; `py pyi` → `python` ; `go` ; `c h cc cpp hpp` → `c` ; `swift` ; `java` ; `lua` ;
    `yaml yml` ; `json jsonc` ; `css scss less` ; `md` → `markdown`) ; `pub(crate) const CATALOG: &[Entry]` (lignes de
    la spec, mot pour mot : `rust-analyzer` ; `typescript-language-server --stdio` ; `basedpyright-langserver --stdio`
    puis `pyright-langserver --stdio` ; `gopls` ; `clangd` ; `sourcekit-lsp` ; `jdtls -data <NYRIS_HOME>/lsp/jdtls/
    <espace>` ; `lua-language-server` ; `yaml-language-server --stdio` ; `vscode-json-language-server --stdio` ;
    `vscode-css-language-server --stdio` ; `marksman server`), avec pour chacun le texte d'installation documenté
    (`rustup component add rust-analyzer`, `npm install -g typescript-language-server typescript`, `pip install
    basedpyright`, `go install golang.org/x/tools/gopls@latest`, paquet du système pour `clangd`, Xcode pour
    `sourcekit-lsp`, gestionnaire de paquets pour `jdtls`, `lua-language-server` et `marksman`, `npm install -g
    yaml-language-server`, `npm install -g vscode-langservers-extracted`) ;
  - `command.rs` : `pub(crate) fn resolve(entry: &CommandSpec, path_env: &OsStr, forbidden_roots: &[PathBuf]) ->
    Result<PathBuf, v1::Error>` : nom nu cherché dans le `PATH` de connexion **en sautant** tout dossier situé sous une
    racine interdite ; chemin absolu accepté ; le résultat est canonicalisé (liens suivis) ; sous une racine interdite →
    `lsp_command_in_repo` ; introuvable → `lsp_server_missing` avec le texte d'installation ; racines interdites : racine
    du dépôt, dossier de l'espace, racine du checkout principal ;
  - réglage `lsp.<langage>` du `settings.json` **utilisateur** : `{ "command": "…", "args": […],
    "initialization_options": {…}, "enabled": bool }` ; toute clé `lsp` venue d'un réglage de projet (`orca.yaml`,
    `.nyris/`) est ignorée et listée dans la page « ignoré : réglage de projet » ;
  - page « Serveurs de langage » : un tableau Langage · Serveur · État · Commande ; « Installer <serveur> » ouvre un
    terminal dans l'espace avec la commande tapée, sans Entrée ; « Relancer » ; « Désactiver pour ce langage » ;
  - bannière de l'éditeur (état `UNTRUSTED`) : « Activer les serveurs de langage pour ce dépôt » ; texte « Les serveurs
    de langage exécutent du code du dépôt (build.rs, greffons, Gradle). » puis `trust_items` ; boutons « Faire confiance
    » (`ChatTrust` avec `trust_hash`) et « Plus tard ».
- [ ] **Step 1 : tests rouges** : `language_of_table` ; `catalog_lines_exact` ; `command_in_repo_refused` (`PATH`
  avec `<dépôt>/bin` en tête et un faux `rust-analyzer` dedans → le dossier est sauté ; seul celui-là existe →
  `lsp_command_in_repo`) ; `command_symlink_into_repo_refused` ; `node_modules_bin_skipped` ;
  `project_setting_ignored` ; `missing_server_hint` ; `install_types_without_enter` (fenêtre headless : la commande
  est dans le terminal, aucun `\r` envoyé) ; `banner_trust_flow`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 language_of catalog_lines command_ node_modules_bin project_setting missing_server install_types
  banner_trust` → FAIL.
- [ ] **Step 3 :** implémenter ; chaînes en `fr.yml` et `en.yml`.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « LSP : catalogue, commandes de l'utilisateur hors du dépôt, page et bannière ».

### Task 4 : synchronisation du tampon et des fichiers

**Files :** Create `crates/nyris-daemon/src/lsp/{sync.rs,position.rs}`, `crates/nyris-app/src/editor/lsp/mod.rs` ;
Modify `crates/nyris-app/src/editor/{buffers.rs,mod.rs}` (J9b), `crates/nyris-daemon/src/files/watch.rs` (J9a) ;
Test : `#[cfg(test)]`, `tests/lsp.rs`.

**Interfaces :**
- Consumes : tampons de J9b (version, modifications) ; veilleur de J9a.
- Produces :
  - `position.rs` (pur) : `pub(crate) enum Encoding { Utf8, Utf16 }` ; `pub(crate) fn to_lsp(line: &str, byte_col: u32,
    enc) -> u32` et `pub(crate) fn from_lsp(line: &str, col: u32, enc) -> u32` (colonne au-delà de la ligne ramenée à
    sa fin ; `\r` final exclu) ;
  - `sync.rs` : `didOpen` (texte entier, `languageId`, version), `didChange` incrémental si le serveur l'annonce, sinon
    texte entier ; `didSave` (avec le texte si demandé), `didClose` ; versions strictement croissantes par fichier
    (écart → texte entier renvoyé) ; une requête de fonction dont la `version` n'est plus la dernière →
    `lsp_stale_version` ;
  - fichiers changés sur disque par un agent : événements du veilleur filtrés par les motifs enregistrés →
    `workspace/didChangeWatchedFiles` (regroupés par 200 ms) ; un fichier ouvert dans l'éditeur et rechargé par J9 →
    `didChange` ;
  - `editor/lsp/mod.rs` : branche l'éditeur : `LspSync` à l'ouverture, à chaque modification (regroupées par 50 ms),
    à l'enregistrement et à la fermeture.
- [ ] **Step 1 : tests rouges** : `position_utf16_emoji` (`a😀b`, CJK, `é` décomposé) ; `position_crlf` ;
  `sync_incremental_vs_full` (faux serveur qui annonce l'un puis l'autre) ; `sync_version_gap_full_text` ;
  `stale_version_refused` ; `watched_files_forwarded` (agent écrit un fichier → notification reçue par le faux
  serveur) ; `editor_sends_sync` (fenêtre headless).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 position_ sync_ stale_version watched_files editor_sends_sync` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « LSP : synchronisation des tampons et des fichiers ».

### Task 5 : diagnostics et panneau Problèmes

**Files :** Create `crates/nyris-daemon/src/lsp/diagnostics.rs`, `crates/nyris-app/src/editor/lsp/diagnostics.rs`,
`crates/nyris-app/src/problems.rs` ; Modify `crates/nyris-app/src/{status_bar.rs,commands.rs,keymap/defaults.rs}`,
gouttière de l'éditeur (J9b) ; Test : `#[cfg(test)]`, `tests/lsp.rs`, fenêtres headless.

**Interfaces :**
- Consumes : `textDocument/publishDiagnostics` (et diagnostics tirés si le serveur ne publie pas).
- Produces :
  - `diagnostics.rs` (démon) : magasin par (espace, fichier), 1 000 par fichier et 10 000 par espace au plus
    (`truncated`) ; `LspDiagnostics` ; `LspDiagnosticsChanged` ;
  - éditeur : soulignés ondulés par sévérité, marques de gouttière, infobulle du message, « Problème suivant » (`F8`) et
    « précédent » (`⇧F8`) ;
  - `problems.rs` : panneau par espace, groupé par fichier, trié par sévérité ; Entrée ouvre l'emplacement ; filtre par
    sévérité ; nombre d'erreurs et d'avertissements dans la barre d'état (clic → panneau) ; rôles et positions annoncés.
- [ ] **Step 1 : tests rouges** : `diagnostics_capped` (50 000 → 1 000 par fichier, `truncated`) ;
  `diagnostics_replace_per_file` ; `problems_panel_groups_keyboard` ; `status_bar_counts` ; `next_problem_f8`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 diagnostics_ problems_panel status_bar_counts next_problem` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy.
- [ ] **Step 5 :** commit « LSP : diagnostics et panneau Problèmes ».

### Task 6 : survol et aide de signature

**Files :** Create `crates/nyris-daemon/src/lsp/features.rs`, `crates/nyris-app/src/editor/lsp/{hover.rs,
signature.rs}` ; Test : `#[cfg(test)]`, fenêtres headless.

**Interfaces :**
- Consumes : rendu Markdown de J7 et J9d.
- Produces :
  - `features.rs` : `hover` et `signature_help` (conversion des positions, `MarkupContent` et `MarkedString` ramenés à
    du Markdown) ;
  - `hover.rs` : survol après 500 ms immobile (ou `⌘K ⌘I` au clavier), fenêtre flottante Markdown, fermée à Échap ou au
    mouvement ;
  - `signature.rs` : ouverte après les caractères de déclenchement du serveur (`(`, `,`), paramètre actif mis en
    avant ; `⌥↑`/`⌥↓` changent de signature.
- [ ] **Step 1 : tests rouges** : `hover_markup_kinds` ; `hover_delay_and_escape` ; `signature_active_param` ;
  `hover_keyboard_shortcut`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 hover_ signature_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy.
- [ ] **Step 5 :** commit « LSP : survol et aide de signature ».

### Task 7 : complétion

**Files :** Create `crates/nyris-app/src/editor/lsp/{completion.rs,snippet.rs}` ; Modify `crates/nyris-daemon/src/
lsp/features.rs` ; Test : `#[cfg(test)]`, fenêtres headless.

**Interfaces :**
- Consumes : `LspCompletion` (T1) ; filtre flou de `nyris-runtime/src/fuzzy.rs` (J7d).
- Produces :
  - démon : `completion` (liste `isIncomplete` gardée) et `completionItem/resolve` à la demande (`resolve`) ;
  - `snippet.rs` (pur) : `pub fn parse(s: &str) -> Snippet` (`$1`, `${2:texte}`, `${3|a,b|}` réduit au premier choix,
    `$0`, `\$` échappé, variables inconnues laissées vides) ; insertion avec arrêts de tabulation (Tab, ⇧Tab, Échap) ;
  - `completion.rs` : liste sous le curseur, documentation à côté (résolue à la sélection), filtre flou local pendant la
    frappe ; budget : affichée si elle arrive dans les 300 ms de la frappe, sinon à son arrivée **si** la version du
    tampon n'a pas changé ; `extra` (imports ajoutés) appliqués avec l'insertion, en une seule annulation.
- [ ] **Step 1 : tests rouges** : `snippet_parse_cases` ; `snippet_tabstops` ; `completion_stale_dropped` (réponse
  d'une version dépassée jetée) ; `completion_typing_not_blocked` (faux serveur lent de 2 s : la frappe continue, la
  liste vient après) ; `completion_extra_edits_single_undo` ; `completion_doc_resolved_on_select`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 snippet_ completion_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy.
- [ ] **Step 5 :** commit « LSP : complétion et extraits ».

### Task 8 : définition, références, renommer, formater, actions de code, symboles dans ⌘K

**Files :** Create `crates/nyris-app/src/editor/lsp/{navigation.rs,rename.rs,code_actions.rs}` ; Modify
`crates/nyris-daemon/src/lsp/{features.rs,server_requests.rs}`, `crates/nyris-app/src/palette/` (sources `@` et `#`),
`crates/nyris-app/src/{commands.rs,keymap/defaults.rs}`, réglage « Formater à l'enregistrement » ; Test :
`#[cfg(test)]`, `tests/lsp.rs`, fenêtres headless.

**Interfaces :**
- Consumes : liste de références de J9c ; aperçu par fichier de « Remplacer partout » (J14m) ; écriture des fichiers
  de J9 (tampons ouverts d'abord).
- Produces :
  - démon : `goto` (définition, implémentation, type, références), `rename` (`prepareRename` si annoncé ; aperçu
    `WorkspaceEdit` rendu, rien écrit), `format` (document ou plage), `code_actions` (liste gardée par fichier),
    `code_action_resolve` (`codeAction/resolve` puis `workspace/executeCommand` si l'action en porte une) ;
    `workspace/applyEdit` du serveur accepté **seulement pendant** un `code_action_resolve` de l'humain, et seulement
    pour des fichiers de l'espace ; relayé par `LspApplyEdit`, réponse `applied` selon la réponse de l'app (10 s) ;
    sinon `applied: false` ; `symbols` (`textDocument/documentSymbol` aplati, `workspace/symbol`) ;
  - `navigation.rs` : `F12` / `⌘clic` définition, `⌘F12` implémentation, `⇧F12` références dans la liste de J9c ;
  - `rename.rs` : `F2` : champ en place, puis aperçu par fichier (cases à cocher) comme « Remplacer partout » ;
    application en une annulation par fichier ;
  - formater : `⇧⌥F` (document), sélection, et à l'enregistrement si réglé ;
  - `code_actions.rs` : ampoule dans la gouttière sur une ligne qui a des actions ; raccourcis de la section Écart ;
    liste au clavier ;
  - ⌘K : `@` symboles du document, `#` symboles de l'espace.
- [ ] **Step 1 : tests rouges** : `goto_definition_opens` ; `references_list` ; `rename_preview_no_write` (rien sur
  disque avant « Appliquer ») ; `rename_apply_per_file_undo` ; `format_on_save` ; `code_action_resolve_applies` ;
  `apply_edit_only_during_action` ; `apply_edit_outside_workspace_refused` ; `palette_symbol_sources` ;
  `code_action_shortcuts_per_os` (pas de `Ctrl+.` sous Linux, aucun `Ctrl+Alt`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 goto_ references_ rename_ format_on_save code_action apply_edit palette_symbol` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy ; clippy Windows du démon.
- [ ] **Step 5 :** commit « LSP : navigation, renommage, formatage, actions de code, symboles ».

### Task 9 : CLI `lsp`, bout en bout, grille UX de J14h, `features.md`

**Files :** Create `crates/nyris-cli/src/lsp.rs`, `crates/nyris-cli/tests/lsp.rs`, `crates/nyris-cli/guides/
nyris-cli/lsp.md` ; Modify `crates/nyris-cli/src/main.rs`, `crates/nyris-daemon/tests/lsp.rs`, `docs/ux-pass.md`,
`docs/features.md` ; Test : CLI, `tests/lsp.rs`.

**Interfaces :**
- Consumes : `LspDiagnostics`, `LspGoto` ; `Registry::ensure` (ouverture côté démon d'un fichier pris sur disque quand
  aucun tampon ne l'a).
- Produces :
  - `nyris lsp diagnostics <fichier>` (lecture ; ouvre le fichier côté démon si besoin, attend la première publication
    5 s au plus) ; `nyris lsp definition <fichier>:<ligne>:<col>` (lignes et colonnes à partir de 1, colonnes en
    caractères) ; texte et JSON ; dépôt non approuvé → `lsp_untrusted` (sortie 1) avec « Approuvez ce dépôt dans
    l'app » ;
  - essais réels facultatifs en CI : `rust-analyzer` et `typescript-language-server` installés dans le job, sur un petit
    projet d'exemple, `#[ignore]` en local.
- [ ] **Step 1 : tests** : `lsp_roundtrip` (faux serveur : ouverture, changement, diagnostics, complétion,
  définition ; serveur qui meurt 4 fois → arrêté et signalé) ; CLI `lsp_diagnostics_json`, `lsp_definition_text`,
  `lsp_cli_untrusted` ; `lsp_memory_flag` (enfant de plus de 4 Gio simulé → signalé par J14t) ;
  `capability_gates_lsp`.
- [ ] **Step 2 :** grille de J14h sur la bannière, le panneau Problèmes, le survol, la complétion, l'aperçu de
  renommage, la page Serveurs de langage ; une ligne par écran dans `docs/ux-pass.md`.
- [ ] **Step 3 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (suite complète, une fois) ; clippy du workspace
  ; clippy Windows du démon.
- [ ] **Step 4 :** `docs/features.md` : la case LSP reportée par J9 (§8.2, « LSP → J14x ») cochée avec « serveurs de
  l'utilisateur, dépôt approuvé » ; publication RC.
- [ ] **Step 5 :** commit « LSP : CLI, bout en bout, features.md ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Chaînes de J14x dans les neuf autres langues | J14y |
| Page « Serveurs de langage » de la documentation (installation par langage, confiance du dépôt) | J14w |

## Self-review

- **Couverture** : §5.34 point par point → client et cycle de vie, hôte distant (T2), confiance (T2, T3), commandes
  et catalogue, rien d'installé (T3), synchronisation et veilleur (T4), diagnostics et Problèmes (T5), survol et
  signature (T6), complétion et budget de 300 ms (T7), définition, références, renommer, formater, actions de code,
  symboles (T8), CLI des agents (T9), 4 Gio signalés (T9 avec J14t). §6 `lsp_trust`, `lsp_roundtrip` : T2, T9.
- **Raccourcis** : `⌘.` et `⌥↩` (macOS), `Ctrl+.` et `Alt+Entrée` (Windows), `Alt+Entrée` (Linux) : testés (T8).
- **Types** : `LspAt`, `LspWorkspaceEdit` (T1 → T6–T8) ; `Registry::ensure` (T2 → T3, T9) ; `position::{to_lsp,
  from_lsp}` (T4 → T5–T8).
- **Numéros** : 13 requêtes sur 14, 8 réponses, 3 événements : dans le bloc.
