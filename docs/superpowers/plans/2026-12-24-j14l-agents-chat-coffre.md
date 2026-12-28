# J14l — Agents, chat et comptes avec le coffre : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** voie de parité, deux plans à la fois au plus : **(J14j ∥ J14k) → (J14l ∥ J14m) → (J14n ∥ J14o) →
(J14p ∥ J14t) → …** (spec §7). J14l (10 tâches) **exige J14i** (coffre) et J14k (fournisseurs, comptes), et avance à
côté de J14m. Le second fusionné des deux garde les lignes des deux. Numéros, codes, portées et **Global Constraints**
de base : `2026-12-24-j14a-empaquetage-signature.md`. Pas de capacité propre : J14l suit `agents.extra.v1` (J14k) et
`vault.v1` (J14i).

**Goal :**
- **Variables** : chaque agent et chaque chat a ses variables, littérales ou tirées du coffre. Un nom qui ressemble à un
  secret n'accepte jamais de valeur littérale.
- **Clés** : les clés DeepSeek et MiniMax vont au coffre.
- **Cartes de secret** : un agent demande un secret par une carte dans le chat, et ne voit jamais la valeur.
- **Usage OAuth de Claude** : lu par le trousseau.
- **Codex** : historique partagé entre ses comptes, copie de conversation, bascule automatique de compte.
- **CLI d'agents** : mises à jour.
- **Réglages** : règles d'état locales et synchronisation du thème de Claude Code.
- **Magasins étrangers** : import des transcriptions.

**Architecture :**
- **Démon** :
  - `agents/env.rs` : variables, résolution au lancement ;
  - `secrets/request.rs` : cartes de secret ;
  - `usage/claude_oauth.rs` ;
  - `accounts/switch.rs` : historique, copie, bascule ;
  - `agents/cli_update.rs` ;
  - `agents/state_rules.rs` : surcharge de J6a ;
  - `agents/claude_theme.rs` ;
  - `import/foreign.rs`.
- **CLI** : `nyris secret request`.
- **Protocole** : `proto/nyris/v1/agents.proto` (section `// J14l`) et la section `// J14l` de `vault.proto` (champs
  130–139 des messages de J14i).

**Tech Stack :** Rust 1.100.1, crates du workspace (`zeroize`, `rusqlite`, `serde_json`, `regex`). Outils externes
facultatifs : 1Password CLI `op` (`op run`), `npm`, `brew`. **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) :
- sections : §5.19 entière, §5.16 (coffre, J14i) ;
- §7 J14l ;
- §8.2 : J6 l. 257, 260, 261, 267, 284, 294, 311, 320, 321 (bascule) ; J7 l. 269, 382, 394, 410 ; J11 l. 650 (CLI
  d'agents depuis le téléphone) ;
- §9.

**Sources (MIT) :** Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca` :
- `src/main/agent-launch/` ;
- `src/main/deepseek/`, `src/main/minimax/` ;
- `src/main/rate-limits/` (point d'usage OAuth) ;
- `src/main/codex-accounts/` ;
- `src/main/agent-cli-update/` ;
- `src/main/agent-state-rules*`, `claudeCodeThemeSync` ;
- `src/main/ai-vault/` (magasins étrangers).
Documentation publique de 1Password CLI pour `op run`. Aucun code GPL n'est lu.

**Écart avec la spec §7 et §5.19 :**
- **`op read` remplacé par `op run`.** La spec veut qu'une référence `op://` soit résolue « par `op read` au
  lancement, jamais par Nyris ». `op read` rendrait la valeur à Nyris. `op run -- <argv>` résout les références dans
  l'environnement de l'enfant seulement, ce qui tient la règle à la lettre. Nyris ne voit jamais la valeur.
- **Index de recherche des sessions.** Si le banc de J14h T8 a dépassé 3 s, une **tâche conditionnelle C** s'ajoute,
  hors du compte des 10. Elle est signalée au coordinateur.

## Numéros (bloc de J14l dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 702 `agent_env_get` (READ), 703 `agent_env_set` (HUMAN_GESTURE), 704 `secret_request` (CONTROL), 705 `secret_answer` (HUMAN_GESTURE), 706 `claude_oauth_usage` (LOCAL_ONLY), 707 `agent_cli_versions` (READ), 708 `agent_cli_update` (HUMAN_GESTURE), 709 `foreign_import` (LOCAL_ONLY + geste humain local) | — |
| `Response` | 335 `agent_env`, 336 `secret_request`, 337 `agent_cli_versions` | 338 |
| `Event` | 135 `secret_requested` | — |
| `AppCommand` | aucun | — |
| Champs ajoutés (J0–J13) | 510 `ChatCreate.env` (J7a, `repeated EnvVar`), 511 `ChatInfo.env_names` (J7a, noms seulement) | 512…519 |
| `vault.proto` `// J14l` | 130 `VaultEntry.op_ref` (une référence `op://` gardée au lieu d'une valeur), 131 `VaultEntry.request_id` (carte qui l'a créée) | 132…139 |
| Migration | aucune (référence `op://` gardée au trousseau, T1 Step 0) | — |

Codes (sortie 1) : `env_literal_secret`, `env_name_invalid`, `secret_request_expired`, `op_missing`,
`claude_keychain_denied`, `agent_cli_update_unknown`, `state_rules_invalid`. Ils s'ajoutent à la liste de J14a.

## Global Constraints

Toutes celles de J14a, et en plus :
- **Un nom qui ressemble à un secret n'a pas de valeur littérale.** Les noms `*_KEY`, `*_TOKEN`, `*_SECRET`,
  `*PASSWORD*` (insensible à la casse) n'acceptent que `vault:<nom>` ou `op://…`. Une valeur littérale est refusée
  avec `env_literal_secret`, et l'interface propose « Mettre au coffre ». Si le coffre est `unavailable`, la phrase de
  J14i est montrée, et la valeur n'est **jamais** gardée ailleurs.
- **Une valeur de secret n'entre jamais dans une transcription** : ni dans le chat, ni dans le journal, ni dans le
  flux du terminal vers le téléphone. Les valeurs du coffre posées dans l'environnement d'un agent sont ajoutées au
  `Filter` de J13a. **Exception dite** : une référence 1Password est résolue par `op run`, que Nyris ne voit jamais ; le
  `Filter` ne peut donc pas la masquer. Le masquage propre d'`op run` est gardé si le Step 0 de T2 montre qu'il laisse
  l'enfant sur un pseudo-terminal ; sinon la carte et la page disent « Référence 1Password : non masquée si l'agent
  l'affiche ».
- **Noms au coffre** : convention de J14i (amendée) : `agent/<agent>/<NOM>`, `chat/<id>/<NOM>`.
- **Données d'un autre programme** (élément de trousseau de Claude Code, bases des magasins étrangers) :
  `SCOPE_LOCAL_ONLY` (règle de J14a), sur une copie instantanée pour les bases.
- **Écritures dans la configuration d'un agent** (thème de Claude) : entrée marquée, valeur d'origine gardée et rendue.
  Tests dans un `HOME` temporaire. Aucun implémenteur ne lit `~/Library/Application Support/orca`, `~/.claude`,
  `~/.codex`, `~/.ssh`, un trousseau ou un identifiant.
- **Chaînes au catalogue** (J14g) ; accent unique `#e0a458`, direction « Atelier ».
- **Fin de plan** : grille de J14h sur les écrans neufs, puis une RC.

## Review Focus

1. **Un secret écrit en clair.** Variable `OPENAI_API_KEY=sk-…` refusée ; avec le coffre indisponible, rien n'est
   écrit (ni base, ni réglage, ni journal). → T2 (`env_literal_secret_refused`, `env_vault_unavailable_no_store`).
2. **Une valeur dans la transcription.** Carte de secret : l'agent reçoit le nom de la variable, jamais la valeur ; le
   flux du terminal masque les valeurs du coffre ; une référence 1Password porte l'avertissement dit plus haut. → T4
   (`secret_card_agent_sees_name_only`, `secret_value_masked_in_stream`, `op_ref_warning_shown`).
3. **Une référence `op://` résolue par Nyris.** Le lancement passe par `op run` ; aucun appel à `op read` ; le
   processus de Nyris n'a jamais la valeur. → T2 (`op_ref_launch_uses_op_run`).
4. **Une règle d'état locale qui élargit.** Une règle locale qui retire un motif intégré ou change un état est refusée
   et montrée en erreur. → T8 (`state_rules_only_restrict_or_add`).
5. **Une bascule de compte qui perd une session.** La bascule automatique est désactivée par défaut. La transcription
   est copiée avant la relance, et rien n'est supprimé chez le compte source. → T6 (`auto_switch_off_by_default`,
   `continue_with_copies_then_resumes`).

---

### Task 1 : contrat

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14l T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14l' crates/nyris-cli/tests/app_only.txt` vaut 0.

**Files :** Modify `proto/nyris/v1/agents.proto` (section `// J14l`), `proto/nyris/v1/vault.proto` (section `// J14l`),
`proto/nyris/v1/chat.proto` (champs 510, 511), `crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/output.rs` ;
Test : tests de `nyris-protocol`.

**Interfaces :**
- Consumes : la table de J14a ; `VaultEntry` et `vault_entries` (J14i) ; `ChatCreate`, `ChatInfo` (J7a).
- Produces :
  - messages :
    - `EnvVar { string name = 1; string value = 2 /* littéral, vault:<nom> ou op://… */; }` ;
    - `AgentEnvGet { string agent = 1; string chat_id = 2; }` → `AgentEnv { repeated EnvVar vars = 1 /* valeurs du
      coffre masquées */; }` ;
    - `AgentEnvSet { string agent = 1; string chat_id = 2; repeated EnvVar vars = 3; }` ;
    - `SecretRequest { string name = 1; string reason = 2; string terminal_id = 3; }` → `SecretRequestResult { string
      request_id = 1; string state = 2 /* pending | answered | refused | expired */; string env_name = 3; }` ;
    - `SecretAnswer { string request_id = 1; oneof answer { string op_ref = 2; bytes value = 3; bool refuse = 4; } }` ;
    - `ClaudeOauthUsage {}` → réponse de J6d (`UsageReading`, relevée au Step 0) ;
    - `AgentCliVersions {}` → `AgentCliVersionsResult { repeated AgentCliVersion items = 1; }` (`agent`, `installed`,
      `latest`, `source`, `update_command`) ;
    - `AgentCliUpdate { string agent = 1; }` → `TerminalCreated` (terminal visible) ;
    - `ForeignImport { string source = 1; }` → `OperationStarted` ;
    - `SecretRequested { SecretRequestResult request = 1; string chat_id = 2; }` ;
  - `vault.proto` : 130 `op_ref`, 131 `request_id` ;
  - 702…709 → `capability_missing` tant que `agents.extra.v1` ou `vault.v1` manque ; codes → 1.
- [ ] **Step 0 :** numéros libres ; `vault_entries` de J14i (une colonne `op_ref` y est-elle ? Sinon, une référence
  `op://` est gardée comme valeur de genre `op_ref` dans le trousseau : aucune migration) ; noms de J7a et de J6d.
- [ ] **Step 1 : tests rouges** : `sensitive_requests_classified` ; `every_request_has_explicit_scope`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -- --test-threads=3 scope` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « agents : contrat des variables, cartes de secret et CLI d'agents ».

### Task 2 : variables par agent et par chat

> **Amendement (pré-vol J14, C3)** : `env::resolve` résout chaque `vault:<nom>` par `refs::resolve` de J14i : un nom
> interne répond `vault_not_found`. Test : `env_internal_vault_refused`.

**Files :** Create `crates/nyris-daemon/src/agents/env.rs` ; Modify le lancement des agents (J6a `launch_argv`, J7a
création d'un chat), la page Agents et le panneau du chat dans l'app ; Test : `#[cfg(test)]` de `env.rs`.

**Interfaces :**
- Consumes : `launch_argv` (J6a) ; `Vault::read` (J14i, interne) ; `Filter` (J13a) ; `secret_env_names` (J13f).
- Produces :
  - `pub(crate) fn looks_secret(name: &str) -> bool` ; `pub(crate) fn validate(vars: &[EnvVar]) -> Result<(),
    v1::Error>` (nom `[A-Z_][A-Z0-9_]*`, refus des noms réservés `PATH`, `HOME`, `NYRIS_*`, `LD_*`, `DYLD_*` ;
    `env_literal_secret`) ;
  - `pub(crate) async fn resolve(vars, vault) -> Resolved { env: Vec<(String, Zeroizing<String>)>, op_refs:
    Vec<(String, String)> }` ;
  - lancement : si `op_refs` n'est pas vide, argv préfixé par `op run --` avec `NAME=op://…` dans
    l'environnement de l'enfant (`op` absent → `op_missing`, « Installez 1Password CLI ») ; valeurs du coffre posées
    dans l'environnement et ajoutées au `Filter` ;
  - ordre : environnement hérité, puis variables de l'agent, puis variables du chat ;
  - réglage d'agent `agents.<id>.env` et du chat (`ChatCreate.env`) ; l. 257 (binaire, commande, arguments : déjà J6a ;
    variables ici) ; l. 382.
- [ ] **Step 0 :** options de `op run` dans sa documentation publique (lecture des références dans l'environnement ;
  masquage de la sortie : l'enfant garde-t-il un pseudo-terminal, `isatty` vrai, pour qu'une TUI marche ? La réponse
  décide entre masquage d'`op run` et avertissement, écrite en tête de `env.rs`) ;
  point de lancement d'un chat (J7a).
- [ ] **Step 1 : tests rouges** : `looks_secret_cases` ; `env_literal_secret_refused` ;
  `env_vault_unavailable_no_store` ; `env_reserved_names_refused` ; `op_ref_launch_uses_op_run` (faux `op` qui
  enregistre son argv ; aucun `op read`) ; `vault_value_added_to_filter` ; `chat_env_overrides_agent`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 looks_secret env_
  op_ref vault_value chat_env` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « agents : variables par agent et par chat, coffre et op run ».

### Task 3 : clés DeepSeek et MiniMax

**Files :** Modify `crates/nyris-daemon/src/agents/extra/{dsh.rs,minimax.rs}` (J14k), la page Agents ; Test :
`#[cfg(test)]`.

**Interfaces :**
- Consumes : T2 ; `ExtraAgent` (J14k) ; coffre (J14i).
- Produces :
  - DeepSeek (l. 284) : `agent/dsh/DEEPSEEK_API_KEY` au coffre, posée dans l'environnement du seul `dsh` ; les
    commandes d'identifiants de l'agent (relevées au Step 0) passent par la page, jamais par un fichier en clair ;
  - MiniMax (l. 294) : clé d'API au coffre ; cookies : la valeur collée par l'humain va au coffre
    (`agent/minimax/cookie`), et n'est posée que pour `minimax` ;
  - aucune autre variable n'hérite de ces valeurs.
- [ ] **Step 0 :** nom de variable lu par chaque CLI (documentation publique ; Orca `src/main/deepseek/`,
  `src/main/minimax/`).
- [ ] **Step 1 : tests rouges** : `deepseek_key_only_for_dsh` ; `minimax_cookie_vault_only` ;
  `other_agents_dont_inherit`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 deepseek minimax
  other_agents` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « agents : clés DeepSeek et MiniMax au coffre ».

### Task 4 : cartes de secret

> **Amendement (pré-vol J14, C4)** : `SecretAnswer` (705), branche `value`, porte une valeur de secret : il suit les
> règles de `VaultSet` — garde du bras `vault::require_local_app(conn)` (connexion locale, genre effectif `Desktop` de
> J8a T4, geste humain local ; sinon `vault_app_only`), message ajouté à `skip_debug` dans
> `crates/nyris-protocol/build.rs` avec un `Debug` écrit à la main qui imprime `<secret>`, tampon `zeroize`. Ni le
> téléphone ni la CLI n'envoient de valeur (la CLI ouvre `VaultPrompt`). Tests : `<requête>_value_app_only`,
> `<requête>_debug_redacted`.
>
> **Amendement (pré-vol J14, C4)** : les branches `op_ref` et `refuse` gardent `SCOPE_HUMAN_GESTURE` (un téléphone
> peut y répondre) ; le téléphone montre « Saisissez la valeur sur l'ordinateur » pour la branche `value`.

**Files :** Create `crates/nyris-daemon/src/secrets/request.rs`, `crates/nyris-cli/src/secret.rs`,
`crates/nyris-app/src/chat/secret_card.rs` ; Modify `crates/nyris-cli/src/main.rs` ; Test : `#[cfg(test)]`,
`assert_cmd`.

**Interfaces :**
- Consumes : genre effectif J8a ; terminal de l'agent ; chat de ce terminal (J7) ; T2.
- Produces :
  - `nyris secret request <NOM> --reason "<texte>"` (704) : le démon crée une demande liée au terminal appelant,
    `SecretRequested` → carte dans le chat (« <agent> demande <NOM> : <raison> » ; « Référence 1Password », « Saisir
    une valeur », « Refuser ») ; la CLI attend la réponse (expiration 10 min, `secret_request_expired`) ;
  - réponse (705, geste humain) : `op_ref` → variable `chat/<id>/<NOM>` de genre référence ; `value` → coffre ; refus
    → sortie 1 ;
  - la CLI imprime seulement « <NOM> sera posée dans votre prochain processus » ; le prochain lancement du chat ou de
    l'agent pose la variable (T2) ;
  - la carte est rendue dans la transcription par son nom et son état, jamais avec la valeur ; la saisie est un champ
    masqué ; le choix « Référence 1Password » porte l'avertissement des Global Constraints si le masquage d'`op run`
    n'est pas gardé.
- [ ] **Step 0 :** comment J7 rend une carte d'outil (relevé), pour suivre le même modèle.
- [ ] **Step 1 : tests rouges** : `secret_request_card_emitted` ; `secret_card_agent_sees_name_only` ;
  `secret_value_masked_in_stream` (la valeur, posée puis imprimée par un `echo` de l'agent, sort masquée par le
  `Filter`) ; `secret_answer_needs_gesture` (agent → 3) ; `secret_request_expires` ; `op_ref_warning_shown`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -p nyris-app --
  --test-threads=3 secret_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « chat : cartes de secret ».

### Task 5 : usage OAuth de Claude

**Files :** Create `crates/nyris-daemon/src/usage/claude_oauth.rs` ; Modify `crates/nyris-daemon/src/usage/` (J6d) ;
Test : `#[cfg(test)]` (réponse en fixture, trousseau d'essai).

**Interfaces :**
- Consumes : `net/curl.rs` gardé et config `-K -` (J12h, J14i) ; `usage/readings.rs` (J6d, repli `statusLine`) ;
  magasin de J14i (`keyring_core::mock::Store` en test).
- Produces :
  - lecture de l'élément de trousseau de Claude Code (macOS : par le service et le compte documentés par Claude Code,
    relevés au Step 0 ; Linux : Secret Service ; Windows : son fichier d'identifiants), `SCOPE_LOCAL_ONLY` (706) ; le
    jeton est `Zeroizing`, ajouté au `Filter`, jamais renvoyé au client ;
  - appel du point d'usage OAuth (`api.anthropic.com/api/oauth/usage`, `[undocumented]`) par curl gardé, en-tête par
    `-K -` ; réponse hors forme → `endpoint_shape_changed` (J14k) et repli sur `statusLine` ;
  - refus du système → `claude_keychain_denied`, repli ; la page dit « Toujours autoriser » est gardé au chemin A, et
    redemandé après chaque mise à jour au chemin ad hoc (spec).
- [ ] **Step 0 :** nom de service et de compte de l'élément de Claude Code, d'après sa documentation publique ou le
  source MIT d'Orca (`src/main/rate-limits/`), **sans lire le trousseau du propriétaire**.
- [ ] **Step 1 : tests rouges** : `claude_oauth_parse_fixture` ; `claude_oauth_token_never_logged` ;
  `claude_oauth_fallback_statusline` ; `claude_oauth_local_only` (lien → `local_only`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 claude_oauth` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « usage : usage OAuth de Claude ».

### Task 6 : historique partagé, copie de conversation, bascule automatique

**Files :** Create `crates/nyris-daemon/src/accounts/switch.rs` ; Modify `crates/nyris-daemon/src/usage/accounts.rs`
(J6d), le chat de Codex (J7c) ; Test : `#[cfg(test)]`, `HOME` temporaire.

**Interfaces :**
- Consumes : comptes de J6d (dossiers `CODEX_HOME` isolés, ordre, pause) ; reprise de Codex (J6a, J7c) ; lectures de
  limites (J6d, J14k).
- Produces :
  - « Continuer avec <compte> » (l. 320, l. 269) : copie du fichier de session de Codex dans le dossier du compte cible
    (format inchangé, nom gardé), puis reprise de la session par ce compte ; la source n'est jamais supprimée ;
  - copie de conversation (l. 269) : la même copie, vers un nouveau chat sur le même compte ;
  - bascule automatique (l. 321) : réglage `accounts.autoSwitch` (désactivé) ; à 100 % d'une fenêtre, la session est
    relancée sur le compte suivant de l'ordre de J6d, avec un message dans le chat ; aucun compte libre → rien, et une
    notification.
- [ ] **Step 0 :** emplacement des sessions de Codex dans `CODEX_HOME` (documentation publique, Orca
  `src/main/codex-accounts/`) ; point de reprise de J7c.
- [ ] **Step 1 : tests rouges** : `continue_with_copies_then_resumes` ; `copy_conversation_new_chat` ;
  `auto_switch_off_by_default` ; `auto_switch_next_account` ; `auto_switch_none_free_notifies`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 continue_with
  copy_conversation auto_switch` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « comptes : continuer avec un autre compte, copie, bascule automatique ».

### Task 7 : mises à jour des CLI d'agents

**Files :** Create `crates/nyris-daemon/src/agents/cli_update.rs` ; Modify la page Agents de l'app, la vue des hôtes
du téléphone (J11, l. 650) ; Test : `#[cfg(test)]` (sorties en fixture), faux `npm` et `brew`.

**Interfaces :**
- Consumes : détection de J6a (chemin et version) ; `net::fetch` (J12h) ; `HumanProof` (J11) ; création de terminal.
- Produces :
  - `pub(crate) fn source_of(path: &Path) -> Source { Npm(pkg) | Brew(formula) | SelfUpdate(cmd) | Unknown }` (pur :
    selon le chemin d'installation) ;
  - dernière version : commande de l'agent si elle existe (`claude update --check`, relevée au Step 0), sinon le
    registre npm (`registry.npmjs.org/<pkg>/latest`) ou Homebrew (`formulae.brew.sh/api/formula/<f>.json`) par
    `net::fetch`, une fois par jour ;
  - « Mettre à jour » (708, geste humain) : la commande de mise à jour lancée dans un **terminal visible** ;
    `Unknown` → `agent_cli_update_unknown` ;
  - réglage `agents.cliUpdates` : `notify` (défaut) | `off` ; depuis le téléphone : même requête avec `HumanProof`.
- [ ] **Step 0 :** commandes de vérification et de mise à jour des CLI (documentation publique) ; forme des réponses
  npm et Homebrew.
- [ ] **Step 1 : tests rouges** : `source_of_paths` ; `latest_from_npm_fixture` ; `latest_from_brew_fixture` ;
  `update_runs_in_visible_terminal` ; `update_needs_gesture` (agent → 3) ; `update_from_phone_needs_proof`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 source_of latest_from
  update_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « agents : mises à jour des CLI d'agents ».

### Task 8 : règles d'état locales et thème de Claude

**Files :** Create `crates/nyris-daemon/src/agents/{state_rules.rs,claude_theme.rs}` ; Modify les règles d'état de J6a,
le changement de thème (J1, J14c) ; Test : `#[cfg(test)]`, `HOME` temporaire.

**Interfaces :**
- Consumes : règles intégrées de J6a (schéma relevé au Step 0) ; thème courant de l'app ; écriture marquée de J6b.
- Produces :
  - `state_rules.rs` : `<NYRIS_HOME>/agent-state-rules.json`, même schéma que les règles intégrées ; fusion : une règle
    locale ajoute des motifs ou restreint un motif existant (motif plus long contenant l'intégré) ; tout le reste est
    refusé (`state_rules_invalid`, montré dans la page Agents avec la ligne) ; relu à la modification du fichier
    (l. 260) ;
  - `claude_theme.rs` : réglage `agents.claudeThemeSync` (désactivé) ; au changement de thème de l'app, écrit
    `light`/`dark` dans la configuration de Claude Code (clé relevée au Step 0), entrée marquée, valeur d'origine gardée
    dans `daemon_settings` et rendue à la désactivation (l. 267).
- [ ] **Step 0 :** schéma des règles de J6a ; clé du thème dans la configuration de Claude Code (documentation
  publique).
- [ ] **Step 1 : tests rouges** : `state_rules_only_restrict_or_add` ; `state_rules_error_shown` ;
  `state_rules_reload` ; `claude_theme_sync_marked` ; `claude_theme_restored_on_disable`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 state_rules
  claude_theme` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « agents : règles d'état locales, thème de Claude Code ».

### Task 9 : magasins étrangers

**Files :** Create `crates/nyris-daemon/src/import/foreign.rs` ; Modify le panneau Sessions (J6e, J14k T9) ; Test :
`#[cfg(test)]`, bases en fixture.

**Interfaces :**
- Consumes : la copie instantanée de J14d (import d'Orca : copie de la base, ouverture en lecture) ; sessions de J14k
  T9.
- Produces :
  - sources déclarées : profil de Cursor (base SQLite de son état), base SQLite d'OpenCode, historique du navigateur
    (titres et URL des conversations d'agents web seulement, relevés au Step 0) ;
  - import par `ForeignImport` (709, `SCOPE_LOCAL_ONLY` et geste humain local) : copie instantanée (`VACUUM INTO` sur
    une connexion en lecture seule, ou copie du fichier avec son `-wal`), lecture de la copie, copie effacée ;
    sessions importées en lecture seule dans le panneau (l. 394) ;
  - aucune ouverture en écriture de la base d'origine ; base verrouillée → `foreign_store_busy` (J14k).
- [ ] **Step 0 :** fonction de copie de J14d (nom) ; schémas des bases de Cursor et d'OpenCode (source MIT d'Orca
  `src/main/ai-vault/`, jamais les données du propriétaire).
- [ ] **Step 1 : tests rouges** : `foreign_cursor_fixture` ; `foreign_opencode_fixture` ; `foreign_db_never_written`
  (fichier d'origine en lecture seule : l'import réussit) ; `foreign_import_local_only`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 foreign_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « sessions : import des magasins étrangers ».

### Task 10 : bout en bout, `features.md`, grille, RC

**Files :** Modify `crates/nyris-daemon/tests/` (fichier `agents_vault.rs`), `docs/features.md`, `docs/ux-pass.md`,
`THIRD_PARTY_NOTICES.md` ; Test : la suite complète.

**Interfaces :**
- Consumes : tout le plan.
- Produces : tests de bout en bout ; lignes cochées ; grille ; RC.
- [ ] **Step 1 : tests** : `secret_card_e2e` (agent demande → humain répond → relance → variable posée, valeur absente
  de la transcription et du journal) ; `env_e2e` (agent et chat, coffre et `op run` factice).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (une fois) ; clippy
  du workspace ; clippy Windows du démon.
- [ ] **Step 3 :** grille de J14h (variables, carte de secret, mises à jour des CLI, règles d'état, import) dans
  `docs/ux-pass.md`.
- [ ] **Step 4 :** `docs/features.md` ; commit « agents et coffre : bout en bout, features.md » ; RC par le flux de
  J14a.

### Tâche conditionnelle C : index de recherche des sessions (hors des 10)

Seulement si J14h T8 a écrit « 3 s ou plus » dans `docs/ux-pass.md`. Index plein texte SQLite FTS5 (déjà dans
`rusqlite` si la feature `bundled` l'inclut, relevé au Step 0) sur les transcriptions de J7f et de J14k T9, mis à
jour à l'écriture ; état de l'index dans la page Sessions ; banc de J7f rejoué une fois après. Commit « sessions :
index plein texte ». **Le coordinateur décide de l'ajouter au compte.**

## `docs/features.md` : lignes de J14l

| Ligne | Contenu | Tâche | Après J14l |
|---|---|---|---|
| 257 | Surcharges de lancement par agent | T2 | `[x]` (binaire, commande et arguments par J6a) |
| 260 | Règles d'état, surcharge locale | T8 | `[x]` |
| 261 | Mises à jour des CLI d'agents | T7 | `[x]` |
| 267 | Claude Code (… synchronisation du thème) | T8 | note « thème : J14l » ; `[x]` si le reste est coché |
| 269 | Codex (… copie de conversation) | T6 | note « copie : J14l » ; `[x]` si le reste est coché |
| 284 | Clé DeepSeek | T3 | `[x]` |
| 294 | MiniMax (clé, cookies) | T3 | `[x]` (hooks par J14k) |
| 311 | Usage OAuth de Claude | T5 | `[x]` (« non documenté ») |
| 320 | Historique partagé entre comptes de Codex | T6 | `[x]` |
| 321 | Comptes gérés, bascule automatique | T6 | `[x]` (comptes par J14k) |
| 382 | Variables par chat | T2 | `[x]` |
| 394 | Magasins étrangers | T9 | `[x]` |
| 410 | Cartes de secret | T4 | `[x]` |
| 650 | Mises à jour depuis le téléphone | T7 | **partiel** : CLI d'agents ici, app par J14b |
| 392 | Index de recherche | C | seulement si la tâche C est faite |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Variables et secrets de projet (`projet/<id>/<NOM>`), même `looks_secret` et `resolve` | J14o |
| Identifiants du proxy au coffre, posés par `-K -` | J14p |
| Lecture à voix haute | J14s |
| Tâche C (index), si J14h T8 l'a ouverte | coordinateur |

## Self-review

- **Couverture** : §5.19, point par point. Variables (T2), clés (T3), cartes (T4), OAuth (T5), historique, copie et
  bascule (T6), CLI d'agents (T7), règles d'état et thème (T8), magasins étrangers (T9).
- **Numéros** : dans le bloc de J14l ; `vault.proto` 130–131.
- **Pas de place-holder** : chaque nom tiré d'une documentation (variables, trousseau de Claude, clé du thème) est au
  Step 0, avec l'interdiction de lire les données du propriétaire.
- **Cohérence** : `looks_secret`, `resolve`, `EnvVar`, `SecretRequest` gardent le même nom partout ; J14o les reprend.
