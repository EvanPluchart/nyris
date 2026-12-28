# J14k — Les autres agents : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** voie de parité, deux plans à la fois au plus : **(J14j ∥ J14k) → (J14l ∥ J14m) → (J14n ∥ J14o) →
(J14p ∥ J14t) → …** (spec §7). J14k (12 tâches) part de `j3-projets` après la fusion de J14h et avance à côté de J14j.
Le second fusionné des deux garde les lignes des deux. Numéros, codes, portées et **Global Constraints** de base :
`2026-12-24-j14a-empaquetage-signature.md`. Les six lots (T2 à T7) sont indépendants : un implémenteur par lot, deux en
même temps au plus.

**Goal :** les 44 agents du catalogue de J6a, au-delà de Claude, Codex et omp, ont ce que Claude et Codex ont reçu en
J6 à J8 :
- hooks, transcriptions, reprise, liste des modèles ;
- racines de skills (J8c) et de serveurs MCP (J8d) ;
- lancement ACP et dialecte (J7e).
Le plan ajoute aussi :
- l'extension d'omp, le RPC de Pi et la bascule ⌘⇧J des agents ACP ;
- les sessions des autres agents dans le panneau de J6e, et le passage d'une session à un autre agent ;
- les usages et comptes des autres fournisseurs ;
- les statistiques, la carte d'usage à partager, le flux de statistiques et les sources de quotas déclarées.

**Architecture :**
- **Démon** :
  - un fichier par agent sous `crates/nyris-daemon/src/agents/extra/<id>.rs`, qui remplit les points d'extension de J6b
    (intégration), J6e (sessions), J7e (dialecte ACP), J8c et J8d (racines) ;
  - `usage/providers/<id>.rs` (J6d) pour les usages ;
  - `usage/sources.rs` pour les sources de quotas ;
  - `stats/` pour le flux.
- **Données** : aucune migration. Les sources de quotas vivent dans `daemon_settings` (clé `usage.sources`, JSON). Les
  statistiques d'OpenCode et de Muse alimentent `usage_daily` de J6d (colonne `provider`).
- **App** : la carte d'usage est une image PNG rendue hors écran par gpui, à partir de la page Statistiques de J6d.
- **Fixtures** : `crates/nyris-daemon/tests/fixtures/agents/<id>/`, tirées de la documentation publique ou du dépôt
  public de chaque agent.

**Tech Stack :** Rust 1.100.1, crates du workspace (`rusqlite` pour les bases étrangères, ouvertes en lecture sur une
copie ; `serde_json` ; gpui 0.3 pour la carte). **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) :
- sections : §5.18 entière, §5.25 (garde des destinations de J12) ;
- §7 J14k ;
- §8.2 : J6 l. 271–302 (sauf 284, 294), 310, 313–318, 321 (comptes gérés), 322, 326, 327, 329, 330, 352, 353, 355 ;
  J6e l. 391, 393 ; J7 l. 271–302 (ACP et dialectes), l. 298 et 367 (Pi RPC), ⌘⇧J ; J8 racines de skills et de MCP ;
- §9.

**Sources (MIT) :**
- Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca` : `src/main/<agent>/` pour chaque agent ;
  `src/main/rate-limits/`, `src/main/opencode-usage/`, `src/main/muse-usage/`, `src/main/stats/` ;
  `src/renderer/src/components/stats/` (idée de la carte) ; `src/main/ai-vault/` (passage de session) ;
- T3Code (MIT) pour `apps/server/src/usage/` (sources de quotas, CLIProxyAPI).
La documentation publique de chaque agent fait foi pour les formats. Aucun code GPL n'est lu ; un agent dont seul un
code GPL décrit le format reste « non vérifié en réel » avec sa fixture publique.

**Écart avec la spec §7 :**
- **« ~7 agents par lot ».** Il y a 32 lignes d'agents (l. 271 à 302, moins 284 et 294 qui vont à J14l, moins omp et
  Pi qui vont à T8). Les lots en prennent 5 chacun. Les agents seulement au catalogue (l. 303) reçoivent leurs racines
  de skills et de MCP au lot 6.
- **Comptes et usages `[undocumented]`.** Ce sont des points d'accès non documentés. Chacun est marqué
  « non documenté » dans l'interface, désactivé par défaut et coupé à la première réponse hors forme.

## Numéros (bloc de J14k dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 694 `usage_sources_get` (READ), 695 `usage_source_set` (HUMAN_GESTURE), 696 `usage_source_delete` (CONTROL), 697 `foreign_usage_scan` (LOCAL_ONLY), 698 `agent_accounts_import` (LOCAL_ONLY + geste humain local), 699 `session_handoff` (CONTROL), 700 `stats_feed_get` (READ) | 701 |
| `Response` | 331 `usage_sources`, 332 `session_handoff`, 333 `stats_feed` | 334 |
| `Event` | 133 `usage_sources_changed` | 134 |
| `AppCommand` | aucun | — |
| Champs ajoutés (J0–J13) | 500 `AgentIntegration.unverified` (J6b), 501 `AgentInfo.integration_batch` (J6a, lot qui a livré l'agent) | 502…509 |
| Migration | aucune | — |

Capacité : `agents.extra.v1` (`CAP_AGENTS_EXTRA`). Codes (sortie 1) : `usage_source_invalid`,
`usage_source_refused`, `foreign_store_busy`, `handoff_target_missing`, `endpoint_shape_changed`. Ils s'ajoutent à la
liste de J14a.

## Global Constraints

Toutes celles de J14a, et en plus :
- **Fixtures publiques seulement.** Le format de chaque agent est tiré de sa documentation ou de son dépôt public :
  hooks, transcriptions, dialecte ACP, liste des modèles. La source est citée en tête du fichier `extra/<id>.rs`.
- **« Non vérifié en réel ».** Un agent qu'aucun compte de test n'a fait tourner porte `unverified = true`. La page des
  agents l'affiche, et `docs/features.md` le dit sur sa ligne.
- **Une écriture dans la configuration d'un agent suit J6b** : entrées marquées, retrait exact, jamais une entrée
  d'Orca ni de l'utilisateur. Les tests tournent dans un `HOME` temporaire. Aucun implémenteur ne lit
  `~/Library/Application Support/orca`, `~/.claude`, `~/.codex`, `~/.ssh`, un trousseau ou un identifiant.
- **Données d'un autre programme** (jetons d'un agent, base SQLite d'OpenCode, comptes sauvés d'Antigravity) : lues par
  une requête `SCOPE_LOCAL_ONLY` (règle de J14a), sur une copie instantanée, jamais ouvertes en écriture.
- **Exception nommée à la garde de J12h** : une source de quotas sur la boucle locale n'est admise que si l'humain l'a
  déclarée, source par source. Ce n'est jamais un interrupteur global. Toute autre destination locale reste refusée.
- **Points d'accès non documentés** : désactivés par défaut. Une réponse hors forme coupe la source avec
  `endpoint_shape_changed` ; aucune nouvelle tentative avant le prochain geste.
- **Chaînes au catalogue** (J14g) ; accent unique `#e0a458`, direction « Atelier ».
- **Fin de plan** : grille de J14h sur les écrans neufs, puis une RC.

## Review Focus

1. **Une entrée d'un tiers écrasée dans la configuration d'un agent.** Pour chaque agent : pose puis retrait laissent le
   fichier identique à l'octet près (golden), entrée de l'utilisateur intacte. → T2 à T7 (`<id>_hooks_roundtrip`).
2. **Une boucle locale ouverte trop large.** Une source déclarée sur `127.0.0.1:8317` passe ; une autre source, un
   rafraîchissement d'icône ou un aperçu vers `127.0.0.1` restent refusés. → T11 (`loopback_only_declared_source`).
3. **Un jeton d'un autre agent qui fuit.** Les jetons lus pour un usage sont `Zeroizing`, ajoutés au `Filter` de J13a,
   jamais journalisés ni renvoyés au client. → T10 (`usage_token_never_logged`).
4. **Une base étrangère verrouillée ou modifiée.** La lecture se fait sur une copie (`VACUUM INTO` ou copie de fichier
   avec `-wal`) ; la base d'origine n'est jamais ouverte en écriture. → T9 (`foreign_db_read_on_copy`).
5. **Un passage de session qui exécute un contenu.** La transcription transmise est du texte. L'invite de passage est
   construite par Nyris, montrée, puis envoyée par le geste de l'utilisateur. → T9 (`handoff_text_only`).

---

### Task 1 : contrat `agents.extra.v1`

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14k T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14k' crates/nyris-cli/tests/app_only.txt` vaut 0.

**Files :** Modify `proto/nyris/v1/agents.proto` (section `// J14k`), `proto/nyris/v1/daemon.proto`,
`crates/nyris-daemon/src/{server.rs,agents/mod.rs}`, `crates/nyris-cli/src/output.rs` ; Create
`crates/nyris-daemon/src/agents/extra/mod.rs` ; Test : tests de `nyris-protocol`.

**Interfaces :**
- Consumes : la table de J14a ; `AgentIntegration` (J6b), `AgentInfo` (J6a) ; `(nyris.scope)`.
- Produces :
  - messages :
    - `UsageSource { string id = 1; string name = 2; string url = 3; string kind = 4 /* json | cliproxy */; string
      token_vault = 5; string json_path = 6; bool loopback_declared = 7; bool enabled = 8; }` ;
    - `UsageSourcesGet {}` → `UsageSources { repeated UsageSource sources = 1; }` ;
    - `UsageSourceSet { UsageSource source = 1; }`, `UsageSourceDelete { string id = 1; }` ;
    - `ForeignUsageScan { string tool = 1 /* opencode | muse */; }` → `OperationStarted` ;
    - `AgentAccountsImport { string agent = 1; }` → `OperationStarted` ;
    - `SessionHandoff { string session_ref = 1; string to_agent = 2; }` → `SessionHandoffResult { string prompt = 1;
      string snapshot_path = 2; }` ;
    - `StatsFeedGet { uint64 since = 1; }` → `StatsFeed { repeated StatsEntry entries = 1; }` ;
    - `UsageSourcesChanged {}` ;
  - champs 500 et 501 ;
  - `extra/mod.rs` : `pub(crate) struct ExtraAgent { pub id: &'static str, pub integration: Option<fn(&IntegrationCtx)
    -> …>, pub transcripts: Option<…>, pub models: Option<…>, pub skill_roots: &'static [&'static str], pub mcp_roots:
    &'static [&'static str], pub acp: Option<Dialect>, pub unverified: bool, pub batch: u8 }`. Les types de chaque
    point d'extension sont ceux de J6b, J6e, J7e, J8c et J8d, relevés au Step 0 ; `pub(crate) static EXTRA: &[ExtraAgent]`
    rempli lot par lot ;
  - `CAP_AGENTS_EXTRA` ; 694…700 → `capability_missing` jusqu'à leur tâche ; codes → 1.
- [ ] **Step 0 :** numéros libres ; noms exacts des points d'extension en amont (`grep -n "pub(crate) fn\|pub fn"` dans
  les plans J6b, J6e, J7e, J8c, J8d) ; `AgentIntegration` et `AgentInfo` dans le proto.
- [ ] **Step 1 : tests rouges** : `sensitive_requests_classified` ; `every_request_has_explicit_scope` ;
  `extra_ids_in_catalog` (chaque `ExtraAgent.id` existe dans `CATALOG`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -- --test-threads=3 scope
  extra_ids` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « agents : contrat agents.extra.v1 ».

### Tâches 2 à 7 : six lots d'intégrations

Chaque lot suit la même forme. Pour chaque agent du lot, et pour chaque point d'extension que l'agent offre d'après sa
documentation publique (un point absent est noté « sans objet ») :
- **hooks** : entrées marquées dans son fichier de configuration (J6b), retour vers `nyris hook <id>` ;
- **transcriptions** : lecture pour le panneau de J6e, pour `Db::transcripts_for_dir` de J6d et pour les
  statistiques ;
- **reprise** : `Resume` de J6a ;
- **modèles** : liste par la commande de l'agent ou sa documentation ;
- **racines** : de skills (J8c) et de serveurs MCP (J8d) ;
- **ACP** : lancement et dialecte (J7e), dont les écarts nommés (authentification, `resource_link`).

**Files (par lot) :** Create `crates/nyris-daemon/src/agents/extra/<id>.rs` pour chaque agent,
`crates/nyris-daemon/tests/fixtures/agents/<id>/` ; Modify `agents/extra/mod.rs` (`EXTRA`) ; Test : `#[cfg(test)]` de
chaque fichier, `tests/agents_extra.rs`.

**Interfaces (par lot) :**
- Consumes : T1 ; J6b, J6e, J7e, J8c, J8d.
- Produces : entrées `ExtraAgent` du lot ; tests `<id>_hooks_roundtrip`, `<id>_transcript_fixture`,
  `<id>_models_parse`, `<id>_acp_dialect` (selon les points offerts).

**Steps (par lot) :**
- [ ] **Step 0 :** pour chaque agent, la documentation publique, sa date et la source de la fixture, notées en tête du
  fichier ; Orca `src/main/<agent>/` (MIT) pour le chemin des fichiers ; points sans objet listés.
- [ ] **Step 1 : tests rouges** : les tests du lot ; `HOME` temporaire.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 <ids du lot>` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « agents : lot <n> (<ids>) ».

| Tâche | Lot | Lignes de `features.md` (J6 et J7) | Agents | Points nommés par la spec ou `features.md` |
|---|---|---|---|---|
| **Task 2** | 1 | 271, 272, 273, 274, 275 | Gemini, Antigravity (`agy`), Copilot, Cursor, Grok | Gemini : hooks, ACP, `resource_link`, authentification en code 401 ; Antigravity : hôte ACP, transcriptions (clé d'API → J14l T3) ; Copilot : runtime géré **non repris** (l'agent installé suffit), hooks, import de transcriptions, ACP ; Cursor : modèles ; Grok : transcriptions |
| **Task 3** | 2 | 276, 277, 278, 279, 280 | OpenCode, OpenCode v2, Amp, Auggie, Cline | OpenCode : serveur privé (lancé par le démon sur un port aléatoire de la boucle locale, mot de passe tiré au hasard ; c'est un client, pas une écoute de Nyris), greffon d'état, transcriptions ; v2 : greffon de la TUI ; Amp : greffon d'état ; Auggie, Cline : ACP |
| **Task 4** | 3 | 281, 282, 283, 285, 286 | CodeBuddy, Command Code, DeepSeek `dsh`, Devin, Factory Droid | `dsh` : configuration des modèles ; Devin : liaison de compte ACP ; Droid : compactage |
| **Task 5** | 4 | 287, 288, 289, 290, 291 | Goose, Hermes, Jcode, Kilo Code, Kimi | Hermes : greffon de passerelle, YAML, ACP, transcriptions ; Kimi : runtime géré **non repris** |
| **Task 6** | 5 | 292, 293, 295, 297, (294 partiel) | Kiro, MiMo, Muse, OpenClaude, MiniMax CLI (hooks seulement) | Kiro et Qwen : liste des modèles ; MiniMax : clé et cookies → J14l T3 |
| **Task 7** | 6 | 299, 300, 301, 302, 303 (racines) | Qoder, Qoder CN, Qwen Code, ZCode, agents du catalogue seul | Qoder : confiance du dossier ; ZCode : identifiants du forfait → lus par T10 ; agents du catalogue seul : racines de skills et de MCP seulement |

Règle des runtimes gérés (Copilot, Kimi, Grok) : Nyris ne télécharge ni n'installe un agent. Il lance celui qui est
installé, comme J7e l'a décidé pour omp. Les mises à jour des CLI d'agents sont faites par J14l T7.

### Task 8 : omp (extension), Pi RPC, ⌘⇧J des agents ACP

**Files :** Create `crates/nyris-daemon/src/agents/extra/{omp.rs,pi.rs}`, `crates/nyris-daemon/src/chat/pi_rpc.rs` ;
Modify `crates/nyris-daemon/src/chat/` (J7a : pair JSON-lines), `crates/nyris-app/src/chat/` (bascule ⌘⇧J) ; Test :
`#[cfg(test)]`, fixtures.

**Interfaces :**
- Consumes : pair JSON-lines de J7a et dialectes de J7e ; bascule ⌘⇧J terminal ↔ chat de J7 (relevée au Step 0) ;
  `omp` de J6a et J7e (`--mode acp`).
- Produces :
  - omp : extension de titre et de pré-remplissage posée dans son dossier d'extensions (marquée, retirée exactement) ;
    serveurs MCP et transcriptions (J7e les avait reportés) ;
  - Pi : `pi_rpc.rs`, dialecte JSON-lines du mode RPC de Pi (d'après sa documentation publique), branché sur le pair de
    J7a (l. 298, l. 367) ; extensions de titre et de pré-remplissage ;
  - ⌘⇧J pour tout agent qui a un dialecte ACP : bascule entre son terminal et son chat, la session reprise par l'identifiant
    de J6a.
- [ ] **Step 0 :** documentation publique du mode RPC de Pi et du dossier d'extensions d'omp ; point d'entrée de ⌘⇧J
  (J7).
- [ ] **Step 1 : tests rouges** : `omp_extension_roundtrip` ; `omp_mcp_roots` ; `pi_rpc_fixture_turn` (requête,
  réponse, outil, fin) ; `cmd_shift_j_acp_agents` (gemini, opencode : la bascule existe).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 omp_ pi_rpc
  cmd_shift_j` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « agents : extension d'omp, RPC de Pi, ⌘⇧J des agents ACP ».

### Task 9 : sessions des autres agents (l. 391–393)

**Files :** Modify `crates/nyris-daemon/src/` (sessions de J6e, `Db::transcripts_for_dir` de J6d),
`crates/nyris-app/src/sessions/{mod.rs,panel.rs}` ; Create `crates/nyris-daemon/src/agents/handoff.rs` ; Test :
`#[cfg(test)]`, `tests/agents_extra.rs`.

**Interfaces :**
- Consumes : transcriptions des lots (T2 à T7) ; panneau Sessions de J6e ; recherche de J7f (et la décision de J14h
  T8 sur l'index).
- Produces :
  - le panneau Sessions liste les sessions de chaque agent qui a des transcriptions, par worktree, avec son agent et sa
    date (l. 391) ;
  - les bases d'agents (OpenCode SQLite, par exemple) sont lues sur une copie instantanée (`foreign_db_read_on_copy`) ;
  - `handoff.rs` (bras 699) : `SessionHandoff` construit une invite de passage en texte (résumé des derniers tours,
    fichiers touchés, chemin d'un instantané Markdown de la transcription sous `<data>/handoff/`) ; l'app la montre
    dans le composeur de l'agent cible, et l'utilisateur l'envoie (l. 393) ;
  - recherche plein texte (l. 392) : les transcriptions des autres agents entrent dans la recherche de J7f, avec la
    même décision d'index que J14h T8 (**partiel** : l'index lui-même, s'il est décidé, est fait par J14l).
- [ ] **Step 0 :** décision de J14h T8 écrite dans `docs/ux-pass.md` ; noms du panneau de J6e.
- [ ] **Step 1 : tests rouges** : `sessions_list_other_agents` (fixtures de deux lots) ; `foreign_db_read_on_copy` ;
  `handoff_text_only` (aucune commande dans l'invite ; l'envoi n'est pas fait par le démon) ;
  `handoff_target_missing` ; `search_includes_other_agents`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 sessions_
  foreign_db handoff_ search_includes` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « sessions : autres agents, passage à un autre agent ».

### Task 10 : usages et comptes `[undocumented]`

**Files :** Create `crates/nyris-daemon/src/usage/providers/{mod.rs,cursor.rs,grok.rs,antigravity.rs,copilot.rs,
zcode.rs,opencode_go.rs,…}`, `crates/nyris-daemon/src/agents/accounts_import.rs` ; Modify `crates/nyris-daemon/src/
usage/` (J6d : cadence, recul, `retry-after`, comptes inactifs), la page Comptes de J6d ; Test : `#[cfg(test)]`
(réponses enregistrées dans les fixtures, publiques ou écrites à la main d'après la forme d'Orca).

**Interfaces :**
- Consumes : la cadence et les comptes de J6d ; `net/curl.rs` gardé (J12h) et la config `-K -` (J14i) ; coffre de
  J14i ; `Filter` de J13a.
- Produces :
  - un fournisseur par fichier : URL, en-têtes, forme de réponse, extraction des limites. Lignes : l. 313 Cursor, 314
    Grok, 315 Antigravity et Gemini, 316 Copilot, 317 ZCode et GLM, 318 OpenCode Go (cookie collé, au coffre) ;
  - l. 310 : la cadence de J6d interroge tous les fournisseurs, avec `retry-after` et les comptes inactifs ;
  - jetons : lus depuis le fichier de l'agent par `SCOPE_LOCAL_ONLY`, ou depuis le coffre ; `Zeroizing` ; ajoutés au
    `Filter` ;
  - réponse hors forme → source coupée, `endpoint_shape_changed`, message « Ce service a changé de forme ; usage
    masqué » ;
  - l. 321 : comptes gérés d'autres fournisseurs (OpenCode, Devin, GLM) dans la page Comptes de J6d (dossiers isolés
    comme J6d) ; la bascule automatique est faite par J14l T6 ;
  - l. 322 : comptes sauvés d'Antigravity (`AgentAccountsImport`, « enregistrer le compte courant », « choisir »).
- [ ] **Step 0 :** formes de réponse depuis Orca (MIT) ; aucun appel réel dans les tests.
- [ ] **Step 1 : tests rouges** : `<fournisseur>_parse_fixture` (six) ; `shape_change_disables` ;
  `usage_token_never_logged` ; `undocumented_off_by_default` ; `antigravity_accounts_save_select` (`HOME` temporaire).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 _parse_fixture
  shape_change usage_token undocumented_off antigravity_accounts` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « usage : autres fournisseurs et comptes ».

### Task 11 : statistiques, carte d'usage, flux, sources de quotas

> **Amendement (pré-vol J14, C3)** : le jeton `vault:` d'une source de quotas passe par `refs::resolve` de J14i : un
> nom interne répond `vault_not_found`. Test : `usage_source_internal_vault_refused`.

**Files :** Create `crates/nyris-daemon/src/usage/{sources.rs,foreign.rs}`, `crates/nyris-daemon/src/stats/feed.rs`,
`crates/nyris-app/src/stats/card.rs` ; Modify `crates/nyris-daemon/src/net/guard.rs` (J12h : exception par source),
la page Statistiques de J6d ; Test : `#[cfg(test)]`, `tests/agents_extra.rs`.

**Interfaces :**
- Consumes : `usage_daily` (J6d) ; garde de J12h ; coffre de J14i ; rendu hors écran de gpui (relevé au Step 0).
- Produces :
  - `foreign.rs` (bras 697) : statistiques d'OpenCode (sa base SQLite, sur copie ; l. 326) et de Muse (l. 327) →
    `usage_daily` avec `provider` ;
  - `card.rs` : carte d'usage 1200×630 (tokens, coût estimé, agents, période ; aucun chemin ni nom de projet), rendue
    hors écran en PNG et proposée par « Enregistrer l'image » ou « Copier l'image » (l. 329) ;
  - `feed.rs` (bras 700) : flux des statistiques de session et des rafraîchissements de PR (l. 330) ;
  - `sources.rs` (bras 694 à 696) : source JSON quelconque (URL, chemin JSON des champs, jeton `vault:` ; l. 353) ;
    CLIProxyAPI (l. 352) ; quotas mis en commun entre comptes (l. 355 : somme par fournisseur) ;
  - `guard.rs` : `pub(crate) fn allow_declared_loopback(source_id, url)` ; la garde admet la boucle locale seulement
    pour l'URL exacte d'une source `loopback_declared` déclarée par un geste humain (695 est HUMAN_GESTURE).
- [ ] **Step 0 :** rendu hors écran de gpui 0.3 (`grep -rn "offscreen\|render_to_image" ~/.cargo/registry/src/*/gpui-0.3*`)
  ; sinon la carte est dessinée en SVG puis rastérisée par le crate d'images déjà au lock (`resvg` ou `image`, relevé ;
  sinon décision du coordinateur).
- [ ] **Step 1 : tests rouges** : `opencode_stats_on_copy` ; `muse_stats_fixture` ; `usage_card_no_paths` ;
  `stats_feed_since` ; `json_source_extract` ; `cliproxy_fixture` ; `pooled_quota_sum` ;
  `loopback_only_declared_source` (même hôte, autre port → refusé ; autre source → refusé ; aperçu de lien → refusé) ;
  `source_set_needs_gesture` (agent → 3).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3
  opencode_stats muse_stats usage_card stats_feed json_source cliproxy pooled_quota loopback_only source_set` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « usage : statistiques étrangères, carte, flux, sources de quotas ».

### Task 12 : bout en bout, `features.md`, grille, RC

**Files :** Modify `crates/nyris-daemon/tests/agents_extra.rs`, `docs/features.md`, `docs/ux-pass.md`,
`THIRD_PARTY_NOTICES.md` (Orca, T3Code) ; Test : la suite complète.

**Interfaces :**
- Consumes : tout le plan.
- Produces : tests de bout en bout ; lignes cochées ; grille ; RC.
- [ ] **Step 1 : tests** : `extra_agents_e2e` (un agent par lot : détection, hooks posés, transcription listée,
  reprise) ; `capability_gates_agents_extra`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (une fois) ; clippy
  du workspace ; clippy Windows du démon.
- [ ] **Step 3 :** grille de J14h (page des agents avec « non vérifié en réel », sessions, comptes, statistiques et
  carte, sources de quotas) dans `docs/ux-pass.md`.
- [ ] **Step 4 :** `docs/features.md` (tableau ci-dessous) ; commit « autres agents : bout en bout, features.md » ;
  RC par le flux de J14a.

## `docs/features.md` : lignes de J14k

| Ligne | Contenu | Tâche | Après J14k |
|---|---|---|---|
| 271–283, 285–293, 295, 297, 299–302 | Intégrations des autres agents | T2 à T7 | `[x]`, « non vérifié en réel » sur les lignes concernées |
| 284, 294 | DeepSeek, MiniMax | T4, T6 (hooks) | **partiel** : clés et cookies → J14l |
| 296 | omp | T8 | `[x]` |
| 298, 367 | Pi RPC, pair JSON-lines | T8 | `[x]` |
| 303 | Agents du catalogue seul | T7 | note « racines J14k » |
| 310 | Interrogation de tous les fournisseurs | T10 | `[x]` |
| 313–318 | Usages non documentés | T10 | `[x]` (« non documenté, désactivé par défaut ») |
| 321 | Comptes gérés, bascule automatique | T10 | **partiel** : bascule → J14l |
| 322 | Comptes d'Antigravity | T10 | `[x]` |
| 326, 327, 329, 330 | Statistiques, carte, flux | T11 | `[x]` |
| 352, 353, 355 | Sources de quotas | T11 | `[x]` |
| 391, 393 | Sessions des autres agents, passage | T9 | `[x]` |
| 392 | Recherche plein texte | T9 | **partiel** : index selon J14h T8, fait par J14l |

Reports annotés : J7e « dialectes des autres agents → J14 » et J8 « racines des 40 autres agents → J14 » → « J14k ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Clés DeepSeek et MiniMax, usage OAuth de Claude, bascule automatique de compte | J14l |
| Mises à jour des CLI d'agents (dont ceux à runtime géré) | J14l |
| Agents de J14k sous WSL : même chemin que J14j T11 | J14j (si fusionné après) |
| Index de recherche des sessions, si J14h T8 l'a ouvert | J14l |

## Self-review

- **Couverture** : §5.18. Lots (T2 à T7), omp, Pi et ⌘⇧J (T8), sessions et passage (T9), usages et comptes (T10),
  statistiques, carte, flux et quotas (T11). L'exception de boucle locale est testée source par source.
- **Numéros** : dans le bloc de J14k ; aucune migration.
- **Pas de place-holder** : la liste des agents est fixée par ligne de `features.md` ; les formats viennent de la
  documentation publique, notée au Step 0 de chaque lot.
- **Cohérence** : `ExtraAgent`, `EXTRA`, `allow_declared_loopback`, `handoff.rs` gardent le même nom partout.
