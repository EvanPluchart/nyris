# J14h — Passe UX, passe accessibilité, essais, `1.0.0-rc.1` : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j14*.md` et la spec
> `2026-12-28-j14-reglages-maj-sortie-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** dernier plan de la chaîne de sortie **J14a → J14b → (J14c ∥ J14e) → (J14d ∥ J14f) → J14g → J14h**.
J14h (9 tâches) part de `j3-projets` **après la fusion de J14g**. J14i peut être fusionné ou non. S'il ne l'est pas,
ses écrans passent la grille à sa propre fin, et `1.0.0-rc.1` sort sans lui. Numéros, codes, portées et **Global
Constraints** de base : `2026-12-24-j14a-empaquetage-signature.md`.

**Goal :**
- Chaque écran de l'app est parcouru avec une grille UX, puis avec une grille d'accessibilité : clavier partout, rôles
  et libellés, contraste AA sur toutes les combinaisons, cibles, réduction des animations, lecteurs d'écran.
- Les paquets sont essayés sur macOS neuf, Windows 11, Ubuntu et Fedora, presse-papiers Linux compris.
- Le banc de recherche des sessions de J7f tranche la question de l'index.
- La chaîne finit par la publication de `1.0.0-rc.1` sur le canal RC.

**Architecture :**
- `docs/ux-pass.md` : grille, tableau écran par écran, constats, corrections, essais.
- Corrections dans les modules de chaque écran. Ce sont des retouches, pas des fonctions neuves.
- Tests :
  - `crates/nyris-app/tests/a11y.rs` : parcours au clavier, arbre d'accessibilité, cibles ;
  - `crates/nyris-ui/tests/contrast_matrix.rs` : test de contraste de J1 étendu.
- Essais : `.github/workflows/vm-trials.yml` et `packaging/tests/trials/` (scripts par OS).
- Banc : `benches/chat_search.rs` (J7f) rejoué ; décision dans `docs/ux-pass.md` et `docs/features.md`.

**Tech Stack :** Rust 1.100.1, gpui 0.3 et gpui-kit 1.0.0 (fenêtres headless, focus ; AccessKit est au lock, et son
entrée dans gpui ou gpui-kit est relevée au Step 0 de T5), `nyris-ui::contrast` (J1). CI : runners macOS, Windows et
Ubuntu de GitHub, conteneur Fedora, `weston` sans écran, `Xvfb`, `wl-clipboard`, `xclip`. **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j14-reglages-maj-sortie-design.md` (révision `5774cd3`) :
- sections : §5.15 entière, §5.33 (accessibilité), §5.32 (pose, lancement) ;
- §6 : navigation clavier de chaque page neuve ; « Vérification manuelle » (liste du propriétaire) ;
- §7 J14h ; §8.1 l. 787, §17 (essais), J7f l. 392 (décision sur mesure), J12 l. 731 (presse-papiers Linux) ;
- §9.

**Sources :** grilles des skills `ai-anti-slop` et `ui-ux-improver` (invoquées par l'implémenteur à T1). WCAG 2.2 AA
(contraste 1.4.3, 1.4.11 ; taille de cible 2.5.8 ; 2.3.3 animations). Orca (MIT) : rien à reprendre ici.

**Écart avec la spec §7 :**
- **Essais en machines virtuelles.** Ce plan n'en lance aucune sur le Mac du propriétaire : la règle « ménager la
  machine » s'applique.
  - Les essais scriptables tournent en CI (`vm-trials.yml`) : installation, mise à jour, retour, presse-papiers.
  - Ceux qui demandent un écran et un compte neuf (Gatekeeper, SmartScreen, lecteurs d'écran) sont une **liste du
    propriétaire** dans `docs/ux-pass.md`, avec l'état « non vérifié » jusqu'à son retour (spec §6, « Vérification
    manuelle »).
- **`1.0.0-rc.1`** : la tâche prépare la version et les notes. Le coordinateur demande le feu vert du propriétaire
  avant de pousser l'étiquette : une publication sort de la machine. La publication suppose faites les actions du
  propriétaire de J14a (clés, environnements, décision chemin A ou B).
- **Numéros** : aucun n'est pris. 676…677, 322 et 470…479 restent en réserve.

## Numéros (bloc de J14h dans la table de J14a)

Aucun numéro pris : `Request` 676…677, `Response` 322, champs 470…479 en réserve. Aucune capacité, aucun code neuf.

## Global Constraints

Toutes celles de J14a, et en plus :
- **Retouches seulement.** Une fonction manquante découverte devient une ligne de `docs/features.md`, placée avec son
  plan, jamais du code ici.
- **Chaque correction a sa preuve.** Un état vide, de chargement ou d'erreur corrigé a un test headless. Un texte
  corrigé passe par le catalogue (J14g, lint bloquant).
- **Clavier partout** : Tab et Maj+Tab, flèches dans les listes et les arbres, Entrée, Échap qui ferme ou annule.
  Aucune action n'est atteignable à la souris seulement.
- **Contraste** : texte ≥ 4,5:1, grand texte et composants ≥ 3:1, sur **toutes** les combinaisons de thème intégré,
  d'accent proposé et de densité.
- **Cibles** ≥ 24×24 px. La réduction des animations du système est respectée.
- **Machine du propriétaire** :
  - aucun banc ni essai lourd sans `uptime` d'abord : si la charge dépasse `sysctl -n hw.ncpu`, on attend et on prévient
    ;
  - `nice -n 10`, `-j 3`, `--test-threads=3` ;
  - le corpus de 1 Gio du banc est créé dans un dossier temporaire et supprimé à la fin ;
  - aucun navigateur automatisé laissé ouvert.
- **Publication** : rien n'est poussé vers un dépôt public ni publié sans le feu vert du propriétaire relayé par le
  coordinateur.
- **Textes d'interface** en français et en anglais (catalogues de J14g), accent unique `#e0a458`, direction
  « Atelier ».

## Review Focus

1. **Une action atteignable à la souris seulement.** Le parcours au clavier de chaque écran atteint chaque élément
   interactif de l'arbre d'accessibilité. Un bouton qui n'apparaît qu'au survol est atteignable au focus. → T5
   (`keyboard_reaches_every_control`, `hover_actions_focusable`).
2. **Un contraste qui tombe sur une combinaison rare.** Thème clair, accent le plus clair et densité compacte : chaque
   paire de jetons texte/fond est mesurée. → T6 (`contrast_matrix_aa`).
3. **Un rôle ou un nom manquant.** Chaque nœud interactif de l'arbre AccessKit a un rôle et un nom non vides ; la
   pastille de mise à jour est annoncée une fois ; l'animal et l'image de fond sont ignorés. → T5 (`a11y_tree_named`,
   `update_badge_announced_once`, `decorative_ignored`).
4. **Un essai déclaré vert sans l'avoir été.** Chaque ligne d'essai de `docs/ux-pass.md` porte sa preuve : job de CI
   et lien, ou « non vérifié, à faire par le propriétaire ». Aucune case n'est cochée sans preuve. → T7
   (`trials_table_has_evidence`).
5. **Une décision d'index prise sans mesure.** Le banc est rejoué sur la machine de référence avec 1 Gio ; résultat et
   seuil de 3 s écrits avec la sortie du banc. → T8.

---

### Task 1 : grille et tableau `docs/ux-pass.md`

**Files :** Create `docs/ux-pass.md` ; Test : `crates/nyris-app/tests/ux_pass_table.rs` (le tableau couvre chaque
écran recensé).

**Interfaces :**
- Consumes : skills `ai-anti-slop` et `ui-ux-improver` (grilles) ; `PageId` (J14c) ; recensement des écrans (vues de
  `workspace.rs`, feuilles, dialogues, fenêtres).
- Produces :
  - `docs/ux-pass.md` :
    - **grille UX** tirée des deux skills et adaptée à une app de bureau : états vides, chargement, erreur,
      confirmations, cohérence des dispositions, textes, densité, raccourcis montrés ;
    - **grille d'accessibilité** : clavier, rôles et noms, contraste, cibles, animations, lecteurs d'écran ;
    - **tableau** : écran, zone, constat, correction, plan, état (`à faire`, `corrigé`, `ligne ouverte`) ;
    - **essais** (T7) et **lecteurs d'écran** (T6) : une ligne par essai avec sa preuve ;
  - `crates/nyris-app/src/test_support.rs` : `pub fn all_screens() -> Vec<ScreenId>` (liste écrite à la main, relue
    au Step 0).
- [ ] **Step 0 :** recenser les écrans (`grep -rn "fn render" crates/nyris-app/src | wc -l` pour l'ordre de grandeur,
  puis la liste par module) ; invoquer les deux skills et en tirer les grilles.
- [ ] **Step 1 : test rouge** : `ux_pass_table_covers_screens` (chaque `ScreenId` a au moins une ligne dans
  `docs/ux-pass.md`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 ux_pass_table` → FAIL.
- [ ] **Step 3 :** écrire la grille, le recensement et une ligne « à parcourir » par écran.
- [ ] **Step 4 :** même commande → PASS.
- [ ] **Step 5 :** commit « passe UX : grille et tableau des écrans ».

### Task 2 : passe UX — barre de gauche, onglets, terminal, palette, réglages

**Files :** Modify les modules de ces écrans (`sidebar/`, `workspace.rs`, `terminal/`, `palette/`,
`settings_window/`), `docs/ux-pass.md`, catalogues (J14g) ; Test : tests headless des états corrigés.

**Interfaces :**
- Consumes : grille (T1) ; captures du pseudo-langage (J14g T4, s'il en a laissé).
- Produces : constats et corrections de ces écrans dans le tableau ; un test par état corrigé (par exemple
  `sidebar_empty_state`, `palette_no_results_state`, `settings_search_no_hit_state`).
- [ ] **Step 0 :** parcourir chaque écran dans l'app de test headless, et au besoin dans l'app réelle par le skill
  `run` (un seul serveur, une seule app, fermée ensuite) ; noter les constats.
- [ ] **Step 1 :** un test rouge par état à corriger.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 <tests de la tâche>` → FAIL.
- [ ] **Step 3 :** retoucher ; une fonction manquante → ligne placée de `docs/features.md`.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « passe UX : barre, onglets, terminal, palette, réglages ».

### Task 3 : passe UX — git, agents, chat, tâches, orchestration

**Files :** Modify les modules de J5, J6, J7 et J10, `docs/ux-pass.md`, catalogues ; Test : tests headless des états
corrigés.

**Interfaces :** comme T2, pour ces écrans (par exemple `git_graph_loading_state`, `chat_error_retry_state`,
`tasks_empty_filter_state`).
- [ ] **Step 0 :** parcours et constats.
- [ ] **Step 1 :** un test rouge par état à corriger.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 <tests de la tâche>` → FAIL.
- [ ] **Step 3 :** retoucher.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « passe UX : git, agents, chat, tâches, orchestration ».

### Task 4 : passe UX — éditeur, navigateur, bots, automatisations, appareils

**Files :** Modify les modules de J9, J12, J13 et J11 (appareils), les écrans de J14b à J14f (et J14i s'il est
fusionné), `docs/ux-pass.md`, catalogues ; Test : tests headless des états corrigés.

**Interfaces :** comme T2, pour ces écrans et pour les écrans neufs de J14 : pastille de mise à jour, assistant
d'import, plan de désinstallation, bandeau de plantage, « Pour commencer ».
- [ ] **Step 0 :** parcours et constats.
- [ ] **Step 1 :** un test rouge par état à corriger.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 <tests de la tâche>` → FAIL.
- [ ] **Step 3 :** retoucher.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « passe UX : éditeur, navigateur, bots, automatisations, appareils, écrans de J14 ».

### Task 5 : accessibilité — clavier et rôles partout

**Files :** Create `crates/nyris-app/tests/a11y.rs` ; Modify les composants de `nyris-ui` (rôles, noms, focus), les
écrans signalés, `crates/nyris-app/src/test_support.rs` (parcours au clavier, lecture de l'arbre), le réglage de
réduction des animations (lecture du système) ; Test : `a11y.rs`.

**Interfaces :**
- Consumes : AccessKit tel que gpui 0.3 ou gpui-kit l'expose (relevé au Step 0) ; focus de gpui (`FocusHandle`) ;
  `all_screens` (T1).
- Produces :
  - chaque composant interactif de `nyris-ui` pose un rôle et un nom (libellé du catalogue) ; les éléments décoratifs
    (animal, image de fond) sont exclus de l'arbre ;
  - pastille de mise à jour : annoncée une fois (« Mise à jour 1.2.0 prête ») et atteignable au clavier (spec §5.33) ;
    modes Vim et Markdown riche annoncés ;
  - réduction des animations : macOS `accessibilityDisplayShouldReduceMotion`, Windows `SPI_GETCLIENTAREAANIMATION`,
    Linux `gsettings get org.gnome.desktop.interface enable-animations` (lu une fois, puis à chaque changement quand le
    système le signale) ; toutes les animations de `nyris-ui` passent par une durée qui tombe à zéro ;
  - `a11y.rs` :
    - `keyboard_reaches_every_control` (par écran : Tab répété jusqu'au retour au début, chaque nœud interactif de
      l'arbre atteint) ;
    - `escape_closes_every_sheet` ; `hover_actions_focusable` ;
    - `a11y_tree_named` (aucun nœud interactif sans rôle ni nom) ;
    - `min_target_size` (bornes ≥ 24×24 px pour chaque nœud interactif) ;
    - `reduced_motion_respected` ; `update_badge_announced_once` ; `decorative_ignored`.
- [ ] **Step 0 :** quel crate tire AccessKit (`cargo tree -i accesskit -e normal`), quelle API pose un rôle et un nom
  sur un élément gpui, et comment un test lit l'arbre. **Si gpui 0.3 n'expose ni rôle ni nom**, la partie « rôles »
  s'arrête là et revient au coordinateur comme décision du propriétaire (attendre gpui, ou contribuer en amont). Le
  clavier, les cibles, le contraste et les animations continuent.
- [ ] **Step 1 :** tests rouges ci-dessus.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -p nyris-ui -- --test-threads=3 keyboard_reaches
  escape_closes hover_actions a11y_tree min_target reduced_motion update_badge decorative` → FAIL.
- [ ] **Step 3 :** corriger écran par écran ; tableau mis à jour.
- [ ] **Step 4 :** même commande → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « accessibilité : clavier, rôles et noms, cibles, réduction des animations ».

### Task 6 : accessibilité — contraste (toutes les combinaisons), lecteurs d'écran des trois OS

**Files :** Create `crates/nyris-ui/tests/contrast_matrix.rs` ; Modify `crates/nyris-ui/src/{tokens.rs,appearance.rs}`
(jetons corrigés), `docs/ux-pass.md` (section « Lecteurs d'écran ») ; Test : `contrast_matrix.rs`.

**Interfaces :**
- Consumes : `contrast::{parse_hex, ratio, luminance}` (J1) ; `NyrisTokens` ; thèmes intégrés et accents proposés
  (J14c, `accent_ok`, `derive_accent`) ; densités (J14c).
- Produces :
  - `contrast_matrix.rs` : `contrast_matrix_aa` : pour chaque thème intégré × accent proposé × densité, chaque paire
    (texte, fond) déclarée dans une table `PAIRS` (texte normal ≥ 4,5:1 ; grand texte, icônes, bordures de focus et
    composants ≥ 3:1) ; l'échec nomme la combinaison, la paire et la valeur ;
  - jetons corrigés là où une combinaison échoue (accent dérivé, texte sur l'accent, texte secondaire) ;
  - **lecteurs d'écran** : protocole écrit pour VoiceOver (macOS), Narrateur et NVDA (Windows), Orca (GNOME). Il
    couvre les Réglages (recherche, liste de résultats, contrôles), l'assistant d'import, la pastille, le plan de
    désinstallation, le chat et le terminal. Chaque ligne a l'état « non vérifié, à faire par le propriétaire »
    jusqu'à son retour. L'arbre AccessKit de T5 en est la preuve automatique.
- [ ] **Step 0 :** liste des thèmes intégrés, des accents proposés et des densités ; paires de jetons utilisées par les
  composants.
- [ ] **Step 1 : test rouge** : `contrast_matrix_aa`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-ui -- --test-threads=3 contrast_matrix` → FAIL (ou PASS du
  premier coup, dit au rapport).
- [ ] **Step 3 :** corriger les jetons ; écrire le protocole des lecteurs d'écran.
- [ ] **Step 4 :** même commande → PASS ; tests de J14c (`accent_ok`) verts ; clippy du workspace.
- [ ] **Step 5 :** commit « accessibilité : contraste AA sur toutes les combinaisons, protocole des lecteurs d'écran
  ».

### Task 7 : essais en machines virtuelles (macOS neuf, Windows 11, Ubuntu, Fedora ; presse-papiers Linux)

**Files :** Create `.github/workflows/vm-trials.yml`, `packaging/tests/trials/{macos.sh,windows.ps1,ubuntu.sh,
fedora.sh,clipboard.sh}`, `crates/nyris-app/examples/clipboard_probe.rs` ; Modify `docs/ux-pass.md` (section
« Essais »), `crates/nyris-app/tests/ux_pass_table.rs` ; Test : les jobs de CI, `trials_table_has_evidence`.

**Interfaces :**
- Consumes : paquets et dépôt bac à sable de J14a (T3 à T8, T12) ; mise à jour et retour de J14b ; `nyris doctor`
  (J11k, J14f) ; presse-papiers de gpui.
- Produces :
  - `vm-trials.yml` : déclenché à la main et sur les étiquettes `v*-rc.*`.
    - **macOS** : le `.dmg` monté. Chemin A : `spctl -a -vv` accepté et agrafage vérifié. Chemin B : les étapes de
      `docs/install/premier-lancement.md` sont vérifiées par script là où elles peuvent l'être. Puis `nyris doctor`
      (ligne `PATH`) ; mise à jour N → N+1 depuis le bac à sable, puis retour.
    - **Windows 11** : installation NSIS par utilisateur sans droits d'administrateur, `nyris` dans le `PATH`,
      lancement de ConPTY (`nyris-pty-host` et un terminal de test), mise à jour puis retour.
    - **Ubuntu LTS** : `apt` depuis le dépôt signé ; AppImage sous `Xvfb`.
    - **Fedora** (conteneur) : `dnf` depuis le dépôt signé.
    - **Presse-papiers** : `clipboard_probe` (copie et collage par gpui) contre `wl-copy`/`wl-paste` sous `weston`
      sans écran (Wayland) et contre `xclip` sous `Xvfb` (X11), dans les deux sens. C'est la vérification que J12
      avait laissée (l. 731).
  - `docs/ux-pass.md`, section « Essais » : une ligne par essai avec, au choix :
    - le lien du job de CI vert ;
    - « non vérifié, à faire par le propriétaire » (compte macOS neuf sur macOS 14 et 15, avertissements de
      Gatekeeper et de SmartScreen à l'écran, notifications, Wayland et X11 sur une vraie session) ;
  - `trials_table_has_evidence` : aucune ligne « vert » sans lien.
- [ ] **Step 0 :** images de runners disponibles (macOS 14 et 15, `windows-2025`, `ubuntu-24.04`) et paquets
  `weston`, `wl-clipboard`, `xclip` ; dépôt bac à sable de J14a T12 prêt (sinon les jobs de mise à jour attendent, et
  le rapport le dit).
- [ ] **Step 1 :** `trials_table_has_evidence` rouge (lignes vides) ; jobs lancés une première fois (attendus en
  échec ou en attente).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 trials_table` → FAIL.
- [ ] **Step 3 :** écrire les scripts ; lancer `vm-trials.yml` par `gh workflow run` (aucun runner sur le Mac du
  propriétaire) ; corriger ce qu'ils trouvent (retouches), ou ouvrir une ligne placée.
- [ ] **Step 4 :** jobs verts, ou rouges et expliqués dans le tableau ; même commande → PASS.
- [ ] **Step 5 :** commit « essais : machines virtuelles en CI, presse-papiers Linux, liste du propriétaire ».

### Task 8 : banc de la recherche des sessions (J7f)

> **Amendement (pré-vol J14, C17)** : la ligne 392 ne reste jamais ouverte. Sous 3 s : T9 la passe à `[x]` « recherche
> plein texte sans index : médiane <m> s sur 1 Gio ». À 3 s ou plus : le coordinateur écrit la tâche d'index dans J14l
> avant que J14l parte (amendement de plan, pas décision du propriétaire), et J14l coche la ligne.
>
> **Amendement (contrôleur, J4a T12)** : la même tâche rejoue aussi les bancs d'onglets de J4a (`#[ignore]`,
> `nice -n 10`, une fois chacun) : `bench_paint_200_tabs` (≤ 8 ms, variante CoreText comprise) et
> `bench_daemon_memory_per_terminal` (≤ 28 Mio pour 5 000 × 200, coût marginal). Les deux budgets viennent des
> errata J4a T12 de la spec J4 (cellule alacritty de 24 o ; mise en page gpui ≈ 27 µs par onglet, sans fenêtrage,
> §5.6). Décision écrite dans `docs/ux-pass.md` : dans le budget, rien à faire ; au-delà, le coordinateur écrit la
> tâche (historique compact du démon, ou allègement des éléments de la barre) dans J14l avant que J14l parte.

**Files :** Modify `docs/ux-pass.md` (section « Recherche des sessions »), `docs/features.md` (seulement au-delà de
3 s) ; Test : `benches/chat_search.rs` (J7f), lancé tel quel.

**Interfaces :**
- Consumes : banc de J7f et son générateur de corpus (relevés au Step 0) ; machine de référence (le Mac du
  propriétaire, spec §5.15).
- Produces :
  - mesure : 1 Gio de transcriptions synthétiques générées dans un dossier temporaire, recherche de J7f, médiane et
    p95 sur 10 requêtes ;
  - **décision** (spec §5.15) : sous 3 s, pas d'index, écrit avec la sortie du banc ; à 3 s ou plus, ligne ouverte
    dans `docs/features.md` pour **J14l**, avec la mesure ;
  - le dossier du corpus est supprimé à la fin.
- [ ] **Step 0 :** `uptime` et `sysctl -n hw.ncpu` : si la charge dépasse le nombre de cœurs, attendre et prévenir le
  coordinateur ; place libre (2 Gio) ; nom exact du banc et de son générateur (`grep -n "chat_search"
  docs/superpowers/plans/2026-12-24-j7f-cycle-historique.md`).
- [ ] **Step 1 :** générer le corpus : `nice -n 10`, dans `$TMPDIR/nyris-bench-<date>`.
- [ ] **Step 2 :** `nice -n 10 cargo bench -j 3 --bench chat_search` (corpus pointé par la variable du banc de J7f).
- [ ] **Step 3 :** écrire la décision ; supprimer le corpus (`rm -rf "$TMPDIR/nyris-bench-<date>"`).
- [ ] **Step 4 :** commit « recherche des sessions : banc rejoué, décision sur l'index ».

### Task 9 : `1.0.0-rc.1`, `features.md`

**Files :** Modify `Cargo.toml` racine (`[workspace.package] version = "1.0.0-rc.1"`), `docs/release/notes/
1.0.0-rc.1.md` (notes, en français et en anglais), `docs/features.md`, `docs/ux-pass.md` (bilan) ; Test : la suite
complète, la CI de publication de J14a.

**Interfaces :**
- Consumes : flux de publication de J14a T9 (étiquette → canal RC) ; vérifications de J14a T13 (plancher `signing`,
  chemin A à blanc) ; notes lues par J14b (`UpdateNotesGet`) et J14f (« Nouveautés »).
- Produces :
  - version `1.0.0-rc.1` partout où J14a la lit (`build_signing`, manifeste, paquets) ; version du protocole
    inchangée ;
  - notes de publication : ce que fait Nyris, ce qui reste après la v1 (renvois au §8 de la spec), ce que l'essai
    manuel du propriétaire doit couvrir ;
  - `docs/features.md` : ligne 787 cochée ; cases de J12 l. 731, §17 et J7f l. 392 annotées.
- [ ] **Step 0 :** J14a à J14g fusionnés (J14i : dire s'il l'est) ; actions du propriétaire de J14a faites (clés,
  environnements, décision de chemin) : **sinon, la tâche s'arrête après le commit de version et le dit** ; CI verte
  sur `j3-projets`.
- [ ] **Step 1 :** `nice -n 10 cargo build -j 3 -p nyris-pty-host -p nyris-daemon` puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3` → PASS (suite complète,
  une fois) ; clippy du workspace ; clippy Windows du démon
  (`nice -n 10 cargo clippy -j 3 -p nyris-daemon --target x86_64-pc-windows-msvc --all-targets -- -D warnings`).
- [ ] **Step 2 :** version et notes ; `docs/features.md`.
- [ ] **Step 3 :** commit « version 1.0.0-rc.1, notes, features.md ».
- [ ] **Step 4 :** **feu vert du propriétaire** relayé par le coordinateur ; puis `git tag -s v1.0.0-rc.1` (ou `-a`
  sans clé de signature de commit) et `git push origin v1.0.0-rc.1` ; suivre le flux de publication jusqu'au manifeste
  RC publié ; lancer `vm-trials.yml` sur l'étiquette.
- [ ] **Step 5 :** rapport : lien de la publication, jobs d'essai, liste du propriétaire restante.

## `docs/features.md` : lignes de J14h

| Ligne | Contenu | Tâche | Après J14h |
|---|---|---|---|
| 787 | Passe UX complète, puis passe accessibilité | T1–T6 | `[x]` si le Step 0 de T5 trouve les rôles AccessKit atteignables (« tableau dans `docs/ux-pass.md` ; lecteurs d'écran : liste du propriétaire ») ; sinon `[~]` « rôles et noms : décision du propriétaire » |

Reports annotés (spec §8.2) : architecture §17, essais en machines virtuelles → « J14h T7 » ; J12 l. 731,
presse-papiers Linux → « J14h T7 » ; J7f l. 392, index de recherche des sessions → « J14h T8 : <décision et
mesure> ». La grille de J14h s'applique aussi à la fin de chaque plan de parité (J14j à J14z) : une ligne par écran
neuf dans `docs/ux-pass.md`.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Grille UX et accessibilité à la fin de chaque plan de parité, une ligne par écran neuf | J14j à J14z |
| Index de recherche des sessions, si le banc dépasse 3 s | J14l |
| Rôles et noms AccessKit, si gpui 0.3 ne les expose pas (décision du propriétaire) | coordinateur |
| Lecteurs d'écran, Gatekeeper et SmartScreen à l'écran, compte macOS neuf | action du propriétaire |
| Publication de `v1.0.0` sur Stable | J14w |

## Self-review

- **Couverture de la spec** : §5.15 point par point → passe UX par grille et tableau (T1 à T4), passe accessibilité
  (T5 clavier, rôles, cibles, animations ; T6 contraste et lecteurs d'écran), essais (T7 : macOS, Windows 11, Ubuntu,
  Fedora, presse-papiers dans les deux sens), index des sessions (T8), fin de chaîne `1.0.0-rc.1` (T9). §5.33 : pastille
  annoncée une fois, tableaux navigables, modes annoncés, éléments décoratifs ignorés (T5).
- **Numéros** : aucun pris.
- **Pas de place-holder** : les tests de T2 à T4 sont nommés au fil des constats (exemples donnés), puisque les
  constats sont le produit de la passe ; leur forme est fixée (un test headless par état corrigé). L'API AccessKit et
  les runners sont au Step 0, avec leur repli.
- **Cohérence des noms** : `ScreenId`, `all_screens`, `PAIRS`, `clipboard_probe` gardent le même nom d'une tâche à
  l'autre.
