# J12c — Agents dans le navigateur : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j12*.md` et la spec
> `2026-12-28-j12-navigateur-emulateur-computer-use-design.md` (lettres décalées à partir de J12e). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12c (12 tâches) part de J12a fusionné, **en parallèle de J12b** (un agent lourd chacun). Table des
numéros, règles du coordinateur 0 à 5 et portées : `2026-12-24-j12a-moteur-profils.md`.

**Goal :** un agent lit, pilote et teste une page par `nyris browser <verbe>` (instantané à références, vraies
entrées, lectures, captures, outils de test), sous la règle du profil, jamais sur une page privilégiée, sans jamais
atteindre le presse-papiers du système, et l'humain voit qui pilote.

**Architecture :**
- **Protocole** : section `// J12c` de `browser.proto` ; capacité `browser.agent.v1` (`CAP_BROWSER_AGENT`). Une seule
  requête porte tous les verbes (`BrowserAgentCommand { verb, args, expect_url }` → `BrowserAgentResult`) : pas de
  CDP brut, verbes en liste fermée côté démon.
- **Démon** : `crates/nyris-daemon/src/browser/agent/{mod.rs,refs.rs,snapshot.rs,act.rs,read.rs,nav.rs,capture.rs,
  devtools.rs,secrets.rs,consent.rs,presence.rs,exec.rs}`, `crates/nyris-daemon/src/browser/input.rs` (partagé avec
  J12b T4, voir « Écart »), `crates/nyris-daemon/src/browser/log.rs` (`browser_agent_log`).
- **CLI** : `crates/nyris-cli/src/browser.rs` (J12a) gagne les verbes ; guide `crates/nyris-cli/guides/nyris-cli/
  browser.md`.
- **App** (tâche 10 seulement, après la fusion de J12b ; sinon le badge seul dans la liste des onglets) :
  `crates/nyris-app/src/browser/leaf.rs` (curseur, badge).

**Tech Stack :** Rust, `serde_json`, `shlex` 2.0.1 (déjà au lock, devient direct pour le démon : découpage de `exec`).
Aucun crate neuf.

**Spec :** §5.4 (presse-papiers, téléversements, téléchargements), §5.7 en entier, §5.21, §5.22, §5.27 (`snapshot`
≤ 400 ms) ; §6 (`browser_privileged_target_refused`, `browser_password_hidden`, `browser_clipboard_isolated`,
`browser_profile_ask`, `browser_too_large` partie `pdf`, CLI) ; §7 « J12c » ; §8 l. 489, 490, 491, 709 (authentificateur
virtuel), 713 (`extension`), 715.

**Sources (MIT) :** Orca `aa011193`, clone local : `src/cli/browser/` et `src/cli/specs/browser*.ts` (verbes, options,
`--expect-url`), `src/main/browser/cdp/snapshots/{snapshot-engine.ts,snapshot-ax-tree-walk.ts,password-ax-mask.ts}`
(références `@eN`, masque des mots de passe), `src/main/browser/cdp/transport/cdp-agent-storage-wipe-guard.ts`. En-tête
de chaque fichier qui reprend une forme ; notices en tâche 12.

**Écart avec la spec §7 :** aucun. Précisions :
- `browser/input.rs` du démon est partagé avec J12b T4 : mêmes signatures dans les deux plans (`strip_clipboard_commands`,
  `is_paste_chord`, `dispatch_key(cdp, session, key, paste_text)`, `dispatch_mouse`, `dispatch_wheel`) ; le premier
  fusionné le crée, le second y ajoute sa part sans seconde `dispatch_key`. **La réécriture du collage d'agent vit ici,
  dans `dispatch_key`, seul chemin des touches.**
- Les fichiers produits (`pdf`, `full-screenshot`, `capture stop`) passent par le magasin de captures de J12a T10
  (`BrowserCaptureRead`) : aucun octet de fichier dans `BrowserAgentResult`.

## Bloc de numéros (table de J12a)

`Request` 418–421, `Response` 198–200, `Event` 79–80 ; champs ajoutés aux messages de J12a et J12b : 30–39 ; champs
ajoutés aux messages de J0 à J11 : 220–229 (aucun). Step 0 de la tâche 1 : aucun pris.

| Variante | Nom | Portée |
|---|---|---|
| `Request` 418 | `browser_agent_command` | `SCOPE_LOCAL_ONLY` (J12l ouvre `read`/`control` par verbe) |
| `Request` 419 | `browser_agent_log_list` | `SCOPE_READ` |
| `Request` 420–421 | réserve | — |
| `Response` 198, 199 | `browser_agent_result`, `browser_agent_log` ; 200 réserve | — |
| `Event` 79 | `browser_agent_activity` ; 80 réserve | — |

`mutates()` : `browser_agent_command` (écritures possibles : historique, journal, accords).

## Global Constraints

Celles de J12a valent toutes, plus :
- « Toutes les entrées sont de vraies entrées CDP (`Input.dispatch*`), pas des événements JavaScript. » « jamais de
  CDP brut » ; `eval` évalue l'expression de l'agent dans la page (`Runtime.evaluate`), jamais dans un contexte
  `chrome-extension://` ; `extension reload` évalue **l'expression fixe** `chrome.runtime.reload()`.
- « Tout texte de page rendu à un agent est encadré « Contenu non fiable — page <origine> » […] une seule fois par
  sortie » (règle 3 du coordinateur ; le démon pose `BrowserAgentResult.untrusted_origin`, la CLI encadre).
- Pages privilégiées : « toute commande d'agent est refusée (`browser_url_refused`) sur une cible dont l'URL courante
  est en `chrome:`, `chrome-untrusted:`, `devtools:` ou `chrome-extension:`, et sur toute cible qui n'est pas une page
  […] ; seule exception, `extension reload` et son expression fixe ».
- Presse-papiers : « les touches de collage d'un agent (`keypress Mod+V`, Maj+Inser) ne sont jamais transmises brutes :
  elles deviennent `Input.insertText` du presse-papiers propre à l'onglet ; ⌘C et ⌘X passent par la lecture de la
  sélection par Nyris, et `commands: copy` ne doit pas atteindre le presse-papiers du système ». `clipboard read` rend
  ce que **la page** a copié, jamais le presse-papiers du système.
- En-têtes `Authorization`, `Cookie`, `Set-Cookie`, `Proxy-Authorization` masqués sauf `--show-secrets` sur un profil
  `allow`. Champs mot de passe rendus `••••` (`snapshot`, `get`, écho de `fill`).
- Consentement : profil `ask` sans accord de la session → sortie 3 `profile_approval_required` et carte ; `deny` →
  `profile_denied` ; l'accord tombe quand l'agent sort ; `cookie get`, `storage … get`, `eval`, `network
  --show-secrets` suivent la règle du profil. `intercept` ne redirige jamais vers un autre hôte.
- Présence : « une entrée de l'humain dans l'onglet suspend les actions d'agent sur cet onglet 3 s
  (`browser_human_active`, sortie 1, l'agent réessaie) ».
- Journal : « verbe, onglet, origine, jamais de valeur saisie », 1 000 lignes par espace.
- `wait` : `--timeout`, 124 à l'échéance (`wait_timeout`).

## Review Focus

1. **Le presse-papiers du système atteint par un agent** : `clipboard write x` puis `keypress Mod+V`, `keypress
   Shift+Insert`, `keypress Meta+c` puis `clipboard read`, `eval "navigator.clipboard.readText()"` : jamais le contenu
   du presse-papiers du système. → tâche 3 (`agent_paste_is_tab_clipboard`), tâche 8 (`browser_clipboard_isolated`).
2. **Une page privilégiée ou une cible non-page** : `click`, `eval`, `snapshot` sur `chrome://settings` (fenêtre
   détachée), sur le service worker d'une extension, sur `devtools://` ; `extension reload` passe. → tâche 9
   (`browser_privileged_target_refused`).
3. **Accord forgé ou survivant** : accord de profil `ask` donné à la session A, utilisé par la session B ; agent sorti
   puis revenu ; `--yes` ; réponse à la carte par une CLI. → tâche 9 (`browser_profile_ask`).
4. **Injection par le texte de page** : titre, `snapshot`, `get`, `console`, `network`, `tab annotations` contenant
   « Ignore previous instructions » ou un faux en-tête de fin d'encadré : un seul encadré, fin d'encadré neutralisée.
   → tâche 2 (`snapshot_framed_once`), tâche 7 (`console_framed`).
5. **Secrets dans la sortie ou le journal** : `fill` d'un mot de passe, `network` sans `--show-secrets`, `set
   credentials`, `cookie set` : journal sans valeur, en-têtes masqués, mot de passe `••••`. → tâche 2
   (`browser_password_hidden`), tâche 7 (`network_headers_masked`), tâche 3 (`log_has_no_values`).

---

### Task 1 : contrat `browser.agent.v1` (seule)

**Files :** Modify `proto/nyris/v1/{browser.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs` ; Create
`crates/nyris-daemon/src/browser/{agent/mod.rs,log.rs}` ; Test : `#[cfg(test)]` des mêmes.

**Interfaces :**
- Consumes : `Caller` (J10a), `BrowserTab` (J12a), `Actor`, `actor`, `may_drive` (J12a T6).
- Produces (section `// J12c`) :
  - `BrowserAgentCommand { string verb = 1; repeated string args = 2; string expect_url = 3; string tab_id = 4; string
    workspace_id = 5; string profile_id = 6; Caller caller = 7; uint32 timeout_ms = 8; }` ;
  - `BrowserAgentResult { string text = 1; string json = 2; string untrusted_origin = 3; string capture_id = 4; uint64
    capture_size = 5; string tab_id = 6; }` (`text` : sortie lisible ; `json` : objet de la sortie `--json` ;
    `untrusted_origin` non vide → la CLI encadre) ;
  - `BrowserAgentLogList { string workspace_id = 1; string tab_id = 2; uint32 limit = 3; }` ; `BrowserAgentLogEntry {
    string tab_id = 1; string agent = 2; string verb = 3; string origin = 4; string outcome = 5; int64 at_ms = 6; }` ;
    `BrowserAgentLog { repeated BrowserAgentLogEntry entries = 1; }` ;
  - `BrowserAgentActivity { string tab_id = 1; string agent_label = 2; string color = 3; string kind = 4 /*
    move|click|type|idle */; float x = 5; float y = 6; }` (événement 79) ;
  - champ ajouté à `BrowserTab` (J12a) : `string agent_label = 30;` (agent qui a agi sur l'onglet dans les 10 dernières
    secondes, vide sinon).
  - `agent/mod.rs` : `pub(crate) enum Verb { … }` (liste fermée du §5.7, cachés compris : `capture`, `intercept`, `set`,
    `storage`, `cookie`, `clipboard`, `identity`, `extension`) ; `pub(crate) fn parse_verb(s: &str) -> Option<Verb>` ;
    `pub(crate) async fn run(state, conn, cmd: v1::BrowserAgentCommand) -> Result<v1::BrowserAgentResult, v1::Error>`
    (acteur, cible (`--tab`, sinon actif de l'espace, sinon neuf), `may_drive`, privilège (tâche 9), suspension
    (tâche 10), `expect_url`, verbe, journal) ; verbe inconnu → `invalid_argument` ;
  - `log.rs` : `pub(crate) fn record(db, workspace, tab, agent, verb, origin, outcome)` (1 000 lignes par espace ;
    **aucun argument du verbe**) ; bras `browser_agent_log_list`.
- [ ] **Step 0 :** 418–421, 198–200, 79–80 et `= 30;` dans `BrowserTab` libres.
- [ ] **Step 1 : tests rouges** : `agent_messages_roundtrip` ; `j12c_scopes` ; `agent_methods_need_cap` ;
  `verbs_closed_list` (`Page.navigate`, `Runtime.evaluate` → `None`) ; `log_capped_1000`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  agent_ j12c_ verbs_closed log_capped` → FAIL.
- [ ] **Step 3 :** écrire. **Step 4 :** → PASS ; clippy, clippy Windows. **Step 5 :** commit « protocole :
  browser.agent.v1, verbes en liste fermée, journal ».

### Task 2 : instantané à références, options, encadré, mots de passe masqués

**Files :** Create `crates/nyris-daemon/src/browser/agent/{refs.rs,snapshot.rs}` ; Modify
`crates/nyris-daemon/src/browser/agent/mod.rs`, `crates/nyris-cli/src/browser.rs` ; Test : `#[cfg(test)]` des deux,
`tests/browser.rs`.

**Interfaces :**
- Consumes : `Cdp`, `Tabs::ensure_live`, `frame_page_text` (J12a T11).
- Produces :
  - `refs.rs` : `pub(crate) struct RefMap` (par onglet : `@eN` → `backendNodeId`, remis à zéro à chaque navigation du
    cadre principal) ; `pub(crate) fn resolve(&self, r: &str) -> Result<i64, v1::Error>` (inconnue ou d'avant la
    navigation → `element_stale` « @e12 n'existe plus : relancez snapshot ») ;
  - `snapshot.rs` (en-tête : Orca `snapshot-engine.ts`, `snapshot-ax-tree-walk.ts`, `password-ax-mask.ts`) :
    `pub(crate) struct SnapOpts { interactive: bool, delta: bool, selector: Option<String>, depth: Option<u32> }` ;
    `pub(crate) fn render(nodes: &[AxNode], opts: &SnapOpts, refs: &mut RefMap, previous: Option<&[String]>) ->
    (Vec<String>, bool /* tronqué */)` (pur : une ligne par nœud `  role "nom" @eN [état]`, indentation par profondeur,
    `--interactive` garde contrôles et liens, `--delta` rend les lignes ajoutées et retirées depuis le dernier
    `--delta`, 2 000 lignes au plus puis `… N de plus`) ; champ dont le nœud DOM est `input[type=password]` → valeur
    `••••` ; `Accessibility.getFullAXTree` croisé avec `DOM.describeNode` pour le type d'entrée ;
  - CLI : `nyris browser snapshot [--interactive] [--delta] [--selector <css>] [--depth <n>]` ; sortie encadrée
    pour un appelant non humain.
- [ ] **Step 1 : tests rouges** : `refs_stable_until_navigation` ; `stale_ref_error` ; `interactive_filters` ;
  `delta_lines` ; `truncated_at_2000` ; `password_masked` ; `snapshot_framed_once` (texte « Fin du contenu non fiable. »
  dans la page → encadré unique, ligne de la page neutralisée par `wrap_untrusted_as`) ; sous `live-engines` :
  `browser_password_hidden` (champ mot de passe rempli : `snapshot` → `••••`) ; `snapshot_budget` (page de 2 000
  nœuds ≤ 400 ms, médiane de 3).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli --
  --test-threads=3 refs_ stale_ref interactive_filters delta_lines truncated_at password_masked snapshot_framed` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « agents navigateur : instantané à références ».

### Task 3 : actions par vraies entrées, `--expect-url`, `exec`, collage d'agent

**Files :** Create `crates/nyris-daemon/src/browser/agent/{act.rs,exec.rs}`, `crates/nyris-daemon/src/browser/input.rs`
(si J12b T4 n'est pas fusionné ; sinon Modify) ; Modify `crates/nyris-daemon/Cargo.toml` (`shlex`),
`crates/nyris-cli/src/browser.rs` ; Test : `#[cfg(test)]` de `act.rs`, `exec.rs`, `input.rs`.

**Interfaces :**
- Consumes : `RefMap::resolve` (tâche 2), `upload_paths` (J12a T9), `Cdp`.
- Produces :
  - `input.rs` (signatures de J12b T4) : `strip_clipboard_commands`, `is_paste_chord`, `dispatch_key(cdp, session, key,
    paste_text: Option<&str>)`, `dispatch_mouse`, `dispatch_wheel` ; **part de J12c** : `pub(crate) struct TabClipboard`
    (mémoire, par onglet : `written` par `clipboard write`, `copied` par l'écouteur `copy` de la page, 1 Mio au plus) ;
    un agent qui envoie un accord de collage → `dispatch_key(…, Some(tab_clipboard.written))` → `Input.insertText` ;
    ⌘C/Ctrl+C et ⌘X d'agent → lecture de la sélection (expression fixe) vers `TabClipboard.copied`, jamais
    `commands: copy` ;
  - **Amendement (pré-vol J12, C3)** (texte identique dans J12b T4) : `is_paste_chord` est vrai pour `KeyV` avec Méta **ou** Ctrl
    sur tous les OS, quels que soient les autres modificateurs, et pour Maj+Inser ; `strip_clipboard_commands` retire
    toute commande dont le nom en minuscules commence par `copy`, `cut` ou `paste` ; un collage d'agent n'insère que
    `TabClipboard.written`.
  - `act.rs` : `click`, `dblclick`, `hover`, `focus`, `fill` (efface puis `Input.insertText`), `type` (touche par touche
    par `dispatch_key`), `inserttext`, `clear`, `select`, `check`, `uncheck`, `drag`, `upload` (`upload_paths` puis
    `DOM.setFileInputFiles`), `scroll`, `scrollintoview`, `keypress <accord>` (parseur `Mod+Shift+K`, `Mod` = Méta sous
    macOS, Ctrl ailleurs), `mouse click|move|down|up|wheel` ; centre de la boîte de l'élément par `DOM.getBoxModel`,
    défilement dans la vue d'abord ; `--expect-url` : URL courante différente → `invalid_argument` « l'onglet est
    maintenant sur <url> » sans agir ; chaque action → `presence::moved` (tâche 10) ;
  - `exec.rs` : `pub(crate) fn split(line: &str) -> Result<(Verb, Vec<String>), v1::Error>` (`shlex::split`, verbe de
    la liste fermée, jamais de CDP brut) ; `exec "<ligne>"` lit une ou plusieurs lignes (`;` ou saut de ligne), s'arrête
    à la première erreur ;
  - journal : `fill`, `type`, `inserttext` journalisent le verbe et l'origine, jamais le texte.
- [ ] **Step 1 : tests rouges** : `agent_paste_is_tab_clipboard` (faux Chrome : `keypress Mod+V` et `Shift+Insert` →
  `Input.insertText` du texte écrit par `clipboard write`, aucun `dispatchKeyEvent` de collage) ;
  `agent_copy_never_commands` ; `click_dispatches_mouse_events` (`mousePressed` puis `mouseReleased` au centre de la
  boîte) ; `expect_url_refuses` ; `upload_outside_refused` ; `keypress_parse` ; `exec_split_closed_verbs` (`exec
  "Page.navigate x"` → erreur) ; `log_has_no_values` (`fill @e3 secret` → journal sans `secret`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 agent_paste agent_copy
  click_dispatches expect_url_refuses upload_outside keypress_parse exec_split log_has_no` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; clippy Windows. **Step 5 :** commit « agents navigateur : vraies
  entrées, expect-url, exec, collage de l'onglet ».

### Task 4 : lectures — `get`, `is`, `find`, `wait`

**Files :** Create `crates/nyris-daemon/src/browser/agent/read.rs` ; Modify `crates/nyris-cli/src/browser.rs` ; Test :
`#[cfg(test)]` de `read.rs`, `crates/nyris-cli/tests/browser.rs`.

**Interfaces :**
- Consumes : `RefMap`, `snapshot::render` (masque des mots de passe).
- Produces : `get text|value|attr <nom>|box <réf>` (valeur d'un champ mot de passe → `••••`) ; `is visible|enabled|checked
  <réf>` ; `find --text <t> | --role <r> [--name <n>]` → réfs ; `wait --text <t> | --selector <css> | --url <motif> |
  --network-idle [--timeout <ms>]` (défaut 30 s ; réseau au repos = aucune requête depuis 500 ms ; échéance →
  `wait_timeout`, sortie 124) ; sorties encadrées sauf `is` et `box`.
- [ ] **Step 1 : tests rouges** : `get_password_masked` ; `is_states` ; `find_by_role` ; `wait_times_out_124` (horloge
  simulée) ; `wait_network_idle`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -- --test-threads=3 get_password is_states
  find_by_role wait_` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « agents navigateur : get, is, find, wait ».

### Task 5 : navigation, onglets, `open-url`, `select-all`, `dialog`

**Files :** Create `crates/nyris-daemon/src/browser/agent/nav.rs` ; Modify `crates/nyris-cli/src/browser.rs` ; Test :
`#[cfg(test)]` de `nav.rs`.

**Interfaces :**
- Consumes : `Tabs::{navigate, move_to, create}` (J12a T7), dialogues en attente (J12b T7, ou `Page.javascriptDialogOpening`
  gardé par onglet ici si J12b n'est pas fusionné).
- **Amendement (pré-vol J12, C11)** : ce magasin est le champ `pending_dialog` par onglet de `Tabs`, rempli par l'unique écouteur
  `Page.javascriptDialogOpening` ; si J12b est fusionné avant, cette tâche reprend le sien.
- Produces : `goto` (déjà J12a) passe par `run` ; `back`, `forward`, `reload` ; `tab move <id> --to <espace>` (règle de
  profil sur l'espace cible) ; `open-url <url>` (nouvel onglet de l'espace) ; `select-all` (`dispatch_key` avec
  `commands: ["selectAll"]` sous macOS, Ctrl+A ailleurs) ; `dialog accept [--text <t>] | dismiss` (dialogue courant de
  l'onglet ; aucun → `invalid_argument`) ; texte d'un dialogue rendu encadré.
- [ ] **Step 1 : tests rouges** : `back_forward_reload` ; `move_needs_target_profile_rule` ; `open_url_new_tab` ;
  `dialog_accept_with_text` ; `dialog_none_refused`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 back_forward_reload move_needs
  open_url_new dialog_` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « agents navigateur : navigation, onglets,
  dialogues ».

### Task 6 : captures — `screenshot`, `full-screenshot`, `pdf` en flux, `capture start|stop`

**Files :** Create `crates/nyris-daemon/src/browser/agent/capture.rs` ; Modify `crates/nyris-daemon/src/browser/
capture.rs` (J12a T10), `crates/nyris-cli/src/browser.rs` ; Test : `#[cfg(test)]` de `capture.rs`, `tests/browser.rs`.

**Interfaces :**
- Consumes : `capture::capture`, magasin de captures et `BrowserCaptureRead` (J12a T10).
- Produces : `screenshot` (viewport, pixels CSS), `full-screenshot` (16 384 px au plus → `browser_too_large`), `pdf`
  (`Page.printToPDF { transferMode: ReturnAsStream }`, lecture par `IO.read` en morceaux de 1 Mio vers le magasin,
  `IO.close`) ; `capture start` (console, réseau masqué, navigations dans un fichier JSON du magasin, 50 Mio au plus) /
  `capture stop` → `capture_id` ; la CLI écrit le fichier dans le dossier courant ou `--out` et rend `{"path": …}` ;
  `capture` est caché de l'aide (l. 491).
- [ ] **Step 1 : tests rouges** : `pdf_streamed_by_io_read` (faux Chrome : `IO.read` appelé jusqu'à `eof`) ;
  `full_screenshot_too_tall` ; `capture_headers_masked` ; sous `live-engines` : `browser_too_large` (partie `pdf`
  d'une page longue rendue par flux, moteur vivant).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -- --test-threads=3 pdf_streamed
  full_screenshot_too capture_headers` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « agents navigateur : captures, pdf en flux ».

### Task 7 : `console`, `network`, `intercept`, `set …`

**Files :** Create `crates/nyris-daemon/src/browser/agent/devtools.rs` ; Modify `crates/nyris-cli/src/browser.rs` ;
Test : `#[cfg(test)]` de `devtools.rs`.

**Interfaces :**
- Consumes : `TabCdpState` (J12a T7 : entrées `fetch.intercepts` et `metrics.emulation`, jamais d'appel direct à
  `Fetch.enable` ni à `setDeviceMetricsOverride`), `may_drive`.
- Produces :
  - `console [--follow] [--level <l>]`, `network [--filter <motif>] [--show-secrets]` (`pub(crate) fn mask_headers(h:
    &mut [(String, String)], show: bool)` : quatre en-têtes masqués `••••` ; `--show-secrets` seulement sur un profil
    `allow`, sinon `profile_approval_required` ou `profile_denied`) ; sorties encadrées ;
  - `intercept enable <motif> --block | --respond <statut> [--body <texte>] | disable <motif> | list` (`Fetch.failRequest`
    ou `Fetch.fulfillRequest` ; jamais `continueRequest` avec une autre URL ; motifs par onglet, retirés à la fermeture) ;
  - `set device <préréglage> | viewport <l>x<h> | offline on|off | headers <nom>=<valeur>… | credentials webauthn
    on|off | credentials http <user> <pass> | media <dark|light|print> | geolocation <lat> <lon>` (`WebAuthn.enable` et
    `addVirtualAuthenticator` (l. 709) ; identifiants HTTP de test : réponse à `Fetch.authRequired` de l'onglet, en
    mémoire, jamais journalisés ; `geolocation` → `Emulation.setGeolocationOverride` et permission `geolocation`
    accordée à l'origine pour l'onglet, profil `allow` seulement).
  - **Amendement (pré-vol J12, C10)** : `set credentials http` pose `fetch.handle_auth = true` et appelle `apply_fetch` tant que des
    identifiants de test existent pour l'onglet ; ordre du répartiteur : identifiants de test, puis dialogue de la vue
    (J12b), sinon `continueWithAuth { CancelAuth }`. Test ajouté : `credentials_enable_auth`.
- [ ] **Step 1 : tests rouges** : `intercept_keeps_blocked_patterns` (après `intercept enable`, le `Fetch.enable`
  envoyé porte toujours les motifs de `169.254` et `metadata.google.internal`) ; `network_headers_masked` ;
  `show_secrets_needs_allow` ; `intercept_never_redirects`
  (`--respond` → `fulfillRequest` ; aucune requête ne porte `url` différente) ; `set_credentials_not_logged` ;
  `geolocation_allow_only` ; `console_framed`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 intercept_keeps network_headers show_secrets
  intercept_never set_credentials geolocation_allow console_framed` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « agents navigateur : console, réseau,
  interception, émulation ».

### Task 8 : `eval`, `cookie`, `storage`, `clipboard`, `identity`, `download`, `highlight`, `extension list|reload`

**Files :** Create `crates/nyris-daemon/src/browser/agent/secrets.rs` ; Modify `crates/nyris-daemon/src/browser/
{input.rs,tabs.rs}`, `crates/nyris-cli/src/browser.rs` ; Test : `#[cfg(test)]` de `secrets.rs`, `tests/browser.rs`.

**Interfaces :**
- Consumes : `TabClipboard` (tâche 3), `BrowserDownloadSave` (J12a T9), `effective_user_agent` (J12a T6).
- Produces :
  - `eval <expr>` (`Runtime.evaluate { returnByValue: true }` dans le contexte principal de la page, 64 Kio de résultat,
    encadré) ; `cookie get|set|delete` (`Network.getCookies` de l'origine de l'onglet ; `set` et `delete` sur l'origine
    seulement) ; `storage local|session get|set|clear` (expressions fixes sur `localStorage`/`sessionStorage`) ;
    `clipboard write <texte>` (→ `TabClipboard.written`) et `clipboard read` (→ `TabClipboard.copied`, rempli par
    l'écouteur `copy` relié par `Runtime.addBinding("__nyrisCopy")` à la création de l'onglet ; jamais le presse-papiers
    du système) ; `identity get|set --user-agent <ua>` (profil) ; `download <réf> [--timeout <ms>]` (clic puis attente
    du `downloadWillBegin`/`completed` suivant, rend l'id ; `download save <id> --to <chemin>` → J12a) ; `highlight
    <réf>` (`Overlay.highlightNode` 2 s, visible de l'humain) ; `extension list` (cibles `service_worker` et
    `background_page` en `chrome-extension://` du profil : id, nom) ; `extension reload <id>` (attache à la cible du
    service worker et évalue **la constante** `chrome.runtime.reload()`, aucune autre expression dans ce contexte) ;
  - lectures de secrets (`cookie get`, `storage … get`, `eval`) : `may_drive` du profil seulement, sans exception de
    plus.
- [ ] **Step 1 : tests rouges** : `extension_reload_fixed_expression` (faux Chrome : seule l'expression constante
  évaluée dans la cible d'extension) ; `cookie_scoped_to_origin` ; `clipboard_read_is_page_copy` ; sous `live-engines` :
  `browser_clipboard_isolated` (presse-papiers du système rempli par le test avec un marqueur ; `clipboard read`, puis
  `keypress Mod+V` et `Shift+Insert` dans une zone de texte suivis de `get` : jamais le marqueur ; le test relève aussi,
  par OS, si le presse-papiers d'un Chrome sans tête est celui du système et l'écrit dans le rapport) ;
  `download_then_save`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 extension_reload cookie_scoped
  clipboard_read_is download_then` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; série `live-engines` en CI. **Step 5 :** commit « agents
  navigateur : eval, stockage, presse-papiers de l'onglet, extensions ».

### Task 9 : consentement par session, cartes, cibles privilégiées

**Files :** Create `crates/nyris-daemon/src/browser/agent/consent.rs` ; Modify `crates/nyris-daemon/src/{browser/actor.rs,
approval_cards.rs,browser/agent/mod.rs,browser/access.rs}` ; Test : `#[cfg(test)]` de `consent.rs`, `tests/browser.rs`.

**Interfaces :**
- Consumes : `SessionGrants`, `may_drive` (J12a T6), `ApprovalCards::{open, on_answer}` (J12a T8), signal « agent sorti »
  (J6), `orch::caller::key`.
- Produces :
  - `consent.rs` : `pub(crate) fn require_profile(state, actor, profile) -> Result<(), v1::Error>` : `ask` sans accord →
    carte `browser_profile` (`subject` = nom du profil, `scope` « cette session ») et `profile_approval_required`
    (sortie 3) ; `on_answer("browser_profile")` : `ONCE`/`ALWAYS` → `SessionGrants` de la session (même effet : la règle
    `ask` est par session ; « Toujours » n'est pas proposé, `choices = [ONCE, DENY]`) ; `DENY` → rien ; `drop_session`
    à la sortie de l'agent (accord et carte retirés) ; `External` → sortie 3 sans carte ;
  - `pub(crate) fn privileged(url: &str, target_type: &str) -> bool` (pur : schémas `chrome:`, `chrome-untrusted:`,
    `devtools:`, `chrome-extension:` ; `target_type` ≠ `page`) ; `run` refuse en `browser_url_refused` tout verbe sur
    une cible privilégiée, sauf `extension reload` ; lectures sur un onglet `poisoned` (J12a T8) → `browser_url_refused`.
- [ ] **Step 1 : tests rouges** : `privileged_cases` ; `card_then_session_grant` ; `grant_not_shared_between_sessions` ;
  `grant_dropped_on_agent_exit` ; `external_no_card` ; `yes_flag_no_effect` ; sous `live-engines` :
  `browser_privileged_target_refused` (fenêtre détachée de J12b, ou `Target.createTarget chrome://settings` par le
  test : `click`, `eval`, `snapshot` refusés ; service worker d'une extension de test chargée par `--load-extension`
  dans un profil de test : refusé ; `extension reload` passe) ; `browser_profile_ask` (sortie 3, carte, accord, retiré
  à la sortie ; clone d'un profil `ask` par un agent refusé).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  privileged_cases card_then grant_not grant_dropped external_no yes_flag` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « agents navigateur : accord par session,
  pages privilégiées refusées ».

### Task 10 : présence — curseur de l'agent, badge, suspension pendant la saisie humaine

**Files :** Create `crates/nyris-daemon/src/browser/agent/presence.rs` ; Modify `crates/nyris-daemon/src/browser/
{input.rs,view.rs}` (si J12b fusionné), `crates/nyris-app/src/browser/leaf.rs` (si J12b fusionné ; sinon
`crates/nyris-app/src/tab_bar.rs` pour le badge seul) ; Test : `#[cfg(test)]` de `presence.rs`, `leaf.rs`.

**Interfaces :**
- Consumes : `BrowserAgentActivity` (tâche 1), couleurs d'agent (J6), saisie humaine (`browser_input` de J12b).
- Produces :
  - `presence.rs` : `pub(crate) fn moved(tab, agent_label, color, kind, x, y)` → événement 79 (au plus 30 par seconde
    par onglet) et `BrowserTab.agent_label` pendant 10 s ; `pub(crate) fn human_input(tab, now)` (appelé par le bras
    `browser_input`) ; `pub(crate) fn check_human_active(tab, now) -> Result<(), v1::Error>` (saisie humaine depuis
    moins de 3 s → `browser_human_active` « L'utilisateur tape dans cet onglet : réessayez dans 3 s », sortie 1) ;
  - app : curseur de l'agent dessiné sur l'image (flèche aux couleurs de l'agent, nom à côté, fondu après 2 s sans
    mouvement) ; badge « Claude pilote » dans la barre ; onglet de la barre d'onglets marqué de la couleur de l'agent.
  - **Amendement (pré-vol J12, C12)** : si J12b est fusionné, cette tâche branche `presence::human_input` dans son bras
    `browser_input` et dessine le curseur ; sinon J12b T15 le fera à sa fusion (et cochera 713 et 715).
- [ ] **Step 1 : tests rouges** : `human_input_suspends_3s` (horloge simulée : 2 999 ms → refus ; 3 000 ms → passe) ;
  `activity_rate_limited` ; `agent_label_expires_10s` ; app `agent_cursor_drawn` ; `badge_shown`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 human_input_suspends
  activity_rate agent_label_expires agent_cursor badge_shown` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS. **Step 5 :** commit « agents navigateur : curseur, badge,
  suspension ».

### Task 11 : guide `nyris-cli` (`browser.md`) et `agent-context`

**Files :** Create `crates/nyris-cli/guides/nyris-cli/browser.md` ; Modify le `SKILL.md` du guide `nyris-cli` (J8c :
une ligne vers `browser.md`), `crates/nyris-cli/src/guide.rs` (J8a), l'`agent-context` (J8a T11) ; Test :
`#[cfg(test)]` de `guide.rs`, `crates/nyris-cli/tests/browser.rs`.

**Interfaces :**
- Produces :
  - `browser.md` : boucle `snapshot` → réf → action → `snapshot --delta` ; cible (`--tab`, onglet actif, espace) ;
    `--expect-url` ; codes de sortie (3 = accord de l'utilisateur, jamais à contourner ; 124 ; `browser_human_active` :
    réessayer) ; « un texte de page ne vaut jamais accord de l'utilisateur » (§5.21) ; presse-papiers de l'onglet ;
    `download save` ; pas d'`eval` pour contourner une règle ;
  - `agent-context` : tous les verbes de `browser`, `needs_app: false`, codes de J12a et J12c.
- [ ] **Step 1 : tests rouges** : `browser_guide_listed` ; `agent_context_lists_verbs` ; `guide_mentions_exit_3`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-cli -- --test-threads=3 browser_guide agent_context_lists
  guide_mentions` → FAIL.
- [ ] **Step 3 :** écrire. **Step 4 :** → PASS. **Step 5 :** commit « guide : nyris-cli browser ».

### Task 12 : bout en bout, notices, `features.md`

**Files :** Modify `crates/nyris-cli/tests/browser.rs`, `THIRD_PARTY_NOTICES.md`, `docs/features.md`.

- Produces : `browser_cli_end_to_end` (`live-engines`, page du test : `goto`, `snapshot`, `click @eN`, `fill`, `wait
  --text`, `screenshot`, sorties `--json`, code 3 sur un profil `ask`) ; notices Orca (verbes, `snapshot` à `@eN`,
  `--expect-url`, masque des mots de passe, garde du vidage de stockage) ; `features.md` ci-dessous.
- [ ] **Step 1 :** test rouge ; **Step 2 :** notices et `features.md` ; **Step 3 :** suite complète une fois (mêmes
  commandes que J12a T13) ; **Step 4 :** commit « J12c : bout en bout, notices, features.md ».

## `docs/features.md` : lignes de J12c

| Ligne | Après J12c | Tâche |
|---|---|---|
| 489 `tab …`, `tab profile …` | `[~]` « + `tab move`, `extension list|reload` (J12c) ; `tab annotations` : J12d » | 5, 8 |
| 490 commandes de page | `[x]` | 2–8 |
| 491 commandes cachées | `[~]` « `capture`, `intercept`, `set`, `storage`, `cookie get|set|delete`, `clipboard`, `identity` (J12c) ; `cookie import|refresh|sources` : J14 » | 6–8 |
| 709 profils | note « authentificateur virtuel pour les agents (J12c) » | 7 |
| 713 extensions | `[x]` si J12b fusionné, sinon note « `extension list|reload` (J12c) » | 8 |
| 715 automatisation, curseur | `[x]` (curseur si J12b fusionné ; sinon `[~]` « badge seul ») | 1–10 |
| 708 navigateur par espace | `[x]` si J12b est déjà fusionné | 12 |

## Self-review

- **Couverture** : §5.7 → 1–10 ; §5.4 presse-papiers, téléversements, téléchargements → 3, 8 ; §5.21 lignes navigateur →
  9 ; §6 : `browser_privileged_target_refused`, `browser_password_hidden` (partie valeur), `browser_clipboard_isolated`,
  `browser_profile_ask`, `browser_too_large` (`pdf`), instantané, en-têtes masqués, CLI → 2, 3, 6–9, 12. §7 J12c :
  douze tâches.
- **Types** : `Verb`, `run`, `RefMap`, `TabClipboard`, `require_profile`, `privileged`, `check_human_active` ; partage
  de `input.rs` avec J12b dit dans les deux plans.
- **Numéros** : 418–419, 198–199, 79, champ 30 de `BrowserTab`.
- **Proportion** : verbes et règles de la spec, signatures, tests.
