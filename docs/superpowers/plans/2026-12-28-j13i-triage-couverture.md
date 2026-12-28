# J13i — Triage, couverture des capacités, clôture de J13 : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** dernier des neuf plans de J13. J13i (7 tâches) part de `main` après la fusion de **tous** les autres
plans de J13. Il livre le triage (un agent enquête sur un bug de Nyris et rédige l'issue), la liste des capacités et
le test qui garantit que toute méthode du protocole a un verbe de CLI, puis clôt le jalon : cases de
`docs/features.md`, notices, ancienne spec marquée remplacée, bout en bout du jalon.

**Portées (réconciliation du 2026-12-28, spec §12.1).** Chaque tâche de ce plan qui branche une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J13I`), variante par variante selon la table
du §12.1 de la spec, avec sa ligne de `scope_rule_exhaustive` et un cas de `tests/link.rs` (lien `read` : une lecture
permise, une écriture `scope_denied`).

**Goal :** « Signaler un problème de Nyris… » rend un brouillon d'issue filtré, déposé seulement après le clic de
l'humain ; `nyris capabilities --json` liste chaque méthode avec son verbe ; le test de couverture échoue pour une
méthode sans verbe ni exception datée.

**Architecture :**
- **Runtime** : `crates/nyris-runtime/src/capabilities.rs` (table méthode → verbe, portée, geste humain, exceptions
  datées).
- **Démon** : `triage/{mod.rs,bundle.rs,redact.rs}` ; bras 382, 383.
- **CLI** : `crates/nyris-cli/src/{triage.rs,capabilities.rs}`.
- **App** : `triage/{mod.rs,draft.rs}` ; entrée de palette et menu Aide.

**Tech Stack :** Rust 1.100.1, tokio, prost, gpui. Aucun crate neuf. La liste des variantes du `oneof method` est
générée par `build.rs` de `nyris-protocol` depuis le descripteur de `protox` (T3), jamais écrite à la main.

**Spec :** §5.29 en entier ; §5.30 en entier ; §5.4 (rôle `triage`) ; §5.16 (brouillon filtré) ; §5.27 (382, 383, 178,
179) ; §2 (couverture, lignes partielles) ; §8 ; §10 Q7.

**Sources :** T3 Code n'est pas lu (spec) ; forme conçue d'après `docs/features.md` l. 765, 766.

**Écarts du plan avec la spec :** aucun.

## Numéros

Colonne J13i : `Request` 382 `triage_op`, 383 `capability_list` ; `Response` 178 `triage_reply`, 179 `capabilities` ;
capacités `triage.v1`, `capabilities.v1`.

## Global Constraints

**Triage** (§5.29) : dossier `<NYRIS_HOME>/triage/<id>/` ; journaux (2 000 dernières lignes) **passés par le filtre**
puis par le second filtre (chemins personnels → `~`, adresses courriel retirées) ; diagnostics de J8a ; copie peu
profonde des sources au commit en cours, en cache ; chat `triage` (Claude, sinon Codex), lecture seule ; sortie
`BEGIN ISSUE … END ISSUE` ; brouillon filtré, éditable ; « Ouvrir l'issue sur GitHub » = geste humain (`ConfirmHuman`),
`gh issue create --repo EvanPluchart/nyris --title … --body-file …` (dépôt réglable, §10 Q7) ; « rien n'est envoyé
sans clic humain sur le texte final ».
**Couverture** (§5.30) : chaque méthode de `Request` a un verbe ou une exception nommée (flux binaires du terminal,
`AgentHookEvent`, `imessage_*`), les méthodes de J0 à J12 sans verbe en exceptions **datées** avec leur jalon ; table
dans `capabilities.rs` ; `nyris capabilities --json`.
**Machine et tests** : portes de J13a ; faux Claude ; faux `gh` ; faux `git clone` (dépôt local).

## Review Focus

1. **Brouillon sans fuite** : un secret ou un chemin personnel dans les journaux n'arrive ni au chat ni au brouillon.
   → T1 (`bundle_redacted`).
2. **Aucun dépôt sans clic**. → T2 (`file_requires_human`).
3. **Couverture réelle** : la liste des variantes vient du code généré, pas d'une liste écrite à la main. → T3
   (`every_request_method_has_a_cli_verb`).

### Task 1 : dossier de triage

**Files :** Create `crates/nyris-daemon/src/triage/{mod.rs,bundle.rs,redact.rs}` ; Test : `#[cfg(test)]`.
**Interfaces :** `bundle(description) -> TriageDir` (versions, OS, capacités, journaux filtrés deux fois, diagnostics,
sources par `git clone --depth 1 --branch <tag ou commit>` du dépôt public, en cache `<NYRIS_HOME>/cache/nyris-src`) ;
`redact.rs` : `fn personal(text) -> String` (`/Users/<n>`, `/home/<n>`, `C:\Users\<n>` → `~` ; courriels retirés).
- [ ] **Step 1 : tests rouges** : `bundle_redacted` (journal de test avec une valeur du coffre, un chemin personnel, un
  courriel → absents du dossier) ; `sources_cached`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13i : dossier de triage ».

### Task 2 : chat de triage, brouillon, dépôt

**Files :** Modify `triage/mod.rs`, `automations/{profile.rs,broker.rs}` (rôle `Triage`) ; Create
`crates/nyris-cli/src/triage.rs`, `crates/nyris-app/src/triage/{mod.rs,draft.rs}` ; Test : `#[cfg(test)]`.
**Interfaces :** `TriageOp.start` (rend tout de suite ; suivi par `AutomationsChanged{triage}`), `show`, `list`,
`file` (genre effectif app ou `HumanConfirm` de J8a, sinon `confirmation_required`), `discard` ; brouillon lu dans la
réponse finale, filtré, rangé `draft.md` ; app : palette « Signaler un problème de Nyris… », menu Aide, vue du brouillon
éditable, « Ouvrir l'issue sur GitHub », « Copier » ; CLI `nyris triage start|show|list|file`.
- [ ] **Step 1 : tests rouges** : `triage_chat_read_only` (écriture refusée par le courtier) ; `draft_parsed_and_filtered`
  ; `file_requires_human` ; `file_uses_gh_issue_create` (faux `gh` : arguments attendus) ; `triage_by_agent_file_exit_3`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13i : triage ».

### Task 3 : table des capacités et test de couverture

**Files :** Create `crates/nyris-runtime/src/capabilities.rs`, `crates/nyris-cli/src/capabilities.rs` ; Modify
`crates/nyris-protocol/build.rs` (génère `REQUEST_METHODS: &[&str]`, noms des variantes du `oneof method`, depuis le
descripteur de `protox`), `server.rs` (bras 383) ; Test : `crates/nyris-cli/tests/capabilities.rs`.
**Interfaces :** `pub struct Cap { method: &'static str, verb: Option<&'static str>, scope: Scope, human: bool,
exception: Option<Exception { reason_fr, owner_milestone }> }` ; `pub static CAPS: &[Cap]` ; `CapabilityList` rend la
table ; `nyris capabilities [--json]`.
- [ ] **Step 1 : tests rouges** : `every_request_method_has_a_cli_verb` (pour chaque nom de `REQUEST_METHODS` : une
  entrée, avec verbe ou exception ; chaque verbe existe dans l'arbre clap de la CLI, vérifié par `Command::find_subcommand`) ;
  `capabilities_json_shape` ; `no_stale_entries` (une entrée sans méthode → échec).
- [ ] **Step 2 :** → FAIL ; remplir la table (méthodes de J0 à J13 ; exceptions datées pour celles de J0 à J12 qui
  n'ont pas de verbe) ; → PASS. Commit « J13i : liste des capacités et couverture ».

### Task 4 : `docs/features.md`

**Files :** Modify `docs/features.md` (section J13 et lignes de CLI l. 461, 463–467, 469–472, l. 305).
- [ ] **Step 1 :** cocher chaque ligne livrée ; lignes partielles cochées avec leur report (l. 741, 747, 764, spec §2) ;
  lignes `[cloud]` laissées non cochées avec « hors v1 (règle `[cloud]`) » ; ajouter sous « J14 » les reports du §8 de
  la spec (événements GitHub non lus, Lark par QR s'il est reporté, paquet de l'aide iMessage, repli scellé du coffre).
- [ ] **Step 2 :** commit « J13i : cases de features.md ».

### Task 5 : ancienne spec marquée remplacée

**Files :** Modify `docs/superpowers/specs/2026-12-24-j13-bots-automatisations-design.md` et les dix plans
`docs/superpowers/plans/2026-12-24-j13*.md` (une ligne en tête : « Remplacé par … 2026-12-28 … », rien d'autre).
- [ ] **Step 1 :** commit « J13i : ancienne spec J13 marquée remplacée ».

### Task 6 : notices

**Files :** Modify `THIRD_PARTY_NOTICES.md` : relire la section « J13 » remplie par J13a à J13h, compléter (Orca :
liste des fichiers repris, mention « Copyright (c) 2026 Lovecast Inc. », licence MIT ; `keyring`, `tokio-tungstenite`).
- [ ] **Step 1 :** commit « J13i : notices de J13 ».

### Task 7 : bout en bout du jalon (seule)

**Files :** Test : `crates/nyris-daemon/tests/j13.rs`.
- [ ] **Step 1 : test** `e2e_j13` : bot créé et accordé ; connecteur Telegram (faux) appairé ; automatisation du bot sur
  `ci_failed` (faux `gh`) avec `results_to = owner` ; la CI échoue → exécution → réponse filtrée envoyée au
  propriétaire sur Telegram ; un inconnu écrit → carte d'accès ; workflow nocturne → étape `approval` en attente ;
  aucune valeur du coffre dans les journaux.
- [ ] **Step 2 :** portes complètes, porte Windows, `cargo test --workspace`.
- [ ] **Step 3 :** vérification manuelle listée pour le propriétaire (non faite par l'agent) : vraie connexion Telegram,
  vraie connexion Google, iMessage avec l'aide et l'Accès complet au disque, trousseau macOS.
- [ ] **Step 4 :** commit « J13i : bout en bout de J13 ».

## Self-review

- **Couverture** : §5.29 → 1, 2 ; §5.30 → 3 ; §2 lignes partielles → 4 ; §8 → 4, 5 ; §10 Q7 → 2.
- **Types** : `Cap` (T3) ; `TriageDir` (T1) par T2.
- **Review Focus** : trois tests nommés.
- **Proportion** : signatures et assertions.
