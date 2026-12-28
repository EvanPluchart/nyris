# J14o — Passe UX, accessibilité, essais, site et sortie : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** dernier plan de J14 (spec §10.1, §14.1). Deux jalons dans le même plan : **`1.0.0-rc.1`** quand J14a à
J14i sont fusionnés et que le propriétaire a donné son feu vert (spec §13 Q8) ; **`1.0.0`** quand les 22 plans de J14
sont fusionnés. Tâches 1 à 7 peuvent commencer dès que la chaîne (J14a à J14i) est fusionnée ; les tâches 8 et 9 ferment.
Aucun numéro de protocole, aucune migration.

**Portées (réconciliation du 2026-12-28, spec §15.1).** Chaque tâche de ce plan qui ajoute une requête (ou une variante
d'une requête existante) ajoute au même commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc
`// J14O`), selon la table du §15.1 de la spec, avec sa ligne de `scope_rule_exhaustive`.

**Goal :** « chaque écran parcouru puis rendu accessible, les paquets essayés sur des machines neuves, un site et une
documentation en deux langues, puis la `1.0.0` publiée par le vrai programme de mise à jour » (spec §5.21).

**Architecture :**
- **Docs** : `docs/ux-pass.md` (constats), `docs/a11y-pass.md`, `docs/release/vm-trials.md` (fiches d'essai),
  `SECURITY.md`, `CONTRIBUTING.md`, `.github/ISSUE_TEMPLATE/{bug.yml,avis.yml,traduction.yml}`.
- **Site** : `docs/site/{fr,en}/…` (Markdown), générateur statique sous MIT (choix en tâche 5), flux
  `.github/workflows/site.yml` (Pages).
- **App** : retouches issues des passes (dans les modules existants) ; tests d'accessibilité `crates/nyris-app/tests/
  a11y.rs` (neuf).
- **Outils** : générateurs de documentation (raccourcis depuis le registre de J1, CLI depuis `clap`) :
  `crates/nyris-cli/src/bin/gen-docs.rs` (binaire de développement, jamais livré).

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0`, gpui-kit `1.0.0` (arbre AccessKit des fenêtres sans tête) ; générateur
statique sous MIT (Step 0 de la tâche 5, licence vérifiée ; aucun JavaScript tiers servi par le site) ; flux de J14b.

**Spec :** §5.21 en entier ; §7 (accessibilité) ; §3.6 (Atelier, ambre réservé, `zoom::scaled`) ; §9 (« Vérification
manuelle, non vérifiée, à faire par le propriétaire ») ; §4.6 (quand sort la v1.0) ; §11.4 (reste après v1) ; §13 Q7, Q8,
Q1, Q9 (chemin de signature de la `1.0.0`) ; §14 R31 (pas de capture par Nyris : l'avis joint des fichiers), R36, R39.

**Sources (MIT) :** Orca `aa011193` : `docs/site/` (plan du site d'Orca, forme des pages de téléchargement et de la
configuration gérée) ; lecture seule de la structure.

## Carte du parallélisme

Ordre : **(1 ∥ 3 ∥ 4 ∥ 5) → 2 → 6 → 7 → 8 → 9**. La passe UX (1) précède la passe accessibilité (2) (« Passe UX
complète sur toute l'app, puis passe accessibilité », l. 787). Documentation et site (4, 5) en parallèle des passes.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | app | 1 | `docs/ux-pass.md`, modules de l'app retouchés |
| 1 | docs | 3, 4 | `SECURITY.md`, `CONTRIBUTING.md`, modèles d'issue, `docs/site/**`, `gen-docs.rs` |
| 1 | site | 5 | générateur, `.github/workflows/site.yml` |
| 2 | app | 2 | `docs/a11y-pass.md`, `crates/nyris-app/tests/a11y.rs`, modules retouchés |
| 3 | essais | 6 | `docs/release/vm-trials.md` |
| 4 | sortie | 7 | `1.0.0-rc.1` |
| 5 | sortie | 8, 9 | `docs/features.md`, registre des reports, `1.0.0` |

## Global Constraints

- Passe UX : « Les corrections sont des retouches ; une fonction manquante découverte devient une ligne placée de
  `docs/features.md` » ; grilles : états vides, chargement, erreur, confirmations, cohérence des dispositions, textes ;
  densité et clavier d'abord.
- Passe accessibilité : « navigation complète au clavier (Tab, flèches, Échap partout ; aucune action à la souris seule),
  rôles et libellés AccessKit sur chaque composant, contraste WCAG AA (test de J1 étendu à toutes les combinaisons de
  thème, d'accent, de densité et d'image de fond), cibles d'au moins 24 × 24 px (par `zoom::scaled`), réduction des
  animations du système respectée, essais avec VoiceOver, Narrateur et NVDA, Orca (GNOME) ».
- « **un seul accent ambre `#e0a458`, réservé au focus, au non-lu, à un setup en cours et à la ligne de dépôt** » : la
  passe UX vérifie chaque écran ; test `amber_only_in_reserved_uses` (rendu de chaque écran sans tête, pixels de la
  couleur exacte comptés hors des zones réservées : zéro).
- Site : « aucune mesure d'audience, aucune ressource tierce » ; téléchargements « lus dans le manifeste du canal Stable,
  sommes affichées, étapes du premier lancement selon le chemin ».
- Essais en VM : chaque fiche « **non vérifié** tant que le propriétaire ne l'a pas fait à la main ».
- Publication : `1.0.0-rc.1` par la validation manuelle de l'environnement `release` (J14b), **après** le feu vert du
  propriétaire (Q8) ; aucun agent ne pousse d'étiquette `v*` ni ne valide un environnement : il prépare la liste de
  contrôle et s'arrête.
- Aucun secret dans les documents (noms des secrets seulement) ; dépôt public.
- Portes de J14a pour toute tâche qui touche le code.

## Review Focus

1. **Aucune action de l'app n'est à la souris seule** : chaque commande de la palette et chaque bouton ont un chemin
   clavier. → tâche 2 (`every_action_keyboard_reachable`).
2. **L'ambre ne sort jamais de ses quatre usages**, quel que soit l'accent réglé. → tâche 1
   (`amber_only_in_reserved_uses`).
3. **Le site ne charge rien de tiers** et ses sommes viennent du manifeste signé. → tâche 5 (`site_has_no_third_party`,
   `downloads_from_signed_manifest`).
4. **Aucun agent ne publie** : la `rc.1` et la `1.0.0` attendent le geste du propriétaire. → tâches 7, 9 (listes de
   contrôle, aucune commande `git tag` ni `gh release` dans le plan).

---

### Task 1 : passe UX

**Files :** Create `docs/ux-pass.md`, `crates/nyris-app/tests/ux_amber.rs` ; Modify les modules de l'app retouchés.

**Interfaces :**
- Produces : `docs/ux-pass.md` : tableau `| Écran | Constat | Correction | Plan / commit |`, un bloc par écran (barre de
  gauche, onglets, terminal, diff et revue, graphe, conflits, hébergeurs, agents, chat, skills et MCP, éditeur,
  explorateur, réglages et chacune de leurs pages, assistant d'import, mises à jour, coffre, diagnostics, et les écrans
  des jalons J10 à J13 fusionnés) ; corrections faites dans le même plan quand ce sont des retouches (texte, état vide,
  confirmation, alignement, tailles par `zoom::scaled`) ; une fonction manquante → ligne ajoutée à `docs/features.md`
  et au registre des reports.
- [ ] **Step 1 : test rouge** : `amber_only_in_reserved_uses` (chaque écran rendu sans tête avec trois accents ; zéro
  pixel ambre hors focus, non-lu, setup, ligne de dépôt).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app --test ux_amber` → FAIL ou PASS (constat noté).
- [ ] **Step 3 :** parcourir, écrire, corriger ; **Step 4 :** → PASS ; portes. **Step 5 :** un commit par lot d'écrans
  « UX : <écrans> ».

### Task 2 : passe accessibilité

**Files :** Create `docs/a11y-pass.md`, `crates/nyris-app/tests/a11y.rs` ; Modify les composants retouchés
(`nyris-ui`, modules de l'app).

**Interfaces :**
- Produces : tests sur l'arbre AccessKit des fenêtres sans tête : `every_action_keyboard_reachable` (chaque commande du
  registre de J1 a un raccourci ou un chemin Tab/Entrée depuis un état de départ ; liste close des exceptions
  justifiées, vide visée) ; `every_control_has_name` ; `contrast_all_combinations` (thèmes × accent × densité × image de
  fond, AA) ; `targets_at_least_24px` ; `reduced_motion_respected` (animations coupées, animal fixe) ; `escape_everywhere`
  (chaque dialogue et menu se ferme par Échap) ; `language_given_to_accesskit` ; `docs/a11y-pass.md` : constats et
  essais avec lecteurs d'écran (VoiceOver, Narrateur, NVDA, Orca de GNOME) marqués « non vérifié » tant que le
  propriétaire ne les a pas faits.
- [ ] **Step 1 :** tests rouges ci-dessus. **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app --test a11y` → FAIL.
- [ ] **Step 3–4 :** corriger ; → PASS ; portes. **Step 5 :** commits « accessibilité : <zone> ».

### Task 3 : `SECURITY.md`, `CONTRIBUTING.md`, modèles d'issue

**Files :** Create `SECURITY.md`, `CONTRIBUTING.md`, `.github/ISSUE_TEMPLATE/{bug.yml,avis.yml,traduction.yml,
config.yml}`.

**Interfaces :** `SECURITY.md` : où signaler une faille (avis de sécurité privé de GitHub), délais visés, empreintes des
clés de publication (Stable, Nightly, Fraîcheur, Secours) et OpenPGP — **lues dans `packaging/keys/`**, « à remplir »
tant qu'elles sont des clés de remplacement (J14b) —, vérifier un téléchargement à la main (`SHA256SUMS`,
`openssl dgst -verify`, `gpg --verify`) ; `CONTRIBUTING.md` : construire, tests, règles du dépôt (pas de GPL), traductions
(paquets de langue, catalogue `fr` source) ; modèle `avis.yml` = forme préremplie par « Envoyer un avis » (J14g).
- [ ] **Step 1 :** test `security_md_lists_all_key_roles` (les quatre rôles et OpenPGP nommés). **Step 2–4 :** écrire ;
  → PASS. **Step 5 :** commit « dépôt : sécurité, contributions, modèles d'issue ».

### Task 4 : documentation (fr et en)

**Files :** Create `docs/site/{fr,en}/{index.md,telecharger.md,prise-en-main.md,migration-orca.md,pages/*.md,
raccourcis.md,cli.md,protocole.md,configuration-geree.md,securite.md,publier-un-theme.md,plugins.md,recettes/*.md,
confidentialite.md}`, `crates/nyris-cli/src/bin/gen-docs.rs`.

**Interfaces :** `gen-docs raccourcis` (registre des commandes de J1, par OS), `gen-docs cli` (`clap`, chaque
sous-commande et ses codes de sortie), `gen-docs reglages` (registre partagé de J14a : clés, défauts, bornes, politique)
; pages écrites à la main pour le reste ; anglais traduit depuis le français ; configuration gérée : clés de la
politique de J14a et emplacements par OS ; sécurité : modèle de menace de la spec §8 résumé.
- [ ] **Step 1 : tests** : `gen_docs_cli_covers_all_commands`, `gen_docs_settings_covers_registry`,
  `docs_fr_en_same_pages`. **Step 2–4 :** écrire ; → PASS. **Step 5 :** commit « documentation fr et en ».

### Task 5 : site et flux des Pages

**Files :** Create la configuration du générateur, `docs/site/theme/` (CSS Atelier, polices servies par le site),
`.github/workflows/site.yml`, `crates/nyris-release/tests/site.rs`.

**Interfaces :** Step 0 : choisir un générateur statique sous MIT (critères : binaire unique, aucun JavaScript tiers ;
licence vérifiée et notée) ; `site.yml` (sur `push` de `main` touchant `docs/site/**` et après chaque publication) :
construit, injecte la page de téléchargement depuis `nyris-release.json` du canal Stable **vérifié par `nyris-release
verify`** (J14b), publie sur les Pages à côté des dépôts `apt` et `dnf` (sans les écraser) ; actions épinglées par SHA.
- [ ] **Step 1 : tests** : `site_has_no_third_party` (aucune URL `http(s)://` hors du domaine du site et de
  `github.com` dans les pages construites) ; `downloads_from_signed_manifest` (manifeste de test signé par une clé de
  test → page ; signature fausse → échec du flux) ; `pages_do_not_overwrite_repos`.
- [ ] **Step 2–4 :** → FAIL ; écrire ; → PASS. **Step 5 :** commit « site et flux des Pages ».

### Task 6 : essais en machines virtuelles

**Files :** Create `docs/release/vm-trials.md`.

**Interfaces :** une fiche par essai de la spec §5.21 (macOS 14 et 15 neufs, chemin A ou B selon les réponses Q1 et Q9 ;
Windows 11 sans droits d'administrateur ; Ubuntu LTS et Fedora, Wayland et X11), chacune : prérequis, étapes
numérotées, résultat attendu, case « fait par le propriétaire le … » ; ce qu'une CI peut faire (`package-check`,
installation du `.deb` en conteneur de J14b) est coché par référence au flux ; le reste reste « non vérifié ».
- [ ] **Step 1 :** écrire les fiches ; **Step 2 :** commit « essais en machines virtuelles : fiches ».

### Task 7 : `1.0.0-rc.1` (préparation, sans publier)

**Files :** Create `docs/release/rc1-checklist.md`.

- [ ] **Step 1 :** vérifier que J14a à J14i sont fusionnés (`git log main` sur les commits « J14x : … features.md ») ;
  sinon s'arrêter.
- [ ] **Step 2 :** écrire la liste de contrôle : flux `release.yml` vert sur une étiquette d'essai du propriétaire,
  manifeste vérifié, fraîcheur publiée, clés réelles dans `packaging/keys/` (Q4), environnements GitHub (Q5), essai macOS
  à la main (installation, mise à jour Nightly → RC, retour) ; « Feu vert du propriétaire » (Q8) : case vide.
- [ ] **Step 3 :** commit « rc.1 : liste de contrôle ». **Le propriétaire** pousse l'étiquette `v1.0.0-rc.1` et valide
  l'environnement `release`.

### Task 8 : `docs/features.md` final et registre des reports

- [ ] **Step 1 :** chaque case de la section J14 cochée, ou annotée « Reste après v1 (J14 §11.4) » avec sa raison (entrée
  dans `homebrew/cask` ; cases `[cloud]` ajoutées par J14k3) ; l. 787 et l. 789 `[x]` ; `docs/superpowers/j14-reports.md`
  : aucune ligne « à faire » (test `every_j14_report_is_placed` de J14k3 vert, plus `no_report_left_todo`).
- [ ] **Step 2 :** commit « J14 : features.md final ».

### Task 9 : `1.0.0` (préparation, sans publier)

**Files :** Create `docs/release/v1-checklist.md`, `docs/site/{fr,en}/notes/1.0.0.md`.

- [ ] **Step 1 :** vérifier que les 22 plans sont fusionnés (§14.1) ; sinon s'arrêter et lister ceux qui manquent.
- [ ] **Step 2 :** notes de publication (fr, en) ; liste de contrôle : `rc.N` en service sans retour automatique
  pendant 7 jours, toutes les fiches VM faites, chemin de signature de la `1.0.0` décidé (Q1, Q2, Q9), `features.md`
  final.
- [ ] **Step 3 :** commit « 1.0.0 : notes et liste de contrôle ». **Le propriétaire** pousse `v1.0.0`.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Entrée dans `homebrew/cask` | reste après v1 (§11.4) |
| Corrections de traduction des neuf langues relues par machine | paquets de langue, après v1 (J14i) |

## Self-review

- **Couverture** : §5.21 passe UX → 1 ; accessibilité → 2 ; essais → 6 ; dépôt public → 3 ; site → 5 ; documentation → 4
  ; `rc.1` → 7 ; `1.0.0` → 8, 9 ; §7 → 2 ; §9 vérification manuelle → 2, 6 ; Q7 → 5 (Pages du dépôt par défaut) ; Q8
  → 7.
- **Types** : aucun type de protocole ; `gen-docs` lit les registres de J1 et de J14a.
- **Proportion** : listes de contrôle et assertions ; aucun corps ; aucune publication faite par un agent.
