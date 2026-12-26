# J5a — Socle git, barre de droite, Modifications : plan d'implémentation

> **Amendement (dérive J4, 2026-12-25)** : plan recalé sur le code de `main` (`30e9210` : J3, J4a, J4b, J4d) et de
> `j4c-fenetres` (`3038792`) d'après `.superpowers/sdd/2026-12-24-j5a-socle-git/drift.md` (31 dérives) et le
> registre `progress.md`. Changements : base = `main` après la fusion de J4c ; règle des opérations `git-*` posée dans
> `operations::start` (tâche 6) et arrêt du démon qui n'attend pas une opération abandonnée (tâches 6 et 7) ; capacité
> absente = `unknown_method` (comme `Connection::require`) ; cartes « en attente » filtrées dans
> `sidebar/pending.rs::pending_rows` ; types de fenêtre de J4c consommés en tâches 9 et 12 ; `Region` à 4 variantes ;
> `menu_tree_matches_spec` mis à jour par chaque menu ajouté ; toute taille nouvelle par `zoom::scaled` ; vrais noms
> (`Watch`, `fetch_base`, `Home::desktop_git` d'`organisation.rs`…) ; reports C1, C6, C7, C14 de la pré-vol
> (`.superpowers/sdd/j5-preflight.md`) repliés dans les tâches 3, 4, 5, 8 et 10. Les numéros de ligne cités sont ceux de
> `30e9210` : chercher par nom.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J5 compte cinq plans, **J5a → (J5b ∥ J5c) → (J5d ∥ J5e)** (spec §7). **J5a** (ce plan, 14 tâches) donne
la boucle « voir, indexer, valider, pousser, tirer, annuler » sans diff ni graphe : couche git du démon (environnement,
files d'admission, réseau jamais tué), approbation par emplacement et neutralisation de la configuration locale,
statut vivant, journal d'annulation, barre de droite avec le panneau Modifications, repli des conflits sur l'éditeur du
système, historique du shell par espace. J5a part de **`main` après la fusion de J4c** (voies A et B de
`j4c-fenetres`) ; `main` (`30e9210`) porte déjà J3 (J3d compris), J4a, J4b et J4d. Les tâches 9 et 12 consomment les
types de fenêtre de J4c, absents de `main` : `WinRecord`, `WinKind`, `WindowsDoc` (`windows/doc.rs`), `WindowSet`,
`Link::update_record`, `Link::shells`, `Link::shown_spaces`, `WINDOWS_SAVE_DELAY` (`windows/mod.rs`) ; les tâches 10
et 11 aussi (`Link::shells`, `status_bar::resources` par fenêtre). Chaque implémenteur relit les fichiers partagés
avant de les toucher (section « Merge notes »).

**Goal :** dans un espace, le panneau Modifications (⌘L, ⌘⇧G) montre le statut vivant ; on indexe, abandonne (puis
annule), valide (⌘↩, modification du dernier commit), pousse, force, tire, récupère, publie, synchronise ; un tirer qui
conflictue se termine (fichier ouvert dans l'éditeur du système, « Marquer résolu », Continuer) ; ⌘Z annule la
dernière opération faite depuis Nyris ; un `.git` étranger ne lance rien en arrière-plan et demande une fois avant son
premier geste ; « Annuler » un push lent ne tue jamais git ; chaque espace a son historique de shell.

**Architecture :** nouveau module `crates/nyris-daemon/src/scm/` (exécuteur, configuration, statut, veille, journal,
instantanés, opérations), au-dessus de `projects/git.rs` qui garde ses appels J3 et gagne un mode réseau jamais tué.
Le statut détaillé ne passe pas par `ProjectSnapshot` : l'événement `GitChanged` dit quoi relire, le panneau relit
par `GitStatusGet` ; l'instantané ne porte qu'un résumé lent (`Workspace.git`) et l'état d'approbation
(`Checkout.git_trust`). Côté app, `RightBar` (une par fenêtre complète, état dans `ui.windows`) héberge
`SourceControl` (modèle par espace, liste `uniform_list`, champ du message) ; l'élément « Branche » s'ajoute à la
barre d'état de J4d.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, notify, `serde_json`, gpui `=0.3.0`,
gpui-kit `1.0.0` (`Input` multiligne de gpui-base, `InputEvent::PressEnter`, `uniform_list`, `Dialog`, `Popover`).
**Aucune dépendance nouvelle** (spec §3) : SHA-256 par `orca_import::sha256_hex`, parcours de dossiers par `std::fs`.
Seul changement de manifeste : aucun. `crates/nyris-protocol/build.rs` gagne `nyris/v1/git.proto`.

**Spec :** `docs/superpowers/specs/2026-12-24-j5-git-design.md` : §3 (numéros, git ≥ 2.38, dépendances, licences),
§5.1, §5.2 en entier, §5.3 en entier, §5.4 (`0009` seulement), §5.5 (ligne J5a, codes d'erreur, `GitStatus`), §5.6
en entier, §5.9 (libellés par rôle seulement), §5.12 en entier, §5.16 en entier, §5.19 (lignes J5a), §5.20 (lettres
d'état), §5.21 (statut, Modifications), §5.22 (barre de droite, Modifications), §5.23, §6 (lignes J5a), §7 « J5a »,
§8 (lignes J5a), §9 décisions 4, 6, 7, 8, 9, 10, 16, 17, 18, 22. Contrôle du constructeur :
`.superpowers/sdd/j5-spec-builder-check.md` (A1–A7, A12–A15, A17, A19 et B tenus par la spec révisée). Plans modèles :
`2026-12-24-j4a-socle-onglets.md`, `2026-12-22-j3c-worktrees-scripts.md`.

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`)** : clone local (chemin donné au
dispatch). Utiles : `src/main/git/command-runner/git-environment/git-process-env.ts`,
`src/shared/git/commands/git-credential-prompt-env.ts`, `src/shared/git/admission/git-admission-state.ts`,
`src/main/git/source-control/diffs/git-cat-file-batch-pool.ts`,
`src/main/git/source-control/status/status-index-lock-wait.ts`, `src/shared/git/status/git-status-limit.ts`,
`src/shared/git/remotes/git-remote-error.ts:219-237`, `src/main/git/source-control/mutations/git-conflict-operation.ts:34-53`,
`src/renderer/src/components/right-sidebar/source-control/sync/use-worktree-git-status-observation.ts:42-51`,
`src/renderer/src/lib/source-control/refresh/coalesced-poll-runner.ts:26`,
`src/renderer/src/components/right-sidebar/layout/right-sidebar-width.ts`,
`src/renderer/src/components/source-control/{DetachedHeadBadge,BaseRefPicker}.tsx`,
`src/main/pty/history/{terminal-history,worktree-history-file-path,terminal-history-id}.ts`. Chaque fichier qui
reprend une valeur ou une règle le dit dans son en-tête ; notices en tâche 14.

## Carte du parallélisme

Ordre : **1 → (voie D : 2 → 3 → 4 → 5 → 6 → 7 → 8 → 13 ∥ voie A : 9 → 10 → 11 → 12) → 14.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{git.proto,daemon.proto,project.proto,worktree.proto}`, `nyris-protocol/{build.rs,src/lib.rs}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/{server.rs,projects/{mutate.rs,mod.rs}}`, tout littéral prost exhaustif relevé par `cargo check --workspace --tests` |
| 2 | **D** (démon) | 2–8, 13 | `nyris-daemon/src/{scm/*,projects/{git.rs,redact.rs,clone.rs,trust.rs,add.rs,bases.rs,create.rs,delete.rs,discovery.rs,mod.rs,operations.rs,orca_import.rs},db.rs,db/scm.rs,server.rs,terminals/{mod.rs,history.rs,shell.rs}}`, `migrations/0009_git.sql`, `shell-integration/zsh/.zshrc`, `nyris-daemon/tests/{git.rs,shell.rs,db.rs,common/mod.rs,projects.rs,organisation.rs}` |
| 2 | **A** (app) | 9–12 | `nyris-app/src/{right_bar.rs,source_control/*,status_bar.rs,sidebar/{pending.rs,mod.rs},windows/doc.rs,regions.rs,shell.rs,daemon_link.rs,tab_area.rs,commands.rs,keymap/defaults.rs,menus.rs,settings.rs,main.rs}`, `nyris-runtime/src/client.rs` (une ligne du `Hello`, tâche 10) |
| 3 | seule | 14 | tests de bout en bout, `docs/features.md`, `THIRD_PARTY_NOTICES.md` |

- **Plafond machine** : J5a tourne seul (spec §7), les voies D et A vont donc ensemble, chacune dans son worktree git et
  son `target/` ; deux agents lourds au plus. Fusion D puis A avant la tâche 14.
- **Tâche 1 seule** : elle fige le contrat (proto, capacité, méthodes du client) ; la voie A travaille ensuite sur faux
  démon (`test_support::fake_daemon_with`), la voie D ne touche jamais l'app.
- **Voie D : 13 en dernier** (spec : « 12 », indépendante) ; elle ne touche que `terminals/`, et la placer après 8 évite
  deux implémenteurs sur `server.rs`.

**Numéros** (spec §3 et §5.5, recoupés sur `30e9210` et `j4c-fenetres` : `Request` finit à 46 `rank_update`,
`Response` à 22 `folder_scan`, `Event` à 11 `operation_done` ; `Workspace` à 33, `Checkout` à 11, `WorkspaceUpdate` à
10, `Workspace.base_ref = 19` existe déjà ; `TerminalCreate` à 9, `TerminalInfo` à 11, `Status` à 8 ; `MIGRATIONS`
(`db.rs`) finit à `(8, 0008_tab_hints)` ; J4c n'ajoute ni message ni migration) :

| Message | J5a | Libre après J5a |
|---|---|---|
| `Request` (oneof) | 47 `git_watch`, 48 `git_status_get`, 49 `git_stage`, 50 `git_discard`, 51 `git_commit`, 52 `git_remote_op`, 53 `git_ref_op`, 54 `git_undo` ; 55–57 réservés (`reserved 55, 56, 57;` au niveau du message) | 58 (J5b) |
| `Response` (oneof) | 23 `git_status`, 24 `undo_plan` | 25 (J5b) |
| `Event` (oneof) | 12 `git_changed` | 13 (J5e) |
| `Workspace` | 34 `git` (`GitSummary`) | 35 (J5d) |
| `Checkout` | 12 `git_trust` (`GitTrust`) | 13 |
| `WorkspaceUpdate` | 11 `optional string base_ref` | 12 (J5d) |
| `TerminalCreate`, `TerminalInfo`, `Status` | aucun | 10, 12, 9 |
| Migration | `0009_git.sql` (quatre tables, dont celles de J5b et J5e) | `0010` (J5d) |
| Capacité | `git.v1` (`CAP_GIT`) | `forge.v1`, `workspace.upkeep.v1` |

**Fichiers que J5a crée** : `proto/nyris/v1/git.proto` ; `crates/nyris-daemon/src/scm/{mod.rs,exec.rs,admission.rs,
config.rs,version.rs,status.rs,watch.rs,catfile.rs,snapshot.rs,journal.rs,undo.rs,stage.rs,commit.rs,remote.rs,
refs.rs}`, `crates/nyris-daemon/src/projects/redact.rs`, `crates/nyris-daemon/src/db/scm.rs`,
`crates/nyris-daemon/src/terminals/history.rs`, `crates/nyris-daemon/migrations/0009_git.sql`,
`crates/nyris-daemon/tests/git.rs` ; `crates/nyris-app/src/right_bar.rs`, `crates/nyris-app/src/source_control/{mod.rs,
model.rs,list.rs,commit_box.rs,header.rs,banners.rs,trust_dialog.rs}`.

## Global Constraints

Repris de la spec (mot pour mot pour ce qui touche J5a) :

- **Numéros** : la table ci-dessus ; « Protocole additif, nouveau fichier `proto/nyris/v1/git.proto` importé par
  `daemon.proto`, sur le modèle de `worktree.proto` ». `git.proto` est une feuille sans import ; `project.proto`
  l'importe aussi (`GitSummary`, `GitTrust`).
- « Un client sans ces capacités ne voit rien de nouveau. Une app J5 face à un démon plus ancien masque la barre de
  droite et ce qui en dépend, avec le toast « Démon trop ancien » et le bouton « Redémarrer le démon » de J4 §5.3. »
- « **Taille de trame : 16 Mio** (`MAX_FRAME_LEN`). » `GitStatus` est plafonné à 1 000 entrées.
- « **`git` ≥ 2.38 exigé**, lu une fois par `git --version` au démarrage du démon […] Sous 2.38 : un toast « Git 2.38
  ou plus récent requis (trouvé : 2.x) » à la connexion, la barre de droite montre l'état vide « Git trop ancien »
  avec le lien d'installation, et toute requête J5 rend `git_too_old` ; les fonctions J3 (projets, espaces, clone)
  restent ouvertes. »
- « **Aucun crate nouveau**, ni dans le démon ni dans l'app. » (Les features tree-sitter sont J5b.)
- **Codes d'erreur stables** de J5a : `git_too_old`, `git_trust_required`, `protocol_blocked`, `nothing_to_undo`,
  `undo_stale`, `dirty_worktree` (J3), `conflicts`, `rejected_non_fast_forward`, `hook_failed`, `signing_failed`,
  `too_large`, `unsupported`, `invalid_argument`. Messages anglais (convention du démon), passés par `redact`.
  Codes déjà pris, à ne pas confondre :
  - capacité `git.v1` absente → **`unknown_method`**, rendu par le client sans requête (`Connection::require`,
    `client.rs:416`), comme toute capacité manquante ;
  - `unsupported` (démon) : seulement un bras pas encore câblé (« not implemented yet ») et `hunk` avant J5b ;
  - `too_large` : déjà émis par `server.rs` pour une réponse au-delà de la trame ; J5a l'émet en plus pour l'abandon
    de plus de 100 Mo ;
  - `transport_not_allowed` (`clone.rs`, URL validée avant git) et `protocol_blocked` (git refuse par
    `GIT_ALLOW_PROTOCOL`) : deux couches, deux codes ;
  - `conflict` (J3 : « Changé ailleurs entre-temps », registre des opérations) et `conflicts` (J5a : fusion) : une
    lettre d'écart ;
  - espace de genre dossier : `not_a_git_repository` (J3, `git::failure_code`), pas de code nouveau.
  `sidebar::refusal_text` traduit déjà `unknown_method` « Démon trop ancien », `too_large` « Réponse du démon trop
  grosse » et `unsupported` « Hôte des terminaux trop ancien… » : `source_control::error_text` (tâche 10) traite ces
  trois codes **avant** de retomber sur `sidebar::error_text`.
- « **Une opération réseau n'est jamais tuée**. Fetch, pull, push […] : à l'échéance ou sur « Annuler », Nyris cesse
  d'attendre, jette le résultat et marque l'opération « abandonnée », mais laisse le processus finir seul […] il
  n'envoie jamais SIGKILL ni `TerminateProcess`. […] Un processus abandonné garde sa place dans le plafond réseau (3)
  jusqu'à sa fin réelle […] Il garde aussi le `write_lock` de l'espace jusqu'à sa fin réelle. »
- Valeurs fixées : files `interactive` 4, `status` 2, `background` 2, plafond réseau 3, montée de file après 15 s ;
  délais : lectures 15 s, `status` 60 s, écritures locales sans délai ; `cat-file --batch` fermé après 5 s
  d'inactivité ; `index.lock` sondé toutes les 50 ms pendant 1 s ; statut plafonné à 1 000 entrées ; anti-rebond de
  l'arbre 125 ms, 3 s entre deux relectures, sûreté 60 s, recul `max(min, min(durée × 1, 5 min))` ; résumé republié au
  plus une fois par 2 s ; espaces non montrés relus toutes les 2 min (terminal vivant) ou 15 min ; récupération
  périodique 10 min (`git.auto_fetch_min`, 0 = jamais) ; `--pathspec-from-file` au-delà de 50 chemins ; abandon
  définitif au-delà de 100 Mo de non suivis ; journal de 20 lignes par espace ; toast d'annulation 8 s ; barre de
  droite 320 px, minimum 220 px, maximum = largeur de la fenêtre − 320 px − barre de gauche − bande de 40 px, fermée par
  défaut ; règle discrète à 72 caractères ; historique effacé 30 jours après `gone_at` ou la suppression.
- **Licences** : valeurs et règles d'Orca créditées dans `THIRD_PARTY_NOTICES.md` (environnement git, files
  d'admission, cadences, plafond de statut, détection des opérations, historique du shell, largeur de la barre) ;
  aucun fichier d'Orca repris tel quel.

Règles du dépôt et de la machine :

- **Jamais ouverts ni lus** : les crates `git`, `git_ui`, `terminal`, `terminal_view`, `settings`, `workspace`, `pane`
  de Zed (GPL), ni aucune autre crate GPL, ni Kitty, ni Ghostty, ni rien sous `~/Library/Application Support/orca`, ni
  aucun fichier d'authentification de `gh` ou `glab` ; le dire à chaque sous-agent. Orca (MIT, clone local) et les
  sources de gpui dans `~/.cargo/registry` sont permis.
- `gpui`, `gpui_platform`, `gpui_util` `=0.3.0` ; `gpui-kit = "1.0.0"`, jamais la feature `gpui-fast`.
- **Démon vérité** : l'app n'écrit que par `nyris_runtime::client::Connection`. Toute écriture git passe par
  `WriteGate` (`mutates()`), et une opération longue n'entre dans la barrière (`ctx.writes.enter()`) que **dans sa
  tâche**, après la réponse `OperationStarted` (note du coffre « barrière d'écriture du démon »). Ordre des verrous :
  barrière, puis `write_lock` de l'espace ; jamais `projects.db()` tenu pendant un appel git.
- **Tout texte venu d'un processus externe passe par `redact`** avant `tracing`, `OperationProgress` ou une erreur.
- **Tests git** : environnement isolé de `test_git` (`isolated_env`, `IDENTITY_VARS`, `git::set_env`) ; un démon de
  test qui appelle git est lancé par `Home::desktop_git()` (note du coffre « tests du démon qui appellent git »). Distant
  nu en `file://`. Aucun accès réseau réel.
- **Anti-code-mort (C6)** : tout item `pub(crate)` ajouté a un appelant hors test à la porte de sa tâche ; les items
  `pub` de `nyris-runtime` en sont exemptés.
- **Tests** : `nyris-app` est un binaire, tests dans le crate ; tests au démon réel `#[cfg(all(test, unix))]`,
  binaires construits avant (`nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`),
  `NYRIS_REQUIRE_DAEMON_TESTS=1`. **Aucun `sleep` dans un test** : attente d'un état réel avec échéance
  (`harness::wait`, `test_support::until`), horloge simulée (`tokio::time::pause`, `cx.executor().advance_clock`) pour
  les délais. Exception permise : un faux `ssh` ou faux crochet **dans le processus enfant** peut dormir.
- **Interface en français**, libellés exacts donnés par chaque tâche ; couleurs par `cx.theme()`, ambre `#e0a458`
  réservé au focus clavier, au non-lu et à « ici ». L'état ne passe jamais par la seule couleur (lettre et icône).
- **Zoom de l'interface** : toute taille fixe nouvelle (bande, largeurs, hauteurs de ligne, marges, icônes) est peinte
  par `nyris_ui::zoom::scaled(px, cx)`, comme `STATUS_BAR_HEIGHT` (`shell.rs`) ; seule la police suit le thème seule
  (`font_size` déjà multiplié). Chaque tâche d'app a un test à `set_ui_zoom(2.0, cx)` sur le modèle de
  `pane_header_height_scales` (`shell.rs`).
- **Raccourcis** par `pick(mac, other)` ; chaque liaison a sa ligne `SPEC` ; hors macOS, jamais de Ctrl+lettre nu en
  global ni dans `Terminal`.
- **Machine** : `uptime` avant un build complet ; `nice -n 10 cargo … -j 3`, tests `-- --test-threads=3` ; les
  implémenteurs ne lancent jamais `nyris-app` (tests sans tête) ; aucun processus laissé derrière soi.
- Portes par tâche : `cargo fmt --all`, `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`. CI verte sur macOS,
  Linux, Windows.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit -F <fichier>`, message en
  français dont la dernière ligne est la ligne `Claude-Session:` fournie au dispatch.

## Review Focus

1. **« Annuler » un push lent** : la main revient tout de suite, aucun signal n'atteint git ni son `ssh`, le créneau
   réseau et le `write_lock` restent pris jusqu'à la vraie fin, et un « Valider » lancé entre-temps attend cette fin →
   `abandoned_net_is_never_signalled` (Task 2) et `cancelled_push_holds_lock_until_exit` (Task 7).
2. **Abandonner 1 fichier sur 7, puis annuler** : seul ce fichier revient ; un chemin modifié depuis l'abandon est
   refusé et les autres remis ; un non suivi revient → `undo_discard_restores_only_discarded` (Task 6).
3. **Un `.git` étranger** dont `core.fsmonitor` (commande), `filter.x.clean` posé par un `include.path` qui pointe dans
   le worktree, ou `includeIf "onbranch:"` écrit un témoin : le statut d'arrière-plan ne le lance jamais, et le premier
   geste rend `git_trust_required` → `background_status_never_runs_local_commands` (Task 4),
   `first_gesture_asks_once` (Task 6).
4. **Espace et Entrée tapés dans le message** n'indexent rien, et ⌘↩ (Ctrl-Entrée hors macOS) valide →
   `typing_in_message_never_stages` et `secondary_enter_commits` (Task 10), `list_keys_only_in_list` (Task 12).
5. **Un tirer qui conflictue se termine en J5a** : fichier ouvert dans l'éditeur du système, « Marquer résolu » refusé
   tant qu'un marqueur reste, puis Continuer ; annuler ce tirer pendant le rebase est refusé →
   `mark_resolved_refuses_markers` (Task 6), `undo_refused_during_rebase` (Task 8), `conflicted_pull_finishes` (Task 14).

---

### Task 1 : contrat — `git.proto`, capacité, méthodes du client, `base_ref` (seule)

**Files :** Create `proto/nyris/v1/git.proto` ; Modify `proto/nyris/v1/{daemon.proto,project.proto,worktree.proto}`,
`crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/{server.rs,projects/{mutate.rs,mod.rs}}`, et chaque littéral prost exhaustif que
`nice -n 10 cargo check -j 3 --workspace --tests` signale (connus : `projects/mod.rs:163` `v1::Workspace` et `:218`
`v1::Checkout` de l'instantané, test `workspace_update_fields` de `mutate.rs` ~l. 906 ; ceux de `nyris-cli`
`main.rs:1250-1276` ont déjà `..Default::default()`), corrigés au même commit ; Test : `#[cfg(test)]` de `client.rs`,
`server.rs`, `mutate.rs`.

**Interfaces :**
- Produces :
  - `git.proto` (en-tête : capacité `git.v1`, chaînes vides = absent, feuille sans import) :
    - Requêtes : `GitWatch { repeated string workspace_ids = 1; string selected = 2; repeated string visible = 3; }`
      (`selected` : espace de la fenêtre active ; `visible` : espaces montrés par une fenêtre ; ignorés par J5a, remplis
      par l'app et lus par la cadence des hébergeurs à partir de J5d) ; `GitStatusGet { string workspace_id = 1; }` ;
      `enum ConflictSide { CONFLICT_SIDE_NONE = 0; CONFLICT_SIDE_CURRENT = 1; CONFLICT_SIDE_INCOMING = 2; }` ;
      `HunkRef { string old_blob = 1; string new_blob = 2; uint32 old_start = 3; uint32 old_lines = 4; uint32
      new_start = 5; uint32 new_lines = 6; }` (un bloc d'un diff servi par J5b : blobs `--full-index` et en-tête `@@` ;
      le diff relu est déduit du geste : indexer et abandonner → worktree contre index, `unstage` → index contre HEAD) ;
      `GitStage { string workspace_id = 1; repeated string paths = 2; HunkRef hunk = 3; bool unstage = 4;
      ConflictSide take = 5; }` ; `GitDiscard { string workspace_id = 1; repeated string paths = 2; HunkRef hunk = 3;
      bool allow_permanent = 4; }` ; `enum GitThen { GIT_THEN_NONE = 0; GIT_THEN_PUSH = 1; GIT_THEN_SYNC = 2; }` ;
      `GitCommit { string workspace_id = 1; string message = 2; bool amend = 3; GitThen then = 4; }` ;
      `enum GitRemoteKind { …_UNSPECIFIED = 0; FETCH = 1; PULL = 2; PUSH = 3; PUBLISH = 4; SYNC = 5; FAST_FORWARD = 6; }`
      ; `GitRemoteOp { string workspace_id = 1; GitRemoteKind kind = 2; string remote = 3; bool force = 4; bool
      autostash = 5; }` ; `enum GitRefKind { …_UNSPECIFIED = 0; CHECKOUT; BRANCH_CREATE; BRANCH_RENAME; BRANCH_DELETE;
      TAG_CREATE; TAG_DELETE; STASH_PUSH; STASH_APPLY; STASH_POP; STASH_DROP; RESET_SOFT; RESET_MIXED; RESET_HARD;
      RESET_KEEP; MERGE; REBASE; CHERRY_PICK; REVERT; CONTINUE; ABORT; SKIP; }` (numéros 1–21 dans cet ordre) ;
      `GitRefOp { string workspace_id = 1; GitRefKind kind = 2; string name = 3; string target = 4; string new_name =
      5; bool force = 6; bool checkout = 7; string message = 8; }` ; `GitUndo { string workspace_id = 1; bool dry_run =
      2; }`.
    - Réponses : `GitEntry { string path = 1; string old_path = 2; string x = 3; string y = 4; string conflict = 5;
      bool submodule = 6; }` (`x`/`y` : lettre de porcelaine v2, `?` pour un non suivi ; `conflict` : `DD`, `AU`,
      `UD`, `UA`, `DU`, `AA`, `UU` ou vide) ; `GitOperationState { string kind = 1; uint32 step = 2; uint32 total = 3;
      string current_label = 4; string incoming_label = 5; }` (`kind` : `merge`, `rebase`, `cherry_pick`, `revert`,
      `am`) ; `GitStatus { string workspace_id = 1; string branch = 2; string head = 3; bool detached = 4; bool unborn
      = 5; string upstream = 6; uint32 ahead = 7; uint32 behind = 8; GitOperationState operation = 9; repeated
      GitEntry entries = 10; bool truncated = 11; uint32 total = 12; uint64 revision = 13; string head_message = 14;
      bool head_pushed = 15; string template = 16; uint32 stashes = 17; int64 fetched_at = 18; }` ; `UndoPlan { string
      label = 1; repeated string steps = 2; bool already_pushed = 3; repeated string refused_paths = 4; bool done =
      5; }`.
    - Instantané et événement : `GitSummary { string upstream = 1; uint32 ahead = 2; uint32 behind = 3; bool dirty =
      4; bool conflicts = 5; string operation = 6; }` ; `GitTrustKey { string key = 1; string value = 2; string origin
      = 3; }` ; `GitTrust { repeated string hooks = 1; repeated GitTrustKey keys = 2; bool approved = 3; string hash =
      4; }` ; `GitChanged { string workspace_id = 1; string checkout_id = 2; repeated string kinds = 3; }` (`kinds` :
      `status`, `refs` ; `review`, `checks` en J5d).
  - `daemon.proto` : `import "nyris/v1/git.proto";` ; oneofs aux numéros de la table ; `reserved 55, 56, 57;` dans
    `Request`. `project.proto` : `import "nyris/v1/git.proto";`, `Workspace.git = 34`, `Checkout.git_trust = 12`,
    `WorkspaceUpdate.base_ref = 11` (`optional string`). `build.rs` liste `git.proto`. `worktree.proto` : le
    commentaire de `Operation.kind` dit « `create`, `delete`, `clone`, ou une opération git : `git-commit`,
    `git-fetch`, `git-pull`, `git-push`, `git-publish`, `git-sync`, `git-fast-forward`, `git-ref` » (commentaire
    seul).
  - `nyris-protocol` : `pub const CAP_GIT: &str = "git.v1";`.
  - `client.rs` : `git_watch(&self, ids: Vec<String>) -> Result<(), ClientError>`, `git_status_get(&self, ws: &str)
    -> Result<v1::GitStatus, _>`, `git_stage(&self, req: v1::GitStage) -> Result<(), _>`, `git_discard(&self, req:
    v1::GitDiscard) -> Result<(), _>`, `git_commit(&self, req: v1::GitCommit) -> Result<String /* op_id */, _>`,
    `git_remote_op(&self, req) -> Result<String, _>`, `git_ref_op(&self, req) -> Result<String, _>`, `git_undo(&self,
    req: v1::GitUndo) -> Result<v1::UndoPlan, _>` ; toutes passent par `async fn git_request(&self, method: Method) ->
    Result<Reply, ClientError>` (privée), calquée sur `worktree_request` : `self.require(CAP_GIT)?` puis la requête.
    Sans `git.v1` : erreur locale **`unknown_method`** (« git.v1 non pris en charge par ce démon »), aucune requête
    envoyée. Le `Hello` **n'annonce pas encore** `CAP_GIT` (tâche 10).
  - `server.rs` : bras 47–54 → erreur `unsupported` (« not implemented yet »), remplacés tâche par tâche ; `mutates()`
    (finit aujourd'hui à `RankUpdate`) gagne `GitStage`, `GitDiscard`, `GitCommit`, `GitRemoteOp`, `GitRefOp`,
    `GitUndo` (pas `GitWatch` ni `GitStatusGet`) ; `CAPABILITIES` (9 entrées, `server.rs:43`) **inchangé** (la tâche 4
    annonce `CAP_GIT`).
  - `mutate::workspace_update` : `base_ref` posé → rogné, vide = retour au défaut du projet (`NULL`), refusé
    `invalid_argument` s'il commence par `-`, contient un contrôle ou dépasse 256 octets ; aucun appel git (la
    référence est vérifiée là où elle sert, J5b).
- [ ] **Step 1 : tests rouges** :
  - `client.rs` : `git_methods_need_git_cap` (faux démon sans `git.v1` → `git_status_get` rend
    `ClientError::Daemon` de code `unknown_method`, aucune requête reçue ; avec la capacité → la requête 48 part).
  - `server.rs` : `git_requests_routed_but_unsupported` (chaque méthode 47–54 → `unsupported` ; `GitStage` passe par
    `mutates`, `GitWatch` non) ; `capabilities_unchanged_before_status` (pas de `git.v1` annoncé).
  - `mutate.rs` : `base_ref_set_and_cleared` (`"origin/dev "` → `origin/dev` ; `""` → `None` ; `"-x"` →
    `invalid_argument`) ; le snapshot rend `Workspace.base_ref`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « contrat git.v1 : requêtes, statut, annulation, base de l'espace ».

### Task 2 : exécuteur — environnement, files d'admission, réseau jamais tué, `redact` (voie D)

**Files :** Create `crates/nyris-daemon/src/scm/{mod.rs,exec.rs,admission.rs}`, `crates/nyris-daemon/src/projects/
redact.rs` ; Modify `crates/nyris-daemon/src/{lib.rs (mod scm),projects/{git.rs,clone.rs,bases.rs,mod.rs}}` ; Test :
`#[cfg(test)]` de `exec.rs`, `admission.rs`, `redact.rs`, `git.rs`.

**Interfaces :**
- Consumes : `git::{command, run, run_lines, read_lines, write_lock, launch_error, failure_code, TRANSPORTS}`
  (`fn command(cwd: &Path, args: &[&str], operands: &[&OsStr], mode: Mode) -> Command`, privée, `git.rs:132` ; elle
  et les exécuteurs deviennent `pub(crate)`), `test_git::*`.
- Produces :
  - `redact.rs` : `pub(crate) fn redact(text: &str, url: Option<&str>) -> String`. Corps déplacé de `clone.rs`, où il
    est aujourd'hui `fn redact(text: &str, url: &str)` privée (`clone.rs:484`) ; son seul appelant (`clone.rs:478`)
    passe `Some(url)` : avec une URL, comportement J3 inchangé. Motifs ajoutés : `gh[pousr]_[A-Za-z0-9]{20,}`, `github_pat_[A-Za-z0-9_]{20,}`,
    `glpat-[A-Za-z0-9_-]{20,}`, `Bearer \S+`, `Authorization: \S+( \S+)?`, `PRIVATE-TOKEN: \S+` → `***` (sans crate
    `regex` : balayage à la main). Le test J3 `redacts_credentials` (`clone.rs:869`) déménage sous son nom.
  - `admission.rs` (en-tête : Orca `git-admission-state.ts`) : `pub(crate) enum Queue { Interactive, Status,
    Background }` ; `pub(crate) struct Admission` (plafonds 4 / 2 / 2, réseau 3) ; `Admission::acquire(&self, queue:
    Queue, net: bool) -> Permit` (une attente de plus de 15 s passe à la file au-dessus : `Background` → `Status` →
    `Interactive`) ; `pub(crate) struct Permit` (rendu au `Drop` ; `Permit::into_detached(self)` le garde vivant dans
    la tâche qui attend la fin réelle). Global unique `scm::admission()`.
  - `exec.rs` (en-tête : Orca `git-process-env.ts`, `git-credential-prompt-env.ts`) :
    - `pub(crate) fn base_env(lookup: impl Fn(&str) -> Option<String>, ssh_configured: bool, background: bool) ->
      Vec<(String, String)>` (pure) : `GCM_INTERACTIVE=never` ; `GIT_ASKPASS=` et `SSH_ASKPASS=` s'ils ne sont pas
      posés ; `GIT_SSH_COMMAND=ssh -o BatchMode=yes` si ni `GIT_SSH`, ni `GIT_SSH_COMMAND`, ni `ssh_configured` ;
      `GIT_NO_LAZY_FETCH=1` si `background`. `lookup` voit l'environnement du démon **et** celui de test
      (`TEST_ENV`).
    - `pub(crate) enum Kind { Read(Duration), Write, Long, Net }` (`Read(GIT_TIMEOUT)` J3, `Read(STATUS_TIMEOUT)` =
      60 s pour `status`).
    - `pub(crate) struct GitCmd { cwd, config: Vec<String> /* -c k=v, avant la sous-commande */, args: Vec<OsString>,
      operands: Vec<OsString>, env: Vec<(String, String)>, stdin: Option<Vec<u8>>, queue: Queue, kind: Kind }` ;
      `GitCmd::new(cwd, queue, kind, args)` ; `GitCmd::run(self, lock: Option<OwnedMutexGuard<()>>, on_line: impl
      FnMut(&str)) -> Result<Output, v1::Error>` : permis d'admission, `-c core.quotePath=false`, `base_env`,
      `GIT_ALLOW_PROTOCOL=TRANSPORTS` en `Net`, stderr de chaque ligne passé par `redact(_, None)` avant `on_line`,
      échec → `v1::Error` au message masqué. `GitCmd` reprend **tel quel** le traitement `#[cfg(test)]` de
      `git::command` (retrait des `test_git::IDENTITY_VARS`, puis `TEST_ENV`, un `thread_local!` lu sur le fil
      appelant avant tout `spawn`) ; sans lui, les tests lisent la configuration git de la machine.
  - `git.rs` : **`Mode::Fetch` devient `Mode::Net`** (décision 3) ; `pub(crate) async fn run_net(cmd: Command, lock:
    Option<OwnedMutexGuard<()>>, permit: Permit, on_line) -> Result<Output, v1::Error>` : `kill_on_drop(false)`, groupe
    de processus à part sous Unix, **aucun job** `KILL_ON_JOB_CLOSE` sous Windows, stdin nul, **stdout et stderr
    dans un fichier** `<données>/git/net/<uuid>.log` (0600) relu à mesure pour `on_line` (relecture toutes les 100 ms
    tant que git vit) : aucun tube, donc ni SIGPIPE quand l'attente est lâchée, ni quand le démon s'arrête (décision
    23). Lâché avant la fin, une tâche `tokio::spawn` détachée (hors de `Operations.launches`) attend
    `tokio::process::Child::wait` (jamais `spawn_blocking`, que l'arrêt du runtime attendrait), puis rend `lock` et
    `permit` et efface le fichier ; les fichiers orphelins sont effacés au démarrage. Jamais `kill`, `SIGTERM`,
    `SIGKILL` ni `TerminateProcess`. **Seul `Mode::Net` échappe** au groupe tué et au job `KILL_ON_JOB_CLOSE`
    (`git.rs:338+`) : `Mode::Long` (clone) et les lectures gardent leur mort propre de J3c. `bases::fetch_base`
    (`bases.rs:294`, seul appelant de `Mode::Fetch`) passe en `Mode::Net`. Les lignes `(Mode::Fetch, …)` du test J3
    `long_mode_dropped_kills_git` (vers `git.rs:820`) sont réécrites en `net_is_never_signalled`.
  - `pub(crate) fn failure_code` gagne `protocol_blocked` (« transport '…' not allowed »).
- [ ] **Step 1 : tests rouges** :
  - `redact.rs` : `redacts_credentials` (cas J3 inchangés, URL fournie) ; `redacts_forge_tokens` (`ghp_` + 36
    caractères, `github_pat_…`, `glpat-…`, `Bearer abc`, `Authorization: token xyz`, `PRIVATE-TOKEN: q` → masqués ; un
    mot `ghp_court` gardé).
  - `admission.rs` (`tokio::time::pause`) : `queues_cap_and_age` (5 demandes `Interactive` → 4 servies ; 3
    `Background` → 2 ; une `Background` qui attend 15 s passe devant une `Status` arrivée après ; 4 `net` → 3).
  - `exec.rs` : `env_from_orca` (rien posé → `GCM_INTERACTIVE`, `GIT_ASKPASS=`, `BatchMode` ; `GIT_SSH_COMMAND` hérité
    gardé ; `ssh_configured` → pas de `GIT_SSH_COMMAND` ; `background` → `GIT_NO_LAZY_FETCH=1`) ;
    `stderr_lines_are_redacted` (git dont le stderr contient `ghp_…` → `on_line` et l'erreur ne le contiennent pas) ;
    `gitcmd_uses_test_env` (identité posée par `git::set_env` : `GitCmd` de `git config user.name` rend celle du test,
    jamais celle de la machine).
  - `projects/git.rs` (`#[cfg(test)]` ; `tests/git.rs` n'existe pas encore, la tâche 3 le crée) :
    `long_mode_dropped_kills_git` (J3c, `git.rs` ~l. 816) garde sa ligne `Mode::Long` inchangée, ses deux lignes
    `Mode::Fetch` partent dans `net_is_never_signalled` ; `abandoned_net_is_never_signalled` (`git ls-remote ssh://faux/x` avec un faux `ssh` qui pose
    `trap 'echo signal > témoin' TERM INT HUP` puis dort 60 s ; futur lâché après son lancement → retour immédiat ;
    le créneau réseau reste pris (`Admission` : 2 places libres) ; le faux `ssh` tué par le test à la fin, **aucun**
    `témoin` écrit avant) ; `net_holds_lock_until_exit` (même faux `ssh`, `write_lock` passé ; `write_lock(cwd)` ne
    s'obtient qu'après la sortie du faux `ssh`) ; `net_output_goes_to_file` (aucun tube ouvert vers le démon : le faux
    `ssh` écrit 1 Mio sur stderr après l'abandon et sort en 0).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : exécuteur git de J5, réseau jamais tué, masquage des jetons ».

### Task 3 : approbation par emplacement, configuration exécutable, garde de version (voie D)

**Files :** Create `crates/nyris-daemon/src/scm/{config.rs,version.rs}` ; Modify `crates/nyris-daemon/src/{scm/mod.rs,
projects/{trust.rs,clone.rs,add.rs,mod.rs,orca_import.rs},server.rs,main.rs}`,
`crates/nyris-daemon/tests/{common/mod.rs,projects.rs,organisation.rs}` ; Test : `#[cfg(test)]` de `config.rs`,
`version.rs`, `trust.rs`, `crates/nyris-daemon/tests/git.rs` (créé). `Home::desktop_git()` existe en deux copies
divergentes : `tests/projects.rs:50` (simple) et `tests/organisation.rs:39` (veille `notify` sur `runtime_dir`, pose
`HOME`/`USERPROFILE`, retire `XDG_CONFIG_HOME`) ; **celle d'`organisation.rs`** va dans `tests/common/mod.rs` (l'isolation
de `HOME` compte pour `git config --list --show-scope`), les deux copies partent.

**Interfaces :**
- Consumes : `GitCmd`, `Queue`, `Kind` (tâche 2), `trust::{is_trusted(db, checkout_id, file, kind, hash), approve,
  KINDS}` (`const KINDS: [&str; 3]`, privée, `trust.rs:26`), `config::{checkout_kind, FILES}`,
  `Db::trust_add(checkout_id, file, kind, hash, now)`, `orca_import::sha256_hex(text: &str) -> String` (`pub(super)`,
  `orca_import.rs:238` : passe `pub(crate)`, aucune seconde copie), `git::common_dir`.
- Produces :
  - `version.rs` : `pub(crate) fn parse_version(out: &str) -> Option<(u32, u32, u32)>` (`git version 2.39.5 (Apple
    Git-154)`, `2.45.1.windows.1`) ; `pub(crate) const MIN_GIT: (u32, u32, u32) = (2, 38, 0)` ; lu une fois au
    démarrage (`State.git_version: Option<(u32, u32, u32)>`, champ ajouté : `State` n'en a pas) ; `pub(crate) fn require_git(found: Option<(u32,u32,u32)>) -> Result<(),
    v1::Error>` → `git_too_old` « Git 2.38 or newer required (found: 2.37.1) » ; appelé en tête de chaque bras J5 de
    `dispatch`. Sous 2.44 : une ligne `tracing::warn!` au démarrage (`GIT_NO_LAZY_FETCH` ignoré).
  - `config.rs` (en-tête : rien d'Orca, garde-fou de Nyris) :
    - `pub(crate) struct ConfigEntry { pub scope: String, pub origin: String, pub key: String, pub value: String }` ;
      `pub(crate) fn parse_config_list(z: &[u8]) -> Vec<ConfigEntry>` (format `-z` de `git config --list
      --show-origin --show-scope -z`, recoupé par un test sur le git réel).
    - `pub(crate) fn is_executable(key: &str, value: &str) -> bool` : la liste de la spec §5.2 (lecture :
      `core.fsmonitor` non booléen, `filter.<n>.{clean,smudge,process}`, `diff.<n>.{textconv,command}`, `diff.external`,
      `core.alternateRefsCommand` ; écriture et réseau : `core.sshCommand`, `core.gitProxy`, `core.askPass`,
      `credential.helper`, `credential.<url>.helper`, `gpg.program`, `gpg.<f>.program`, `core.editor`,
      `sequence.editor`, `merge.<n>.driver`, `remote.<n>.{uploadpack,receivepack}`, `submodule.<n>.update` qui commence
      par `!`) ; permis : `core.fsmonitor` booléen, `filter.lfs.*` dont la valeur commence par `git-lfs `.
    - `pub(crate) struct Classified { pub keys: Vec<ConfigEntry> /* exécutables, portée local|worktree ou
      sous-module */, pub hooks: Vec<String> /* .git/hooks hors *.sample, puis "core.hooksPath=<v>" */, pub global:
      Vec<ConfigEntry> /* system|global */ }` ; `Classified::hash(&self) -> String` (SHA-256 des couples `clé=valeur`
      triés, **sans** les crochets) ; `Classified::is_empty(&self) -> bool`.
    - `pub(crate) async fn classify(workspace: &Path) -> Result<Classified, v1::Error>` : `git config --list
      --show-origin --show-scope -z` dans l'espace, puis chaque `<common>/modules/**/config` par `git config --file <f>
      --list -z` (portée « sous-module ») ; file `Status`, `Read(GIT_TIMEOUT)`.
    - `pub(crate) struct Neutral { pub config: Vec<String>, pub env: Vec<(String, String)> }` ; `pub(crate) fn
      neutralize(c: &Classified) -> Neutral` (pure) : `credential.helper` et `credential.<url>.helper` → `<clé>=` puis
      un `<clé>=<v>` par valeur `system`/`global` dans l'ordre ; `core.sshCommand` local → `GIT_SSH_COMMAND` = valeur
      globale, sinon `ssh -o BatchMode=yes` ; `core.fsmonitor` commande → `core.fsmonitor=false` ; filtre `x` →
      `filter.x.clean=`, `filter.x.smudge=`, `filter.x.process=`, `filter.x.required=false` ; autres → `<clé>=`.
    - `pub(crate) fn ssh_configured(c: &Classified) -> bool` (pour `base_env`).
  - `trust.rs` (J3c) : `KINDS` gagne `"git-checkout"` (`[&str; 4]` ; l'import d'Orca, `Known::read` ~l. 380 et
    `learn` ~l. 408, boucle sur `KINDS` : sans rangée Orca de ce genre, sans effet). `approve` (`trust.rs:319`) résout
    le checkout par `config::checkout_kind(&db, &req.project_id)` puis rejette tout `file` hors `config::FILES` : pour
    `kind == "git-checkout"`, ce contrôle de `FILES` est **court-circuité avant**, et `file` doit valoir l'identifiant
    du checkout résolu depuis `req.project_id` (champ 1 de `HookTrust`, exigé : vide → `invalid_argument`) ;
    `always == true` → `invalid_argument`. `is_trusted` **ignore `always_trusted_at`** pour ce `kind` (décision de la
    spec : « Toujours pour ce projet » ne couvre pas `git-checkout`).
  - `scm/mod.rs` : `pub(crate) struct Scm` (champ `Projects.scm`) ; `Scm::trust_of(&self, checkout_id) ->
    Option<v1::GitTrust>` (cache rempli par chaque `classify`, jamais par la construction de l'instantané) ;
    `pub(crate) fn background_args(c: &Classified, approved: bool) -> Neutral` (non approuvé → `neutralize` ; approuvé
    → rien) ; lecteur partagé (C6 de la pré-vol, consommé par J5b T2 et J5c T2/T3) : `pub(crate) struct Reader { pub
    path: PathBuf, pub checkout_id: String, pub classified: Classified, pub approved: bool, pub neutral: Neutral }` et
    `pub(crate) async fn reader(ctx: &OpCtx, workspace_id: &str) -> Result<Reader, v1::Error>` : version
    (`require_git`), `classify`, `background_args` ; **jamais** `git_trust_required`.
    `pub(crate) async fn gesture_guard(ctx: &OpCtx, workspace_id: &str) -> Result<Gesture, v1::Error>` = `reader`, puis
    `git_trust_required` si `!classified.is_empty()` et `!approved` ; rend `Gesture { path, checkout_id, classified }`
    (`reader` a ainsi son appelant hors test dès cette tâche).
  - Snapshot : `Checkout.git_trust` lu de `Scm::trust_of` (absent tant qu'aucun relevé).
  - Création par Nyris = approuvée : `clone.rs` (clone réussi) et `add::create` (`git init` par `init_repo`, ~l. 241)
    appellent `db.trust_add(&checkout_id, &checkout_id, "git-checkout", &classify(..).hash(), now)` avec
    l'**identifiant de checkout** rendu par `register(...)`, jamais `req.path`.
- [ ] **Step 1 : tests rouges** :
  - `version.rs` : `parses_versions` (Apple, Windows, `2.38.0` accepté, `2.37.9` refusé avec « found: 2.37.9 »).
  - `config.rs` : `classifies_scopes_and_origins` (entrées locales, globales, d'inclusion ; `filter.lfs.clean=git-lfs
    clean -- %f` permis ; `core.fsmonitor=true` permis, `core.fsmonitor=./x` exécutable ; `submodule.a.update=!sh`
    exécutable, `=rebase` non) ; `neutralize_keeps_global_helpers` (local `credential.helper=evil`, global
    `osxkeychain`, système `manager` → `["credential.helper=", "credential.helper=manager", "credential.helper=osxkeychain"]`
    dans l'ordre système puis global ; `core.sshCommand` local + global `ssh -i k` → env `GIT_SSH_COMMAND=ssh -i k`,
    sans global → `ssh -o BatchMode=yes`) ; `hash_ignores_hooks`.
  - `trust.rs` : `always_does_not_cover_git_checkout` (checkout « toujours » → `is_trusted(git-checkout)` faux) ;
    `git_checkout_trust_validates_file` (`file` = id du checkout du projet → retenu ; `file` = `"nyris.yaml"` ou id
    d'un autre checkout → `invalid_argument` ; `project_id` vide → `invalid_argument` ; `always: true` →
    `invalid_argument`) ; `orca_import_never_yields_git_checkout` (import d'un profil Orca de test : aucune rangée
    `git-checkout`).
  - `tests/git.rs` (vrai git) : `parse_real_config_list` (dépôt avec `include.path` vers `./inclus` dans le worktree
    → l'entrée porte l'origine `file:…/inclus` et la portée `local`) ; `submodule_config_is_read` ;
    `nyris_clone_is_trusted` (clone par `ProjectClone` → `Checkout.git_trust.approved`) ; `git_too_old_blocks_j5_only`
    (démon de test avec un faux `git` en tête du `PATH` qui répond `git version 2.37.1` à `--version` et délègue le
    reste → `GitStatusGet` rend `git_too_old` « 2.37.1 », `ProjectList` et `RefSearch` répondent).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : approbation des dépôts, configuration locale neutralisée, git 2.38 exigé ».

### Task 4 : statut, résumé, `GitChanged`, veille, `GitWatch`, cadence, récupération périodique (voie D)

**Files :** Create `crates/nyris-daemon/src/scm/{status.rs,watch.rs}` ; Modify `crates/nyris-daemon/src/{scm/mod.rs,
projects/{discovery.rs,mod.rs,bases.rs,create.rs,delete.rs},server.rs}` ; Test : `#[cfg(test)]` de `status.rs`,
`watch.rs`, `discovery.rs`, `bases.rs`, `server.rs`, `tests/git.rs`.

**Interfaces :**
- Consumes : `GitCmd`, `Admission`, `reader`, `Reader`, `background_args`, `classify`, `git::{write_lock, common_dir,
  Mode::Net}`, `discovery::{Watch, Debounce, DEBOUNCE}` (`Watch` est privée, `discovery.rs:308` : elle ne devient
  `pub(crate)` que si `watch.rs` la nomme ; `DEBOUNCE` = 300 ms, `pub(crate)`), `shell::settings_object`
  (`terminals/shell.rs:444`), `Projects::disconnected(conn)`.
- Produces :
  - `status.rs` (en-tête : Orca `git-status-limit.ts`, `git-conflict-operation.ts:34-53`,
    `status-index-lock-wait.ts`) :
    - `pub(crate) const STATUS_LIMIT: usize = 1_000;` ; `pub(crate) struct Parsed { branch, head, detached, unborn,
      upstream, ahead, behind, stashes, entries: Vec<v1::GitEntry>, total: u32 }` ; `pub(crate) fn
      parse_porcelain_v2(z: &[u8], limit: usize) -> Parsed` (lignes `# branch.*`, `# stash N`, `1`, `2` avec ancien
      chemin, `u` → `conflict`, `?` ; sous-module par le champ `<sub>`).
    - `pub(crate) fn detect_operation(git_dir: &Path) -> Option<v1::GitOperationState>` : `MERGE_HEAD` → merge,
      `CHERRY_PICK_HEAD` → cherry_pick, `REVERT_HEAD` → revert, `rebase-merge/{msgnum,end}` → rebase (pas et total),
      `rebase-apply/{next,last}` avec `applying` → am, sinon rebase.
    - `pub(crate) fn conflict_labels(kind: &str, head_branch: &str, onto: &str, incoming: &str, subject: &str) ->
      (String, String)` (spec §5.9, réutilisée par J5b) : fusion « Actuel (HEAD · main) » / « Entrant
      (feature/x) » ; rebase « Actuel (base du rebase · origin/main) » / « Entrant (votre commit a1b2c3d « sujet ») » ;
      cherry-pick et revert « Entrant (commit a1b2c3d « sujet ») ».
    - `pub(crate) async fn read_status(ws: &Path, background: bool, neutral: &Neutral) -> Result<v1::GitStatus,
      v1::Error>` : `git status --porcelain=v2 -z --branch --show-stash -unormal --ignore-submodules=dirty`, file
      `Status`, `Read(STATUS_TIMEOUT)` ; attend le `write_lock` de l'espace s'il est pris ; `index.lock` présent →
      sondé toutes les 50 ms pendant 1 s, puis `Err` « reporté » (relu au prochain événement) ; `head_pushed` par
      `merge-base --is-ancestor HEAD @{u}` ; `head_message` (`log -1 --format=%B`, ≤ 64 Kio) et `template` (`config
      --path commit.template`, fichier ≤ 64 Kio) relus seulement quand `head` change ; `fetched_at` = mtime de
      `FETCH_HEAD` ; `revision` croissant par espace.
  - `scm/mod.rs` — état par espace : `Scm::status(&self, ctx, workspace_id) -> Result<v1::GitStatus, v1::Error>`
    (bras `GitStatusGet`, file `Interactive`, toujours relu, configuration par `reader`, jamais `gesture_guard`) ; `Scm::summary(&self, id) -> Option<v1::GitSummary>`
    (instantané : `Workspace.git`) ; un résumé changé → `projects.changed()` au plus une fois par 2 s ; chaque relecture
    → `GitChanged { kinds: ["status"] }` si le statut a changé.
  - Cadence (`watch.rs`, en-tête : Orca `use-worktree-git-status-observation.ts:42-51`,
    `coalesced-poll-runner.ts:26`) : `pub(crate) struct Cadence` (pure, horloge passée) : `on_event(now)` (anti-rebond
    125 ms), `next_due(&self) -> Instant` (≥ 3 s après la dernière relecture ; sûreté 60 s si montré ; 2 min si
    terminal vivant ; 15 min sinon), `finished(now, took: Duration)` (intervalle suivant `max(min, min(took, 5 min))`) ;
    `truncated` → relecture automatique suspendue jusqu'au prochain geste (`Cadence::resume`).
  - Veille (`discovery.rs`) : aujourd'hui `Watch::concerned(&self, event: &notify::Event) -> Vec<String>` ne réagit
    qu'à `HEAD`, `worktrees` et `worktrees/<x>`, et `Watch::arm(&mut self, watcher) -> Vec<String>` surveille `<common>`
    en `NonRecursive` et `<common>/worktrees` en `Recursive` : rien de `refs/**`, ni du contenu de `rebase-merge/` ou
    `rebase-apply/`, n'arrive. Après la tâche : `Watch::concerned(&self, event) -> Vec<(String /*checkout*/, Change)>`
    avec `pub(crate) enum Change { Worktrees, Refs, Status }` (enum neuve ; appelants dans la boucle de `Watch`) ;
    `arm` surveille en plus `<common>/refs` en `Recursive`, et `<gitdir>/rebase-merge`, `<gitdir>/rebase-apply` en
    `Recursive` tant qu'ils existent (réarmés quand le `NonRecursive` du gitdir voit leur création). Fichiers vus par le
    `NonRecursive` du gitdir : `index`, `HEAD`, `MERGE_HEAD`, `CHERRY_PICK_HEAD`, `REVERT_HEAD`, `REBASE_HEAD`,
    `packed-refs`, `FETCH_HEAD` (gitdir principal : `<common>/` ; lié : `<common>/worktrees/<nom>/`, déjà récursif).
    Dossiers `rebase-merge/`, `rebase-apply/` (création, retrait, contenu) → `Status` ; `refs/**`, `packed-refs`,
    `FETCH_HEAD` → `Refs` ; `worktrees`, `worktrees/<x>` → `Worktrees` (comportement J3 gardé). `Refs` →
    `GitChanged{refs}` + relecture du statut. `watch.rs` : `pub(crate) struct TreeWatch` : veille récursive de
    l'arbre des espaces montrés **ou** à terminal vivant sous macOS et Windows, montrés seulement sous Linux ; un
    événement dans `.git/` ignoré (déjà couvert) ; chaque événement → `Cadence::on_event`.
  - `GitWatch` : `Scm::watch(&self, conn: u64, ids: Vec<String>)` remplace l'ensemble montré de cette connexion ;
    `Projects::disconnected` le libère. « Montré » = dans l'union des ensembles.
  - Récupération périodique : toutes les `git.auto_fetch_min` minutes (lu dans `settings.json`, défaut 10, 0 =
    jamais), pour chaque emplacement qui a un espace montré, tant qu'au moins une connexion montre un espace :
    `fetch --prune --quiet`, file `Background`, `Kind::Net`, `-c core.hooksPath=<données>/git/empty-hooks` (dossier vide
    créé au démarrage), plus `background_args` ; échec silencieux (une ligne `tracing::debug!`). Elle n'entre pas au
    registre des opérations (aucune `Operation`, donc aucun `workspace_id` vide) : elle ne touche pas l'arbre.
  - `server.rs` : bras 47–48 ; `CAPABILITIES` (`server.rs:43`) gagne `CAP_GIT` (10 entrées) ; `ClientCaps.git: bool`
    lu par `ClientCaps::from_hello` (`server.rs:268-330`) ; `ClientCaps::forwards` : `GitChanged` aux seuls clients
    `git.v1`. Les tests de `server.rs` qui figent la liste (~l. 1887–1915, `J3_CAPS`, `tabs_caps`) sont mis à jour.
    `CAP_SETUP_TRUST_ONLY` (démon seul) reste tel quel.
  - Neutralisation des appels git de J3 (report C1 de la pré-vol, `progress.md` ; aucun `gesture_guard` sur `create`
    ni `delete`, qui ne demandent jamais d'approbation git) :
    - lectures : `status --porcelain` d'`advance` (`bases.rs:352`) et `dirty_files` (`delete.rs:123`, appel ~l. 128)
      passent `background_args` (un filtre coupé peut faire paraître un fichier sale : la suppression est alors refusée
      en `dirty_worktree`, sens sûr) ;
    - écritures d'arrière-plan : `fetch_base` (`bases.rs:294`) et le `merge --ff-only` / `update-ref` d'`advance` (par
      `git::detached`, ~l. 358) tournent avec `-c core.hooksPath=<données>/git/empty-hooks` et `background_args` ;
      checkout non approuvé à configuration non vide → `advance` sauté, rendu `Refresh::SkippedUntrusted` (variante
      neuve de `enum Refresh`, `bases.rs:309`) ;
    - `create.rs` (~l. 435-439, `match` sur `Refresh::*`) : bras `Some(Refresh::SkippedUntrusted) =>
      Some("base_refresh_untrusted".into())` ; un espace créé pendant ce saut part de la dernière base locale. Le texte
      français de `base_refresh_untrusted` entre dans `sidebar::warning_text` en tâche 10 (la voie D ne touche pas
      l'app).
- [ ] **Step 1 : tests rouges** :
  - `status.rs` : `porcelain_v2_cases` (renommage avec ancien chemin, copie, chacun des 7 types de conflit,
    sous-module, non suivi, `branch.ab +2 -1`, `(detached)`, `(initial)` → `unborn`, `# stash 3`) ;
    `truncates_at_1000` (1 200 entrées → 1 000, `total == 1200`) ; `detects_operations` (dossiers fabriqués :
    `rebase-merge` 3/7, `MERGE_HEAD`, `rebase-apply` + `applying` → am) ; `conflict_labels_by_role` (fusion, rebase,
    cherry-pick : libellés exacts ci-dessus).
  - `watch.rs` (horloge passée) : `cadence_rules` (100 événements en 2 s → une relecture à +125 ms, la suivante ≥ 3 s
    après ; une relecture de 4 s → suivante ≥ 4 s ; montré sans événement → 60 s ; terminal vivant → 2 min ; sinon
    15 min) ; `linux_watches_shown_only` (fonction pure `wants_tree_watch(os, shown, live)`).
  - `discovery.rs` : `concerned_classifies_paths` (`refs/heads/x` → `Refs`, `packed-refs` → `Refs`, `index` du
    principal → `Status`, `worktrees/a/index` → `Status` de l'espace `a`, `rebase-merge/msgnum` → `Status`,
    `worktrees/a` → `Worktrees`).
  - `bases.rs` : `refresh_statuses` étendu (checkout non approuvé à `filter.x.clean` local → `SkippedUntrusted`, base
    locale inchangée).
  - `server.rs` : `git_changed_only_to_git_clients` ; `capabilities_unchanged_before_status` (tâche 1) devient
    `hello_announces_git_cap`.
  - `tests/git.rs` : `file_change_in_shown_space_emits_status` (`GitWatch` de l'espace, fichier écrit →
    `GitChanged{status}` en moins de 500 ms, échéance `harness::wait`) ; `terminal_commit_emits_refs` (`git commit`
    par `sh_git` → `GitChanged{refs}`) ; `background_status_never_runs_local_commands` (dépôt « d'archive » : `.git`
    copié avec `core.fsmonitor=./fsm`, `diff.x.textconv=./tc`, `filter.x.clean=./cl` posé par un `include.path` vers
    `./inclus` dans le worktree, un `includeIf "onbranch:autre"` qui pose `filter.y.clean=./cl2` puis `checkout autre`,
    et un sous-module à `filter.z.clean=./cl3` ; chaque script écrit un témoin ; `GitStatusGet` et une relecture
    d'arrière-plan → **aucun** témoin ; report C1 : les quatre appels J3 aussi, comptés par un faux fsmonitor et un
    crochet `post-merge` témoins — `WorkspaceCreate` qui rafraîchit la base (`fetch_base` puis `advance`) et
    `WorkspaceDelete` (`dirty_files`) → aucun témoin, avertissement `base_refresh_untrusted` rendu) ; `background_fetch_skips_hooks` (`reference-transaction` témoin, récupération
    périodique forcée par un réglage de test → aucun témoin, `FETCH_HEAD` mis à jour).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : statut git vivant, veille, cadence et récupération périodique ».

### Task 5 : migration `0009`, journal, instantanés, `cat-file`, `GitUndo` (voie D)

**Files :** Create `crates/nyris-daemon/migrations/0009_git.sql`, `crates/nyris-daemon/src/db/scm.rs`,
`crates/nyris-daemon/src/scm/{catfile.rs,snapshot.rs,journal.rs,undo.rs}` ; Modify `crates/nyris-daemon/src/{db.rs,
scm/mod.rs,server.rs}` ; Test : `#[cfg(test)]` de `db/scm.rs`, `snapshot.rs`, `undo.rs`, `tests/db.rs`, `tests/git.rs`.

**Interfaces :**
- Consumes : `GitCmd`, `gesture_guard`, `git::write_lock`, `sha256_hex`, `operations::start` (J3c).
- Produces :
  - `0009_git.sql` (spec §5.4, quatre tables) : `git_undo (id INTEGER PRIMARY KEY, workspace_id TEXT NOT NULL, op TEXT
    NOT NULL, label TEXT NOT NULL, refs_json TEXT NOT NULL, head_before TEXT, head_after TEXT, snapshot_json TEXT,
    created_at INTEGER NOT NULL)` + index `(workspace_id, id)` ; `review_notes (id TEXT PRIMARY KEY, workspace_id,
    path, side, line_start, line_end, body, source, state, created_at, updated_at, sent_at)` ; `daemon_settings (key
    TEXT PRIMARY KEY, json TEXT NOT NULL)` ; `workspace_space (workspace_id TEXT PRIMARY KEY, bytes INTEGER,
    reclaimable_bytes INTEGER, scanned_at INTEGER)`. Ajoutée à `MIGRATIONS` (`db.rs`, seul tableau à étendre : `(9,
    "0009_git")` après `(8, "0008_tab_hints")`). `git_undo` et `daemon_settings` ont du code en J5a.
  - `db/scm.rs` (`db/` n'a aujourd'hui que `projects.rs`) : `pub struct UndoRow { id, workspace_id, op, label, refs:
    Vec<RefMove>, head_before, head_after, snapshot: Vec<PathSnap>, created_at }` (`RefMove { name, before:
    Option<String>, after: Option<String> }`) ; `Db::undo_push(&self, row) -> rusqlite::Result<i64>` (garde les 20
    dernières de l'espace) ; `undo_last(&self, ws) -> Option<UndoRow>` ; `undo_delete(&self, id)`. Réglages du démon
    (report C7, consommés par J5d T1 et J5e T4) : `Db::setting_get(&self, key: &str) ->
    rusqlite::Result<Option<serde_json::Value>>` et `Db::setting_put(&self, key: &str, v: &serde_json::Value) ->
    rusqlite::Result<()>` sur `daemon_settings` ; jamais dans la table `meta` (`Db::meta_get/meta_set`, texte J3).
    Méthodes `pub` de `Db` (module `pub mod db` du crate, comme `meta_get` et `trust_add`) : hors de la règle C6, leur
    premier appelant est J5d.
  - `catfile.rs` (en-tête : Orca `git-cat-file-batch-pool.ts`) : `pub(crate) async fn read_blob(checkout: &Path, sha:
    &str, max: usize) -> Result<Vec<u8>, v1::Error>` ; un processus `git --no-optional-locks -c core.fsmonitor=false
    cat-file --batch` par emplacement, fermé après 5 s d'inactivité ; **refuse tout ce qui n'est pas un sha** (40 ou
    64 hexadécimaux) ; `missing` → `undo_stale` « snapshot pruned by git gc ».
  - `snapshot.rs` : `pub struct PathSnap { path, blob: Option<String>, mode: u32, index_blob: Option<String>,
    index_mode: Option<u32>, tracked: bool, disk_hash: String /* après ; "" = absent */ }` ; `pub(crate) async fn
    take(ws: &Path, paths: &[String]) -> Result<Vec<PathSnap>, v1::Error>` (dossiers non suivis dépliés en fichiers ;
    `hash-object -w --no-filters --stdin-paths` ; `ls-files -s -z`) ; `pub(crate) fn seal(snaps: &mut [PathSnap], ws:
    &Path)` (empreinte du disque après l'écriture : SHA-256 des octets et du mode, en processus) ; `pub(crate) async
    fn restore(ws: &Path, checkout: &Path, snaps: &[PathSnap]) -> Result<Vec<String> /* refusés */, v1::Error>`
    (chemin dont l'empreinte actuelle ≠ `disk_hash` → refusé, les autres remis : contenu par `read_blob`, mode, lien
    symbolique ; entrée d'index par `update-index --index-info`).
  - `journal.rs` : constantes des sortes d'opération (report C14, consommées par la tâche 8 et J5e T5), une par ligne
    du tableau §5.12 : `pub(crate) const OP_COMMIT: &str = "commit"`, `OP_AMEND = "amend"`, `OP_DISCARD = "discard"`,
    `OP_CHECKOUT = "checkout"`, `OP_BRANCH_CREATE = "branch_create"`, `OP_BRANCH_DELETE = "branch_delete"`,
    `OP_BRANCH_RENAME = "branch_rename"`, `OP_TAG_CREATE = "tag_create"`, `OP_TAG_DELETE = "tag_delete"`,
    `OP_STASH_PUSH = "stash_push"`, `OP_STASH_APPLY = "stash_apply"`, `OP_STASH_POP = "stash_pop"`, `OP_STASH_DROP =
    "stash_drop"`, `OP_RESET = "reset"`, `OP_RESET_HARD = "reset_hard"`, `OP_MERGE = "merge"`, `OP_REBASE = "rebase"`,
    `OP_CHERRY_PICK = "cherry_pick"`, `OP_REVERT = "revert"`, `OP_PULL = "pull"`, `OP_UNDO = "undo"` ; `plan` et
    `label` ne matchent que sur elles. `pub(crate) struct Pending` ; `pub(crate) async fn begin(ws: &Path, ws_id: &str, op: &str, label:
    String, refs: &[&str]) -> Result<Pending, v1::Error>` (`rev-parse` de HEAD symbolique et de chaque référence) ;
    `Pending::with_snapshot(self, Vec<PathSnap>) -> Pending` ; `Pending::finish(self, ctx: &OpCtx) ->
    Result<(), v1::Error>` (valeurs d'après, `undo_push`) ; `pub(crate) fn label(op: &str, detail: &str) -> String`
    (« Commit « <sujet> » », « Modification du dernier commit », « Abandon de N fichiers », « Extraction de <b> »,
    « Branche <b> créée / supprimée / renommée », « Tag <t> créé / supprimé », « Remisage », « Application du stash »,
    « Restauration du stash », « Stash supprimé », « Réinitialisation (<mode>) », « Fusion de <b> », « Rebase sur <b> »,
    « Cherry-pick de <sha7> », « Revert de <sha7> », « Tirer », « Annulation »).
  - `undo.rs` : `pub(crate) enum Step { ResetSoft(String), DeleteHead, ResetKeep(String), Checkout(String),
    DeleteRef(String), SetRef(String, String), RenameBranch(String, String), StashPop(String), StashStore(String),
    Restore }` ; `pub(crate) fn plan(row: &UndoRow, now: &RefsNow) -> Result<Vec<Step>, v1::Error>` (pure ; la table de
    la spec §5.12 ligne par ligne ; `RefsNow { refs: HashMap<String, Option<String>>, head: Option<String>,
    operation: bool }` est lu par `undo` juste avant ; une référence qui ne vaut plus `after` → `undo_stale` « The history moved since:
    commit made in the terminal? » ; `RefsNow.operation` présent → `conflicts` « abort the operation in progress
    first ») ; `pub(crate) async fn undo(ctx, req: v1::GitUndo) -> Result<v1::UndoPlan, v1::Error>` : journal vide →
    `nothing_to_undo` ; `gesture_guard` ; recoupe `HEAD@{0}` (reflog) quand HEAD a bougé ; `already_pushed` si `after`
    est ancêtre de `@{u}` ; `dry_run` → plan seul (`steps` en français) ; sinon exécute sous `write_lock`, retire la
    ligne annulée et **journalise l'annulation** (`op = "undo"`, références avant/après et instantané des chemins
    qu'elle réécrit), rend `done = true` et `refused_paths`. Bras 54.
- [ ] **Step 1 : tests rouges** :
  - `tests/db.rs` : `migration_0009_applies_on_0008_base` (base `0008` avec un terminal → quatre tables, terminal
    intact ; même motif que le test de `0008` de `tests/db.rs`) ; `db/scm.rs` : `undo_keeps_twenty` (22 lignes → 20,
    les deux plus anciennes parties) ; `settings_round_trip` (`setting_put("forge.x", {"a":1})` puis `setting_get` →
    même valeur ; clé absente → `None`).
  - `undo.rs` : `plan_per_operation` (une ligne par entrée du tableau §5.12 : commit et amend → `ResetSoft(before)` ;
    premier commit (`head_before` vide) → `DeleteHead` ; fusion, rebase, cherry-pick, revert, tirer, réinitialisation →
    `ResetKeep` ; dure → `ResetKeep` + `Restore` ; extraction → `Checkout(avant)` ; branche créée → `DeleteRef` si
    elle vaut encore `after` ; supprimée → `SetRef` ; renommée → `RenameBranch` ; tag idem ; remisage →
    `StashPop(sha)` ; application → `Restore` ; pop → `Restore` + `StashStore` ; stash supprimé → `StashStore` ;
    abandon → `Restore`) ; `stale_when_ref_moved` ; `refused_during_operation`.
  - `tests/git.rs` (opérations faites par `sh_git` entre `journal::begin` et `finish`) : `undo_commit_keeps_staged` ;
    `undo_first_commit_unborn` ; `undo_tag_deleted_restores_annotated` (tag annoté supprimé → recréé sur son objet
    tag) ; `undo_stash_push_guarded` (`stash@{0}` remplacé entre-temps → `undo_stale`) ; `undo_stale_after_terminal_commit` ;
    `undo_dry_run_lists_steps_and_pushed` (commit poussé → `already_pushed`) ; `undo_of_undo` (annuler deux fois
    revient à l'état du commit) ; `pruned_blob_fails_clearly` (blob d'instantané retiré par `git prune --expire=now` →
    `undo_stale` « pruned »).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : journal des opérations git et annulation ».

### Task 6 : indexer, marquer résolu, abandonner, valider, modifier le dernier commit (voie D)

**Files :** Create `crates/nyris-daemon/src/scm/{stage.rs,commit.rs}` ; Modify `crates/nyris-daemon/src/{scm/mod.rs,
server.rs (bras, `WriteGate::closing`),projects/operations.rs}` ; Test : `#[cfg(test)]` de `operations.rs`,
`stage.rs`, `commit.rs`, `tests/git.rs`.

**Interfaces :**
- Consumes : `gesture_guard`, `GitCmd`, `snapshot::{take, seal}`, `journal::{begin, label}`, `operations::{start,
  OpHandle}`, `redact`, `Scm::status`.
- Produces :
  - `stage.rs` :
    - `pub(crate) fn has_markers(text: &[u8]) -> bool` : une ligne qui commence par `<<<<<<< ` ou `>>>>>>> `, ou qui
      vaut exactement `=======` (fin `\r` retirée) ; un fichier binaire (NUL dans les 8 192 premiers octets) n'en a
      jamais.
    - `pub(crate) async fn stage(ctx, req: v1::GitStage) -> Result<(), v1::Error>` : `hunk` présent → `unsupported`
      (J5b) ; `unstage` → `reset -q --` (HEAD sans commit : `rm --cached -q --`) ; sinon `add --` ; au-delà de 50
      chemins, `--pathspec-from-file=- --pathspec-file-nul` sur stdin (Orca) ; un chemin en conflit sans `take` →
      `conflicts` « conflict markers left in <path> » s'il a des marqueurs ; `take` → `checkout --ours|--theirs --`
      puis `add` (côté absent de l'index : `rm -q --`) ; `Cadence::resume` (geste).
    - `pub(crate) async fn discard(ctx, req: v1::GitDiscard) -> Result<(), v1::Error>` : `hunk` présent →
      `unsupported` ; chemins suivis → `restore --worktree --` ; non suivis → supprimés ; avant : taille des non suivis
      (`std::fs`, liens non suivis, arrêt dès 100 Mo) ; au-delà de 100 Mo sans `allow_permanent` → `too_large`
      « <N> bytes of untracked files » ; avec : suppression définitive, rien au journal ; sinon `snapshot::take`,
      écriture, `seal`, journal `discard`.
  - `commit.rs` : `pub(crate) async fn commit(ctx, req: v1::GitCommit) -> Result<v1::response::Result, v1::Error>` →
    `OperationStarted` (kind `git-commit`, file `Interactive`, `Kind::Long`, ligne de stderr → `OperationProgress`) ;
    `git commit -F -` (message sur stdin, jamais en argument) ; `--amend` si `amend` ; fusion en cours →
    `commit --no-edit --cleanup=strip` ; `git am` en cours → `conflicts` « git am in progress » ; `then` autre que
    `NONE` → `unsupported` jusqu'à la tâche 7. Codes : `signing_failed` (stderr « gpg failed to sign », « error:
    Couldn't load public key », « failed to write commit object » avec signature active) ; `hook_failed` (crochet
    `pre-commit` ou `commit-msg` présent et échec sans autre motif connu) ; message = fin masquée du stderr (4 Kio).
    Journal `commit` / `amend` (premier commit : `head_before` vide).
  - Attente du `write_lock` dans un gestionnaire tenu par `WriteGate::run` (`GitStage`, `GitDiscard`, `GitUndo`) :
    `select!` avec `pub(crate) fn WriteGate::closing(&self) -> impl Future<Output = ()>` (**à ajouter** : `WriteGate`
    n'a que `enter`, `run`, `hold`, `close` ; futur prêt dès que `close()` commence) → refus `db` comme J3 ; un push
    abandonné qui tient le verrou ne bloque donc jamais la fermeture de la barrière. Dans une opération (`GitCommit`,
    tâches 7 et 8), l'attente du `write_lock` passe par `OpHandle::or_cancelled` : l'annulation que `shutdown` envoie
    la libère (`cancelled`).
  - `operations.rs` — règle des opérations git (décision du propriétaire, `progress.md`), posée dans `start` sous le
    même verrou qu'aujourd'hui :
    - `fn is_git(kind: &str) -> bool { kind.starts_with("git-") }` ; deux opérations du même `workspace_id` non vide
      sont en conflit (`conflict` « workspace X is already being changed ») **sauf si toutes deux sont `git-*`** :
      un `git-*` ignore les autres `git-*` (le `write_lock` les sérialise), alors que `create`, `clone` et `delete`
      restent en conflit avec un `git-*` en cours, et un `git-*` avec eux, dans les deux sens ;
    - un `git-*` à `workspace_id` vide → `invalid_argument` (jamais de `workspace_id` vide : `start` ne vérifierait
      plus rien et `WorkspaceDelete` pourrait supprimer l'arbre sous un push) ;
    - une entrée en cours = `error.is_none()`, **abandonnée comprise** (tâche 7) : une suppression reste refusée tant
      que git vit. Le refus anticipé de `delete.rs` (~l. 188, `operations.list()` lu avant `dirty_files`, `conflict`
      « this workspace is already being deleted ») voit déjà toute opération du même espace, `git-*` comprises : il
      passe avant le contrôle `dirty_worktree` et reste tel quel (l'app affiche le texte de `conflict`, pas le
      message).
  - `operations.rs` : une opération de sorte `git-*` finie en erreur **n'est pas gardée** (`OpHandle::finish`, qui
    garde aujourd'hui toute erreur jusqu'à `cancel`, la retire de la liste pour `is_git(kind)`), mais `OperationDone`
    part quand même (le panneau l'affiche) : la barre de gauche ne se remplit pas de cartes d'échec de push.
  - Bras 49, 50, 51.
- [ ] **Step 1 : tests rouges** :
  - `operations.rs` (écrits **en premier** : les tâches 7 et 8 en dépendent) : `git_ops_ignore_each_other`
    (`git-push` en cours, `start(git-commit)` du même espace → `Ok`) ; `delete_refused_while_git_runs` (`git-fetch`
    en cours → `start(delete)` du même espace → `conflict`) ; `git_refused_while_delete_runs` (`delete` en cours →
    `start(git-commit)` → `conflict`) ; `git_op_needs_workspace` (`git-commit` à `workspace_id` vide →
    `invalid_argument`) ; `failed_git_op_dropped` (`done(Err)` d'un `git-push` → liste vide, `OperationDone` publié ;
    `done(Err)` d'un `create` → gardé comme en J3c).
  - `stage.rs` : `markers_detected` (`<<<<<<< HEAD` → vrai ; `========` seul → faux ; `=======\r` → vrai ; texte avec
    NUL → faux).
  - `tests/git.rs` :
    - `stage_unstage_round_trip` (fichier modifié → indexé → désindexé ; 60 chemins passent par stdin) ;
      `unstage_on_unborn_head`.
    - `mark_resolved_refuses_markers` (fusion en conflit ; `GitStage` du fichier → `conflicts` ; marqueurs retirés →
      indexé) ; `take_current_and_incoming` (fusion : `take = CURRENT` → contenu de `:2:` ; rebase : `take = INCOMING`
      → contenu du commit de l'utilisateur ; UD avec `take` du côté supprimé → fichier retiré de l'index).
    - `undo_discard_restores_only_discarded` (7 fichiers modifiés, 1 abandonné, `GitUndo` → seul lui revient, les 6
      autres intacts ; un second abandon de 2 fichiers, l'un réécrit ensuite par « un agent » → `refused_paths` le
      nomme, l'autre revient ; un non suivi abandonné puis rendu).
    - `large_untracked_discard_needs_permission` (non suivi de 101 Mo créé par `File::set_len` → `too_large` ;
      `allow_permanent` → supprimé, `GitUndo` → `nothing_to_undo`).
    - `commit_and_amend` (message multiligne par stdin, l'argv de git ne le contient pas — faux crochet
      `pre-commit` qui écrit `ps -o args= $PPID`) ; `amend` → même parent ; `GitUndo` → `reset --soft`.
    - `first_gesture_asks_once` (dépôt d'archive avec `pre-commit` témoin : `GitCommit` → `git_trust_required`,
      témoin absent ; `HookTrust(git-checkout)` → le commit fait tourner le crochet ; modifier le crochet ne redemande
      rien ; ajouter `diff.x.textconv` local → redemande).
    - `hook_and_signing_errors` (`pre-commit` qui sort en 1 → `hook_failed` ; `commit.gpgsign=true` avec
      `gpg.program=false` approuvé → `signing_failed`) ; `failed_git_op_not_kept` (commit en échec → absent de
      `ProjectSnapshot.operations` après `OperationDone`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : indexer, abandonner, valider, modifier le dernier commit ».

### Task 7 : pousser, forcer, tirer, récupérer, publier, synchroniser (voie D)

**Files :** Create `crates/nyris-daemon/src/scm/remote.rs` ; Modify `crates/nyris-daemon/src/{scm/{mod.rs,commit.rs},
projects/operations.rs,server.rs}` ; Test : `#[cfg(test)]` de `remote.rs`, `operations.rs`, `tests/git.rs`.

**Interfaces :**
- Consumes : `GitCmd` (`Kind::Net`), `git::run_net`, `gesture_guard`, `journal` (`OP_PULL`), `operations::{start,
  cancel, shutdown}`, `OpHandle::{cancelled, or_cancelled, progress, done}`, règle `is_git` de la tâche 6.
- Produces :
  - `remote.rs` (en-tête : Orca `git-remote-error.ts:219-237`) :
    - `pub(crate) fn classify_remote_error(stderr: &str) -> RemoteError` (pure) : `Divergent` (« Need to specify how to
      reconcile divergent branches »), `DirtyForRebase` (« cannot pull with rebase: You have unstaged changes », « Your
      local changes … would be overwritten »), `NonFastForward` (« [rejected] … (non-fast-forward) », « fetch first »),
      `StaleLease` (« stale info »), `Protocol`, `Other`.
    - `pub(crate) async fn remote_op(ctx, req: v1::GitRemoteOp) -> Result<v1::response::Result, v1::Error>` →
      `OperationStarted` (kinds `git-fetch`, `git-pull`, `git-push`…) ; fetch = `fetch --prune` (sans `write_lock`) ;
      pull = `pull` (honore `pull.rebase` et `branch.<b>.rebase`), `Divergent` → relancé une fois avec `--no-rebase`,
      `DirtyForRebase` → `dirty_worktree` (l'app propose « Remiser et tirer »), `autostash` → `--autostash` (jamais
      sans) ; `fast_forward` = `pull --ff-only` ; push : sans amont → `push --set-upstream <remote> <branche>`, `force`
      → `--force-with-lease --force-if-includes`, `NonFastForward` / `StaleLease` → `rejected_non_fast_forward` ;
      publish = push avec `--set-upstream` ; sync = pull puis push. Pull et push prennent le `write_lock` ; tout passe
      par `run_net`. `remote` vide → amont de la branche, sinon `origin`, sinon le seul distant.
    - Journal de la partie locale du tirer (`op = OP_PULL`, HEAD et la branche).
  - `-c merge.conflictStyle=diff3` sur le tirer (décision 8).
  - Annulation d'une opération réseau : `operations::cancel` (`operations.rs:228-240`) ne fait que basculer le
    `watch` d'annulation et rend `Ok` tout de suite ; c'est la tâche git qui pose l'abandon. Dans `remote_op`, le futur
    de `run_net` est épinglé et couru en `select!` contre `OpHandle::cancelled()` ; à l'annulation :
    `handle.abandon()`, puis la tâche **continue d'attendre le même futur** (le `write_lock` et le créneau réseau
    restent tenus par lui jusqu'à la vraie fin), jette le résultat et finit par `handle.done(Err(cancelled))`.
  - `operations.rs` : `Entry` gagne `abandoned: bool` (état interne, hors proto) ; `pub(crate) fn
    OpHandle::abandon(&self)` : `abandoned = true`, `progress("abandoning", None, "")` (instantané et
    `OperationProgress` ; l'app affiche « abandonnée, en cours de fin »), puis `ended.notify_waiters()`. L'entrée reste
    dans la liste avec `error == None` : une suppression de l'espace reste refusée (`conflict`, tâche 6) tant que git
    vit, un `git-*` suivant démarre et attend le verrou.
  - Arrêt : `operations::shutdown` (`operations.rs:279-300`) annule tout puis attend `SHUTDOWN_WAIT` (5 s) ; sa
    condition de fin, lue **sous le verrou `ops`** (`list()` rend des `v1::Operation` et perd le drapeau), devient
    « chaque entrée a `error.is_some() || abandoned` ». Une opération réseau en cours reçoit l'annulation, s'abandonne
    aussitôt et ne retient plus l'arrêt ; un `GitCommit` qui attend le verrou sort en `cancelled` (`or_cancelled`), un
    `GitStage` en `db` (`WriteGate::closing`). À la fin du runtime, la tâche abandonnée est lâchée sans tuer git
    (`kill_on_drop(false)`, groupe à part, sortie dans un fichier) ; le `.log` orphelin part au démarrage suivant.
  - `commit.rs` : `then = PUSH | SYNC` enchaîne `remote_op` dans la même opération.
  - Bras 52.
- [ ] **Step 1 : tests rouges** :
  - `remote.rs` : `remote_errors_classified` (un stderr réel par cas, anglais).
  - `tests/git.rs` (distant nu `file://`) :
    - `push_pull_round_trip` (commit, push sans amont → amont posé ; second clone pousse ; pull avec
      `pull.rebase=true` → rebasé ; sans réglage et divergent → fusion `--no-rebase`) ;
      `fast_forward_only_refuses_divergence`.
    - `force_if_includes_refuses_unseen` (un autre clone pousse X ; récupération d'arrière-plan qui rapporte X ;
      `force` → `rejected_non_fast_forward`, X toujours au distant).
    - `dirty_rebase_pull_offers_autostash` (`pull.rebase=true`, fichier sale suivi → `dirty_worktree`, aucune
      remise faite (`stash list` vide) ; `autostash: true` → tiré, fichier sale gardé).
    - `cancelled_push_holds_lock_until_exit` (distant `ssh://faux/x`, faux `ssh` du test qui dort ; `OperationCancel`
      → `Ok` et `OperationProgress` de phase `abandoning` sans attente ; un `GitCommit` lancé ensuite rend
      `OperationStarted` (pas `conflict`) et son `OperationDone` n'arrive qu'après la sortie du faux `ssh` ;
      `WorkspaceDelete` de l'espace pendant ce temps → `conflict` ; à la sortie, `OperationDone` du push en
      `cancelled` ; aucun signal reçu par le faux `ssh`, vérifié par son témoin).
    - `operations.rs` : `abandoned_op_does_not_hold_shutdown` (`tokio::time::pause` ; un `git-push` qui s'abandonne à
      l'annulation sans finir → `shutdown` rend avant `SHUTDOWN_WAIT`, aucun avertissement « opérations encore en
      cours ») ; `abandon_publishes_phase` (`abandon()` → `OperationProgress { phase: "abandoning" }`, entrée gardée
      avec `error == None`).
    - `insteadof_ext_is_blocked` (`url.ext::sh -c x.insteadOf=file://` local approuvé → `protocol_blocked`).
    - `background_https_fetch_keeps_global_helper` (petit serveur HTTP du test sur `127.0.0.1:0` qui répond 401 ;
      `credential.helper` local non approuvé + helper global témoin → récupération d'arrière-plan : le témoin global
      est appelé, le local non).
    - `shutdown_not_blocked_by_abandoned_push` (push abandonné sur le faux `ssh`, un `GitStage` en attente du verrou,
      `Shutdown` → le démon sort en moins de `SHUTDOWN_WAIT` (échéance `harness::wait` de 4 s), `GitStage` refusé en
      `db`, le faux `ssh` toujours vivant et sans signal).
    - `commit_then_push` (`then = PUSH` → une seule opération, distant à jour).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : pousser, tirer, récupérer, synchroniser ».

### Task 8 : `GitRefOp` — extraction, branches, tags, stash, réinitialisation, fusion, rebase, cherry-pick, revert, continuer (voie D)

**Files :** Create `crates/nyris-daemon/src/scm/refs.rs` ; Modify `crates/nyris-daemon/src/{scm/mod.rs,server.rs}` ;
Test : `#[cfg(test)]` de `refs.rs`, `tests/git.rs`.

**Interfaces :**
- Consumes : `gesture_guard`, `GitCmd`, `journal` (constantes `OP_*` de la tâche 5, report C14 : jamais de chaîne
  littérale), `snapshot::take`, `operations::start` (règle `is_git` de la tâche 6 ; `write_lock` attendu par
  `OpHandle::or_cancelled`), `status::detect_operation`.
- Produces :
  - `pub(crate) fn ref_args(req: &v1::GitRefOp) -> Result<Vec<OsString>, v1::Error>` (pure ; nom vide ou commençant
    par `-` → `invalid_argument`, noms passés après `--` quand git l'accepte) : checkout `switch` (branche) ou
    `switch --detach` ; branch_create `branch <name> [<target>]`, avec `checkout` → `switch -c <name> [<target>]`
    (« Créer une branche ici ») ; rename `branch -m` ; delete `branch -d` (`force` → `-D`) ; tag create `tag [-a -m
    <message>]` ; tag delete `tag -d` ; stash push `stash push [-m <message>]` ; apply / pop / drop sur `name` (défaut
    `stash@{0}`) ; reset `reset --soft|--mixed|--hard|--keep <target>` ; merge `merge --no-edit <target>` ; rebase
    `rebase <target>` ; cherry-pick, revert `--no-edit` ; continue (`rebase|cherry-pick|revert --continue`, fusion →
    `commit --no-edit`) ; abort ; skip.
  - `pub(crate) async fn ref_op(ctx, req) -> Result<v1::response::Result, v1::Error>` → `OperationStarted` (kind
    `git-ref`, file `Interactive`, `Kind::Long`) ; `-c merge.conflictStyle=diff3` sur merge, rebase, cherry-pick,
    revert ; `GIT_EDITOR=true` sur continue ; journal de chaque sorte sauf continue / abort / skip ; instantané avant
    `reset --hard`, `stash apply` et `stash pop` (chemins sales) ; un conflit laissé → `OperationDone` en succès,
    statut relu (le bandeau prend le relais).
  - Bras 53.
- [ ] **Step 1 : tests rouges** :
  - `refs.rs` : `args_per_kind` (une assertion d'argv par sorte ; `name = "-x"` → `invalid_argument`).
  - `tests/git.rs` : `ref_ops_then_undo` (extraction, branche créée / renommée / supprimée, tag, remiser, appliquer,
    restaurer, supprimer le stash, `reset --hard` avec un fichier sale : chaque opération puis `GitUndo` revient à
    l'état d'avant) ; `conflicts_of_each_kind` (fusion, rebase, cherry-pick, revert → statut avec `operation.kind` et
    conflits UU, UD, DU, AA, binaire ; marqueurs avec `|||||||` de diff3) ; `continue_without_editor` (rebase en
    conflit résolu → `CONTINUE` finit sans ouvrir d'éditeur) ; `undo_refused_during_rebase` (tirer qui conflictue,
    `GitUndo` → `conflicts` « abort », `ABORT` → état d'avant le tirer) ; `branch_here_from_detached` (HEAD détachée,
    `BRANCH_CREATE` + `checkout` → sur la branche).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : opérations de références et stash, journalisées ».

### Task 9 : app — barre de droite (bande, largeur, `ui.windows`, F6) (voie A)

**Files :** Create `crates/nyris-app/src/right_bar.rs` ; Modify `crates/nyris-app/src/{shell.rs,regions.rs,
windows/doc.rs,daemon_link.rs,tab_area.rs,main.rs (mod)}` ; Test : `#[cfg(test)]` de `right_bar.rs`, `regions.rs`,
`windows/doc.rs`, `daemon_link.rs`, `shell.rs`.

**Dépendance :** J4c fusionné (voies A et B). Sur `main` (`30e9210`) il n'y a pas de dossier `windows/` ; les types
ci-dessous sont ceux de `j4c-fenetres` (`3038792`), à relire sur `main` après la fusion.

**Interfaces :**
- Consumes (J4c) : `windows::doc::{WinRecord, WinKind { Full, Tabs }, WindowsDoc, record_from, record_json}`,
  `Link::update_record(&mut self, id: &str, cx: &mut Context<Self>, f: impl FnOnce(&mut WinRecord))` (écrit
  `WINDOWS_SAVE_DELAY` = 500 ms après le dernier changement), `Link::shells() -> Vec<(String, AnyWindowHandle,
  Entity<Shell>)>`, `Shell.window_id` ; (J4a, J4d) `Region` (`regions.rs`), `Shell.regions`, `Link::connection`,
  `LinkEvent::Connected`, `daemon_link::old_daemon_toast` (`daemon_link.rs:94`), `nyris_ui::zoom::{scaled,
  ui_zoom, set_ui_zoom}`, motif de poignée de `resizable` (gpui-kit, comme la barre de gauche dans `shell.rs`).
- Produces :
  - `windows/doc.rs` : `#[derive(Clone, Debug, PartialEq)] pub(crate) struct RightState { pub open: bool, pub panel:
    String, pub width: f32 }` (mêmes dérivations que `WinRecord`) ; `WinRecord.right: Option<RightState>` : lu par
    `record_from`, qui **retire la clé `right` d'`extra`** (sinon elle serait écrite deux fois), écrit par
    `record_json` (omise si `None`) ; illisible → `None`, autres clés gardées dans `extra` ; `WinRecord::new` la pose
    à `None`.
  - `right_bar.rs` (en-tête : Orca `right-sidebar-width.ts`) : `pub(crate) const BAND: f32 = 40.; DEFAULT_WIDTH: f32 =
    320.; MIN_WIDTH: f32 = 220.;` (px à 100 %) ; `pub(crate) fn clamp_width(w: f32, window: f32, left: f32) -> f32`
    (`max(MIN, min(w, window − 320 − left))`, `left` = barre de gauche + `BAND`, soit fenêtre − 320
    − barre de gauche − bande de 40 px (Orca : `occupiedWidth`) ; toutes valeurs à 100 % : l'appelant divise la largeur de la
    fenêtre et celle de la barre de gauche par `ui_zoom(cx)`) ; `pub(crate) enum Panel { Changes }` (`id()` `"changes"`,
    `label()` « Modifications ») ; `pub(crate) struct RightBar { open, panel, width, focus }` (entité par fenêtre
    `WinKind::Full`, aucune dans une fenêtre `WinKind::Tabs`) ; `RightBar::{toggle(cx), show(panel, window, cx)}` ;
    rendu : bande verticale (`TabList`, un `Tab` par panneau, icône + libellé AccessKit), zone du panneau (`TabPanel`
    nommé), poignée de largeur (une écriture d'`ui.windows` au relâché, via `Link::update_record(shell.window_id, …)`).
    **Tailles au zoom** : bande `scaled(BAND, cx)`, largeur peinte `scaled(width, cx)` ; `width` est enregistrée à
    100 % (largeur relâchée ÷ `ui_zoom(cx)`), de sorte qu'un changement de zoom ne réécrit pas `ui.windows`.
  - Bande à **une seule icône** en J5a (Modifications) : Revue (J5d) et Ports (J5e) arrivent avec leur plan, le menu
    de réordonnancement aussi (décision 12).
  - `regions.rs` : `Region` passe de 4 à 5 variantes, `Region::RightBar` entre `Main` et `StatusBar` ;
    `Region::ALL: [Region; 5]`, `next`/`prev` suivent. `shell.rs` : `regions: [FocusHandle; 5]` (et
    `std::array::from_fn` ~l. 192) ; le saut F6 (lectures de `Region::ALL` ~l. 657 et ~l. 709) saute `RightBar` quand
    la barre est fermée ou absente (démon sans `git.v1`, fenêtre d'onglets), comme `Tabs` quand la barre d'onglets est
    masquée.
  - Démon sans `git.v1` : barre non rendue. Toast : `old_daemon_toast(cx)` devient `pub(crate) fn
    old_daemon_toast(text: &str, cx: &mut App)`, **même identifiant** `OldDaemon` (un seul toast à l'écran), même
    bouton « Redémarrer le démon ». Appelants : `Link::connected` (~l. 504) — sans `CAP_LAYOUT_TABS` →
    `ReadOnly::OldDaemon.text()` (texte J4, prioritaire), sinon sans `CAP_GIT` → « Démon trop ancien : git
    indisponible » ; `tab_area.rs:219` → `ReadOnly::OldDaemon.text()`. `daemon_link::tests` gagne `pub(crate) const
    J5: [&str; 5]` (`J4` + `CAP_GIT`) pour les tests de panneau ; `J4` reste pour ce test-ci.
- [ ] **Step 1 : tests rouges** :
  - `right_bar.rs` : `width_bounds` (`clamp_width(500., 1000., 260.)` → 420 ; `(100., 1400., 0.)` → 220).
  - `windows/doc.rs` : `right_round_trip` (`{"right":{"open":true,"panel":"changes","width":300},"x":1}` → relu égal,
    `x` gardé, `right` absent d'`extra` et écrit une seule fois ; `right: 5` → `None`, document lisible).
  - `regions.rs` : `region_cycle` réécrit (boucle `0..5` ; Barre de gauche → Onglets → Zone → Barre de droite → Barre
    d'état ; `RightBar.prev() == Main`, `StatusBar.prev() == RightBar`). `shell.rs` : les tests qui bouclent `0..4`
    sur les régions (~l. 1470, ~l. 3362, ~l. 3455) repris pour 5 régions, barre fermée sautée.
  - `shell.rs` (faux démon `J5`) : `right_bar_closed_by_default` ; `toggle_persists_in_windows_doc` (ouverte, largeur
    300 → `ui.windows` porte `right` après `WINDOWS_SAVE_DELAY`, `advance_clock` ; relance du harnais → ouverte à
    300) ; `f6_reaches_right_bar_when_open` (fermée : F6 de Zone → Barre d'état ; ouverte : → Barre de droite) ;
    `no_right_bar_in_tab_window` (fenêtre `WinKind::Tabs` de J4c, tâche 4 de J4c : aucune entité `RightBar`, `cmd-l`
    sans effet) ; `right_bar_scales_with_zoom` (`set_ui_zoom(2.0, cx)` : bande peinte 80 px, largeur enregistrée 320
    peinte 640, `ui.windows` non réécrit) ; `old_daemon_hides_right_bar` (faux démon `J4`, qui annonce
    `layout.tabs.v1` mais pas `git.v1` → barre absente, un toast « Démon trop ancien : git indisponible » avec
    « Redémarrer le démon »).
  - `daemon_link.rs` : `old_daemon_toast_once_per_connection` (:873) gardé (démon sans `layout.tabs.v1` : texte J4,
    un seul toast même si `git.v1` manque aussi).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : barre de droite ».

### Task 10 : app — panneau Modifications : liste, gestes, message, valider (voie A)

**Files :** Create `crates/nyris-app/src/source_control/{mod.rs,model.rs,list.rs,commit_box.rs}` ; Modify
`crates/nyris-app/src/{right_bar.rs,daemon_link.rs,settings.rs,main.rs (mod),sidebar/{pending.rs,mod.rs}}`,
`crates/nyris-runtime/src/client.rs` (le `Hello` annonce `CAP_GIT`, liste de `client.rs` ~l. 943) ; Test :
`#[cfg(test)]` de `model.rs`, `list.rs`, `commit_box.rs`, `source_control/mod.rs`, `sidebar/pending.rs`,
`sidebar/mod.rs`.

**Interfaces :**
- Consumes : méthodes `git_*` du client (tâche 1), `LinkEvent::Event(GitChanged)`, `RightBar` (tâche 9),
  `Link::shells()` (J4c), `Shell::current_space`, `menus::show_toast`, `cx.open_with_system(path)`,
  `sidebar::{error_text, warning_text}`, `ProjectsModel::claim(&mut self, op_id: &str, then: Claim, cx)` et
  `sidebar::operations::Ops` (issue d'une opération gardée `KEEP` = 60 s en attendant sa réclamation),
  `gpui_kit::component::input::{Textarea, TextareaState}` (`TextareaState::auto_grow`), `InputEvent::PressEnter {
  secondary: bool, shift: bool }` (gpui-base 1.0.0 ; modèle d'abonnement : `sidebar/details.rs:113-127`),
  `nyris_ui::zoom::scaled`.
- Produces :
  - `model.rs` : `pub(crate) struct ScModel` (entité **par espace montré**, pas par `Shell` : `Link` tient
    `HashMap<String /*espace*/, Entity<ScModel>>`) : `status: Option<v1::GitStatus>`, `selection`, `view: View { Tree,
    List }` (réglage `scm.view` par `Settings::{root_value, set_root_value}`, arbre par défaut) ; relit par
    `git_status_get` sur `GitChanged{status|refs}` de son espace (réponse de `revision` plus ancienne jetée).
    `GitWatch` remplace l'ensemble de la connexion (`Scm::watch(conn, ids)`) : `Link` calcule donc l'union sur
    **toutes** ses fenêtres (`Link::shells()`), un espace y entrant quand la `RightBar` de la fenêtre qui le montre est
    ouverte sur Modifications (`Link::shown_spaces` dit « montré », pas « panneau ouvert ») ; envoyée à chaque
    changement de cette union et **à chaque connexion, même vide** (sa réponse `git_too_old` sert au toast de la
    tâche 11). Le résultat d'une opération (`git_commit`, `git_remote_op`, `git_ref_op` rendent un `op_id`) se
    réclame par `ProjectsModel::claim`, jamais par une seconde file d'attente.
  - `sidebar/pending.rs::pending_rows` (l. 62-64, `.filter(|op| op.kind != "delete")`) : filtre aussi
    `op.kind.starts_with("git-")` — les opérations git ne font jamais de carte « en attente » dans la barre de gauche.
  - `sidebar::warning_text` gagne `base_refresh_untrusted` « Branche de base locale non avancée : dépôt non
    approuvé » (report C1, code émis par la tâche 4).
  - `source_control/mod.rs` : `pub(crate) fn error_text(e: &ClientError) -> String` (modèle : `sidebar::error_text`) :
    les codes de J5a d'abord, puis repli sur `sidebar::error_text`. Trois codes y ont déjà un texte qui ne convient pas
    au panneau et sont donc traduits ici : `unknown_method` (capacité `git.v1` absente, `Connection::require`) « Démon
    trop ancien : git indisponible » (texte du toast de la tâche 9) ; `unsupported` « Pas encore pris en charge par ce
    démon » (au lieu de « Hôte des terminaux trop ancien… ») ; `too_large` « Trop volumineux » (au lieu de « Réponse
    du démon trop grosse »). Les autres : `not_a_git_repository` « Pas un dépôt git » (code J3 réutilisé) ;
    `conflict` (J3, une lettre de moins que `conflicts`) garde « Changé ailleurs entre-temps : réessayez » ;
    `git_too_old` « Git 2.38 ou plus récent requis (trouvé : <v>) »,
    `git_trust_required` « Ce dépôt lance des commandes : approuvez-le d'abord », `protocol_blocked` « Transport refusé
    par Nyris (seuls https, http, ssh, git et file sont permis) », `nothing_to_undo` « Rien à annuler », `undo_stale`
    « L'historique a bougé depuis : commit fait dans le terminal ? », `conflicts` « Conflits à résoudre d'abord »
    (« Abandonnez d'abord l'opération en cours » quand le message dit `abort`), `dirty_worktree` « Modifications
    locales non validées », `rejected_non_fast_forward` « Le distant a des commits que vous n'avez pas »,
    `hook_failed` « Un crochet git a refusé le commit », `signing_failed` « Signature du commit impossible »,
    `dubious_ownership` (J3, par le repli) ; seul `git_failed` montre le stderr masqué de git.
  - Annuler (⌘Z, toast, palette) : `git_undo { dry_run: true }` → dialogue « Annuler : <libellé> » avec la liste
    `steps`, et « Ce commit est déjà poussé : l'annuler demandera de forcer » si `already_pushed` ; confirmer →
    `dry_run: false` ; `refused_paths` non vide → toast « Non remis, modifiés depuis : a.rs, b.rs ».
  - `pub(crate) struct Sections { conflicts, staged, changed, untracked: Vec<Row> }` ; `pub(crate) fn sections(s:
    &v1::GitStatus) -> Sections` (pure ; un fichier modifié des deux côtés est dans Indexés **et** Modifiés) ;
    `pub(crate) fn tree_rows(entries: &[Row], collapsed: &HashSet<String>) -> Vec<TreeRow>` (dossiers compactés
    `a/b/c` ; renommé `ancien → nouveau`) ; `pub(crate) fn status_letter(e: &v1::GitEntry, section) -> char` (M, A, D,
    R, C, U, T, ?).
  - `list.rs` : `uniform_list` (lignes de `scaled(26., cx)`), contexte `SourceControlList` (jamais le `List` de gpui-component) ;
    actions `ToggleStage` (Espace), `OpenEntry` (Entrée : éditeur du système en J5a), `OpenInSystemEditor`
    (Alt-Entrée), `DiscardEntry`, `OpenEntryMenu`, `SelectNext` / `SelectPrev` / `SelectPageDown` / `SelectPageUp` /
    `SelectFirst` / `SelectLast` (liaisons en tâche 12) ; boutons de section [+] [−] [↶] avec libellés complets
    (« Indexer src/app.rs », « Tout indexer », « Tout retirer de l'index », « Abandonner les modifications ») ; AccessKit
    `Tree` / `TreeItem` libellés « src/app.rs, modifié, indexé », sections en groupes nommés avec leur compte.
  - Abandon : confirmation « N fichiers, changements perdus — on peut annuler » (« 1 fichier, … ») ; `too_large` →
    seconde confirmation « 2,3 Go de fichiers non suivis : suppression définitive, sans annulation » puis
    `allow_permanent` ; après chaque opération journalisée, toast de 8 s « Annuler : <libellé> » (libellé du journal,
    lu par `git_undo { dry_run }`).
  - `commit_box.rs` : `Input` multiligne de gpui-base (contexte `Input`, dans un conteneur `CommitMessage`), texte
    indicatif « Message du commit (⌘↩ pour valider) » (« Ctrl-Entrée » hors macOS), prérempli par `status.template` ;
    règle discrète à 72 colonnes sur la première ligne (72 × largeur d'une colonne de la police du thème, qui suit déjà
    le zoom : pas de `scaled`) ; `subscribe` au motif `InputEvent::PressEnter { secondary: true, .. }` (le champ
    `shift` existe : sans `..` le motif ne compile pas) → valider (**aucune liaison** `cmd-enter` : le kit lie déjà
    `cmd-enter` / `ctrl-enter` en `Enter { secondary: true }`) ; case « Modifier le dernier commit » (recharge `head_message` ; `head_pushed`
    → note « Déjà poussé : il faudra forcer ») ; bouton « Valider ▾ » (menu : « Valider et pousser », « Valider et
    synchroniser ») ; message vide → bouton désactivé.
  - Boutons de pied : « Pousser ↑N », « Tirer ↓N », bascule « Arbre / Liste » ; ⋯ : « Récupérer », « Forcer la
    poussée » (toujours confirmé : « Forcer la poussée de <branche> ? »), « Synchroniser », « Publier la branche »,
    « Remiser », « Restaurer le dernier stash ». Erreurs : `rejected_non_fast_forward` → toast avec « Tirer puis
    pousser » ; `dirty_worktree` sur un tirer → toast avec « Remiser et tirer » (`autostash: true`) ; autres → message
    du démon. Opération en cours (`ProjectSnapshot.operations` de l'espace) : bouton occupé, « Annuler » ; phase
    `abandoning` → « abandonnée, en cours de fin ».
  - Barre de gauche : les opérations de sorte `git-*` ne font jamais de carte (filtre de `pending_rows` ci-dessus) ;
    elles s'affichent dans le panneau.
- [ ] **Step 1 : tests rouges** :
  - `model.rs` : `sections_split` (MM dans Indexés et Modifiés ; `?` dans Non suivis ; UU dans Conflits seulement) ;
    `tree_compacts_folders` (`a/b/c/x.rs`, `a/b/c/y.rs` → un dossier `a/b/c`) ; `letters` ; `stale_revision_dropped`.
  - `list.rs` (faux démon qui note les requêtes) : `space_toggles_stage` ; `enter_opens_system_editor` ;
    `discard_confirms_then_toast_undo` (Suppr → dialogue → `GitDiscard` ; toast « Annuler : Abandon de 1 fichier » →
    `GitUndo`) ; `too_large_asks_again` ; `uniform_list_builds_visible_rows_only` (1 000 entrées → au plus 40 lignes
    construites) ; `tree_roles` (`Tree`, `TreeItem` libellé « src/app.rs, modifié, indexé »).
  - `commit_box.rs` : `secondary_enter_commits` (frappe `cmd-enter` / `ctrl-enter` envoyée au champ → `GitCommit`
    avec le message, `amend` faux) ; `typing_in_message_never_stages` (« a b » puis Entrée dans le message → aucun
    `GitStage`, saut de ligne inséré) ; `amend_reloads_message` ; `pushed_amend_warns`.
  - `source_control/mod.rs` : `error_texts_are_french` (chaque code ci-dessus → son texte ; `git_failed` → stderr) ;
    `shared_codes_use_panel_text` (`unknown_method` → « Démon trop ancien : git indisponible », `unsupported` → « Pas
    encore pris en charge par ce démon », `too_large` → « Trop volumineux », jamais les textes de
    `sidebar::refusal_text` ; `conflict` ≠ `conflicts` ; `not_a_git_repository` → « Pas un dépôt git »).
  - `sidebar/pending.rs` : `pending_rows_skip_git_ops` (`git-push`, `git-commit` en cours ou en échec → aucune ligne ;
    `create` gardé) ; `pending_rows_skip_deletions` et `pending_rows_change_nothing_else` inchangés et verts.
  - `sidebar/mod.rs` : `error_texts_are_french` (l. ~469) gagne `base_refresh_untrusted` dans sa liste
    d'avertissements (l. ~444).
  - `list.rs` : `rows_scale_with_zoom` (`set_ui_zoom(2.0, cx)` → ligne de 52 px).
  - `model.rs` : `undo_confirms_with_plan` (⌘Z → dialogue avec deux étapes → confirmer → second `GitUndo` en
    `dry_run: false` ; `already_pushed` → phrase « déjà poussé » ; `refused_paths` → toast) ;
    `watch_sent_on_connect_even_empty` ; `pull_dirty_offers_autostash` (faux démon : `dirty_worktree` → toast « Remiser et tirer » → second
    `GitRemoteOp` avec `autostash`) ; `push_rejected_offers_pull_then_push` ; `watch_follows_open_panels` (deux
    fenêtres complètes : panneau ouvert dans l'une seulement → `GitWatch` porte son seul espace ; ouvert dans les deux
    → les deux espaces ; fermé partout → `GitWatch` vide) ; `op_result_claimed_once` (`OperationDone` arrivé avant la
    réponse `OperationStarted` → réclamé par `claim`, l'erreur affichée dans le panneau, aucune carte à gauche).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : panneau Modifications ».

### Task 11 : app — en-tête, badges, bandeaux, repli des conflits, approbation, élément « Branche » (voie A)

**Files :** Create `crates/nyris-app/src/source_control/{header.rs,banners.rs,trust_dialog.rs}` ; Modify
`crates/nyris-app/src/{source_control/{mod.rs,model.rs,list.rs},status_bar.rs}` ; Test : `#[cfg(test)]` de
`header.rs`, `banners.rs`, `trust_dialog.rs`, `status_bar.rs`.

**Interfaces :**
- Consumes : `ScModel`, `Checkout.git_trust`, `Workspace.git`, `Connection::{ref_search, workspace_update,
  hook_trust, project_create}`, `status_bar::{Item, Prefs, entries, available}` (J4d : `Item::ALL: [Item; 2]` =
  `Daemon`, `Resources` ; `entries()` boucle sur `ALL` ; `available(entry, shell, cx)` traite `Resources` à part),
  `RightBar::show`, `nyris_ui::zoom::scaled`.
- Produces :
  - `header.rs` : ligne « main ↑2 ↓1 · origin/main » avec [Récupérer] et [⋯] ; HEAD détachée : badge « Détachée à
    a1b2c3d » (Orca `DetachedHeadBadge.tsx`) et l'action « Créer une branche ici » (dialogue de nom → `GitRefOp
    BRANCH_CREATE` avec `checkout`) ; infobulle de la branche « Préfixe de branche : <git_username> » quand
    l'emplacement en a un (J3, affiché seulement) ; « Base : origin/main ▾ » (Orca `BaseRefPicker.tsx`) : sélecteur nourri par
    `ref_search` (J3c), choix → `WorkspaceUpdate { base_ref }`.
  - `banners.rs` :
    - opération en cours : « Rebase en cours (3/7) — 2 conflits » (« Fusion en cours », « Cherry-pick en cours »,
      « Revert en cours ») avec Continuer, Passer (rebase et cherry-pick seulement), Abandonner (`GitRefOp`) ; dernier
      conflit résolu → Continuer mis en avant.
    - repli des conflits (décision de la spec §5.6) : chaque ligne de la section Conflits a « Ouvrir » (éditeur du
      système, `open_with_system`), « Marquer résolu » (`GitStage` ; refus `conflicts` → toast « Marqueurs de conflit
      restants dans <fichier> »), « Garder l'actuel » et « Garder l'entrant » (`GitStage { take }`), libellés complets
      tirés de `operation.current_label` / `incoming_label` dans l'infobulle et AccessKit.
    - dépôt non approuvé : bandeau « Dépôt non approuvé » — « Ce dépôt lance des commandes » avec « Voir » et
      « Approuver » (ouvrent le dialogue).
    - états vides : « Aucun changement » avec « Dernière récupération : il y a 12 min » (`fetched_at`, « jamais ») ;
      « Pas un dépôt git » pour un espace dossier, **sans bouton** (décision 24) ; « Trop de
      changements (N) » (`truncated`) ; « Git trop ancien » avec « Installer git » (lien vers
      `https://git-scm.com/downloads`) et le toast « Git 2.38 ou plus récent requis (trouvé : 2.37.1) » à la connexion
      (le premier `GitWatch` rend `git_too_old` ; version lue dans le message).
  - `trust_dialog.rs` : sur `git_trust_required` de **n'importe quel** geste, dialogue « Ce dépôt lance des
    commandes » : liste des crochets (noms, et `core.hooksPath` avec sa valeur), puis chaque clé exécutable avec sa
    valeur exacte et son fichier d'origine (`Checkout.git_trust`) ; « Approuver » → `HookTrust { project_id:
    <projet de l'espace>, kind: "git-checkout", file: <checkout_id>, hash, always: false }` (`project_id` exigé par
    `approve`, tâche 3) puis **le geste est relancé** ; « Annuler le geste » ; aucune case « Toujours pour ce projet ».
  - Tailles fixes de l'en-tête, des bandeaux et du dialogue par `scaled(px, cx)`.
  - `status_bar.rs` : `Item::Branch` (`"branch"`, « Branche ») : `Item::ALL: [Item; 3]` (`Daemon`, `Resources`,
    `Branch` : ajoutée en fin, J5d et J5e ajoutent `Forge` puis `Disk` derrière, pré-vol A4), une entrée de plus dans
    `entries()` et le menu de la barre d'état ; `available()` gagne un cas : `Branch` indisponible quand l'espace de
    cette fenêtre (`shell`, J4c : une barre par fenêtre, comme `resources(shell, cx)`) n'a pas de `Workspace.git`
    (dossier, git inconnu) ; placée à gauche après `Daemon` par `render` (la place vient du rendu, pas de l'ordre de
    `ALL` ; `Resources` reste à droite par `bar.right(...)`). Contenu : `main ↑2 ↓1` depuis `Workspace.git`, ou la pastille d'opération (« Rebase
    3/7 ») ; clic → `RightBar::show(Changes)` de la fenêtre ; libellé AccessKit « Branche main, 2 en avance, 1 en
    retard ».
- [ ] **Step 1 : tests rouges** :
  - `header.rs` : `detached_badge_and_branch_here` ; `base_picker_writes_base_ref`.
  - `banners.rs` : `operation_banner_texts` (rebase 3/7 et 2 conflits → texte exact ; fusion sans « Passer ») ;
    `conflict_fallback_actions` (Ouvrir → `open_with_system` ; « Marquer résolu » refusé → toast ; « Garder
    l'entrant » → `GitStage { take: INCOMING }`) ; `empty_states` (les quatre textes) ; `git_too_old_toast_and_state`.
  - `trust_dialog.rs` : `trust_dialog_lists_and_retries` (`GitCommit` → `git_trust_required` → dialogue avec le crochet
    et `diff.x.textconv=./tc (file:.git/config)` ; « Approuver » → `HookTrust` avec `project_id` du projet, `file` =
    id du checkout, `always == false`, puis le même `GitCommit` renvoyé) ;
    `cancel_drops_gesture` ; `untrusted_banner_shown` (`git_trust.approved == false` et non vide → bandeau « Dépôt non
    approuvé »).
  - `status_bar.rs` : `branch_item_label_and_click` ; `branch_item_hideable` (menu de la barre d'état de J4d) ;
    `branch_item_unavailable_without_git` (espace dossier → entrée indisponible) ; `branch_item_per_window` (deux
    fenêtres sur deux espaces → chacune sa branche).
  - `header.rs` : `header_scales_with_zoom` (`set_ui_zoom(2.0, cx)` → hauteur de l'en-tête doublée).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : en-tête, bandeaux, conflits sans vue, approbation, élément Branche ».

### Task 12 : raccourcis, commandes « Git », menus (voie A)

**Files :** Modify `crates/nyris-app/src/{keymap/defaults.rs,commands.rs,shell.rs,menus.rs,source_control/mod.rs}`,
`docs/superpowers/specs/2026-12-18-j1-design.md` (table §5.5) ; Test : `#[cfg(test)]` de `keymap/defaults.rs`,
`commands.rs`, `menus.rs`, `shell.rs`.

**Dépendance :** J4c fusionné : l'arbre des menus et le compte « Fenêtres » de départ sont ceux de `main` après J4c
(« Fenêtres » : 12 sur `30e9210`, 14 sur `j4c-fenetres`, 16 après ses deux voies ; J5a n'en asserte aucun).

**Interfaces :**
- Consumes : `keymap::defaults::{default_bindings(os), SPEC}` (`defaults.rs:57`, table `SPEC` du module de test
  ~l. 421 : chaque liaison a sa ligne dans les deux, report C17), `commands::{commands, tab_bar_commands}`,
  `menus::set_menus`, tests `every_command_is_wired` (`shell.rs:1566`), `every_command_has_label_and_category`
  (`commands.rs:971`), `menu_tree_matches_spec` (`menus.rs:373`).
- Produces :
  - Liaisons J5a (frappes exactes) :

    | Action | macOS | Linux, Windows | Contexte |
    |---|---|---|---|
    | `ToggleRightSidebar` | `cmd-l` | `ctrl-shift-l` | global |
    | `ShowSourceControl` | `cmd-shift-g` | `ctrl-shift-g` | global (`cmd-shift-g` de `TerminalSearch` garde son sens) |
    | `GitUndo` | `cmd-z` | `ctrl-z` | `SourceControl` |
    | `ToggleStage` | `space` | `space` | `SourceControlList` |
    | `OpenEntry` | `enter` | `enter` | `SourceControlList` |
    | `OpenInSystemEditor` | `alt-enter` | `alt-enter` | `SourceControlList` |
    | `DiscardEntry` | `delete`, `backspace` | `delete` | `SourceControlList` |
    | `OpenEntryMenu` | `shift-f10`, `menu` | idem | `SourceControlList` |
    | `SelectNext` / `SelectPrev` / page / début / fin | `down` / `up` / `pagedown` / `pageup` / `home` / `end` | idem | `SourceControlList` |

    `NoAction` pour `space`, `enter`, `alt-enter`, `delete`, `backspace`, `up`, `down`, `pageup`, `pagedown`, `home`,
    `end` dans `CommitMessage` (comme `SidebarEdit`). `cmd-shift-i` (Ports, J5e), `cmd-shift-h` (graphe, J5c), F7,
    `cmd-shift-a`, `alt-z`, `cmd-f` (J5b, J5c) **non liés** en J5a : pas de raccourci mort.
  - `commands.rs`, catégorie **« Git » = 17** : `ToggleRightSidebar` « Afficher ou masquer la barre de droite »,
    `ShowSourceControl` « Ouvrir Modifications », `GitFetch` « Récupérer », `GitPull` « Tirer », `GitPush`
    « Pousser », `GitForcePush` « Forcer la poussée », `GitSync` « Synchroniser », `GitPublish` « Publier la
    branche », `GitCommit` « Valider », `GitCommitAndPush` « Valider et pousser », `GitAmend` « Modifier le dernier
    commit », `GitStash` « Remiser », `GitStashPop` « Restaurer le dernier stash », `GitUndo` « Annuler la dernière
    opération git », `GitContinue` « Continuer l'opération », `GitAbort` « Abandonner l'opération », `GitSkip`
    « Passer le commit ». `ToggleRightSidebar` reste dans « Git » (spec §5.19 : « ouvrir … la barre de droite »),
    alors que `ToggleSidebar` est dans « Fenêtres ». Les 17 ont un gestionnaire **sur la racine du `Shell`**
    (`every_command_is_wired` vérifie `window.is_action_available_in` sur elle pour chaque entrée de `commands()` et
    `tab_bar_commands()`) ; les gestes s'appliquent à l'espace de la fenêtre ; sans espace git, la commande ouvre le
    panneau sur son état vide.
  - Actions de liste (`ToggleStage`, `OpenEntry`, `OpenInSystemEditor`, `DiscardEntry`, `OpenEntryMenu`,
    `SelectNext`, `SelectPrev`, `SelectPageDown`, `SelectPageUp`, `SelectFirst`, `SelectLast`) déclarées dans
    l'espace de noms **`source_control`** (`actions!(source_control, [...])`, comme `sidebar::…` et le
    `FocusWindow` de J4c), hors de `commands()` et de la palette : `every_command_has_label_and_category` exige que
    toute action `nyris::*` enregistrée soit au registre.
  - `menus.rs` (`set_menus`) : Affichage gagne « Barre de droite » (`ToggleRightSidebar`) et « Modifications »
    (`ShowSourceControl`) après « Afficher la barre d'état » ; menu « Git » ajouté après « Affichage » **sous macOS
    seulement** (`cfg!(target_os = "macos")`) : « Récupérer », « Tirer », « Pousser », « Valider », —, « Annuler la
    dernière opération git », avec les raccourcis du keymap. `menu_tree_matches_spec` fige tout l'arbre : il est mis à
    jour au même commit, sur l'arbre de `main` après J4c (entrées de fenêtre de J4c comprises).
  - Table J1 §5.5 complétée des lignes ci-dessus.
- [ ] **Step 1 : tests rouges** :
  - `keymap/defaults.rs` : `defaults_cover_spec_table` (lignes ci-dessus ajoutées à `default_bindings` **et** à
    `SPEC` ; la ligne `cmd-shift-g` → `TerminalFindPrevious` de `TerminalSearch` gardée) ;
    `no_default_chord_shadows_a_single_key` ; `no_dead_keys_in_defaults` ; `font_bindings_only_in_terminal` inchangé ;
    `no_j5_ctrl_letter_global_or_terminal` (nouveau : aucune liaison J5 Ctrl+lettre hors macOS en global ni dans
    `Terminal` ; `ctrl-z` seulement dans `SourceControl`) ; `list_keys_only_in_list` (Espace et Entrée liés dans
    `SourceControlList`, jamais `SourceControl`).
  - `commands.rs` : décompte « Git » == 17 (aucun autre décompte asserté) ; `every_command_has_label_and_category`
    vert avec les actions `source_control::` hors registre ; `shell.rs` `every_command_is_wired` couvre les 17.
  - `menus.rs` : `menu_tree_matches_spec` mis à jour (Affichage avec « Barre de droite » et « Modifications » ;
    menu « Git » et ses six entrées présent sous macOS, absent ailleurs).
  - `shell.rs` (faux démon) : `cmd_l_toggles_right_bar` ; `cmd_z_undoes_in_panel_but_not_in_message` (⌘Z dans la
    liste → `GitUndo { dry_run }` ; dans le message → annulation de texte, aucune requête).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « app : raccourcis, commandes et menus git ».

### Task 13 : historique du shell par espace (voie D, après 8)

**Files :** Create `crates/nyris-daemon/src/terminals/history.rs` ; Modify `crates/nyris-daemon/src/terminals/
{mod.rs,shell.rs}`, `crates/nyris-daemon/shell-integration/zsh/.zshrc`, `crates/nyris-daemon/src/server.rs`
(ménage au démarrage) ; Test : `#[cfg(test)]` de `history.rs`, `crates/nyris-daemon/tests/shell.rs`.

**Interfaces :**
- Consumes : `Terminals::command(&self, argv: Vec<String>, env: Vec<String>) -> impl Future<Output = (Vec<String>,
  Vec<String>, Option<String>)>` (privée, `terminals/mod.rs:489`) et ses **deux seuls** appelants : relance
  (`reborn`, ~l. 741, `self.command(Vec::new(), Vec::new())`) et création (~l. 1113, `tokio::join!(self.command(req.argv,
  req.env), self.wait_host())`) ; `shell::command(argv, env, login_env, integration, settings, batch_ok)`
  (`terminals/shell.rs:464`) ; `TerminalRow.workspace_id`, `shell::settings_object`, `Db::workspaces`.
- Produces :
  - `history.rs` (en-tête : Orca `terminal-history.ts`, `worktree-history-file-path.ts`, `terminal-history-id.ts`) :
    `pub(crate) enum Scope { Workspace, Global }` (`terminal.history_scope`, défaut `workspace`) ; `pub(crate) fn
    apply(env: &mut Vec<String>, shell: &str, workspace_id: Option<&str>, root: &Path, scope: Scope)` (pure) :
    - **hérité de Nyris** = `HISTFILE` égal au `NYRIS_HISTFILE` présent dans l'environnement : les deux retirés
      d'abord (un shell imbriqué n'écrit pas chez un autre espace), de même un `fish_history` qui commence par
      `nyris_` ;
    - `HISTFILE` restant (celui de l'utilisateur) → rien ajouté ;
    - espace et `Workspace` : zsh et bash → `HISTFILE=<root>/<workspace_id>/<shell>_history` et `NYRIS_HISTFILE` même
      valeur (dossier créé, 0700) ; fish → `fish_history=nyris_<id sans tirets>` ; autres (pwsh, cmd, sh) → rien ;
    - hors espace ou `Global` → rien.
  - `Terminals::command(&self, argv: Vec<String>, env: Vec<String>, workspace_id: Option<String>)` : `apply` après
    `shell::command` ; l'espace est passé une seule fois, par ses deux appelants (création, et `reborn`, qui sert
    aussi la restauration après un redémarrage) : même `workspace_id` → même fichier.
  - `shell-integration/zsh/.zshrc` : la ligne 6 (première ligne de code, après les commentaires d'en-tête et de
    `/etc/zshrc`), `[[ ${HISTFILE-} != "$__nyris_zdotdir/.zsh_history" ]] || HISTFILE=${__nyris_user:-$HOME}/.zsh_history`,
    garde sa condition et prend pour valeur `${NYRIS_HISTFILE:-${__nyris_user:-$HOME}/.zsh_history}` (une ligne
    remplacée, commentaire au-dessus mis à jour).
  - `pub(crate) fn prune(root: &Path, db: &Db, now: i64)` : dossier d'un espace absent de la base, ou dont `gone_at` a
    plus de 30 jours, effacé ; au démarrage du démon puis toutes les 24 h.
- [ ] **Step 1 : tests rouges** :
  - `history.rs` : `per_workspace_env` (zsh → `HISTFILE` et `NYRIS_HISTFILE` ; fish → `fish_history=nyris_…` ;
    `pwsh` → rien) ; `user_histfile_respected` ; `nested_nyris_histfile_removed` (`HISTFILE` = `NYRIS_HISTFILE` hérités
    d'un autre espace → remplacés par ceux de cet espace ; hors projet → retirés, rien d'ajouté) ; `global_scope` ;
    `prune_after_30_days`.
  - `tests/shell.rs` : `user_rc_still_loaded` étendu avec le harnais existant (`REPORT`, qui affiche `${HISTFILE-}`,
    et la simulation de `/etc/zshrc`, ~l. 33 et 343–353 ; pas de second harnais) : terminal d'un espace → l'historique
    est celui de l'espace ; terminal hors projet → celui de l'utilisateur, comme avant ; `bash_and_fish_per_workspace`
    (si présents dans le `PATH`, sinon ignorés comme les tests existants) ; `restored_terminal_keeps_history` (redémarrage
    simulé, démon **et** pty-host arrêtés comme `simulated_reboot_restores_with_separator` : le shell relancé a le
    même `HISTFILE`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « démon : historique du shell par espace ».

### Task 14 : bout en bout, notices, `features.md` (après fusion de D et A)

**Files :** Modify `crates/nyris-app/src/source_control/model.rs` (tests), `crates/nyris-daemon/tests/git.rs`,
`docs/features.md`, `THIRD_PARTY_NOTICES.md` ; Test : ceux ci-dessous.

**Interfaces :** aucune API nouvelle.
- [ ] **Step 1 : tests** :
  - app au démon réel (`source_control/model.rs`, environnement git isolé) : `daily_loop` (espace d'un dépôt à
    distant nu ; fichier écrit → panneau mis à jour ; Espace indexe ; ⌘↩ valide ; « Pousser » → distant à jour ;
    toast « Annuler » → commit défait, changements indexés) ; `conflicted_pull_finishes` (tirer avec
    `pull.rebase=true` qui conflictue → bandeau « Rebase en cours », section Conflits ; fichier corrigé sur disque par
    le test ; « Marquer résolu » d'abord refusé tant qu'un marqueur reste, puis accepté ; Continuer → bandeau parti,
    statut propre) ; `untrusted_repo_asks_once` (dépôt d'archive : bandeau, dialogue au premier commit, puis plus rien).
  - `tests/git.rs` : `operation_survives_daemon_kill` (rebase en conflit, `kill -9` du démon, relance →
    `GitStatus.operation` toujours là, Continuer et Abandonner répondent) ; `secrets_never_logged` (faux crochet qui
    écrit `ghp_` + 36 caractères sur stderr : absent du journal `tracing` capturé, d'`OperationProgress` et de
    l'erreur).
  - Bancs `#[ignore]` chronométrés (chiffres au rapport final) : `bench_status_10k_clean` (dépôt de 10 000 fichiers
    suivis, sans changement : p50 ≤ 150 ms) ; `bench_panel_1000_rows` (défilement de 1 000 entrées : aucune image
    au-delà de 8 ms, cible).
- [ ] **Step 2 :** `docs/features.md` : l. 204 (annuler) coché pour les opérations de Nyris (graphe → J5c) ; l. 195 et
  l. 113 (historique par espace) cochées ; l. 208 (Modifications) `[~]` (diff et indexation par bloc → J5b) ; l. 217
  (HEAD détachée, base) cochée ; l. 218 (signature) cochée ; l. 219 (exécuteur, état de mutation) `[~]` (quarantaine →
  J5c) ; l. 183 (barre de droite) `[~]` (Revue J5d, Ports J5e) ; l. 184 (Branche) `[~]`. `THIRD_PARTY_NOTICES.md` :
  Orca (fichiers de l'en-tête de ce plan).
- [ ] **Step 3 :** portes, CI verte sur les trois OS.
- [ ] **Step 4 :** commit « git : boucle quotidienne de bout en bout, notices ».

## Merge notes

J5a part de `main` **après** la fusion de J4c. État relevé (amendement du 2026-12-25) : `main` `30e9210` porte J3
(J3d compris), J4a, J4b et J4d ; `j4c-fenetres` `3038792` (voie B : `j4c-voie-b`, même commit). Chaque implémenteur
relit le fichier sur la base réelle avant d'y toucher et ne vise que des fonctions nommées ; les numéros de ligne cités
dans ce plan sont ceux de `30e9210` et ont pu glisser.

- **Protocole** : `Request` finit à 46, `Response` à 22, `Event` à 11 ; `Workspace` à 33, `Checkout` à 11,
  `WorkspaceUpdate` à 10 ; J4c n'en ajoute aucun. J5a prend `Request` 47–54 (55–57 réservés), `Response` 23–24,
  `Event` 12, `Workspace` 34, `Checkout` 12, `WorkspaceUpdate` 11. `Project` 13 est pris par J3d (`created_at`), sans
  effet sur J5a.
- **`server.rs`** : `CAPABILITIES` a 9 entrées, `ClientCaps` 5 champs, `mutates()` finit à `RankUpdate`. J5a n'ajoute
  que des bras, `CAP_GIT`, `ClientCaps.git`, une condition dans `forwards` et `WriteGate::closing`.
- **`projects/discovery.rs`** : la tâche 4 change `Watch::concerned` (signature, appelants dans la boucle de `Watch`),
  `Watch::arm` et ajoute `enum Change`.
- **`projects/git.rs`** : J3c a posé `Mode::Fetch` et le test `long_mode_dropped_kills_git` ; la tâche 2 le remplace
  par `Mode::Net` (unique appelant : `bases::fetch_base`).
- **`projects/operations.rs`** : la tâche 6 change la règle de conflit de `start` et `finish` pour les `git-*` ; la
  tâche 7 ajoute `Entry.abandoned`, `OpHandle::abandon` et la condition de `shutdown`.
- **`terminals/mod.rs`** : la tâche 13 ne touche que `command` et ses deux appelants.
- **App, fichiers partagés avec J4c** : `windows/{doc.rs,mod.rs}` (J4c, absents de `main`), `daemon_link.rs` (J4c :
  +104 lignes), `shell.rs`, `menus.rs`, `status_bar.rs` (J4c : `resources` par fenêtre), `commands.rs`. Partir de la
  base fusionnée évite les conflits dans `menu_tree_matches_spec` et dans le compte « Fenêtres ». `regions.rs` :
  `Region` à 4 variantes (`Sidebar`, `Tabs`, `Main`, `StatusBar`), identique sur `j4c-fenetres`.
- **Décomptes de commandes** : `main` « Terminal » 23, « Onglets » 28, « Projets » 47, « Fenêtres » 12 ;
  `j4c-fenetres` « Fenêtres » 14 (+ `NewWindow`, `MoveSpaceToNewWindow`), 16 après les voies A et B de J4c. J5a ajoute
  « Git » 17 et n'asserte aucun autre compte. `every_command_is_wired` vit dans `shell.rs`.
- **Touches** : `cmd-l`, `ctrl-shift-l`, `ctrl-shift-g`, `cmd-z`, `ctrl-z` (contexte `SourceControl`) libres ;
  `cmd-shift-g` n'est lié que dans `TerminalSearch` ; J4c n'ajoute que `cmd-shift-n` (`NewWindow`, macOS).
- **À la fusion de J5b et J5c** (après J5a) : tous deux ajoutent des blocs à `git.proto`, des lignes `SPEC` et des
  commandes « Git » ; le second additionne (spec §7).

## Reports : où ils vont

| Report (source) | Sort |
|---|---|
| `GitStage.hunk` / `GitDiscard.hunk` (par bloc, message `HunkRef` déjà au contrat), diff en onglet ; double-clic → diff | J5b T2–T4 ; J5a rend `unsupported` et ouvre l'éditeur du système |
| Vue de conflit à 3 volets, `GitConflictResolve`, « Marquer quand même » | J5b T9 (remplace le repli de J5a ; `conflict_labels` déjà là) |
| Commandes « ouvrir les modifications… », F7, ⌘⇧A, ⌥Z, ⌘F | J5b |
| Graphe, ⌘⇧H, annulation depuis le graphe, aperçu de fusion en quarantaine | J5c |
| Panneaux Revue et Ports, menu de réordonnancement de la bande, ⌘⇧I | J5d, J5e |
| Tables `review_notes`, `daemon_settings`, `workspace_space` (créées en J5a) | J5b, J5d/J5e |
| « Initialiser un dépôt git » sur un espace dossier (décision 24) | à placer ; demande un `git init` dans un dossier existant et le passage du projet en dépôt |
| `no_right_bar_in_tab_window` si la tâche 4 de J4c (fenêtres d'onglets) n'est pas fusionnée au départ de J5a | test écrit à l'arrivée des fenêtres `WinKind::Tabs` ; la barre n'est construite que pour `WinKind::Full` dès J5a |
| `Workspace.git` sur les cartes de la barre de gauche | non demandé par la spec en J5a ; à décider avec les pastilles de J5d |

## Décisions du planificateur

1. **14 tâches au lieu de 13** : la tâche 10 de la spec (panneau, barre d'état, repli des conflits) est coupée en 10
   (liste, gestes, message) et 11 (en-tête, bandeaux, conflits, approbation, élément « Branche ») ; un relecteur peut
   refuser l'une sans l'autre. L'historique devient la tâche 13, le bout en bout la 14.
2. **`workspace_id` dans chaque requête J5a** (champ 1) : la table de la spec l'omet sauf pour `GitUndo`.
3. **`Mode::Fetch` devient `Mode::Net`, jamais tué, et le fetch de base de J3c le prend** : l'anti-objectif
   « identifiant perdu parce que Nyris a tué … un fetch » vaut aussi pour lui. Le clonage (`git_progress`, `Mode::Long`,
   dossier à nettoyer) garde son comportement J3c. Le test J3c de `Mode::Fetch` est réécrit.
4. **« Garder l'actuel / l'entrant » = `GitStage.take`** (champ 5, `ConflictSide`) plutôt qu'une sorte de `GitRefOp` :
   c'est une indexation, refusée sur un chemin sans conflit.
5. **`GitRemoteOp.autostash`** (champ 5) porte « Remiser et tirer », **`GitDiscard.allow_permanent`** (champ 4) l'abandon
   définitif au-delà de 100 Mo (le démon mesure, rend `too_large`, l'app confirme puis renvoie).
6. **`GitStatus` porte `head_message`, `head_pushed`, `template`, `unborn`, `stashes`, `fetched_at`** (modification du
   dernier commit, « Déjà poussé », préremplissage, état vide daté) ; message et modèle relus seulement quand HEAD
   change.
7. **`git_too_old` appris par le premier `GitWatch`** : le démon annonce `git.v1` quelle que soit la version (sinon
   l'app afficherait « Démon trop ancien », faux) ; la version trouvée est dans le message. Le `Hello` de l'app annonce
   `git.v1` (tâche 10) et `forwards` réserve `GitChanged` à ces clients.
8. **`-c merge.conflictStyle=diff3` aussi sur le tirer** (la spec le pose sur fusion, rebase, cherry-pick, revert) :
   c'est le conflit le plus courant de J5a, et J5b en lira la base.
9. **`cat-file --batch` construit en tâche 5** (spec : tâche 2) : son premier appelant hors test est la restauration
   d'un instantané (C6).
10. **Toutes les `GitRefOp` rendent `OperationStarted`** (une voie unique ; un `post-checkout` peut durer) ; en J5a,
    seules stash, continuer / passer / abandonner et « Créer une branche ici » ont une interface ; le reste sert au
    protocole et à J5c.
11. **Marqueur `=======` reconnu seulement seul sur sa ligne** (spec : « en début de ligne ») : un soulignement
    Markdown de 8 `=` ou plus ne bloque pas « Marquer résolu » ; `<<<<<<< ` et `>>>>>>> ` restent en début de ligne.
12. **Bande de droite à une icône, sans menu de réordonnancement en J5a** : Revue et Ports n'existent pas encore (pas de
    bouton mort) ; `right.panel` garde l'identifiant pour J5d/J5e.
13. **`WinRecord.right` typé** (`RightState`), pas dans `extra`.
14. **Approbation exigée par chaque geste J5a** (indexer et abandonner compris : `add` lance les filtres `clean`,
    `restore` les `smudge`) ; la lecture du statut ne l'exige jamais (neutralisée).
15. **`trust_hash` = SHA-256 des couples exécutables triés**, crochets exclus ; une création par Nyris enregistre
    l'empreinte de sa configuration du moment (vide en pratique).
16. **Annuler pendant une opération en cours rend `conflicts`** (« abort the operation in progress first ») : la liste
    des codes de la spec n'a pas de code propre.
17. **L'annulation est journalisée** (`op = "undo"`, références et instantané des chemins réécrits), ce qui tient
    « on l'annule à son tour » sans pile de rétablissement.
18. **Abandon proposé sur Modifiés et Non suivis seulement** (maquette : [↶] sur Modifiés) ; jamais sur Indexés ni
    Conflits en J5a.
19. **« Hérité de Nyris » = `HISTFILE` égal au `NYRIS_HISTFILE` hérité** ; ménage de l'historique au démarrage puis
    toutes les 24 h.
20. **`Enter` et `Alt-Enter` ouvrent tous deux l'éditeur du système en J5a** ; J5b rend Entrée au diff.
21. **Codes `hook_failed` et `signing_failed` reconnus au stderr** (crochet présent, motifs de gpg / ssh-keygen) ; tout
    autre échec reste `git_failed` avec le stderr masqué.
22. **Le test « réseau jamais tué » passe par un faux `ssh`** (`GIT_SSH_COMMAND` de test, URL `ssh://faux/x`) au lieu
    d'un faux `git-remote-https` : git cherche ses assistants distants dans son `exec-path` avant le `PATH`, un faux
    assistant y serait ignoré.

23. **Sorties d'une opération réseau dans un fichier, pas dans un tube** : un tube fermé (attente lâchée, démon
    arrêté) enverrait SIGPIPE à git ou à son aide d'identifiants, ce qui revient à le tuer. Le fichier est relu toutes
    les 100 ms tant que git vit.
24. **Pas de bouton « Initialiser un dépôt git » en J5a** : `ProjectCreate` (J3, `add::create`) crée un dossier neuf
    et ne sait pas initialiser un dossier existant ni changer la sorte d'un projet ; le bouton serait mort. Reporté
    avec la conversion dossier → dépôt (à placer par le propriétaire).
25. **Un échec d'opération `git-*` n'est pas gardé dans `ProjectSnapshot.operations`** : J3c garde les échecs pour
    ses cartes de la barre de gauche ; un push refusé n'y a pas sa place.

26. **Opérations git entre elles (amendement, décision du propriétaire)** : un `git-*` ignore les autres `git-*` du
    même espace (le `write_lock` sérialise) ; `create`, `clone` et `delete` restent en conflit avec eux dans les deux
    sens ; jamais de `workspace_id` vide. Une opération abandonnée reste dans la liste (une suppression reste refusée
    tant que git vit) mais ne retient pas l'arrêt (`Entry.abandoned`).
27. **Capacité absente = `unknown_method`** (amendement) : c'est ce que `Connection::require` rend pour toute capacité ;
    `unsupported` est déjà le texte « Hôte des terminaux trop ancien » de la barre de gauche. Le panneau traduit
    `unknown_method`, `unsupported` et `too_large` lui-même.
28. **Largeur de la barre de droite enregistrée à 100 %, peinte par `scaled`** (amendement) : la barre de gauche,
    elle, peint sa largeur en `px` bruts ; la droite suit la règle « toute taille nouvelle au zoom ».

## Vérification manuelle : non vérifiée, à faire par le propriétaire

À ajouter à la note du coffre « Nyris - J5 vérifications manuelles (à faire) ». Mac AZERTY, `NYRIS_HOME` temporaire,
un vrai dépôt GitHub (HTTPS) et un dépôt GitLab auto-hébergé (SSH).

- ⌘L, ⌘⇧G, Espace, Entrée, Alt-Entrée, Suppr, Maj-F10 dans la liste ; ⌘↩ dans le message ; ⌘Z dans la liste puis dans
  le message.
- Boucle : un agent modifie l'espace ; indexer, valider (husky tourne), pousser ; « Annuler » le toast.
- Tirer qui conflictue (`pull.rebase=true`) : éditeur du système, « Marquer résolu », Continuer.
- Récupération d'arrière-plan sur le dépôt HTTPS, puis « Annuler » un push lent : `gh auth status` reste connecté.
- Dépôt d'archive avec un `core.fsmonitor` témoin et un crochet husky : aucun témoin à l'ouverture ; bandeau ; une
  seule question au premier commit ; modifier `.husky/pre-commit` ne redemande rien.
- Historique : deux espaces, ↑ dans chacun ne montre que ses commandes ; un terminal hors projet garde l'historique
  global.
- VoiceOver sur la barre de droite et Modifications ; thèmes clair et sombre.
