# J14i — Langues et correcteur : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** dernier plan de la chaîne de sortie avant J14o (spec §10.1). Part de J14e, J14g et J14h fusionnés (leurs
chaînes sont stables) ; J14a à J14d aussi. Après lui, chaque plan de parité écrit ses textes directement au catalogue
(`no_literal_ui_strings`). **Aucun numéro de protocole, aucune migration.**

**Portées (réconciliation du 2026-12-28, spec §15.1).** Chaque tâche de ce plan qui ajoute une requête (ou une variante
d'une requête existante) ajoute au même commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc
`// J14I`), selon la table du §15.1 de la spec, avec sa ligne de `scope_rule_exhaustive`.

**Goal :** « toute l'interface de l'app et les messages humains de la CLI viennent d'un catalogue dont le français est la
source ; l'anglais et les neuf autres langues d'Orca sont livrés ; un plugin peut ajouter une langue ; le correcteur du
système souligne le composer, les messages de commit et l'éditeur Markdown » (spec §5.15, R20).

**Architecture :**
- **Catalogues** : `crates/{nyris-app,nyris-ui,nyris-cli}/locales/{fr,en,zh-Hans,zh-Hant,ko,ja,es,pt-BR,ru,tr,de}.yml` ;
  `rust-i18n` 4.2 (au lock par gpui-kit) par `i18n!` dans chaque crate.
- **Runtime** : `crates/nyris-runtime/src/i18n/{mod.rs,plural.rs,locale.rs,error_text.rs}` (choix de la langue, table
  CLDR maison des pluriels, formats de dates et nombres par langue, codes d'erreur du démon → textes).
- **App** : extraction de toutes les chaînes (`crates/nyris-app/src/**`), `nyris-ui` (libellés des composants maison),
  correcteur `crates/nyris-app/src/spell/{mod.rs,macos.rs,windows.rs,linux.rs}` ; paquets de langue des plugins (J8e) ;
  réglage `general.language`.
- **CLI** : messages humains de `nyris-cli` au catalogue (langue par `LC_ALL` / `LC_MESSAGES` / `LANG`, puis le réglage).
- **Outils de contrôle** : `crates/nyris-i18n-check` (binaire de test, jamais livré) : clés communes, littéraux hors
  catalogue, pseudo-langue.

**Tech Stack :** Rust 1.100.1, gpui `=0.3.0`, gpui-kit `1.0.0` (trait `SpellChecker` de gpui-base, J9 §8),
`rust-i18n` 4.2.4, `syn` (au lock par les macros ; pour le contrôle des littéraux), **crate neuf `spellbook`**
(MPL-2.0, non modifié, Linux seulement, licence vérifiée et notée), `objc2-app-kit` 0.3 (`NSSpellChecker`), `windows`
0.62 (`ISpellCheckerFactory`). Aucun autre crate.

**Spec :** §2 objectif 9 ; §3.5 (SCOWL non livré) ; §3.6 (« catalogue `fr` source après J14i ») ; §5.15 en entier ;
§5.2 (registre : `title_key`, `description_key`, `keywords_key`) ; §7 (langue donnée à AccessKit) ; §9
(`catalogs_have_same_keys`, `no_literal_ui_strings`) ; §11.1 l. 788, 794 ; §11.2 (J7 §8 l. 368, J9 §8 l. 520, J8 §8
l. 434) ; §12 Rulings 35, 36 ; §14 R20.

**Sources (MIT) :** Orca `aa011193` : `src/main/i18n/` (liste des onze langues et leurs codes, repli sur l'anglais).
Règles de pluriel : CLDR (Unicode License, données de règles réécrites en table, notice citée). Aucun dictionnaire
livré.

## Carte du parallélisme

Ordre : **1 → 2 → 3 → 4 → 5 → 6 → (7 ∥ 8) → 9 → 10**. L'extraction (3, 4, 5) touche beaucoup de fichiers de l'app : un
seul agent, crate par crate, un commit par dossier de `src/`.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | runtime | 1, 2 | `nyris-runtime/src/i18n/*` |
| 2 | outils | 3 | `crates/nyris-i18n-check/*` |
| 3 | app, ui, CLI | 4, 5, 6 | `nyris-{app,ui,cli}/{locales/*,src/**}`, registre (J14a) |
| 4 | traduction | 7 | `locales/*.yml` des neuf langues |
| 4 | app | 8 | `nyris-app/src/spell/*`, composer (J7), commit (J5), Markdown (J9d) |
| 5 | app | 9 | paquets de langue (J8e) |
| 6 | seule | 10 | bout en bout, notices, `features.md` |

## Global Constraints

- « le **français est la langue source** » ; « Langue : réglage `general.language` (`système` par défaut : celle du système
  si elle est servie, sinon l'anglais) » ; « Pluriels par les règles CLDR du catalogue ; dates et nombres au format de la
  langue ».
- R20 : « clés `_one` / `_few` / `_many` / `_other` choisies par une fonction maison `plural_category(lang, n)` écrite
  d'après les règles CLDR des onze langues (table dans le code, testée) » ; dates : « format par langue tenu dans le
  catalogue ».
- « le démon ne traduit pas ; il rend des codes » : `Error.code` + arguments ; l'app et la CLI traduisent ; un code
  inconnu → texte anglais générique avec le code.
- Les neuf autres langues : « traduites depuis le français et l'anglais par un agent, relues par une seconde passe
  d'agent qui compare sens et longueur, marquées « traduction relue par machine » dans Général, corrections bienvenues
  (`CONTRIBUTING.md`) ».
- Paquets de langue : « une langue absente du cœur devient choisissable ; une clé manquante retombe sur l'anglais ; une
  clé inconnue est ignorée et listée dans le journal ».
- Correcteur : « jamais dans le terminal ni dans le code (commentaires et chaînes : réglage désactivé par défaut,
  J14l) » ; « aucun dictionnaire livré » ; désactivable.
- Textes d'interface : rien ne change de sens à l'extraction (le texte français reste identique, octet pour octet) ;
  tailles par `zoom::scaled` (la pseudo-langue vérifie les coupures).
- Portes de J14a ; porte Windows (tâche 8) ; tests de l'app sans tête ; aucun réseau.

## Review Focus

1. **Aucune chaîne d'interface hors catalogue** après J14i, dans l'app, `nyris-ui` et les messages humains de la CLI. →
   tâche 3 (`no_literal_ui_strings`).
2. **Chaque clé existe dans chaque langue livrée**, et les arguments (`%{n}`) sont les mêmes. → tâche 3
   (`catalogs_have_same_keys`, `catalogs_same_placeholders`).
3. **Les pluriels sont justes** pour le russe (`one`, `few`, `many`, `other`), le français (`0` et `1` au singulier), le
   japonais et le chinois (une seule forme). → tâche 2 (`plural_category_*`).
4. **La pseudo-langue ne coupe aucun texte critique** (boutons, titres de page, bandeaux). → tâche 6
   (`pseudo_locale_no_truncation`).
5. **Le correcteur ne s'active jamais dans le terminal ni dans le code.** → tâche 8 (`spell_never_in_terminal_or_code`).

---

### Task 1 : choix de la langue, formats, codes d'erreur

**Files :** Create `crates/nyris-runtime/src/i18n/{mod.rs,locale.rs,error_text.rs}` ; Modify
`crates/nyris-runtime/src/lib.rs` ; Test : `#[cfg(test)]`.

**Interfaces :**
- Produces : `pub const SHIPPED: &[&str] = &["fr", "en", "zh-Hans", "zh-Hant", "ko", "ja", "es", "pt-BR", "ru", "tr",
  "de"]` ; `pub fn system_locale() -> Option<String>` (macOS `CFLocaleCopyPreferredLanguages`, Windows
  `GetUserPreferredUILanguages`, Unix `LC_ALL`/`LC_MESSAGES`/`LANG`) ; `pub fn resolve(setting: &str, system:
  Option<&str>, available: &[String]) -> String` (`système` → correspondance exacte, puis langue seule, `zh-TW`/`zh-HK` →
  `zh-Hant`, `zh-CN`/`zh-SG` → `zh-Hans`, `pt` → `pt-BR`, sinon `en`) ; `pub fn format_date(lang, ms) -> String`,
  `format_number(lang, f64)` (formes lues au catalogue : clés `format.date`, `format.decimal_sep`, `format.group_sep`) ;
  `error_text.rs` : `pub fn error_text(lang, code: &str, args: &Map) -> String` (clé `error.<code>` du catalogue ;
  inconnue → « Erreur : <code> » en anglais).
- [ ] **Step 1 : tests rouges** : `resolve_exact`, `resolve_language_only`, `resolve_chinese_variants`,
  `resolve_falls_back_to_english`, `format_number_fr_uses_narrow_nbsp`, `error_text_unknown_code`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -- --test-threads=3 resolve_ format_number error_text` →
  FAIL. **Step 3–4 :** implémenter ; → PASS ; portes. **Step 5 :** commit « i18n : langue, formats, codes d'erreur ».

### Task 2 : pluriels CLDR maison (R20)

**Files :** Create `crates/nyris-runtime/src/i18n/plural.rs` ; Test : `#[cfg(test)]`.

**Interfaces :** `pub enum PluralCategory { Zero, One, Two, Few, Many, Other }` ; `pub fn plural_category(lang: &str, n:
f64) -> PluralCategory` (règles cardinales CLDR des onze langues, réécrites en `match` : `fr` (`i = 0,1` → `one`,
`many` pour les grands multiples d'un million), `en`, `es`, `de`, `pt-BR`, `tr` (`one`/`other`), `ru` (`one`, `few`,
`many`, `other` selon `i % 10` et `i % 100`), `ja`, `ko`, `zh-Hans`, `zh-Hant` (`other` seul)) ; `pub fn t_plural(key,
n, args)` : choisit `<key>_<catégorie>`, repli `<key>_other`, puis `<key>`.
- [ ] **Step 1 : tests rouges** : `plural_category_fr` (0, 1, 1.5 → `one` ; 2 → `other`) ; `plural_category_ru` (1, 2,
  5, 11, 21, 22, 25, 1.5 → `one`, `few`, `many`, `many`, `one`, `few`, `many`, `other`) ; `plural_category_cjk` ;
  `plural_category_tr_en_es_de_pt` ; `t_plural_falls_back_to_other`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS ; portes. **Step 5 :** commit « i18n : pluriels CLDR ».

### Task 3 : outil de contrôle (clés communes, littéraux, pseudo-langue)

**Files :** Create `crates/nyris-i18n-check/{Cargo.toml,src/main.rs,tests/catalogs.rs}` (membre du workspace,
`publish = false`) ; Test : `tests/catalogs.rs`.

**Interfaces :**
- Produces : `nyris-i18n-check keys` (toutes les langues de `SHIPPED` ont les mêmes clés que `fr.yml`, mêmes arguments
  `%{…}` ; clés `_one`… comptées par famille selon la langue) ; `nyris-i18n-check literals` (analyse `syn` de
  `crates/nyris-app/src`, `crates/nyris-ui/src`, `crates/nyris-cli/src` : chaîne littérale passée à une liste close de
  fonctions et méthodes qui prennent un libellé — `Button::new`, `.label(`, `.tooltip(`, `.placeholder(`, `show_toast`,
  `Notification::new`, `SharedString::from` en position d'enfant d'élément, `println!`/`eprintln!` de la CLI hors
  `--json` — liste écrite dans `src/main.rs`, revue à chaque ajout de composant ; exceptions : `#[allow_literal]` par
  commentaire `// i18n: littéral admis (<raison>)` sur la ligne) ; `nyris-i18n-check pseudo` (écrit `locales/
  xx-pseudo.yml` : chaque texte allongé de 40 %, accents ajoutés, crochets `⟦…⟧`) ;
  - tests : `catalogs_have_same_keys`, `catalogs_same_placeholders`, `no_literal_ui_strings` (lancés par `cargo test`,
    donc par la CI).
- [ ] **Step 1 : tests rouges** : les trois ci-dessus (ils échouent tant que l'extraction n'est pas faite : la tâche
  marque `no_literal_ui_strings` `#[ignore]` jusqu'à la tâche 5, puis l'active — écrit dans le commit) ;
  `literal_exception_needs_reason`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-i18n-check` → FAIL. **Step 3–4 :** implémenter ; → PASS (hors
  `no_literal_ui_strings`) ; portes. **Step 5 :** commit « i18n : outil de contrôle ».

### Task 4 : extraction — `nyris-ui`, registre des réglages, CLI

**Files :** Create `crates/nyris-ui/locales/{fr,en}.yml`, `crates/nyris-cli/locales/{fr,en}.yml` ; Modify
`crates/nyris-ui/src/**`, `crates/nyris-cli/src/**`, `crates/nyris-app/src/settings_registry.rs` (table `FR_LABELS` de
J14a déplacée au catalogue `settings.<id>.title|description|keywords`) ; Test : tests existants inchangés.

**Interfaces :** `rust_i18n::i18n!("locales", fallback = "en")` dans chaque crate ; `t!("…")` ; clés stables par
domaine (`settings.updates.mode.notify`, `cli.update.status.available`) ; mots-clés des réglages dans les deux langues
(« proxy » dans `keywords` de `fr` aussi) ; CLI : `nyris_runtime::i18n::resolve` au démarrage, `--json` jamais traduit.
- [ ] **Step 1 : tests rouges** : `cli_messages_follow_lang` (`LANG=en_US.UTF-8` → anglais ; `fr_FR` → français) ;
  `cli_json_never_translated` ; `registry_labels_from_catalog` ; `settings_search_finds_english_keyword_in_french`.
- [ ] **Step 2–4 :** → FAIL ; extraire ; → PASS ; tests existants verts sans changement de texte français. **Step 5 :**
  commit par crate « i18n : extraction de nyris-ui », « … du registre », « … de la CLI ».

### Task 5 : extraction — `nyris-app`

**Files :** Create `crates/nyris-app/locales/{fr,en}.yml` ; Modify `crates/nyris-app/src/**` (un commit par dossier de
`src/` : `sidebar`, `terminal`, `settings_window`, `diff`, `graph`, `review`, `palette`, `windows`, `update`, `diag`,
`lifecycle`, `vault`, `import_wizard`, fichiers racine) ; Test : tests existants.

**Interfaces :** même forme ; les textes des tests qui comparent un texte d'interface passent par `t!` (la langue des
tests est fixée à `fr` par `test_support`) ; l'anglais est écrit en même temps que l'extraction ; à la fin,
`no_literal_ui_strings` est activé (retrait de l'`#[ignore]` de la tâche 3).
- [ ] **Step 1 :** pour chaque dossier : `nyris-i18n-check literals --path crates/nyris-app/src/<dossier>` → liste
  non vide (rouge).
- [ ] **Step 2–4 :** extraire ; → liste vide ; `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3` vert.
  **Step 5 :** commit par dossier ; dernier commit « i18n : no_literal_ui_strings actif ».

### Task 6 : langue de l'interface, pseudo-langue, AccessKit

**Files :** Modify `crates/nyris-app/src/{main.rs,settings_window/*}` (page Général, entrée `general.language`),
`crates/nyris-ui/src/lib.rs` ; Test : `#[cfg(test)]`, `crates/nyris-app/tests/pseudo.rs`.

**Interfaces :** réglage `general.language` (`système` | code de `SHIPPED` | langue d'un paquet) au registre ;
changement à chaud (rechargement de la fenêtre, état gardé) ; mention « traduction relue par machine » à côté des neuf
langues ; langue passée à AccessKit (`Window` : langue du nœud racine, si gpui l'expose ; sinon noté dans l'écart) ;
pseudo-langue `xx-pseudo` choisissable seulement en build de développement ; test de rendu sans tête des écrans
principaux en pseudo-langue : aucun texte de bouton, titre de page ni bandeau tronqué (mesure de la largeur du texte
contre sa boîte).
- [ ] **Step 1 : tests rouges** : `language_switch_live` ; `machine_reviewed_note_on_nine` ;
  `pseudo_locale_no_truncation` ; `pseudo_locale_dev_only`.
- [ ] **Step 2–4 :** → FAIL ; implémenter, corriger les coupures trouvées (largeurs fixes → `zoom::scaled` ou mise en
  page souple) ; → PASS. **Step 5 :** commit « i18n : langue de l'interface et pseudo-langue ».

### Task 7 : les neuf autres langues

**Files :** Create `crates/{nyris-app,nyris-ui,nyris-cli}/locales/{zh-Hans,zh-Hant,ko,ja,es,pt-BR,ru,tr,de}.yml` ;
Modify `CONTRIBUTING.md` (section « Traductions ») ; Test : `catalogs_*`.

**Interfaces :** première passe : traduction depuis `fr.yml` et `en.yml` (contexte : clé, texte anglais, longueur) ;
seconde passe indépendante : relecture qui compare sens et longueur (> 150 % de l'anglais → raccourcir) et termes
fixes (glossaire `locales/GLOSSARY.md` : « espace » = workspace, « worktree », « agent », noms de produits jamais
traduits) ; `CONTRIBUTING.md` : comment corriger une langue, comment proposer un paquet de langue.
- [ ] **Step 1 :** `catalogs_have_same_keys` échoue pour les neuf langues absentes.
- [ ] **Step 2–4 :** écrire ; seconde passe ; `pseudo_locale_no_truncation` rejoué en `de` et `ru` (les plus longues) →
  vert. **Step 5 :** un commit par langue « i18n : <langue> ».

### Task 8 : correcteur orthographique du système

**Files :** Create `crates/nyris-app/src/spell/{mod.rs,macos.rs,windows.rs,linux.rs}` ; Modify `crates/nyris-app/
Cargo.toml` (`spellbook` sous `[target.'cfg(target_os = "linux")'.dependencies]`), le composer (J7), le champ de message
de commit (J5a), l'éditeur Markdown (J9d) ; Test : `#[cfg(test)]`.

**Interfaces :** une mise en œuvre du trait `SpellChecker` de gpui-base par OS : macOS `NSSpellChecker`
(`checkSpellingOfString:startingAt:language:…`, suggestions par `guessesForWordRange…`) ; Windows
`ISpellCheckerFactory::CreateSpellChecker(lang)` puis `Check` / `Suggest` ; Linux : `spellbook::Dictionary` chargé
depuis `/usr/share/hunspell/<lang>.{aff,dic}` ou `/usr/share/myspell/…` (aucun livré ; absent → correcteur coupé pour
cette langue, dit dans les réglages) ; réglages `spell.enabled` (défaut vrai), `spell.languages` (langues du système par
défaut), `spell.code_comments` (défaut faux, consommé par J14l2) ; activation seulement par une liste de champs
(`SpellField::{Composer, CommitMessage, MarkdownRich}`) ; « Ajouter au dictionnaire » → dictionnaire du système (macOS,
Windows) ou `<NYRIS_HOME>/spell/personal.dic` (Linux).
- [ ] **Step 1 : tests rouges** : `spell_never_in_terminal_or_code` (le terminal et l'éditeur de code ne reçoivent
  jamais de `SpellChecker`) ; `spell_linux_missing_dictionary_disabled` (dossier vide injecté) ;
  `spell_linux_checks_with_dictionary` (petit dictionnaire Hunspell de test écrit à la main) ;
  `spell_field_languages_follow_setting` ; `spell_personal_word_kept`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 spell_` → FAIL.
- [ ] **Step 3–4 :** implémenter ; → PASS ; portes ; porte Windows. **Step 5 :** commit « correcteur orthographique du
  système ».

### Task 9 : paquets de langue des plugins (J8e)

**Files :** Modify le chargeur de plugins de J8e (contribution `languagePacks`, profil `data`), `crates/nyris-runtime/
src/i18n/mod.rs` (catalogues ajoutés à l'exécution) ; Test : `#[cfg(test)]`.

**Interfaces :** `languagePacks: [{ "code": "it", "name": "Italiano", "dir": "locales" }]` ; fichiers
`locales/<crate>/<code>.yml` du plugin ; `fn register_pack(code, name, catalogs)` (clé inconnue ignorée et journalisée ;
clé manquante → anglais) ; la langue apparaît dans `general.language` avec « paquet de langue : <plugin> » ; un paquet
ne remplace jamais une langue livrée.
- [ ] **Step 1 : tests rouges** : `language_pack_adds_locale` ; `language_pack_missing_key_falls_back_english` ;
  `language_pack_unknown_key_logged` ; `language_pack_cannot_override_shipped`.
- [ ] **Step 2–4 :** → FAIL ; implémenter ; → PASS. **Step 5 :** commit « paquets de langue des plugins ».

### Task 10 : bout en bout, notices, `features.md` (seule)

- [ ] **Step 1 :** bout en bout sans tête : l'app démarre en `en`, `ru`, `ja` (catalogues chargés, aucun repli inattendu
  dans le journal) ; la CLI en `de`.
- [ ] **Step 2 :** notices : `spellbook` (MPL-2.0, non modifié, source indiquée), règles CLDR (Unicode License), liste de
  langues d'Orca. `docs/features.md` : l. 788 `[x]` ; l. 794 `[x]` « neuf langues relues par machine » ; reports J7
  l. 368, J9 l. 520 (correcteur), J8 l. 434 (paquets de langue) annotés « fait (J14i) ».
- [ ] **Step 3 :** portes complètes ; porte Windows. **Step 4 :** commit « J14i : bout en bout et features.md ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Textes des plans de parité écrits directement au catalogue, en `fr` et `en` (les neuf autres : passe finale de J14o) | J14j, J14k1–3, J14l1–3, J14m1–4, J14n |
| Correcteur dans les commentaires et chaînes du code (`spell.code_comments`) | J14l2 |
| Documentation traduite du site | J14o |

## Self-review

- **Couverture** : §5.15 catalogues → 1, 4, 5 ; extraction → 4, 5 ; codes du démon → 1 ; contrôles → 3, 6 ; neuf
  langues → 7 ; paquets de langue → 9 ; correcteur → 8 ; R20 → 2 ; §7 (AccessKit) → 6 ; §11.1 l. 788, 794 → 10.
- **Types** : `resolve` (T1) seul choix de langue, partagé app et CLI ; `plural_category` (T2) seule règle de pluriel ;
  `SpellField` (T8) liste close des champs corrigés.
- **Écarts tranchés** : la langue du nœud AccessKit dépend de ce que gpui 0.3 expose (Step de la tâche 6 l'écrit) ; les
  traductions des plans de parité fusionnés après J14i : `fr` et `en` par leur plan, neuf autres langues par une passe
  dans J14o (sinon `catalogs_have_same_keys` bloquerait chaque plan) — le test admet une liste `PENDING_KEYS` vidée par
  J14o.
- **Proportion** : signatures, valeurs, assertions ; aucun corps.
