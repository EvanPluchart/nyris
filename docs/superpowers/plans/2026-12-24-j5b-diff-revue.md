# J5b — Diff, notes de revue, conflits à 3 volets : plan d'implémentation

> **Amendement (dérive J4/J5a, 2026-12-25)** : plan recalé sur le code de `main` (`30e9210`), sur `j4c-fenetres` et sur
> le plan J5a amendé (`docs-j5a-derive`, `6a9fc15`), d'après `.superpowers/sdd/2026-12-24-j5b-diff-revue/drift.md`
> (14 dérives), les reports C2, C5, C6, C12, C13, C17 de la pré-vol et les décisions du propriétaire de `progress.md`.
> Changements : base = `main` après la fusion de J4c **et** de J5a ; capacité absente = `unknown_method` (tâche 1) ;
> `Reader` / `reader` consommés de J5a T3, plus créés ici (tâche 2) ; `read_blob` : `undo_stale` traduit, taille lue
> avant (tâche 2) ; constante `journal::OP_DISCARD` (tâche 3) ; `GitConflictResolve` attend le `write_lock` en
> `select!` contre `WriteGate::closing()` et gagne le test d'arrêt (tâche 4) ; **forme exacte de la fabrique de
> `view_slot.rs`** (`make_view`, `render_view_slot`, `view_title`, `Leaves` à 6, titre par `space_doc.rs`), que J5c,
> J5d et J5e consomment telle quelle (tâche 5) ; `error_text` sans second bras `unknown_method`, toast par
> `old_daemon_toast(text, cx)` (tâche 5) ; `DiffFileEntry` → `Row` pour `tree_rows`, union `GitWatch` sur toutes les
> fenêtres de `Link::shells()` (tâche 7) ; notes effacées par `mutate::forget_rows` (tâche 8) ; actions hors palette
> dans les espaces de noms `diff` et `conflict`, liste blanche Ctrl+lettre complète, `menu_tree_matches_spec` mis à
> jour (tâche 11) ; toute taille nouvelle par `zoom::scaled`. Le compte « Fenêtres » n'est pas asserté en J5. Les
> numéros de ligne cités sont ceux de `30e9210` ou de `j4c-fenetres` : chercher par nom.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Numéros de J5b (à lire en premier, J5c part de la fin de ces plages) :**

| Plage | J5a (fin) | **J5b** | Libre après J5b |
|---|---|---|---|
| `Request` (oneof) | 47–54, 55–57 réservés | **58–64** | 65 (J5c) |
| `Response` (oneof) | 23–24 | **25–29** | 30 (J5c) |
| `Event` (oneof) | 12 `git_changed` | **aucun** (`GitChanged.kinds` gagne la valeur `"notes"`, sans numéro) | 13 (J5e) |
| Champs ajoutés à des messages J5a | `GitStage.hunk` 3, `GitDiscard.hunk` 3 (`HunkRef`, posés par J5a) | **aucun** | — |
| `Workspace`, `Checkout`, `WorkspaceUpdate`, `Project` | 34, 12, 11, — | **aucun** | 35 (J5d), 13, 12 (J5d), 14 (J5d ; +1 : J3d a pris `Project` 13 `created_at`) |
| Migration | `0009_git.sql` (pose déjà `review_notes`) | **aucune** | `0010` (J5d) |
| Capacité | `git.v1` | `git.v1` (inchangée, spec §5.5) | `forge.v1`, `workspace.upkeep.v1` |

Noms de messages que J5b ajoute à `git.proto` (J5c ne les redéfinit pas ; il réutilise `DiffSource` et
`DiffFileEntry` si J5b est fusionné) : `DiffSourceKind`, `DiffSource`, `GitDiffList`, `GitDiffFile`, `GitBlobGet`,
`ReviewNoteList`, `ReviewNoteSet`, `GitConflictGet`, `GitConflictResolve`, `DiffFileEntry`, `DiffSummary`,
`HunkInfo`, `DiffTooLarge`, `DiffBinary`, `DiffPatch`, `Blob`, `ReviewNote`, `ReviewNotes`, `Conflict`.

**Découpage :** J5 compte cinq plans, **J5a → (J5b ∥ J5c) → (J5d ∥ J5e)** (spec §7). **J5b** (ce plan, 12 tâches)
donne le diff en onglet (fichier seul ou combiné, coloré, indexation par bloc), les notes de revue gardées par le démon
et envoyées à un terminal par collage encadré, et la vue de conflit à 3 volets qui remplace le repli de J5a. J5b démarre
**depuis `main` après la fusion de J4c et de J5a** et tourne **à côté de J5c** : un seul agent lourd à la fois pour
J5b, ses tâches se suivent. Il est écrit contre le plan J5a amendé (`docs-j5a-derive`, `6a9fc15`) et consomme les types
de fenêtre de J4c (`Link::shells`, `WinKind`) : chaque implémenteur relit les fichiers partagés avant de les toucher
(« Merge notes »).

**Goal :** Entrée sur un fichier de Modifications ouvre « Δ app.rs » en onglet (unifié ou côte à côte, coloré, mots
changés, replis) ; on indexe, retire ou abandonne un bloc (puis annule) ; un diff combiné de 300 fichiers s'ouvre vite et
charge à la demande ; F7 va de bloc en bloc ; ⌘⇧A note une ligne, les notes survivent au redémarrage et partent à
l'agent du terminal en un seul collage inerte ; un fichier en conflit s'ouvre en 3 volets « Actuel / Entrant /
Résultat », se résout par bloc, s'enregistre (⌘S) et se marque résolu sans jamais écraser un travail fait entre-temps.

**Architecture :** démon : `scm/diff.rs` (analyses pures, `GitDiffList`, `GitDiffFile`), `scm/blob.rs`
(`GitBlobGet`), `scm/hunk.rs` (patch de bloc construit depuis les octets bruts), `scm/conflict.rs` (étages,
`GitConflictResolve`), lignes de `review_notes` dans `db/scm.rs`. Toute lecture J5b passe par `--no-ext-diff
--no-textconv` et la neutralisation de J5a ; tout geste par `gesture_guard`. App : `diff/` (onglet `DiffTab` sur la vue
`diff` de gpui-component, chargement à la demande, notes, images, envoi), `conflict/` (onglet `ConflictTab`, trois
`Input` en mode code) ; `view_slot.rs` (J4b) devient une fabrique par sorte ; la fonction pure du format des notes vit
dans `nyris-runtime/src/review.rs`.

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost / protox, rusqlite 0.44, gpui `=0.3.0`, gpui-kit `1.0.0` (module
`diff` : `DiffState`, `Diff`, `DiffFile::parse_with`, `DiffFile::parse_conflicts`, `DiffAnnotation`,
`DiffGutterMarker`, `DiffSpanHighlight`, `LiveRegion` ; `Input` de gpui-base). **Aucun crate nouveau** (spec §3).
Seul changement de manifeste : `crates/nyris-app/Cargo.toml` active sur gpui-kit les features `tree-sitter` et
`tree-sitter-{rust,typescript,tsx,javascript,toml,yaml,markdown,bash,css,html,python,go}` (tâche 6).

**Spec :** `docs/superpowers/specs/2026-12-24-j5-git-design.md` : §3 (dépendances, features tree-sitter), §5.1
(sources de diff), §5.2 (lectures neutralisées, `cat-file`, délais `diff` 60 s), §5.5 (ligne J5b, codes `stale_diff`,
`conflict_stale`, `too_large`, `DiffSummary`, `DiffPatch`), §5.6 (gestes par bloc), §5.7 en entier, §5.8 en entier
(sauf la cible « agent », J6, et l'en-tête « non fiable », J5d), §5.9 en entier, §5.19 (lignes J5b), §5.20 (jetons
diff et conflit), §5.21 (budgets du diff), §5.22 (diff, conflits), §6 (lignes J5b), §7 « J5b », §8 (l. 173, 203, 208,
210, 211, 212, 215, 223), §9 décision 14. Contrôle du constructeur : `.superpowers/sdd/j5-spec-builder-check.md`.
Plans modèles : `2026-12-24-j5a-socle-git.md`, `2026-12-24-j4b-splits.md` (feuille `view`, `view_slot.rs`).

**Source Orca (MIT, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`)** : clone local (chemin donné au
dispatch). Utiles : `src/shared/file-review/diff-comments-format.ts` (format des notes),
`src/shared/source-control/diff/large-diff-render-limit.ts` (120 000 lignes, 6 M caractères),
`src/main/git/source-control/git-show-max-bytes.ts` (10 Mio),
`src/renderer/src/components/editor/combined-diff/load-sections/combined-diff-on-demand-load.ts` (10 000 lignes,
chargement à la demande), `src/renderer/src/components/editor/diff/large-files/ImageDiffViewer.tsx`. Chaque fichier qui
reprend une valeur ou une règle le dit dans son en-tête ; notices en tâche 12.

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → 7 → 8 → 9 → 10 → 11 → 12**, en série.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{git.proto,daemon.proto}`, `nyris-runtime/src/client.rs`, `nyris-daemon/src/server.rs` |
| 2 | démon | 2–4, partie démon de 8 | `nyris-daemon/src/{scm/{diff.rs,blob.rs,hunk.rs,conflict.rs,stage.rs,mod.rs},db/scm.rs,server.rs,projects/mutate.rs}`, `nyris-daemon/tests/git.rs` |
| 3 | app | 5–11 | `nyris-app/src/{diff/*,conflict/*,view_slot.rs,tab_area.rs,tab_title.rs,space_doc.rs,source_control/*,terminal/view.rs,daemon_link.rs,commands.rs,keymap/defaults.rs,menus.rs,shell.rs,main.rs}`, `nyris-app/Cargo.toml`, `nyris-runtime/src/{review.rs,lib.rs,layout.rs}` |
| 4 | seule | 12 | `nyris-ui/src/tokens.rs`, bancs, tests de bout en bout, `docs/features.md`, `THIRD_PARTY_NOTICES.md` |

- **Plafond machine** : J5c tourne à côté (spec §7) ; J5b n'a donc **qu'un agent lourd à la fois** (implémenteur ou
  relecteur qui compile), dans son worktree et son `target/`. Pas de voies parallèles internes.
- **Tâche 1 d'abord** : elle fige le contrat ; les tâches app testent ensuite sur faux démon
  (`test_support::fake_daemon_with`) et ne dépendent du démon réel qu'en tâche 12.
- **Démon avant app** : la partie démon des notes (tâche 8) est petite et suit la même tâche que l'interface des notes,
  parce que ses deux bras n'ont pas d'autre appelant (C6).

## Global Constraints

Repris de la spec (mot pour mot pour ce qui touche J5b) :

- **Numéros** : la table en tête. « Protocole additif […] `proto/nyris/v1/git.proto` importé par `daemon.proto` ».
  Les blocs J5b vont **après** ceux de J5a dans `git.proto` et dans les oneofs, sous un commentaire `// J5b`.
- « **Taille de trame : 16 Mio** (`MAX_FRAME_LEN`). » `DiffPatch` est plafonné à 8 Mio (« la moitié d'une trame ») ;
  `Conflict` porte au plus 4 × 2 Mio.
- « **Aucun crate nouveau**, ni dans le démon ni dans l'app. » Seules les features tree-sitter de gpui-kit. « Le décodage
  windows-1252 est une table de 32 entrées écrite dans le démon (§5.7), pas `encoding_rs`. »
  **Amendement (J9)** : `encoding_rs` 0.8.44 est déjà dans `Cargo.lock` (tiré par `rust-i18n-support`), ce n'est donc
  pas un crate nouveau ; J9a (tâche 4) le prend en dépendance directe du démon à la même version. La table de 32
  entrées de J5b peut rester : J9a fait déléguer `scm/diff.rs::decode` à `files::encoding::decode`, avec le même
  résultat (spec J9, « Écarts relevés »).
- **Lectures toujours neutralisées** (spec §5.2) : `--no-ext-diff --no-textconv`, `--ignore-submodules=dirty` pour la
  liste, plus `background_args(classified, approved)` de J5a ; jamais `git_trust_required` sur une lecture. Une
  lecture (`GitDiffList`, `GitDiffFile`, `GitBlobGet`, `GitConflictGet`) relève la configuration **à chaque appel**
  (quelques ms ; un `includeIf "onbranch:"` peut changer entre deux).
- **Tout geste** (`GitStage`/`GitDiscard` par bloc, `GitConflictResolve` avec `add`, `take` ou `delete`) passe par
  `gesture_guard` et `mutates()` ; l'écriture seule d'un fichier (⌘S) passe par `mutates()` sans `gesture_guard`
  (aucune commande git).
- **Codes d'erreur stables** ajoutés : `stale_diff`, `conflict_stale` (et `too_large`, `conflicts`, `unsupported`,
  `invalid_argument`, `git_too_old` de J5a). Messages anglais, passés par `redact`. Capacité `git.v1` absente →
  `unknown_method` rendu par le client sans requête (`Connection::require`, `client.rs:416`), comme en J5a ;
  `unsupported` reste « bras pas encore câblé ». `undo_stale` (de `catfile::read_blob`) ne sort jamais d'une lecture
  J5b : traduit en `stale_diff` ou `conflict_stale`.
- **Arrêt du démon** (décision du propriétaire) : aucun gestionnaire ne tient la `WriteGate` ni n'attend le
  `write_lock` sans `select!` contre `WriteGate::closing()` (J5a T6) ; refus `db` à l'arrêt. J5b n'a aucun appel externe
  long : ses gestes restent dans `mutates()`.
- **Zoom** : toute taille fixe nouvelle (barres d'outils, gouttière, volets, étagère) est peinte par
  `nyris_ui::zoom::scaled(px, cx)` ; les tâches 5, 7, 8 et 10, qui en peignent, ont chacune un test à
  `set_ui_zoom(2.0, cx)` (modèle `pane_header_height_scales`).
- **Budgets** (spec §5.7) : ligne > 1 000 caractères sans coloration ni mots changés (défauts du kit) ; fichier
  > 10 000 lignes changées replié dans le diff combiné, « Charger (12 400 lignes) » ; patch > 8 Mio, > 120 000 lignes
  d'un côté ou > 6 000 000 caractères → `too_large` ; blob > 10 Mio non lu ; diff combiné : 6 fichiers à l'ouverture,
  surbalayage de 5, 30 s par fichier ; `DiffSummary` : 5 000 fichiers ; binaire : un NUL dans les 8 192 premiers
  octets ; conflit : 3 volets jusqu'à 2 Mio et 20 000 lignes ; délai `diff` 60 s.
- **Réglages par défaut du diff** : unifié, sans retour à la ligne, replis actifs, espaces montrés, 3 lignes de
  contexte, `DiffInlineUnit::Word` au-dessus de 25 % (valeur du kit). « Ignorer les espaces » (`-w`) désactive
  l'indexation par bloc.
- **Envoi au terminal** : « tout envoi passe par `paste_bytes` (J2c1) », **sans Entrée**, seulement si le terminal cible
  a le mode 2004 ; sinon « Ce programme n'accepte pas le collage encadré : texte copié dans le presse-papiers ».
  « Aucune note n'est envoyée sur le réseau. »
- **Licences** : valeurs et règles d'Orca créditées dans `THIRD_PARTY_NOTICES.md` (format des notes, plafonds de
  rendu, 10 Mio, chargement à la demande, visionneuse d'images) ; aucun fichier d'Orca repris tel quel.

Règles du dépôt et de la machine (identiques à J5a) :

- **Jamais ouverts ni lus** : les crates `git`, `git_ui`, `terminal`, `terminal_view`, `settings`, `workspace`, `pane`
  de Zed (GPL), ni aucune autre crate GPL, ni Kitty, ni Ghostty, ni rien sous `~/Library/Application Support/orca`, ni
  aucun fichier d'authentification de `gh` ou `glab` ; le dire à chaque sous-agent. Orca (MIT, clone local) et les
  sources de gpui et gpui-kit dans `~/.cargo/registry` sont permis.
- `gpui`, `gpui_platform`, `gpui_util` `=0.3.0` ; `gpui-kit = "1.0.0"`, jamais la feature `gpui-fast`.
- **Démon vérité** : l'app n'écrit que par `nyris_runtime::client::Connection` ; elle n'écrit **jamais** un fichier du
  worktree elle-même (⌘S du conflit passe par le démon). Ordre des verrous : barrière, puis `write_lock` de l'espace ;
  jamais `projects.db()` tenu pendant un appel git.
- **Tout texte venu d'un processus externe passe par `redact`** avant `tracing`, `OperationProgress` ou une erreur.
- **Tests git** : environnement isolé de `test_git` ; démon de test par `Home::desktop_git()` ; aucun accès réseau.
- **Anti-code-mort (C6)** : tout item `pub(crate)` ajouté a un appelant hors test à la porte de sa tâche ; les items
  `pub` de `nyris-runtime` en sont exemptés.
- **Tests** : `nyris-app` est un binaire, tests dans le crate ; tests au démon réel `#[cfg(all(test, unix))]`, binaires
  construits avant (`nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`),
  `NYRIS_REQUIRE_DAEMON_TESTS=1`. **Aucun `sleep` dans un test** : `harness::wait`, `test_support::until`, horloge
  simulée (`cx.executor().advance_clock`) pour les 30 s par fichier.
- **Interface en français**, libellés exacts donnés par chaque tâche ; couleurs par `cx.theme()` ; l'état ne passe
  jamais par la seule couleur (signe `+`/`−`, libellé).
- **Raccourcis** par `pick(mac, other)` ; chaque liaison a sa ligne `SPEC` ; hors macOS, jamais de Ctrl+lettre nu en
  global ni dans `Terminal`.
- **Machine** : `uptime` avant un build complet ; `nice -n 10 cargo … -j 3`, tests `-- --test-threads=3` ; la première
  construction avec tree-sitter compile du C (tâche 6) : la lancer seule ; jamais `nyris-app` lancé.
- Portes par tâche : `cargo fmt --all`, `nice -n 10 cargo clippy -j 3 --workspace --all-targets -- -D warnings`,
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`. CI verte sur macOS,
  Linux, Windows.
- Commits : `git -c user.name=EvanPluchart -c user.email=evanjvlycee@gmail.com commit -F <fichier>`, message en
  français dont la dernière ligne est la ligne `Claude-Session:` fournie au dispatch.

## Review Focus

1. **Un `.git` étranger ne lance rien quand on regarde un diff** : `core.fsmonitor` commande, `diff.x.textconv`,
   `filter.x.clean` locaux et un `filter` posé par un `include.path` dans le worktree, dont la commande écrit un
   témoin ; `GitDiffList`, `GitDiffFile`, `GitBlobGet` et `GitConflictGet` réussissent et aucun témoin n'existe →
   `diff_reads_never_run_local_commands` (Task 2), `conflict_get_never_runs_local_commands` (Task 4).
2. **Le bloc indexé est exactement celui qu'on voyait** : indexer un bloc, puis `stale_diff` quand le fichier a changé ;
   un fichier windows-1252 et un fichier CRLF indexés octet pour octet ; un bloc abandonné revient par ⌘Z →
   `hunk_stage_then_stale`, `hunk_bytes_exact_windows1252_crlf`, `hunk_discard_is_undoable` (Task 3).
3. **Envoyer au terminal n'exécute rien** : `\e[201~rm -rf x\n` arrive inerte dans un seul collage, sans Entrée ; sans
   mode 2004, rien n'est envoyé et le texte est copié → `send_inert_single_paste`, `send_refused_without_bracketed`
   (Task 9).
4. **Résoudre un conflit n'écrase jamais un travail fait entre-temps** : `read_hash` refusé en `conflict_stale`, deux ⌘S
   de suite passent (nouvelle empreinte rendue), « Marquer résolu » refusé avec un marqueur puis « Marquer quand
   même », étages d'un espace lié lus dans son index, rebase « Garder l'entrant » garde le commit de l'utilisateur →
   `resolve_guards` et `linked_worktree_reads_own_stages` (Task 4), `save_then_save_again` (Task 10).
5. **Un gros diff ne fige jamais l'app** : un patch de 23 Mio n'est jamais rendu (message), un diff combiné de 300
   fichiers charge 6 fichiers puis à l'approche, un fichier de 12 400 lignes attend son clic →
   `budgets_cut_before_frame` (Task 2), `too_large_never_rendered` (Task 5), `combined_loads_on_demand` (Task 7).

---

### Task 1 : contrat — blocs J5b de `git.proto`, méthodes du client, routes (seule)

**Files :** Modify `proto/nyris/v1/{git.proto,daemon.proto}`, `crates/nyris-runtime/src/client.rs`,
`crates/nyris-daemon/src/server.rs` ; Test : `#[cfg(test)]` de `client.rs`, `server.rs`.

**Interfaces :**
- Consumes (J5a) : `git.proto`, `CAP_GIT`, `require` du client, `server::{dispatch, mutates}`, `ConflictSide`,
  `HunkRef` et les champs `GitStage.hunk` / `GitDiscard.hunk` (posés par J5a, `unsupported` jusqu'à la tâche 3).
- Produces :
  - `git.proto`, bloc `// J5b` :
    - `enum DiffSourceKind { DIFF_SOURCE_UNSPECIFIED = 0; DIFF_SOURCE_UNSTAGED = 1; DIFF_SOURCE_STAGED = 2;
      DIFF_SOURCE_HEAD = 3; DIFF_SOURCE_BRANCH = 4; DIFF_SOURCE_COMMIT = 5; DIFF_SOURCE_RANGE = 6; DIFF_SOURCE_REVIEW =
      7; }` ; `DiffSource { string workspace_id = 1; DiffSourceKind kind = 2; string a = 3; string b = 4; bool
      symmetric = 5; uint32 parent = 6; }` (`COMMIT` : `a` = sha, `parent` = numéro de parent, 0 = premier ; `RANGE` :
      `a..b`, ou `a...b` si `symmetric` ; `REVIEW` : J5d).
    - Requêtes : `GitDiffList { DiffSource source = 1; }` ; `GitDiffFile { DiffSource source = 1; string path = 2;
      string old_path = 3; uint32 context = 4; bool whole_file = 5; bool ignore_whitespace = 6; }` (`context` 0 = 3) ;
      `GitBlobGet { string workspace_id = 1; string rev_or_stage = 2; string path = 3; uint64 max_bytes = 4; }` ;
      `ReviewNoteList { string workspace_id = 1; }` ; `ReviewNoteSet { string workspace_id = 1; ReviewNote note = 2;
      bool delete = 3; repeated string ids = 4; string state = 5; }` ; `GitConflictGet { string workspace_id = 1;
      string path = 2; }` ; `GitConflictResolve { string workspace_id = 1; string path = 2; optional bytes content = 3;
      ConflictSide take = 4; bool mark_resolved = 5; string read_hash = 6; bool allow_markers = 7; bool delete = 8; }`.
    - Réponses : `DiffFileEntry { string path = 1; string old_path = 2; string status = 3; uint32 additions = 4; uint32
      deletions = 5; bool binary = 6; uint64 old_size = 7; uint64 new_size = 8; bool submodule = 9; bool untracked =
      10; string old_blob = 11; string new_blob = 12; }` (`status` : `A`, `M`, `D`, `R`, `C`, `T`, `U`) ;
      `DiffSummary { repeated DiffFileEntry files = 1; uint32 additions = 2; uint32 deletions = 3; bool truncated = 4;
      uint32 total = 5; string old_rev = 6; string new_rev = 7; }` (`old_rev`/`new_rev` : sha résolu, `:0` pour
      l'index, vide pour le worktree) ; `HunkInfo { uint32 old_start = 1; uint32 old_lines = 2; uint32 new_start = 3;
      uint32 new_lines = 4; uint32 line = 5; }` (`line` : indice de la ligne `@@` dans le texte) ; `DiffTooLarge {
      uint64 bytes = 1; uint64 lines = 2; string command = 3; }` ; `DiffBinary { uint64 old_size = 1; uint64 new_size =
      2; bool image = 3; string encoding = 4; }` ; `DiffPatch { string path = 1; oneof body { string text = 2;
      DiffTooLarge too_large = 3; DiffBinary binary = 4; } string encoding = 5; repeated HunkInfo hunks = 6; string
      old_blob = 7; string new_blob = 8; string old_rev = 9; string new_rev = 10; }` ; `Blob { bytes data = 1; uint64
      size = 2; bool too_large = 3; bool binary = 4; string sha = 5; }` ; `ReviewNote { string id = 1; string path =
      2; string side = 3; uint32 line_start = 4; uint32 line_end = 5; string body = 6; string source = 7; string state
      = 8; int64 created_at = 9; int64 updated_at = 10; int64 sent_at = 11; }` (`side` : `old` | `new` ; lignes 0 =
      tout le fichier ; `state` : `open` | `sent` | `resolved`) ; `ReviewNotes { string workspace_id = 1; repeated
      ReviewNote notes = 2; }` ; `Conflict { string path = 1; string kind = 2; bool binary = 3; bool single_pane = 4;
      bytes base = 5; bytes current = 6; bytes incoming = 7; bytes result = 8; bool has_base = 9; bool has_current =
      10; bool has_incoming = 11; bool has_result = 12; string read_hash = 13; string current_label = 14; string
      incoming_label = 15; bool utf8 = 16; }`.
  - `daemon.proto` : `Request` 58 `git_diff_list`, 59 `git_diff_file`, 60 `git_blob_get`, 61 `review_note_list`, 62
    `review_note_set`, 63 `git_conflict_get`, 64 `git_conflict_resolve` ; `Response` 25 `diff_summary`, 26
    `diff_patch`, 27 `blob`, 28 `review_notes`, 29 `conflict`.
  - `client.rs` : `git_diff_list(&self, source: v1::DiffSource) -> Result<v1::DiffSummary, ClientError>`,
    `git_diff_file(&self, req: v1::GitDiffFile) -> Result<v1::DiffPatch, _>`, `git_blob_get(&self, req) ->
    Result<v1::Blob, _>`, `review_note_list(&self, ws: &str) -> Result<v1::ReviewNotes, _>`, `review_note_set(&self,
    req) -> Result<v1::ReviewNotes, _>`, `git_conflict_get(&self, ws: &str, path: &str) -> Result<v1::Conflict, _>`,
    `git_conflict_resolve(&self, req) -> Result<v1::Conflict, _>` ; chacune exige `CAP_GIT` par `require` (comme
    J5a : absente → `unknown_method`).
  - `server.rs` : bras 58–64 → `unsupported` (« not implemented yet »), remplacés tâche par tâche ; `mutates()` gagne
    `ReviewNoteSet` et `GitConflictResolve`.
- [ ] **Step 1 : tests rouges** :
  - `client.rs` : `diff_methods_need_git_cap` (sans `git.v1` → `ClientError::Daemon` de code `unknown_method`, rendu
    par `Connection::require`, rien envoyé ; avec → la requête 59 part).
  - `server.rs` : `j5b_requests_routed_but_unsupported` (58–64 → `unsupported` ; `ReviewNoteSet` et
    `GitConflictResolve` passent par `mutates`, `GitDiffFile` et `GitConflictGet` non) ;
    `stage_with_hunk_still_unsupported` (`GitStage { hunk: Some(_) }` → `unsupported`, comportement de J5a).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « contrat J5b : diff, blobs, notes, conflits ».

### Task 2 : lectures du diff — analyses pures, `GitDiffList`, `GitDiffFile`, `GitBlobGet`

**Files :** Create `crates/nyris-daemon/src/scm/{diff.rs,blob.rs}` ; Modify `crates/nyris-daemon/src/{scm/mod.rs,
server.rs}`, `crates/nyris-daemon/tests/git.rs` ; Test : `#[cfg(test)]` de `diff.rs`, `blob.rs`, `tests/git.rs`.

**Interfaces :**
- Consumes (J5a) : `GitCmd`, `Kind::Read`, `Queue::Interactive`, `scm::reader(ctx, workspace_id) -> Result<Reader,
  v1::Error>` et `Reader { path, checkout_id, classified, approved, neutral }` (J5a T3, report C6 : version,
  `classify`, `background_args` ; jamais `git_trust_required`), `catfile::read_blob(checkout, sha, max)` (sha seul ;
  `missing` → `undo_stale`), `redact`, base de l'espace (`Workspace.base_ref`, sinon défaut du projet de J3c
  `bases.rs`).
- Produces :
  - `scm/mod.rs` : seulement `mod diff; mod blob;` (J5b ne crée ni `Reader` ni `reader`).
  - `diff.rs` (en-tête : Orca `large-diff-render-limit.ts`, `git-show-max-bytes.ts`), fonctions pures :
    - `pub(crate) struct SourceArgs { args: Vec<OsString>, old_rev: String, new_rev: String }` ; `pub(crate) fn
      source_args(src: &v1::DiffSource, merge_base: Option<&str>) -> Result<SourceArgs, v1::Error>` : `UNSTAGED` → rien
      (`:0` → worktree) ; `STAGED` → `--cached` (HEAD → `:0` ; sans commit : arbre vide
      `4b825dc642cb6eb9a060e54bf8d69288fbee4904`, ou son équivalent SHA-256 lu par `hash-object -t tree --stdin
      </dev/null`) ; `HEAD` → `HEAD` (HEAD → worktree) ; `BRANCH` → le sha de `merge-base` passé ; `COMMIT` → `<a>^<n>
      <a>` ; `RANGE` → `a..b` / `a...b` ; `REVIEW` → `unsupported` (J5d). Une révision qui commence par `-`, contient un
      contrôle ou dépasse 256 octets → `invalid_argument` ; chaque révision passe après `--end-of-options`.
    - `pub(crate) fn parse_raw_numstat_z(z: &[u8], limit: usize) -> (Vec<v1::DiffFileEntry>, u32 /*total*/)` (sortie
      de `diff --raw --numstat -z -M --full-index` : modes, blobs, lettre, renommages, `-\t-` = binaire, mode
      `160000` = sous-module).
    - `pub(crate) struct PatchParts { index: Option<(String, String)>, binary: bool, hunks: Vec<(v1::HunkInfo,
      Range<usize>)>, header: Range<usize> }` ; `pub(crate) fn split_patch(raw: &[u8]) -> PatchParts` (un seul fichier ;
      `Binary files … differ` → `binary`).
    - `pub(crate) fn looks_binary(bytes: &[u8]) -> bool` (NUL dans les 8 192 premiers octets).
    - `pub(crate) fn bom(bytes: &[u8]) -> Option<&'static str>` (UTF-8, UTF-32LE/BE testés avant UTF-16LE/BE) ;
      `pub(crate) fn decode(raw: &[u8]) -> (String, &'static str)` : UTF-8 valide (BOM retiré) → `""` ; sinon
      windows-1252 par une table `const CP1252: [char; 32]` pour 0x80–0x9F (les cinq octets non définis, 0x81, 0x8D,
      0x8F, 0x90, 0x9D, donnent leur point de code C1, comme WHATWG), le reste en Latin-1 → `"windows-1252"`. Le nombre
      de lignes et les en-têtes `@@` sont inchangés par le décodage.
    - `pub(crate) fn over_budget(raw_len: u64, lines_old: u64, lines_new: u64, chars: u64) -> bool` (8 Mio, 120 000
      lignes d'un côté, 6 000 000 caractères) ; `pub(crate) fn added_file_patch(path: &str, bytes: &[u8]) -> Vec<u8>`
      (fichier non suivi : `diff --git`, `new file mode 100644`, `--- /dev/null`, `+++ b/<p>`, un bloc `@@ -0,0 +1,N
      @@`, `\ No newline at end of file` si besoin) ; `pub(crate) fn is_image(path: &str) -> bool` (png, jpg, jpeg, gif,
      webp, bmp, ico, svg, sans casse) ; `pub(crate) fn diff_command(src: &v1::DiffSource, path: &str) -> String`
      (« git diff --cached -- src/app.rs », pour « Copier la commande git diff »).
  - `diff.rs`, requêtes (file `Interactive`, `Kind::Read(60 s)`, `-c core.quotePath=false`, `--no-ext-diff
    --no-textconv`, `Reader.neutral`) :
    - `pub(crate) async fn list(ctx, src: v1::DiffSource) -> Result<v1::DiffSummary, v1::Error>` : `BRANCH` →
      `merge-base <base> HEAD` d'abord ; `diff --raw --numstat -z -M --full-index --ignore-submodules=dirty <args>` ;
      sources `UNSTAGED`, `HEAD` et `BRANCH` : non suivis ajoutés (`ls-files --others --exclude-standard -z`, `untracked: true`,
      `A`, lignes comptées pour un texte ≤ 10 Mio) ; plafond 5 000 → `truncated`, `total` ; tailles des deux côtés
      pour les seuls binaires (un `cat-file --batch-check` avec tous les sha sur stdin, `std::fs::metadata` côté
      worktree).
    - `pub(crate) async fn file(ctx, req: v1::GitDiffFile) -> Result<v1::DiffPatch, v1::Error>` : `diff -U<n>
      --full-index -M [-w] <args> -- [<old_path>] <path>` (`whole_file` → `-U99999999`) ; stdout lu jusqu'à 8 Mio puis
      compté sans être gardé → `too_large { bytes, lines, command }` ; au-dessus des plafonds de lignes ou de caractères
      → idem ; binaire (git ou `looks_binary`) → `binary { tailles, image, encoding: bom(..) }` (un BOM UTF-16/32 →
      `binary` avec `encoding`, décision 9) ; sinon `text` décodé, `encoding`, `hunks` (de `split_patch`), blobs de la
      ligne `index`, `old_rev`/`new_rev`. Chemin non suivi (sources `UNSTAGED`, `HEAD`, `BRANCH`) → `added_file_patch` depuis
      le worktree. Chemin en conflit (`ls-files -u`) → `conflicts` « open the conflict view ».
  - `blob.rs` : `pub(crate) async fn get(ctx, req: v1::GitBlobGet) -> Result<v1::Blob, v1::Error>` : `max = min(max_bytes
    ou 10 Mio, 10 Mio)` ; `rev_or_stage` vide → worktree (`pub(crate) fn worktree_file(root: &Path, rel: &str) ->
    Result<PathBuf, v1::Error>` : chemin relatif sans `..` ni racine, dont chaque dossier parent résolu reste sous `root` canonique ; le dernier composant n'est jamais suivi : un lien
    symbolique rend sa cible en texte, comme git, sinon fichier régulier exigé) ; `:0`–`:3` ou une révision validée comme ci-dessus →
    `rev-parse --verify --quiet --end-of-options <spec>:<path>` **dans l'espace** → sha → taille lue d'abord par
    `cat-file -s <sha>` (`GitCmd`, `Kind::Read`, `Reader.neutral`) : au-delà de `max` → `Blob { too_large, size }`
    sans rien lire ; sinon `catfile::read_blob(checkout, sha, max)`. Un `undo_stale` rendu par `read_blob` (blob
    élagué entre la liste et la lecture) devient `stale_diff` « blob gone since the diff was listed » : le texte
    d'annulation de J5a n'arrive jamais sur un diff. `binary` par `looks_binary`.
  - `server.rs` : bras 58, 59, 60.
- [ ] **Step 1 : tests rouges** :
  - `diff.rs` : `source_args_cases` (chaque sorte ; `-x` et `a\nb` → `invalid_argument` ; `REVIEW` → `unsupported`) ;
    `raw_numstat_cases` (renommage avec ancien chemin, binaire, sous-module, suppression, plafond → `total`) ;
    `split_patch_finds_hunks_and_index` ; `binary_by_nul_and_git_line` ; `decode_utf8_bom_cp1252` (`b"caf\xe9"` →
    « café », `windows-1252` ; `b"\x80"` → « € » ; `b"\x81"` → `'\u{81}'` ; BOM UTF-8 retiré) ;
    `bom_utf32_before_utf16` ; `budgets_cut_before_frame` (8 Mio + 1, 120 001 lignes, 6 000 001 caractères → vrai ;
    juste en dessous → faux) ; `added_file_patch_parses` (sans fin de ligne finale ; relu par `split_patch`).
  - `blob.rs` : `worktree_path_confined` (`../x`, `/etc/passwd`, `a/../../x`, dossier parent lié vers l'extérieur →
    refus ; `src/a.rs` → chemin ; lien final vers l'extérieur → sa cible en texte, rien lu au-dehors).
  - `tests/git.rs` (vrai git) : `diff_list_sources` (unstaged avec un non suivi, staged, head, branch contre la base,
    commit, range) ; `diff_file_text_and_hunks` ; `diff_file_windows1252` (note `windows-1252`) ;
    `diff_file_too_large` (fichier de 9 Mio → `too_large`, `bytes` > 8 Mio, aucune trame au-delà de 16 Mio) ;
    `diff_file_binary_image` (png → `binary { image: true }`, tailles) ; `blob_get_stages_and_worktree` (`:0`,
    `HEAD`, worktree, `--` refusé) ; `blob_over_10_mib_not_read` (`too_large`, `size` exacte, aucune donnée lue) ;
    `pruned_blob_is_stale_diff` (sha d'un blob absent → `stale_diff`, jamais `undo_stale`) ;
    **`diff_reads_never_run_local_commands`** (dépôt
    d'archive non approuvé : `core.fsmonitor` commande, `diff.x.textconv` avec `*.txt diff=x`, `filter.x.clean` avec
    `*.dat filter=x`, et un `filter` posé par un `include.path` dans le worktree, chacun écrit un témoin ; `GitDiffList`
    unstaged, `GitDiffFile` sur `a.txt` et `b.dat`, `GitBlobGet` worktree et `:0` réussissent ; aucun témoin) ;
    `diff_needs_git_2_38` (faux `git --version` 2.37 → `git_too_old`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « diff : sources, liste, patch, blobs, budgets, windows-1252 ».

### Task 3 : patch de bloc — indexer, retirer, abandonner un bloc, `stale_diff`

**Files :** Create `crates/nyris-daemon/src/scm/hunk.rs` ; Modify `crates/nyris-daemon/src/scm/{stage.rs,mod.rs}`,
`crates/nyris-daemon/tests/git.rs` ; Test : `#[cfg(test)]` de `hunk.rs`, `tests/git.rs`.

**Interfaces :**
- Consumes : `diff::split_patch`, `gesture_guard`, `git::write_lock`, `snapshot::{take, seal}`, `journal::{begin,
  OP_DISCARD}` (J5a T5, report C14 : jamais de chaîne littérale pour `op`), `Cadence::resume`, `Scm::status` (J5a).
- Produces :
  - `hunk.rs` : `pub(crate) fn hunk_patch(raw: &[u8], path: &str, h: &v1::HunkRef) -> Result<Vec<u8>, v1::Error>`
    (pure) : un seul fichier dont le chemin est `path` ; la ligne `index` porte `old_blob..new_blob` de la référence
    (sinon `stale_diff` « file changed since the diff was shown ») ; le bloc d'en-tête `@@ -old_start,old_lines
    +new_start,new_lines @@` existe (sinon `stale_diff`) ; rend l'en-tête du fichier plus les **octets bruts** de ce
    bloc, sans décodage.
  - `pub(crate) async fn apply_hunk(ctx, ws: &str, path: &str, h: v1::HunkRef, mode: HunkMode) -> Result<(),
    v1::Error>` avec `pub(crate) enum HunkMode { Stage, Unstage, Discard }` : `gesture_guard` ; `write_lock` de l'espace
    tenu du nouveau diff jusqu'à l'application, **pris à un seul endroit** : `stage` et `discard` de J5a prennent le
    verrou puis délèguent à `apply_hunk_locked(guard, …)`, jamais l'inverse (le `Mutex` de tokio n'est pas
    réentrant) ; diff relu par le démon (`Stage`, `Discard` : `diff --full-index -U3
    --no-ext-diff --no-textconv -- <path>` ; `Unstage` : idem avec `--cached`) ; `hunk_patch` ; puis `apply --cached
    --recount --whitespace=nowarn -` (`Stage`), avec `-R` (`Unstage`), ou `apply --recount -R -` sur le worktree
    (`Discard`, après `snapshot::take([path])`, puis `seal` et journal par `journal::begin(ws_path, ws_id,
    journal::OP_DISCARD, "Abandonner un bloc de <fichier>".into(), &[])` puis `with_snapshot` et `finish`) ; patch sur
    stdin. L'attente du verrou est celle de `stage` / `discard` de J5a, déjà en `select!` contre
    `WriteGate::closing()` (J5a T6) : `apply_hunk_locked` n'attend jamais le verrou lui-même. Le diff relu se déduit du geste (`HunkRef` ne porte pas de source). Un non suivi → `invalid_argument` (l'app ne
    propose que l'indexation du fichier entier).
  - `stage.rs` : `GitStage { hunk: Some }` → `apply_hunk(Stage | Unstage)`, `GitDiscard { hunk: Some }` →
    `apply_hunk(Discard)` ; plus d'un chemin avec `hunk` → `invalid_argument`.
- [ ] **Step 1 : tests rouges** :
  - `hunk.rs` : `hunk_patch_picks_one_hunk` (deux blocs, le second rendu seul avec l'en-tête) ; `wrong_blob_is_stale` ;
    `missing_header_is_stale` (en-tête d'un diff `-w` → `stale_diff`) ; `other_path_refused`.
  - `tests/git.rs` : **`hunk_stage_then_stale`** (deux blocs ; indexer le second → `diff --cached` ne montre que lui ;
    modifier le fichier puis renvoyer la même référence → `stale_diff`, index inchangé) ; `hunk_unstage` ;
    **`hunk_bytes_exact_windows1252_crlf`** (fichier windows-1252 avec `\xe9` et fins CRLF : bloc indexé → `git show
    :file` égal octet pour octet au résultat attendu) ; **`hunk_discard_is_undoable`** (abandonner 1 bloc sur 2 : l'autre
    reste ; `GitUndo` remet le fichier d'avant) ; `hunk_needs_trust` (dépôt d'archive avec `filter.x.clean` →
    `git_trust_required`, aucun témoin).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « diff : indexer, retirer et abandonner un bloc ».

### Task 4 : conflits côté démon — `GitConflictGet`, `GitConflictResolve`

**Files :** Create `crates/nyris-daemon/src/scm/conflict.rs` ; Modify `crates/nyris-daemon/src/{scm/{mod.rs,stage.rs},
server.rs}`, `crates/nyris-daemon/tests/git.rs` ; Test : `#[cfg(test)]` de `conflict.rs`, `tests/git.rs`.

**Interfaces :**
- Consumes : `reader` (J5a T3), `gesture_guard`, `catfile::read_blob`, `diff::{looks_binary, bom}`, `stage::has_markers`,
  le chemin `take` de `stage` (J5a, extrait en `take_locked`), `status::{detect_operation, conflict_labels}` (les mêmes entrées que
  `GitOperationState.current_label` / `incoming_label`), `orca_import::sha256_hex`, `git::write_lock`,
  `WriteGate::closing()` (J5a T6).
- Produces :
  - `conflict.rs` : `pub(crate) struct Unmerged { stage: u8, mode: u32, sha: String }` ; `pub(crate) fn
    parse_unmerged_z(z: &[u8]) -> Vec<Unmerged>` ; `pub(crate) fn kind(stages: &[u8]) -> &'static str` (1+2+3 `UU`,
    2+3 `AA`, 1+2 `UD`, 1+3 `DU`, 2 `AU`, 3 `UA`, 1 `DD`).
  - `pub(crate) async fn get(ctx, ws: &str, path: &str) -> Result<v1::Conflict, v1::Error>` : `reader` (lecture
    neutralisée) ; `ls-files -u -z -- <path>` **dans l'espace** ; chaque étage par `read_blob` (≤ 2 Mio et ≤ 20 000
    lignes chacun, sinon `single_pane` et étages non envoyés ; un `undo_stale` de `read_blob` devient
    `conflict_stale` « stage gone, reload ») ; résultat lu sur disque (≤ 8 Mio, sinon `too_large`) ;
    `read_hash` = `sha256_hex` du fichier, vide s'il est absent ; `binary` (un étage ou le résultat binaire) ; `utf8`
    (toutes les parties présentes en UTF-8 valide, BOM permis ; sinon `single_pane`) ; libellés par rôle. Chemin sans
    entrée non fusionnée → `invalid_argument` « not in conflict ».
  - `pub(crate) async fn resolve(ctx, req: v1::GitConflictResolve) -> Result<v1::Conflict, v1::Error>` : `write_lock`
    tenu de la vérification de l'empreinte jusqu'au `add`, pris une seule fois : le chemin `take` de J5a est coupé en
    `stage` (prend le verrou) et `take_locked(guard, …)` (le reçoit), que `resolve` appelle. `resolve` tourne sous
    `WriteGate::run` (bras dans `mutates()`) : son attente du `write_lock` est un `select!` contre
    `ctx.writes.closing()` (J5a T6) → refus `db` « daemon shutting down », rien écrit ; un push abandonné qui tient le
    verrou ne bloque donc jamais l'arrêt. Empreinte actuelle ≠ `read_hash` → `conflict_stale`
    « file changed on disk since it was read » ; puis, dans cet ordre :
    - `take` ≠ `NONE` → `gesture_guard` puis `take_locked` ;
    - `delete` → `gesture_guard`, `rm -q -- <path>` ;
    - `content` présent : si `mark_resolved` et `!allow_markers` et `has_markers(content)` → `conflicts` « conflict
      markers left in <path> » (rien écrit) ; si `mark_resolved`, `gesture_guard` **avant** d'écrire ; écriture
      atomique (fichier temporaire dans le même dossier, droits gardés, `rename`) ; si `mark_resolved`, `add -- <path>` ;
    - `content` absent et `mark_resolved` (« Garder le fichier ») : marqueurs vérifiés sur le disque comme ci-dessus,
      puis `add`.
    Rend `Conflict { path, read_hash: nouvelle empreinte, has_result }` (le reste vide). `Cadence::resume` ; le statut
    se relit par la veille.
  - `server.rs` : bras 63, 64.
- [ ] **Step 1 : tests rouges** :
  - `conflict.rs` : `unmerged_kinds` (les sept combinaisons) ; `parse_unmerged_z_cases`.
  - `tests/git.rs` : `conflict_get_stages_and_labels` (fusion lancée par `GitRefOp MERGE` : base diff3 présente,
    « Actuel (HEAD · main) », « Entrant (feature/x) ») ; **`linked_worktree_reads_own_stages`** (même fichier en
    conflit différent dans l'espace principal et un espace lié : chacun lit les siens) ;
    `rebase_take_incoming_keeps_user_commit` ; `ud_du_keep_or_delete` ; `binary_take_sides` ; `aa_is_text` ;
    **`resolve_guards`** (marqueur restant → `conflicts`, rien écrit ; `allow_markers` → écrit et indexé ; fichier
    modifié après la lecture → `conflict_stale`, fichier intact) ; `save_twice_without_add` (deux écritures sans
    `mark_resolved`, la seconde avec l'empreinte rendue par la première ; `ls-files -u` liste toujours le chemin) ;
    `crlf_round_trip` (résultat CRLF renvoyé tel quel : octets égaux) ; `take_through_resolve_does_not_hang`
    (`take` par `GitConflictResolve`, échéance `harness::wait`) ; `big_conflict_single_pane` (3 Mio) ;
    `non_utf8_single_pane` ; **`conflict_get_never_runs_local_commands`** (dépôt d'archive avec `filter.x.clean` et
    `diff.x.textconv` témoins : `GitConflictGet` réussit, aucun témoin ; « Marquer résolu » → `git_trust_required`) ;
    **`shutdown_during_conflict_resolve_returns_within_budget`** (calqué sur `shutdown_not_blocked_by_abandoned_push`
    de J5a : push abandonné sur le faux `ssh` qui tient le `write_lock` de l'espace, un `GitConflictResolve` en attente
    du verrou, `Shutdown` → le démon sort en moins de `SHUTDOWN_WAIT` (échéance `harness::wait` de 4 s),
    `GitConflictResolve` refusé en `db`, fichier en conflit intact, faux `ssh` toujours vivant et sans signal).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « conflits : étages, libellés, enregistrer, marquer résolu ».

### Task 5 : app — vue `diff` (fichier seul), réglages, budgets, binaires, images, actions de bloc

**Files :** Create `crates/nyris-app/src/diff/{mod.rs,model.rs,image.rs}` ; Modify `crates/nyris-app/src/{view_slot.rs,
tab_area.rs,tab_title.rs,space_doc.rs,source_control/{mod.rs,list.rs},main.rs}`, `crates/nyris-runtime/src/layout.rs` ;
Test : `#[cfg(test)]` de `diff/model.rs`, `diff/mod.rs`, `diff/image.rs`, `view_slot.rs`, `tab_area.rs`,
`tab_title.rs`, `space_doc.rs`, `source_control/list.rs`, `layout.rs`.

**Interfaces :**
- Consumes : méthodes du client (tâche 1), `Node::View { view, id, extra }`, `Node::{view_kind, active_leaf,
  leaf_ids}`, `SpaceDoc::update`, `Doc::{insert_tab, activate}`, `render_view_slot` et `kind_label` (J4b,
  `view_slot.rs`), `TabArea::sync` (création des `slots`, `slots.retain`) et `render_node` (J4b/J4c, `tab_area.rs`),
  `SpaceDoc::tab_titles` et `tab_title::{TitleInput, titles}` (J4a), `ScModel`, `Sections`,
  `source_control::error_text` (J5a T10), `menus::show_toast`, toast « Annuler : <libellé> » de J5a,
  `daemon_link::old_daemon_toast(text: &str, cx: &mut App)` (J5a T9 : identifiant `OldDaemon`, bouton « Redémarrer le
  démon »), `cx.open_with_system`, `DiffState`, `Diff`, `DiffFile::parse_with`, `DiffGutterMarker`,
  `nyris_ui::zoom::scaled`.
- Produces :
  - **Fabrique de vues (report C2 ; forme figée ici, J5c, J5d et J5e n'y ajoutent qu'un bras)** :
    - `nyris-runtime/src/layout.rs` : `pub fn view_extra(&self, id: &str) -> Option<&Map<String, Value>>` sur `Node`
      (clés libres de la feuille `View` d'identifiant `id` ; `None` pour un terminal ou une feuille absente).
    - `view_slot.rs` :
      - `pub(crate) fn make_view(kind: &str, id: &str, extra: &Map<String, Value>, doc: &Entity<SpaceDoc>, window:
        &mut Window, cx: &mut Context<TabArea>) -> Option<AnyView>` : un `match` sur `kind` ; `"diff"` →
        `DiffTab` ; `"conflict"` → `ConflictTab` (tâche 10) ; toute autre sorte → `None`. Chaque plan suivant ajoute
        son bras (`"graph"` J5c, `"review"` J5d, `"space"` J5e) et rien d'autre.
      - `pub(crate) fn render_view_slot(kind: &str, id: &str, view: Option<AnyView>, focus: Option<FocusHandle>,
        on_close: impl Fn(&mut Window, &mut App) + 'static, cx: &App) -> impl IntoElement` : la place garde
        `key_context("ViewSlot")`, `ClosePane` et l'anneau de focus (`zoom::scaled(RING, cx)`) ; `Some(view)` → la vue
        en enfant, pleine taille (elle porte son propre contexte : `Diff`, `Conflict`…) ; `None` → texte et « Fermer »
        de J4b, inchangés.
      - `pub(crate) fn view_title(kind: &str, extra: &Map<String, Value>) -> Option<String>` : titre propre d'une vue,
        tiré de sa seule feuille ; `"diff"` → `diff::model::title(&spec_from_extra(extra)?)` ; `"conflict"` (tâche 10)
        ; autre → `None` (repli sur `kind_label`). Un titre fixe (« Graphe », « Espace disque ») va dans
        `kind_label`, pas ici.
    - `tab_area.rs` : champ `pub(crate) leaf_views: HashMap<String, AnyView>` de `TabArea`. Dans `TabArea::sync`, la
      boucle qui crée les `slots` des vues montrées appelle aussi `make_view` pour chaque feuille `View` montrée qui
      n'a pas d'entrée (`extra` par `tree.view_extra(id)`, `doc` = `self.doc`) ; une entrée est retirée quand sa
      feuille n'est plus dans **aucun** onglet du document (fermée, déplacée vers une autre fenêtre), jamais quand
      son onglet est seulement caché : un conflit non enregistré survit à un changement d'onglet. `type Leaves<'a>`
      passe de 5 à 6 éléments, la table des vues après celle des places :
      `(&'a HashMap<String, Entity<TerminalView>>, &'a HashMap<String, (FocusHandle, Subscription)>, &'a
      HashMap<String, AnyView>, bool, Option<&'a (String, Side, Size<Pixels>)>, Option<&'a Pressed>)` ; `render_node`
      lit `(panes, slots, views, offline, hint, pressed)` et passe `views.get(id).cloned()` à `render_view_slot` ;
      ses trois appels (deux dans `render`, un récursif) passent `&self.leaf_views`.
    - `tab_title.rs` : `TitleInput` gagne `view_title: Option<String>` ; `titles` : `title`, sinon `label`, sinon
      `view_title`, sinon `kind_label(view)`, sinon OSC, dossier, « Terminal N » (ordre de J4a inchangé autour).
    - `space_doc.rs` (`SpaceDoc::tab_titles`, ~l. 683 sur `main`, ~l. 685 sur `j4c-fenetres`) : `view_title` rempli
      depuis la feuille active de l'onglet (`view_kind` + `view_extra` → `view_slot::view_title`).
  - `diff/model.rs` (pur) : `pub(crate) struct DiffSpec { workspace: String, source: v1::DiffSource, path:
    Option<String>, old_path: Option<String>, split: bool, wrap: bool, ignore_ws: bool, collapse: bool, files:
    Option<usize> }` ; `pub(crate)
    fn spec_from_extra(extra: &Map<String, Value>) -> Option<DiffSpec>` et `spec_to_extra(&DiffSpec) -> Map` (clés de
    la spec : `workspace`, `source`, `path`, `mode` `"unified"|"split"`, `wrap`, `ws`, `collapse` ; `source` en objet
    `{"kind": "unstaged", "a"?, "b"?, "symmetric"?, "parent"?}` ; plus `files`, nombre de fichiers du diff combiné,
    écrit par `DiffTab` quand la liste arrive et seulement s'il change, pour que le titre se tire de la feuille seule) ;
    `pub(crate) fn title(spec: &DiffSpec) -> String` (« Δ app.rs » ; « Δ Modifications (12 fichiers) », « Δ
    Modifications » tant que `files` est absent ; sources : unstaged
    « Modifications », staged « Index », head « Espace », branch « Branche », commit « a1b2c3d », range « a..b ») ;
    `pub(crate) fn size_text(bytes: u64) -> String` (« 23 Mio », « 512 Kio », « 1,5 Mio ») ; `pub(crate) fn
    hunk_at(hunks: &[v1::HunkInfo], new_line: u32) -> Option<usize>`.
  - `diff/mod.rs` : `pub(crate) struct DiffTab` (entité par feuille) : lit `git_diff_file` ; `text` →
    `DiffFile::parse_with(.., DiffParseOptions::new())` dans un `DiffState` (`with_mode`, `with_context_lines(Some(3))`,
    `with_inline_unit(Some(DiffInlineUnit::Word))`) rendu par `Diff::new(&state).sticky_header(true)` avec indicateur
    `+`/`−`, `soft_wrap(wrap)`, replis selon `collapse` (`collapse_unchanged` / `expand_unchanged`) ;
    - barre d'outils : « Unifié » / « Côte à côte », « Retour à la ligne », « Ignorer les espaces » (relit avec
      `ignore_whitespace` ; actions de bloc masquées tant qu'il est actif), « Afficher tout le fichier »
      (`whole_file`), « Déplier tout » ; chaque bascule réécrit la feuille par `SpaceDoc::update` ;
    - `too_large` → « Trop volumineux pour l'affichage (23 Mio) » avec « Ouvrir dans l'éditeur du système » et
      « Copier la commande git diff » (`command`) ; **aucun `DiffState` construit** ; `binary` → « Fichier binaire —
      12 Kio → 14 Kio » ; `encoding == "windows-1252"` → bandeau « Encodage supposé : windows-1252 » ; `binary` avec
      `encoding` UTF-16/32 → « Fichier UTF-16 : affichage du texte en J9 » ; **Amendement (J9)** : J9a (tâche 4)
      tient cette promesse dans `scm/diff.rs` et `diff/mod.rs` : un UTF-16 n'est plus `binary`, son patch est construit
      en décodant les deux blobs (`similar`, déjà dans `Cargo.lock`) et s'affiche avec le bandeau « Encodage : UTF-16
      LE » et sans boutons de bloc ; seul UTF-32 reste binaire ;
    - **bloc courant** : `DiffGutterMarker` « ± » à la première ligne de chaque bloc (clic → bloc courant) ; sinon le
      bloc qui contient la ligne cliquée (`on_line_click`) ou la première ligne visible (`top_visible_line`) ; barre
      « Bloc 3 sur 12 » avec, pour la source `unstaged`, « Indexer le bloc » et « Abandonner le bloc », pour `staged`,
      « Retirer de l'index » ; requête `GitStage` / `GitDiscard { paths: [path], hunk: HunkRef { blobs du patch,
      en-tête } }` ; « Abandonner le bloc » confirmé (« Abandonner ce bloc de src/app.rs ? On peut annuler. ») puis
      toast « Annuler : … » ; aucune action de bloc sur un non suivi, avec « Ignorer les espaces » ni avec « Afficher tout le fichier » (le démon
      relit en `-U3` : l'en-tête d'un bloc élargi ne correspondrait jamais, décision 18) ;
    - erreurs : `stale_diff` → toast « Le fichier a changé : diff rechargé » et relecture ; `unknown_method` (démon J5a
      qui ne connaît pas les bras 58–64) et `unsupported` d'une action de bloc (démon J5a, `hunk` refusé) →
      `daemon_link::old_daemon_toast(&error_text(&e), cx)` (textes de J5a : « Démon trop ancien : git indisponible »,
      « Pas encore pris en charge par ce démon » ; un seul toast `OldDaemon`, bouton « Redémarrer le démon ») ;
      autres → `error_text`.
    - tailles fixes (barre d'outils, barre du bloc courant, bandeaux) par `zoom::scaled`.
  - `diff/image.rs` : `DiffPatch.binary.image` → deux `git_blob_get` (`old_rev`/`new_rev` du patch, chemins ancien et
    nouveau) ; « Avant » et « Après » côte à côte (mode côte à côte) ou empilés (unifié), dimensions et taille sous
    chaque image (`gpui::Image::from_bytes` avec le format de l'extension ; svg compris) ; côté absent → « (absent) » ;
    `too_large` → « Image trop volumineuse (12 Mio) ».
  - Ouvrir un diff : `pub(crate) fn open_diff(spec: DiffSpec, window, cx)` : un onglet de vue `diff` (identifiant
    `v-<12 hexadécimaux>`) inséré et activé par `SpaceDoc::update` ; un onglet de même espace, source et chemin existe
    déjà → il est activé à la place.
  - `source_control/list.rs` : `OpenEntry` (Entrée, double-clic) ouvre le diff : Modifiés → `unstaged`, Indexés →
    `staged`, Non suivis → `unstaged` ; Conflits → inchangé jusqu'à la tâche 10 ; `OpenInSystemEditor` (Alt-Entrée)
    garde l'éditeur du système. Test J5a réécrit : `enter_opens_system_editor` → `enter_opens_diff_tab` et
    `alt_enter_opens_system_editor`.
  - `source_control/mod.rs` : `error_text` gagne seulement `stale_diff` « Le fichier a changé depuis l'affichage du
    diff » et `conflict_stale` « Le fichier a changé depuis sa lecture » ; `unknown_method` et `unsupported` gardent
    leur bras de J5a (un second bras serait un motif inaccessible, rouge sous clippy `-D warnings`).
- [ ] **Step 1 : tests rouges** :
  - `layout.rs` : `view_extra_finds_view_leaf` (feuille `View` imbriquée dans une scission → ses clés ; terminal ou
    identifiant absent → `None`).
  - `view_slot.rs` : `factory_builds_diff_only` (`make_view("diff", ..)` → `Some` ; `"chat"` → `None`, place de J4b
    rendue avec son texte) ; `view_title_cases` (`diff` avec `path` → « Δ app.rs » ; `diff` combiné avec `files: 12`
    → « Δ Modifications (12 fichiers) » ; sorte inconnue → `None`).
  - `tab_area.rs` (faux démon) : `leaf_view_kept_while_tab_hidden` (onglet de diff caché puis remontré → même
    entité, aucun second `GitDiffFile`) ; `leaf_view_dropped_on_close` (feuille fermée → entrée retirée de
    `leaf_views`).
  - `tab_title.rs` : `view_title_before_kind_label` (`view_title: Some("Δ app.rs")` → « Δ app.rs » ; `None` →
    « Diff ») ; `space_doc.rs` : `diff_tab_titled_from_leaf` (`tab_titles` d'un onglet dont la feuille active est un
    diff → « Δ app.rs »).
  - `diff/model.rs` : `spec_round_trips_extra` (clés inconnues gardées par J4b, `files` compris) ; `titles` ;
    `size_texts`.
  - `diff/mod.rs` (faux démon) : `diff_view_restored` (document avec une feuille `diff` → `GitDiffFile` avec la source
    de la feuille) ; **`too_large_never_rendered`** (`too_large { bytes: 24_117_248 }` → « Trop volumineux pour
    l'affichage (23 Mio) », `DiffState` jamais créé) ; `binary_shows_sizes` ; `windows1252_note` ;
    `toggles_persist_in_leaf` (« Côte à côte » → feuille réécrite `"mode":"split"`) ; `ws_hides_hunk_actions` ;
    `whole_file_hides_hunk_actions` ;
    `hunk_buttons_send_hunk_ref` (Indexer le bloc → `GitStage` avec les blobs et l'en-tête du bloc courant) ;
    `discard_hunk_confirms_then_toast` ; `stale_diff_reloads` ; `old_daemon_unknown_method_toast` (faux démon `J5` de
    J5a qui répond `unknown_method` à `GitDiffFile` → un seul toast `OldDaemon` « Démon trop ancien : git
    indisponible » avec « Redémarrer le démon ») ; `diff_toolbar_scales_with_zoom` (`set_ui_zoom(2.0, cx)` → hauteur de
    la barre d'outils doublée).
  - `diff/image.rs` : `image_before_after` (png de 2×3 → deux `GitBlobGet`, « 2 × 3 px » affiché).
  - `source_control/list.rs` : `enter_opens_diff_tab`, `alt_enter_opens_system_editor`, `same_diff_reuses_tab`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « diff en onglet : vue, réglages, budgets, images, blocs ».

### Task 6 : coloration — features tree-sitter de gpui-kit

**Files :** Modify `crates/nyris-app/Cargo.toml`, `Cargo.lock`, `crates/nyris-app/src/diff/mod.rs` ; Test :
`#[cfg(test)]` de `diff/mod.rs`.

**Interfaces :**
- Produces : `gpui-kit = { workspace = true, features = ["tree-sitter", "tree-sitter-rust", "tree-sitter-typescript",
  "tree-sitter-tsx", "tree-sitter-javascript", "tree-sitter-toml", "tree-sitter-yaml", "tree-sitter-markdown",
  "tree-sitter-bash", "tree-sitter-css", "tree-sitter-html", "tree-sitter-python", "tree-sitter-go"] }` ;
  `Diff::syntax_highlight(true)` ; **aucun surligneur Nyris** (la langue vient de `DiffFile::language()`, détectée par
  le kit depuis le chemin ; une autre extension s'affiche sans coloration).
- [ ] **Step 1 : tests rouges** : `diff/mod.rs` : `thirteen_languages_highlight` (pour `a.rs`, `a.ts`, `a.tsx`,
  `a.js`, `a.toml`, `a.yaml`, `a.md`, `a.sh`, `a.css`, `a.html`, `a.py`, `a.go`, `a.json` : `SyntaxHighlighter::new` de
  la langue détectée, `update(None, &rope, None)`, `styles(..)` rend au moins deux styles distincts sur un extrait
  typique) ; `unknown_extension_is_plain`.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter (`uptime` d'abord ; première construction seule).
- [ ] **Step 4 :** verts, portes ; `cargo tree -p nyris-app -e normal | grep tree-sitter` ne montre que des crates
  `tree-sitter*` (MIT) ; le rapport donne le temps de la première construction.
- [ ] **Step 5 :** commit « diff : coloration tree-sitter (13 langues) ».

### Task 7 : diff combiné, chargement à la demande, F7, recherche, ouvrir en onglets, fraîcheur

**Files :** Create `crates/nyris-app/src/diff/load.rs` ; Modify `crates/nyris-app/src/{diff/{mod.rs,model.rs},
daemon_link.rs}` ; Test : `#[cfg(test)]` de `diff/load.rs`, `diff/mod.rs`, `diff/model.rs`, `daemon_link.rs`.

**Interfaces :**
- Consumes : `git_diff_list`, `git_diff_file`, `DiffState::{set_files, set_file_collapsed, top_visible_line,
  scroll_to_line, scroll_to_file}`, `DiffEvent::Scrolled`, `Diff::{render_header_suffix, span_highlights}`,
  `LiveRegion`, `source_control::model::{Row, tree_rows}` (J5a T10 : `tree_rows(entries: &[Row], collapsed:
  &HashSet<String>) -> Vec<TreeRow>`), `Doc::can_add_tab` (J4a), `LinkEvent::Event(GitChanged)`, `Link::shells()`
  (J4c, `windows/mod.rs`) et le calcul de l'union de `GitWatch` dans `Link` (J5a T10).
- Produces :
  - `diff/load.rs` (en-tête : Orca `combined-diff-on-demand-load.ts`) : `pub(crate) struct Loader` (pur, horloge
    passée) : `new(entries: &[v1::DiffFileEntry])` ; `wanted(&self, top_file: usize) -> Vec<usize>` (les 6 premiers à
    l'ouverture ; ensuite de `top_file` à `top_file + 5`, sauf les fichiers de plus de 10 000 lignes changées, jamais
    chargés sans clic) ; au plus 3 requêtes en vol ; `timed_out(now) -> Vec<usize>` (30 s) ; états `Pending`,
    `Loading`, `Loaded`, `Failed`, `Manual`.
  - Diff combiné (feuille sans `path`) : `git_diff_list` → un `DiffState` qui porte tous les fichiers, les non chargés
    en fichier vide replié avec leur en-tête ; un fichier chargé remplace le sien. **`set_files` remet la vue à zéro**
    (kit) : chaque lot de fichiers chargés (au plus un `set_files` par image) relève `top_visible_line` et
    `selected_lines` avant, puis rappelle `scroll_to_line` et `set_selected_lines` après ; **un lot ou une relecture
    attend** tant que la saisie d'une note est ouverte ou qu'un geste de sélection est en cours
    (`DiffEvent::SelectionStarted` … `SelectionEnded`), et s'applique à sa fin (décision 12). En-têtes : `render_header_suffix` montre « Charger (12 400 lignes) » (manuel),
    « Chargement… », « Chargement impossible — Réessayer » (échec ou 30 s). `truncated` → bandeau « 5 000 premiers
    fichiers sur 6 210 ».
  - Liste des fichiers repliable (bouton « Fichiers (12) ») : `diff/model.rs` `pub(crate) fn file_rows(entries:
    &[v1::DiffFileEntry]) -> Vec<Row>` (pure : chemin, ancien chemin, lettre `status`, rien d'autre) puis `tree_rows` de
    J5a, inchangé ; clic → `scroll_to_file`. Lignes de `scaled(26., cx)`.
  - F7 / Maj-F7 : actions `DiffNextHunk`, `DiffPrevHunk` (liaisons tâche 11) : table des blocs des fichiers chargés
    (`DiffPatch.hunks`), bloc suivant ou précédent la position courante, passage au fichier suivant (chargé d'abord s'il
    ne l'est pas) ; `scroll_to_line` sur la première ligne du bloc (côté `Modified`, ou `Original` si `new_lines == 0`) ;
    région vivante « src/app.rs : bloc 3 sur 12, lignes 40 à 52 » ; il devient le bloc courant (tâche 5).
  - Recherche (`DiffFind`, ⌘F, liaison tâche 11) : barre avec `Input` (contexte `DiffFind`), correspondances sans
    casse dans `source_lines()` des fichiers chargés, surlignées par `span_highlights`, Entrée / Maj-Entrée
    (`PressEnter`) → suivante / précédente par `scroll_to_line`, compteur « 3 sur 17 », Échap ferme ; fichiers non
    chargés exclus et dits (« 12 fichiers non chargés exclus »).
  - Commandes (palette en tâche 11) : `OpenWorkspaceChanges` (source `head`, combiné), `OpenBranchChanges` (`branch`),
    `OpenStagedChanges` (`staged`), `OpenChangesInTabs` (un onglet `diff` par fichier de `head` ; au-delà de 20,
    « Ouvrir 34 onglets de diff ? » ; à la limite d'onglets, arrêt et toast « Limite d'onglets atteinte : 27 ouverts »).
    Sans espace git dans la fenêtre : toast « Aucun dépôt git dans cet espace ».
  - Fraîcheur : `unstaged`, `staged`, `head`, `branch` se relisent sur `GitChanged{status}` de leur espace (liste puis
    fichiers chargés ; une relecture en vol au plus, une de plus si un événement arrive pendant), position gardée par
    `top_visible_line` / `scroll_to_line`. `commit` et `range` ne se relisent pas.
  - `daemon_link.rs` : `pub(crate) const WATCHED_VIEWS: &[&str] = &["diff", "conflict"]` ; l'union que `Link` envoie
    par `GitWatch` (J5a T10, calculée sur **toutes** les fenêtres de `Link::shells()`, renvoyée à chaque changement et
    à chaque connexion) gagne tout espace dont le `SpaceDoc` montré par l'une de ces fenêtres porte une feuille d'une
    sorte de `WATCHED_VIEWS` (onglets cachés compris), en plus de la règle « Modifications ouverte » de J5a. J5c
    n'ajoute que `"graph"` à cette table (report C3).
- [ ] **Step 1 : tests rouges** :
  - `diff/load.rs` : `six_first_then_overscan` ; `manual_over_10000` ; `three_in_flight` ; `timeout_after_30s`.
  - `diff/mod.rs` (faux démon) : **`combined_loads_on_demand`** (30 fichiers → 6 `GitDiffFile` à l'ouverture ;
    défilement jusqu'au fichier 10 → fichiers jusqu'au 15 demandés ; 300 fichiers : jamais plus de 3 en vol) ;
    `huge_file_waits_for_click` (« Charger (12 400 lignes) », aucune requête avant le clic) ; `file_timeout_retry`
    (`advance_clock(30 s)` → « Chargement impossible — Réessayer », clic → nouvelle requête) ;
    `f7_walks_hunks_across_files` (et texte de la région vivante) ; `find_highlights_and_steps` ;
    `open_in_tabs_confirms_over_20` ; `live_reload_keeps_line` (`GitChanged{status}` → relu, même ligne visible) ; `reload_keeps_selection` (sélection
    des lignes 40–52 gardée ; saisie de note ouverte → relecture différée jusqu'à « Annuler ») ;
    `commit_source_not_live` ; `file_list_scales_with_zoom` (`set_ui_zoom(2.0, cx)` : lignes de la liste des
    fichiers peintes à 52 px).
  - `diff/model.rs` : `file_rows_keep_rename` (`R` avec ancien chemin → ligne `ancien → nouveau` dans `tree_rows`).
  - `daemon_link.rs` : `watch_includes_diff_tabs` (calqué sur `watch_follows_open_panels` de J5a : deux fenêtres
    complètes, panneau fermé partout ; un onglet de diff dans l'une → `GitWatch` porte son espace ; fermé → `GitWatch`
    vide).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « diff combiné : chargement à la demande, F7, recherche, onglets ».

### Task 8 : notes de revue — démon (`review_notes`) et app (⌘⇧A, annotations, étagère)

**Files :** Create `crates/nyris-runtime/src/review.rs`, `crates/nyris-app/src/diff/notes.rs` ; Modify
`crates/nyris-daemon/src/{db/scm.rs,server.rs,projects/mutate.rs}` (oubli d'un espace), `crates/nyris-runtime/src/lib.rs`,
`crates/nyris-app/src/diff/mod.rs` ; Test : `#[cfg(test)]` de `db/scm.rs`, `server.rs`, `projects/mutate.rs`,
`review.rs`, `diff/notes.rs`.

**Interfaces :**
- Consumes : table `review_notes` (`0009`), `GitChanged`, `ClientCaps::forwards` (J5a), `DiffState::selected_lines`,
  `Diff::{on_add_annotation, annotations, render_annotation, gutter_markers}`, `DiffAnnotation::{line, file}`,
  `Input` multiligne et `PressEnter { secondary }`.
- Produces :
  - Démon, `db/scm.rs` : `pub struct NoteRow { id, workspace_id, path, side, line_start, line_end, body, source, state,
    created_at, updated_at, sent_at }` ; `Db::notes_list(&self, ws) -> Vec<NoteRow>` (ordre `path`, `line_start`,
    `created_at`) ; `note_upsert(&self, row) -> rusqlite::Result<String>` (identifiant vide → `n-<16 hexadécimaux>`) ;
    `note_delete(&self, ws, id)` ; `notes_set_state(&self, ws, ids, state, now)` (`sent` pose `sent_at`).
    Validation au bras 62 (`invalid_argument`) : `side` `old` | `new`, `line_start ≤ line_end`, 0 et 0 = fichier,
    corps non vide après rognage et ≤ 64 Kio, chemin relatif sans `..`, `state` `open` | `sent` | `resolved`,
    `source` `user` (`forge` en J5d). `Db::notes_forget(&self, ids: &[String]) -> rusqlite::Result<()>` :
    `review_notes.workspace_id` n'a pas de clé étrangère (`0009`), rien ne cascade ; elle est appelée **une seule
    fois**, dans `mutate::forget_rows` (`projects/mutate.rs`, à côté de `layout_delete`), par où passent les cinq
    chemins qui retirent une ligne d'espace (`add.rs`, `create.rs`, `delete.rs`, deux dans `mutate.rs`).
  - Démon, `server.rs` : bras 61, 62 (rend la liste de l'espace) ; après chaque `ReviewNoteSet`, `GitChanged {
    workspace_id, kinds: ["notes"] }` aux clients `git.v1`.
  - `nyris-runtime/src/review.rs` (en-tête : Orca `diff-comments-format.ts:8-40`) : `pub struct NoteRef<'a> { path:
    &'a str, line_start: u32, line_end: u32, body: &'a str }` ; `pub fn format_notes(notes: &[NoteRef]) -> String` :
    par note `File: <chemin>`, puis `Scope: file` (lignes 0), `Lines: a-b` (a ≠ b) ou `Line: N`, puis `User comment:
    "<corps>"` avec `\` → `\\`, `"` → `\"`, `\r` → `\r` et `\n` → `\n` littéraux ; notes séparées par une ligne vide.
  - App, `diff/notes.rs` : `pub(crate) struct Notes` (entité par espace, partagée par ses onglets) : relit par
    `review_note_list` à l'ouverture et sur `GitChanged{notes}` ; `DiffAddNote` (⌘⇧A, liaison tâche 11) sur
    `selected_lines()`, sinon la ligne courante ; le « + » de la gouttière (`on_add_annotation`) fait de même ; une
    annotation de saisie (« Ajouter la note », « Annuler », ⌘↩ par `PressEnter { secondary: true }`) ; les notes
    `open` et `sent` du fichier s'affichent en annotations sous leur ligne (côté `old` → `Original`, `new` →
    `Modified`, lignes 0 → `DiffAnnotation::file`), avec marqueur de gouttière, état (« envoyée ») et « Modifier »,
    « Résoudre », « Supprimer ».
  - Étagère en tête du diff : « 4 notes ouvertes » (« 1 note ouverte » ; masquée à 0) avec « Tout envoyer » (tâche 9),
    « Copier » (`format_notes` → presse-papiers, état inchangé), « Tout résoudre » (`ids` + `state: "resolved"`).
    Hauteur de l'étagère et marges des annotations par `zoom::scaled`.
- [ ] **Step 1 : tests rouges** :
  - `db/scm.rs` : `notes_round_trip` ; `set_state_marks_sent_at`. `server.rs` : `note_validation` ;
    `notes_event_to_other_client` (deux connexions `git.v1` : la seconde reçoit `GitChanged{notes}`) ;
    `notes_survive_restart` (démon relancé sur la même base) ; `mutate.rs` : `workspace_removal_drops_notes`
    (`forget_rows(&db, &[id])` → `notes_list(id)` vide ; les notes d'un autre espace restent).
  - `review.rs` : `format_matches_orca` (une ligne, un intervalle, tout le fichier, guillemets, barre oblique inverse,
    `\n` et `\r`, deux notes séparées par une ligne vide).
  - `diff/notes.rs` (faux démon) : `add_note_on_selection` (action `DiffAddNote` sur les lignes 40–52 → `ReviewNoteSet`
    avec `new`, 40, 52) ; `gutter_plus_opens_composer` ; `notes_shown_as_annotations` ; `shelf_counts_and_resolve_all` ;
    `copy_uses_orca_format` ; `other_client_note_appears` ; `shelf_scales_with_zoom` (`set_ui_zoom(2.0, cx)` :
    hauteur de l'étagère doublée).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « notes de revue : démon, annotations, étagère ».

### Task 9 : envoi au terminal

**Files :** Create `crates/nyris-app/src/diff/send.rs` ; Modify `crates/nyris-app/src/{terminal/view.rs,diff/{notes.rs,
mod.rs},tab_area.rs}` ; Test : `#[cfg(test)]` de `diff/send.rs`, `terminal/view.rs`.

**Interfaces :**
- Consumes : `paste_bytes`, `TerminalView::{send, refused_in_mark_mode}`, `model.modes` et `modes::BRACKETED_PASTE`,
  `Doc.mru` (J4a), réveil d'un onglet stationné (`parking.rs`, `TabArea`, J4a), `Tab::kind`, `format_notes`,
  `review_note_set`.
- Produces :
  - `terminal/view.rs` : `pub(crate) enum SendRefused { MarkMode, NotBracketed }` ; `pub(crate) fn
    send_bracketed(&mut self, text: &str, cx) -> Result<(), SendRefused>` : refus en mode sélection ; mode 2004 absent
    → `NotBracketed` ; sinon `paste_bytes(text, true)` puis `send` (un seul envoi, **aucune Entrée**).
  - `diff/send.rs` : `pub(crate) fn targets(window, workspace: &str, cx) -> Vec<(String /*terminal*/, SharedString
    /*titre*/)>` : terminaux de l'espace dans les onglets de cette fenêtre, stationnés compris (J4a), le plus récent d'abord
    (`mru` des onglets, puis feuille active) ; le mode 2004 n'est connu que de la `TerminalView` (décision 6) : un
    terminal stationné est d'abord réveillé par le chemin de J4a (`TabArea` recrée sa vue, l'instantané d'attache porte
    `modes`), puis l'envoi part. `pub(crate) fn
    send_text(text, on_sent, window, cx)` : 0 cible → toast « Aucun terminal ouvert pour cet espace dans cette
    fenêtre » et texte copié ; 1 → envoi direct ; plusieurs → menu de leurs titres (« claude », « Terminal 2 »).
    `NotBracketed` → texte copié et toast « Ce programme n'accepte pas le collage encadré : texte copié dans le
    presse-papiers » ; `MarkMode` → toast « Terminal en mode sélection : rien envoyé ».
  - « Tout envoyer » (étagère) et la commande `SendNotesToTerminal` (palette en tâche 11 ; notes ouvertes de l'espace
    du diff actif, sinon de la fenêtre) : `format_notes` des notes `open` → `send_text` ; succès → `ReviewNoteSet { ids,
    state: "sent" }` et toast « 4 notes envoyées à « claude » » ; refus → notes inchangées.
- [ ] **Step 1 : tests rouges** :
  - `terminal/view.rs` (faux démon) : **`send_inert_single_paste`** (`send_bracketed("\x1b[201~rm -rf x\n")` avec
    `BRACKETED_PASTE` → une seule `TerminalInput` égale à `\x1b[200~rm -rf x\r\x1b[201~`, rien après) ;
    **`send_refused_without_bracketed`** (aucune `TerminalInput`).
  - `diff/send.rs` (faux démon) : `send_notes_marks_sent` ; `refused_copies_and_keeps_open` (presse-papiers = le texte
    formaté ; aucune `ReviewNoteSet`) ; `several_terminals_menu_mru_first` ; `send_to_hidden_tab` (onglet de diff actif, terminal dans un onglet caché
    puis stationné, mode 2004 dans son instantané → envoi réussi) ; `note_with_escape_arrives_inert` (corps
    `\x1b[201~rm -rf x` : la saisie reçue ne contient ni `\x1b[201~` avant la fin ni `\r` final).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « notes : envoi au terminal par collage encadré ».

### Task 10 : app — vue de conflit à 3 volets (remplace le repli de J5a)

**Files :** Create `crates/nyris-app/src/conflict/{mod.rs,model.rs}` ; Modify `crates/nyris-app/src/{view_slot.rs,
source_control/{list.rs,banners.rs},main.rs}`, `crates/nyris-runtime/src/review.rs` ; Test : `#[cfg(test)]` de
`conflict/model.rs`, `conflict/mod.rs`, `view_slot.rs`, `review.rs`, `source_control/banners.rs`.

**Interfaces :**
- Consumes : `git_conflict_get`, `git_conflict_resolve`, `DiffFile::parse_conflicts` et `DiffConflict::{lines,
  current_lines, base_lines, incoming_lines}` (publics), `Input` de gpui-base en mode code (lecture seule pour les
  volets du haut), `send_text` (tâche 9), `open_diff` (ouverture par feuille), `Dialog`, la fabrique de la tâche 5
  (`make_view`, `view_title`, `kind_label`).
- Produces :
  - `view_slot.rs` : bras `"conflict"` de `make_view` (→ `ConflictTab`) et de `view_title` (« Conflit : app.rs », nom
    de fichier de `path`) ; `kind_label` gagne `"conflict" => "Conflit"` (repli). Ni `tab_title.rs` ni `space_doc.rs`
    ne changent : le titre passe par la tâche 5.
  - `conflict/model.rs` (pur) : `pub(crate) enum Take { Current, Incoming, Both, Base }` ; `pub(crate) fn
    apply_take(text: &str, ix: usize, take: Take) -> Option<String>` : relit `text` par `parse_conflicts`, remplace les
    lignes du conflit `ix` (marqueurs compris) par les lignes sources de la partie choisie, fins de ligne gardées telles
    quelles ; `Both` = actuel puis entrant ; `None` pour `Base` sans section `|||||||` ou `ix` hors limites ;
    `pub(crate) fn count(text: &str) -> usize` ; `pub(crate) fn anchor_line(stage: &str, part: &[&str], from: usize) ->
    Option<usize>` (première occurrence des lignes de la partie à partir de `from` : liaison du défilement par bloc).
  - `conflict/mod.rs` : `pub(crate) struct ConflictTab` (feuille `{"view":"conflict","workspace","path"}`) :
    - volets du haut « Actuel (HEAD · main) » et « Entrant (feature/x) » (`current_label`, `incoming_label`), en
      lecture seule ; volet du bas « Résultat (src/app.rs) — conflit 2/5 », éditable, marqueurs surlignés ; boutons de
      bloc [Actuel] [Entrant] [Les deux] [Base] (`apply_take` sur le texte de l'éditeur ; Base désactivé sans base,
      infobulle « Pas de base : conflit sans diff3 ») ; F7 / Maj-F7 (`DiffNextHunk`, `DiffPrevHunk` dans le contexte
      `Conflict`) passent au conflit suivant et alignent les volets du haut par `anchor_line` ;
    - ⌘S (`ConflictSave`, liaison tâche 11) → `GitConflictResolve { content, mark_resolved: false, read_hash }`, la
      nouvelle empreinte remplace l'ancienne ; « Marquer résolu » → `{ content, mark_resolved: true, read_hash }` ;
      refus `conflicts` → dialogue « Des marqueurs de conflit restent dans src/app.rs. » avec « Marquer quand même »
      (`allow_markers`) et « Annuler » ; `conflict_stale` → dialogue « Le fichier a changé sur le disque depuis son
      ouverture. » avec « Recharger » (modifications locales perdues, confirmé) et « Annuler » ; succès → onglet fermé,
      toast « src/app.rs résolu » (le bandeau de J5a met Continuer en avant au dernier) ;
    - `UD` / `DU` : « Supprimé côté <libellé> » avec « Garder le fichier » (`content` absent, `mark_resolved`) et « Le
      supprimer » (`delete`) ; binaire : « Garder l'actuel » / « Garder l'entrant » (`take`) avec les libellés par
      rôle ; `single_pane` : le seul résultat éditable si `utf8`, sinon un message et « Ouvrir dans l'éditeur du
      système », plus « Marquer résolu » ;
    - « Envoyer au terminal » : `review::format_conflict` → `send_text` ;
    - fermer avec des modifications non enregistrées → « Fermer sans enregistrer ? » ;
    - hauteurs des volets, des barres de bloc et des en-têtes de volet par `zoom::scaled`.
  - `nyris-runtime/src/review.rs` : `pub fn format_conflict(path: &str, blocks: &[(u32, u32, &str)]) -> String`
    (`File: <chemin>`, puis par bloc `Lines: a-b` et le texte du bloc avec ses marqueurs, blocs séparés par une ligne
    vide).
  - `source_control/list.rs` : Entrée sur un conflit ouvre la vue ; `banners.rs` : « Ouvrir » ouvre la vue (Alt-Entrée
    et le menu gardent « Ouvrir dans l'éditeur du système ») ; « Marquer résolu » et « Garder l'actuel / l'entrant » de
    J5a restent sur les lignes. Test J5a réécrit : le test du repli « Ouvrir » → `open_opens_conflict_view`.
- [ ] **Step 1 : tests rouges** :
  - `conflict/model.rs` : `apply_take_cases` (texte diff3 à deux conflits : chacune des quatre parties sur le second ;
    CRLF gardé ; `Base` sans base → `None`) ; `anchor_line_finds_part`.
  - `review.rs` : `format_conflict_cases`.
  - `conflict/mod.rs` (faux démon) : `conflict_view_restored` (libellés, trois volets) ; `hunk_buttons_splice_parts` ;
    **`save_then_save_again`** (deux ⌘S : la seconde porte l'empreinte rendue par la première) ;
    `mark_resolved_markers_dialog_then_force` ; `stale_dialog_reload` ; `ud_keep_or_delete` ; `binary_take` ;
    `single_pane_over_budget` ; `send_conflict_to_terminal` ; `conflict_panes_scale_with_zoom` (`set_ui_zoom(2.0, cx)`
    : en-têtes de volet peints au double).
  - `view_slot.rs` : `conflict_titled_from_leaf` (`view_title("conflict", {"path":"src/app.rs"})` → « Conflit :
    app.rs »).
  - `source_control/banners.rs` : `open_opens_conflict_view` ; `enter_on_conflict_opens_view` (`list.rs`).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « conflits : vue à 3 volets, Actuel / Entrant / Base ».

### Task 11 : raccourcis, commandes « Git », menus

**Files :** Modify `crates/nyris-app/src/{keymap/defaults.rs,commands.rs,shell.rs,menus.rs,diff/mod.rs,conflict/mod.rs}`,
`docs/superpowers/specs/2026-12-18-j1-design.md` (table §5.5) ; Test : `#[cfg(test)]` de `keymap/defaults.rs`,
`commands.rs`, `menus.rs`, `shell.rs`.

**Interfaces :**
- Produces :
  - Liaisons J5b (frappes exactes ; `OpenEntry` / `enter` de J5a garde sa ligne, son sens change en tâche 5). Chaque
    liaison a une ligne dans `default_bindings` **et** une dans `SPEC` (report C17 : `defaults_cover_spec_table` les
    compare) ; la ligne `cmd-shift-g` → `TerminalFindPrevious` de `TerminalSearch` est gardée :

    | Action | macOS | Linux, Windows | Contexte |
    |---|---|---|---|
    | `DiffNextHunk` | `f7` | `f7` | `Diff`, `Conflict` |
    | `DiffPrevHunk` | `shift-f7` | `shift-f7` | `Diff`, `Conflict` |
    | `DiffAddNote` | `cmd-shift-a` | `ctrl-shift-a` | `Diff` |
    | `DiffToggleWrap` | `alt-z` | `alt-z` | `Diff` |
    | `DiffFind` | `cmd-f` | `ctrl-f` | `Diff` |
    | `ConflictSave` | `cmd-s` | `ctrl-s` | `Conflict` |

    `ctrl-shift-a` reste « Tout sélectionner » dans `Terminal` ; `cmd-f` de `Terminal` (`TerminalFind`) garde son sens.
  - Exception Ctrl+lettre (spec §5.19, reports C5 et C13) : J5b écrit la liste blanche **entière** de J5, pour que
    J5c n'ait rien à y changer : `ctrl-z` dans `SourceControl` et `Graph` ; `ctrl-f` dans `Diff` et `Graph` ;
    **`ctrl-s` dans `Conflict`** (décision 8).
  - `commands.rs`, catégorie « Git » **+11 → 28** : `OpenWorkspaceChanges` « Ouvrir les modifications de l'espace »,
    `OpenBranchChanges` « Ouvrir les modifications de la branche », `OpenStagedChanges` « Ouvrir les modifications
    indexées », `OpenChangesInTabs` « Ouvrir les modifications en onglets », `SendNotesToTerminal` « Envoyer les notes
    au terminal », `DiffNextHunk` « Bloc suivant », `DiffPrevHunk` « Bloc précédent », `DiffAddNote` « Noter la
    ligne », `DiffToggleWrap` « Diff : retour à la ligne », `DiffToggleSplit` « Diff : côte à côte »,
    `DiffIgnoreWhitespace` « Diff : ignorer les espaces ». `DiffFind` et `ConflictSave` hors palette et hors registre,
    comme les actions de liste de J5a : déclarées par `actions!(diff, [DiffFind])` (`diff/mod.rs`) et
    `actions!(conflict, [ConflictSave])` (`conflict/mod.rs`), jamais dans l'espace `nyris`
    (`every_command_has_label_and_category` exige que toute action `nyris::*` enregistrée soit dans `commands()`) ;
    leurs lignes `SPEC` restent.
  - `menus.rs` : le menu « Git » de J5a (**macOS seulement**, `cfg!(target_os = "macos")`) gagne « Ouvrir les
    modifications de l'espace » et « Ouvrir les modifications en onglets », après « Valider » ; hors macOS, aucun menu
    « Git », les deux commandes restent dans la palette. `menu_tree_matches_spec` (`menus.rs:373`) est mis à jour au
    même commit. Le ⋯ du diff (menu contextuel, hors de l'arbre figé) liste retour à la ligne (avec son raccourci, ou
    sans si `alt-z` ne correspond pas sur AZERTY), côte à côte, ignorer les espaces, afficher tout le fichier, copier
    la commande git diff.
  - Table J1 §5.5 complétée.
- [ ] **Step 1 : tests rouges** :
  - `keymap/defaults.rs` : `defaults_cover_spec_table` (lignes ci-dessus) ; `no_default_chord_shadows_a_single_key` ;
    `no_j5_ctrl_letter_global_or_terminal` (test de J5a élargi à la liste blanche complète : `ctrl-f` seulement dans
    `Graph`, `Diff` ; `ctrl-s` seulement dans `Conflict` ; `ctrl-z` seulement dans `SourceControl`, `Graph`) ;
    `alt_z_azerty_recorded` (frappe Option-Z enregistrée d'un
    Mac AZERTY rejouée → `DiffToggleWrap` ; si elle ne correspond pas, le test fige l'absence et la ligne `SPEC` le
    dit).
  - `commands.rs` : décompte « Git » == 28 (17 de J5a + 11 ; si J5c fusionne avant, le second à fusionner asserte
    30, report C11 ; aucun autre décompte asserté, « Fenêtres » compris) ; `every_command_has_label_and_category` vert
    avec `diff::DiffFind` et `conflict::ConflictSave` hors registre ; `shell.rs` `every_command_is_wired` couvre les 11.
  - `menus.rs` : `menu_tree_matches_spec` mis à jour (menu « Git » avec ses deux entrées de plus sous macOS ; absent
    ailleurs).
  - `shell.rs` (faux démon) : `f7_in_diff_and_conflict` ; `ctrl_shift_a_still_selects_in_terminal` (Linux).
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes.
- [ ] **Step 5 :** commit « diff et conflits : raccourcis, commandes, menus ».

### Task 12 : thèmes, accessibilité, bancs, bout en bout, notices

**Files :** Modify `crates/nyris-ui/src/tokens.rs`, `crates/nyris-app/src/{diff/mod.rs,conflict/mod.rs}`,
`crates/nyris-daemon/tests/git.rs`, `docs/features.md`, `THIRD_PARTY_NOTICES.md` ; Test : `#[cfg(test)]` de
`tokens.rs`, `diff/mod.rs`, `conflict/mod.rs`, `tests/git.rs`.

**Interfaces :**
- Produces :
  - `tokens.rs` (thèmes clair et sombre) : `diff.added.bg`, `diff.removed.bg`, `diff.added.word`, `diff.removed.word`,
    `diff.gutter`, `diff.hunk.header`, `conflict.current`, `conflict.incoming`, `conflict.base`. Le kit peint le diff
    depuis `theme.success` / `theme.danger` (opacités 0,12 et 0,3) et `theme.muted` (0,35) sans réglage par vue
    (décision 10) : les jetons de diff **sont** ces couleurs composées sur le fond, et Nyris choisit `success` /
    `danger` de ses thèmes pour qu'elles tiennent les contrastes ; les jetons de conflit servent aux marqueurs de
    `ConflictTab`. Taille : le diff suit `theme.mono_font_size` (police et taille du terminal) ; `diff.font_size` à
    part est reporté (décision 10).
  - Accessibilité : chaque fichier du diff est une région nommée « src/app.rs, 12 ajouts, 3 suppressions » ; les
    lignes sont lues avec leur signe ; les notes sont des annotations nommées (« Note ligne 40 : <début du corps> ») ;
    les trois volets du conflit sont des régions nommées (« Actuel : HEAD, main ») ; les boutons de bloc ont des
    libellés complets (« Garder l'entrant pour le conflit 2 »).
  - Bancs (`#[ignore]`, chiffres au rapport) : diff de 120 000 lignes, première image (analyse, `DiffState`, premier
    rendu) sans puis avec coloration, cible ≤ 300 ms ; diff combiné de 300 fichiers, première image ≤ 200 ms (6 chargés).
  - Bout en bout (démon réel, vrai git) : `diff_then_stage_hunk_then_commit` (ouvrir le diff, indexer un bloc,
    valider) ; `conflicted_merge_resolved_in_view` (fusion en conflit, `GitConflictGet`, résultat écrit par
    `GitConflictResolve`, Continuer de J5a) ; `notes_survive_daemon_restart`.
  - `features.md` : l. 203 (conflits à 3 volets), 210 (Diff ; aperçu HTML J12, détection fine d'encodage J9), 211
    (annoter le diff), 212 (livraison des notes, cible « agent » J6), 215 (conflits), 223 (ouvrir en onglets ; CLI J8)
    cochées ; l. 208 (Modifications) passe de `[~]` à `[x]` ; l. 173 : sorte d'onglet diff.
  - `THIRD_PARTY_NOTICES.md` : Orca (format des notes, plafonds de rendu, 10 Mio, chargement à la demande, visionneuse
    d'images) ; crates `tree-sitter*` (MIT) tirées par les features.
- [ ] **Step 1 : tests rouges** : `tokens.rs` : `diff_conflict_contrast` (texte du thème sur `diff.added.bg` et
  `diff.removed.bg` ≥ 4,5:1, sur `*.word` ≥ 4,5:1 ; `diff.gutter`, `diff.hunk.header`, `conflict.*` ≥ 3:1 contre le
  fond ; deux thèmes) ; `diff/mod.rs` : `file_regions_named`, `f7_announces` ; `conflict/mod.rs` : `panes_named` ;
  `tests/git.rs` : les trois bouts en bout.
- [ ] **Step 2 :** rouge ; **Step 3 :** implémenter ; **Step 4 :** verts, portes, bancs lancés une fois (chiffres au
  rapport).
- [ ] **Step 5 :** commit « diff et conflits : thèmes, accessibilité, bancs, notices ».

---

## Merge notes

- **Base** : `main` après la fusion de J4c et de J5a (plan J5a amendé, `docs-j5a-derive`, `6a9fc15`). Relire avant de
  toucher : `scm/{mod.rs,stage.rs,catfile.rs,status.rs,config.rs,journal.rs}`, `server.rs` (`WriteGate::closing`),
  `projects/mutate.rs` (`forget_rows`), `source_control/{list.rs,banners.rs,mod.rs}`, `daemon_link.rs` (union de
  `GitWatch` sur `Link::shells()`, `old_daemon_toast`), `view_slot.rs`, `tab_area.rs`, `tab_title.rs`, `space_doc.rs`
  (J4b, J4c), `menus.rs` (`menu_tree_matches_spec` avec les entrées de J4c et de J5a), `terminal/view.rs`.
- **J5b ∥ J5c** : tous deux ajoutent des blocs à `git.proto`, des bras à `daemon.proto` et `server.rs`, des méthodes à
  `client.rs`, des lignes `SPEC` à `keymap/defaults.rs`, des commandes « Git » à `commands.rs`, une sorte à
  `view_slot.rs`. Numéros disjoints (table en tête). **Le second à fusionner garde les lignes des deux et additionne les
  comptes** : « Git » = 17 (J5a) + 11 (J5b) + 2 (J5c) = **30** (report C11). La fabrique de `view_slot.rs`, `Leaves` à 6
  et `TitleInput.view_title` sont à J5b (report C2) : si J5c fusionne d'abord avec un `match` provisoire, J5b le
  remplace par la forme de la tâche 5 et y range le bras `"graph"` ; la table `WATCHED_VIEWS` de `daemon_link.rs`
  garde `"graph"` (report C3).
- **J5c réutilise** `DiffSource` (`COMMIT`, avec le `workspace_id` d'un espace de l'emplacement) et l'onglet
  `DiffTab` (`open_diff`) pour son « diff intégré » s'il fusionne après J5b ; sinon il complète à la fusion (spec §7).
- **`HunkRef`, `GitStage.hunk`, `GitDiscard.hunk`** viennent du contrat de J5a ; J5b n'ajoute aucun champ à un message
  J5a.
- **J5d** : `DIFF_SOURCE_REVIEW` rend `unsupported` en J5b ; `source: "forge"` des notes et l'en-tête « Contenu non
  fiable » arrivent avec lui (`review.rs` gagnera `wrap_untrusted`).

## Reports : où ils vont

| Report (source) | Sort |
|---|---|
| Source `review` du diff, notes `source: "forge"`, en-tête « Contenu non fiable », aperçu d'envoi d'une PR de fork | J5d |
| Cible « agent » de l'envoi (catalogue, suivi de livraison) ; invites d'Orca pour résoudre un conflit | J6 |
| CLI `nyris file open-changed`, réponses d'agent aux notes | J8 |
| Détection fine d'encodage, choix manuel, texte UTF-16/32, langues tree-sitter de plus | J9 (Amendement (J9) : texte UTF-16 du diff → J9a tâche 4 ; UTF-32 reste binaire ; choix d'encodage → J9b tâche 8 ; langues → J9b tâche 4) |
| Aperçu HTML | J12 |
| `diff.font_size` séparé de la police du terminal (le kit lit un seul `mono_font_size`) | à placer avec le thème de J9 |
| Boutons de bloc au survol de l'en-tête (le kit n'expose pas le rendu des en-têtes de bloc) | à placer si le kit l'expose |

## Décisions du planificateur

1. **12 tâches au lieu de 10** : contrat seul en tâche 1 (comme J5a) ; analyses pures et requêtes de lecture réunies
   (tâche 2 : leurs fonctions `pub(crate)` n'ont pas d'autre appelant, C6) ; conflits coupés en démon (4) et app (10) ;
   raccourcis et commandes (11) séparés du bout en bout (12), comme J5a.
2. **Bloc désigné par `HunkRef`** (posé au contrat de J5a, champ 3 de `GitStage` et `GitDiscard`) : le démon construit
   le patch depuis le diff qu'il relit lui-même (spec §5.6), l'app n'envoie qu'une référence (blobs, en-tête). Le
   contrôle `stale_diff` compare les blobs `--full-index` **et** l'en-tête.
3. **Chaque champ J5b porte `workspace_id`** (dans `DiffSource` ou à la racine) : la table de la spec l'omet pour
   `ReviewNoteList`, `GitConflictGet`, `GitConflictResolve`.
4. **Notes : `GitChanged{kinds:["notes"]}`** plutôt qu'un événement neuf (J5b n'en a pas) ; `ReviewNoteSet` porte
   `ids` + `state` pour « Tout envoyer » / « Tout résoudre » en une requête et rend la liste de l'espace.
5. **`GitConflictResolve` rend `Conflict { read_hash }`** (nouvelle empreinte), pour que deux ⌘S de suite passent ; il
   porte aussi `allow_markers` (« Marquer quand même »), `delete` (« Le supprimer ») et `content` optionnel (absent :
   « Garder le fichier ») ; `take` reprend le chemin de J5a.
6. **Cibles de l'envoi = terminaux de l'espace dans les onglets de la fenêtre** : seul `TerminalView.model.modes`
   connaît le mode 2004 (ni le démon ni le pty-host ne l'exposent à part l'instantané d'attache) ; un onglet stationné
   est réveillé avant l'envoi. Sans cible, le texte est copié.
7. **Le bouton « Base » vient toujours de `base_lines()`** (report C12), que le kit ait ou non
   `DiffConflictResolution::Base` : `resolved_text` exige que tous les conflits soient résolus, donc le résultat est un
   `Input` éditable, et chaque bouton de bloc relit le texte par `parse_conflicts` puis remplace les lignes par celles
   de `current_lines()`, `base_lines()` ou `incoming_lines()` (publics). Personne n'a à relire la source du kit.
8. **`ctrl-s` lié dans `Conflict`** hors macOS (la spec dit « Ctrl-S ailleurs » sans l'ajouter à l'exception
   Ctrl+lettre) : ce contexte ne contient jamais de terminal, comme `Diff` et `Graph`.
9. **Non suivis montrés dans les sources `unstaged`, `head` et `branch`** (toutes contre le worktree) (patch d'ajout construit par le démon, pas `diff
   --no-index`) ; **fichier UTF-16/32 = binaire avec son encodage** (git le voit binaire ; le texte arrive en J9 —
   Amendement (J9) : J9a tâche 4 décode les deux blobs UTF-16 et construit le patch, `scm/diff.rs` et `diff/mod.rs`) ;
   **chemin en conflit → `conflicts`** dans `GitDiffFile` (l'app ouvre la vue de conflit).
10. **Couleurs et taille du diff** : le kit lit `theme.success` / `danger` / `muted` et `mono_font_size` globaux, sans
    réglage par vue ; les jetons de diff sont donc ces couleurs composées, vérifiées en contraste, et `diff.font_size`
    est reporté.
11. **Blocs : table de Nyris** (`DiffPatch.hunks` du démon), parce que `DiffFile::hunks()` est `pub(crate)` dans le
    kit ; F7 passe par `scroll_to_line`, pas `next_change` (qui va de changement en changement). Boutons sur la barre
    du bloc courant, marqueur de gouttière « ± » par bloc.
12. **`set_files` remet la vue à zéro** (défilement, sélection, replis dépliés, annotations) : le diff combiné et la
    relecture vivante gardent le défilement et la sélection, et attendent la fin d'une saisie de note ou d'un geste de
    sélection ; au plus un `set_files` par image, 3 requêtes en vol.
13. **⌘F du diff cherche dans les fichiers chargés seulement**, et le dit.
14. **Relevé de configuration à chaque lecture** (pas de cache entre `GitDiffList` et ses fichiers) : un
    `includeIf "onbranch:"` peut changer entre deux, et le relevé coûte quelques ms.
15. **Un démon J5a face à une app J5b** répond `unknown_method` (même capacité `git.v1`) : l'app passe le texte de
    `error_text` de J5a à `daemon_link::old_daemon_toast(text, cx)`, un seul toast `OldDaemon` avec « Redémarrer le
    démon » ; aucun texte ni toast de plus.
16. **Aucune note n'est « envoyée » par « Copier »** ; seul un envoi réussi au terminal change l'état.
17. **Un onglet de diff identique (espace, source, chemin) est réactivé** au lieu d'en ouvrir un second.
18. **Pas d'action de bloc avec « Afficher tout le fichier »** (comme avec `-w`) : le démon relit le diff en `-U3`, et
    l'en-tête d'un bloc élargi ne correspondrait jamais (`stale_diff` à coup sûr).
19. **`write_lock` pris à un seul endroit** : les entrées de J5a (`stage`, `discard`) prennent le verrou puis
    délèguent à des fonctions `*_locked(guard, …)`, que `resolve` et `apply_hunk` appellent aussi.
20. **Fabrique de vues** (amendement, report C2) : les entités de vue naissent dans `TabArea::sync`, qui a `Window` et
    `Context<TabArea>` (un `Input` du kit en a besoin), pas dans `render_node`, qui n'a pas de `Window` ; le rendu ne
    fait que lire `leaf_views` (6ᵉ élément de `Leaves`). Une entité vit tant que sa feuille est dans le document,
    onglet caché compris.
21. **Titre d'onglet tiré de la feuille** (amendement) : `SpaceDoc::tab_titles` ne voit pas les entités de `TabArea` ;
    `view_title(kind, extra)` lit donc la seule feuille, et le diff combiné y écrit `files` (une écriture quand le
    nombre change) pour « Δ Modifications (12 fichiers) ».
22. **Arrêt** (décision du propriétaire) : `GitConflictResolve` reste dans `mutates()` (écriture locale courte) et
    attend le `write_lock` en `select!` contre `WriteGate::closing()` ; test
    `shutdown_during_conflict_resolve_returns_within_budget`.
23. **Notes oubliées avec l'espace par `mutate::forget_rows`** (amendement) : un seul point d'accroche pour les cinq
    chemins qui retirent une ligne d'espace, le même que l'espace disque de J5e.

## Vérification manuelle : non vérifiée, à faire par le propriétaire

À ajouter à la note du coffre « Nyris - J5 vérifications manuelles (à faire) ». Mac AZERTY, `NYRIS_HOME` temporaire.

- Entrée sur un fichier de Modifications : diff coloré, mots changés, replis ; « Côte à côte », ⌥Z (Option-Z AZERTY),
  « Ignorer les espaces » ; indexer, retirer, abandonner un bloc puis ⌘Z.
- Diff combiné d'un travail d'agent (≥ 100 fichiers) : ouverture rapide, défilement fluide, F7 / Maj-F7 (Fn-F7 sur
  MacBook), ⌘F.
- Un fichier windows-1252 et une image png modifiés.
- ⌘⇧A sur trois lignes, « + » de la gouttière, « Tout envoyer » à `claude` dans un terminal : collage relu, rien validé ;
  puis vers un `cat` sans mode 2004 : refus et texte copié.
- Tirer qui conflictue (rebase) : vue à 3 volets, libellés « Actuel (base du rebase · origin/main) » / « Entrant
  (votre commit …) », Base, ⌘S puis modification dans l'éditeur du système et « Marquer résolu » → dialogue
  « Le fichier a changé ».
- VoiceOver sur le diff (régions, F7 annoncé) et sur la vue de conflit ; thèmes clair et sombre.
