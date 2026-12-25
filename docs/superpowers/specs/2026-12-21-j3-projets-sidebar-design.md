# J3 — Projets et barre de gauche : conception

Date : 2026-12-21. Spec parente : `2026-12-17-nyris-architecture-design.md` (§5–8, §19 bis). Specs voisines :
`2026-12-18-j1-design.md` (§5.4 coquille, §5.5 raccourcis), `2026-12-18-j2-terminal-design.md` (§5.7 point 6,
dispositions). Relevés : `.superpowers/research/nyris-state-and-orca-data.md` (Nyris aujourd'hui, données d'Orca sur
la machine du propriétaire), `orca-projects-core.md` (projets, worktrees, git, `orca.yaml`, scripts),
`orca-sidebar-ui.md` (barre de gauche, cartes, organisation). Orca lu au commit `aa011193` (MIT).

**Mode de décision.** Le propriétaire a demandé que J3 se fasse en autonomie, en tranchant depuis ses habitudes
(Orca tous les jours, une vingtaine de dépôts déclarés, un worktree git par tâche) et en choisissant entre Orca et
T3Code. Les choix sont des décisions de Claude, marquées « décision » et relevées au §9 avec leur coût en cas
d'erreur. Le dépôt est public : aucune donnée du propriétaire (nom de dépôt, chemin, hôte) n'apparaît ici, seulement
des comptes et des formes.

## 1. Intention

- **Retrouver ses projets tels qu'il les a laissés dans Orca** : au premier lancement, Nyris importe les dépôts,
  groupes, worktrees, couleurs, ordres et statuts déclarés dans Orca, sans jamais écrire dans les fichiers d'Orca, qui
  continue de marcher à côté.
- **Un worktree par tâche, au clavier** : créer un espace (worktree git) depuis la barre de gauche, en arrière-plan,
  avec le script de setup du dépôt ; passer d'un espace à l'autre retrouve ses terminaux ; supprimer un espace ne
  perd ni travail non commité ni branche non fusionnée.
- **Le démon reste la vérité** (architecture §5) : projets, métadonnées des worktrees, confiances et dispositions
  vivent dans sa base ; git reste la vérité sur l'existence des worktrees, comme chez Orca. L'app, le CLI et demain le
  mobile (J11) montrent la même liste.
- **J1 tenu** : l'espace de travail « vrai dossier » (git et non-git mêlés, terminal à la racine) choisi par le
  propriétaire devient un groupe adossé à un dossier (§5.1).

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs.** À la fin de J3 :
1. « Importer depuis Orca » montre un aperçu (projets, groupes, worktrees, dossiers absents) puis importe ; relancer
   l'import ne crée aucun doublon ;
2. la barre de gauche liste groupes, projets et espaces (worktrees, checkout principal, dossiers), cartes v2 ou
   compactes, entièrement au clavier (F6, flèches, Entrée), lisible par VoiceOver ;
3. activer un espace affiche sa propre disposition de terminaux ; quitter, relancer le démon ou redémarrer la
   machine rouvre le dernier espace actif avec ses terminaux ;
4. ajouter un projet par chemin (git ou dossier), créer un dépôt neuf, cloner une URL ;
5. créer un worktree en arrière-plan (nom généré, base, branche, parent, note), avec copie des fichiers ignorés
   déclarés, script de setup sous confiance SHA-256 ; le supprimer avec script d'archive, branche gardée sauf fusion
   prouvée ;
6. `nyris.yaml`, à défaut `orca.yaml`, lu tel quel : les dépôts du propriétaire marchent sans changement ;
7. groupes imbriqués, glisser-déposer et Alt-↑/↓, tri, filtres, projets masqués, statuts, épinglés, non-lus, veille,
   lignée parent / enfants, visibilité des worktrees externes, icônes et couleurs, commandes rapides par projet ;
8. tout le reste de la liste J3 de `docs/features.md`, ou déplacé avec sa raison (§8).

**Non-objectifs** : onglets et palette de saut Cmd-J (J4), PR et issues (J5), agents (J6), hôtes distants (J11),
fenêtre de réglages (J14).

**Anti-objectifs** :
- une écriture, un verrou ou une migration dans les fichiers d'Orca ;
- un script de dépôt exécuté sans que son contenu exact ait été approuvé ;
- un worktree supprimé avec des changements non commités sans confirmation, une branche non fusionnée supprimée sans
  demande ;
- un terminal tué parce qu'un worktree a disparu hors de Nyris (rien ne meurt, J2) ;
- un client J2 qui casse face à un démon J3 ;
- une barre qu'on ne peut pas piloter sans souris ;
- du code GPL lu ou repris (crates `terminal`, `terminal_view`, `settings` de Zed, Kitty, Ghostty).

## 3. Contraintes

- **Git par sa CLI** (décision du contrôleur, écart assumé avec l'architecture §8 qui prévoyait `gix` pour les
  lectures) : sous-processus `git`, pas de libgit2 ni de `gix` en J3. Raisons : aucune dépendance lourde, même
  comportement qu'Orca, git doit déjà être installé (architecture §3). `gix` reste possible en J5 pour le graphe.
- **Protocole additif** : nouvelles capacités ; premiers numéros libres `Request` 21, `Response` 13, `Event` 9,
  `TerminalCreate` 7, `TerminalInfo` 9. Migrations à partir de `0006`, jamais modifiées une fois publiées.
- **Dépendances** : `sha2` (déjà tiré par `nyris-runtime`), `notify` (déjà dans l'app, ajouté au démon), `ignore`
  (déjà au `Cargo.lock`) ; une seule nouvelle : un analyseur YAML permissif (§5.8).
- **Import d'Orca** : SQLite n'ouvre jamais les fichiers d'Orca. Même en `mode=ro`, une connexion écrit dans le
  `-shm` et le crée s'il manque. Nyris copie donc `profile-state.db` et `profile-state.db-wal` dans un dossier
  temporaire à lui, sans le `-shm`, et lit cette copie en une transaction ; Orca peut tourner pendant ce temps. Si
  la taille d'un des deux fichiers change pendant la copie, ou si `PRAGMA quick_check` échoue, Nyris recopie, trois
  fois au plus, puis renonce avec un message. Rien n'est jamais écrit ni créé dans le dossier d'Orca.
- **Licences** : la logique reprise d'Orca est créditée dans `THIRD_PARTY_NOTICES.md` selon ses conventions (fichier
  repris : la liste des créatures marines ; valeurs et règles seulement : doublons de projet, nommage, base par défaut,
  confiance, `orca.yaml`, `.worktreeinclude`, ordre de la barre, goldens du planificateur).
- macOS AZERTY chez le propriétaire ; CI sur les 3 OS, git présent sur chaque runner.

## 4. Approches considérées

| | Liste des worktrees | Pour | Contre |
|---|---|---|---|
| **A. Git source de vérité, métadonnées jointes par chemin dans le démon** (décision, comme Orca) | `git worktree list --porcelain` à chaque relecture | jamais faux après un `git worktree add` dans un terminal ; même modèle qu'Orca, import direct | une relecture par dépôt ; un espace peut disparaître sous nos pieds |
| B. Table des worktrees dans SQLite | base seule | lecture instantanée | dérive dès qu'un humain ou un agent touche git ; il faut réconcilier quand même |
| C. L'app lit git elle-même | app | aucun protocole | contredit le démon propriétaire de l'état ; le mobile ne verrait rien |

A est retenue (règle du contrôleur) : elle seule reste juste quand Claude Code crée un worktree dans un terminal.

Disposition par espace : une disposition nommée `ws:<id>` par espace (décision), qui prolonge J2c2, plutôt qu'un
arbre unique enraciné par espace, qui changerait le format figé par la CLI en J2a.

## 5. Conception

### 5.1 Vocabulaire et modèle (décision)

- **Projet** : un dépôt git ou un dossier simple déclaré dans Nyris, avec nom, couleur, icône, réglages de scripts
  (Orca : `Repo` et `Project`, en un pour un chez le propriétaire : 20 projets, chacun sur un seul dépôt).
- **Emplacement** : où vit un projet sur une machine (`host_id`, chemin, `setup_state`, `setup_method` ; Orca :
  `ProjectHostSetup`). Toujours `local` en J3, une ligne par projet ; J11 ajoute des lignes, pas de colonnes.
- **Groupe** : dossier de projets dans la barre, imbricable sur 6 niveaux. Un groupe **adossé à un dossier**
  (`path`) est le « vrai dossier » de J1 : ses projets sont les dépôts trouvés dedans, et un espace dossier à sa
  racine donne le terminal à la racine (Orca : `ProjectGroup.parentPath` + `FolderWorkspace`).
- **Espace** : ce qu'on ouvre dans la zone principale, avec sa disposition de terminaux : un worktree git (le
  checkout principal compris) ou un dossier (racine d'un groupe adossé, projet dossier). Un espace a un identifiant
  UUIDv7 stable, créé à sa première découverte et retrouvé par son chemin.

### 5.2 Données du démon

Migration `0006_projects.sql` (J3a), tables normalisées plutôt que les documents JSON d'Orca :

| Table | Colonnes principales |
|---|---|
| `project_groups` | `id`, `name`, `parent_group_id`, `path?`, `created_from` (`manual`, `folder-scan`, `orca`), `rank`, `collapsed`, `color?`, `hook_settings_json?` |
| `projects` | `id`, `name`, `kind` (`git`, `folder`), `badge_color`, `icon_json?`, `group_id?`, `group_rank?`, `hidden_at?`, `external_visibility` (`show`, `hide`), `agent_trust?`, `orca_repo_id?`, `orca_project_id?`, `created_at`, `updated_at` |
| `checkouts` | `id`, `project_id`, `host_id`, `path`, `setup_state`, `setup_method`, `base_ref?`, `worktree_root?`, `git_username?`, `hook_settings_json`, `shown_external_paths_json` |
| `workspaces` | `id`, `checkout_id?` ou `group_id?`, `path`, `kind` (`main`, `worktree`, `folder`), `instance_id`, `origin` (`nyris`, `orca`, `external`), `display_name?`, `display_name_pinned`, `comment`, `pinned`, `unread`, `status?`, `manual_order?`, `last_activity_at`, `created_at`, `base_ref?`, `preserve_branch`, `parent_id?`, `parent_instance_id?`, `links_json`, `gone_at?`, `extra_json` |
| `terminals` | `+ workspace_id?` |

- `extra_json` garde, opaques, les champs d'Orca que J3 n'interprète pas (éléments liés, provenance, renommage par
  l'agent) pour que J5, J6 et J10 les reprennent sans réimport.
- Migrations suivantes : `0007` (J3c) `hook_trust(checkout_id, file, kind, hash, approved_at)` (20 empreintes par
  sorte au plus, plus `always_trusted_at` sur `checkouts`) et `retired_names(checkout_id, names_json,
  exhausted_tiers)`.
- Pas de secret en base (§7 de l'architecture) ; les variables d'environnement de projet sont déplacées (§8).

### 5.3 Git et découverte des worktrees

- **Appels** : un seul module lance git, avec `GIT_TERMINAL_PROMPT=0`, `GIT_OPTIONAL_LOCKS=0` pour les lectures,
  `--` avant tout chemin ou URL venu de l'utilisateur, délai de 15 s (clone et fetch : pas de délai, annulables),
  écritures sérialisées par emplacement (Orca : `promptGuardGitEnv`, `worktreeCreateGit.run`). L'erreur « dubious
  ownership » de git est rendue telle quelle.
- **Relecture d'un emplacement** : `git worktree list --porcelain -z`, jointure avec `workspaces` sur le chemin
  normalisé (casse et séparateurs selon l'OS, plus `realpath` ; Orca : `normalizeRuntimePathForComparison`). Un
  worktree sans ligne en reçoit une (`origin = external`, nouvel `instance_id`). Un worktree que git ne liste plus
  reçoit `gone_at` : sa carte s'affiche grisée « Dossier introuvable » avec « Oublier », qui ferme ses terminaux
  après confirmation (décision : rien ne meurt sans demande). Un chemin réutilisé par un nouveau worktree reçoit un
  nouvel identifiant et un nouvel `instance_id`, donc ni la disposition ni les enfants de l'ancien.
- **Classement** (Orca : `worktree/visibility/ownership.ts`) : créé par Nyris ou importé d'Orca → toujours visible ;
  checkout principal → visible ; `.claude/worktrees` et `.gsd-workspaces` → toujours masqués (brouillons d'agents) ;
  le reste est externe, visible selon `projects.external_visibility` et `checkouts.shown_external_paths_json`.
- **Quand relire** : au démarrage, à la demande (`ProjectRefresh`), et sur changement de `<git-common-dir>/worktrees/`
  ou d'un `HEAD` de worktree, surveillés par `notify` avec 300 ms d'anti-rebond. Branche, HEAD, état détaché viennent
  de la relecture, jamais de la base.
- **Vivacité** : le démon sait quels terminaux vivent dans chaque espace ; un espace sans terminal vivant est « en
  veille » (Orca : `worktree-activity-state.ts`, sans navigateur ni agent en J3).

### 5.4 Protocole et compatibilité

- Fichier `proto/nyris/v1/project.proto`, importé par `daemon.proto`. Capacités : `project.v1` (projets, groupes,
  espaces, opérations) et `layout.workspace.v1` (dispositions `ws:`, annoncée aussi par le client). Le booléen
  `named` du serveur devient un petit ensemble de capacités par connexion.
- **Lecture** : `ProjectList` rend un instantané complet (groupes, projets, emplacements, espaces avec faits git,
  vivacité, opérations en cours, espace actif). L'événement `ProjectsChanged { revision }` invite à relire (décision :
  pas de diffs, une vingtaine de projets tiennent en quelques Kio).
- **Mutations** (noms indicatifs, laissés au constructeur) : `ProjectAdd { path, kind? }`, `ProjectCreate { parent,
  name, kind }`, `ProjectRemove`, `ProjectUpdate`, `GroupUpdate`, `GroupRemove`, `WorkspaceUpdate` (champs optionnels :
  nom, épingle, non-lu, note, statut, ordre, parent, liens), `WorkspaceActivate`, `ProjectRefresh`, `ImportOrca {
  dry_run, options }`, `ScanFolder`.
- **Opérations longues** (créer, supprimer, cloner, setup) : la requête rend `OperationStarted { op_id }` ; suivent
  `OperationProgress { op_id, phase, percent?, message }` puis `OperationDone { op_id, result | error }`. Les
  opérations en cours figurent dans l'instantané : un client qui se reconnecte voit encore la ligne en attente.
  Annulation par `OperationCancel { op_id }`.
- **Erreurs** : codes stables (`not_a_git_repository`, `setup_decision_required`, `target_not_empty`,
  `branch_exists`, `dirty_worktree`, `archive_hook_failed`, …) plus un message anglais ; l'app traduit en français.
- Un client sans `project.v1` (J2) ne voit rien de nouveau ; un client J3 face à un démon J2 cache la barre de projets
  et l'annonce par un toast, comme le flottant de J2c2.

### 5.5 Dispositions par espace

- **Nom** : `ws:<workspace_id>`, accepté par le démon seulement si l'espace existe (sinon `unknown_workspace`) ;
  `LayoutChanged` d'un `ws:` ou d'`ui.sidebar` (§5.9) n'est pas poussé aux clients sans `layout.workspace.v1`. Le format de l'arbre ne change
  pas et reste ouvert : J4 y ajoutera les onglets.
- **Rattachement** : `TerminalCreate.workspace_id` (champ 7), `TerminalInfo.workspace_id` (champ 9), colonne
  `terminals.workspace_id`. Un terminal d'espace est créé `background` : `reconcile` n'adopte jamais un terminal
  `background` dans `main`, donc une app J2 ne les voit pas surgir (précédent du flottant). La règle d'adoption
  devient : `main` garde les terminaux non `background` sans espace ; `ws:<id>` adopte ceux dont `workspace_id = id`.
- **`main` après la mise à jour** (décision) : il devient l'espace « Hors projet », en tête de la barre seulement
  quand il garde des terminaux ; rien n'est déplacé ni tué. Le flottant reste global.
- **Espace actif** : `WorkspaceActivate { id }` mémorise le dernier espace actif dans le démon (`meta`), remet le
  non-lu à zéro et date l'activité. L'app s'ouvre dessus (§19 bis) ; sans espace actif, sur `main`.
- **Nouveau terminal** : dossier du panneau actif, sinon celui de l'espace (au lieu de `$HOME`). Un espace sans
  panneau ouvre un terminal dans son dossier à l'activation, comme le premier lancement de J2.
- **Non-lu** : un `TerminalBell` dans un espace qui n'est l'espace actif d'aucun client lève `unread` (décision : la
  sonnerie seule ; OSC 9 / 777 et l'attention des agents viennent en J6).
- **Activité** : `last_activity_at` est daté à l'activation, à la création et à la frappe (au plus toutes les 10 s,
  Orca : `sort-stamps.ts`), pas à la sortie, pour qu'un agent bavard ne remonte pas un espace oublié.

### 5.6 Ajouter, créer, cloner, importer

- **Ajouter par chemin** (Orca : `local-repo-registration.ts`) : un sous-dossier remonte au `--show-toplevel` ;
  quatre règles de doublon : même chemin, même racine, même `realpath`, chemin d'un worktree lié dont le checkout
  principal est déjà déclaré (on rend ce projet). `kind = folder` seulement sur demande explicite ; un dossier non git
  propose « Ajouter comme dossier ».
- **Créer un dépôt** (Orca : `repo-creation-handlers.ts`) : nom sans `/`, `\`, `.`, `..` ; dossier vide accepté,
  non vide refusé ; `git init` puis `git commit --allow-empty -m "Initial commit"` (un HEAD est nécessaire aux
  worktrees) ; en cas d'échec, on retire seulement ce qu'on a créé. Identité git absente → `git_identity_missing`.
- **Cloner** (Orca : `repo-clone-lifecycle.ts`) : nom tiré de l'URL (scp compris), cible libre ou suggestion
  `<nom>-2`…`<nom>-21`, `git clone --progress --`, progression parsée, annulable ; nettoyage du dossier seulement s'il
  a été créé par nous et n'a pas changé d'identité (inode). Un projet déjà déclaré au même chemin et de même `origin`
  est rendu sans cloner.
- **Retirer un projet** : ne touche jamais au disque ; ses espaces et dispositions sont oubliés après confirmation,
  ses terminaux fermés.
- **Importer depuis Orca** (Orca : `profile-state-storage-paths.ts`, `profile-state-document-parts-*.ts`) :
  1. `userData` (`~/Library/Application Support/orca`, `~/.config/orca`, `%APPDATA%\orca`), profil actif
     d'`orca-profile-index.json`, copie instantanée de `profile-state.db` + `-wal` (§3), tous les domaines en une transaction ; pour un
     domaine découpé (`worktreeMeta`…), les parties font foi si `legacy_revision` = révision du document,
     recomposées par `ordinal` et vérifiées par SHA-256 ; sinon le document. Avec le marqueur `.authority`, les
     `orca-data.json*` sont ignorés ;
  2. correspondances : `projectGroups` → groupes (imbrication, rang, repli) ; `repos` + `projects` → projets et
     emplacements (`badgeColor`, icône, rang, masquage, visibilité externe, `hookSettings`, `gitUsername`,
     `agentWorkspaceTrust`, identifiants d'Orca en provenance) ; `folderWorkspaces` → espaces dossier ;
     `worktreeMeta` (clé `<repoId>::<chemin>`, champs absents = valeurs par défaut) → `workspaces` (`instanceId`
     gardé) ; `worktreeLineageById` → parent ; `ui` → état de la barre (regroupement, tri, ordre des projets, groupes
     repliés, statuts) ; `ui.trustedOrcaHooks` → confiances (J3c) ;
  3. icônes : `data:` gardée (PNG, WebP, 400 Kio au plus) ; une URL `https:` est gardée dans `icon_json` mais
     affichée en lettres sur la couleur (aucun accès réseau en J3, §8) ;
  4. **aperçu** (`dry_run`) : à importer, déjà connus, absents du disque (8 sur 20 chez le propriétaire, décochés
     par défaut), erreurs ; puis import, idempotent par chemin normalisé et identifiant d'Orca, et relecture git ;
  5. **relancer l'import** (Orca et Nyris utilisés en même temps) n'ajoute que ce que Nyris ne connaît pas encore :
     nouveaux dépôts et groupes, et métadonnées des espaces dont le chemin est inconnu de Nyris. Un champ que Nyris
     connaît déjà n'est jamais modifié, car Nyris fait foi après le premier import. La migration `0006` porte la
     provenance : `orca_id` (identifiant d'Orca, unique s'il est présent) et `imported_at` sur les projets, les
     groupes et les espaces.
     Proposé dans l'état vide de la barre quand un profil existe ; réglages et raccourcis d'Orca en J14 (spec J1 §8).

### 5.7 Créer et supprimer un worktree

- **Dialogue « Nouvel espace »** (⌘N ; Orca : `NewWorkspaceComposerCard.tsx`) : Projet (liste filtrable, projet de
  l'espace actif par défaut) ; Nom, avec deux onglets **Nom** et **Branche** (recherche des branches locales et
  distantes) ; **Partir de** (base, recherche de refs, 25 résultats) ; **Avancé** : branche explicite, « Lancer le
  setup », parent, note ; « Créer d'autres » ; ⌘Entrée crée, Échap ferme. Un projet dossier crée un espace dossier
  de plus au même chemin.
- **Nom** : nom saisi, sinon une créature marine tirée au hasard parmi les noms libres (basenames des worktrees
  vivants de tous les projets plus les noms retirés de ce projet), paliers `nom`, `nom-2`… (Orca :
  `worktree-name-suggestion.ts`, liste reprise). Réglage `workspaces.naming` : `creatures` (défaut) ou `prefix`
  avec `workspaces.naming_prefix` (`tache-1`, `tache-2`…). Les emoji restent dans le nom affiché et sont retirés du
  nom de branche et de dossier (décision ; repli sur une créature si rien ne reste).
- **Nettoyage** (Orca : `worktree-name-sanitization.ts`) : NFC, hors `\p{L}\p{M}\p{N}._-` → `-`, tirets fusionnés,
  bords `.`/`-` retirés, noms de périphériques Windows échappés ; branche `<préfixe>/<nom>`, `.lock` → `-lock`,
  branche explicite validée par `git check-ref-format --branch`.
- **Préfixe de branche** : `workspaces.branch_prefix` = `git-username` (défaut, habitude du propriétaire) | `custom`
  | `none` ; nom résolu par `git config github.user`, puis `user.username`, puis l'emplacement (`git_username`
  importé d'Orca), puis `user.name` s'il est sûr pour une branche ; sans résultat, pas de préfixe.
- **Chemin** : `<racine>/<dépôt>/<nom>` (imbriqué, habitude du propriétaire), racine `checkouts.worktree_root`
  sinon `workspaces.dir` (défaut `~/nyris/workspaces`, décision : séparé d'Orca, §9) ; échappement refusé ;
  jusqu'à 100 suffixes en cas de collision de chemin ou de branche ; noms retirés sautés.
- **Base** (Orca : `git-default-base-ref.ts`, `worktree-create-base.ts`) : explicite, sinon `checkouts.base_ref`
  s'il existe encore, sinon détectée : cible de `origin/HEAD`, puis `origin/main`, `origin/master`, `main`,
  `master` ; sans distant, `init.defaultBranch` ou la branche de HEAD. Cache de 5 min. `workspaces.refresh_base_on_create`
  (défaut non) avance la branche locale en avance rapide, sans jamais faire échouer la création.
- **Pipeline** (opération, sérialisée par emplacement ; Orca : `runtime-local-worktree-create.ts`) :
  1. politique de setup : un script non approuvé et aucune décision → `setup_decision_required` **avant tout git** ;
  2. base, nom, branche, chemin ;
  3. `git worktree add --no-track -b <branche> <chemin> <base>` (branche existante : sans `-b`, `preserve_branch`) ;
     `branch.<b>.base` et `push.autoSetupRemote` posés localement s'ils manquent ;
  4. dossiers partagés et `.worktreeinclude` (§5.8), jamais bloquants, avertissements rendus ;
  5. métadonnées (`origin = nyris`, `instance_id`, base, parent, note, `manual_order` en tête) ;
  6. setup (§5.8) ; l'espace devient actif à la fin si le dialogue est encore celui de l'utilisateur.
  La barre montre une ligne en attente (phases « Préparation », « Récupération de la base », « Création », « Setup »),
  avec Annuler, puis Réessayer et Fermer en cas d'échec.
- **Supprimer** (⌘⇧⌫, menu ; Orca : `delete-worktree-flow.ts`, `execute-worktree-removal.ts`) :
  1. checkout principal ou espace dossier : « Retirer de Nyris, le dossier reste sur le disque » ;
  2. sinon dialogue : chemin, état (« Vérification… », « Aucun changement non commité » ou « Les changements non
     commités seront perdus » avec la liste des fichiers), terminaux vivants qui seront fermés, Supprimer ou
     Forcer, « Ne plus demander » (`workspaces.confirm_delete`, seulement quand rien n'est sale) ;
  3. script d'archive, avec le worktree pour dossier courant, avant de fermer les terminaux ; 120 s au plus, groupe
     de processus tué au délai ; un échec bloque, sa sortie est montrée, « Supprimer quand même » passe outre ;
  4. terminaux fermés, `git worktree remove [--force]`, disposition `ws:` effacée ;
  5. branche supprimée seulement si elle est contenue dans sa base (`merge-base --is-ancestor`) et n'est pas la
     branche par défaut ; sinon toast « Espace supprimé, branche gardée » avec « Supprimer la branche » ; HEAD
     détachée portant des commits : branche de sauvegarde créée, toast « Commits sauvés dans <branche> » ;
  6. nom généré retiré (jamais réutilisé : l'historique des agents est indexé par dossier).
  Un enfant d'un espace supprimé remonte à la racine (décision).

### 5.8 Configuration du dépôt, scripts et confiance

- **Fichier** : `nyris.yaml` à la racine du checkout, à défaut `orca.yaml` ; jamais les deux fusionnés. Mêmes clés
  que celles qu'Orca accepte (Orca : `orca-yaml.ts:190-281`), pour qu'un fichier se renomme sans retouche ; un fichier
  invalide est ignoré en entier, avec un toast qui dit pourquoi.
- **Lecteur** (décision) : un crate YAML permissif dans le démon (`yaml-rust2`, MIT ou Apache-2.0, à confirmer au
  plan), lu en événements : ancres et alias refusés (le lecteur Warp de J2c2 n'a ni listes ni blocs `|`), clé en
  double refusée comme chez Orca, fichier ≤ 256 Kio, champ ≤ 64 Kio, listes ≤ 256.
- **Clés et leur sort** : `scripts.setup`, `scripts.archive` (J3c) ; `setupAgentStartupPolicy` lu et gardé (l'attente
  du setup avant l'agent est J6) ; `worktree.sharedDirectories` (J3c) ; `commands` (commandes rapides, J3c) ;
  `defaultTabs` lu et rendu avec la création (J4) ; `issueCommand` (J5) ; `environmentRecipes`, `scripts.initialize`,
  `scripts.refresh` (J11) ; `secrets` (J14) ; `worktree.include` (J5, dossiers de tâches). Ce qui n'est pas en J3 est
  ignoré sans erreur.
- **Scripts locaux** (Orca : `RepoHookSettings`) : setup et archive saisis dans « Réglages du projet » (zones de 4 à
  14 lignes), politique d'exécution `ask` | `run-by-default` (défaut) | `skip-by-default`, source `local-only` |
  `shared-only` | `run-both` (par défaut : local s'il existe, sinon le fichier). Un script local, écrit dans Nyris, ne
  demande pas de confiance.
- **Confiance** (Orca : `created-worktree-setup-trust.ts`, `orca-hook-trust-entries.ts`) : contenu = script du
  fichier, plus chaque `defaultTabs[i].command` sous `# defaultTabs[i] <titre>` (même calcul qu'Orca, pour que les
  confiances importées restent valides) ; empreinte `sha256(contenu.trim())`. Clé : emplacement + nom du fichier lu +
  sorte (`setup`, `archive`, `commands`) : passer d'`orca.yaml` à `nyris.yaml` redemande. Invite : script complet,
  empreinte abrégée, « Exécuter et faire confiance », « Ne pas exécuter », « Toujours pour ce projet ». Le démon
  relit le fichier **du nouveau worktree** après `worktree add` ; s'il diffère de l'approuvé, setup sauté et
  `setup_trust_mismatch` rendu, puis `RunApprovedSetup { workspace_id, hash }`.
- **Lanceur** : script écrit dans `$(git rev-parse --git-path nyris/setup-runner.sh)` (jamais dans l'arbre),
  `#!/usr/bin/env bash` + `set -e` ; sous Windows, `.cmd` avec `call` avant chaque ligne. Il tourne dans un terminal
  « Setup » de l'espace (PTY du démon, visible, relançable) ; `setup_state` = `running | succeeded | failed`.
- **Variables** : `NYRIS_ROOT_PATH`, `NYRIS_WORKTREE_PATH`, `NYRIS_WORKSPACE_NAME`, `NYRIS_WORKSPACE_ID`, et leurs
  alias `ORCA_*` et `CONDUCTOR_ROOT_PATH`, `CONDUCTOR_WORKSPACE_PATH`, `CONDUCTOR_WORKSPACE_NAME` (Orca :
  `setup-hook-env-vars.ts`), pour que les scripts existants marchent sans changement.
- **Fichiers partagés** (Orca : `worktree-symlinks.ts`, `worktree-include-file.ts`) : `sharedDirectories` → lien
  symbolique (jonction sous Windows), seulement pour un dossier ignoré par git (`git check-ignore`) ;
  `.worktreeinclude` → copie, clone APFS (`cp -c`) quand source et cible sont sur le même volume, budget 2 Gio et
  50 000 entrées ; une destination existante n'est jamais écrasée.
- **Invite de setup** (Orca : `SetupScriptPromptCard.tsx`, J3c) : pour le projet actif sans setup, détecte
  `.conductor/settings.toml` (ou `conductor.json`) puis un fichier de verrouillage (`pnpm-lock.yaml` → `pnpm
  install`, etc.) ; carte en bas de la barre, « Revoir » (zone modifiable, « Enregistrer le setup local »), « Ignorer »
  (gardé par projet).

### 5.9 Barre de gauche (vue)

```
┌ PROJETS                  + ⊕ ⋯ ┐   + nouvel espace · ⊕ ajouter un projet · ⋯ options
│ ▾ ▣ <groupe>                    │   en-tête 26 px, retrait 10 px par niveau
│   ▾ ◆ <projet>              2   │   marque (icône ou lettres sur la couleur), nombre d'espaces
│     ● <nom de l'espace>  ★    ◉ │   ligne 1 : vivacité, titre, ★ principal, non-lu (ambre)
│       feat/<branche> · ✎ · 2 ↳  │   ligne 2 : branche ou dossier, note, enfants (carte v2, 44 px)
│     ○ <autre espace>            │   compacte : une ligne de 28 px
│ Projets masqués (1)             │   puis l'invite de setup (J3c) en pied
└─────────────────────────────────┘
```

- **Atelier** : fond graphite `#0e0f11` un cran sous la zone principale ; l'ambre `#e0a458` est réservé au focus, au
  non-lu et au setup en cours ; l'espace actif a un fond relevé, la sélection clavier l'anneau ambre. Les 8 couleurs
  de projet d'Orca (`repo-badge-color.ts`) sont remappées en tons sourds lisibles sur graphite ; la couleur
  automatique les distribue du plus ancien au plus récent, sans jamais recolorer un projet existant.
- **Styles** : carte v2 (deux lignes) et compacte (une ligne, détails en infobulle) seulement ; le tableau Kanban
  est écarté (§8). « Affichage des cartes » : branche, note, statut, enfants, chacun masquable.
- **Pastille** : `●` au moins un terminal vivant, `○` en veille (carte atténuée), `◐` setup en cours, `✕` setup en
  échec ; les états d'agent arrivent en J6 dans la même place.
- **Largeur** : 280 px par défaut, réglable de 220 à 480 par la poignée, gardée ; ⌘B masque toujours.
- **Planificateur pur** : une fonction (projets, espaces, état de la barre) → lignes, hors de la vue GPUI, testée
  par des goldens portés de `SB/__goldens__/sidebar-list` d'Orca (en-têtes, cartes, attentes, ordre ⌘1–9).
- **Ordre** (Orca : `root-project-order.ts`) : racine = groupes et projets sans groupe, par rang croissant ; un
  groupe sans rang passe devant. Dans un projet : section « Épinglés » d'abord (un épinglé n'apparaît qu'une fois),
  puis tri `manual` (ordre décroissant, puis activité), `recent`, `name` ou `project`.
- **État de la barre** (regroupement, tri, ordre des projets, replis, filtres, style, largeur) : un document JSON
  versionné que le démon garde sans le lire, sous le nom de disposition `ui.sidebar` (décision : le mécanisme
  `LayoutGet` / `LayoutSet` / `LayoutChanged` existe déjà). Défauts = habitudes du propriétaire : regroupement par
  projet, tri manuel, ordre des projets manuel.
- **États vides** : aucun projet → « Ajouter un projet (⌘O) », « Importer depuis Orca » si un profil existe ;
  filtres qui cachent tout → « Effacer les filtres » ; démon trop ancien → explication, pas de bouton mort. La
  section Agents de J1 reste, repliée, jusqu'en J6.
- **Accessibilité** : la liste est un arbre AccessKit (`tree`, `treeitem` avec niveau, état replié, sélection) ;
  chaque carte se lit « <nom>, <projet>, branche <b>, <terminaux actifs | en veille>, non lu ».

### 5.10 Clavier et commandes

- La barre garde sa région F6 et reçoit `key_context("Sidebar")` ; aucune nouvelle région.
- **Dans la barre** : ↑/↓ déplacent la sélection, Entrée active l'espace et met le focus dans sa zone (Orca :
  `use-keyboard.ts`) ; ←/→ replient / déplient ou vont au parent ; Espace replie un en-tête ; Début, Fin, PgPréc,
  PgSuiv ; F2 renomme en place ; Maj-F10 ou la touche menu ouvre le menu contextuel ; Alt-↑/↓ déplacent l'espace ou
  le projet sélectionné (tri passé en manuel, avec toast « Tri passé en manuel » et « Revenir à <tri> » pendant 8 s,
  Orca : `manual-sort-switch-toast.ts`) ; Suppr ouvre la suppression.
- **Raccourcis par défaut** (via `pick`, jamais un Ctrl+lettre nu hors macOS) :

  | Commande | macOS | Linux, Windows |
  |---|---|---|
  | Nouvel espace | `cmd-n` | `ctrl-shift-n` |
  | Ajouter un projet | `cmd-o` | `ctrl-shift-o` |
  | Espace suivant / précédent | `cmd-shift-down` / `cmd-shift-up` | `ctrl-shift-down` / `ctrl-shift-up` |
  | Aller à l'espace 1–9 (ordre visible) | `cmd-1`…`cmd-9` | `ctrl-1`…`ctrl-9` |
  | Supprimer l'espace | `cmd-shift-backspace` | `ctrl-shift-backspace` |
  | Replier / déplier tous les projets | `cmd-alt-p` | `ctrl-shift-h` |

  `ctrl-1`…`ctrl-9` restent libres pour le shell en pratique (readline ne les lie pas). Sous AZERTY, ⌘1 est
  physiquement ⌘&, même risque que ⌘0 en J2 : à vérifier à la main (§6).
- **Palette** : catégorie « Projets » (sa propre assertion de compte dans `every_command_has_label_and_category`),
  qui reprend chaque action des menus des §5.6 à 5.11 ; chacune est traitée à la racine (`every_command_is_wired`).

### 5.11 Organisation

- **Groupes** : créer, renommer, supprimer (ses projets remontent), imbriquer, replier ; « Déplacer vers le groupe »,
  « Nouveau groupe depuis le projet ». **Ajouter un dossier…** parcourt un dossier (crate `ignore` : `.gitignore`
  respecté, profondeur 3, 100 dépôts, liens symboliques non suivis, `node_modules` et consorts sautés ; Orca :
  `nested-repo-scan-rules.ts`), puis propose « Projets séparés » ou « Groupe adossé au dossier » (avec son espace
  racine) ; relancer le parcours réutilise le groupe.
- **Glisser-déposer** (Orca : `SB/worktree-list/drag/`) : carte entre cartes (ordre manuel), sur « Épinglés »
  (épingle), sur un en-tête de statut (statut), sur une autre carte (parent) ; en-tête de projet entre projets ou dans
  un groupe ; défilement automatique. Chaque geste a son équivalent clavier ou menu.
- **Masquer un projet** : rien ne s'arrête ; toast avec Annuler ; section « Projets masqués (N) » avec « Afficher ».
- **Statuts** : quatre par défaut, « À faire », « En cours », « En revue », « Terminé » (Orca :
  `workspace-status-defaults.ts`, couleurs remappées Atelier), modifiables dans `settings.json`
  (`workspaces.statuses`, relu à l'ouverture du menu comme les commandes rapides) ; statut inconnu = le premier ;
  « Statut › » dans le menu, regroupement par statut, dépôt sur un en-tête.
- **Détails** : nom affiché (emoji par le sélecteur du système, « le dossier garde son nom »), note, liens (URL brutes,
  sans état). La note est celle que les agents écriront par la CLI (J8).
- **Lignée** : parent choisi à la création ou par « Définir le parent… » (espaces du même projet, sans cycle) ;
  « Retirer du parent » ; retrait de 18 px par niveau ; puce « N enfants » qui replie ; un lien n'est valide que si
  les deux `instance_id` correspondent (Orca : `resolved-worktree-lineage.ts`).
- **Worktrees externes** : ligne « N worktrees masqués » sous le projet, dépliable, « Afficher » / « Garder masqué »
  par worktree ; « Afficher les worktrees masqués… » ouvre une liste filtrable ; défaut `hide` pour un projet ajouté,
  valeur d'Orca pour un projet importé.
- **Veille et filtres** : « Masquer les espaces en veille » (défaut non) avec « Sauf la branche par défaut » (défaut
  oui) ; l'espace actif ne disparaît jamais ; « Mettre en veille » ferme les terminaux de l'espace après confirmation.
  Filtres : projets (choix multiple), branche par défaut, HEAD détachée ; bouton de filtre avec le nombre actif.
- **Icônes** (Orca : `repo-icon.ts`, `repo-icon-autodetect.ts`) : emoji, une ou deux lettres, icône du jeu Nyris,
  image PNG ou WebP choisie (256 Kio au plus, gardée en `data:`), détection locale (`favicon`, `public/favicon`,
  `app/icon`… en `.png` ou `.webp`, octets magiques vérifiés, `href` d'icône d'un `index.html`) ; sans icône, deux
  lettres uniques entre projets.
- **Commandes rapides par projet** : une entrée de `quick_commands` peut porter `"project": "<id>"` ; les `commands`
  du fichier du dépôt s'y ajoutent, sous confiance (sorte `commands`). Le menu montre les globales puis celles du
  projet de l'espace du panneau actif (`workspace_id`).

## 6. Tests

- **Git** : goldens de `worktree list --porcelain -z` (principal, lié, détaché, verrouillé, élagable, nu) ; vrais dépôts
  temporaires en CI : ajout et quatre doublons, sous-dossier → racine, création avec et sans distant, collision de
  nom et de branche, branche existante, base détectée, `.worktreeinclude` et budget, suppression sale refusée sans
  forcer, branche fusionnée supprimée, non fusionnée gardée, commits détachés sauvés, worktree supprimé hors de Nyris
  → `gone_at` sans terminal tué.
- **Import** : profil synthétique construit par le test (documents, parties, `legacy_revision` à jour et périmée,
  empreinte fausse → document), champs absents, chemins absents, relance idempotente, base ouverte en écriture par
  une autre connexion pendant la lecture (WAL) ; aucun octet modifié ni fichier créé dans le dossier d'Orca, `-shm` compris (empreinte et liste des fichiers avant
  et après) ; copie recommencée quand la base change pendant la copie.
- **Protocole** : capacité absente → échec sans envoi ; client J2 face au démon J3 (aucun terminal d'espace adopté
  dans `main`, aucun `LayoutChanged` `ws:`) ; opérations reprises à la reconnexion ; `setup_decision_required` avant
  tout appel git (aucun worktree créé).
- **Confiance** : vecteur d'empreinte calculé selon la formule d'Orca ; fichier changé dans la branche → setup sauté ;
  changement `orca.yaml` → `nyris.yaml` → nouvelle invite ; YAML à ancre, à clé en double, trop gros → refusé.
- **Scripts** : setup réussi, en échec, interrompu ; archive en échec qui bloque, délai de 120 s qui tue le groupe ;
  lanceur `.cmd` sous Windows.
- **Barre** : goldens du planificateur (regroupements, tris, épinglés, repli, filtres, masqués, lignée, ⌘1–9) ;
  tests GPUI : F6 entre dans la barre, flèches et Entrée activent, la zone montre la disposition `ws:`, focus rendu
  à la barre quand le dernier panneau se ferme, `every_command_is_wired`, comptes de catégories, `SPEC` des
  raccourcis.
- **3 OS** en CI ; le reste à la main (ci-dessous).

### Vérification manuelle : non vérifiée, à faire par le propriétaire

Sur son Mac, clavier AZERTY, `NYRIS_HOME` temporaire, Orca ouvert à côté.

- **Import** : aperçu = 20 projets dont 8 absents décochés, 2 groupes imbriqués, une vingtaine de worktrees ;
  couleurs, ordre manuel, groupes repliés, statuts identiques à Orca ; relancer l'import : rien de nouveau ; Orca
  rouvert ensuite : intact.
- **Clavier** : F6 jusqu'à la barre, ↑/↓, Entrée, ←/→, F2, Alt-↑/↓, Maj-F10 ; ⌘1–⌘9 et ⌘⇧↑/↓ sous AZERTY (⌘1 =
  ⌘&) ; ⌘N, ⌘O, ⌘⇧⌫ depuis un terminal ; ⌘B.
- **Espaces** : passer d'un espace à l'autre garde les terminaux et le panneau actif ; quitter, rouvrir : dernier
  espace ; `nyris daemon stop` puis Réessayer ; redémarrage de la machine.
- **Worktrees** : création dans un dépôt avec `orca.yaml` (invite de confiance, terminal Setup, variables
  `ORCA_*`) ; dans un dépôt sans fichier ; « Créer d'autres » ; annuler une création longue ; supprimer avec des
  changements, avec une branche non fusionnée (toast), avec un script d'archive en échec ; `git worktree add` dans un
  terminal : la carte apparaît (externe masqué ou non selon le projet), `.claude/worktrees` jamais montré.
- **Barre** : glisser-déposer ; masquer un projet ; largeur gardée ; compact ; VoiceOver ; 8 couleurs sur graphite.

## 7. Découpage en plans (décision)

Ordre : **J3a → J3b → (J3c ∥ J3d)**. Chaque plan coche ses lignes de `docs/features.md`, crédite Orca dans
`THIRD_PARTY_NOTICES.md`, se relit tâche par tâche puis en entier ; J3 n'est fini qu'après J3c et J3d.

- **J3a — Socle du démon** (11 tâches ; testable sans interface, par la CLI) :
  1. migration `0006` et méthodes `Db` ; 2. module git (environnement, délais, `--`, lecteur porcelain) ;
  3. découverte (jointure, classement, `gone_at`, veille `notify`) ; 4. `project.proto`, capacités, ensemble par
  connexion, `ProjectList`, `ProjectsChanged` ; 5. ajouter, créer un dépôt, retirer ; 6. mutations de projet, groupe,
  espace ; 7. dispositions `ws:`, `workspace_id`, règle d'adoption, `WorkspaceActivate` ; 8. vivacité, non-lu,
  activité ; 9. import d'Orca ; 10. méthodes du runtime, CLI `nyris project list|add|rm|import-orca [--dry-run]`,
  `nyris term new --workspace` ; 11. tests de bout en bout (client J2, import), notices.
  **Voies** : 1 et 4 d'abord ; puis trois voies sur des fichiers séparés : git (2, 3, 5), import (9), dispositions
  (7, 8) ; 6, 10, 11 ensuite (câblage dans `server.rs`).
- **J3b — Barre de gauche** (10 tâches) :
  1. entité modèle (instantané, `ProjectsChanged`, hors ligne, document `ui.sidebar`) ; 2. planificateur pur et
  goldens ; 3. vue (en-têtes, cartes v2 et compacte, jetons, infobulles, états vides) ; 4. clavier `Sidebar` ;
  5. changement d'espace (`Workspace` par espace, nom en `SharedString`, cwd du nouveau terminal, dernier espace au
  lancement) ; 6. commandes, catégorie « Projets », raccourcis et tests ; 7. ajouter un projet, créer un dépôt,
  dialogue d'import ; 8. menus contextuels (renommer, épingler, lu, copier, Finder, masquer, retirer) ; 9. largeur,
  options de vue, projets masqués ; 10. accessibilité.
  **Voies** : le planificateur (2) en parallèle du modèle et du changement d'espace (1, 5) ; la vue ensuite.
- **J3c — Worktrees et scripts** (13 tâches) :
  1. messages des opérations et de création (contrat commun aux deux voies) ; 2. lecteur `nyris.yaml` / `orca.yaml`,
  scripts locaux, configuration effective ; 3. nommage, préfixe, collisions, noms retirés (migration `0007`) ;
  4. bases (détection, défaut, recherche, avance rapide) ; 5. pipeline de création ; 6. fichiers partagés et
  `.worktreeinclude` ; 7. confiance, import des confiances d'Orca, lanceur de setup ; 8. suppression ; 9. clonage ;
  10. app : dialogue « Nouvel espace » et lignes en attente ; 11. app : invite de confiance, dialogue de suppression,
  toasts ; 12. app : clonage, réglages du projet (base, scripts, politiques), invite de setup détecté ;
  13. commandes rapides par projet (`project` dans `quick_commands`, `commands` du fichier sous confiance).
  **Voies** : J3c dépend de J3a (voie démon) et de J3b (voie app) ; après 1, démon (2–9) et app (10–12, sur des
  événements simulés) en parallèle, comme J2c2 ; 13 en dernier.
- **J3d — Organisation** (10 tâches) :
  1. groupes ; 2. parcours de dossier et groupe adossé, espaces dossier ; 3. glisser-déposer et Alt-↑/↓ ; 4. statuts ;
  5. détails de l'espace ; 6. lignée (affichage, « Définir le parent », validité) ; 7. worktrees externes ; 8. veille
  et action « Mettre en veille » ; 9. icônes et couleurs ; 10. filtres complets.
  **Voies** : J3d ne dépend que de J3b (le parent passe par `WorkspaceUpdate` de J3a) et se livre seul, en parallèle
  de J3c ; voie démon (1, 2, 6, 7) et voie app (3–5, 8–10).

## 8. Backlog : ce que J3 déplace

Entièrement en J3 : commandes rapides par projet (J3c ; l'invite d'agent et la synchronisation étaient déjà en J6 et
J11), import d'Orca (J3a, J3b), ajout par chemin (J3a, J3b), création d'un dépôt (J3a) et clonage (J3c), base par
défaut, avance rapide et recherche de refs (J3c), dossiers partagés et `.worktreeinclude` (J3c). Le reste, ligne par
ligne, avec la part faite en J3 :

- Projets multi-dépôts : groupes et parcours de dossier en J3d ; le mode « un projet sur plusieurs dépôts » d'Orca
  → **J5**, avec la ligne T3Code « Multi-repo projects » (commits et PR croisés).
- Espaces dossier en J3d ; dossiers de tâches (worktrees coordonnés sur plusieurs dépôts) → **J5** : démontage vérifié
  par inode, bases par membre, aucun dépôt multi-membre chez le propriétaire.
- Emplacements par hôte : modèle en J3a (`host_id`, `setup_state`, `setup_method`) ; mise en place sur une autre
  machine → **J11**.
- Création en arrière-plan : base et branche en J3c ; partir d'une PR ou d'une issue → **J5** (API d'hébergeur, `gh`).
- Dialogue de création : projet, nom, base, branche, setup, parent, note en J3c ; « Exécuter sur » → **J11** ; agent,
  invite, modèle, effort → **J6** ; élément lié GitHub / GitLab → **J5**, Linear / Jira → **J10** (page Tâches) ;
  préréglage sparse → **J5**.
- Modes de création : Nom et Branche en J3c ; Smart (mélange des sources), GitHub, GitLab → **J5** ; Linear → **J10**.
- Noms générés et emoji : J3c ; menu `:shortcode:` et conversion d'emoji en mots pour la branche → **J14** (finitions)
  : le sélecteur d'emoji du système suffit, la branche les perd.
- Préfixe de branche en J3c ; renommage de la branche et du titre d'après le premier travail de l'agent → **J6** (hooks
  d'agent et LLM ; le drapeau d'Orca est gardé dans `extra_json`).
- Préréglages sparse-checkout → **J5** (git) : aucun champ sparse dans les métadonnées d'Orca du propriétaire.
- Clés d'`orca.yaml` (lanceur de setup et archive en J3c) : `defaultTabs` → **J4** (onglets), `issueCommand` →
  **J5**, démarrage de l'agent après le setup (`wait-for-setup`) → **J6**,
  `environmentRecipes`, `scripts.initialize`, `scripts.refresh` → **J11**, `secrets` → **J14**, `worktree.include`
  → **J5** (dossiers de tâches) ; lus sans erreur en J3.
- Invite de setup : Conductor et fichiers de verrouillage, éditeur de scripts en J3c ; détecteurs Superset,
  Codex, cmux, Cursor, Capy, Copilot, devcontainer → **J14** : les scripts du propriétaire viennent déjà d'Orca.
- Lignée : inférence (variables d'environnement, orchestration, terminal appelant) → **J10**.
- Cartes : v2, compacte, vivacité, non-lu, épinglé en J3b ; pastilles d'agent → **J6** ; badges PR et issue → **J5**.
- Organisation : sources de worktrees personnalisées et défauts globaux de visibilité → **J14** (réglages).
- Statuts et notes en J3d ; éditeur de statuts (ajout, couleur, icône) → **J14**, `settings.json` en attendant ;
  notes publiées par les agents → **J8** (CLI `nyris worktree set --comment`), appelées par les agents en **J6**.
- Workspace Board (Kanban) : **écarté**. Orca le retire (`workspace-board-availability.ts` : les nouveaux profils ne
  le voient plus) ; le regroupement par statut le remplace. S'il revient, ce sera un onglet (**J4**).
- Veille : un agent vivant qui garde l'espace éveillé → **J6** ; onglets de navigateur → **J12**.
- Suppression : fermeture des sessions d'agent → **J6** ; « Oublier » un espace distant → **J11**.
- Règles de nettoyage automatique → **J5** : la règle utile au propriétaire est « PR fusionnée », qui demande
  l'hébergeur ; la CLI `nyris workspace cleanup` suit en **J8**. En J3, la suppression unitaire suffit.
- Espace disque des espaces → **J4** : son entrée est la barre d'état (ligne J4 « workspace storage ») et sa page un
  onglet.
- Icônes : favicon de site et avatar GitHub → **J5** : accès réseau, avec le client HTTP de l'hébergeur ; une icône
  `https:` importée d'Orca s'affiche en lettres d'ici là.
- Ports à l'écoute par espace → **J4**, avec le panneau Ports de la barre de droite (le scanner et le compteur de
  carte vont ensemble) ; `nyris ports` → **J8**.
- Noms d'hôte `localhost` par worktree → **J12** : ils servent à distinguer les onglets du navigateur ; désactivés par
  défaut chez Orca.
- Variables d'environnement et secrets de projet → **J14** : leur lieu d'édition est la page de réglages du projet, et
  les secrets demandent le trousseau (ligne J14 « Secure secret storage ») ; aucun projet du propriétaire n'en a.
- Migration depuis Conductor : alias `CONDUCTOR_*` (J3c), invite Conductor (J3c), visibilité des worktrees (J3d) ;
  commande « Importer depuis Conductor » → **J14** (le propriétaire n'a jamais utilisé Conductor) ; reprise des
  sessions → **J6**.
- Confiance des dossiers pour les agents : décision par projet importée et gardée (J3a) ; réglage et écriture des
  fichiers de confiance de chaque agent → **J6**.
- Références d'espace : liens bruts dans « Détails » (J3d) ; recherche par URL ou clé d'issue → **J8** (`nyris
  reference`), validation contre l'hébergeur → **J5**.

## 9. Décisions prises par Claude (à relire)

Chaque décision porte son coût si elle est fausse.

1. **Vocabulaire** projet / emplacement / groupe / espace ; le « vrai dossier » de J1 = groupe adossé à un dossier
   avec un espace à sa racine. *Coût* : renommer des libellés ; le modèle suit Orca, l'import reste juste.
2. **Git par sa CLI pour tout J3**, écart avec `gix` (architecture §8). *Coût* : quelques dizaines de millisecondes
   par relecture ; passer à `gix` plus tard ne touche que le module git.
3. **Disposition par espace** : `ws:<id>`, terminaux d'espace créés `background` avec `workspace_id`, nouvelle
   capacité. *Coût* : si J4 voulait un autre découpage, une migration des noms de disposition.
4. **`main` devient « Hors projet »**, montré seulement s'il garde des terminaux. *Coût* : une entrée de barre.
5. **Défauts tirés d'Orca du propriétaire** : regroupement par projet, tri et ordre manuels, préfixe `git-username`,
   dossiers imbriqués, rien d'épinglé, statuts gardés. *Coût* : un réglage chacun.
6. **Racine des nouveaux worktrees `~/nyris/workspaces`**, séparée d'Orca ; les noms retirés d'Orca ne sont donc pas
   importés. *Coût* : si le propriétaire veut une seule racine, régler `workspaces.dir` et importer les noms retirés
   (une tâche).
7. **Analyseur YAML** `yaml-rust2` en événements, ancres et alias refusés. *Coût* : un `orca.yaml` à ancres est refusé
   avec un message ; accepter les alias bornés plus tard.
8. **Confiance par emplacement + fichier + sorte**, calcul identique à Orca, confiances d'Orca importées. *Coût* : un
   script approuvé dans Orca tourne sans nouvelle invite dans Nyris ; c'est voulu, l'approbation est la même.
9. **Projets absents du disque** (8 sur 20) décochés à l'import ; **aucun accès réseau en J3** (icônes `https:` en
   lettres). *Coût* : les recocher dans l'aperçu ; des icônes moins belles jusqu'en J5.
10. **État de la barre dans une disposition `ui.sidebar`** plutôt qu'une table. *Coût* : un nom trompeur ; une table
    dédiée plus tard est une petite migration.
11. **Non-lu sur sonnerie seule**, activité datée à la frappe et non à la sortie. *Coût* : un espace où un agent
    termine sans sonner reste lu jusqu'en J6.
12. **Worktree disparu hors de Nyris** : carte grisée, terminaux gardés jusqu'à « Oublier ». *Coût* : une carte morte
    à fermer à la main.
13. **Enfants d'un espace supprimé remontés à la racine** ; branche supprimée seulement si fusion prouvée localement.
    *Coût* : des branches gardées à nettoyer en J5.
14. **Emoji retirés des noms de branche et de dossier** ; **largeur 280 px** (Orca) au lieu des 240 de J1. *Coût* :
    branche moins parlante (table de mots en J14) ; un réglage.
15. **Raccourcis** ⌘N, ⌘O, ⌘⇧↑/↓, ⌘1–9, ⌘⇧⌫, ⌘⌥P ; Ctrl+Maj ailleurs, `ctrl-1`…`9` hors macOS. *Coût* : ⌘1–9 peut
    ne pas répondre sous AZERTY ; modifiable dans `keybindings.json`.
16. **Statuts dans `settings.json`**, sans éditeur avant J14. *Coût* : éditer un fichier pour changer un statut.
17. **Board, nettoyage automatique, espace disque, ports, noms localhost, secrets** déplacés (§8). *Coût* : ces vues
    manquent jusqu'à leur jalon ; aucune n'est utilisée chaque jour par le propriétaire d'après ses données Orca.
18. **Découpage J3a → J3b → (J3c ∥ J3d)**, 44 tâches, chaque plan livrable seul. *Coût* : si J3d passe avant J3c,
    les worktrees créés par Nyris attendent ; l'ordre se change sans reprendre les plans.
19. **Import d'Orca par copie instantanée** (`.db` + `-wal`, sans `-shm`) plutôt qu'une ouverture `mode=ro`, qui
    écrit dans le `-shm` d'Orca. Décision prise après le contrôle du constructeur. *Coût* : une copie de quelques
    Mio par import, et trois essais au plus si Orca écrit pendant la copie.
20. **Import relançable en ajout seul** : Nyris fait foi sur tout ce qu'il connaît déjà ; provenance `orca_id` et
    `imported_at` dans `0006`. Décision prise après le contrôle du constructeur. *Coût* : un renommage fait dans
    Orca après l'import ne passe pas dans Nyris ; une fusion champ par champ demanderait une seconde migration.

## Errata (pré-vol de J3b, 2026-12-22)

- §5.9, tri manuel : les égalités se départagent par libellé puis identifiant, comme le code d'Orca, pas par activité. Une barre triée à la main ne doit pas bouger pendant qu'on travaille.
- §5.9, « Épinglés » : une seule section globale en tête de la barre, pas une par projet. C'est le comportement des goldens d'Orca, et §5.11 ne prévoit qu'une cible de dépôt.
- §5.5, « Hors projet » : la ligne s'affiche aussi quand `main` est l'espace actif, même sans terminal. Sinon, il n'y aurait ni surlignage ni cible pour ⌘1.
- §5.9, fond de la barre : c'est le jeton `sidebar` du thème (`#121316` en sombre), pas `#0e0f11`, qui est déjà la couleur de la zone principale.

## Errata (pré-vol de J3c, 2026-12-22)

- §5.4, capacités : les opérations sur les worktrees (créer, supprimer, cloner) sont annoncées par une capacité à part, `project.worktree.v1`, et non par `project.v1`. Un démon J3b annonce déjà `project.v1` sans savoir créer de worktree : si l'app se fiait à `project.v1`, ⌘N, « + », ⌘⇧⌫ et « Cloner » seraient des boutons morts face à lui (§5.9, §2).
- §5.8, empreinte de confiance : l'indice des `defaultTabs` part de 1 (`# defaultTabs[i+1]`), comme le calcule Orca (`orca-hook-setup-config.ts:18`). Sans cela, les confiances importées d'Orca ne seraient plus valides.
- §5.7, normalisation NFC : elle est faite avec `icu_normalizer`, déjà présent dans `Cargo.lock`.
- §5.3, récupération de la base : pas de délai, et elle peut être annulée. En cas d'échec, un avertissement s'affiche et la création continue.

## Errata (revue finale de J3c, 2026-12-24)

- §5.7 Supprimer, étape 3 : les terminaux de l'espace sont fermés *avant* le script d'archive, et non après. Pendant que l'archive tourne, plus rien d'autre ne change le worktree, et la HEAD relue ensuite (branche à garder, commits à sauver) est bien la sienne. Les terminaux sont fermés une seconde fois avant `git worktree remove`, puis une dernière fois avec les lignes oubliées. *Coût* : une archive en échec ou annulée a déjà fermé les shells de l'utilisateur (agents, serveurs de dev) alors que rien n'est supprimé.

## Errata (pré-vol de J3d, 2026-12-22)

- §5.11, statut : le menu ouvre un sélecteur filtrable « Statut… » au lieu d'un sous-menu « Statut › ». Les statuts se règlent dans `settings.json`, la liste est donc dynamique, et le même sélecteur sert le menu et la palette (comme « Déplacer vers le groupe… », « Définir le parent… » et « Afficher les worktrees masqués… »). Le menu de la barre est fait à la main : un vrai sous-menu demanderait un niveau de menu de plus.
- §5.4, mutations : une requête `RankUpdate` (numéro 46 dans `daemon.proto`) s'ajoute à la liste et pose plusieurs rangs en une transaction. La matérialisation d'Orca écrit tous les frères d'un coup ; une suite de `WorkspaceUpdate` peindrait des ordres intermédiaires et laisserait un ordre à moitié écrit en cas de refus. Aucune capacité nouvelle : un démon J3b répond `unknown_method`, affiché « Démon trop ancien ».
- §5.11, lignée : un enfant ne se pose sous son parent que dans la même section (épinglés, statut, projet) ; ailleurs, il est racine. Le lien exige deux `instance_id` non vides et égaux (le « N ↳ » de J3b acceptait deux vides), et « N enfants » remplace « N ↳ ». Sinon, un enfant épinglé tirerait son parent dans « Épinglés », ou l'inverse.
- §5.11, worktrees externes : « Garder masqué » est rangé dans `ui.sidebar` sous la clé `keptHidden` (chemins), sans colonne ni migration `0008`. C'est un état de vue : il ne change que le compte de la ligne « N worktrees masqués », pas la visibilité du worktree.
- §5.11, statuts (tâche 3) : la liste vient de `workspaces.statuses` dans `settings.json`, sinon de `statuses` dans `ui.sidebar`, sinon des statuts d'Orca, sinon des quatre défauts. Le réglage de l'utilisateur passe avant ce que l'import a écrit. Une entrée n'est gardée qu'avec un `id` et un `label` non vides, un `id` pas encore pris et une couleur `#rrggbb` ; une liste vide garde les défauts. Chaque refus donne un avertissement, dans un toast à lui (pas celui des réglages du terminal), montré seulement quand les avertissements changent : la relecture à chaque ouverture du sélecteur ne le répète pas.
