# J14l1 — Serveurs de langage : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** plan de parité (spec §10.1, découpage de R33 au §14). Part de J14a fusionné (et de J9b, J9c fusionnés :
éditeur, onglets, recherche) ; tourne en parallèle de J14l2 et J14l3 (fichiers disjoints, règle ci-dessous). Numéros :
table de `2026-12-28-j14a-socle.md` lue avec la spec §14.1 : `Request` 405 `lsp_op`, `Event` 68 `lsp_diagnostics`,
`ExtrasResult` 1–3, capacité `lsp.v1`.

**Portées (réconciliation du 2026-12-28, spec §15.1).** Chaque tâche de ce plan qui ajoute une requête (ou une variante
d'une requête existante) ajoute au même commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc
`// J14L1`), selon la table du §15.1 de la spec, avec sa ligne de `scope_rule_exhaustive`.

**Goal :** « diagnostics, survol, complétion et navigation dans l'éditeur de J9, par des serveurs de langage que le
démon détecte, lance et arrête, jamais dans un dépôt non approuvé » (spec §5.18, J9 décision 5).

**Architecture :**
- **Protocole** : section `// J14l (lsp.v1, git.rebase.v1)` d'`extras.proto` (sous-section `// J14l1`) ; `Request` 405,
  `Event` 68 ; variantes 1–3 d'`ExtrasResult` ; `CAP_LSP = "lsp.v1"`.
- **Démon** : module neuf `crates/nyris-daemon/src/lsp/{mod.rs,rpc.rs,server.rs,registry.rs,docs.rs,detect.rs,
  convert.rs}` (cadre JSON-RPC à en-têtes `Content-Length`, un serveur par (espace, langage), documents ouverts,
  détection dans le `PATH` de l'environnement de connexion de J2) ; bras de `server.rs`.
- **App** : module neuf `crates/nyris-app/src/editor/lsp/{mod.rs,sync.rs,diagnostics.rs,hover.rs,complete.rs,
  navigate.rs,problems.rs}` greffé sur l'`EditorView` de J9b (`crates/nyris-app/src/editor/`).
- **CLI** : aucune.

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0`, gpui-kit `1.0.0` (`EditorState` de gpui-base : `apply_lsp_edits`, déjà
utilisé par J9b ; marques de diagnostic du `highlighter`), `lsp-types = "0.97.0"` (au lock, entrée directe du démon,
même version), tokio 1.54 (`process`, `io`), `serde_json`. Aucun crate neuf.

**Spec :** §2 objectif 12 ; §5.18 « Serveurs de langage » ; §14 R18 (synchronisation incrémentale) ; §5.24 lignes 405 et
Event 68 ; §6 (survol et complétion < 150 ms après la réponse ; diagnostics < 5 ms pour 1 000) ; §7 ; §11.2 (J9 §8,
décision 5) ; §14.1. Plans relus : `2026-12-24-j9b-editeur.md` (tampon unique par fichier, `reload_edits`,
`apply_lsp_edits` et le curseur), `2026-12-24-j9a-socle-fichiers.md` (`FileRef`, `FileBase`, garde des chemins).

**Sources :** aucune valeur d'Orca reprise (Orca n'a pas de LSP, J9 décision 5). Le protocole LSP est une spécification
publique (Microsoft, MIT) ; `lsp-types` (MIT) pour ses types. Aucun code GPL lu (ni `lsp`, `language`, `project` de
Zed).

**Écarts du plan avec la spec (faits du code) :**
1. Le tampon vit dans l'app (J9b : `Buffer`, une entité par fichier réel) : c'est **l'app** qui numérote les versions
   (`version` +1 à chaque modification du tampon) et envoie `Change` ; le démon refuse une version qui recule
   (`lsp_stale_version`) et rejoue un `Open` complet après un refus (R18).
2. `Open` et `Close` ne sont dans la spec qu'au tableau du §5.24 : ce plan les définit (tâche 1).

**Règle de fusion avec J14l2 et J14l3 :** J14l1 n'écrit dans `crates/nyris-app/src/editor/mod.rs` que l'appel
`lsp::attach(&mut self, cx)` et la méthode `on_buffer_changed` déjà prévue par J9b ; J14l2 (Vim, minimap, Markdown) et
J14l3 (remplacer, rebase) n'y touchent pas ces lignes. Dans `extras.proto`, chacun écrit sous sa sous-section
`// J14l1`, `// J14l2`, `// J14l3`.

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → (5 ∥ 6) → 7 → 8**.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{extras,daemon}.proto`, `nyris-protocol`, `client.rs`, `server.rs` |
| 2 | démon | 2, 3, 4 | `nyris-daemon/{Cargo.toml,src/lsp/*}` |
| 3 | app | 5 | `nyris-app/src/editor/lsp/{sync,diagnostics,problems}.rs` |
| 3 | app | 6 | `nyris-app/src/editor/lsp/{hover,complete,navigate}.rs` |
| 4 | app | 7 | page Éditeur (J9d), `register_block` |
| 5 | seule | 8 | accessibilité, bout en bout, `features.md` |

## Global Constraints

- « client LSP dans le démon (les serveurs sont des enfants durables du démon), JSON-RPC à en-têtes `Content-Length`
  sur stdio, types de `lsp-types` 0.97 ; un serveur par (espace, langage), démarré à l'ouverture du premier fichier du
  langage, arrêté 10 min après le dernier, redémarré 3 fois par 5 min au plus puis « Serveur de langage arrêté —
  Relancer » ».
- « Serveurs **détectés** dans le `PATH` de l'environnement de connexion (J2), jamais téléchargés : `rust-analyzer`,
  `typescript-language-server`, `pyright-langserver`, `gopls`, `clangd`, `sourcekit-lsp`, `lua-language-server`,
  `yaml-language-server`, `vscode-json-language-server` ; réglage `editor.lsp.<langage>.command` pour un autre ».
- « dans un dépôt non approuvé (J5), aucun serveur (un serveur exécute du code du dépôt) » ; la commande d'un réglage
  est découpée en arguments, jamais passée à un shell.
- R18 : « `LspOp` gagne `Change { file, version, edits[] }` (synchronisation incrémentale ; l'app numérote les versions,
  le démon refuse une version qui recule) ».
- Interface : « soulignés (couleurs d'erreur et d'avertissement des jetons, **jamais l'ambre**), survol, liste de
  complétion, F12, ⇧F12, F2, panneau Problèmes par espace » ; tailles par `zoom::scaled` ; textes français.
- Un serveur ne reçoit que des chemins sous la racine de l'espace (garde de J9a) ; un `textDocument/publishDiagnostics`
  sur un fichier hors racine est ignoré ; `workspace/applyEdit` du serveur est **refusé** (Nyris n'applique que les
  modifications demandées par l'humain : renommer, formater, actions explicites).
- Budgets (§6) ; portes de J14a ; porte Windows (tâches 1–4) ; tests du démon contre un **faux serveur de langage**
  (binaire de test `fake-lsp` ajouté à `nyris-fake-forge`, scénarisé par un fichier JSON), jamais un vrai.

## Review Focus

1. **Aucun serveur ne démarre dans un dépôt non approuvé**, ni par un réglage `editor.lsp.*.command`. → tâche 3
   (`lsp_never_starts_untrusted`).
2. **Les diagnostics suivent le tampon, pas le disque** : une modification non enregistrée change les diagnostics ; une
   version qui recule est refusée puis réouverte. → tâche 4 (`change_is_incremental`, `stale_version_reopens`).
3. **Un serveur qui plante ne fait pas planter le démon** et s'arrête après trois relances en 5 min. → tâche 3
   (`crash_loop_stops_after_three`).
4. **`workspace/applyEdit` d'un serveur n'écrit jamais rien.** → tâche 2 (`apply_edit_from_server_refused`).
5. **Les soulignés ne sont jamais ambre.** → tâche 5 (`diagnostic_colors_never_amber`).

---

### Task 1 : contrat `lsp.v1`

**Files :** Modify `proto/nyris/v1/{extras.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de ces fichiers.

**Interfaces :**
- Consumes : `FileRef` (J9a, `files.proto`, importé par `extras.proto`), sous-section `// J14l1` (J14a).
- Produces (`extras.proto`) :
  - `LspOp { oneof op { LspOpen open = 1; LspChange change = 2; LspClose close = 3; LspHover hover = 4; LspComplete
    complete = 5; LspDefinition definition = 6; LspReferences references = 7; LspRename rename = 8; LspFormat format = 9;
    LspRestart restart = 10; LspStatus status = 11; } }` ;
  - `LspOpen { FileRef ref = 1; string language = 2; uint64 version = 3; string text = 4; }` ; `LspTextEdit { uint32
    start_line = 1; uint32 start_char = 2; uint32 end_line = 3; uint32 end_char = 4; string text = 5; }` (positions en
    unités UTF-16 du protocole LSP, converties par l'app) ; `LspChange { FileRef ref = 1; uint64 version = 2; repeated
    LspTextEdit edits = 3; }` ; `LspClose { FileRef ref = 1; }` ; `LspPos { FileRef ref = 1; uint64 version = 2; uint32
    line = 3; uint32 character = 4; }` ; `LspHover { LspPos at = 1; }` ; `LspComplete { LspPos at = 1; string trigger =
    2; }` ; `LspDefinition { LspPos at = 1; }` ; `LspReferences { LspPos at = 1; bool include_declaration = 2; }` ;
    `LspRename { LspPos at = 1; string new_name = 2; }` ; `LspFormat { FileRef ref = 1; uint64 version = 2; }` ;
    `LspRestart { string workspace_id = 1; string language = 2; }` ; `LspStatus { string workspace_id = 1; }` ;
  - résultats (variantes 1–3 d'`ExtrasResult`) : `LspResult lsp = 1` (`LspResult { oneof r { LspHoverText hover = 1;
    LspCompletions completions = 2; LspLocations locations = 3; LspWorkspaceEdit edit = 4; LspServers servers = 5; } }`),
    2 et 3 réservées à J14l1 ; `LspHoverText { string markdown = 1; }` ; `LspCompletion { string label = 1; string
    detail = 2; string kind = 3; LspTextEdit edit = 4; }` ; `LspCompletions { repeated LspCompletion items = 1; bool
    incomplete = 2; }` ; `LspLocation { FileRef ref = 1; uint32 line = 2; uint32 character = 3; uint32 end_line = 4;
    uint32 end_character = 5; }` ; `LspLocations { repeated LspLocation items = 1; }` ; `LspFileEdits { FileRef ref = 1;
    uint64 version = 2; repeated LspTextEdit edits = 3; }` ; `LspWorkspaceEdit { repeated LspFileEdits files = 1; }` ;
    `LspServer { string language = 1; string command = 2; string state = 3; /* starting | ready | stopped | crashed |
    absent | untrusted */ uint32 restarts = 4; string message = 5; }` ; `LspServers { repeated LspServer items = 1; }` ;
  - `LspDiagnostic { uint32 line = 1; uint32 character = 2; uint32 end_line = 3; uint32 end_character = 4; string
    severity = 5; string message = 6; string source = 7; string code = 8; }` ; `LspDiagnostics { FileRef ref = 1;
    repeated LspDiagnostic items = 2; uint64 version = 3; }` ;
  - `daemon.proto` : `Request` 405 `lsp_op`, `Event` 68 `lsp_diagnostics` ; commentaire `lsp.v1` de `HelloAck` ;
  - `client.rs` : `lsp_op(&self, op: v1::lsp_op::Op) -> Result<Option<v1::LspResult>, ClientError>` (`require(CAP_LSP)`) ;
    `Desktop` annonce `lsp.v1` ;
  - `server.rs` : bras 405 → `unsupported` jusqu'à la tâche 2 ; `LspDiagnostics` poussé aux seules connexions `lsp.v1`.
- [ ] **Step 0 :** `grep -nE "= 405;|= 68;" proto/nyris/v1/daemon.proto` et variantes 1–3 d'`ExtrasResult` libres
  (sinon table de J14a).
- [ ] **Step 1 : tests rouges** : `lsp_messages_roundtrip` (`LspChange` à deux modifications ; `LspResult` en complétion) ;
  `lsp_methods_need_cap` ; `diagnostics_only_to_lsp_clients` ; `hello_ack_announces_lsp`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p
  nyris-daemon -- --test-threads=3 lsp_ diagnostics_only hello_ack_announces_lsp` → FAIL.
- [ ] **Step 3–4 :** écrire ; → PASS ; portes ; porte Windows. **Step 5 :** commit « protocole : lsp.v1 ».

### Task 2 : cadre JSON-RPC et faux serveur

**Files :** Create `crates/nyris-daemon/src/lsp/{mod.rs,rpc.rs,convert.rs}`, `crates/nyris-fake-forge/src/bin/
fake_lsp.rs` (jamais livré) ; Modify `crates/nyris-daemon/Cargo.toml` (`lsp-types = "0.97.0"`) ; Test : `#[cfg(test)]`.

**Interfaces :**
- Produces :
  - `rpc.rs` : `pub struct Framed<R, W>` ; `read_message(&mut self) -> Result<Value, RpcError>` (en-tête
    `Content-Length` obligatoire, 32 Mio au plus par message, `Content-Type` ignoré) ; `write_message(&mut self, &Value)`
    ; `pub struct Peer` (requêtes en vol par id, délai 10 s par requête → `lsp_timeout`, notifications entrantes dans un
    canal) ;
  - réponses aux requêtes du serveur : `workspace/configuration` → `[]` ; `window/workDoneProgress/create` → `null` ;
    `client/registerCapability` → `null` ; **`workspace/applyEdit` → `{ applied: false, failureReason: "refusé par
    Nyris" }`** ; toute autre → erreur `-32601` ;
  - `convert.rs` : `fn to_lsp_pos(text, line, char_utf32) -> Position` et l'inverse (l'app parle en caractères, LSP en
    UTF-16 : conversion par ligne, testée hors BMP).
- [ ] **Step 1 : tests rouges** : `rpc_reads_content_length_frames` (deux messages dans un seul tampon, un coupé en deux
  lectures) ; `rpc_refuses_missing_length` ; `rpc_caps_32mib` ; `rpc_timeout_10s` (horloge suspendue) ;
  `apply_edit_from_server_refused` ; `utf16_positions_outside_bmp` (« 😀a » : `a` à la colonne UTF-16 2).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 rpc_ apply_edit_from_server
  utf16_positions` → FAIL.
- [ ] **Step 3–4 :** implémenter ; → PASS ; portes. **Step 5 :** commit « démon : cadre JSON-RPC des serveurs de
  langage ».

### Task 3 : registre des serveurs, détection, cycle de vie, confiance

**Files :** Create `crates/nyris-daemon/src/lsp/{server.rs,registry.rs,detect.rs}` ; Test : `#[cfg(test)]`,
`crates/nyris-daemon/tests/lsp.rs` (neuf, faux serveur).

**Interfaces :**
- Consumes : `Peer` (T2), environnement de connexion (`terminals/login_env.rs`), confiance du dépôt (`Checkout.git_trust`
  de J5a), réglages `editor.lsp.<langage>.command` et `editor.lsp.enabled` (registre de J14a).
- Produces :
  - `detect::DEFAULTS: &[(&str /* langage */, &str /* exécutable */, &[&str] /* arguments */)]` (liste de la spec ;
    `typescript-language-server --stdio`, `pyright-langserver --stdio`, `vscode-json-language-server --stdio`,
    `yaml-language-server --stdio`, autres sans argument) ; `detect::find(lang, login_path) -> Option<PathBuf>` ;
  - `registry::Registry` : clé (espace, langage) ; `ensure(ws, lang) -> Result<Arc<Server>, LspError>` ; arrêt 10 min
    après la fermeture du dernier document (`shutdown` puis `exit`, 5 s, puis kill de l'arbre) ; relances : 3 par fenêtre
    glissante de 5 min, puis état `crashed` et `LspServers` le dit ;
  - `server.rs` : `initialize` (racine = racine de l'espace, `rootUri` et un seul `workspaceFolders` ; capacités client
    minimales : synchronisation incrémentale, survol en Markdown, complétion sans snippets, définition, références,
    renommage, formatage, diagnostics poussés) ; enfant lancé sans shell, `cwd` = racine, environnement de connexion
    **sans** les variables du coffre ;
  - dépôt non approuvé → `LspServer.state = "untrusted"`, aucun processus ; réglage `command` non approuvé de même.
- [ ] **Step 1 : tests rouges** : `lsp_never_starts_untrusted` (dépôt temporaire non approuvé, réglage `command` posé →
  aucun processus lancé, état `untrusted`) ; `one_server_per_workspace_and_language` ; `server_stops_10min_after_last_close`
  ; `crash_loop_stops_after_three` ; `absent_server_reported` ; `command_setting_split_without_shell` (`"a; rm -rf /"`
  → un seul argv `["a;", "rm", …]` lancé tel quel, échoue, rien d'autre) ; `vault_env_not_passed`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-fake-forge && NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test
  -j 3 -p nyris-daemon --test lsp -- --test-threads=3` → FAIL.
- [ ] **Step 3–4 :** implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « démon : serveurs de langage,
  cycle de vie ».

### Task 4 : documents, synchronisation incrémentale, requêtes, diagnostics

**Files :** Create `crates/nyris-daemon/src/lsp/docs.rs` ; Modify `lsp/mod.rs`, `server.rs` ; Test : `tests/lsp.rs`.

**Interfaces :**
- Produces : `Docs` (par serveur : `FileRef` → version) ; `Open` → `textDocument/didOpen` ; `Change` →
  `textDocument/didChange` incrémental si le serveur l'annonce (`TextDocumentSyncKind::INCREMENTAL`), sinon le démon
  garde le texte et envoie le document entier ; version ≤ la connue → `lsp_stale_version` (l'app renvoie `Open`) ;
  `Close` → `didClose` ; `Hover`, `Complete`, `Definition`, `References`, `Rename` (rend un `LspWorkspaceEdit`, **jamais
  appliqué par le démon**), `Format` (rend des modifications) ; `publishDiagnostics` → `LspDiagnostics` (Event 68),
  1 000 au plus par fichier, rebond 100 ms ; emplacements hors racine filtrés.
- [ ] **Step 1 : tests rouges** : `change_is_incremental` (le faux serveur reçoit exactement les modifications) ;
  `full_sync_fallback` ; `stale_version_reopens` ; `rename_returns_edit_not_applied` (aucun fichier changé sur le
  disque) ; `diagnostics_pushed_with_version` ; `diagnostics_outside_root_dropped` ; `diagnostics_capped_1000`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « démon :
  synchronisation et requêtes LSP ».

### Task 5 : app — synchronisation, soulignés, panneau Problèmes

**Files :** Create `crates/nyris-app/src/editor/lsp/{mod.rs,sync.rs,diagnostics.rs,problems.rs}` ; Modify
`crates/nyris-app/src/editor/mod.rs` (une ligne `lsp::attach`) ; Test : `#[cfg(test)]` (faux démon).

**Interfaces :**
- Consumes : `Buffer` de J9b (texte, modifications), `client.lsp_op`, `LspDiagnostics`.
- Produces : `attach` : `Open` à la première feuille du fichier, `Change` (modifications cumulées 50 ms, `version` +1),
  `Close` à la fermeture du dernier onglet du fichier ; conversion caractères ↔ UTF-16 par la même fonction que le démon
  (`nyris-runtime`, déplacée si besoin) ; soulignés ondulés par sévérité (jetons `error`, `warning`, `info` ; jamais
  l'ambre) ; marques dans la marge ; panneau « Problèmes » de l'espace (liste triée par fichier, Entrée ouvre à la
  position) ; élément de barre d'état « 2 ⨯ 5 ⚠ » ; un démon sans `lsp.v1` → rien.
- [ ] **Step 1 : tests rouges** : `edits_batched_50ms_versions_increase` ; `close_last_tab_sends_close` ;
  `diagnostic_colors_never_amber` ; `problems_panel_enter_opens_position` ; `no_lsp_cap_no_traffic`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 edits_batched close_last_tab
  diagnostic_colors problems_panel no_lsp_cap` → FAIL.
- [ ] **Step 3–4 :** implémenter ; → PASS ; portes. **Step 5 :** commit « éditeur : diagnostics des serveurs de
  langage ».

### Task 6 : app — survol, complétion, définition, références, renommage, formatage

**Files :** Create `crates/nyris-app/src/editor/lsp/{hover.rs,complete.rs,navigate.rs}` ; Modify `keymap/defaults.rs`,
`commands.rs` ; Test : `#[cfg(test)]`.

**Interfaces :** survol après 500 ms d'arrêt de la souris ou ⌘K ⌘I (Markdown rendu par le `TextView` de J9d,
lecture seule) ; complétion à la frappe d'un caractère déclencheur ou ⌃Espace (liste de gpui-kit, Entrée ou Tab
applique l'`edit` par `apply_lsp_edits`) ; F12 définition (un résultat : ouvre ; plusieurs : liste) ; ⇧F12 références
(liste dans le panneau) ; F2 renommer (champ, aperçu des fichiers touchés, puis application **par l'app**, fichier par
fichier, par la garde d'écriture de J9a : un fichier dont la base a changé est sauté et listé) ; « Formater le document »
de J9b passe par `LspFormat` si un serveur prêt l'offre, sinon par le formateur de J9b ; raccourcis sous Linux et
Windows en formes `ctrl-` de VS Code (règle de J9b) ; décomptes de palette mis à jour.
- [ ] **Step 1 : tests rouges** : `hover_after_500ms` ; `completion_applies_edit_keeps_undo` ; `f12_single_opens` ;
  `rename_preview_then_apply_skips_changed_file` ; `format_prefers_lsp_when_ready` ; `lsp_commands_registered`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « éditeur : survol, complétion,
  navigation ».

### Task 7 : réglages Éditeur > Serveurs de langage

**Files :** Modify la page Éditeur (J9d) par `register_block(Page::Editor, …)` (J14a) ; registre partagé
(`nyris_runtime::settings_registry`, J14a) ; Test : `#[cfg(test)]`.

**Interfaces :** clés `editor.lsp.enabled` (vrai), `editor.lsp.<langage>.command` (chaîne), `editor.lsp.<langage>.enabled`
; bloc qui liste les serveurs de l'espace actif (`LspStatus`) : état, commande, « Relancer » (`LspRestart`), « Non
détecté : installez `gopls` » ; « Dépôt non approuvé : aucun serveur ».
- [ ] **Step 1 : tests rouges** : `lsp_block_lists_states`, `restart_button_sends_restart`, `untrusted_explained`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « Réglages : serveurs de langage ».

### Task 8 : accessibilité, bout en bout, `features.md` (seule)

- [ ] **Step 1 :** accessibilité (spec §7) : soulignés exposés comme annotations (« erreur : … ») au lecteur d'écran à la
  position du curseur ; liste de complétion annoncée (élément et position) ; panneau Problèmes en liste.
- [ ] **Step 2 :** bout en bout (vrai démon, faux serveur) : ouvrir un fichier, taper, recevoir des diagnostics, F12,
  renommer ; budgets mesurés une fois (diagnostics de 1 000 entrées appliqués en < 5 ms), notés dans le commit.
- [ ] **Step 3 :** `docs/features.md` : report J9 « serveurs de langage » annoté « fait (J14l1) » ; notices : rien de
  repris.
- [ ] **Step 4 :** portes complètes ; porte Windows. **Step 5 :** commit « J14l1 : bout en bout et features.md ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Serveurs de langage sur un hôte distant (le démon de l'hôte) | relève de J11 ; J14k3 le rattache |
| Correcteur dans les commentaires et chaînes du code (désactivé par défaut) | J14i |

## Self-review

- **Couverture** : §5.18 LSP → 2 (cadre), 3 (détection, cycle, confiance), 4 (requêtes, diagnostics), 5, 6 (interface), 7
  (réglages) ; R18 `Change` → 1, 4, 5 ; §6 → 8 ; §7 → 8 ; numéros 405, 68, `ExtrasResult` 1–3 → 1.
- **Types** : `LspTextEdit` (T1) partagé par complétion, renommage, formatage ; positions UTF-16 converties par une seule
  fonction (T2) ; `LspWorkspaceEdit` appliqué par l'app seule (T6).
- **Proportion** : signatures, valeurs, assertions ; aucun corps.
