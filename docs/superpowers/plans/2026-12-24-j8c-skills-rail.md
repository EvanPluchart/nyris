# J8c — Skills et rail d'icônes : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J8 compte cinq plans, **J8a → (J8b ∥ J8c) → (J8d ∥ J8e)** (spec §7). **J8c** (ce plan, 12 tâches)
part de `j3-projets` **après la fusion de J8a**, à côté de J8b (`2026-12-24-j8b-commandes.md`, écrit en parallèle).
Il livre :
- la découverte des skills de Claude (comptes et plugins compris), de `~/.agents/skills`, de Codex et des dépôts
  (racines imbriquées par `git ls-files`) ;
- la classification des copies livrées, les skills livrées `nyris-cli` (renvoi) et `nyris-theme` ;
- l'installation transactionnelle : copie canonique dans `~/.agents/skills`, liens dans la racine de Claude de chaque
  compte, plan à empreinte, remplacement en deux renommages avec reprise, sauvegardes, rien d'Orca touché ;
- `--local` : copie au checkout principal, liens par espace exclus de git par un bloc marqué, retirés avant
  `git worktree remove` ;
- les sources dossier et git (appel `git` gardé, partagé avec J8e), la fraîcheur, la suppression ;
- `nyris skills installed|install|update|rm` (`--approve`, sortie 3) et le fichier `--reference skills` du guide ;
- le rail d'icônes, la page Skills, ses dialogues, « Demander à un agent de faire un thème… ».

**Goal :** à la fin de J8c, `nyris skills install nyris-cli` pose la skill pour Claude (chaque compte) et Codex ;
une skill d'un dossier ou d'un dépôt git ne s'installe que sur `--approve <empreinte>` ou le oui de l'humain ; la page
Skills, ouverte par le rail, liste toutes les skills lues par Claude et Codex ; un agent crée un thème à la demande.

**Architecture :**
- **Protocole** : section `// J8c (skills.v1)` de `proto/nyris/v1/extend.proto` (créé vide par J8a) ; oneofs de
  `daemon.proto` ; capacité `skills.v1` (`CAP_SKILLS`).
- **Runtime** (pur, partagé) : `nyris-runtime/src/bundled_skills.rs` (contenu embarqué, empreintes),
  `nyris-runtime/src/git_source.rs` (appel `git` gardé : URL, arguments, environnement ; J8e le reprend).
- **Démon** : module `skills/` (`roots`, `frontmatter`, `discover`, `watch`, `classify`, `source`, `plan`, `swap`,
  `apply`, `local`), `db/skills.rs`, `git_source.rs` (exécution de l'appel gardé), `projects/exclude.rs` (bloc marqué
  de `info/exclude`, repris par J8d) ; crochets dans `projects/{create.rs,delete.rs}` (J3c).
- **CLI** : `crates/nyris-cli/src/skills_manage.rs`, `guides/nyris-cli/skills.md`.
- **App** : `rail.rs`, `skills/{mod.rs,model.rs,page.rs,install_dialog.rs}`, `theme_agent.rs`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, `yaml-rust2` 0.13 (déjà au démon), `notify`
9 (déjà au démon), `sha2` 0.11, `clap` 4.6.10, `serde_json`, `uuid` 1, CLI `git`, gpui `=0.3.0`, gpui-kit `1.0.0`.
**Aucun crate nouveau** (spec §3).

**Spec :** `docs/superpowers/specs/2026-12-24-j8-skills-mcp-cli-design.md`. Sections utilisées : §2 objectifs 3 et 6 ;
§3 ; §5.1 ; §5.2 « Installer du contenu qui pilote les agents » ; §5.6 ; §5.7 ; §5.8 (`nyris-cli`, `nyris-theme`,
« Un fichier de guide par plan ») ; §5.9 ; §5.14 (rail, page Skills) ; §5.15 (`skill_installs`, `skills.autoUpdateBundled`) ;
§5.16 ligne J8c et codes ; §5.17 ; §5.18 ; §5.20 ; §6 lignes J8c ; §7 « J8c » ; §8 l. 421, 425–427, 454, J4 §8 ;
§9 décisions 2, 5, 8, 9, 18, 24, 26. Contrôle du constructeur : `.superpowers/sdd/j8-spec-builder-check.md` (Q4, Q8, Q9,
Q14, Q15, erreurs de fait §5.6 et §5.7). Plan amont : `2026-12-24-j8a-socle-cli.md` (table des numéros, `consent`,
`ConfirmHuman`, chargeur des guides, `PageOpen`).

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone local donné au dispatch :
`src/main/skills/discovery/{skill-discovery-sources.ts,claude-plugin-skill-sources.ts}`,
`src/shared/skills/installation/skill-install-providers.ts`,
`src/main/skills/bundled-skill-install/{bundled-skill-classification,bundled-skill-folder-swap,bundled-skill-swap-recovery,bundled-skill-target-locks}.ts`,
`skills/orca-cli/SKILL.md` (forme du renvoi), `skills/*/` (noms et textes des skills d'Orca, pour les reconnaître),
`src/renderer/src/components/skills/` (`SkillUsageExamplesSection`). Codex (Apache-2.0, documentation publique déjà
citée par la spec) : `host_roots.rs`, `loader/discovery.rs`, `skills/src/parser.rs`. Chaque fichier qui reprend une
règle le dit dans son en-tête ; notices en tâche 12.

**Écart avec la spec §7 (11 tâches → 12) :** la tâche 4 de la spec (plan et écriture) est coupée en deux : écriture
globale (plan 4) et `--local` (plan 5), qu'un relecteur peut refuser séparément ; le contenu des skills livrées passe en
tâche 3 (la classification en a besoin). Correspondance : plan 1 = spec 1, 2 = 2, 3 = 3 (+ contenu livré de 6), 4 = 4
(global), 5 = 4 (`--local`), 6 = 5, 7 = 6 (sauf contenu), 8 = 7, 9 = 8, 10 = 9, 11 = 10, 12 = 11.

## Numéros de J8c (bloc fixé par J8a, repris tel quel)

| Message ou ressource | J8c | Pris par ce plan | Laissé libre |
|---|---|---|---|
| `Request` (oneof de `daemon.proto`) | 158–165 | 158 `skill_list`, 159 `skill_plan`, 160 `skill_apply` | 161–165 |
| `Response` (oneof) | 80–83 | 80 `skills`, 81 `skill_plan_result`, 82 `skill_applied` | 83 |
| `Event` (oneof) | 26–27 | 26 `skills_changed` | 27 |
| `AppCommand` (`cli.proto`) | 17–18 | aucun : `PageOpen { page: "skills" }` (variante 7 de J8a) suffit | 17–18, réservés, non utilisés |
| Messages créés par J8c (`extend.proto`) | champs 1–19 | chaque message de la section J8c n'emploie que les champs 1–19 | 20–29 de ces messages : J8e (source `plugin`, J8e T7) |
| Migration | aucune | `skill_installs` vient de `0013_extend.sql` (J8a) | — |
| `daemon_settings` | — | `skills.autoUpdateBundled` (absent = vrai), `skills.bundledVersion` | — |
| Capacité | `skills.v1` | `CAP_SKILLS` | — |

Règles de la table J8a : un plan qui manque de place s'arrête et le signale ; J8c n'écrit ni dans `cli.proto`, ni dans
`Status`, `TerminalInfo`, `HelloAck`. Si un numéro est pris à la fusion, la tâche 1 renumérote dans le bloc J8c et met à
jour **cette** table avant tout le reste.

## Fichiers partagés avec J8b et les plans voisins

Règle de la spec §7 : le second plan fusionné garde les lignes des deux et additionne les comptes.

| Fichier | Propriétaire | Ce que J8c y fait |
|---|---|---|
| `proto/nyris/v1/daemon.proto` | J8a | trois lignes de requête, trois de réponse, une d'événement, aux numéros J8c |
| `proto/nyris/v1/extend.proto` | J8a (squelette) | section `// J8c` seulement |
| `nyris-protocol/src/lib.rs`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/server.rs` | J8a | une constante, un bloc `// J8c` de méthodes, trois bras et `CAPABILITIES` |
| `nyris-daemon/src/confirm.rs` | J8a | un bras de `describe` (`SkillApply`) dans un bloc `// J8c` ; J8b a le sien (`// J8b`) |
| `nyris-daemon/src/projects/{shared_files.rs,delete.rs,git.rs}` | J3c | **J8c seul** dans J8 |
| `nyris-daemon/src/projects/create.rs` | J3c | J8c : un appel après `link_shared` dans `create_worktree` ; J8b T2 le modifie aussi : le second fusionné garde les deux |
| `nyris-cli/src/skills.rs`, bras `Skills` de `main.rs` | **J8b** (`get`, `list`, `hide`, forme de la distribution) | quatre variantes dans un bloc `// J8c` de `SkillsCommand`, un bras chacune vers `skills_manage.rs` ; `hide = true` laissé à J8b |
| `nyris-cli/tests/fixtures/agent-context.json` | J8a | régénéré en tâche 7 si `skills` n'est plus caché (J8b fusionné) ; sinon rien ; le second fusionné le régénère et relit le diff |
| `nyris-cli/tests/` | — | J8b crée `skills.rs` et `common/mod.rs` : J8c écrit `skills_manage.rs` et `e2e_skills.rs`, chacun avec son assistant |
| `nyris-app/src/app_command.rs` | J8a | bras `PageOpen` `"skills"` ; J8b ajoute ses variantes 13–16 |
| `nyris-app/src/{view_slot.rs,commands.rs,menus.rs,shell.rs,main.rs}` | J4–J7 | une sorte de vue, des commandes, une région ; décomptes de `every_command_is_wired` additionnés par le second |
| `docs/features.md` | — | l. 421, 425–427 ; l. 454 cochée par J8c seul, en citant « `get`, `list` par J8b » (règle du plan J8b) |
| `THIRD_PARTY_NOTICES.md` | J8a (section Orca) | une sous-liste « J8c » dans la section Orca de J8a (J8b a la sienne) |

## Décisions du plan (la spec les laisse ouvertes ou les précise)

1. **`SkillApply { SkillPlan plan; string digest }`** (la spec écrit `{ digest }`) : `--approve` arrive par un second
   appel de la CLI, parfois après un redémarrage du démon ; le démon refait le plan à partir de ses entrées et compare.
   `plan_changed` porte la nouvelle empreinte (report de J8a) : `Error` n'ayant que `code` et `message`, la CLI refait
   `SkillPlan` et la met dans son erreur.
2. **`--approve` pour tout contenu qui ne vient pas du binaire** : installation **et** mise à jour d'une source dossier
   ou git (la spec ne cite que la mise à jour git ; un dossier relu peut avoir changé). Une skill livrée ne demande
   jamais d'approbation.
3. **Appel `git` gardé** : constructeur pur dans `nyris-runtime` (la « seule fonction » de la spec §5.7), exécuté par le
   démon sur l'exécuteur de J3c. Il pose `GIT_ALLOW_PROTOCOL=https:ssh` (`:file` pour une source locale) :
   `man git` dit que cette variable remplace `protocol.*.allow` (« overriding any existing configuration ») ; héritée
   de l'environnement de l'utilisateur, elle déferait les `-c protocol…` de la spec.
4. **Liens d'espace par `shared_files::link_dir` de J3c** (jonction sous Windows, sans mode développeur) ; liens des
   racines de Claude en copie sous Windows (spec §5.7). Les cibles de lien sont absolues.
5. **Le rail n'a que « Skills » en J8c** ; J8e ajoute « Plugins » (une variante) avec sa page. Une entrée sans page
   serait morte (raison de J4 §8).
6. **Rien n'est lu hors de `NYRIS_HOME` sans demande** : la reprise des remplacements suit un journal dans
   `<NYRIS_HOME>/skills-journal/` ; la mise à jour des copies livrées au démarrage ne vise que les lignes
   `skill_installs` ; les surveillances `notify` partent à la première `SkillList`. Les tests existants du démon, lancés
   sans `HOME` synthétique, ne touchent donc jamais un vrai dossier.
7. **Skill d'Orca** = nom qui commence par `orca-`, nom d'un dossier de `skills/` d'Orca, ou `SKILL.md` dont l'empreinte
   est celle d'une skill d'Orca ; noms et empreintes relevés dans le clone d'Orca (`aa011193`), jamais dans un dossier
   réel. `orchestration` n'a pas le préfixe : seuls le nom et l'empreinte le protègent. `--force` n'y peut rien.
8. **Lien dans le checkout principal** : `<principal>/.claude/skills/<nom>` posé si `<principal>/.claude` est un dossier
   et Claude choisi (Claude, lancé là, ne lit pas `.agents/skills`).
9. **`skills update` sans nom** ne met à jour que les copies livrées `ancienne` ; les sources git ou dossier se mettent à
   jour une par une (`skills update <nom>`), chacune avec son empreinte.
10. **`skill_installs.source`** garde, pour un dossier ou un dépôt git, le JSON `{"location", "reference", "local_git"}`
    (la branche n'a pas de colonne).
11. **`MAX_SCAN_DEPTH = 6`** (profondeur de parcours d'une racine) : `// ponytail:` à recaler sur
    `loader/discovery.rs` de Codex si sa valeur diffère.
12. **`.codex/skills`** est montrée « lue par Codex si le projet est approuvé » : Nyris ne lit pas la confiance de Codex.

## Global Constraints

**Protocole et compatibilité**
- Numéros : la table ci-dessus. Messages du démon en anglais, texte français côté CLI et app.
- Démon sans `skills.v1` : la CLI refuse par `need_cap` (J8a) avec « Ce démon ne gère pas skills.v1 : l'arrêter (nyris
  daemon stop) pour lancer la version installée » ; « l'app masque le rail, les pages et les réglages concernés, avec le
  toast « Démon trop ancien » de J4 §5.3 ».
- « Pas de client HTTP, aucun crate nouveau » ; « Frontmatter des skills : `yaml-rust2` » ; « surveillance des
  dossiers : `notify` » ; « empreintes : `sha2` ». Écritures par la `WriteGate` de J3.

**Où vivent les skills**
- « la skill est écrite une fois dans `~/.agents/skills/<nom>` (portée globale), puis un lien symbolique est posé dans la
  racine de chaque agent choisi qui ne lit pas la canonique (Claude : `~/.claude/skills/<nom>` et la racine de chaque
  compte) » ; Codex lit la canonique. Windows : copie au lieu du lien, notée dans `skill_installs.links`.
- Racines lues : tableau de la spec §5.6 (Claude et ses comptes, plugins de Claude par compte filtrés par
  `enabledPlugins`, `~/.agents/skills`, `$CODEX_HOME/skills`, `.agents/skills` de chaque dossier jusqu'à la racine du
  projet, `.codex/skills`, `.claude/skills` des parents et des imbriquées) ; racines imbriquées « suivies par git
  (`git ls-files` des chemins `*/.claude/skills/*` et `*/.agents/skills/*`) ».
- « `SKILL.md` de 64 Kio au plus » ; champs `name`, `description`, `when_to_use`, `argument-hint`,
  `disable-model-invocation`, `user-invocable` ; « une skill sans `description` est marquée « Ignorée par Codex » ».
- « Surveillance : `notify` sur les racines utilisateur, relecture regroupée (500 ms) ; racines de dépôt lues à
  l'ouverture de la page ou à la demande. »

**Écrire**
- Voisins « `.<nom>.nyris-stage-<ts>` », « `.<nom>.nyris-old-<ts>` » ; « un verrou par chemin, pris dans l'ordre trié » ;
  « une entrée `<nom>` qui est un lien […] est classée `autre`, jamais écrite à travers, remplacée seulement avec
  `--force` » ; « une racine qui est elle-même un lien […] est résolue une fois puis traitée comme réelle » ; « les
  voisins `.orca-*` sont ignorés ».
- Sauvegardes : « `~/.agents/.nyris-skill-backups/<horodatage>` (chemin affiché ; si la sauvegarde est sur un autre
  volume, EXDEV : copie puis suppression) ». « une skill posée par Orca […] n'est jamais touchée ».
- Classification des copies livrées : « `absente`, `à jour`, `ancienne` (empreinte d'une version livrée connue,
  `SKILL.md` seul), `modifiée`, `autre` ; empreinte SHA-256 du texte aux fins de ligne normalisées ».
- `--local` : copie au « `<checkout principal>/.agents/skills/<nom>` » ; liens `.agents/skills/<nom>` dans chaque autre
  espace (et `.claude/skills/<nom>` si l'espace a déjà `.claude/`) ; chemins écrits « dans
  `$GIT_COMMON_DIR/info/exclude` […], dans un bloc marqué `# >>> nyris skills` / `# <<< nyris skills` réécrit en entier
  à chaque changement, de façon idempotente, sans toucher au reste du fichier » ; lignes **sans `/` final** (un lien
  n'est pas un dossier pour git) ; « aucun lien n'est posé là où un fichier suivi ou non suivi existe déjà (l'espace est
  alors marqué « Skill locale non liée : <chemin> occupé ») » ; liens retirés avant `git worktree remove`.
- Appel `git` : « `git -c core.hooksPath=/dev/null -c protocol.allow=never -c protocol.https.allow=always -c
  protocol.ssh.allow=always clone --depth 1 --no-recurse-submodules -- <url> <dossier>`, avec `GIT_LFS_SKIP_SMUDGE=1`
  et `GIT_TERMINAL_PROMPT=0` ; URL `https` ou `ssh` seulement, `file://` et chemin local refusés (`git_url_refused`)
  sauf pour […] une source que l'utilisateur a ajouté comme local, seul cas où l'appel ajoute `-c
  protocol.file.allow=always` » ; plus `GIT_ALLOW_PROTOCOL` (décision 3).
- Contrôles d'une source : « `SKILL.md` présent, nom valide (`[a-z0-9-]`, 64 caractères) et `description` présente
  […], aucun lien qui sort du dossier, aucun fichier spécial, 10 Mio au plus » ; scripts listés en « Cette skill
  contient des scripts que l'agent pourra lancer ».

**Consentement (J8a)**
- Installation ou mise à jour d'un contenu dossier ou git (`--force` compris) : « sans `--approve <empreinte>`, la
  commande montre le plan et sort avec 3 et `plan_approval_required` […] ; `--yes` ne vaut jamais pour ces
  commandes » ; empreinte périmée → `plan_changed`, sortie 3. Humain qui répond : `consent::approve_plan` (J8a T5),
  question dans l'app par `ConfirmHuman` (J8a T9).
- `skills rm` est destructive : `--yes` exigé quand personne ne répond (`confirmation_required`, sortie 3).
- Codes d'erreur de J8c : `skill_invalid`, `skill_conflict`, `skill_foreign`, `plan_changed`, `git_source_failed`,
  `git_url_refused` ; plus `shared_link_left` (J3c) repris pour un chemin de skill occupé à la suppression d'un espace.

**Fraîcheur, interface**
- « pastille « Mise à jour » sur les skills livrées `ancienne` et sur les sources git dont la branche a avancé
  (vérifiée à l'ouverture de la page, `git ls-remote`, au plus une fois par heure) ; réglage `skills.autoUpdateBundled`
  (actif) ».
- « Les lignes du rail ont 36 px, icônes Lucide » ; « L'ambre ne sert qu'au focus, à l'élément du rail actif […] ;
  « Mise à jour » est en texte atténué avec une icône ; l'état ne passe jamais par la seule couleur ». « aucun raccourci
  par défaut » ; commandes de palette « Skills », « Ajouter une skill… », « Demander à un agent de faire un thème… ».

**Machine et tests**
- Tout processus long sous `nice -n 10` ; `cargo … -j 3` ; tests `--test-threads=3` ; au plus deux agents lourds ; aucun
  implémenteur ne lance `nyris-app` ni `Nyris.app` ; aucun processus laissé derrière soi.
- **Tout test ajouté par J8c** qui lance un démon ou la CLI pose `HOME` sur un dossier temporaire, retire
  `XDG_CONFIG_HOME`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME` (ou les pose sous ce dossier), retire les variables de J8a
  (`CLAUDECODE`, `CODEX_SANDBOX*`, `NYRIS_*`) et donne à git une configuration isolée (`test_git::isolated_env` côté
  démon ; `.gitconfig` du `HOME` synthétique côté CLI). Les assistants de J3 à J8a (`tests/common/mod.rs`,
  `tests/cli.rs`) ne sont pas modifiés : la décision 6 suffit à les garder hors des vrais dossiers. Le démon lit
  `HOME` par `std::env::home_dir()`, jamais par la base des comptes du système.
- Jamais lus, ni par un test ni par un implémenteur : les vrais `~/.agents`, `~/.claude`, `~/.codex`,
  `~/Library/Application Support/orca`. Aucun code GPL lu ; aucune commande réseau (sources git : dépôts locaux ajoutés
  comme locaux).

## Review Focus

1. **Une entrée `<nom>` qui n'est pas à Nyris** : lien posé par `npx skills` ou un autre gestionnaire, skill d'Orca sans
   préfixe (`orchestration`). Jamais écrite à travers ; `--force` sauvegarde le lien puis pose la copie, mais ne touche
   jamais Orca ; `skills rm orchestration --yes` → `skill_foreign`. → tâche 4 (`entry_link_never_written_through`,
   `orca_untouched_even_forced`), tâche 6 (`rm_foreign_refused`).
2. **`~/.agents/skills` lui-même lien vers un dépôt de dotfiles** : résolu une fois ; voisins, copie et sauvegarde dans
   le vrai dossier ; aucune écriture hors de lui. → tâche 4 (`root_link_resolved_once`).
3. **Suppression d'un espace qui porte des liens de skill, ou dont l'utilisateur a remplacé un lien par un vrai dossier**
   : le chemin étant exclu, `git worktree remove` l'effacerait sans le signaler. Liens à Nyris retirés d'abord ; tout
   autre contenu à un chemin exclu → `shared_link_left`, rien d'effacé. → tâche 5 (`delete_removes_skill_links_first`,
   `delete_refuses_foreign_at_excluded_path`).
4. **Compte Claude ajouté après une installation globale** : la ligne dit « Non liée : <chemin> » ; « Mettre à jour »
   (ou `skills update <nom>`) pose le lien sans toucher la copie. → tâche 4 (`new_account_gets_link_on_update`).
5. **Environnement git hostile** : `GIT_ALLOW_PROTOCOL` hérité qui permet `ext`, `url.<ext::…>.insteadOf` dans la
   configuration, crochet `post-checkout` de l'utilisateur, URL `-u…`, `ext::…`, `file://` non choisie : refusée ou
   neutralisée, aucune commande lancée. → tâche 6 (`insteadof_ext_blocked`, `user_hook_never_runs`, `url_refusals`).

---

### Task 1 : contrat `skills.v1` (seule)

**Files :** Modify `proto/nyris/v1/{extend.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de
`nyris-protocol/src/lib.rs`, `client.rs`, `server.rs`.

**Interfaces :**
- Consumes : `extend.proto` vide (J8a), `require`, `ClientCaps`, `CAPABILITIES`, `dispatch`, `mutates()`.
- Produces :
  - `extend.proto`, section `// J8c (skills.v1) — champs 1–19 ; 20–29 de chaque message réservés à J8e (source
    plugin)` ; chaînes plutôt qu'enums quand la valeur est un nom (`agent` : `claude`, `codex` ; `scope` d'un
    emplacement : `user`, `repo`, `plugin` ; `scope` d'une installation : `global`, `project`) :
    - `SkillLocation { string agent = 1; string account_id = 2; string root = 3; string scope = 4; string subdir = 5;
      string path = 6; bool via_link = 7; }` (`subdir` : préfixe d'une racine imbriquée, `apps/web` ; vide sinon) ;
    - `SkillInstall { string scope = 1; string project_id = 2; string source_kind = 3; string source = 4; string rev =
      5; string digest = 6; string canonical_path = 7; int64 updated_at = 8; }` ;
    - `enum BundledState { BUNDLED_STATE_NONE = 0; BUNDLED_STATE_ABSENT = 1; BUNDLED_STATE_CURRENT = 2;
      BUNDLED_STATE_OLD = 3; BUNDLED_STATE_MODIFIED = 4; BUNDLED_STATE_OTHER = 5; }` ;
    - `Skill { string name = 1; string description = 2; string when_to_use = 3; string argument_hint = 4; bool
      disable_model_invocation = 5; bool user_invocable = 6; string path = 7; repeated SkillLocation locations = 8;
      string unreadable = 9; bool codex_ignored = 10; string plugin = 11; bool foreign = 12; bool has_scripts = 13;
      repeated string files = 14; repeated string examples = 15; SkillInstall install = 16; BundledState bundled = 17;
      bool update_available = 18; repeated string unlinked = 19; }` (`path` : dossier réel ; `unreadable` : raison,
      vide = lisible ; `plugin` : plugin de Claude qui la gère, lecture seule ; `foreign` : posée par Orca ;
      `unlinked` : chemins où un lien manque ou est occupé) ;
    - `Skills { repeated Skill items = 1; repeated string warnings = 2; bool checking_remote = 3; }` ;
    - `SkillList { string workspace_id = 1; bool check_remote = 2; }` ;
    - `enum SkillOpKind { SKILL_OP_KIND_UNSPECIFIED = 0; SKILL_OP_KIND_INSTALL = 1; SKILL_OP_KIND_UPDATE = 2;
      SKILL_OP_KIND_REMOVE = 3; }` ;
    - `SkillSource { string kind = 1; string location = 2; string reference = 3; bool local_git = 4; }` (`kind` :
      `bundled` (`location` = nom), `folder` (chemin absolu), `git` (URL ou chemin ; `reference` : branche, étiquette
      ou commit ; `local_git` : source ajoutée comme locale) ; `plugin` : J8e, champs 20–29) ;
    - `SkillPlan { SkillOpKind op = 1; repeated string skills = 2; SkillSource source = 3; repeated string agents = 4;
      string scope = 5; string project_id = 6; bool force = 7; }` ;
    - `enum SkillAction { SKILL_ACTION_UNSPECIFIED = 0; SKILL_ACTION_CREATE = 1; SKILL_ACTION_REPLACE = 2;
      SKILL_ACTION_LINK = 3; SKILL_ACTION_COPY = 4; SKILL_ACTION_SKIP = 5; SKILL_ACTION_BACKUP = 6; SKILL_ACTION_UNLINK
      = 7; SKILL_ACTION_DELETE = 8; SKILL_ACTION_EXCLUDE = 9; }` ;
    - `SkillOp { SkillAction action = 1; string skill = 2; string path = 3; string target = 4; string agent = 5; string
      account_id = 6; string reason = 7; string workspace_id = 8; }` (`reason` d'un `SKIP` : `current`, `modified`,
      `other`, `link_elsewhere`, `foreign`, `occupied`, `no_account_home`) ;
    - `SkillPlanResult { repeated SkillOp ops = 1; string digest = 2; repeated string warnings = 3; repeated string
      changed_files = 4; repeated string scripts = 5; string source_rev = 6; }` ;
    - `SkillApply { SkillPlan plan = 1; string digest = 2; }` (décision 1) ; `SkillApplied { repeated SkillOp done = 1;
      string backup_dir = 2; repeated string warnings = 3; }` ; `SkillsChanged {}`.
  - `daemon.proto` : `Request` 158 `skill_list`, 159 `skill_plan`, 160 `skill_apply` ; `Response` 80 `skills`, 81
    `skill_plan_result`, 82 `skill_applied` ; `Event` 26 `skills_changed` ; commentaire de `HelloAck.capabilities`
    pour `skills.v1`.
  - `lib.rs` : `pub const CAP_SKILLS: &str = "skills.v1";`.
  - `client.rs` (bloc `// J8c`, chacune `require(CAP_SKILLS)`) : `skill_list(&self, workspace_id: &str, check_remote:
    bool) -> Result<v1::Skills, ClientError>` ; `skill_plan(&self, plan: v1::SkillPlan) ->
    Result<v1::SkillPlanResult, ClientError>` ; `skill_apply(&self, plan: v1::SkillPlan, digest: &str) ->
    Result<v1::SkillApplied, ClientError>`. `handshake` : `ClientKind::Desktop` annonce `CAP_SKILLS`.
  - `server.rs` : `CAPABILITIES` gagne `CAP_SKILLS` ; `ClientCaps.skills` ; `SkillsChanged` poussé aux seuls clients
    qui l'annoncent ; bras 158–160 → `unsupported` (« not yet ») jusqu'aux tâches 2 et 4 ; 160 dans `mutates()`.
- [ ] **Step 0 : numéros libres.** `grep -nE "= (15[89]|16[0-5]);|= 8[0-3];|= 2[67];" proto/nyris/v1/daemon.proto`
  dans les oneofs → aucun pris. Sinon : renuméroter dans le bloc J8c, mettre à jour la table de ce fichier.
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `skill_messages_roundtrip` (`Skill` à deux `SkillLocation` et une `SkillInstall` ;
    `SkillPlanResult` à trois `SkillOp` ; `SkillApply` portant un `SkillPlan` → décodés à l'identique).
  - `client.rs` : `skill_methods_need_cap` (faux démon sans `skills.v1` → les trois méthodes rendent `unsupported`,
    aucune trame reçue) ; `desktop_announces_skills` (`Desktop` → `Hello.capabilities` contient `skills.v1` ; `Cli` →
    absent).
  - `server.rs` : `hello_ack_announces_skills` ; `client_caps_reads_skills`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p nyris-daemon -- --test-threads=3
  skill_ desktop_announces hello_ack_announces_skills client_caps_reads_skills` → FAIL (types absents).
- [ ] **Step 3 :** écrire la section, les oneofs, la constante, les méthodes et les bras.
- [ ] **Step 4 :** même commande → PASS ; `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`.
- [ ] **Step 5 :** commit « protocole : skills.v1 ».

### Task 2 : démon — découverte, frontmatter, surveillance, `SkillList` (après 1)

**Files :** Create `crates/nyris-daemon/src/skills/{mod.rs,roots.rs,frontmatter.rs,discover.rs,watch.rs}`,
`crates/nyris-daemon/tests/skills.rs` ; Modify `crates/nyris-daemon/src/{server.rs,lib.rs}` ; Test : `#[cfg(test)]` de
`frontmatter.rs`, `roots.rs`, `discover.rs`, `tests/skills.rs`.

**Interfaces :**
- Consumes : comptes de J6d (`Accounts`, `AccountRow { id, provider, home }`, compte `system` = `$HOME/.claude` ou
  `$CODEX_HOME` / `$HOME/.codex`), `projects::git::{git, toplevel, Mode}`, état des espaces (`Projects`), émission
  d'événements de `server.rs`.
- Produces :
  - `frontmatter.rs` : `pub(crate) const SKILL_MD_MAX: u64 = 64 * 1024;` ; `pub(crate) struct Front { pub name:
    Option<String>, pub description: Option<String>, pub when_to_use: Option<String>, pub argument_hint:
    Option<String>, pub disable_model_invocation: bool, pub user_invocable: bool }` (`user_invocable` vrai par
    défaut) ; `pub(crate) fn parse(text: &str) -> Result<Front, String>` (bloc entre une première ligne `---` et la
    `---` suivante, `yaml-rust2` ; sans bloc → tout absent ; YAML illisible → `Err("YAML illisible : <détail>")`) ;
    `pub(crate) fn valid_name(name: &str) -> bool` (`^[a-z0-9-]{1,64}$`).
  - `roots.rs` (en-tête : Orca `skill-discovery-sources.ts`, `claude-plugin-skill-sources.ts` ; Codex `host_roots.rs`) :
    - `pub(crate) struct Account { pub id: String, pub dir: PathBuf }` ; `pub(crate) struct SkillEnv { pub home:
      PathBuf, pub claude: Vec<Account>, pub codex: Vec<Account>, pub nyris_home: PathBuf }` ;
      `SkillEnv::current(accounts: &Accounts, nyris_home: &Path) -> SkillEnv` (`home` = `std::env::home_dir()`) ;
      `SkillEnv::agents_root(&self) -> PathBuf` (`home/.agents/skills`, canonisé s'il existe : résolu une fois).
    - `pub(crate) struct Root { pub path: PathBuf, pub agent: &'static str, pub account_id: String, pub scope:
      &'static str, pub subdir: String, pub plugin: Option<String> }`.
    - `pub(crate) fn user_roots(env: &SkillEnv) -> Vec<Root>` : `agents_root` (`codex`, `user`) ; `<compte>/skills`
      de chaque compte Claude (`claude`) ; `<compte>/skills` de chaque compte Codex (`codex`) ; racines de plugins.
    - `pub(crate) fn plugin_roots(claude_dir: &Path) -> Vec<(String, PathBuf)>` : plugins installés listés dans
      `<dossier>/plugins` (fichier et forme relevés dans Orca `claude-plugin-skill-sources.ts`, fixés par la fixture
      du test), gardés si `<dossier>/settings.json` `enabledPlugins.<clé>` vaut `true` ; `<installation>/skills`.
    - `pub(crate) async fn repo_roots(workspace: &Path) -> Vec<Root>` : `top` = `toplevel(workspace)` (hors git :
      `workspace` seul) ; pour chaque dossier de `workspace` à `top` : `.claude/skills` (`claude`, `repo`),
      `.agents/skills` (`codex`, `repo`), `.codex/skills` (`codex`, `repo`, décision 12) ; racines imbriquées :
      `git ls-files -z -- ':(glob)**/.claude/skills/**/SKILL.md' ':(glob)**/.agents/skills/**/SKILL.md'` lancé dans
      `workspace` (`Mode::Read`), préfixe non vide → racine `<préfixe>/.claude/skills` ou `.agents/skills`,
      `subdir = <préfixe>`.
  - `discover.rs` :
    - `pub(crate) const MAX_SCAN_DEPTH: usize = 6;` (décision 11) ;
    - `pub(crate) fn scan(roots: &[Root]) -> (Vec<v1::Skill>, Vec<String>)` : parcours de chaque racine jusqu'à
      `MAX_SCAN_DEPTH` ; dossiers dont le nom commence par `.` sautés (voisins `nyris-stage`, `nyris-old`, `.orca-*`,
      sauvegardes) ; un dossier qui contient `SKILL.md` est une skill et n'est pas descendu ; liens de dossier suivis,
      chemins canoniques déjà vus sautés (boucles) ; racine absente sautée en silence, illisible → avertissement
      « Racine illisible : <chemin> » ; skills regroupées par chemin canonique, une `SkillLocation` par racine qui la
      voit (`via_link` si atteinte par un lien) ; `SKILL.md` > 64 Kio → `unreadable` « SKILL.md dépasse 64 Kio » ;
      erreur de `parse` → sa raison ; nom (`name` du frontmatter, sinon nom du dossier) invalide → « Nom invalide :
      <nom> » ; `codex_ignored` = `description` absente ; `plugin` repris de la racine ; `files` (chemins relatifs,
      200 au plus) ; `has_scripts` = fichier exécutable ou sous `scripts/`. Lu en `spawn_blocking`.
  - `watch.rs` : `pub(crate) fn start(roots: Vec<PathBuf>, on_change: impl Fn() + Send + 'static) -> Watcher`
    (racine présente : récursive ; absente : son parent, non récursif) ; relecture regroupée 500 ms.
  - `skills/mod.rs` : `pub(crate) struct SkillsService` (dans `State`) : `list(&self, workspace_id: &str, check_remote:
    bool) -> Result<v1::Skills, v1::Error>` (racines utilisateur + racines de dépôt de l'espace donné ; espace inconnu
    → `not_found`) ; surveillance démarrée à la première `list` ; après une relecture différente, `SkillsChanged`.
    Les tâches 3, 4 et 6 complètent les champs `bundled`, `foreign`, `install`, `unlinked`, `update_available`.
  - `server.rs` : bras 158.
  - `tests/skills.rs` : assistant `SkillHome` (dossier temporaire ; `home/` ; démon lancé par le test avec `HOME`,
    `NYRIS_HOME`, `test_git::isolated_env`, `write_test_seams` de J8a, `XDG_CONFIG_HOME`, `CLAUDE_CONFIG_DIR`,
    `CODEX_HOME` retirés ; connexion `Desktop`), repris par les tâches 4 à 6.
- [ ] **Step 1 : tests rouges** :
  - `frontmatter.rs` : `fields_read` (les six champs ; `user-invocable: false` → faux) ; `no_frontmatter_is_empty` ;
    `broken_yaml_reason` (`Err` qui commence par « YAML illisible ») ; `name_rules` (`a-b1` → vrai ; `A`, `a_b`,
    65 caractères → faux).
  - `discover.rs` (dossiers temporaires) : `oversize_is_unreadable` (64 Kio + 1) ; `missing_description_codex_ignored` ;
    `depth_and_hidden` (skill à profondeur 3 trouvée, à 7 absente ; `.x.nyris-stage-1/SKILL.md` et
    `.orca-old/SKILL.md` absents) ; `dir_link_loop_terminates` (a → b → a) ; `linked_skill_one_row` (`<compte>/skills/x`
    lien vers `agents_root/x` → un `Skill`, emplacements `claude` et `codex`).
  - `roots.rs` : `plugin_skills_filtered` (fixture à deux plugins installés, un seul dans `enabledPlugins` → ses seules
    skills, `plugin` posé, portée `plugin`) ; `each_account_root` (deux comptes Claude → deux racines, `account_id`) ;
    `nested_roots_by_ls_files` (dépôt temporaire : `apps/web/.claude/skills/x/SKILL.md` suivi → `subdir` `apps/web` ;
    même chemin non suivi → absent) ; `parents_up_to_top` (espace dans un sous-dossier du dépôt → `.agents/skills` du
    sous-dossier et de la racine).
  - `tests/skills.rs` : `skill_list_reads_synthetic_home` (`home/.agents/skills/a` et `home/.claude/skills/b` → deux
    éléments, aucun chemin hors du dossier du test dans `locations`) ; `skills_changed_after_write` (après une
    `SkillList`, `home/.agents/skills/c/SKILL.md` écrit → `SkillsChanged` en moins de 3 s, relu avec `c`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 fields_read no_frontmatter
  broken_yaml name_rules oversize missing_description depth_and dir_link linked_skill plugin_skills each_account
  nested_roots parents_up skill_list_reads skills_changed` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « démon : découverte des skills de Claude, de Codex et des dépôts ».

### Task 3 : skills livrées, empreintes, classification, skills d'Orca (après 2)

**Files :** Create `crates/nyris-runtime/src/bundled_skills.rs`, `crates/nyris-runtime/skills/nyris-cli/SKILL.md`,
`crates/nyris-runtime/skills/nyris-theme/SKILL.md`, `crates/nyris-daemon/src/skills/classify.rs` ; Modify
`crates/nyris-runtime/src/lib.rs`, `crates/nyris-daemon/src/skills/{mod.rs,discover.rs}` ; Test : `#[cfg(test)]` de
`bundled_skills.rs`, `classify.rs`.

**Interfaces :**
- Consumes : `frontmatter::parse`, `scan` (tâche 2), `crates/nyris-ui/themes/atelier.json` (J1), format `ThemeSet` de
  gpui-kit et règle de contraste de J1 (`nyris-ui/src/contrast.rs`).
- Produces :
  - `bundled_skills.rs` (en-tête : Orca `bundled-skill-classification.ts`) :
    - `pub struct BundledSkill { pub name: &'static str, pub files: &'static [(&'static str, &'static str)], pub
      examples: &'static [&'static str], pub past: &'static [&'static str] }` (`past` : empreintes `text_digest` du
      `SKILL.md` de chaque version livrée avant celle-ci ; vide en J8c ; qui change un `SKILL.md` y ajoute l'empreinte
      de l'ancien) ;
    - `pub static BUNDLED: &[BundledSkill]` : `nyris-cli` (`SKILL.md`) ; `nyris-theme` (`SKILL.md`, `atelier.json` =
      `include_str!("../../nyris-ui/themes/atelier.json")`, jamais une copie) ; `pub fn find(name: &str) ->
      Option<&'static BundledSkill>` ;
    - `pub fn text_digest(text: &str) -> String` (`\r\n` et `\r` seul → `\n`, SHA-256 hexadécimal) ;
    - `pub fn tree_digest(files: &[(String, bool, Vec<u8>)]) -> String` (triés par chemin `/` ; pour chacun
      `<chemin>\0<x|->\0<longueur>\0<octets>`, texte UTF-8 aux fins de ligne normalisées ; `bool` = exécutable).
  - `skills/nyris-cli/SKILL.md` (texte fixé, forme d'Orca `skills/orca-cli/SKILL.md`) :

    ```markdown
    ---
    name: nyris-cli
    description: Pilote Nyris depuis le shell (espaces, terminaux, onglets, diffs, agents, skills). À utiliser dès que l'utilisateur parle de Nyris, d'un espace ou d'un worktree Nyris, ou demande d'ouvrir, de lister ou de lancer quelque chose dans Nyris.
    ---
    # nyris-cli

    1. La CLI est `$NYRIS_CLI` si la variable est posée, sinon `nyris`.
    2. Avant la première commande, lisez le guide de la version installée : `<cli> skills get nyris-cli`.
    3. Suivez le guide ; il renvoie aux fichiers `--reference` pour les skills, les serveurs MCP et les plugins.
    ```

    Exemples : « Liste les espaces de ce projet », « Ouvre le diff de README.md dans Nyris sans changer d'onglet ».
  - `skills/nyris-theme/SKILL.md` (`name: nyris-theme`, `description` : créer un thème d'app Nyris) : format
    `ThemeSet` de gpui-kit, renvoi à `atelier.json` à côté (exemple complet), jetons, règle de contraste de J1, « le
    dossier courant est le dossier des thèmes que Nyris surveille », un fichier par thème avec ses variantes claire et
    sombre. Exemple : « Crée un thème sombre bleu nuit, accent cuivre ».
  - `classify.rs` :
    - `pub(crate) enum Class { Absent, Current, Old, Modified, Other, Foreign }` ;
    - `pub(crate) fn classify(entry: &Path, b: &BundledSkill, row_digest: Option<&str>) -> Class` (ordre : Orca →
      `Foreign` ; absente → `Absent` ; entrée qui est un lien → `Other` ; `tree_digest` égal à celui de `b` → `Current` ;
      `row_digest` égal au `tree_digest` du disque (copie posée par Nyris, intacte, d'une autre version : un
      `atelier.json` changé ne touche pas le `SKILL.md`) → `Old` ; `text_digest` du `SKILL.md` dans `b.past` → `Old` ;
      ligne `skill_installs` livrée (`row_digest` posé) → `Modified` ; sinon `Other`) ;
    - `pub(crate) const ORCA_SKILL_NAMES: &[&str]` et `pub(crate) const ORCA_DIGESTS: &[&str]` : noms des dossiers de
      `skills/` du clone d'Orca à `aa011193` et `text_digest` de leurs `SKILL.md` (décision 7) ; `pub(crate) fn
      is_orca(name: &str, skill_md: Option<&str>) -> bool` ;
    - `pub(crate) fn read_tree(dir: &Path) -> io::Result<Vec<(String, bool, Vec<u8>)>>` (sans suivre de lien).
  - `discover.rs` : `foreign` = `is_orca` ; `bundled` posé pour une entrée de `agents_root` qui porte le nom d'une skill
    livrée ; `examples` = ceux de `BUNDLED` pour une skill livrée.
- [ ] **Step 1 : tests rouges** :
  - `bundled_skills.rs` : `crlf_same_digest` ; `tree_digest_order_and_exec` (ordre d'entrée sans effet ; bit
    exécutable change l'empreinte) ; `current_not_in_past` ; `nyris_cli_stub_points_to_guide` (texte contient
    `$NYRIS_CLI` et `skills get nyris-cli`).
  - `classify.rs` : `classify_states` (absente ; à jour ; `ancienne` par un `BundledSkill` de test dont `past` contient
    l'empreinte du `SKILL.md` posé ; `modifiée` avec ligne et texte changé ; `autre` sans ligne) ;
    `intact_copy_with_changed_asset_is_old` (ligne dont `digest` égale le disque, `SKILL.md` courant, autre
    `atelier.json` que celui du binaire → `Old`) ; `entry_link_is_other` (lien vers une copie à jour → `Other`) ; `orca_by_prefix_name_digest` (`orca-x` ;
    `orchestration` ; dossier renommé `y` qui porte le `SKILL.md` d'une skill d'Orca → `Foreign`) ;
    `bundled_frontmatter_valid` (chaque `SKILL.md` de `BUNDLED` passe `parse`, `name` égal et valide, `description`
    présente).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -- --test-threads=3 crlf_ tree_digest
  current_not nyris_cli_stub classify_ entry_link_is orca_by bundled_frontmatter` → FAIL.
- [ ] **Step 3 :** implémenter ; relever `ORCA_SKILL_NAMES` et `ORCA_DIGESTS` dans le clone d'Orca.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « skills livrées nyris-cli et nyris-theme, classification des copies ».

### Task 4 : démon — plan, empreinte, écriture globale, remplacement et reprise (après 3)

**Files :** Create `crates/nyris-daemon/src/skills/{source.rs,plan.rs,swap.rs,apply.rs}`,
`crates/nyris-daemon/src/db/skills.rs` ; Modify `crates/nyris-daemon/src/{skills/mod.rs,db.rs,server.rs,lib.rs}` ;
Test : `#[cfg(test)]` de `source.rs`, `plan.rs`, `swap.rs`, `tests/skills.rs`.

**Interfaces :**
- Consumes : `SkillEnv`, `Root` (tâche 2), `BundledSkill`, `classify`, `is_orca`, `read_tree`, `tree_digest` (tâche 3),
  `skill_installs` (J8a `0013`), `Db::setting_get` / `setting_put` (J5e), `WriteGate` (J3).
- Produces :
  - `db/skills.rs` : `pub struct LinkRec { pub path: String, pub kind: String, pub agent: String, pub account_id:
    String, pub workspace_id: String }` (`kind` : `link`, `copy` ; JSON de la colonne `links`) ; `pub struct
    SkillInstallRow { pub id: i64, pub name: String, pub scope: String, pub project_id: Option<String>, pub
    source_kind: String, pub source: String, pub rev: Option<String>, pub digest: String, pub canonical_path: String,
    pub links: Vec<LinkRec>, pub installed_at: i64, pub updated_at: i64 }` ; `Db::skill_installs(&self) ->
    rusqlite::Result<Vec<SkillInstallRow>>`, `skill_install_put(&self, row: &SkillInstallRow)` (insère ou remplace sur
    la clé unique de J8a), `skill_install_delete(&self, id: i64)`. `digest` = `tree_digest` du contenu posé ; `source`
    : nom (livrée) ou JSON de la décision 10.
  - `source.rs` : `pub(crate) struct SourceSkill { pub name: String, pub files: Vec<(String, bool, Vec<u8>)>, pub
    scripts: Vec<String>, pub digest: String }` ; `pub(crate) const SOURCE_MAX: u64 = 10 * 1024 * 1024;` ;
    `pub(crate) fn bundled(name: &str) -> Result<SourceSkill, v1::Error>` (inconnue → `not_found`) ;
    `pub(crate) fn read_folder(dir: &Path, wanted: &[String], default_name: &str) -> Result<Vec<SourceSkill>,
    v1::Error>` (`SKILL.md` à la racine → une skill, nom par défaut `default_name` ; sinon chaque sous-dossier, et chaque
    `skills/*`, qui contient `SKILL.md` ; `wanted` filtre, nom absent → `skill_invalid` ; contrôles des Global
    Constraints, chacun `skill_invalid` avec sa raison ; scripts = exécutables et fichiers sous `scripts/`).
  - `plan.rs` :
    - `pub(crate) struct Platform { pub links: bool }` (`Platform::CURRENT` = `cfg!(unix)`) ;
    - `pub(crate) struct Planned { pub ops: Vec<v1::SkillOp>, pub warnings: Vec<String>, pub scripts: Vec<String>,
      pub changed_files: Vec<String>, pub source_rev: String, pub source_digest: String }` ;
    - `pub(crate) fn canonical_actions(class: Class, force: bool) -> &'static [v1::SkillAction]` (table pure :
      `Absent` → `CREATE` ; `Current` → `SKIP current` ; `Old` → `REPLACE` ; `Modified`, `Other` → `SKIP` ou, avec
      `force`, `BACKUP` puis `CREATE` ; `Foreign` → `SKIP foreign`, `force` ou non). Une source dossier ou git suit la
      même table, la classe tirée de la ligne (`skill_installs`) : contenu intact (égal à `row.digest`) → `REPLACE`
      (ou `SKIP current` s'il égale la source) ; changé → `Modified` ; sans ligne → `Other` ;
    - `pub(crate) fn plan(req: &v1::SkillPlan, src: &[SourceSkill], env: &SkillEnv, rows: &[SkillInstallRow],
      platform: Platform) -> Result<Planned, v1::Error>` (lit le disque, n'écrit rien ; `scope` `global` ici,
      `project` en tâche 5, `REMOVE` en tâche 6). Pour chaque skill, triées par nom : l'opération de la copie
      `agents_root/<nom>`, puis, si `claude` est choisi, pour chaque compte Claude trié : dossier du compte absent →
      `SKIP no_account_home` ; `<compte>/skills/<nom>` absent → `LINK` (ou `COPY` si `!platform.links`) ; notre lien →
      `SKIP current` ; copie notée et intacte → `REPLACE` ; lien ailleurs → `SKIP link_elsewhere` ; dossier réel →
      `SKIP other` ; avec `force`, ces deux derniers → `BACKUP` puis `LINK` ; Orca → `SKIP foreign`. Racine de compte
      qui est un lien : résolue une fois. `claude` sans `codex` → avertissement « Codex et les autres agents qui lisent
      ~/.agents/skills la verront aussi ». Scripts → avertissement exact des Global Constraints.
    - `pub(crate) fn digest(req: &v1::SkillPlan, p: &Planned) -> String` : `req.agents` et `req.skills` triés et sans
      doublon (aussi par `plan`, avant tout usage : `--agent codex --agent claude` = l'ordre inverse), puis SHA-256 de
      `req` encodé, puis de chaque
      opération encodée dans l'ordre du plan, de `source_digest` et de `source_rev`. Aucune opération ne porte
      d'horodatage, de nom de voisin `nyris-stage`/`nyris-old`, de dossier de sauvegarde ni de dossier temporaire
      (`BACKUP.target` vide ; le dossier est choisi à l'écriture).
  - `swap.rs` (en-tête : Orca `bundled-skill-folder-swap`, `-swap-recovery`, `-target-locks`) :
    - `pub(crate) struct Fs { pub rename: fn(&Path, &Path) -> io::Result<()> }` (`Fs::REAL` = `std::fs::rename` ; les
      tests injectent une panne ou `ErrorKind::CrossesDevices`) ;
    - `pub(crate) struct Journal` (`<NYRIS_HOME>/skills-journal/<uuid>.json` : `{ target, stage, old, phase }`) :
      `begin(&self, target, stage, old) -> io::Result<Entry>` (phase `staging`, écrite avant de remplir le voisin),
      `ready(&self, &mut Entry)`, `done(&self, Entry)` ;
    - `pub(crate) fn sibling(target: &Path, tag: &str, ts: u64) -> PathBuf` (`<parent>/.<nom>.nyris-<tag>-<ts>`) ;
    - `pub(crate) fn place_dir(fs: &Fs, j: &Journal, target: &Path, fill: impl FnOnce(&Path) -> io::Result<()>) ->
      io::Result<()>` : `begin` ; voisin `stage` rempli ; `ready` ; cible présente → renommée en `old` ; `stage` →
      cible ; `old` supprimé ; `done` ;
    - `pub(crate) fn recover(fs: &Fs, j: &Journal) -> Vec<PathBuf>` : `staging` → `stage` supprimé ; `ready` : cible
      absente et `stage` là → mis en place ; cible absente, `stage` absent, `old` là → `old` remis ; cible là → `old` et
      `stage` restants supprimés ; entrée retirée ;
    - `pub(crate) fn backup(fs: &Fs, entry: &Path, root: &Path, stamp: &str) -> io::Result<PathBuf>` (`<root>/<stamp>/
      <nom>`, `root` = `home/.agents/.nyris-skill-backups` ; renommage, `CrossesDevices` → copie (liens copiés comme
      liens) puis suppression) ;
    - `pub(crate) struct PathLocks` : `async fn lock(&self, paths: Vec<PathBuf>) -> Vec<OwnedMutexGuard<()>>` (triés,
      sans doublon). `// ponytail:` verrous internes au démon ; Orca ou un autre gestionnaire qui écrit au même instant
      n'est pas arrêté.
  - `apply.rs` :
    - `pub(crate) async fn plan(state: &State, req: v1::SkillPlan) -> Result<v1::SkillPlanResult, v1::Error>`
      (matérialise la source, `plan`, `digest`) ;
    - `pub(crate) async fn apply(state: &State, req: v1::SkillApply) -> Result<v1::SkillApplied, v1::Error>` : refait
      le plan ; empreinte différente → `plan_changed` (« plan changed since approval »), rien d'écrit ; sinon
      `WriteGate`, `PathLocks` sur tous les chemins du plan, opérations dans l'ordre (`CREATE`, `REPLACE`, `COPY` par
      `place_dir` ; `LINK` par `std::os::unix::fs::symlink` vers la copie, parents créés ; `BACKUP` par `backup`, un
      seul horodatage local `AAAAMMJJ-HHMMSS` par écriture) ; ligne `skill_installs` écrite (`links` : liens et copies
      posés, plus ceux d'avant encore à leur place) ; `SkillsChanged` ; `backup_dir` rendu s'il y en a un.
    - `pub(crate) async fn startup(state: &State)` (au démarrage du démon) : `recover` ; puis si
      `skills.autoUpdateBundled` n'est pas `false` et `skills.bundledVersion` ≠ `CARGO_PKG_VERSION` : pour chaque ligne
      `source_kind = bundled`, plan `UPDATE` (agents tirés de ses `links`), écrit seulement si le plan n'a ni `BACKUP`
      ni `SKIP modified` ; `skills.bundledVersion` posé. Base neuve → rien lu hors de `NYRIS_HOME` (décision 6).
  - `SkillsService::list` remplit `install` (ligne dont `canonical_path` égale le chemin), `bundled`, et `unlinked`
    (comptes Claude dont le lien manque pour une skill installée avec Claude).
  - `server.rs` : bras 159, 160 (`mutates`).
- [ ] **Step 1 : tests rouges** :
  - `source.rs` : `source_checks` (sans `SKILL.md` ; nom `A_b` ; sans `description` ; lien vers `/etc/hosts` ; fifo ;
    10 Mio + 1 → chacun `skill_invalid` avec sa raison) ; `scripts_listed` (`scripts/run.sh` et un fichier exécutable
    → listés).
  - `plan.rs` (HOME temporaire) : `fresh_install_ops` (Claude et Codex, deux comptes Claude → `CREATE` puis deux
    `LINK`) ; `windows_copies` (`Platform { links: false }` → `COPY`) ; `canonical_table` (chaque `Class` × `force`) ;
    `digest_stable_and_sensitive` (deux fois → égal ; un octet de la source → différent ; agents changés →
    différent ; mêmes agents dans l'autre ordre → égal) ; `digest_ignores_time_and_temp_paths` (même source copiée dans deux dossiers temporaires, plans faits
    à deux instants → même empreinte) ; `entry_link_never_written_through` (`agents_root/x` lien vers un autre dossier
    → `SKIP other` ; `force` → `BACKUP` puis `CREATE`, aucun chemin d'opération sous la cible du lien) ;
    `link_elsewhere_needs_force` ; `orca_untouched_even_forced` (`orchestration` au texte d'Orca, `force` → `SKIP
    foreign`) ; `root_link_resolved_once` (`home/.agents/skills` lien vers `home/dotfiles/skills` → chemins des
    opérations sous `dotfiles/skills`) ; `missing_account_home_skipped` ; `new_account_gets_link_on_update` (ligne
    liée au compte A ; compte B ajouté → `UPDATE` : `SKIP current` pour la copie, `LINK` pour B).
  - `swap.rs` : `place_new_and_replace` ; `crash_between_renames_recovers_forward` (second renommage en panne → `old`
    là, cible absente, voisin prêt → `recover` → nouvelle copie en place, `old` parti) ; `crash_before_ready_undone`
    (phase `staging` → voisin supprimé, cible intacte) ; `old_without_new_restored` ; `backup_crosses_devices`
    (`CrossesDevices` → copié puis supprimé, un lien copié reste un lien) ; `locks_sorted_no_deadlock` ({a, b} et
    {b, a} en parallèle → les deux finissent).
  - `tests/skills.rs` (`SkillHome`, deux comptes Claude, source dossier) : `skills_install_links` (canonique et liens
    dans les deux comptes ; contenu modifié à la main → plan `UPDATE` → `SKIP modified` ; `force` → copie dans
    `home/.agents/.nyris-skill-backups/<horodatage>/`, chemin dans `backup_dir` ; `home/.agents/skills/orca-x` jamais
    touché, même forcé) ; `plan_changed_on_edit` (source modifiée entre `SkillPlan` et `SkillApply` → `plan_changed`,
    rien d'écrit) ; `skills_swap_recovery` (journal et voisins posés dans les deux états, démon relancé → reprise dans
    les deux sens) ; `fresh_db_touches_nothing` (démon lancé sur un `HOME` qui contient `.agents/skills/.x.nyris-
    stage-1` sans journal → intact après le démarrage).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 source_checks scripts_listed
  fresh_install windows_copies canonical_table digest_ entry_link_never link_elsewhere orca_untouched root_link
  missing_account new_account place_new crash_ old_without backup_crosses locks_sorted skills_install plan_changed_on
  skills_swap fresh_db` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de J3 à J8a du démon verts.
- [ ] **Step 5 :** commit « démon : installation des skills, plan à empreinte, remplacement repris au démarrage ».

### Task 5 : démon — `--local` : checkout principal, bloc `info/exclude`, liens des espaces (après 4)

**Files :** Create `crates/nyris-daemon/src/projects/exclude.rs`, `crates/nyris-daemon/src/skills/local.rs` ; Modify
`crates/nyris-daemon/src/projects/{shared_files.rs,create.rs,delete.rs,mod.rs}`,
`crates/nyris-daemon/src/skills/{plan.rs,apply.rs}` ; Test : `#[cfg(test)]` de `exclude.rs`, `shared_files.rs`,
`local.rs`, `tests/skills.rs`.

**Interfaces :**
- Consumes : `shared_files::{link_dir, our_link, unlink_shared}` (J3c), `git::common_dir`, `create_worktree` et son
  vecteur `warnings` (J3c), `delete::{settled, remove}` (J3c), `CheckoutRow` (checkout principal du projet), `plan`,
  `apply` (tâche 4).
- Produces :
  - `exclude.rs` (repris par J8d avec `name = "mcp"`) : `pub(crate) fn rewrite_block(text: &str, name: &str, lines:
    &[String]) -> String` (bloc `# >>> nyris <name>` … `# <<< nyris <name>` retiré puis remis en fin, lignes triées sans
    doublon ; aucune ligne → pas de bloc ; reste du texte identique octet pour octet, saut de ligne final ajouté avant
    le bloc s'il manque) ; `pub(crate) fn read_block(text: &str, name: &str) -> Vec<String>` ; `pub(crate) async fn
    set_block(checkout: &Path, name: &str, lines: &[String]) -> Result<(), v1::Error>` (`common_dir` + `info/exclude`,
    `info/` créé, fichier temporaire voisin puis renommage).
  - `shared_files.rs` (J3c) : `pub(crate) fn link_is_ours(worktree: &Path, rel: &str, source: &Path) -> Option<bool>`
    (corps actuel d'`our_link`, qui devient `under(primary, rel)` puis cet appel) ; `pub(crate) fn unlink_one(worktree:
    &Path, rel: &str, source: &Path) -> bool` (corps de la boucle d'`unlink_shared`, qui l'appelle) ; `under` et
    `through_link` passent `pub(crate)`. Aucun comportement de J3c ne change ; les chemins de skill n'entrent jamais
    dans `nyrisSharedLinks`.
  - `local.rs` :
    - `pub(crate) fn rels(name: &str) -> [String; 2]` (`.agents/skills/<nom>`, `.claude/skills/<nom>`) ; lignes
      d'exclusion = `/` + chaque `rel`, sans `/` final.
    - Règles de `plan` en `scope = "project"` (`project_id` requis, sinon `invalid_argument`) : principal = checkout
      principal du projet ; `<principal>/.agents/skills/<nom>` suivi par git (`git ls-files --error-unmatch`) →
      `skill_conflict` (« tracked by git ») ; sinon table de la tâche 4 sur les lignes `project` de ce projet ;
      `EXCLUDE` (chemin : `info/exclude`) dès que le bloc change ; `<principal>/.claude/skills/<nom>` → `LINK` vers la
      copie si `<principal>/.claude` est un dossier et Claude choisi (décision 8) ; pour chaque espace vivant du projet
      autre que le principal : `.agents/skills/<nom>` → `LINK` ; `.claude/skills/<nom>` → `LINK` si `.claude` y est un
      dossier et Claude choisi ; chemin déjà pris (fichier suivi ou non, dossier, lien) → `SKIP occupied`, `force` sans
      effet, avertissement « Skill locale non liée : <chemin> occupé ». Ordre d'écriture : `EXCLUDE` (bloc = toutes les
      skills de projet du dépôt après l'opération), copie, liens par `shared_files::link_dir` (décision 4).
    - `pub(crate) async fn link_new_workspace(db: &Db, project_id: &str, primary: &Path, ws: &Path, ws_id: &str) ->
      Vec<String>` (chaque ligne `project` du projet : liens posés comme ci-dessus ; chemin pris → avertissement
      `skill_link_occupied` ; `links` des lignes mis à jour).
    - `pub(crate) fn foreign_at(primary: &Path, ws: &Path, excluded: &[String], tracked: &[String]) ->
      Option<String>` (chemin exclu présent dans `ws`, **non suivi** (`tracked` : sortie de `git ls-files -z -- <rels>`
      dans `ws`), qui n'est pas `link_is_ours(ws, rel, <principal>/.agents/skills/<nom>) == Some(true)` ; un contenu
      suivi n'est pas exclu et `git worktree remove` le protège déjà) ;
      `pub(crate) fn unlink_workspace(primary: &Path, ws: &Path, excluded: &[String]) -> Vec<String>` (nos liens
      retirés par `unlink_one`, dossiers `.agents/skills` et `.agents` vides retirés).
  - `create.rs` : dans `create_worktree`, après `link_shared`, `warnings.extend(local::link_new_workspace(…))`.
  - `delete.rs` : `settled` refuse aussi `shared_link_left` (« <rel> is excluded for a Nyris skill but is not its link:
    nothing deleted ») par `foreign_at` sur `read_block(info/exclude, "skills")` ; `remove` appelle
    `unlink_workspace` juste après `unlink_shared` ; si `git worktree remove` échoue, ces liens sont reposés comme les
    liens partagés ; après la suppression, les `LinkRec` de l'espace sont retirés des lignes.
- [ ] **Step 1 : tests rouges** :
  - `exclude.rs` : `block_idempotent` (deux écritures → texte identique) ; `rest_untouched` (lignes avant et après le
    bloc, une ligne CRLF ailleurs → gardées octet pour octet) ; `empty_removes_block` ; `lines_without_trailing_slash`.
  - `shared_files.rs` : tests de J3c inchangés et verts ; `link_is_ours_other_source` (`.claude/skills/x` vers
    `<principal>/.agents/skills/x` → `Some(true)` ; vers ailleurs → `Some(false)`).
  - `tests/skills.rs` (`SkillHome`, dépôt avec un worktree W1) : `skills_local_main_checkout` (installation `project`
    Claude et Codex → copie au principal, liens dans W1 ; seconde skill → bloc à quatre lignes triées, identique après
    une réécriture ; W2 créé par `WorkspaceCreate` → liés ; dans le principal, W1 et W2 : `git status --porcelain`
    vide, puis `git add -A` et `git diff --cached --name-only` vides) ; `occupied_path_not_linked` (fichier non suivi
    à `<W2>/.claude/skills/x` avant l'installation → pas de lien, `Skill.unlinked` le contient, fichier intact) ;
    `local_canonical_tracked_conflict` ; `delete_removes_skill_links_first` (`WorkspaceDelete` de W2 → réussi, copie
    intacte, aucun lien pendant) ; `delete_refuses_foreign_at_excluded_path` (lien de W1 remplacé par un dossier avec
    un fichier → `shared_link_left`, W1 toujours là, fichier intact) ; `delete_ok_when_tracked_at_excluded_path`
    (branche de W3 qui suit `.agents/skills/<nom>` → pas de lien, suppression de W3 réussie).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 block_ rest_untouched
  empty_removes lines_without link_is_ours skills_local occupied_path local_canonical delete_removes delete_refuses
  delete_ok_when shared_files` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; `tests/worktrees.rs` et `tests/projects.rs` de J3c verts.
- [ ] **Step 5 :** commit « démon : skills locales au checkout principal, liens par espace exclus de git ».

### Task 6 : sources git, mise à jour, fraîcheur, suppression, résumé de confirmation (après 5)

**Files :** Create `crates/nyris-runtime/src/git_source.rs`, `crates/nyris-daemon/src/git_source.rs` ; Modify
`crates/nyris-runtime/src/lib.rs`, `crates/nyris-daemon/src/projects/git.rs` (`command` et `exec` passent
`pub(crate)`, seul changement), `crates/nyris-daemon/src/skills/{source.rs,plan.rs,apply.rs,mod.rs}`,
`crates/nyris-daemon/src/confirm.rs` (un bras) ; Test : `#[cfg(test)]` de `git_source.rs` (runtime), `plan.rs`,
`confirm.rs`, `tests/skills.rs`.

**Interfaces :**
- Consumes : `projects::git::{command, exec, Mode::Fetch}`, `read_folder`, `plan`, `apply`, `local::*`, `swap::*`,
  `confirm::describe` (J8a T9).
- Produces :
  - runtime `git_source.rs` (en-tête : contrôle Q8, spec §5.7 ; repris par J8e) :
    - `pub enum Origin { Remote, Local }` ; `pub struct GitCall { pub args: Vec<String>, pub operands:
      Vec<OsString>, pub env: Vec<(&'static str, &'static str)> }` ;
    - `pub fn check_url(url: &str, origin: Origin) -> Result<(), String>` : `Remote` accepte `https://` sans
      identifiants, `ssh://`, et la forme `[utilisateur@]hôte:chemin` (hôte sans `/`) ; refuse le vide, un `-` initial,
      `::` n'importe où, `ext:`, `file://`, `http://`, `git://`, un chemin local, un caractère de contrôle ; `Local`
      accepte en plus un chemin absolu et `file://` ;
    - `pub fn check_ref(r: &str) -> bool` (`[A-Za-z0-9._/-]{1,200}`, sans `-` initial ni `..`) ;
    - `pub fn clone(url: &str, reference: Option<&str>, dest: &Path, origin: Origin) -> Result<GitCall, String>` :
      `args` = `-c core.hooksPath=/dev/null -c protocol.allow=never -c protocol.https.allow=always -c
      protocol.ssh.allow=always` (+ `-c protocol.file.allow=always` en `Local`) `clone --depth 1
      --no-recurse-submodules` (+ `--branch <ref>`) ; `operands` = `[url, dest]` (passés après `--` par `command`) ;
      `env` = `GIT_LFS_SKIP_SMUDGE=1`, `GIT_TERMINAL_PROMPT=0`, `GIT_ALLOW_PROTOCOL=https:ssh` (`https:ssh:file` en
      `Local`) ;
    - `pub fn ls_remote(url: &str, reference: &str, origin: Origin) -> Result<GitCall, String>` ; `pub fn
      fetch_sha(sha: &str, origin: Origin) -> Result<GitCall, String>` (pour J8e ; `sha` de 40 ou 64 hexadécimaux).
      Amendement (pré-vol J8, C3) : forme fixée, seule étape de fetch de J8e (`init_fetch` la reprend) : `args` = le
      même préfixe `-c` que `clone` puis `fetch --depth 1 --no-tags --no-recurse-submodules` ; `operands` =
      `["origin", sha]` ; même `env` ; `sha` mal formé → `Err` ; test `fetch_sha_shape`.
  - démon `git_source.rs` : `pub(crate) const SOURCE_TIMEOUT: Duration = Duration::from_secs(120);` ;
    `pub(crate) async fn run(cwd: &Path, call: GitCall) -> Result<String, v1::Error>` (`command(cwd, args, operands,
    Mode::Fetch)`, `env` posé après, `exec` ; délai ou échec → `git_source_failed` avec la première ligne de stderr) ;
    `pub(crate) struct TempSrc(PathBuf)` (`<NYRIS_HOME>/tmp/src-<uuid>`, 0700, effacé au `Drop`) ; `pub(crate) async
    fn clone_to(url: &str, reference: Option<&str>, origin: Origin, nyris_home: &Path) -> Result<(TempSrc, String),
    v1::Error>` (URL ou référence refusées → `git_url_refused` ; rend le dossier et le commit de `HEAD`).
  - `source.rs` : `pub(crate) async fn materialize(src: &v1::SkillSource, wanted: &[String], state: &State) ->
    Result<(Vec<SourceSkill>, String, Option<TempSrc>), v1::Error>` (`bundled`, `folder`, `git` : clone puis
    `read_folder`, nom par défaut = dernier segment de l'URL sans `.git`, `rev` = commit).
  - Mise à jour d'une source git ou dossier : `UPDATE` relit la source de la ligne (décision 10) ; `changed_files` =
    fichiers ajoutés `+ <chemin>`, retirés `- <chemin>`, changés `~ <chemin>` entre la copie posée et la source, triés.
  - Fraîcheur : `SkillList.check_remote` lance en tâche de fond, une à la fois, un `ls_remote` par ligne git non vérifiée
    depuis une heure (instants gardés en mémoire) ; `update_available` = commit distant ≠ `row.rev` ; `checking_remote`
    pendant ; `SkillsChanged` à la fin. Copie livrée `Old` → `update_available`.
  - `REMOVE` dans `plan` : skill d'Orca → `skill_foreign` (« installed by Orca ») ; skill vue seulement dans une racine
    de plugin → `skill_foreign` (« managed by Claude Code plugin <nom> ») ; ligne de Nyris → `UNLINK` de chaque lien
    noté qui est encore le nôtre (sinon `SKIP link_elsewhere`), `DELETE` de la copie (renommée en voisin `old` puis
    effacée), `EXCLUDE` en portée projet ; sans ligne, dossier réel d'une racine utilisateur → `BACKUP` ; nom inconnu →
    `not_found`.
  - `confirm.rs`, bloc `// J8c` : bras `Method::SkillApply(a) => Some(skills::describe(a, project_name))` ; `pub(crate) fn
    describe(a: &v1::SkillApply, project: Option<&str>) -> String` (pur) : « Installer « <noms> » depuis <source> pour
    <Claude et Codex> (<globale | projet « <nom> »>) ; empreinte <12 premiers signes> » ; « Mettre à jour … » ;
    « Supprimer … ».
    Amendement (pré-vol J8, C6) : `SkillPlan.skills` vide veut dire « toutes les skills du dossier » et la requête ne
    porte pas le résultat. `SkillsService` garde les résumés des 32 derniers plans par empreinte (10 min), posés par
    `skill_plan` ; le bras lit `a.digest` et prend les noms, agents et portée du plan gardé ; absent → résumé tiré des
    seuls champs de la requête (« toutes les skills du dossier » si `skills` est vide) et de l'empreinte ; jamais
    `None`. L'application refait le plan et compare l'empreinte, donc un résumé gardé n'approuve rien d'autre ; test
    `describe_uses_cached_plan` (plan fait → noms du plan ; empreinte inconnue → résumé de la requête).
- [ ] **Step 1 : tests rouges** :
  - runtime : `url_refusals` (`-uevil`, `--upload-pack=x`, `ext::sh -c x`, `file:///tmp/r` et `/tmp/r` en `Remote`,
    `http://h/r`, `git://h/r`, `https://u:p@h/r`, `a::b` → `Err` ; `https://h/o/r`, `git@h:o/r`, `ssh://h/r` → `Ok` ;
    `/tmp/r` et `file:///tmp/r` en `Local` → `Ok`) ; `clone_call_shape` (préfixe d'`args` exact, `--branch` après
    `clone`, trois variables ; `Local` ajoute `protocol.file.allow=always` et `https:ssh:file`) ; `ref_rules` (`-x`,
    `a..b`, vide → faux).
  - `plan.rs` : `remove_ops` (ligne globale liée à deux comptes → deux `UNLINK` puis `DELETE` ; un lien remplacé par
    l'utilisateur → `SKIP link_elsewhere`) ; `remove_unmanaged_backs_up`.
  - `confirm.rs` : `describe_skill_apply` (noms, agents, « globale », 12 signes d'empreinte).
  - `tests/skills.rs` : `skills_git_source` (dépôt local ajouté comme local ; installation → copie posée, `rev` =
    commit ; commit amont → `SkillList { check_remote: true }` → `SkillsChanged` puis `update_available` ; plan
    `UPDATE` → `changed_files == ["+ notes.md", "~ SKILL.md"]` ; écriture → contenu et `rev` neufs) ;
    `user_hook_never_runs` (configuration git isolée avec `core.hooksPath` vers un `post-checkout` qui écrit un
    témoin → installation réussie, témoin absent) ; `insteadof_ext_blocked` (démon lancé avec
    `GIT_ALLOW_PROTOCOL=ext:file:https:ssh` hérité et `url."ext::sh -c touch% <témoin>".insteadOf = "https://evil.test/"`
    dans la configuration isolée → installation de `https://evil.test/r` → `git_source_failed`, témoin absent) ;
    `remote_file_url_refused` (`file://…` sans `local_git` → `git_url_refused`) ; `rm_foreign_refused` ;
    `rm_removes_links_then_copy`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-daemon -- --test-threads=3 url_refusals
  clone_call ref_rules remove_ describe_skill skills_git user_hook insteadof remote_file rm_ fetch_sha_shape
  describe_uses_cached` → FAIL (deux derniers filtres : Amendement (pré-vol J8, C3, C6)).
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests de `projects/git.rs` (J3c) verts.
- [ ] **Step 5 :** commit « skills : sources git gardées, mise à jour, fraîcheur, suppression ».

### Task 7 : CLI — `nyris skills installed|install|update|rm`, guide `--reference skills` (après 6)

**Files :** Create `crates/nyris-cli/src/skills_manage.rs`, `crates/nyris-cli/guides/nyris-cli/skills.md`,
`crates/nyris-cli/tests/skills_manage.rs` ; Modify `crates/nyris-cli/src/skills.rs` (bloc `// J8c`), bras `Skills` de
`crates/nyris-cli/src/main.rs` (seulement si J8b n'est pas fusionné : voir « Fichiers partagés ») ; Test :
`#[cfg(test)]` de `skills_manage.rs`, `tests/skills_manage.rs`.

**Interfaces :**
- Consumes : `Failure`, `need_cap`, `within` (J8a T5), `consent::{human, approve, confirm, YesArg,
  ApproveArg}` (J8a T5, `approve` et `confirm` de J8a T9 — Amendement (pré-vol J8, C1)), `select::{WorkspaceArg, workspace}` (J8a T6), méthodes de la
  tâche 1, `guide::check_command` (J8a T11).
- Produces :
  - `SkillsCommand`, bloc `// J8c` :
    - `Installed { #[command(flatten)] workspace: WorkspaceArg, #[arg(long, value_parser = ["claude", "codex"])]
      agent: Option<String>, #[arg(long = "check-updates")] check_updates: bool }` (« Skills lues par Claude et
      Codex ») ;
    - `Install { name: Option<String>, #[arg(long, value_name = "DOSSIER")] from: Option<PathBuf>, #[arg(long,
      value_name = "URL")] git: Option<String>, #[arg(long = "git-local", value_name = "CHEMIN")] git_local:
      Option<PathBuf>, #[arg(long = "ref", value_name = "RÉF")] reference: Option<String>, #[arg(long = "skill")]
      skills: Vec<String>, #[arg(long = "agent", value_parser = ["claude", "codex"])] agents: Vec<String>, #[arg(long)]
      local: bool, #[command(flatten)] workspace: WorkspaceArg, #[arg(long)] force: bool, #[command(flatten)] approve:
      ApproveArg }` (groupe requis : exactement un de `name`, `--from`, `--git`, `--git-local` ; `name` = skill
      livrée ; agents par défaut `claude` et `codex`) ;
    - `Update { names: Vec<String>, #[arg(long)] local: bool, #[command(flatten)] workspace: WorkspaceArg,
      #[arg(long)] force: bool, #[command(flatten)] approve: ApproveArg }` ;
    - `Rm { name: String, #[arg(long)] local: bool, #[command(flatten)] workspace: WorkspaceArg, #[command(flatten)]
      yes: YesArg }`.
    `--local` → `scope = "project"`, `project_id` de l'espace choisi (`select::workspace`).
  - `skills_manage.rs` : `pub(crate) async fn run(cmd: SkillsCommand, json: bool) -> Result<(), Box<dyn Error>>`
    (bras J8c ; `need_cap(CAP_SKILLS)`) ; `pub(crate) fn plan_text(r: &v1::SkillPlanResult) -> String` (une ligne par
    opération : « créer », « lier », « copier », « remplacer », « sauter (<raison en français>) », « sauvegarder »,
    « délier », « supprimer », « exclure de git » ; puis avertissements, scripts, fichiers changés, « Empreinte :
    <empreinte> »).
    Flux d'`install` et d'`update <nom>` :
    - source livrée : `skill_plan` puis `skill_apply` avec son empreinte, sans question ;
    - dossier ou git : `--approve <e>` → `skill_apply(plan, e)` directement ; `plan_changed` → `skill_plan` refait et
      `Failure plan_changed` (sortie 3) avec `extra` `digest` (la nouvelle) et `ops` ; sans `--approve` →
      `skill_plan`, puis `consent::approve(conn, None, human, &Method::SkillApply(SkillApply { plan, digest }), digest,
      plan_text, ask_stdin)` (Amendement (pré-vol J8, C1)) : un humain répond → question (app d'abord, action
      `SkillApply { plan, digest }`), oui → `skill_apply` ; personne → `plan_approval_required`, sortie 3,
      `extra` `digest` et `ops`, le plan dans le message texte.
    - `update` sans nom : plan `UPDATE` de chaque copie livrée `ancienne`, écrite ; puis une ligne « Mise à jour
      disponible : <nom> (nyris skills update <nom>) » par source git ou dossier dont `update_available` est vrai.
    - `rm` (Amendement (pré-vol J8, C1) : le plan d'abord, pour que l'action confirmée existe) : plan `REMOVE` ;
      `--yes` → `skill_apply` avec son empreinte ; sinon `consent::confirm(conn, human, &Method::SkillApply(SkillApply
      { plan, digest }), "Supprimer la skill <nom> et ses liens ?", ask_stdin)` (personne → `confirmation_required`,
      sortie 3), puis `skill_apply`.
    Sorties JSON : `installed` → `{"skills": [{"name", "description", "path", "agents", "scopes", "source_kind",
    "source", "bundled", "update_available", "unreadable", "codex_ignored", "plugin", "foreign", "unlinked"}]}` ;
    `install`, `update`, `rm` → `{"digest", "done": [{"action", "skill", "path", "reason"}], "backup_dir",
    "warnings"}` ; texte : une ligne par skill (« nyris-cli · Claude, Codex · globale · à jour »).
  - `guides/nyris-cli/skills.md` (Q14) : commandes `installed`, `install`, `update`, `rm` ; flux `--approve` (sortie 3,
    `digest` dans l'erreur JSON, relance) ; `--yes` seulement pour `rm` ; `plan_changed` ; `--local` (checkout
    principal, liens exclus de git) ; `--force` et sauvegardes ; « Nyris ne touche jamais une skill d'Orca ». Ne cite
    que `nyris skills installed|install|update|rm` et `nyris agent-context`, jamais `skills get|list` (J8b) : le test
    `every_guide_cites_real_commands` de J8a reste vert si J8c fusionne le premier.
- [ ] **Step 1 : tests rouges** (`tests/skills_manage.rs` a son propre assistant `SkillCli` : chaque fichier de
  `tests/` est un crate à part ; `tests/cli.rs`, `tests/skills.rs` et `tests/common/mod.rs` sont à J8a et J8b. `SkillCli` : dossier temporaire, `NYRIS_HOME`, `HOME`
  synthétique qui porte un `.gitconfig` (identité de test, `commit.gpgsign = false`) avec `GIT_CONFIG_NOSYSTEM=1` ;
  `XDG_CONFIG_HOME`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME` et les variables de J8a retirées de l'environnement du binaire,
  donc du démon qu'il lance ; `write_test_seams` de J8a appelé avant le premier lancement ; hors terminal, donc sans
  humain) :
  - `install_needs_approve` (`nyris --json skills install --from <dossier>` → sortie 3, stderr JSON
    `plan_approval_required` avec `digest` et `ops`, rien d'écrit) ; `approve_installs` (même commande avec `--approve
    <digest>` → sortie 0, copie posée) ; `yes_is_not_approve` (`--yes` → sortie 2, rien d'écrit) ;
    `stale_digest_plan_changed` (`--approve` d'une empreinte autre → sortie 3, code `plan_changed`, `digest` = celle
    d'un nouveau plan, rien d'écrit) ; `bundled_install_without_approve` (`skills install nyris-cli --agent claude` →
    sortie 0, lien dans `home/.claude/skills`) ; `installed_json_keys` ; `rm_needs_yes_off_tty` (sortie 3 ; `--yes` →
    partie) ; `update_without_name_lists_git` ; `install_requires_one_source` (aucune ou deux sources → sortie 2).
  - `skills_manage.rs` : `plan_text_lines` (chaque `SkillAction` et chaque raison → son libellé français).
  - J8a `every_guide_cites_real_commands` vert avec `skills.md`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-cli -- --test-threads=3 install_ approve_installs yes_is_not
  stale_digest bundled_install installed_json rm_needs update_without plan_text every_guide` → FAIL.
- [ ] **Step 3 :** implémenter ; écrire `skills.md`. Les variantes J8c passent après `Paths::resolve` (démon requis),
  celles de J8b (`get`, `list`) avant. Si J8b est déjà fusionné (`skills` visible), régénérer le golden
  `agent-context.json` (`NYRIS_UPDATE_GOLDENS=1`) et relire le diff : `skills rm` y est `destructive`.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « cli : nyris skills installed|install|update|rm, guide --reference skills ».

### Task 8 : app — rail d'icônes (après 1 ; faux démon)

**Files :** Create `crates/nyris-app/src/rail.rs`, `crates/nyris-app/src/skills/mod.rs` ; Modify
`crates/nyris-app/src/{main.rs (mod),shell.rs,regions.rs,commands.rs,menus.rs,settings.rs,daemon_link.rs}` ; Test :
`#[cfg(test)]` de `rail.rs`, `skills/mod.rs`, `shell.rs`, `commands.rs`.

**Interfaces :**
- Consumes : `status_bar::Prefs` comme modèle (J4d : `Settings::{root_value, set_root_value}`, menu à cocher du clic
  droit), `Region` et le saut F6 (J4a), `Link::connection` et ses capacités, `zoom::scaled`, feuille `view`,
  `SpaceDoc::update`, `insert_tab(tab, activate)` (J4b, J8a T8), `Connection::skill_list`, `SkillsChanged` (tâche 1).
- Produces :
  - `skills/mod.rs` : `pub(crate) fn open_skills_page(workspace_id: &str, activate: bool, window, cx)` : feuille
    `view` de sorte `skills` (identifiant `v-<12 hexadécimaux>`), une seule par espace (existante → activée si
    `activate`), rendue par le remplaçant de J4b jusqu'à la tâche 9 ; `pub(crate) struct SkillsSnapshot(pub
    Option<v1::Skills>)` (global), rempli par `daemon_link.rs` : à la connexion d'un démon `skills.v1` puis à chaque
    `SkillsChanged`, `skill_list("", false)` (racines utilisateur seules) ; une seule requête en vol.
  - `pub(crate) enum RailItem { Skills }` (J8e ajoute `Plugins`, décision 5) : `ALL`, `id()` (`"skills"`), `label()`
    (« Skills »), `icon()` (Lucide `sparkles`), `cap()` (`skills.v1`).
  - `pub(crate) struct RailPrefs { pub visible: bool, pub collapsed: bool, pub order: Vec<String>, pub hidden:
    Vec<String> }` (global) ; `RailPrefs::read(&Settings) -> (RailPrefs, Vec<String>)` (clé `rail` de `settings.json` ;
    défauts `visible: true`, `collapsed: true` ; identifiants inconnus gardés ; mauvais type → avertissement et
    défaut) ; `write(&self, &mut Settings)` (autres sous-clés gardées).
  - `pub(crate) fn visible_items(prefs: &RailPrefs, ids: &[&str], has_cap: impl Fn(&str) -> bool) -> Vec<String>`
    (pur : ordre de `order` puis ordre par défaut, sans `hidden` ni capacité manquante).
  - `rail::render(shell, window, cx)` à gauche de la barre de projets : lignes de `scaled(36)` ; replié = icône seule et
    infobulle ; déplié = icône et libellé ; élément actif (son onglet est l'onglet actif) en ambre, comme le focus ;
    aucun élément visible ou rail masqué → rien rendu, F6 saute la région. Clic ou Entrée → ouvre la page.
    `key_context("Rail")`, ↑/↓, Entrée ; clic droit, `shift-f10` ou `menu` → menu : une case par entrée (masquer),
    « Monter », « Descendre », —, « Replier le rail » / « Déplier le rail », « Masquer le rail ».
  - Libellés a11y : « Skills » ; « Skills, 1 mise à jour » / « Skills, 2 mises à jour » (skills de `SkillsSnapshot`
    où `update_available`).
  - `commands.rs` : `ToggleRail` « Afficher ou masquer le rail d'icônes » (« Fenêtres ») ; `OpenSkills` « Skills »
    (masquée sans `skills.v1`). Aucun raccourci par défaut.
  - Démon sans `skills.v1` qui reçoit une demande d'ouverture → toast « Démon trop ancien » (J4 §5.3).
- [ ] **Step 1 : tests rouges** :
  - `rail.rs` : `rail_prefs_read_write` (`{"rail":{"hidden":["x"],"autre":1}}` → gardés ; `write` garde `autre`) ;
    `visible_items_rules` (ordre `["b","a"]` sur `["a","b","c"]` → b, a, c ; `hidden` retiré ; capacité absente
    retirée) ; `rail_label_counts_updates`.
  - `skills/mod.rs` (faux démon) : `page_opens_once_per_workspace` (deux ouvertures → une feuille `skills`) ;
    `snapshot_refreshed_on_skills_changed` (une `SkillList` à la connexion, une par `SkillsChanged`).
  - `shell.rs` (faux démon) : `rail_hidden_without_cap` ; `rail_keyboard_opens_skills` (F6 jusqu'au rail, Entrée →
    onglet `skills` actif) ; `rail_menu_hides_entry` (menu, case décochée → `settings.json` `rail.hidden ==
    ["skills"]`, rail non rendu) ; `collapse_toggles_label`.
  - `commands.rs` : `every_command_is_wired` (décomptes mis à jour).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 rail_ visible_items collapse_toggles
  page_opens_once snapshot_refreshed every_command` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « app : rail d'icônes ».

### Task 9 : app — page Skills (après 8)

**Files :** Create `crates/nyris-app/src/skills/{model.rs,page.rs}` ; Modify
`crates/nyris-app/src/{skills/mod.rs,view_slot.rs,app_command.rs}` ; Test : `#[cfg(test)]` de `model.rs`, `page.rs`,
`app_command.rs`.

**Interfaces :**
- Consumes : fabrique `render_view_slot` (J4b, J5b), `open_skills_page` (tâche 8), `Connection::skill_list` (tâche 1),
  `SkillsChanged`, exécuteur `execute` de J8a T8.
- Produces :
  - `model.rs` : `pub(crate) struct Filter { pub agent: Option<String>, pub scope: Option<String>, pub source:
    Option<String>, pub query: String }` ; `pub(crate) fn filter(items: &[v1::Skill], f: &Filter) -> Vec<usize>` (pur ;
    `source` : `bundled`, `folder`, `git`, `plugin` (plugin de Claude), `other` (sans ligne de Nyris) ; recherche sans
    casse dans nom et description) ; `pub(crate) fn row_label(s: &v1::Skill) -> String` (« nyris-cli, Claude et
    Codex, globale, à jour » ; états « mise à jour disponible », « modifiée », « illisible », « ignorée par Codex ») ;
    `pub(crate) fn where_read(s: &v1::Skill) -> String` (« lue par Claude et Codex depuis apps/web » pour une racine
    imbriquée).
  - `page.rs` : `pub(crate) struct SkillsPage` (vue typée `skills`) : liste virtualisée (`uniform_list`) avec
    `aria_active_descendant`, une ligne par skill (nom, description, agents, portée, source, pastille « Mise à jour »
    en texte atténué avec icône) ; filtres agent, portée, source ; recherche ; fiche : frontmatter, fichiers,
    exemples (skill livrée) ou `when_to_use` et `argument-hint`, chemins (`locations`, `unlinked` en « Non liée :
    <chemin> ») ; actions « Installer pour… », « Mettre à jour », « Supprimer » (tâche 10), « Ouvrir le dossier »
    (`cx.reveal_path`). Lecture seule : skill de plugin (« Gérée par le plugin <nom> de Claude Code »), d'Orca
    (« Posée par Orca : Nyris n'y touche pas »). `skill_list(workspace_id de l'onglet, check_remote: true)` à
    l'ouverture ; relue à chaque `SkillsChanged`.
  - `view_slot.rs` : `"skills"` → `SkillsPage` (entité gardée par identifiant de feuille, comme `diff`).
  - `app_command.rs` : `PageOpen { page: "skills" }` → `open_skills_page(workspace_id, activate = focus et
    Gate::Allow, …)`, règles de la table de J8a T8 (comme `stats`) ; démon sans `skills.v1` → `unsupported`.
- [ ] **Step 1 : tests rouges** :
  - `model.rs` : `filter_rules` (agent, portée, source, recherche, combinés) ; `row_label_forms` ;
    `nested_where_read`.
  - `page.rs` (faux démon) : `page_lists_and_filters` ; `refresh_on_skills_changed` ;
    `plugin_and_orca_read_only` (actions désactivées, textes exacts) ; `examples_or_frontmatter` ;
    `unlinked_shown`.
  - `app_command.rs` : J8a `skills_page_unsupported` devient `skills_page_opens_without_stealing` (sans focus →
    onglet inséré, onglet actif inchangé, `focused: false`) ; `skills_page_without_cap_unsupported`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 filter_rules row_label nested_where
  page_ refresh_on plugin_and examples_or unlinked_shown skills_page` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; tests J4b, J5b, J8a de l'app verts.
- [ ] **Step 5 :** commit « app : page Skills ».

### Task 10 : app — « Ajouter une skill », « Installer pour… », « Mettre à jour », « Supprimer » (après 9)

**Files :** Create `crates/nyris-app/src/skills/install_dialog.rs` ; Modify `crates/nyris-app/src/{skills/page.rs,
commands.rs,menus.rs}` ; Test : `#[cfg(test)]` de `install_dialog.rs`, `commands.rs`.

**Interfaces :**
- Consumes : `Connection::{skill_plan, skill_apply}` (tâche 1), `Dialog` de gpui-kit, `cx.prompt_for_paths`,
  catalogue d'agents de J6a (agents installés), `SkillsPage` (tâche 9).
- Produces :
  - `pub(crate) fn open_add(workspace_id: &str, window, cx)` (« Ajouter une skill » : « Dossier… » ou « Dépôt git »
    (URL, référence, « Dépôt local » qui pose `local_git`)) ; `pub(crate) fn open_install_for(skill: &v1::Skill,
    window, cx)` (source tirée de `install`, ou skill livrée) ; `pub(crate) fn open_update(skill, …)` ;
    `pub(crate) fn open_remove(skill, …)`. Champs communs : agents (Claude, Codex, cochés s'ils sont installés),
    portée (« Globale », « Ce projet »), « Remplacer ce qui existe (sauvegarde) » (`force`).
  - « Aperçu » → `skill_plan` → opérations groupées (libellés de `plan_text`, tâche 7, réécrits côté app), avertissement
    des scripts, fichiers changés, empreinte abrégée à 12 signes ; bouton par défaut « Annuler » (§5.20), puis
    « Installer » / « Mettre à jour » / « Supprimer » → `skill_apply(plan, digest)` ; `plan_changed` → nouvel aperçu
    et « Le contenu a changé : relisez le plan » ; succès → toast « Skill installée » (et « Sauvegarde : <chemin> » si
    `backup_dir`). Le dialogue est la porte humaine de l'app (connexion `Desktop`, sans `--approve`).
  - `commands.rs` : `AddSkill` « Ajouter une skill… » (masquée sans `skills.v1`).
- [ ] **Step 1 : tests rouges** (faux démon qui relève les requêtes) : `preview_then_install_sends_digest`
  (`SkillApply.digest` = celui de `SkillPlanResult`, `plan` identique) ; `plan_changed_shows_new_preview` ;
  `scripts_warning_shown` ; `enter_defaults_to_cancel` (Entrée → aucune `SkillApply`) ; `remove_lists_ops` ;
  `git_url_required` (URL vide → « Aperçu » désactivé) ; `backup_path_toasted` ; `every_command_is_wired`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 preview_then plan_changed_shows
  scripts_warning enter_defaults remove_lists git_url_required backup_path every_command` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « app : dialogues d'installation des skills avec aperçu du plan ».

### Task 11 : app — « Demander à un agent de faire un thème… », toast « Essayer le thème » (après 10)

**Files :** Create `crates/nyris-app/src/theme_agent.rs` ; Modify `crates/nyris-app/src/{settings_window/appearance.rs,
commands.rs,menus.rs,main.rs}`, `crates/nyris-ui/src/lib.rs` (si aucune fonction n'applique un thème nommé) ; Test :
`#[cfg(test)]` de `theme_agent.rs`.

**Interfaces :**
- Consumes : `Connection::{agent_catalog, skill_plan, skill_apply, terminal_create}` (J6a, J6b, tâche 1),
  `SpaceDoc::create(Placement::Tab)` (J4a), `AgentLaunch` (J6b), `Paths::themes_dir()`, `ThemeRegistry`,
  `install_dialog::open_install_for` (tâche 10), `menus::show_toast`.
- Produces :
  - `pub(crate) fn open(window, cx)` : dialogue « Décrivez le thème » (exemple « sombre, bleu nuit, accent cuivre »),
    ⌘↩ ou « Lancer ».
  - `pub(crate) fn prompt_for(text: &str) -> String` → « Utilise la skill nyris-theme pour créer un thème : <texte> ».
  - Flux : agent par défaut du catalogue ; plan `INSTALL` de la skill livrée `nyris-theme`, portée globale, agents
    `["claude"]` si l'agent par défaut est Claude, sinon `[]` (la copie de `~/.agents/skills` suffit à Codex et aux
    autres) ; plan fait seulement de `CREATE`, `LINK`, `COPY`, `SKIP current` → écrit sans question ; sinon dialogue
    « Installer pour… » de la tâche 10 avec ce plan, et rien ne part avant son oui. Puis `terminal_create { cwd:
    themes_dir, workspace_id: <espace actif>, agent: AgentLaunch { agent: "", prompt } }` en onglet. Sans espace actif
    → toast « Ouvrez un espace pour lancer l'agent ».
  - `pub(crate) fn watch_new_themes(cx)` : noms de `ThemeRegistry` relevés après le premier chargement ; un nom neuf →
    toast « Essayer le thème <nom> » dont l'action l'applique pour la session (`nyris_ui::try_theme(name, cx) ->
    bool`, à ajouter si absent : thème actif du mode du thème, `settings.json` inchangé).
  - `commands.rs` : `AskAgentForTheme` « Demander à un agent de faire un thème… » (« Apparence » ; masquée sans
    `skills.v1` ou `agent.v1`) ; bouton du même nom dans Réglages > Apparence.
- [ ] **Step 1 : tests rouges** (faux démon) : `theme_flow_installs_then_launches` (plan tout `CREATE`/`LINK` →
  `SkillApply` sans dialogue, puis `TerminalCreate` : `cwd` = dossier des thèmes, espace actif, `agent.prompt ==
  "Utilise la skill nyris-theme pour créer un thème : sombre, bleu nuit, accent cuivre"`) ;
  `modified_theme_skill_asks_first` (plan avec `SKIP modified` → dialogue, aucun `TerminalCreate` avant son oui) ;
  `no_active_workspace_toast` ; `new_theme_toast_once` (premier chargement → aucun toast ; « Nuit cuivre » ajouté →
  un toast « Essayer le thème Nuit cuivre ») ; `try_theme_session_only` (`settings.json` inchangé) ;
  `every_command_is_wired`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-ui -- --test-threads=3 theme_flow
  modified_theme no_active_workspace new_theme try_theme every_command` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « app : demander à un agent de faire un thème ».

### Task 12 : bout en bout, accessibilité, notices, `features.md` (seule)

**Files :** Create `crates/nyris-cli/tests/e2e_skills.rs` ; Modify `THIRD_PARTY_NOTICES.md`, `docs/features.md` ;
Test : `tests/e2e_skills.rs`, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces : un scénario qui suit la promesse du Goal, démon réel, `HOME` synthétique à deux comptes Claude, un client
  de bureau du test qui joue l'app (répond aux `AppCommand`). Assistant propre au fichier, même forme que `SkillCli`
  (tâche 7), `write_test_seams` compris : sans lui, le bureau du test serait rabaissé en `Cli` (J8a T4).
- [ ] **Step 1 : test** `j8c_skills_end_to_end` :
  - `nyris --json skills install nyris-cli --agent claude --agent codex` → sortie 0 ; copie dans
    `home/.agents/skills/nyris-cli`, un lien par compte Claude ;
  - `nyris --json skills installed` → `nyris-cli`, agents Claude et Codex, `bundled: current` ;
  - `nyris --json skills install --from <dossier>` → sortie 3 et `digest` ; relancée avec `--approve <digest>` → 0 ;
  - dépôt avec un worktree : `skills install --from <dossier> --local --workspace path:<worktree> --approve <d>` →
    lien dans le worktree, `git status --porcelain` vide ;
  - `nyris --json skills rm <nom> --yes` → liens et copie partis ;
  - `PageOpen { page: "skills" }` envoyé par une connexion `Cli` → reçu par le bureau du test ;
  - aucun chemin écrit hors du dossier du test (parcours du `HOME` synthétique et de `NYRIS_HOME` seulement).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-cli --test e2e_skills -- --test-threads=3` → PASS (sinon
  corriger la tâche en cause, pas le test).
- [ ] **Step 3 :** accessibilité, relue sur les tests des tâches 8 à 10 : rail nommé et compté, focus ambre, tout au
  clavier ; lignes de la page lues par `row_label` ; dialogues au bouton par défaut « Annuler ». Un manque → test
  ajouté à la tâche propriétaire.
- [ ] **Step 4 :** `THIRD_PARTY_NOTICES.md`, sous-liste « J8c » de la section Orca (MIT, `aa011193`) : racines de skills par agent
  (`skill-discovery-sources.ts`, `skill-install-providers.ts`, `claude-plugin-skill-sources.ts`), classification des
  copies livrées, dossier de sauvegarde, remplacement et reprise (`bundled-skill-folder-swap`, `-swap-recovery`,
  `-target-locks`), forme du renvoi `orca-cli`, exemples d'invite ; Codex (Apache-2.0) : racines, profondeur de
  parcours, `description` exigée. `docs/features.md` : l. 421 `[x]` ; l. 425 `[x]` ; l. 426 `[~]` (envoi vers un hôte
  distant → J11) ; l. 427 `[~]` (`nyris-cli` par J8b et J8c, `nyris-theme` ; `nyris-plugin` J8e ; les autres J10–J12) ;
  l. 454 `[x]` : `installed|install|update|rm` par J8c, `get`, `list` par J8b ; `share` → J11 ; rail d'icônes de J4 §8 noté « Skills (J8c), Plugins (J8e) ».
- [ ] **Step 5 :** suite complète une fois : `nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, puis
  `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings` et `cargo fmt --check` → verts.
- [ ] **Step 6 :** commit « J8c : bout en bout, notices, features.md ».

**Vérification manuelle (propriétaire, non faite par les agents) :** Mac AZERTY, `NYRIS_HOME`, `HOME` de test,
`CLAUDE_CONFIG_DIR` et `CODEX_HOME` temporaires ; Nyris lancé depuis `target/Nyris.app` : installer `nyris-cli` pour
Claude et Codex depuis la page ; `/skills` de Claude et `$nyris-cli` de Codex la voient ; une skill `--local` vue par
un `claude` lancé dans un worktree ; « Demander à un agent de faire un thème » de bout en bout, toast puis thème
essayé ; VoiceOver sur le rail, la page et le dialogue d'installation.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| `hide = true` de la sous-commande `skills`, `skills get|list`, golden `agent-context` régénéré par le second fusionné | J8b |
| Test qui passe chaque commande citée par les `SKILL.md` livrés (`skills get nyris-cli`) à `check_command` : ajouté par le second fusionné de J8b et J8c | J8e T11 (Amendement (pré-vol J8, C11) : aucune tâche de J8b ni de J8c ne le portait ; J8e part après les deux) |
| Bloc `# >>> nyris mcp` de `info/exclude` par `projects::exclude::set_block` (`/.claude/settings.local.json*`) | J8d |
| Appel `git` gardé : `git_source::{clone, fetch_sha, ls_remote}` (runtime) et `git_source::run` (démon) pour plugins et catalogues | J8e |
| Source `plugin` des skills : champs 20–29 de `SkillSource`, `SkillInstall`, `Skill` ; `source_kind = 'plugin'` | J8e T7 |
| `RailItem::Plugins` (icône Lucide `puzzle`), page `plugins` dans l'exécuteur | J8e |
| Envoi de skills vers un hôte distant, `skills share` | J11 |
| Racines propres des 40 autres agents d'Orca | J14 |

## Self-review

- **Couverture de la spec** : §5.6 (racines, comptes, plugins, imbriquées, récursion, frontmatter, Codex, surveillance)
  → tâche 2 ; §5.7 copie et liens → 4 ; `--local` (Q15, bloc, jamais sur l'existant, retrait avant `git worktree
  remove`) → 5 ; plan et empreinte → 4 ; remplacement et reprise (Q9) → 4 ; classification, Orca → 3, 4 ; sources,
  appel gardé (Q8), contrôles, mise à jour git, suppression, fraîcheur → 4, 6 ; exemples → 3, 9 ; §5.8 `nyris-cli`,
  `nyris-theme`, guide par plan (Q14) → 3, 7 ; §5.2 `--approve` (Q4) → 7, porte de l'app → 10 ; §5.9 → 11 ; §5.14 rail
  et page → 8, 9, 10 ; §5.15 → 4 (table de J8a) ; §5.16 ligne J8c → 1 (`SkillApply` porte le plan : décision 1) ;
  §5.17 → 8, 10, 11 ; §5.18, §5.20 → 8, 9, 10, 12 ; §6 lignes J8c (`skills_install_links`, `skills_swap_recovery`,
  `skills_local_main_checkout`, `skills_git_source`, `install_needs_approve`, fonctions pures) → 2 à 7 ; reports de
  J8a (`describe` des installations, `PageOpen("skills")`, `plan_changed` et sa nouvelle empreinte) → 6, 9, 7.
- **Types** : `SkillEnv`, `Root` (T2) repris en T4–T6 ; `BundledSkill`, `Class`, `is_orca`, `read_tree`,
  `tree_digest` (T3) en T4, T6 ; `SourceSkill`, `Planned`, `Platform`, `canonical_actions`, `plan`, `digest`,
  `place_dir`, `backup`, `Journal`, `PathLocks` (T4) en T5, T6 ; `link_is_ours`, `unlink_one`, `set_block`,
  `read_block` (T5) en T6 et J8d ; `GitCall`, `Origin` (T6) en J8e ; méthodes `skill_list`, `skill_plan`,
  `skill_apply` (T1) en T7, T9–T11 ; `plan_text` (T7) et ses libellés repris par T10 ; `open_skills_page` et
  `SkillsSnapshot` (T8) par T9 ; `open_install_for` (T10) par T11. Aucune tâche ne consomme une tâche postérieure.
- **Review Focus** : les cinq lignes ont leur test dans la tâche propriétaire (T4, T4, T5, T4, T6).
- **Proportion** : signatures, valeurs de la spec et assertions ; seuls textes écrits en entier : le renvoi
  `nyris-cli` (forme fixée par la spec) et les règles que les tests ne fixent pas seuls (table des classes, règles de
  reprise, forme de l'appel `git`).
