# J14w — Site, documentation, v1.0 : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** plan de **fermeture**, seul, **après tous les autres plans de J14** (spec §7, point 4). Les tâches 1 à
6 peuvent commencer dès J14z en cours (elles n'écrivent que de la documentation, des modèles et le site) ; la tâche 7
attend la fusion des 25 autres plans. Il publie `v1.0.0`. Règles de base : `2026-12-24-j14a-empaquetage-signature.md`.

**Goal :** le dépôt public a ses fichiers de projet (`SECURITY.md` avec les empreintes des clés, `CONTRIBUTING.md`
avec les traductions, modèles d'issue dont celui d'« Envoyer un avis ») ; un site statique publié sur GitHub Pages,
sans mesure d'audience ni ressource tierce, donne l'accueil, les téléchargements lus dans le manifeste Stable, la
documentation française et anglaise, les notes de publication et la confidentialité ; les pages de la CLI, des
raccourcis et de la configuration gérée sont générées depuis le code ; `docs/features.md` est relu par un contrôle
exécutable ; la CI publie `v1.0.0` sur Stable après la validation manuelle de l'environnement protégé.

**Architecture :**
- **Fichiers du projet** : `SECURITY.md`, `CONTRIBUTING.md`, `.github/ISSUE_TEMPLATE/{bug.yml,avis.yml,traduction.yml,
  config.yml}`, `.github/pull_request_template.md`.
- **Site** : sources `docs/site/` (Markdown, gabarits, `config.toml`), générateur **Zola** (MIT, binaire unique,
  version épinglée et somme vérifiée en CI) ; sortie assemblée avec les dépôts `apt/` et `rpm/` de J14a T8 sans les
  toucher ; job `.github/workflows/pages.yml`.
- **Documentation** : `docs/site/content/{fr,en}/docs/` ; pages générées par des tests « instantané » qui écrivent ou
  comparent : `crates/nyris-cli/tests/docs_cli.rs` (arbre `clap`), `crates/nyris-app/tests/docs_shortcuts.rs`
  (registre de J1 et `keymap/defaults.rs`), `crates/nyris-runtime/tests/docs_policy.rs` (clés verrouillables de
  J14p).
- **Contrôles** : `scripts/check-features.py` (relecture de `docs/features.md`), `scripts/site/downloads.py` (manifeste
  Stable vérifié par `nyris-release verify` de J14a, sommes rendues).

**Tech Stack :** Zola (MIT) en CI seulement ; Python 3 (bibliothèque standard) ; Rust 1.100.1 pour les générateurs
(tests du workspace, **aucun crate neuf** : `clap` est déjà là). Polices servies par le site : celle de l'app
(nom et licence relevés au Step 0 de T2 ; OFL ou MIT exigée).

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) : §5.16 en
entier, §5.2 (premier lancement au chemin B), §5.23 (configuration gérée), §7 point 4 et J14w, §8 en entier (§8.4 :
« Reste après v1 », §8.2 J13 : modèles de bots), §9. Plans amont : J14a (T8 dépôts sur Pages, T9 `release.yml`,
environnements `release-stable`, `docs/install/premier-lancement.md`, `nyris-release verify`, empreintes), J14e
(`issue_url`, « Envoyer un avis »), J14g et J14y (catalogues, `locales/*.review.md`, glossaire), J14h (`docs/ux-pass.md`,
RC), J14p (`Policy`, clés verrouillables), J14c (thèmes, `sanitize_theme_name`), J12g (plugins), J13 (bots).

**Sources (MIT) :** Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca` : modèles de bots
(`src/main/bots/bot-template-*.ts`, `src/main/bots/bot-template-skills/`, liste complète relevée au Step 0 de T5),
documentation d'Orca pour la forme seulement. Zola : documentation publique. Aucun code GPL lu.

**Écart avec la spec §7 :** aucun dans l'ordre (sept tâches). Précisions :
- **Générateur arrêté : Zola** (MIT ; mdBook est sous MPL-2.0, Hugo sous Apache-2.0 : la spec demande MIT). Recherche
  du site par l'index intégré de Zola, servi par le site.
- **Pages générées par des tests** (`UPDATE_DOCS=1` réécrit, sinon la CI compare) : aucun binaire de plus.

## Numéros

Aucun numéro pris (réserve de J14w : `Request` 798…799, `Response` 382, champs 600…609, inchangée). Étiquette posée :
**`v1.0.0`**.

## Global Constraints

Toutes celles de J14a, et en plus :
- **Aucune mesure d'audience, aucune ressource tierce** sur le site : ni script, ni police, ni image, ni iframe d'un
  autre domaine ; CSP du site par `<meta http-equiv>` : `default-src 'self'` ; un contrôle de la CI le vérifie dans
  la sortie.
- **Pages GitHub partagées** : le site ne supprime ni ne réécrit jamais `apt/`, `rpm/`, `nyris-archive-keyring.asc`
  ni rien de ce que `repo.sh` de J14a écrit.
- **Téléchargements** : seulement ce que dit le manifeste Stable **vérifié** ; manifeste absent ou signature fausse →
  la page dit « Téléchargements indisponibles » et la CI échoue.
- **Empreintes** des clés copiées depuis les fichiers du dépôt par un script (`keys/*.pub`, `keys.json`,
  `nyris-archive-keyring.asc`), jamais à la main ; un test compare.
- **Français d'abord**, anglais complet ; même arborescence ; une page sans traduction échoue en CI.
- **`v1.0.0`** : publiée par la CI (`release.yml` de J14a) après la validation manuelle de l'environnement
  `release-stable` par le propriétaire ; aucune étiquette posée tant qu'un plan de J14 n'est pas fusionné.

## Review Focus

1. **Une empreinte fausse dans `SECURITY.md` ou sur le site.** Une clé tournée, une faute de copie : le test des
   empreintes échoue. → T1 (`security_fingerprints_match`).
2. **Le site qui efface les dépôts Linux.** Déploiement qui remplace la branche ou l'artefact de Pages : `apt/` et
   `rpm/` présents et inchangés après le déploiement d'essai. → T2 (`pages_keeps_repos`).
3. **Une ressource tierce.** Police d'un CDN, script d'analyse, image distante dans un Markdown : la CI échoue. → T2
   (`site_no_third_party`).
4. **Une case oubliée.** Ligne de `docs/features.md` du périmètre de J14 ni cochée ni annotée « Reste après v1 (J14
   §8.4) » avec sa raison : `check-features.py` échoue. → T6 (`features_all_resolved`).
5. **Une v1.0 publiée trop tôt.** Étiquette posée alors qu'un plan n'est pas fusionné, ou qu'une RC n'a pas tourné :
   la tâche 7 s'arrête. → T7 (Step 0).

---

### Task 1 : `SECURITY.md`, `CONTRIBUTING.md`, modèles d'issue, empreintes

**Files :** Create `SECURITY.md`, `CONTRIBUTING.md`, `.github/ISSUE_TEMPLATE/{bug.yml,avis.yml,traduction.yml,
config.yml}`, `.github/pull_request_template.md`, `scripts/fingerprints.py`, `scripts/tests/test_fingerprints.py` ;
Modify `crates/nyris-app/src/diagnostics/feedback.rs` (J14e : paramètre `template=avis.yml` de `issue_url`, si absent),
`LICENSE` et `THIRD_PARTY_NOTICES.md` (vérifiés, corrigés si besoin) ; Test : `test_fingerprints.py`, tests de J14e.

**Interfaces :**
- Consumes : clés publiques du dépôt (`keys/release-p256.pub` de J11i, `keys.json` de J14a, clé de secours,
  `packaging/linux/nyris-archive-keyring.asc`) ; `issue_url` (J14e) ; procédé de J14y (`glossaire.md`,
  `<code>.review.md`).
- Produces :
  - `SECURITY.md` : signaler une faille (avis de sécurité privé de GitHub, délai de réponse annoncé), versions suivies
    (dernière Stable), **empreintes** (SHA-256 de la clé publique DER) de la clé de publication Stable, Nightly, de
    fraîcheur, de secours, et de la clé OpenPGP (empreinte `gpg --fingerprint`) ; vérifier un téléchargement à la main
    (`SHA256SUMS` et sa signature par `openssl`, `.deb`/`.rpm` par `gpg`, signature Apple et Authenticode au chemin A,
    étapes du chemin B) ;
  - `fingerprints.py` : calcule les empreintes depuis les fichiers et réécrit le bloc balisé de `SECURITY.md` et de la
    page « Sécurité » du site ; `--check` en CI ;
  - `CONTRIBUTING.md` : construire, tester (règles de charge : `nice`, `-j 3`), style des commits, licences admises,
    **traductions** (glossaire, `extract.py`, `check.py`, relire une langue et vider son `review.md`), documentation ;
  - modèles : `bug.yml` (version, OS, étapes), `avis.yml` (rempli par « Envoyer un avis » : titre et corps passés par
    `ScrubText`), `traduction.yml`, `config.yml` (liens vers `SECURITY.md` pour une faille).
- [ ] **Step 1 : tests rouges** : `security_fingerprints_match` (`fingerprints.py --check`) ;
  `feedback_url_uses_template` (J14e).
- [ ] **Step 2 :** `nice -n 10 python3 -I scripts/tests/test_fingerprints.py` et `nice -n 10 cargo test -j 3 -p
  nyris-app -- --test-threads=3 feedback_url` → FAIL.
- [ ] **Step 3 :** écrire les fichiers et le script.
- [ ] **Step 4 :** mêmes commandes → PASS.
- [ ] **Step 5 :** commit « projet : SECURITY.md, CONTRIBUTING.md, modèles d'issue, empreintes ».

### Task 2 : site statique et GitHub Pages

**Files :** Create `docs/site/{config.toml,templates/,sass/,static/fonts/,content/{fr,en}/_index.md,content/{fr,en}/
{telechargements,confidentialite,notes}.md}`, `scripts/site/{downloads.py,assemble.sh,check_no_third_party.py}`,
`.github/workflows/pages.yml` ; Test : `scripts/site/tests/`, job `pages` en mode essai.

**Interfaces :**
- Consumes : manifeste du canal Stable (publication glissante `channel-stable`, J14a) et `nyris-release verify` ;
  mise en page des Pages de J14a T8 (branche ou artefact, relevée au Step 0) ; `docs/install/premier-lancement.md`
  (J14a).
- Produces :
  - site Zola, français par défaut (`/`) et anglais (`/en/`), sélecteur de langue ; direction Atelier, accent
    `#e0a458`, clair et sombre, police servie par le site ;
  - `downloads.py` : télécharge le manifeste Stable et sa signature, les vérifie, écrit `data/downloads.json` (OS,
    architecture, URL, taille, SHA-256, chemin A ou B) ; la page Téléchargements affiche les sommes, les dépôts `apt`
    et `dnf`, le tap Homebrew, et les étapes du premier lancement au chemin B (texte de J14a) ;
  - `assemble.sh` : sortie de Zola dans `public/`, puis fusion dans l'arbre des Pages **en conservant** `apt/`, `rpm/`
    et la clé ; refus si la sortie de Zola contient un de ces chemins ;
  - `check_no_third_party.py` : parcourt le HTML et le CSS produits ; toute URL absolue vers un autre hôte dans `src`,
    `href` de feuille, `@import`, `url(` → échec ; liens sortants simples (`<a href>`) admis ;
  - `pages.yml` : sur la branche principale et à chaque publication Stable ; Zola téléchargé à une version épinglée,
    somme vérifiée.
- [ ] **Step 0 :** comment J14a T8 publie les Pages (branche `gh-pages` ou artefact `actions/deploy-pages`) ; la
  police de l'app et sa licence ; version de Zola et sa somme ; notés.
- [ ] **Step 1 : tests rouges** : `downloads_manifest_verified` (manifeste d'essai signé par la clé de test ;
  signature fausse → échec) ; `pages_keeps_repos` (arbre d'essai avec `apt/` et `rpm/` → intacts après
  `assemble.sh`) ; `site_no_third_party` (page piégée avec une police d'un CDN → échec).
- [ ] **Step 2 :** `nice -n 10 python3 -I -m unittest discover scripts/site/tests` → FAIL.
- [ ] **Step 3 :** implémenter ; construction locale par `nice -n 10 zola build` (une fois).
- [ ] **Step 4 :** même commande → PASS ; job `pages` en essai vert.
- [ ] **Step 5 :** commit « site : site statique, téléchargements vérifiés, GitHub Pages ».

### Task 3 : documentation française

**Files :** Create `docs/site/content/fr/docs/{_index.md,prise-en-main.md,migration-orca.md,app/*.md,protocole.md,
agents.md,mcp.md,interface-web.md,dictee.md,serveurs-de-langage.md,telephones.md,notifications-apns.md,
plugins.md,confidentialite.md}` ; Test : liens vérifiés (T2 : `check_links.py` ajouté ici).

**Interfaces :**
- Consumes : specs et plans de J1 à J14 ; reports de documentation (J14a premier lancement, J14s dictée, J14v APNs,
  J14x serveurs de langage, J14y traductions, J14z interface web et OAuth) ; captures de J14h.
- Produces :
  - prise en main (installer, premier lancement aux chemins A et B, premier espace, premier agent) ; migration depuis
    Orca (J14d) ; une page par page de l'app (Réglages compris, une section par `PageId`) ; protocole et capacités
    (liste générée depuis `CAPABILITIES`, en T5) ; MCP (`mcp serve|exec|connect|env`, `/mcp` avec OAuth et la fenêtre
    « Connecter un agent ») ; interface web (`nyris web serve`, `tailscale serve`, ce que voit le relais) ; dictée et
    lecture ; serveurs de langage (installation par langage, confiance du dépôt) ; téléphones (appairage, Android,
    iOS, AltStore, TestFlight) ; notifications APNs (compte payant, clé `.p8`, relais sous Windows) ; plugins ;
    confidentialité (texte de J14e) ;
  - `scripts/site/check_links.py` : liens internes et ancres valides.
- [ ] **Step 1 : test rouge** : `check_links.py` sur l'arborescence attendue (pages absentes) → FAIL.
- [ ] **Step 2 :** écrire les pages.
- [ ] **Step 3 :** `nice -n 10 python3 -I scripts/site/check_links.py docs/site/content/fr` → PASS.
- [ ] **Step 4 :** relecture par un sous-agent (« la page répond-elle à la question d'un nouvel utilisateur ? ») et
  corrections.
- [ ] **Step 5 :** commit « documentation : version française ».

### Task 4 : documentation anglaise

**Files :** Create `docs/site/content/en/docs/` (même arborescence, noms anglais par `slug`) ; Modify
`scripts/site/check_links.py` (parité) ; Test : `check_links.py --parity`.

**Interfaces :**
- Consumes : T3.
- Produces : chaque page française a sa page anglaise (même `id` dans l'en-tête) ; `--parity` échoue sur une page sans
  pendant.
- [ ] **Step 1 : test rouge** : `check_links.py --parity` → FAIL.
- [ ] **Step 2 :** traduire.
- [ ] **Step 3 :** `nice -n 10 python3 -I scripts/site/check_links.py --parity docs/site/content` → PASS.
- [ ] **Step 4 :** construction Zola locale une fois.
- [ ] **Step 5 :** commit « documentation : version anglaise ».

### Task 5 : pages générées (CLI, raccourcis), configuration gérée, sécurité, recettes de bots, thèmes

**Files :** Create `crates/nyris-cli/tests/docs_cli.rs`, `crates/nyris-app/tests/docs_shortcuts.rs`,
`crates/nyris-runtime/tests/docs_policy.rs`, `crates/nyris-daemon/tests/docs_capabilities.rs`,
`docs/site/content/{fr,en}/docs/{cli,raccourcis,configuration-geree,capacites}/` (générés),
`docs/site/content/{fr,en}/docs/{securite,modele-de-menace,themes}.md`,
`docs/site/content/{fr,en}/docs/recettes-bots/*.md` ; Test : les quatre tests de génération.

**Interfaces :**
- Consumes : `Command` de `clap` (CLI), registre des commandes et `keymap/defaults.rs` (J1, raccourcis par OS),
  `Policy` et clés verrouillables (J14p), `CAPABILITIES` (`daemon.proto`), thèmes (J14c), bots (J13).
- Produces :
  - `docs_cli.rs` : une page par sous-commande (usage, options, codes de sortie de `exit_for`) en français et en
    anglais (aides des catalogues de la CLI) ; `UPDATE_DOCS=1` écrit, sinon compare ;
  - `docs_shortcuts.rs` : tableau par OS (macOS, Windows, Linux), par domaine ; `docs_policy.rs` : clés, types,
    exemples `.mobileconfig`, registre Windows, `/etc/nyris/policy.json` ; `docs_capabilities.rs` : capacités et
    leur plan ;
  - sécurité et modèle de menace : résumés de J8 (consentement, accès complet), J10 (orchestration), J11 (lien, portées,
    relais), J13 (bots, contenu non fiable), J14 (coffre, mises à jour, OAuth, interface web), avec les décisions et les
    écarts du §8.5 ;
  - recettes de bots : une page par modèle d'Orca non repris par J13 (relevés au Step 0), réécrite pour Nyris
    (consigne, planning, outils, qui peut demander), créditée « d'après Orca (MIT) » ;
  - publier un thème (format de J14c, `sanitize_theme_name`, contraste) ; plugins (J12g, catalogues).
- [ ] **Step 0 :** liste des 24 modèles d'Orca (fichiers et noms) et de ceux que J13 a repris ; notée au rapport.
- [ ] **Step 1 : tests rouges** : `docs_cli_up_to_date`, `docs_shortcuts_up_to_date`, `docs_policy_up_to_date`,
  `docs_capabilities_up_to_date` (pages absentes) → FAIL.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-cli -p nyris-app -p nyris-runtime -p nyris-daemon --
  --test-threads=3 docs_` → FAIL ; puis `UPDATE_DOCS=1` même commande.
- [ ] **Step 3 :** écrire les pages rédigées (sécurité, menace, recettes, thèmes) en français et en anglais.
- [ ] **Step 4 :** même commande sans `UPDATE_DOCS` → PASS ; `check_links.py --parity` → PASS.
- [ ] **Step 5 :** commit « documentation : pages générées, configuration gérée, sécurité, recettes de bots, thèmes ».

### Task 6 : relecture de `docs/features.md` et notes de la 1.0

> **Amendement (pré-vol J14, C17)** : les notes du §8.3 des lignes 800 et 801 (et 694 si J14v ne l'a pas fait) sont
> écrites ici avant `features_all_resolved`.

**Files :** Create `scripts/check-features.py`, `scripts/tests/test_check_features.py`,
`docs/site/content/{fr,en}/notes/1.0.0.md`, `docs/release/notes-1.0.0.md` ; Modify `docs/features.md`,
`.github/workflows/ci.yml` (job `features`) ; Test : `test_check_features.py`, job `features`.

**Interfaces :**
- Consumes : `docs/features.md` ; §8 de la spec (listes des lignes de J14, §8.3, §8.4).
- Produces :
  - `check-features.py` : pour chaque ligne du périmètre de J14 (liste tirée du §8, numéros relevés par le texte,
    pas par la position) : `[x]`, ou `[ ]` annotée « Reste après v1 (J14 §8.4) — <raison> », ou une note du §8.3 ;
    toute autre ligne `[ ]` ou `[~]` → échec avec la liste ; les lignes `[cloud]` du §8.4 restent ouvertes et
    annotées ;
  - notes de la 1.0 : ce qui est fait (par domaine), ce qui reste après v1 (§8.4 mot pour mot : client hébergé par un
    tiers, liens d'invité, fiche App Store, production du Play Store, `homebrew/cask`), chemins A et B, migration
    depuis Orca, remerciements (Orca, T3Code, licences).
- [ ] **Step 1 : tests rouges** : `features_all_resolved` (fichier d'essai avec une ligne oubliée → échec ; une ligne
  annotée → succès) ; job `features` sur le vrai fichier → liste des lignes restantes.
- [ ] **Step 2 :** `nice -n 10 python3 -I scripts/tests/test_check_features.py` → FAIL.
- [ ] **Step 3 :** implémenter ; corriger `docs/features.md` ligne par ligne (une ligne non faite par son plan est
  rapportée au coordinateur, jamais cochée ici) ; écrire les notes.
- [ ] **Step 4 :** `nice -n 10 python3 -I scripts/check-features.py docs/features.md` → PASS.
- [ ] **Step 5 :** commit « features.md : relecture de la 1.0, notes de publication ».

### Task 7 : publication `v1.0.0`

**Files :** Modify `docs/release/README.md` (section « Publier la 1.0 »), `CHANGELOG.md` s'il existe ; aucune
modification de code ; Test : la suite complète, la CI de publication.

**Interfaces :**
- Consumes : `release.yml` de J14a (étiquette `v*`, environnement `release-stable`, canaux glissants) ; RC de chaque
  plan (J14h) ; `check-features.py`.
- Produces : étiquette annotée `v1.0.0` ; publication Stable par la CI après validation manuelle ; site redéployé
  (téléchargements 1.0).
- [ ] **Step 0 (arrêt si un point manque) :** les 25 autres plans de J14 sont fusionnés (`git log --oneline
  j3-projets` : commit final de chacun) ; la dernière RC est sur le canal `rc` depuis au moins 7 jours sans retour
  arrière automatique signalé (journal de J14b) ; aucune issue ouverte étiquetée `v1-bloquant` ; `check-features.py`
  vert ; empreintes vérifiées (T1).
- [ ] **Step 1 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (une fois) ; clippy du workspace ; clippy Windows
  du démon ; CI de la branche principale verte.
- [ ] **Step 2 :** `git tag -a v1.0.0 -m "Nyris 1.0.0"` sur le commit validé, poussée.
- [ ] **Step 3 :** **action du propriétaire** : validation de l'environnement `release-stable` dans GitHub ; la CI
  signe, publie, déplace `channel-stable` et `channel-rc`, met à jour les dépôts `apt`/`dnf` et le tap.
- [ ] **Step 4 :** vérification après publication : une installation Stable de la RC précédente reçoit la 1.0 par le
  programme de mise à jour (machine du propriétaire) ; le site affiche la 1.0 et ses sommes.
- [ ] **Step 5 :** commit « publication : Nyris 1.0.0 » (documentation de la publication seulement).

## `docs/features.md` : lignes de J14w

| Ligne (texte) | Tâche | Après J14w |
|---|---|---|
| 789 site, documentation, dépôt public MIT | T1–T5 | `[x]` |
| Modèles de bots (J13, « avec la documentation de J14 ») | T5 | note « recettes de bots dans la documentation » |
| Toutes les lignes de J14 | T6 | `[x]` ou annotées « Reste après v1 (J14 §8.4) » |

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Relecture humaine des neuf langues (vider `locales/*.review.md`) | contributeurs, après v1 |
| §8.4 : client hébergé, liens d'invité, App Store, production Play Store, `homebrew/cask` | après v1 |
| Validation de `release-stable`, comptes Apple et Google, secrets de signature au chemin A | propriétaire |

## Self-review

- **Couverture** : §5.16 → fichiers du projet et empreintes (T1), site et Pages (T2), documentation FR et EN (T3, T4),
  pages générées, configuration gérée, sécurité, recettes, thèmes, plugins (T5), relecture de `features.md` (T6),
  publication (T7). §7 J14w : sept tâches dans l'ordre.
- **Gardes** : site sans tiers (T2), dépôts Linux préservés (T2), empreintes calculées (T1), v1 seulement après tous
  les plans (T7, Step 0).
- **Numéros** : aucun.
