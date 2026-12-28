# J14y — Langues supplémentaires : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** voie de parité, après **(J14v ∥ J14x)**, seul. J14y (3 tâches) part de `j3-projets` **après la fusion de
tous les plans de parité qui ajoutent des chaînes** (J14j à J14x) : ses catalogues couvrent leurs clés. Il exige J14g
(catalogues, `plural.rs`, `locale.rs`) et J14c (`search.rs`). J14z part de lui. Numéros, codes, portées et **Global
Constraints** de base : `2026-12-24-j14a-empaquetage-signature.md`.

**Goal :** l'interface de l'app, de `nyris-ui` et de la CLI existe dans les neuf autres langues d'Orca (chinois
simplifié et traditionnel, coréen, japonais, espagnol, portugais du Brésil, russe, turc, allemand), avec leurs
pluriels CLDR, un rendu CJK correct (polices de repli, coupure sans espaces) et une recherche qui gère le turc et les
largeurs pleines. Chaque traduction non relue par une personne de la langue est listée, et la page Langue le dit.

**Architecture :**
- **Catalogues** : `crates/{nyris-app,nyris-ui,nyris-cli}/locales/{zh-Hans,zh-Hant,ko,ja,es,pt-BR,ru,tr,de}.yml`, à
  côté de `fr.yml` et `en.yml` (J14g) ; `locales/<code>.review.md` à la racine du dépôt ; glossaire
  `locales/glossaire.md`.
- **Outil** : `scripts/i18n/{extract.py,check.py}` (Python 3 de la bibliothèque standard seulement) : liste des clés à
  traduire par langue, contrôle des espaces réservés et des formes plurielles ; la traduction elle-même est faite par
  l'agent qui exécute T1, clé par clé, à partir du français et de l'anglais et du glossaire. Aucun service de
  traduction en ligne, aucune clé d'API.
- **Code** : `crates/nyris-app/src/i18n/{plural.rs,locale.rs}` (J14g) étendus ; `crates/nyris-app/src/
  settings_window/search.rs` (J14c, `normalize`) ; rendu dans `crates/nyris-ui/src/text/` (repli de police et coupure,
  chemin relevé au Step 0 de T2).

**Tech Stack :** Rust 1.100.1. **Aucun crate neuf** : `rust-i18n` 4.2.4 (J14g), `unicode-normalization` (déjà au lock
par J14c ; NFKD à la place de NFD), système de texte de gpui. Python 3 (bibliothèque standard) pour les scripts.

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) : §5.35 en
entier, §5.9 (recherche des réglages), §5.33 (accessibilité), §7 J14y, §8.1 l. 794. Plans amont : J14g (catalogues,
`Plural`, `tn!`, `choose`, `catalog_*`, `i18n_lint`, réglage `ui.language`), J14c (`search.rs` : `normalize`,
`damerau_levenshtein_le1`, entrées du registre), J14h (captures des écrans principaux, grille), J1 (palette).

**Sources (MIT) :** Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca` : `src/main/i18n/`
(liste des langues, codes, idées de glossaire ; **les traductions d'Orca ne sont pas copiées** : les clés et les
phrases de Nyris diffèrent). Règles de pluriel CLDR (Unicode, licence Unicode). Aucun code GPL lu.

**Écart avec la spec §7 :** aucun (trois tâches, dans l'ordre). Précisions :
- **Apps mobiles hors de J14y** : leurs textes (`strings.xml`, `.lproj`) restent en français et en anglais ; la
  table des Reports le note.
- **Normalisation** : NFKD (compatibilité) remplace NFD dans `normalize`, ce qui ramène les largeurs pleines ; `ı` est
  ramené à `i` ; `İ` se décompose déjà en `i` + point retiré.

> **Amendement (pré-vol J14, C18)** : les apps mobiles ne sont pas hors de J14y : l'app mobile d'Orca porte les mêmes
> onze langues (`mobile/locales/`), et ni la raison (c) ni la raison (d) ne s'applique. T1 et T3 couvrent aussi
> `nyris-android` et `nyris-ios` ; la ligne « après v1 » des Reports est retirée.

## Numéros

Aucun numéro pris (réserve de J14y : `Request` 814…815, `Response` 391, champs 620…629, inchangée).

## Global Constraints

Toutes celles de J14a, et en plus :
- **Termes fixes** du glossaire (`espace`, `worktree`, `agent`, `pty-host`, `Nyris`, `Atelier`, noms de commandes et
  de fichiers, `%{…}`) jamais traduits autrement que le glossaire ne le dit ; un nom de touche suit la langue du
  système (`⌘`, `Ctrl`) sans traduction.
- **Une chaîne non relue est signalée** : chaque clé traduite par l'agent est listée dans `locales/<code>.review.md`
  jusqu'à la relecture d'une personne de la langue ; la page Langue montre « Traduction à relire, contributions
  bienvenues » tant que la liste n'est pas vide.
- **Le français et l'anglais ne bougent pas** : aucune clé ni phrase de `fr.yml` et `en.yml` modifiée par ce plan.
- **CI** : catalogues complets dans les onze langues (`catalog_keys_match`, `catalog_placeholders_match`,
  `catalog_plural_forms` étendus) ; tout plan suivant ajoute ses clés dans les onze catalogues.

## Review Focus

1. **Une traduction qui casse un espace réservé.** `%{n}` traduit, supprimé ou doublé, balise de mise en forme perdue
   : la CI échoue. → T1 (`catalog_placeholders_match` sur onze langues).
2. **Un pluriel faux.** Russe : 1, 2, 5, 11, 21, 22, 25, 111 ; japonais : une seule forme ; portugais du Brésil : 0
   et 1 au singulier ; la forme manquante échoue en CI. → T1 (`plural_cldr_cases`, `catalog_plural_forms`).
3. **Des carrés à la place des caractères.** Chinois, japonais, coréen sans police de repli sur un des trois OS :
   glyphe `.notdef` détecté. → T2 (`cjk_fallback_glyphs`).
4. **Une ligne CJK qui déborde.** Phrase sans espaces dans un bouton, un bandeau, une cellule : coupée entre
   caractères, jamais au milieu d'un groupe de graphèmes. → T2 (`cjk_line_breaks`).
5. **Une recherche qui ne trouve plus.** « İŞLEM » ↔ « işlem », « ｔｅｒｍｉｎａｌ » ↔ « terminal », mot-clé anglais
   dans une interface en japonais : trouvés ; aucun résultat français perdu. → T2 (`search_turkish_fold`,
   `search_fullwidth`, `search_english_keyword`).

---

### Task 1 : glossaire, procédé, neuf catalogues, `review.md`

> **Amendement (pré-vol J14, C18)** : même procédé et même glossaire pour les catalogues des téléphones :
> `nyris-android/app/src/main/res/values-<code>/strings.xml`, `nyris-ios` `<code>.lproj` (ou le catalogue de chaînes
> que le dépôt utilise), chacun avec son `review.md`.

**Files :** Create `locales/glossaire.md`, `locales/{zh-Hans,zh-Hant,ko,ja,es,pt-BR,ru,tr,de}.review.md`,
`scripts/i18n/{extract.py,check.py}`, `crates/{nyris-app,nyris-ui,nyris-cli}/locales/{zh-Hans,zh-Hant,ko,ja,es,pt-BR,
ru,tr,de}.yml` ; Modify `crates/nyris-app/src/i18n/{plural.rs,locale.rs,mod.rs}`, `crates/nyris-app/tests/
i18n_catalogs.rs`, la page Général (`ui.language`, note de relecture), `crates/nyris-cli/src/` (langue de la CLI,
J14g) ; Test : `i18n_catalogs.rs`, `#[cfg(test)]` de `plural.rs` et `locale.rs`.

**Interfaces :**
- Consumes : `Plural`, `category`, `tn!`, `choose`, `served` (J14g).
- Produces :
  - `plural.rs` : `pub enum Plural { One, Few, Many, Other }` ; `category(locale, n)` : `ru` → règles CLDR entières
    (`one` : n mod 10 = 1 et n mod 100 ≠ 11 ; `few` : n mod 10 ∈ 2..4 et n mod 100 ∉ 12..14 ; `many` : le reste) ;
    `zh-Hans`, `zh-Hant`, `ja`, `ko` → `Other` toujours ; `pt-BR` → `One` pour 0 et 1 ; `fr` inchangé ; `en`, `es`,
    `de`, `tr` → `One` pour 1 ; `pub fn required_forms(locale) -> &'static [Plural]` ; `tn!` choisit `.few` et
    `.many` quand la langue les a ;
  - `locale.rs` : `served` = les onze codes ; `choose` : `zh-CN`, `zh-SG`, `zh-Hans-*` → `zh-Hans` ; `zh-TW`, `zh-HK`,
    `zh-MO`, `zh-Hant-*` → `zh-Hant` ; `pt-BR` et `pt` → `pt-BR` ;
  - `extract.py <code>` : écrit la liste des clés manquantes d'une langue (clé, français, anglais, note du glossaire) ;
    `check.py` : espaces réservés, formes plurielles par `required_forms` (table copiée, testée contre la sortie de
    `plural.rs` par un test Rust qui lit le même fichier JSON `locales/plural-forms.json`), clés en trop ;
  - procédé (en tête de `glossaire.md`) : pour chaque langue, `extract.py`, traduction par l'agent, `check.py`, puis
    chaque clé écrite dans `<code>.review.md` (« non relue ») ; une personne de la langue retire les lignes qu'elle a
    relues ;
  - page Général : « Langue de l'interface » liste les onze langues dans leur propre nom (« 简体中文 », « 日本語 »,
    « Türkçe »…) ; note « Traduction à relire, contributions bienvenues » avec un lien vers `CONTRIBUTING.md` (J14w)
    quand `<code>.review.md` n'est pas vide (le nombre de lignes est compilé au build par `build.rs`).
- [ ] **Step 0 :** relever les clés des catalogues `fr` et `en` (nombre par crate, noté au rapport) ; formes de
  `rust-i18n` 4.2.4 pour un code à sous-étiquette (`zh-Hans`, `pt-BR`) : nom de fichier et `set_locale` ; noté.
- [ ] **Step 1 : tests rouges** : `plural_cldr_cases` (table ci-dessus, dont ru 1/2/5/11/21/22/25/111) ;
  `required_forms_match_json` ; `choose_chinese_variants` ; `choose_portuguese` ; `catalog_keys_match`,
  `catalog_placeholders_match`, `catalog_plural_forms` étendus aux onze langues ; `review_note_shown_when_pending`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-ui -p nyris-cli -- --test-threads=3 plural_
  required_forms choose_ catalog_ review_note` → FAIL.
- [ ] **Step 3 :** implémenter `plural.rs`, `locale.rs`, les scripts ; puis, langue par langue, `python3 -I
  scripts/i18n/extract.py <code>`, traduction, `python3 -I scripts/i18n/check.py <code>`, `review.md` ; un commit par
  langue (« langues : <nom> »).
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « langues : glossaire, pluriels CLDR, neuf catalogues à relire ».

### Task 2 : rendu CJK et recherche (turc, largeurs pleines)

**Files :** Modify `crates/nyris-ui/src/text/` (repli de police, coupure ; fichiers relevés au Step 0),
`crates/nyris-app/src/settings_window/search.rs` (J14c), la palette (J1, fonction de correspondance), `crates/nyris-ui/
tests/text_cjk.rs` (neuf) ; Test : `text_cjk.rs`, `#[cfg(test)]` de `search.rs`, fenêtres headless.

**Interfaces :**
- Consumes : système de texte de gpui (repli de police, `LineWrapper`) ; `normalize`, index du registre (J14c).
- Produces :
  - repli : liste de familles par script, essayée dans l'ordre : macOS `PingFang SC|TC`, `Hiragino Sans`, `Apple SD
    Gothic Neo` ; Windows `Microsoft YaHei`, `Microsoft JhengHei`, `Yu Gothic UI`, `Malgun Gothic` ; Linux `Noto Sans
    CJK SC|TC|JP|KR`, puis la police par défaut de fontconfig ; choisie selon la langue de l'interface pour les
    caractères Han partagés (un texte japonais ne prend pas une forme chinoise) ; absente → la page Langue dit « Police
    CJK manquante : installez Noto CJK » (Linux) ;
  - coupure : `pub fn break_opportunities(s: &str) -> Vec<usize>` (pur) : après chaque graphème Han, Hiragana,
    Katakana, Hangul, sauf avant une ponctuation de fin (`。`, `、`, `」`, `）`, `！`, `？`) et après une ponctuation
    d'ouverture (règle *kinsoku* minimale) ; utilisé par le texte des vues quand `LineWrapper` de gpui ne coupe pas
    déjà (Step 0) ;
  - `normalize` : NFKD, marques retirées, minuscules, `ı` → `i` ; l'index des réglages et de la palette garde deux
    textes par entrée : langue de l'interface et anglais (`t!(clé, locale = "en")`), une requête trouve l'un ou l'autre.
- [ ] **Step 0 :** comportement de gpui sur une phrase CJK sans espaces (coupure ? repli de police par défaut ?) ;
  noté au rapport avec la décision (fonction ci-dessus branchée ou non).
- [ ] **Step 1 : tests rouges** : `cjk_fallback_glyphs` (aucun `.notdef` pour un échantillon des quatre écritures, CI
  des trois OS) ; `cjk_line_breaks` (largeur étroite : coupure entre caractères, jamais avant `。`) ;
  `han_font_follows_ui_language` ; `search_turkish_fold` ; `search_fullwidth` ; `search_english_keyword` ;
  `search_french_unchanged` (tests de J14c sans changement d'attendu).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-ui -p nyris-app -- --test-threads=3 cjk_ han_font search_` →
  FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « langues : polices CJK, coupure sans espaces, recherche turque et pleine largeur ».

### Task 3 : captures par langue, catalogues complets en CI, `features.md`

> **Amendement (pré-vol J14, C18)** : le contrôle « catalogue complet » entre aussi dans la CI de `nyris-android` et
> de `nyris-ios`.

**Files :** Create `scripts/i18n/screenshots.sh` ; Modify `.github/workflows/ci.yml` (job `catalogs` sur onze langues,
job `screenshots-i18n` manuel), `docs/ux-pass.md`, `docs/features.md`, `CONTRIBUTING.md` s'il existe (sinon report à
J14w) ; Test : la suite complète.

**Interfaces :**
- Consumes : captures headless de J14h (écrans principaux) ; T1, T2.
- Produces :
  - `screenshots.sh <code>` : lance la capture headless des écrans principaux de J14h avec `ui.language = <code>`, une
    page à la fois, pause d'une seconde entre deux ; images dans `target/i18n-shots/<code>/` (non committées) ;
  - job CI `screenshots-i18n` (déclenché à la main) : les onze langues, artefacts gardés 14 jours ; la revue à la main
    contre les coupures et les débordements est notée par langue dans `docs/ux-pass.md` (« relu le … : rien » ou la
    liste des écrans corrigés) ;
  - job `catalogs` bloquant : `catalog_*`, `i18n_lint`, `check.py` pour les neuf langues.
- [ ] **Step 1 :** captures des onze langues (CI, une fois) ; débordements corrigés par des clés plus courtes ou des
  mises en page souples, jamais en modifiant `fr` ou `en`.
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (suite complète, une fois) ; clippy du workspace.
- [ ] **Step 3 :** `docs/features.md` : l. 794 cochée (« onze langues ; neuf à relire, listées dans
  `locales/*.review.md` ») ; publication RC.
- [ ] **Step 4 :** commit « langues : captures par langue, catalogues complets en CI, features.md ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Toute chaîne neuve dans les onze catalogues (CI bloquante) | J14z, J14w |
| Section « Traductions » de `CONTRIBUTING.md` (procédé, `review.md`, glossaire) | J14w |
| Textes des apps Android et iOS dans les neuf langues | J14y T1, T3 (Amendement (pré-vol J14, C18) : la ligne « après v1 » est retirée) |

## Self-review

- **Couverture** : §5.35 → neuf langues et procédé (T1), pluriels CLDR (T1), rendu CJK et coupure (T2), recherche
  turque, pleine largeur et anglaise (T2), catalogues complets et captures (T3).
- **Types** : `Plural { One, Few, Many, Other }`, `required_forms` (T1) ; `break_opportunities` (T2).
- **Numéros** : aucun.
