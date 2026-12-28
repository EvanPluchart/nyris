# J14g — Langues et correcteur : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** chaîne de sortie **J14a → J14b → (J14c ∥ J14e) → (J14d ∥ J14f) → J14g → J14h**. J14g (7 tâches) part
de `j3-projets` **après la fusion de J14c, J14d, J14e et J14f** : leurs écrans sont là. J14i, parallèle à toute la
chaîne, peut être fusionné ou non (voir Global Constraints). Numéros, codes, portées et **Global Constraints** de base :
`2026-12-24-j14a-empaquetage-signature.md`.

**Goal :** l'interface de l'app et les messages humains de la CLI existent en français, la langue source, et en
anglais relu.
- La langue suit celle du système si elle est servie, sinon l'anglais, et un réglage la change.
- Un lint refuse toute chaîne d'interface littérale hors catalogue.
- Un pseudo-langage, 40 % plus long, passe la suite d'interface pour trouver les coupures.
- Les plugins ajoutent des langues par des paquets de langue.
- Un correcteur d'orthographe natif (macOS, Windows, Linux) sert le composer et le message de commit.

**Architecture :**
- **Catalogues** : `crates/nyris-app/locales/{fr.yml,en.yml}`, `crates/nyris-ui/locales/{fr.yml,en.yml}`,
  `crates/nyris-cli/locales/{fr.yml,en.yml}`. `rust-i18n` 4.2.4, déjà au lock par gpui-kit, devient direct.
- **Runtime** : `crates/nyris-runtime/src/i18n/{mod.rs,locale.rs,plural.rs,format.rs,pseudo.rs}`.
  - `locale.rs` : choix de la langue (système par `sys-locale`, déjà au lock).
  - `plural.rs` : règles CLDR du français et de l'anglais.
  - `format.rs` : nombres et dates.
  - `pseudo.rs` : pseudo-langage.
- **App** : `crates/nyris-app/src/i18n_packs.rs` (paquets des plugins) et `crates/nyris-app/src/spell/{mod.rs,macos.rs,
  windows.rs,linux.rs}` (mises en œuvre du trait `SpellChecker` de gpui-base) ; lint dans
  `crates/nyris-app/tests/i18n_lint.rs`.

**Tech Stack :** Rust 1.100.1, `rust-i18n` 4.2.4, `sys-locale` (au lock), `syn` 2 (au lock, dépendance de test),
`objc2-app-kit` (`NSSpellChecker`), `windows` (`Win32_Globalization` : `ISpellCheckerFactory`), gpui-base 1.0.0
(`SpellChecker`). **Crate neuf nommé par la spec §3** : `spellbook` (MPL-2.0, non modifié, Linux seulement), admis par
la liste de licences de J14a T11 (MPL-2.0 non modifiée). Aucun autre.

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) :
- sections : §5.12 entière, §5.33 (modes annoncés), §3 (`spellbook`, `rust-i18n`) ;
- §6 : catalogues `fr.yml` = `en.yml`, pseudo-langage, « catalogues complets » en CI ;
- §7 J14g ; §8.1 l. 434 (`languagePacks`), 520 (correcteur ; éditeur : J14m), 788, 794 ; §8.2 J7 l. 368 ;
- §9.

**Sources (MIT) :** Orca, commit `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca` : `src/main/i18n/`
(clés et forme des catalogues, idées), `src/renderer/src/components/languages/` (choix de langue, correcteur). Les
listes SCOWL d'Orca **ne sont pas reprises** (spec §3 : correcteurs du système). Aucun code GPL n'est lu.

**Écart avec la spec §7 :**
- **Pluriels.** `rust-i18n` 4.2.4 n'a pas de pluriels. `plural.rs` porte les règles CLDR du français (`one` pour 0 et
  1) et de l'anglais (`one` pour 1). Les clés en ont deux formes, `.one` et `.other`. J14y ajoute les règles de ses
  langues.
- **Correcteur de l'éditeur.** Il revient à J14m (spec §8.1 l. 520). J14g sert le composer et le message de commit.
- **Numéros** : aucun n'est pris. 674…675, 321 et 460…469 restent en réserve.

## Numéros (bloc de J14g dans la table de J14a)

Aucun numéro pris : `Request` 674…675, `Response` 321, champs 460…469 en réserve. Aucune capacité (l'app et la CLI
traduisent seules ; le démon garde ses codes). Aucun code d'erreur neuf.

## Global Constraints

Toutes celles de J14a, et en plus :
- **Le français est la langue source.** Une clé naît en français, puis en anglais, dans le même commit. Les clés sont
  stables et pointées (`settings.updates.mode.notify`).
- **Aucune chaîne d'interface littérale hors catalogue** après T3 (lint de T1). Exemptions écrites dans
  `crates/nyris-app/tests/i18n_allow.txt`, une par ligne avec sa raison : identifiants, noms de produits, exemples de
  commandes.
- **Les messages d'erreur du démon** sont traduits par le client, par leur code (`errors.<code>`). Le message du démon
  reste un repli. Les codes sont stables (J8 décision 4).
- **Après J14g, tout plan écrit ses chaînes au catalogue** (règle pour J14h à J14z). J14i, s'il fusionne après J14g,
  écrit les siennes. S'il fusionne avant J14g T3, J14g les extrait.
- **Correcteur** : aucun dictionnaire livré. Jamais dans le terminal ni dans le code. Les fichiers Markdown ouverts dans
  l'éditeur reçoivent le correcteur par J14m (variante `SpellField::EditorMarkdown`, amendement de J14m). Désactivable. La page le dit
  quand aucun dictionnaire n'est trouvé.
- **Paquets de langue** : des données seulement (aucun code), de 1 Mio au plus par fichier. Le code de langue est
  validé (`[a-z]{2,3}(-[A-Za-z0-9]{2,8})*`). Une clé inconnue de l'anglais est ignorée et listée. Une clé manquante
  retombe sur l'anglais.
- **Textes d'interface** en français et en anglais, accent unique `#e0a458`, direction « Atelier ».

## Review Focus

1. **Un catalogue qui diverge.** Une clé présente en français et absente en anglais (ou l'inverse), une variable
   `%{n}` absente d'une traduction, une forme plurielle manquante : la CI échoue. → T1 (`catalog_keys_match`,
   `catalog_placeholders_match`, `catalog_plural_forms`).
2. **Une chaîne qui échappe au lint.** `.child("Ouvrir")`, `Button::new("id", "Supprimer")`, `format!("{} fichiers",
   n)` passé à un libellé : repérés. Un identifiant `"terminal-pane"` n'est pas signalé. → T1 (`i18n_lint_cases`).
3. **Un paquet de langue piégé.** Code `../fr`, fichier de 50 Mio, YAML qui définit 100 000 clés, valeur avec `%{x}`
   inconnu : refusé ou ignoré, jamais d'effet sur le français ni l'anglais. → T5 (`language_pack_bounds`,
   `language_pack_fallback`).
4. **Une langue choisie qui ne tient pas.** Système en `de-DE` → anglais ; réglage « Français » → français au
   relancement ; CLI avec `LANG=fr_FR.UTF-8` → messages en français, JSON inchangé. → T1 (`locale_choice`), T3
   (`cli_lang_follows_env`).
5. **Le correcteur au mauvais endroit.** Le terminal et le code ne reçoivent jamais de soulignement. Sans dictionnaire
   Hunspell sous Linux, aucun plantage et la page le dit. → T6 (`spell_never_in_terminal`, `spell_linux_no_dict`).

---

### Task 1 : catalogues, choix de langue, lint des chaînes littérales

**Files :** Create `crates/nyris-runtime/src/i18n/{mod.rs,locale.rs,plural.rs,format.rs}`,
`crates/nyris-app/locales/{fr.yml,en.yml}`, `crates/nyris-ui/locales/{fr.yml,en.yml}`,
`crates/nyris-app/tests/{i18n_lint.rs,i18n_catalogs.rs,i18n_allow.txt}` ; Modify `Cargo.toml` racine (`rust-i18n`,
`sys-locale` au `[workspace.dependencies]`), `crates/{nyris-app,nyris-ui,nyris-runtime}/Cargo.toml`, `crates/nyris-app/
src/{main.rs,settings.rs}`, `crates/nyris-app/src/settings_window/` (page Général, réglage « Langue de l'interface »),
`registry.rs` (J14c), `.github/workflows/ci.yml` (job `catalogs`) ; Test : les fichiers de test créés, `#[cfg(test)]`
des modules.

**Interfaces :**
- Consumes : `rust_i18n::i18n!`, `t!` ; `sys_locale::get_locales()` ; `ENTRIES` (J14c).
- Produces :
  - `locale.rs` : `pub fn choose(setting: Option<&str>, system: &[String], served: &[&str]) -> String` (pur :
    réglage s'il est servi ; sinon la première langue du système servie, par préfixe `fr-CA` → `fr` ; sinon `en`) ;
  - `plural.rs` : `pub enum Plural { One, Other }` ; `pub fn category(locale: &str, n: u64) -> Plural` ;
  - `format.rs` : `pub fn number(locale, n: f64, decimals: u8) -> String` (`fr` : espace fine insécable et virgule ;
    `en` : virgule et point) ; `pub fn date(locale, ms: i64, style: DateStyle) -> String` (`fr` : « 25 déc. 2026,
    14:02 » ; `en` : « Dec 25, 2026, 2:02 PM ») ;
  - `mod.rs` : macro `tn!(key, n)` (clé `<key>.one` ou `<key>.other`, `%{n}` remplacé par `format::number`) ; langue
    posée au lancement de l'app (`rust_i18n::set_locale`) ;
  - réglage « Langue de l'interface » (`ui.language` : `system`, `fr`, `en`, puis les paquets de T5) ; un changement
    s'applique au relancement, et la page le dit (« Relancer maintenant ») ;
  - `i18n_catalogs.rs` : `catalog_keys_match` (par crate, `fr` = `en`) ; `catalog_placeholders_match` (mêmes `%{…}`) ;
    `catalog_plural_forms` (une clé `.one` a sa `.other`) ;
  - `i18n_lint.rs` : parcourt par `syn` les sources de `nyris-app` et de `nyris-ui` ; signale tout littéral de chaîne
    qui contient une lettre et qui est passé en argument à une fonction de `LABEL_FNS` (`child`, `label`, `title`,
    `tooltip`, `placeholder`, `description`, `message`, `Button::new` et les constructeurs de gpui-kit relevés au Step
    0) ou à `format!` dont le résultat va à l'une d'elles ; exemptions : `i18n_allow.txt`, littéraux sans espace en
    `[a-z0-9_.:-]` (identifiants), blocs `#[cfg(test)]` ; le lint tourne en **mode rapport** jusqu'à T3, puis en mode
    bloquant.
- [ ] **Step 0 :**
  - liste des fonctions de `nyris-ui` et de gpui-kit 1.0.0 qui prennent un libellé
    (`grep -rn "impl Into<SharedString>" crates/nyris-ui/src ~/.cargo/registry/src/*/gpui-kit-1.0.0/src | head -50`) ;
  - forme de `rust-i18n` 4.2.4 : `i18n!("locales", fallback = "en")` par crate, fichiers YAML de version 2 ;
  - `sys-locale` dans le lock et sa licence ;
  - `t!` de `rust-i18n` lit le catalogue de la crate qui l'appelle : une macro `tn!` définie dans `nyris-runtime`
    risque de lire le catalogue vide du runtime. Le vérifier. Si c'est le cas, le runtime n'exporte qu'une fonction
    `pub fn pick(locale, n, one: &str, other: &str) -> String`, et chaque crate d'interface définit son `tn!`, qui
    appelle `t!` sur ses deux formes puis `pick`.
- [ ] **Step 1 : tests rouges** : `locale_choice` (réglage, `fr-CA`, `de-DE` → `en`, liste vide) ; `plural_fr_en` (0, 1,
  2 en français et en anglais) ; `format_number_date` ; `catalog_keys_match` ; `catalog_placeholders_match` ;
  `catalog_plural_forms` ; `i18n_lint_cases` (sources d'exemple dans `tests/fixtures/i18n/` : quatre cas signalés, deux
  exemptés).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -p nyris-app -- --test-threads=3 locale_choice plural_
  format_ catalog_ i18n_lint` → FAIL.
- [ ] **Step 3 :** implémenter ; premières clés : la page Général et le réglage de langue.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « langues : catalogues, choix de la langue, pluriels, lint des chaînes ».

### Task 2 : extraction — barre de gauche, onglets, terminal, git, agents, chat

**Files :** Modify `crates/nyris-app/src/{sidebar/,workspace.rs,terminal/,palette/,floating.rs,menus.rs,commands.rs}`,
les modules de git (J5), d'agents (J6), de chat (J7), de tâches et d'orchestration (J10) relevés au Step 0,
`crates/nyris-app/locales/{fr.yml,en.yml}`, `crates/nyris-ui/locales/{fr.yml,en.yml}` ; Test : tests existants de ces
modules (leurs assertions de texte passent par `t!`), `i18n_lint.rs` (rapport).

**Interfaces :**
- Consumes : `t!`, `tn!` (T1) ; rapport du lint (liste des littéraux par fichier).
- Produces : chaque chaîne d'interface de ces zones dans le catalogue, sous `sidebar.*`, `tabs.*`, `terminal.*`,
  `palette.*`, `git.*`, `agents.*`, `chat.*`, `tasks.*` ; titres et descriptions des commandes du registre de J1
  (`commands.<id>.title`) ; les tests qui comparaient un texte français comparent `t!("…")`.
- [ ] **Step 0 :** rapport du lint (T1) pour ces zones : nombre de littéraux par fichier, au rapport de tâche.
- [ ] **Step 1 :** le rapport du lint pour ces zones est la liste rouge ; un test `i18n_zone_clean` (lint restreint aux
  dossiers de la tâche) échoue.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 i18n_zone_clean` → FAIL.
- [ ] **Step 3 :** extraire ; anglais écrit en même temps.
- [ ] **Step 4 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-ui -- --test-threads=3` (tests des modules
  touchés et `catalog_*`) → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « langues : extraction de la barre, des onglets, du terminal, de git, des agents et du chat
  ».

### Task 3 : extraction — éditeur, navigateur, bots, réglages, CLI, codes d'erreur

**Files :** Modify les modules de l'éditeur et des fichiers (J9), du navigateur (J12), des bots et automatisations
(J13), `crates/nyris-app/src/settings_window/` (toutes les pages, J14c à J14f, J14i si fusionné), les écrans de J14b
(pastille, dialogue de retour), J14d (assistant), J14e (bandeau, avis, pages), J14f (plan de désinstallation, « Pour
commencer », « À propos »), `crates/nyris-cli/src/` et `crates/nyris-cli/locales/{fr.yml,en.yml}`,
`crates/nyris-app/src/daemon_state.rs` (affichage des erreurs) ; Test : tests existants, `i18n_lint.rs` passé en
**bloquant**, `assert_cmd` de la CLI.

**Interfaces :**
- Consumes : `exit_for` de `crates/nyris-cli/src/output.rs` (liste des codes) ; `t!`.
- Produces :
  - `errors.<code>` dans les catalogues de l'app et de la CLI, pour chaque code de `exit_for` ; `pub fn
    error_text(err: &v1::Error) -> String` (app et CLI : clé du code si elle existe, sinon `err.message`) ;
  - CLI : langue par `LC_ALL`, `LC_MESSAGES`, puis `LANG` (`fr*` → français, sinon anglais) ; textes humains et aide de
    `clap` (`about`, `help` des options) au catalogue ; la sortie JSON ne change pas ;
  - textes fixes du démon qui atteignent l'écran : relevés par `grep` des chaînes françaises dans les réponses du démon
    (`crates/nyris-daemon/src`). Chacun devient un genre ou un code que l'app traduit (par exemple
    `UninstallStep.kind`), ou reste nommé au rapport comme donnée de tiers ;
  - `i18n_lint.rs` bloquant sur toute l'app et `nyris-ui`.
- [ ] **Step 0 :** liste des codes de `exit_for` ; textes français du démon envoyés au client (relevé au rapport).
- [ ] **Step 1 : tests rouges** : `every_error_code_translated` (chaque code de `exit_for` a `errors.<code>` en
  français et en anglais) ; `cli_lang_follows_env` (`LANG=fr_FR.UTF-8` et `LANG=C` : texte dans la langue, JSON
  identique) ; `i18n_lint` bloquant (échoue tant qu'il reste des littéraux).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-cli -- --test-threads=3 every_error_code
  cli_lang i18n_lint` → FAIL.
- [ ] **Step 3 :** extraire.
- [ ] **Step 4 :** même commande → PASS ; `catalog_*` ; clippy du workspace.
- [ ] **Step 5 :** commit « langues : extraction de l'éditeur, du navigateur, des bots, des réglages, de la CLI et des
  codes d'erreur ».

### Task 4 : anglais relu, pseudo-langage passé sur la suite d'interface

**Files :** Create `crates/nyris-runtime/src/i18n/pseudo.rs`, `docs/i18n.md` (règles de style des deux langues, pour
J14w et les contributeurs) ; Modify `crates/nyris-app/locales/en.yml`, `crates/nyris-ui/locales/en.yml`,
`crates/nyris-cli/locales/en.yml`, `crates/nyris-app/src/test_support.rs` ; Test : `#[cfg(test)]` de `pseudo.rs`,
suite d'interface sous `NYRIS_LANG=xx-pseudo`.

**Interfaces :**
- Consumes : catalogues complets (T3) ; fenêtres headless de gpui-kit (`test_support.rs`).
- Produces :
  - `pseudo.rs` : `pub fn pseudo(s: &str) -> String` (pur : lettres accentuées, texte allongé de 40 %, entouré de
    `⟦…⟧`, `%{…}` gardés) ; locale `xx-pseudo` construite à la volée depuis `en`, jamais proposée dans le réglage hors
    `NYRIS_DEBUG_COMMANDS=1` ;
  - `test_support.rs` : `NYRIS_LANG=xx-pseudo` pose la locale pour la suite ; `pseudo_overflow_*` : chaque écran
    principal (barre de gauche, palette, Réglages et chaque page, assistant d'import, plan de désinstallation, page
    Secrets si présente) rendu à la taille minimale de fenêtre. Pour chaque élément de texte, on contrôle qu'il ne
    déborde pas de son parent : bornes de la disposition de gpui, relevées au Step 0. Sinon, élision attendue ;
  - relecture de l'anglais par un relecteur qui n'a pas écrit les chaînes : ton, cohérence des termes (glossaire en tête
    de `docs/i18n.md`), majuscules de début seulement, pas de jargon. Corrections dans `en.yml`.
- [ ] **Step 0 :** API de gpui 0.3 ou de gpui-kit pour lire les bornes d'un élément dans un test headless (`grep -rn
  "fn bounds\|debug_bounds" ~/.cargo/registry/src/*/gpui-0.3.0/src | head`). Si aucune n'existe, `pseudo_overflow_*`
  vérifie seulement que la suite passe sous pseudo-langage, et les captures vont à J14h.
- [ ] **Step 1 : tests rouges** : `pseudo_shape` (longueur ≥ 140 %, variables gardées) ; `pseudo_overflow_*` (au
  moins un débordement attendu avant correction, sinon le test le dit et passe).
- [ ] **Step 2 :** `NYRIS_LANG=xx-pseudo nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3` → FAIL sur les
  débordements trouvés.
- [ ] **Step 3 :** corriger les coupures (élision, retour à la ligne, largeurs minimales) ; relire l'anglais.
- [ ] **Step 4 :** même commande et la suite normale → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « langues : anglais relu, pseudo-langage sans débordement ».

### Task 5 : paquets de langue des plugins

**Files :** Create `crates/nyris-app/src/i18n_packs.rs` ; Modify `crates/nyris-runtime/src/plugin_manifest.rs` (J8e :
contribution `languagePacks`), le chargeur des plugins de profil `data` (J8e, J12g), `crates/nyris-runtime/src/i18n/
mod.rs` (repli), la page de langue (T1) ; Test : `#[cfg(test)]` de `i18n_packs.rs` et du manifeste.

**Interfaces :**
- Consumes : manifeste des plugins (J8e) ; profil `data` (J8e) ; dorsale extensible de `rust-i18n`
  (`i18n!(backend = …)` ou équivalent, relevé au Step 0).
- Produces :
  - manifeste : `contributes.languagePacks: [{ code, label, path }]`, `path` sous la racine du plugin
    (`locales/<code>.yml`) ; profil `data` seulement ;
  - `i18n_packs.rs` : `pub fn load(packs: &[PackDecl], root: &Path) -> Result<Pack, PackError>` : code validé, chemin
    canonique sous la racine, fichier de 1 Mio au plus, YAML plat ou imbriqué, 20 000 clés au plus ; clés absentes de
    `en` ignorées et listées ; variables `%{…}` inconnues de la clé anglaise → valeur refusée et listée ; la langue
    devient choisissable ; une clé manquante retombe sur l'anglais ; un paquet ne remplace jamais `fr` ni `en` du cœur
    ;
  - dorsale : catalogue du cœur, puis paquets, puis repli `en`.
- [ ] **Step 0 :** extension à l'exécution de `rust-i18n` 4.2.4 (section « Extend Backend » de son README) ; forme du
  manifeste de J8e et du profil `data`.
- [ ] **Step 1 : tests rouges** : `language_pack_loads` (plugin d'exemple `de` → choisissable, clé traduite) ;
  `language_pack_fallback` (clé absente → anglais) ; `language_pack_bounds` (code `../fr`, 2 Mio, 30 000 clés, chemin
  hors racine → refus) ; `language_pack_no_core_override` (paquet `fr` → ignoré, dit pourquoi) ;
  `language_pack_placeholder_check`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-runtime -- --test-threads=3 language_pack` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « langues : paquets de langue des plugins ».

### Task 6 : correcteur (trois OS), composer

**Files :** Create `crates/nyris-app/src/spell/{mod.rs,macos.rs,windows.rs,linux.rs}` ; Modify
`crates/nyris-app/Cargo.toml` (`spellbook` pour Linux ; features `objc2-app-kit` `NSSpellChecker` ; `windows`
`Win32_Globalization`), le composer (J7d), le champ du message de commit (J5), la page de réglage (Général ou Chat,
relevée au Step 0), `registry.rs` (J14c), `THIRD_PARTY_NOTICES.md` (régénéré) ; Test : `#[cfg(test)]` de chaque
fichier, tests réels par OS en CI.

**Interfaces :**
- Consumes : `trait SpellChecker` de gpui-base 1.0.0 (`misspelled_words(&self, text, cx) -> Vec<Range<usize>>`,
  `guesses(&self, word, cx) -> Vec<SharedString>`, ajout d'un mot) ; champs de texte de gpui-kit qui acceptent un
  correcteur (relevé au Step 0).
- Produces :
  - `mod.rs` : `pub fn checker_for(field: SpellField, lang: Option<&str>) -> Option<Rc<dyn SpellChecker>>` ;
    `SpellField { Composer, CommitMessage }` ; langues : celles du système, plus un choix par champ
    (`spell.languages.<champ>`) ; réglage `spell.enabled` (vrai par défaut) ; jamais branché sur le terminal ni sur
    l'éditeur de code (`checker_for` n'a pas de variante pour eux) ;
  - `macos.rs` : `NSSpellChecker.sharedSpellChecker`, `checkSpellingOfString:startingAt:language:wrap:
    inSpellDocumentWithTag:wordCount:` en boucle, `guessesForWordRange:inString:language:inSpellDocumentWithTag:`,
    `learnWord:` ;
  - `windows.rs` : `CoCreateInstance(SpellCheckerFactory)`, `CreateSpellChecker(lang)`, `Check` → `IEnumSpellingError`,
    `Suggest`, `Add` ;
  - `linux.rs` : `spellbook::Dictionary` chargé depuis `/usr/share/hunspell/<lang>.{aff,dic}` (puis
    `/usr/share/myspell/dicts/`) ; aucun dictionnaire → `None`, et la page dit « Aucun dictionnaire trouvé : installez
    `hunspell-fr` » ; mots appris dans `<NYRIS_HOME>/spell/<lang>.txt`.
- [ ] **Step 0 :** méthode de gpui-kit 1.0.0 qui pose un `SpellChecker` sur un champ (`grep -rn "SpellChecker"
  ~/.cargo/registry/src/*/gpui-kit-1.0.0/src ~/.cargo/registry/src/*/gpui-base-1.0.0/src | head`) ; version et licence
  de `spellbook` ; noms des features `objc2-app-kit` et `windows` à la version du lock.
- [ ] **Step 1 : tests rouges** : `spell_field_choice` (champ, langue choisie, désactivé) ; `spell_never_in_terminal`
  (aucune variante pour le terminal ni pour l'éditeur ; le terminal n'a aucun correcteur posé) ; `spell_linux_no_dict`
  (dossier vide → `None`, aucun plantage) ; tests réels par OS en CI : `spell_real_misspelled` (« bonjour msieur » en
  `fr` → une plage), `spell_real_guesses`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 spell_` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace ; `THIRD_PARTY_NOTICES.md` vérifié par l'outil de J14a
  T11.
- [ ] **Step 5 :** commit « langues : correcteur natif des trois OS dans le composer et le message de commit ».

### Task 7 : bout en bout, `features.md`

**Files :** Modify `docs/features.md`, `.github/workflows/ci.yml` (job `catalogs` bloquant : `catalog_*`,
`i18n_lint`, `every_error_code_translated`) ; Test : la suite complète.

**Interfaces :**
- Consumes : tout le plan.
- Produces : lignes cochées ; job CI.
- [ ] **Step 1 : tests** : `language_switch_e2e` (app de test : réglage `en` → relance → menus et Réglages en
  anglais ; `system` avec un système `fr-FR` → français) ; `cli_e2e_lang` (trois commandes en `LANG=C` et
  `LANG=fr_FR.UTF-8`).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (suite complète,
  une fois) ; clippy du workspace.
- [ ] **Step 3 :** `docs/features.md` (tableau ci-dessous).
- [ ] **Step 4 :** commit « langues : bout en bout, features.md ».

## `docs/features.md` : lignes de J14g

| Ligne | Contenu | Tâche | Après J14g |
|---|---|---|---|
| 434 | Contributions des plugins (dont `languagePacks`) | T5 | déjà `[x]` par J12g (spec §8.2 J8) ; J14g ajoute « `languagePacks` : J14g T5 » à sa note |
| 520 | Paquets de langue et correcteur (SCOWL) | T5, T6 | partiel : composer et commit ici ; éditeur par **J14m**, qui coche ; « SCOWL non livré, correcteurs du système » |
| 788 | Traductions (français et anglais au moins) | T1–T4 | `[x]` |
| 794 | Langues de l'interface (onze langues d'Orca) | T1–T5 | partiel : français et anglais ici ; les neuf autres par **J14y**, qui coche |

Report de J7 (spec §8.2, l. 368 correcteur) : annotée « J14g T6 ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Toute chaîne neuve au catalogue, en français et en anglais (lint bloquant) | J14h à J14z |
| Correcteur dans l'éditeur Markdown et les commentaires du code (désactivé par défaut) | J14m |
| Neuf langues d'Orca, règles de pluriel CLDR de chacune | J14y |
| Débordements que le pseudo-langage n'a pas pu mesurer (captures) | J14h T2–T4 |
| Chaînes de J14i, s'il fusionne après J14g | J14i |

## Self-review

- **Couverture de la spec** : §5.12 point par point. Catalogues, clés, langue source, choix et réglage : T1. Pluriels,
  nombres et dates : T1, avec l'écart des pluriels. Extraction de l'app, de la CLI et des codes : T2, T3. Test de
  clés, lint et pseudo-langage : T1, T4. Paquets de langue : T5. Correcteur sur trois OS, par champ, désactivable,
  jamais dans le terminal ni dans le code : T6.
- **Numéros** : aucun pris ; toute la réserve reste.
- **Pas de place-holder** : les API à confirmer (fonctions à libellé, bornes en test headless, dorsale extensible,
  pose du correcteur) sont au Step 0, chacune avec son repli.
- **Cohérence des noms** : `choose`, `Plural`, `tn!`, `pseudo`, `Pack`, `SpellField`, `checker_for` gardent le même
  nom d'une tâche à l'autre.
