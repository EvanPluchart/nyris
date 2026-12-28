# J13h — Workflows durables : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** huitième des neuf plans de J13 (**… (J13g ∥ J13h) → J13i**). J13h (8 tâches) part de `main` après la
fusion de J13c, en parallèle de J13g. Il livre les workflows en TOML : un graphe d'étapes `command`, `agent`, `wait`,
`approval`, accordé et exécuté comme une automatisation, avec reprise après redémarrage et rechargement à chaud.

**Portées (réconciliation du 2026-12-28, spec §12.1).** Chaque tâche de ce plan qui branche une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J13H`), variante par variante selon la table
du §12.1 de la spec, avec sa ligne de `scope_rule_exhaustive` et un cas de `tests/link.rs` (lien `read` : une lecture
permise, une écriture `scope_denied`).

**Goal :** un workflow à trois étapes (commande, agent, validation) accordé dans l'app survit à un arrêt du démon au
milieu et reprend là où il en était ; modifié sur le disque, il redemande l'accord ; un fichier du dépôt n'est jamais
lancé sans accord.

**Architecture :**
- **Runtime** : `crates/nyris-runtime/src/workflow.rs` (schéma, validation pure, erreurs avec ligne et colonne,
  expressions `if`).
- **Démon** : `workflows/{mod.rs,files.rs /* découverte, notify */,engine.rs,steps.rs}` ; `db/workflows.rs` ; chaque
  workflow a une ligne `automations` (`kind = 'workflow'`) qui porte accord, planning, déclencheurs.
- **App** : onglet « Workflows » de la page Automatisations (`automations/workflows.rs`).
- **CLI** : `nyris workflow list|show|validate|grant|run|runs|cancel|retry-step` ; guide `nyris-workflows`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, `toml` 1.2.3 (direct), `notify` 9 (direct), prost, rusqlite, gpui. Aucun
crate neuf.

**Spec :** §4 (workflows) ; §5.25 en entier ; §5.3 (empreinte du fichier, accord) ; §5.5 (forme texte du planning) ;
§5.8 (déclencheurs) ; §5.27 (380, 381, 177, genres `workflow` de 61) ; §5.30 (verbes) ; §11 point 16.

**Sources :** T3 Code n'est pas lu (spec) ; forme conçue d'après `docs/features.md` l. 764.

**Écarts du plan avec la spec :** aucun.

## Carte du parallélisme

| Phase | Voie | Tâches | Fichiers |
|---|---|---|---|
| 1 | seule | 1, 2 | `proto/nyris/v1/automations.proto`, `nyris-runtime/src/workflow.rs` |
| 2 | **D** | 3, 4, 5 | `nyris-daemon/src/workflows/*`, `db/workflows.rs` |
| 3 | **A** + **C** | 6, 7 | app, CLI, guide |
| 4 | seule | 8 | bout en bout |

## Numéros

Colonne J13h : `Request` 380 `workflow_op`, 381 `workflow_run_op` ; `Response` 177 `workflow_reply` ;
`AutomationReply.result` et genres de `AutomationsChanged` 50–69 ; capacité `workflows.v1`.

## Global Constraints

**Fichiers** (§5.25) : `<NYRIS_HOME>/workflows/*.toml` et `.nyris/workflows/*.toml` d'un projet (« du dépôt »,
jamais lancés sans accord) ; rechargement par `notify` ; « toute modification efface l'accord » ; « une exécution en
cours garde la définition copiée à son départ ».
**Forme** : l'exemple TOML de la spec fait foi ; `run` est un `argv`, jamais une chaîne passée au shell ; `input` :
16 Kio de fin de sortie encadrés « Contenu non fiable » ; `if` : `==`, `!=`, `&&`, `||` sur `exit`, `status`,
`approved` ; 50 étapes ; 3 exécutions vivantes par workflow ; `automations.maxLiveRuns` partagé.
**Reprise** : `agent` reprise par son chat ; `command` en cours → `lost` + carte « Relancer l'étape ? » sauf `retry =
"auto"` ; `wait` reprend son échéance ; `approval` reste dans « Besoin de vous ».
**Accord** : « un workflow est une automatisation dont la consigne est un graphe » — accord, pause, « Exécuter
maintenant » par `AutomationOp` sur son automatisation, seule à faire foi.
**Étapes `command`** : environnement du profil fermé, `PATH` capturé à l'accord, sorties 64 Kio gardées.
**Machine et tests** : portes de J13a ; faux Claude ; horloge suspendue.

## Review Focus

1. **Reprise** sans double exécution d'une commande. → T4 (`restart_command_lost_not_rerun`, `retry_auto_reruns`).
2. **Accord** : fichier modifié → accord effacé ; exécution en cours garde sa copie. → T3 (`edit_file_clears_grant`,
   `running_keeps_snapshot`).
3. **Dépôt** : `.nyris/workflows` listé, jamais lancé sans accord. → T3 (`repo_workflow_needs_grant`).
4. **Pas de shell** : `run` en `argv`. → T4 (`command_argv_no_shell`).
5. **Validation** utile : erreur avec ligne et colonne, cycle refusé. → T2 (`cycle_refused`, `error_has_line_col`).

### Task 1 : messages de J13h

**Files :** Modify `proto/nyris/v1/{automations,daemon}.proto` ; Test : `numbers.rs`.
**Interfaces :** (section `// J13h`) `Workflow { id, path, source, name, automation_id, valid, errors, steps }` ;
`WorkflowOp { list = 1; get = 2; validate = 3; }` ; `WorkflowRun { id, workflow_id, run_id, status, steps }`,
`WorkflowStep { step_id, status, attempt, started_at, ended_at, exit_code, output_tail, chat_id }` ; `WorkflowRunOp {
list = 1; get = 2; cancel = 3; retry_step = 4; }` ; `WorkflowReply` ; `daemon.proto` 380, 381, 177.
- [ ] **Step 1 :** `numbers.rs` → FAIL ; implémenter ; → PASS. Commit « J13h : messages des workflows ».

### Task 2 : schéma et validation (runtime, pur)

**Files :** Create `crates/nyris-runtime/src/workflow.rs` ; Test : `#[cfg(test)]`.
**Interfaces :** `pub struct WorkflowDef { name, on: On { schedule: Option<String>, github: Vec<TriggerDef>, manual: bool
}, limits: Limits { max_concurrent: u32, timeout: Duration }, steps: Vec<StepDef> }` ; `StepDef { id, kind: StepKind,
needs: Vec<String>, if_: Option<Expr>, workspace: Option<String>, per_run: bool, run: Vec<String>, timeout: Duration,
retry: Retry, agent, prompt, input: Vec<String>, until, event, question }` ; `pub fn parse(text: &str) ->
Result<WorkflowDef, Vec<WfError>>` (`WfError { line, column, message_fr }`) ; refus : cycle, `needs` inconnu, > 50
étapes, `run` vide, caractères cachés, planning invalide (`schedule::parse`) ; `fn order(def) -> Vec<Vec<&str>>`.
- [ ] **Step 1 : tests rouges** : `example_from_spec_parses` ; `cycle_refused` ; `error_has_line_col` ;
  `if_expr_grammar` ; `fifty_steps_max`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13h : schéma des workflows ».

### Task 3 : fichiers, accord, rechargement

**Files :** Create `crates/nyris-daemon/src/workflows/{mod.rs,files.rs}`, `db/workflows.rs` ; Test : `#[cfg(test)]`.
**Interfaces :** découverte des deux racines ; une ligne `workflows` + une automatisation `kind = workflow` par fichier
valide ; empreinte = fichier entier (spec J13b) ; `notify` → revalidation, accord effacé, carte ; fichier invalide →
listé avec ses erreurs, jamais planifié ; source `repo` marquée « du dépôt ».
- [ ] **Step 1 : tests rouges** : `edit_file_clears_grant` ; `repo_workflow_needs_grant` ; `invalid_listed_not_scheduled`
  ; `running_keeps_snapshot`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13h : fichiers de workflow ».

### Task 4 : moteur et étapes

**Files :** Create `crates/nyris-daemon/src/workflows/{engine.rs,steps.rs}` ; Modify `automations/run.rs` (une
exécution de `kind = workflow` délègue au moteur) ; Test : `#[cfg(test)]`, `crates/nyris-daemon/tests/workflows.rs`.
**Interfaces :** `engine.rs` : à chaque transition, point de reprise (`workflow_steps`) ; étapes prêtes lancées en
parallèle dans la limite ; `if` évalué ; échec → étapes dépendantes `skipped` ; `steps.rs` : `command` (`argv` direct,
`Command::new(run[0])`, environnement du profil fermé, délai, 64 Kio) ; `agent` (chat `Run`, consigne + `input`
encadrés) ; `wait` (échéance ou événement du §5.8 par `triggers`) ; `approval` (carte, « Continuer » / « Arrêter ») ;
reprise au démarrage selon les règles ; `WorkflowRunOp.cancel` (arrête étapes et chats) ; `retry_step`.
- [ ] **Step 1 : tests rouges** : `three_step_happy_path` ; `command_argv_no_shell` (`run = ["echo", "$HOME;x"]` →
  sortie littérale) ; `restart_command_lost_not_rerun` ; `retry_auto_reruns` ; `agent_step_resumes_chat` ;
  `approval_waits_in_needs_you` ; `if_skips_step` ; `max_concurrent_respected`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13h : moteur durable ».

### Task 5 : routage, capacité

**Files :** Modify `server.rs`, `workflows/mod.rs` ; Test : `#[cfg(test)]`.
**Interfaces :** bras 380, 381 ; `mutates_op` (`cancel`, `retry_step` vrais ; lectures fausses) ; `CAP_WORKFLOWS` ;
genres `workflow`, `workflow_run` de `AutomationsChanged`.
- [ ] **Step 1 : tests rouges** : `workflow_ops_mutates_table` ; `hello_announces_workflows`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13h : routage des workflows ».

### Task 6 : onglet Workflows

**Files :** Create `crates/nyris-app/src/automations/workflows.rs` ; Test : `#[cfg(test)]`.
**Interfaces :** onglet de la page : liste (nom, source « vous » / « du dépôt », validité, état d'accord) ; détail :
graphe en liste ordonnée par niveaux (pas de dessin), erreurs avec ligne et colonne (Entrée ouvre le fichier dans
l'éditeur de J9 à la ligne), exécutions avec l'état de chaque étape, « Relancer l'étape », « Annuler ».
- [ ] **Step 1 : tests rouges** : `error_opens_editor_at_line` ; `repo_badge_shown` ; `steps_status_text_not_color_only`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13h : onglet Workflows ».

### Task 7 : CLI et guide

**Files :** Create `crates/nyris-cli/src/workflow.rs`, `crates/nyris-cli/guides/nyris-workflows.md` ; Modify
`main.rs` ; Test : `crates/nyris-cli/tests/workflow.rs`.
**Interfaces :** `nyris workflow list|show|validate <fichier>|grant|run|runs|cancel|retry-step` (`grant`, `run` passent
par `AutomationOp`) ; `validate` sortie 2 avec erreurs JSON ; guide (forme, exemples, règles d'accord, ce qui est
refusé) chargé par le chargeur de J8a.
- [ ] **Step 1 : tests rouges** : `validate_exit_2_json` ; `guide_loaded` ; `grant_by_agent_exit_3`.
- [ ] **Step 2 :** → FAIL ; implémenter ; → PASS. Commit « J13h : CLI et guide des workflows ».

### Task 8 : bout en bout (seule)

**Files :** Test : `crates/nyris-daemon/tests/workflows.rs`.
- [ ] **Step 1 : test** `e2e_workflow_restart` : workflow de l'exemple accordé ; `tests` passe, `analyse` (faux Claude)
  en cours ; arrêt du démon ; redémarrage → `analyse` reprise, `ok` en attente dans « Besoin de vous » ; clic →
  `completed` ; fichier modifié → accord effacé.
- [ ] **Step 2 :** portes ; commit « J13h : bout en bout des workflows ».

## Self-review

- **Couverture** : §5.25 → 2, 3, 4, 6, 7 ; §5.3 → 3 ; §5.5 forme texte → 2 ; §5.8 `wait` → 4 ; §5.27 → 1, 5 ; §5.30
  → 7.
- **Types** : `WorkflowDef` (T2) repris par T3, T4 ; `WorkflowStep` (T1) par T4, T6.
- **Review Focus** : cinq tests nommés.
- **Proportion** : signatures et assertions.
