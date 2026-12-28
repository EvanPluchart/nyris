# J14n — Git, forges et tickets : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** voie de parité, deux plans à la fois au plus : **(J14j ∥ J14k) → (J14l ∥ J14m) → (J14n ∥ J14o) →
(J14p ∥ J14t) → …** (spec §7). J14n (10 tâches) **exige J14i** (jetons au coffre) et avance à côté de J14o. Le second
fusionné des deux garde les lignes des deux. Numéros, codes, portées et **Global Constraints** de base :
`2026-12-24-j14a-empaquetage-signature.md`. T2, T3 et T4 sont indépendantes une fois T1 faite.

**Goal :**
- **Forges** : les forges de J5d deviennent branchables (trait `Forge`), et trois s'ajoutent : Bitbucket, Azure DevOps,
  Gitea et Forgejo.
- **GitHub** :
  - plusieurs comptes `gh` par hôte, avec la page Hébergeurs ;
  - piles natives et file de fusion ;
  - feuille de route de Projects v2.
- **GitLab** : graphe des pipelines.
- **Tickets** :
  - Linear se connecte par OAuth avec PKCE ;
  - Jira accepte le mot de passe des vieux Server et l'envoi de pièces jointes.
- **Git** :
  - rebase interactif ;
  - indexation par ligne ;
  - export de l'attribution en notes git.

**Architecture :**
- **Démon** :
  - `forge/` (J5d) gagne `forge/trait.rs` (`Forge`) et `forge/{bitbucket.rs,azure.rs,gitea.rs}` ;
  - `forge/accounts.rs` (comptes et jetons au coffre) ;
  - `forge/stack.rs`, `forge/pipeline_graph.rs`, `forge/roadmap.rs` ;
  - `trackers/linear_oauth.rs` et `trackers/jira.rs` (J10e) ;
  - `git/rebase_i.rs`, `git/stage_lines.rs`, `git/attribution_notes.rs`.
- **CLI** : sous-commande cachée `nyris internal rebase-todo` (éditeur de séquence).
- **App** :
  - page Réglages > Git > Hébergeurs (J14c) ;
  - vues pile, graphe et feuille de route ;
  - éditeur de la liste de rebase ;
  - sélection de lignes dans le diff de J5b.

**Tech Stack :** Rust 1.100.1, `curl` gardé (J12h `net/curl.rs`, config `-K -` de J14i), `gh`, `glab`, `git`,
`httparse` (déjà au lock), `sha2`, `base64`, `rand` (déjà au lock), gpui 0.3. **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) :
- sections : §5.21 entière, §5.16 (coffre), §5.25 (garde de J12h) ;
- §7 J14n ;
- §8.2 :
  - J5 : l. 220 (piles natives), 228, 229, 230, 231, 232, 241, plusieurs comptes par hôte, page Hébergeurs ;
  - J6e : export de l'attribution ;
  - J9 : rebase interactif, indexation par ligne ;
  - J10 : l. 554, l. 555 ;
- §9.

**Sources (MIT) :** Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca` :
- `src/main/bitbucket/`, `src/main/azure-devops/`, `src/main/gitea/` ;
- `src/main/gitlab/` (graphe) ; `src/main/source-control/` (piles) ;
- `src/renderer/src/components/github-projects/` (feuille de route) ;
- `src/main/linear/`, `src/main/jira/` ;
- métadonnées d'attribution (format des notes).
Documentation publique des API de Bitbucket, Azure DevOps, Gitea, Linear (OAuth) et Jira ; RFC 8252 et RFC 7636. Aucun
code GPL n'est lu.

**Écart avec la spec, à signaler au coordinateur :**
- **Écoute sur la boucle locale pour Linear. Décision (contrôleur), 2026-12-25** : seconde exception à la décision 39
  de J11 (spec §8.5), selon le modèle de RFC 8252. Conditions :
  - `127.0.0.1` seulement, port libre tiré par le système ;
  - un seul rappel accepté, qui doit correspondre au `state` et au vérificateur PKCE ;
  - fermeture après ce rappel ou au bout de 5 minutes ;
  - ouverte seulement par un geste humain dans l'app (721 : connexion locale, genre effectif `Desktop` de J8a T4 et
    `human_gesture`) ;
  - aucune page servie au-delà d'un texte « Vous pouvez fermer cet onglet ».
  La clé d'API de J10e reste le repli.
- **Application OAuth de Linear.** Une application publique du projet, sans secret client, si Linear accepte un client
  public avec PKCE ; sinon l'application de l'utilisateur. Vérifié au Step 0 de T8 dans la documentation de Linear. La
  création de l'application publique est une **action du propriétaire**.

## Numéros (bloc de J14n dans la table de J14a)

| Message | Numéros pris | Réserve |
|---|---|---|
| `Request` | 714 `forge_connect` (LOCAL_ONLY + geste humain local), 715 `forge_accounts_get` (READ), 716 `forge_account_remove` (LOCAL_ONLY + geste humain local), 717 `github_stack_get` (READ), 718 `pipeline_graph_get` (READ), 719 `roadmap_get` (READ), 720 `roadmap_item_dates_set` (CONTROL), 721 `linear_oauth_start` (LOCAL_ONLY + geste humain local), 722 `jira_attachment_upload` (HUMAN_GESTURE), 723 `rebase_interactive_start` (CONTROL), 724 `git_stage_lines` (CONTROL), 725 `attribution_export` (CONTROL) | — |
| `Response` | 341 `forge_accounts`, 342 `github_stack`, 343 `pipeline_graph`, 344 `roadmap`, 345 `linear_oauth`, 346 `attribution_export` | — |
| `Event` | 137 `forge_accounts_changed`, 138 `linear_oauth_done` | — |
| `ProjectSettings` / `…Set` | 33 / 22 `gh_account` (compte `gh` choisi pour le projet ; vide = celui de `gh`) | — |
| Champs ajoutés (J0–J13) | 530 `ReviewSummary.stack` (J5d), 531 `GitStage.lines` (J5a, `repeated LineRange`) | 532…539 |
| Migration | `0024_forges.sql` | — |

Valeurs ajoutées à l'énumération de forge de J5d (`forge.proto`) : `BITBUCKET`, `AZURE_DEVOPS`, `GITEA` (Forgejo
compris), aux numéros suivants de l'énumération (relevés au Step 0 de T1).

Capacité : `forges.extra.v1` (`CAP_FORGES_EXTRA`). Codes (sortie 1) : `forge_token_missing`, `forge_unsupported`,
`oauth_timeout`, `oauth_state_mismatch`, `rebase_in_progress`, `patch_not_applicable`, `attachment_too_large`. Ils
s'ajoutent à la liste de J14a.

## Global Constraints

Toutes celles de J14a, et en plus :
- **Jetons au coffre** (J14i), nommés selon sa convention : `forge/<kind>/<hôte>/<utilisateur>`,
  `forge/linear/<espace>/{access,refresh}`, `forge/jira/<hôte>/<utilisateur>`. Ils passent à `curl` par la config `-K -`
  (stdin) de J14i, jamais dans l'argv ni dans l'environnement. Une valeur lue est `Zeroizing` et ajoutée au `Filter`
  de J13a.
- **Jeton de `gh`** : `gh auth token --user <u>` est lancé par le démon. La valeur est `Zeroizing`, ajoutée au
  `Filter`, posée en `GH_TOKEN` dans l'environnement du seul `gh` lancé ensuite, jamais journalisée.
- **Pièces jointes de Jira** : le fichier est choisi par l'humain (722, HUMAN_GESTURE). Il est copié dans un dossier
  temporaire de Nyris sous un nom fixe. Le nom d'origine passe en `filename="…"` échappé dans la config `-K -`. Un `;`
  ou une `,` dans un nom ne peut donc pas injecter d'option de formulaire.
- **`GIT_SEQUENCE_EDITOR`** : c'est le binaire `nyris` lui-même (`nyris internal rebase-todo --from <fichier>`), cité
  pour `sh` (git le lance par un shell, Git for Windows compris). Jamais `cp`, jamais une commande du système.
- **Notes d'attribution** : `refs/notes/nyris-ai`, jamais poussées seules. Pousser les notes reste un geste explicite de
  l'utilisateur, hors de ce plan.
- **Toute requête réseau passe par la garde de J12h.** L'hôte d'une forge auto-hébergée est admis parce que c'est
  le distant du dépôt, comme pour GitLab dans J5d.
- **Chaînes au catalogue** (J14g) ; accent unique `#e0a458`, direction « Atelier ».
- **Fin de plan** : grille de J14h sur les écrans neufs, puis une RC.

## Review Focus

1. **Un jeton dans l'argv, l'environnement ou un journal.** Bitbucket, Azure, Gitea, Jira : argv de `curl` sans jeton ;
   `gh` : `GH_TOKEN` seulement dans l'enfant `gh`. → T2 à T5 (`<forge>_token_not_in_argv`,
   `gh_token_scoped_to_gh`).
2. **Une injection par le nom d'une pièce jointe.** `a;type=text/html.png`, `x",file=@/etc/passwd` → envoyés tels
   quels comme nom, contenu = le fichier choisi. → T8 (`jira_attachment_name_injection`).
3. **Un rappel OAuth volé ou rejoué.** `state` faux → refus ; seconde requête → port fermé ; 5 min → fermé ; ouverture hors de l'app → refus ; écoute sur
   `127.0.0.1` seulement. → T8 (`oauth_state_mismatch`, `oauth_single_shot`, `oauth_timeout`, `oauth_loopback_only`).
4. **Un rebase lancé par un éditeur qui exécute autre chose.** La liste écrite est validée (verbes connus, hachages de
   la plage) avant `git rebase -i`. L'éditeur de séquence copie un fichier de Nyris et rien d'autre. → T9
   (`rebase_todo_validated`, `sequence_editor_is_nyris`).
5. **Un patch partiel qui indexe autre chose.** Indexer trois lignes d'un bloc n'indexe qu'elles ; fichier changé
   depuis l'affichage → `patch_not_applicable`. → T9 (`stage_lines_exact`, `stage_lines_stale`).

---

### Task 1 : contrat `forges.extra.v1`, trait `Forge`, migration

> **Amendement (pré-vol J14, C1)** : chaque variante de `Request` ajoutée par cette tâche entre dans
> `crates/nyris-cli/src/coverage.rs` dans le même commit (test `cli_covers_requests` de J13h T8) : `VERB_OF` si le
> verbe existe déjà, sinon `APP_ONLY` avec la raison « verbe : J14n T<n> », recopiée ligne pour ligne dans
> `crates/nyris-cli/tests/app_only.txt` ; la tâche qui crée le verbe déplace la ligne dans `VERB_OF` et la retire
> d'`app_only.txt` ; une variante sans verbe par conception garde une vraie raison. La dernière tâche du plan vérifie
> que `grep -c 'verbe : J14n' crates/nyris-cli/tests/app_only.txt` vaut 0.
>
> **Amendement (pré-vol J14, C4)** : `ForgeConnect` (714), s'il porte un jeton, porte une valeur de secret : il suit
> les règles de `VaultSet` — garde du bras `vault::require_local_app(conn)` (connexion locale, genre effectif
> `Desktop` de J8a T4, geste humain local ; sinon `vault_app_only`), message ajouté à `skip_debug` dans
> `crates/nyris-protocol/build.rs` avec un `Debug` écrit à la main qui imprime `<secret>`, tampon `zeroize`. Ni le
> téléphone ni la CLI n'envoient de valeur (la CLI ouvre `VaultPrompt`). Tests : `<requête>_value_app_only`,
> `<requête>_debug_redacted`.
>
> **Amendement (pré-vol J14, C8)** : `oauth_timeout` et `oauth_state_mismatch` appartiennent à J14n ; J14r les
> reprend.

**Files :** Create `proto/nyris/v1/forge_extra.proto`, `crates/nyris-daemon/migrations/0024_forges.sql`,
`crates/nyris-daemon/src/forge/{trait.rs,accounts.rs}` ; Modify `proto/nyris/v1/{forge.proto,daemon.proto,
project.proto,git.proto}`, `crates/nyris-daemon/src/forge/{mod.rs,github.rs,gitlab.rs,detect.rs}`,
`crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/output.rs` ; Test : tests de `nyris-protocol`,
`#[cfg(test)]`.

**Interfaces :**
- Consumes : `forge/` de J5d (`Cli`, `provider`, `parse_remote`, `exec.rs`, `Budget`) ; coffre (J14i) ; la table de
  J14a.
- Produces :
  - `trait.rs` :
    ```rust
    #[async_trait::async_trait] // ou fonctions async dans le trait si le MSRV le permet (relevé)
    pub(crate) trait Forge: Send + Sync {
        fn kind(&self) -> v1::ForgeKind;
        async fn list_reviews(&self, repo: &RepoRef, q: &ReviewQuery) -> Result<Vec<v1::ReviewSummary>, v1::Error>;
        async fn review_detail(&self, repo: &RepoRef, n: u64) -> Result<v1::ReviewDetail, v1::Error>;
        async fn create_review(&self, repo: &RepoRef, req: &v1::ReviewCreate) -> Result<v1::ReviewSummary, v1::Error>;
        async fn create_issue(&self, repo: &RepoRef, req: &v1::IssueCreate) -> Result<v1::IssueSummary, v1::Error>;
        async fn checks(&self, repo: &RepoRef, n: u64) -> Result<Vec<v1::Check>, v1::Error>;
        async fn comment(&self, repo: &RepoRef, n: u64, body: &str) -> Result<(), v1::Error>;
    }
    ```
    GitHub et GitLab de J5d le mettent en œuvre sans changer de comportement ; `pub(crate) fn forge_for(remote) ->
    Option<Box<dyn Forge>>` ;
  - `0024_forges.sql` : `forge_accounts (id TEXT PRIMARY KEY, kind TEXT NOT NULL CHECK (kind IN
    ('bitbucket','azure_devops','gitea','jira_basic','linear_oauth')), host TEXT NOT NULL, user TEXT NOT NULL,
    vault_name TEXT NOT NULL, scopes TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL, UNIQUE (kind, host, user))` ;
  - `accounts.rs` : `connect(kind, host, user, token: Zeroizing<String>)` (coffre puis ligne ; coffre `unavailable`
    → phrase de J14i, rien d'écrit) ; `token_for(kind, host) -> Option<Zeroizing<String>>` ; `remove` ;
  - messages de `forge_extra.proto` pour 714 à 725 et 341 à 346, 137, 138 ; `ProjectSettings` 33 et `…Set` 22 ; champs
    530, 531 ; `CAP_FORGES_EXTRA` ; codes → 1.
- [ ] **Step 0 :** numéros libres et numéros suivants de l'énumération de forge ; `async_trait` au lock (sinon `async fn`
  dans un trait, stable depuis Rust 1.75, avec `Box<dyn>` par `trait_variant` absent → une `enum` de quatre variantes
  qui délègue, sans crate neuf) ; signatures réelles de `github.rs` et `gitlab.rs`.
- [ ] **Step 1 : tests rouges** : `sensitive_requests_classified` ; `every_request_has_explicit_scope` ;
  `github_gitlab_through_trait` (tests de J5d inchangés et verts) ; `connect_vault_unavailable_writes_nothing` ;
  `migration_0024`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-daemon -- --test-threads=3 scope
  github_gitlab_through connect_vault migration_0024 forge::` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « forges : trait Forge, comptes au coffre, contrat forges.extra.v1 ».

### Task 2 : Bitbucket

**Files :** Create `crates/nyris-daemon/src/forge/bitbucket.rs`, fixtures `tests/fixtures/forge/bitbucket/` ; Modify
`forge/detect.rs` ; Test : `#[cfg(test)]` (réponses en fixture, faux `curl`).

**Interfaces :**
- Consumes : T1 ; `net/curl.rs` (`Call`, config `-K -`).
- Produces : `Bitbucket { cloud: bool, host }` qui met en œuvre `Forge` :
  - Cloud : API 2.0, `api.bitbucket.org/2.0/repositories/<ws>/<repo>/pullrequests`, authentification par e-mail et
    jeton d'API (Basic) ou jeton d'accès (Bearer) ;
  - Data Center : `/rest/api/1.0/projects/<p>/repos/<r>/pull-requests`, Bearer ;
  - détection : `bitbucket.org`, ou hôte déclaré Data Center dans la page Hébergeurs ;
  - « Connecter » : lien vers la page d'aide de Bitbucket, portée minimale dite (`pullrequest:write`, `repository`).
- [ ] **Step 0 :** formes et pagination des réponses (documentation publique, Orca `src/main/bitbucket/`).
- [ ] **Step 1 : tests rouges** : `bitbucket_list_fixture` ; `bitbucket_create_pr` ; `bitbucket_dc_paths` ;
  `bitbucket_token_not_in_argv` ; `bitbucket_detect`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 bitbucket_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « forges : Bitbucket Cloud et Data Center ».

### Task 3 : Azure DevOps

**Files :** Create `crates/nyris-daemon/src/forge/azure.rs`, fixtures ; Modify `forge/detect.rs` ; Test :
`#[cfg(test)]`.

**Interfaces :**
- Produces : `AzureDevOps` qui met en œuvre `Forge` : recherche du dépôt (`_apis/git/repositories`), PR (liste,
  détail, création, commentaires par fils), vérifications (statuts de PR), `api-version` fixé et cité ; jeton personnel
  en Basic (`:<jeton>`) ; détection par `dev.azure.com/<org>/<projet>/_git/<repo>` et `<org>.visualstudio.com` ; la
  création d'issue répond `forge_unsupported` (« Azure Boards n'est pas pris en charge ») si la spec ne la demande pas.
- [ ] **Step 0 :** formes de l'API (documentation publique, Orca `src/main/azure-devops/`) ; `api-version` courante.
- [ ] **Step 1 : tests rouges** : `azure_parse_remote_cases` ; `azure_repo_lookup` ; `azure_create_pr` ;
  `azure_token_not_in_argv`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 azure_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « forges : Azure DevOps ».

### Task 4 : Gitea et Forgejo

**Files :** Create `crates/nyris-daemon/src/forge/gitea.rs`, fixtures ; Modify `forge/detect.rs` ; Test :
`#[cfg(test)]`.

**Interfaces :**
- Produces : `Gitea { host }` qui met en œuvre `Forge` (API `/api/v1`, même chemin pour Forgejo) : PR (liste, création,
  scan), issues, commentaires, statuts ; jeton `Authorization: token <t>` ; détection par sonde `GET
  /api/v1/version` sur l'hôte du distant (une fois, mise en cache) ou déclaration dans la page Hébergeurs ; l. 241 :
  GitCafe, Cursor Origin et TanStack Source sont listés dans la page comme « non pris en charge », avec la raison
  (aucune API publique documentée, relevé au Step 0).
- [ ] **Step 0 :** documentation de l'API de Gitea et de Forgejo ; existence d'une API publique pour GitCafe, Cursor
  Origin et TanStack Source.
- [ ] **Step 1 : tests rouges** : `gitea_probe_version` ; `gitea_create_pr` ; `forgejo_same_api` ;
  `gitea_token_not_in_argv`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 gitea_ forgejo_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « forges : Gitea et Forgejo ».

### Task 5 : plusieurs comptes `gh` et page Hébergeurs

**Files :** Modify `crates/nyris-daemon/src/forge/{exec.rs,github.rs}`, la page Réglages > Git > Hébergeurs (J14c
`registry.rs`) ; Test : `#[cfg(test)]`, faux `gh`.

**Interfaces :**
- Consumes : `parse_gh_hosts` (J5d, `gh auth status --json hosts`) ; `ProjectSettings` 33 ; `Filter` (J13a).
- Produces :
  - liste des comptes par hôte depuis `gh auth status` ; choix du compte par projet (33/22) ;
  - avant chaque `gh` d'un projet qui a un compte choisi : `gh auth token --hostname <h> --user <u>` → `GH_TOKEN` dans
    l'environnement de ce seul `gh` ; valeur `Zeroizing`, ajoutée au `Filter` ;
  - page Hébergeurs : GitHub (comptes de `gh`), GitLab (`glab`), puis les comptes de `forge_accounts` (Connecter,
    Retirer, portée minimale, lien d'aide), hôtes Data Center ou Gitea déclarés.
- [ ] **Step 0 :** options de `gh auth token` à la version installée (`gh auth token --help`).
- [ ] **Step 1 : tests rouges** : `gh_account_per_project` ; `gh_token_scoped_to_gh` (faux `gh` qui imprime son
  environnement : `GH_TOKEN` présent ; aucun autre enfant ne l'a) ; `gh_token_never_logged` ; app :
  `hosts_page_lists_accounts`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3
  gh_account gh_token hosts_page` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « forges : plusieurs comptes gh, page Hébergeurs ».

### Task 6 : piles natives et graphe des pipelines

**Files :** Create `crates/nyris-daemon/src/forge/{stack.rs,pipeline_graph.rs}`,
`crates/nyris-app/src/review/{stack.rs,pipeline_graph.rs}` ; Test : `#[cfg(test)]`, fixtures.

**Interfaces :**
- Consumes : `gh api` (J5d) ; `glab api` (J5d) ; composant de graphe de J5c (relevé au Step 0).
- Produces :
  - `stack.rs` (717) : pile d'une PR et file de fusion par l'API de GitHub, si elle répond ; sinon la base empilée par
    la lignée de J3 (comportement actuel) ; champ 530 ;
  - `pipeline_graph.rs` (718) : jobs d'un pipeline GitLab, colonnes par étape, arêtes par `needs` ; rendu par le
    composant de J5c (l. 229).
- [ ] **Step 0 :** points d'accès des piles et de la file de fusion de GitHub (documentation publique ; s'ils sont en
  préversion, le dire et garder le repli) ; API des jobs de GitLab ; composant de graphe de J5c.
- [ ] **Step 1 : tests rouges** : `stack_from_api_fixture` ; `stack_fallback_lineage` ; `pipeline_columns_by_stage` ;
  `pipeline_needs_edges`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 stack_
  pipeline_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « forges : piles de GitHub, graphe des pipelines GitLab ».

### Task 7 : feuille de route de Projects v2

**Files :** Create `crates/nyris-daemon/src/forge/roadmap.rs`, `crates/nyris-app/src/review/roadmap.rs` ; Modify les
vues de Projects v2 de J10d ou J5d (relevées au Step 0) ; Test : `#[cfg(test)]`, fixtures GraphQL.

**Interfaces :**
- Consumes : vues tableau et tableau de bord de Projects v2 (amont relevé) ; `gh api graphql`.
- Produces :
  - `roadmap.rs` (719) : éléments et leurs champs de date (début, fin) ou d'itération ;
  - 720 : mutation `updateProjectV2ItemFieldValue` par `gh api graphql` (variables en `-F`, jamais dans la requête) ;
  - app : vue calendrier, zoom mois et trimestre, glisser une barre change ses dates (l. 228) ; annulation par la
    même mutation avec les anciennes valeurs.
- [ ] **Step 0 :** quel plan a livré les vues de Projects v2 (`grep -rn "ProjectV2" docs/superpowers/plans/`) ; schéma
  GraphQL des champs de date et d'itération.
- [ ] **Step 1 : tests rouges** : `roadmap_dates_fixture` ; `roadmap_iteration_fixture` ; `roadmap_drag_mutation`
  (variables passées en `-F`) ; app : `roadmap_zoom`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app -- --test-threads=3 roadmap_`
  → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « GitHub : feuille de route de Projects v2 ».

### Task 8 : OAuth de Linear, mot de passe et pièces jointes de Jira

**Files :** Create `crates/nyris-daemon/src/trackers/{linear_oauth.rs,oauth_loopback.rs}` ; Modify
`crates/nyris-daemon/src/trackers/{linear.rs,jira.rs}` (J10e) ; Test : `#[cfg(test)]`, faux `curl`.

**Interfaces :**
- Consumes : J10e (clé d'API Linear, Jira par jeton, `Call`) ; coffre ; `config_quote` et `stdin_config` de J14i
  (`curl_stdin.rs`) ; `open_with_system` (J9) pour ouvrir le navigateur.
- Produces :
  - `oauth_loopback.rs` : `pub(crate) async fn one_shot(state: &str, timeout: Duration) -> Result<String /*code*/,
    v1::Error>` : `TcpListener::bind("127.0.0.1:0")`, une connexion, `httparse` sur la première requête, `GET
    /callback?code=…&state=…`, `state` comparé en temps constant, réponse texte fixe, fermeture ; 5 min →
    `oauth_timeout` ; appelée seulement depuis le bras 721, après le contrôle de l'app locale et du geste humain ;
  - `linear_oauth.rs` (721) : vérificateur PKCE (32 octets aléatoires, `S256`), URL d'autorisation ouverte par le
    navigateur, échange du code par `curl` gardé (corps par stdin), jetons au coffre (`forge/linear/<espace>/access`,
    `…/refresh`) ; rafraîchissement par le démon avant expiration ; `LinearOauthDone` ;
  - Jira (l. 555) : compte `jira_basic` (nom et mot de passe au coffre, en-tête Basic par la config `-K -`) ; pièces
    jointes (722) : `POST /rest/api/<v>/issue/<clé>/attachments`, en-tête `X-Atlassian-Token: no-check`, ligne de
    formulaire dans la config `-K -`, **deux couches d'échappement nommées** : (1) pour l'analyseur de `-F`, le nom est
    mis entre guillemets avec `\` et `"` échappés (`filename="<nom>"`) ; (2) toute la valeur passe ensuite par
    `config_quote` de J14i (`\`, `"`, `\n`, `\r`) : `form = <config_quote("file=@<copie temporaire>;filename=\"<nom
    échappé pour -F>\"")>` ; taille au-delà
    de la limite du serveur → `attachment_too_large`.
- [ ] **Step 0 :** documentation OAuth de Linear : client public avec PKCE accepté ? Redirection vers
  `http://127.0.0.1:<port>` admise ? Flux « copier le code » ? (Décision écrite en tête du fichier, et dite au
  rapport.) Échappement d'un `filename=` dans un `form` de config curl (manuel de curl, section `-F`).
- [ ] **Step 1 : tests rouges** : `oauth_state_mismatch` ; `oauth_single_shot` ; `oauth_timeout` (5 min, horloge simulée) ;
  `oauth_start_app_gesture_only` (CLI, agent, lien → refus) ;
  `oauth_loopback_only` (rien sur `0.0.0.0` ni `::`) ; `pkce_s256_vector` (vecteur de RFC 7636) ;
  `linear_refresh_before_expiry` ; `jira_basic_not_in_argv` ; `jira_attachment_name_injection` (`a;type=text/html.png`, `x",file=@/etc/passwd`, et un nom avec `\noutput =
  ~/.zshrc` : aucun fichier écrit, une seule pièce envoyée) ;
  `jira_attachment_needs_gesture`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 oauth_ pkce_ linear_
  jira_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « tickets : OAuth de Linear, mot de passe et pièces jointes de Jira ».

### Task 9 : rebase interactif, indexation par ligne, export de l'attribution

**Files :** Create `crates/nyris-daemon/src/git/{rebase_i.rs,stage_lines.rs,attribution_notes.rs}`,
`crates/nyris-cli/src/internal.rs`, `crates/nyris-app/src/git/rebase_editor.rs` ; Modify le diff de J5b (sélection de
lignes), la vue de conflits de J5a ; Test : `#[cfg(test)]`, dépôts temporaires.

**Interfaces :**
- Consumes : `GitStage` et `HunkRef` (J5a) ; vue de conflits (J5a) ; lignes d'agent de J6e (`agent_lines`).
- Produces :
  - `rebase_i.rs` (723) : `pub(crate) fn validate_todo(lines: &[TodoLine], range: &[Oid]) -> Result<(), v1::Error>`
    (verbes `pick reword squash fixup drop`, hachages de la plage seulement, aucun `exec`) ; écrit la liste dans
    `<data>/tmp/rebase-<id>.todo` ; lance `git rebase -i <base>` avec `GIT_SEQUENCE_EDITOR='<nyris> internal rebase-todo
    --from <fichier>'` ; `reword` : message pris dans la liste, passé par `GIT_EDITOR` vers la même sous-commande ;
    arrêt sur conflit → vue de J5a ; rebase déjà en cours → `rebase_in_progress` ;
  - `nyris internal rebase-todo --from <a> <cible>` : copie `a` sur `cible`, rien d'autre ;
  - `stage_lines.rs` (724, champ 531) : patch partiel construit depuis le diff affiché (somme du fichier vérifiée),
    `git apply --cached --unidiff-zero` (ou `--recount`, relevé), et `-R` pour « Retirer » ;
  - `attribution_notes.rs` (725) : lignes écrites par agent d'un commit → `git notes --ref=nyris-ai add -f -F -`
    (format d'Orca, relevé au Step 0) ; rien n'est poussé.
- [ ] **Step 0 :** format des métadonnées d'attribution d'Orca (MIT) ; `git apply` à la version minimale de J5a.
- [ ] **Step 1 : tests rouges** : `rebase_todo_validated` (`exec`, hachage hors plage → refus) ;
  `sequence_editor_is_nyris` ; `rebase_reorder_squash` ; `rebase_conflict_stops` ; `stage_lines_exact` ;
  `stage_lines_stale` ; `unstage_lines` ; `attribution_notes_written_not_pushed`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon -p nyris-cli` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-cli -p nyris-app --
  --test-threads=3 rebase_ sequence_editor stage_lines unstage_lines attribution_notes` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; clippy Windows du démon.
- [ ] **Step 5 :** commit « git : rebase interactif, indexation par ligne, notes d'attribution ».

### Task 10 : bout en bout, `features.md`, grille, RC

**Files :** Modify `crates/nyris-daemon/tests/` (fichier `forges_extra.rs`), `docs/features.md`, `docs/ux-pass.md`,
`THIRD_PARTY_NOTICES.md` ; Test : la suite complète.

**Interfaces :**
- Consumes : tout le plan.
- Produces : tests de bout en bout ; lignes cochées ; grille ; RC.
- [ ] **Step 1 : tests** : `forges_extra_e2e` (faux `curl` : Connecter Gitea → lister → créer une PR) ;
  `rebase_i_e2e` ; `capability_gates_forges_extra`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (une fois) ; clippy
  du workspace ; clippy Windows du démon.
- [ ] **Step 3 :** grille de J14h (page Hébergeurs, pile, graphe, feuille de route, éditeur de rebase, sélection de
  lignes) dans `docs/ux-pass.md` ; essais réels sur Bitbucket, Azure, Gitea, Linear et Jira : « non vérifié en réel,
  à faire par le propriétaire » pour ceux sans compte.
- [ ] **Step 4 :** `docs/features.md` ; commit « forges et tickets : bout en bout, features.md » ; RC par le flux de
  J14a.

## `docs/features.md` : lignes de J14n

| Ligne | Contenu | Tâche | Après J14n |
|---|---|---|---|
| 220 | Piles de PR, revues multi-dépôts… | T6 | **partiel** : piles natives ici, revues multi-dépôts par J14o |
| 228 | Projects v2 (… feuille de route) | T7 | `[x]` si les vues de l'amont sont cochées |
| 229 | GitLab (… graphe des pipelines) | T6 | `[x]` si le reste (J5d) est coché |
| 230 | Bitbucket | T2 | `[x]` |
| 231 | Azure DevOps | T3 | `[x]` |
| 232 | Gitea et Forgejo | T4 | `[x]` |
| 241 | Forges branchables | T1, T4 | `[x]` (« GitCafe, Cursor Origin, TanStack Source : aucune API publique ») |
| 554 | Linear (… OAuth et rafraîchissement) | T8 | `[x]` si le reste (J10e) est coché |
| 555 | Jira (… mot de passe Server, pièces jointes) | T8 | `[x]` si le reste (J10e) est coché |

Reports annotés : J5d « plusieurs comptes par hôte → J14 » → « J14n T5 » ; J6e « export de l'attribution » → « J14n
T9 » ; J9 « rebase interactif, indexation par ligne » → « J14n T9 ».

> **Amendement (pré-vol J14, C17)** : ligne 220 : le second fusionné de J14n et J14o la passe à `[x]` avec les deux
> notes (piles natives : J14n ; revues multi-dépôts : J14o).

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Revues multi-dépôts d'un dossier de tâche (sur le trait `Forge`) | J14o |
| Rafraîchissement OAuth de Google (même `oauth_loopback::one_shot`) | J14r |
| Application OAuth publique de Linear | action du propriétaire |

## Self-review

- **Couverture** : §5.21, point par point. Trait et trois forges (T1 à T4), comptes `gh` et page (T5), piles et graphe
  (T6), feuille de route (T7), Linear et Jira (T8), rebase, lignes et notes (T9).
- **Numéros** : dans le bloc de J14n ; `0024_forges.sql` ; `ProjectSettings` 33/22.
- **Pas de place-holder** : client public de Linear, piles de GitHub et format des notes sont au Step 0, avec un repli
  écrit.
- **Cohérence** : `Forge`, `forge_for`, `one_shot`, `validate_todo`, `rebase-todo` gardent le même nom partout.
