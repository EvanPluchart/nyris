# J4 — Onglets, splits et fenêtres : conception

Date : 2026-12-24. Spec parente : `2026-12-17-nyris-architecture-design.md` (§5, §6, §19 bis). Specs voisines :
`2026-12-18-j1-design.md` (§5.4 coquille, §5.5 raccourcis, §5.6 accessibilité), `2026-12-18-j2-terminal-design.md`
(§5.4 persistance, §5.7 point 6 dispositions, §8 stationnement), `2026-12-21-j3-projets-sidebar-design.md` (§5.5
dispositions par espace, §8 reports vers J4, errata). Code lu sur `j3-projets` : `nyris-runtime/src/layout.rs`,
`nyris-app/src/{workspace,shell,floating,main,menus}.rs`, `keymap/{defaults,mod}.rs`, `nyris-daemon/src/server.rs`,
`proto/nyris/v1/*.proto`. Orca lu au commit `aa011193` (MIT). gpui 0.3.0 et gpui-kit 1.0.0 (Apache-2.0) lus pour
les fenêtres, le glisser-déposer et l'accessibilité. Aucun code GPL lu (crates `terminal`, `terminal_view`,
`settings`, `workspace`, `pane` de Zed, Kitty, Ghostty) ; le comportement de Zed n'est cité que d'usage.

**Mode de décision.** Le propriétaire est absent et a délégué toutes les décisions de J4. Elles sont tranchées depuis
ses habitudes (Orca tous les jours, un worktree par tâche, beaucoup de terminaux et d'agents, Mac AZERTY) et en
choisissant entre Orca, T3Code et Zed. Chaque choix est écrit « Décision : … — pourquoi » et relevé au §9 avec son coût
en cas d'erreur. Le dépôt est public : aucune donnée du propriétaire n'apparaît ici.

## 1. Intention

- **Travailler comme dans Orca, au clavier** : chaque espace (J3) a sa barre d'onglets ; un onglet porte un arbre de
  splits ; ⌘T, ⌘D, ⌘W, Ctrl-Tab font ce que les doigts du propriétaire attendent.
- **Retrouver tout après un redémarrage** (architecture §19 bis, condition de reprise de J4) : fenêtres, espace de
  chaque fenêtre, onglets, splits et leurs tailles, onglet actif, panneau actif, historique des terminaux.
- **Beaucoup de terminaux sans payer pour ceux qu'on ne voit pas** : un onglet caché lâche ses vues (reporté de J2
  §8) ; l'écran revient de l'instantané du démon.
- **Plusieurs fenêtres** : un espace dans sa propre fenêtre, un onglet arraché dans une fenêtre à lui, comme Orca.
- **Le cadre avant le contenu** : la barre d'onglets et les splits savent porter un chat (J7), un éditeur (J9), un
  diff ou une PR (J5), un navigateur (J12), un plugin (J8) ; J4 n'en crée aucun, il les transporte sans les perdre.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs.** À la fin de J4 :
1. chaque espace (et « Hors projet ») a une barre d'onglets : nouvel onglet, fermer, renommer, épingler, couleur,
   réordonner (souris et clavier), titre automatique, carte au survol ;
2. un onglet porte un arbre de splits ; glisser un onglet sur le bord d'un panneau l'y fusionne en split, glisser un
   panneau sur la barre en fait un onglet ; zoom d'un panneau, égalisation, séparateurs au clavier ;
3. Ctrl-Tab dans l'ordre d'usage récent, onglet suivant / précédent, aller à l'onglet 1–9 ;
4. un onglet caché depuis 30 s lâche ses vues (4 onglets récents gardés chauds 5 min) ; son écran revient de
   l'instantané du démon ;
5. plusieurs fenêtres : nouvelle fenêtre, espace déplacé vers une nouvelle fenêtre, onglet arraché vers une fenêtre
   d'onglets (glisser hors de la fenêtre ou menu), retour à la fenêtre d'origine ; positions et écrans gardés ;
6. **reprise** : quitter, `nyris daemon stop`, `kill -9` du démon ou redémarrage de la machine rouvre les mêmes
   fenêtres (positions et tailles à partir de J4c ; après J4a, la fenêtre unique rouvre à sa taille par défaut), espaces, onglets, splits, onglet et panneau actifs, historique des terminaux ;
7. palette de saut ⌘J (espaces, projets, onglets ouverts, création d'un worktree, actions rapides) ;
8. `defaultTabs` d'`orca.yaml` / `nyris.yaml` ouverts à la création d'un worktree (reporté de J3) ;
9. titre de fenêtre avec indicateur d'attention, zoom de l'interface, menus Fichier / Affichage / Fenêtre ;
10. barre d'état à éléments masquables, avec l'élément « Ressources » ;
11. tout le reste de la section J4 de `docs/features.md` et des reports vers J4, ou déplacé avec sa raison (§8).

**Non-objectifs** : onglets de chat (J7), d'éditeur et Quick Open ⌘P (J9), de diff, de PR et de git (J5), de
navigateur et omnibox (J12), de plugin (J8) ; barre de droite (J5) ; rail d'icônes (J8) ; groupes d'onglets côte à
côte façon VS Code (J9) ; stationnement côté démon (J11).

**Anti-objectifs** :
- un terminal tué parce qu'un onglet a été caché, déplacé, arraché ou parce qu'une fenêtre s'est fermée ;
- un onglet perdu parce qu'une app J3 a réécrit la disposition (§5.3) ;
- un bouton qui crée une sorte d'onglet que J4 ne sait pas afficher ;
- un raccourci par défaut qui vole une frappe utile au shell sous Linux et Windows (Ctrl+lettre nu) ;
- un onglet ou une fenêtre qu'on ne peut atteindre qu'à la souris ;
- du code GPL lu ou repris.

## 3. Contraintes

- **Numéros du protocole** : sur `j3-projets` HEAD, `Request` va jusqu'à 44, `Response` 21, `Event` 11, migration
  `0007`. Ces numéros sont ceux que J3c s'était réservés (`Request` 33–44, `Response` 16–21, `Event` 10–11), déjà sur
  HEAD ; seul J3d prend encore `Request` 45–46 et `Response` 22, sans `Event` ni migration (plan
  `2026-12-22-j3d-organisation.md`, tableau des numéros). Aucun report de J3c ne touche `TerminalCreate`,
  `TerminalInfo`, `Status` ni `0008`. J4 démarre donc après J3d : premiers libres `Request` 47,
  `Response` 23, `Event` 12, `TerminalCreate` 8, `TerminalInfo` 10, `Status` 7, migration `0008`. **J4 n'ajoute aucune
  requête, réponse ni événement** (§5.3) ; il prend `TerminalCreate` 8–9, `TerminalInfo` 10–11, `Status` 7–8 et la
  migration `0008`. `Request` 47, `Response` 23 et `Event` 12 restent libres pour J5.
- **Protocole additif** ; nouvelle capacité `layout.tabs.v1`, annoncée par le démon et par le client (§5.3).
- **Le démon reste aveugle aux dispositions** (J2 §5.7 point 6) : il garde le JSON tel quel ; il ne lit que la version
  `v` de la racine, pour protéger les clients qui ne savent pas la lire (§5.3).
- **Aucune dépendance nouvelle** : `TabBar` vit dans gpui-component (`tab/tab_bar.rs:52`) et enveloppe `gpui_base::Tabs`
  (rôles AccessKit `TabList` / `Tab`) ; il s'atteint par `gpui_kit::component::…`, déjà employé (`shell.rs:14`).
  `resizable` est déjà employé (`shell.rs`, et `workspace.rs` pour les splits de J2) ; `split_placement_at` est une
  fonction pure de gpui-base (`dock/drag.rs:269`). Aucun crate du kit ne pose `Role::TabPanel` : Nyris le pose. Le
  `PaneTree` du dock de gpui-kit n'est pas repris (§4).
- **gpui 0.3.0, glisser** : `App.active_drag` est un champ unique de l'app, effacé à **tout** relâché de la souris
  (`window.rs:6988-6997`) : `on_drop` ne se déclenche jamais hors d'une fenêtre, et l'arrachement d'onglet se fait à la
  main, par un écouteur de relâché dans la fenêtre source (§5.8). Les déplacements et le relâché hors de la fenêtre
  arrivent bien à la fenêtre source (AppKit sous macOS, `SetCapture` sous Windows). Le glisser d'onglet ne porte
  **jamais** `.external_drag_payload` : sinon, en sortant de la fenêtre, il devient une session de glisser du système et
  la fenêtre source ne suit plus le pointeur (`window.rs:6783-6808`). gpui n'a pas de position globale de la souris :
  elle se calcule `window.bounds().origin + mouse_position()` ; que `bounds()` soit le cadre ou la zone de contenu sous
  macOS est à établir en J4c T5.
- **gpui 0.3.0, autres** : pas de geste à deux doigts sur macOS ; `MouseButton::Navigate` vient du balayage à **trois
  doigts ou de la Magic Mouse** (`NSEventType::Swipe`) et des boutons 3/4 (`events.rs:223-248`) (§5.11).
  `Window::window_bounds()`, `Context<T>::observe_window_bounds(window, cb)`, `PlatformDisplay::uuid()`,
  `WindowOptions.display_id`, `set_rem_size`, `on_modifiers_changed` existent. Sous Wayland, `bounds()` a une origine
  forcée à 0 et l'UUID d'écran vient du nom de sortie (`gpui_platform_linux wayland/window.rs:935,1183`,
  `wayland/display.rs:33`) : ni position globale ni position restaurée (§5.8).
- **Licences** : comportements et valeurs d'Orca crédités dans `THIRD_PARTY_NOTICES.md` (largeurs d'onglet,
  couleurs d'onglet, zones de dépôt, délais de stationnement, ordre des titres, règles de restauration des fenêtres) ;
  aucun fichier d'Orca repris tel quel.
- **Machine du propriétaire** : macOS 27, AZERTY. ⌘+chiffre passe par les équivalents de touches
  (`keymap::uses_key_equivalents`) ; J4 l'étend (§5.10).

## 4. Approches considérées

Où vivent les onglets :

| | Forme | Pour | Contre |
|---|---|---|---|
| **A. Dans le document `ws:<id>` existant, racine `tabs`** (décision) | un document par espace : liste d'onglets, chacun son arbre de splits | une seule écriture versionnée par geste (fusionner deux onglets, arracher un onglet) ; `reconcile` voit tous les terminaux de l'espace d'un coup ; ce que J3 §5.5 avait annoncé (« J4 y ajoutera les onglets ») | une app J3 ne sait pas lire le document : il faut une garde (§5.3) |
| B. Une disposition par onglet (`ws:<id>/<tab>`) plus une liste | réutilise `Workspace` tel quel, un par onglet | deux à trois documents par geste, sans transaction ; deux écrivains par espace qui se refusent l'un l'autre (`conflict`) ; un terminal d'onglet caché semble orphelin pour les autres et serait adopté deux fois |
| C. Tables `tabs` / `panes` dans le démon | — | le démon devient propriétaire de la forme des vues, contraire à J2 §5.7 ; migration lourde ; le mobile (J11) aurait deux modèles |
| D. Le dock de gpui-kit (`PaneTree`, `DockAreaState`) | — | second modèle à côté du JSON partagé avec la CLI et demain le mobile ; pas d'arrachement entre fenêtres |

A est retenue.

Modèle des onglets : Orca a deux niveaux (groupes d'onglets en arbre, chacun sa barre, et dans un onglet de terminal un
arbre de panneaux) ; Zed et iTerm n'en ont qu'un (une barre, chaque onglet son arbre). **Décision : un niveau en J4 —
une barre par espace, chaque onglet un arbre de splits dont les feuilles sont de toute sorte** — pourquoi : le
propriétaire travaille en terminaux et agents, où l'arbre de panneaux d'Orca fait déjà tout ; les groupes côte à côte
servent surtout à mettre un éditeur à côté d'un autre (J9). Le format les admet déjà (un nœud `tabs` pourra vivre dans
un split, §5.2) : les ajouter en J9 ne demande ni migration ni nouveau nom.

## 5. Conception

### 5.1 Vocabulaire

- **Fenêtre** : fenêtre système de Nyris. Deux sortes chez nous (Orca en a davantage : `main | project | bot |
  workspace | tab`, plus les fenêtres compagnes `dashboard | space`, `app-window-registry.ts:4-8` ; Nyris garde
  l'équivalent de `main` / `workspace` et de `tab`) : **fenêtre complète** (barre de gauche, barre d'onglets, zone, barre d'état ; montre
  un espace ou aucun) et **fenêtre d'onglets** (sans barre de gauche ; montre les onglets d'un espace qui lui ont été
  confiés).
- **Espace** : celui de J3 (worktree, dossier, ou « Hors projet » = `main`).
- **Onglet** : entrée de la barre d'un espace ; porte un arbre de splits, un titre, une couleur, une épingle.
- **Panneau** : feuille d'un arbre : un terminal, ou une **vue typée** (`chat`, `editor`, `diff`, `pr`, `browser`,
  `plugin`, …) que J4 transporte et affiche comme un emplacement (§5.6).

### 5.2 Document de disposition v2

Format ouvert de J2a (`layout.rs`) étendu ; toujours du JSON opaque pour le démon, toujours lu par `nyris-runtime`
(app et CLI partagent le code) :

```json
{ "v": 2, "tabs": [
    { "id": "t-0193…", "tree": { "split": "h", "sizes": [640, 640], "children": [
        { "terminal": "8f…", "active": true }, { "terminal": "a1…" } ] },
      "title": "Serveur", "label": "Dev", "color": "green", "pinned": true,
      "zoomed": "8f…", "window": "w-0193…", "unread": true },
    { "id": "t-0194…", "tree": { "view": "editor", "id": "v-…", "state": { } } }
  ],
  "active": "t-0193…", "mru": ["t-0194…", "t-0193…"] }
```

- **Version** : Décision : la racine porte `"v": 2` — pourquoi : les groupes de J9 (ou toute forme future) seront
  protégés par la même garde, sans second dessin ; un entier coûte peu. Un client ne sait écrire qu'une version ≤ à
  son niveau (`layout.tabs.v1` = « j'écris jusqu'à 2 »). Décision : l'app n'écrit jamais un document dont elle ne sait
  pas lire la version — pourquoi : sinon J4 effacerait un document J9 exactement comme J3 effacerait un J4. Un tel
  document (ou un document illisible) passe en **lecture seule** : aucune écriture, même au geste, et un toast « Ces
  onglets viennent d'une version plus récente de Nyris ».
- **Racine** : objet avec une clé `tabs` (liste non vide d'onglets) = document v2 (`v` absent vaut 2). Sinon, nœud J2/J3 nu : lu comme
  **un seul onglet** qui le porte. Décision : réécrit en v2 à la première modification — pourquoi : aucune migration de
  données, et les dispositions `ws:` de J3 deviennent l'onglet 1 sans geste.
- **Onglet** : `id` (`t-` + UUIDv7, créé par l'app ou la CLI), `tree` (nœud J2/J3), `title` (titre choisi, 128
  caractères comme `MAX_PANE_TITLE`), `label` (titre fourni à la création : `defaultTabs`, commande rapide, `nyris term
  new --title`), `color` (nom d'une des 9 couleurs, §5.9), `pinned`, `zoomed` (feuille agrandie), `window` (fenêtre
  d'onglets qui le montre, §5.8), `unread` (sonnerie pendant qu'il était caché). Clés inconnues gardées, comme J2a.
- **Feuilles** : `{"terminal": id, "active"?}` comme avant ; vue typée `{"view": "<sorte>", "id": "v-…", "active"?,
  …}`, ses autres clés gardées sans être lues. Au plus une feuille active par onglet (la règle de J2a vaut désormais
  par onglet).
- **`active`** : onglet actif de la fenêtre complète ; **`mru`** : identifiants du plus ancien au plus récent, 30 au
  plus (Orca : `recentTabIds`, newest last).
- **Bornes** : 200 onglets par document, 64 panneaux par onglet. Décision : seuls les gestes sont refusés (toast) ;
  `parse` et `reconcile` acceptent toute taille — pourquoi : l'adoption et la CLI peuvent dépasser la borne, et un
  document refusé à la lecture resterait en lecture seule pour toujours ; la vraie limite est la taille de trame. Un
  document mal formé reste « illisible, laissé tel quel » (J2a), en lecture seule.
- **Où** : `main` et `ws:<id>`. `floating` reste un arbre nu (ses onglets de navigateur et de Markdown sont J12 et J9).
- **Groupes à venir** (J9) : un nœud `{"tabs": […], "active": …}` pourra apparaître dans un split ; J4 n'en écrit
  pas ; un tel document portera `"v": 3` et sera en lecture seule pour J4 (ci-dessus).

**`reconcile` v2** (`layout.rs`, fonction pure). Décision : il accorde tous les onglets à la fois — pourquoi : par
onglet, un terminal d'un onglet caché paraîtrait absent et serait adopté une seconde fois :
1. retire de chaque onglet les panneaux de terminal absents de la liste ou sortis avec 0 (règle J2) ; un onglet vidé
   disparaît (Orca : fermer le dernier panneau ferme l'onglet) ; les vues typées ne sont jamais retirées ;
2. un terminal vivant de l'espace absent de tous les onglets devient **un nouvel onglet en fin de barre**, non actif
   sauf si le document était vide, avec `label` = `TerminalInfo.tab_title` et `color` = `tab_color` (§5.3) ;
   ordre : celui de `TerminalList` (création) ;
3. `active` absent ou disparu : le plus récent de `mru` encore présent, sinon le premier onglet ; une feuille active
   par onglet, la première si aucune ; `mru` purgé des disparus.

**CLI** : Décision : `nyris term new` ouvre désormais un **nouvel onglet** actif — pourquoi : même geste que ⌘T, ce
qu'annonçait le plan J2b point 12 ; `--split right|down` garde l'ancien comportement (à droite ou sous le panneau
actif de l'onglet actif) ; `--title <t>` pose `tab_title`. `--background` inchangé. Décision : face à un démon sans
`layout.tabs.v1`, `term new` agit comme `--split right` et n'écrit jamais de document v2 — pourquoi : un démon J3 n'a
pas de garde, et une app J3 branchée sur lui effacerait ensuite ce document. Document v2 déjà enregistré et démon
sans la capacité : la CLI refuse, avec le même message que l'app (« Redémarrer le démon »).

### 5.3 Démon et protocole

- **Capacité `layout.tabs.v1`** (`CAP_LAYOUT_TABS`), annoncée par le démon J4 et par les clients J4 (app, CLI).
- **Garde des vieux clients**. Décision : le démon refuse aux clients sans `layout.tabs.v1` d'écrire sur un document
  v2 — pourquoi : une app J3 lit un document v2 comme illisible, reconstruit un arbre depuis les terminaux et l'écrit
  à son premier geste, ce qui effacerait tous les onglets :
  - le nom est d'abord normalisé par `layout_name` (`""` → `main`, ce qu'envoie la CLI) ; puis `expected_version`
    est comparée (`conflict` d'abord) ; enfin, si le document enregistré a une racine objet dont la version (`v`, 2
    si absente avec `tabs`, 1 pour un arbre nu) dépasse le niveau du client (1 sans `layout.tabs.v1`, 2 avec) :
    refusé, code `layout_too_new`, rien d'écrit. Décision : `conflict` avant `layout_too_new` — pourquoi : une app J3
    relit une fois, reçoit `layout_too_new` et s'arrête (son écrivain journalise et se pose, `workspace.rs:309-312`) :
    aucune boucle ;
  - `LayoutChanged` d'un tel document n'est pas poussé à ces connexions.
  Une app J3 face à un démon J4 montre donc les terminaux de l'espace côte à côte (sa reconstruction), sans pouvoir
  rien écrire : mode dégradé sûr, le temps de mettre l'app à jour. Dégradé seulement : sa reconstruction s'attache à
  tous les terminaux de l'espace (onglets cachés compris) et les redimensionne à son split. Une CLI J3 refuse déjà un document illisible avant
  de créer un terminal (`nyris-cli` `layout::parse`).
- **Nom de disposition `ui.windows`** ajouté à la liste blanche de `layout_name` (précédent : `ui.sidebar`), poussé
  seulement aux connexions `layout.tabs.v1` : document de l'app, opaque pour le démon (§5.8).
- **Titre et couleur d'onglet à la création** : `TerminalCreate.tab_title = 8`, `TerminalCreate.tab_color = 9`
  (chaînes, vides = aucun) ; rendus par `TerminalInfo.tab_title = 10`, `TerminalInfo.tab_color = 11`. Migration
  **`0008_tab_hints.sql`** : `ALTER TABLE terminals ADD COLUMN tab_title TEXT; ALTER TABLE terminals ADD COLUMN
  tab_color TEXT;` — pourquoi en base : un terminal de `defaultTabs` créé app fermée, puis un redémarrage avant toute
  adoption, doit encore arriver avec son titre.
- **Ressources** : `Status.resident_bytes = 7` (mémoire résidente actuelle du démon, 0 = inconnue) et
  `Status.terminals_live = 8`. Lecture : `proc_pidinfo(PROC_PIDTASKINFO)` / `task_info` (macOS ; pas `getrusage`, qui
  rend le pic), `/proc/self/statm` (Linux), `GetProcessMemoryInfo` (Windows). Rien à reprendre de `process_inspect`,
  qui vit dans `nyris-pty-host` et ne donne que le groupe de premier plan et le dossier.
- **Aucune requête nouvelle** : les onglets voyagent par `LayoutGet` / `LayoutSet` / `LayoutChanged`, les fenêtres
  aussi ; la palette ⌘J lit l'instantané de projets et les documents `ws:`.
- **Démon J3 face à une app J4** : c'est **le premier lancement normal après une mise à jour**, pas un cas rare — le
  démon est détaché et survit à l'app (`daemon_state.rs:29` ne fait qu'afficher l'écart de version). Décision : l'app
  n'écrit un document v2 que si le démon annonce `layout.tabs.v1` — pourquoi : un démon J3 n'a pas la garde, et une
  app J3 branchée sur lui effacerait les onglets. Sans la capacité :
  - document enregistré **nu** : l'app reste sur un arbre nu (un seul onglet, barre d'onglets masquée, ⌘T scinde comme
    en J3) ;
  - document enregistré **v2** (démon rétrogradé, ou relancé par un binaire plus ancien) : Décision : le document
    passe en lecture seule ; l'app n'écrit rien, jamais un arbre nu — pourquoi : son écrivain écrirait sinon l'arbre
    reconstruit au premier geste (`workspace.rs:905-909`) et effacerait tous les onglets en silence ;
  - dans les deux cas, une seule fenêtre non restaurée (`ui.windows` serait refusé) et un toast « Démon trop ancien :
    onglets et fenêtres indisponibles » avec le bouton **« Redémarrer le démon »** (`nyris daemon stop` puis
    relance ; les terminaux survivent par le pty-host, J2 §5.1). Décision : ce bouton plutôt qu'une consigne —
    pourquoi : sans lui, J4 paraît cassé jusqu'à un `nyris daemon stop` tapé à la main.

### 5.4 Modèle de l'app

- Décision : **une liaison au démon par app** — pourquoi : avec plusieurs fenêtres, une connexion par fenêtre
  doublerait projets, état, reconnexion, et mettrait deux écrivains sur un même document. La connexion, la
  reconnexion, l'état du démon et `ProjectsModel` sortent de `Shell` vers une entité globale `Link` ; `Shell` devient
  la vue d'une fenêtre.
- **Un `SpaceDoc` par document** (`main`, `ws:<id>`), dans un registre global : arbre v2, écrivain, version, file
  `written`, `reconcile` — la mécanique actuelle de `Workspace` (écritures ordonnées, `conflict` relu et réaccordé,
  écho reconnu), qui reste **le seul écrivain** de son document. Chargé quand une fenêtre ou la palette en a besoin,
  gardé ensuite (quelques Kio).
- **Vues par fenêtre** : une `TabArea` par fenêtre montre les onglets du `SpaceDoc` qui lui reviennent (fenêtre
  complète : ceux sans `window` ou dont la fenêtre n'existe plus ; fenêtre d'onglets : ceux qui la nomment) et garde
  les `TerminalView` des onglets visibles et chauds. Le terminal flottant devient un `SpaceDoc` à arbre nu, sans barre
  d'onglets : une seule mécanique d'écriture dans l'app.
- **Écritures retenues** : changer d'onglet (Ctrl-Tab, clic, 1–9) met à jour `active` et `mru` localement et ne les
  écrit qu'après 300 ms sans autre changement (`ACTIVE_SAVE_DELAY` de J2c1) ; `unread` n'est écrit qu'en passant de
  faux à vrai, et effacé avec l'activation dans la même écriture. Décision : les écritures retenues des `SpaceDoc` sont
  vidées de façon synchrone dans `on_app_quit` et à la fermeture d'une fenêtre, avant que le drapeau « fermeture »
  n'arrête les écritures d'`ui.windows` — pourquoi : sinon le dernier changement d'onglet avant ⌘Q est perdu.
- `Shell::mount` (J3b) ne jette plus l'espace quitté : ses vues suivent la règle de stationnement (§5.5).

### 5.5 Stationnement des onglets cachés (reporté de J2 §8)

Mécanique déjà construite pour le flottant (J2c2, `Workspace::park` / `unpark`) : vues lâchées, flux détachés
(`TerminalDetach`), rien de peint ni gardé côté app ; au retour, `TerminalAttach` rend l'instantané (écran et curseur)
et l'historique se relit à la demande (J2 §5.2). Les terminaux tournent dans le démon, qui parse tout : aucune sortie
n'est perdue.

- **Quand** (Orca : `terminal-hidden-view-parking.ts:11-17`, 30 s et 6 onglets chauds 5 min ; 4 espaces gardés) —
  **Décision : un onglet caché est stationné après 30 s ; les 4 onglets cachés les plus récents de l'app (tous espaces
  confondus) restent chauds 5 min** — pourquoi : Ctrl-Tab entre deux onglets reste instantané, et 4 plutôt que 6 parce
  que notre retour coûte peu (instantané local ~625 Ko pour 120×40 et 5 000 lignes, mesure du spike J2) alors qu'une
  vue chaude reçoit encore des images.
- Un onglet chaud caché garde son flux mais n'est pas peint ; l'espace quitté suit la même règle (fini le
  « tout jeter » de J3b).
- **Sonnerie** dans un onglet caché : `unread` dans le document, pastille ambre sur l'onglet, effacée à l'activation
  (le non-lu d'espace de J3 reste).
- `nyris_app` garde le réglage `tabs.park_after_s` (défaut 30, 0 = jamais, pour mesurer) dans `settings.json`.

### 5.6 Barre d'onglets et onglets

```
┌ ● Serveur ✕ │ ● claude ✕ │ ◆ Tests ✕ │ Terminal 4 ✕ │ +  ▾ ┐   hauteur 32 px, défile à l'horizontale
└──────────────────────────────────────────────────────────────┘   onglet actif : fond de la zone, trait de couleur 2 px
```

- **Largeur** : au contenu, 88 à 220 px, les plus larges rétrécissent d'abord (Orca : `tab-width-rules.ts`) ;
  au-delà, défilement horizontal (molette verticale convertie), onglet ouvert ramené en vue. Pas de fenêtrage
  (Orca le fait à 100 onglets ; gpui peint 200 onglets sans liste virtuelle, mesuré au plan, §5.12).
- **Épinglés** : toujours en tête, jamais mêlés aux autres par un déplacement (Orca : `partitionPinnedTabOrder`) ;
  fermer un épinglé demande confirmation (défaut Orca `confirmClosePinnedTab`), « Fermer les autres / à droite » les
  épargne, le clic milieu ne les ferme pas.
- **Titre automatique** (Orca : `tab-title-resolution.ts:104-121`, ramené à ce que J4 connaît) : `title` choisi, sinon
  `label`, sinon titre OSC du panneau actif (`TerminalInfo.title`), sinon nom du dossier courant (« api · 2 » s'il y
  en a deux), sinon « Terminal N ». Le titre généré depuis la première invite d'un agent → J6.
- **Carte au survol** (Orca : `TabHoverCard.tsx`) : seulement quand le titre est tronqué ; titre complet, dossier,
  commande en cours (sonde de J2c1), nombre de panneaux ; délai 600 ms (Orca : `TabStripTooltipProvider.tsx:4`).
- **Fermer** : bouton ✕ au survol et sur l'actif, clic milieu (ses actions par défaut annulées, Orca :
  `middle-button-default-guard.ts`, sinon X11 colle la sélection primaire), ⌘W. Un panneau qui exécute une commande
  : la confirmation de J2c1 liste toutes les commandes de l'onglet. Fermer un onglet ferme ses terminaux (comme fermer
  ses panneaux).
- **Menu contextuel** (Maj-F10 aussi) : Renommer, Épingler / Désépingler, Couleur (9 pastilles), Fermer, Fermer les
  autres, Fermer à droite, Scinder à droite / en bas, Déplacer vers un split ›, Déplacer vers une nouvelle fenêtre,
  Déplacer vers la fenêtre ›, Copier l'identifiant.
- **« + »** : clic = nouvel onglet de terminal ; ▾ : Nouveau terminal, Commandes rapides (J2c1). Rien d'autre tant
  qu'aucune autre sorte n'existe (pas de bouton mort).
- **Vues typées** : un panneau `view` dont J4 ne connaît pas la sorte affiche « <Sorte> — disponible dans une
  version plus récente de Nyris » et un bouton Fermer ; son JSON est gardé tel quel. Aucune commande J4 n'en crée.
- **Arrivée par la CLI** : `nyris term new` dans l'espace affiché ouvre l'onglet en tête de la file d'usage sans voler
  le focus d'un champ (règle J2c1).

### 5.7 Splits

- Feuilles de toute sorte (§5.2) ; poignées de gpui-kit `resizable`, épaisseur de J2 ; taille minimale d'un panneau
  50 px (Orca : `pane-divider-drag.ts:17`).
- **Glisser un onglet** (démarrage après 12 px, Orca `TAB_DRAG_ACTIVATION_DISTANCE_PX`) : sur la barre = réordonner ;
  sur un panneau de l'onglet affiché = zones de `split_placement_at` (35 % / 65 % : gauche, droite, haut, bas), avec
  l'aperçu de gpui-kit. Décision : centre = rien — pourquoi : gpui-base y lit « fusionner dans le groupe d'onglets »,
  et J4 n'a qu'une barre par espace (§4) ; à revoir avec les groupes de J9. Déposé sur un bord, l'arbre de l'onglet tiré est inséré à côté de ce panneau et
  l'onglet tiré disparaît. Survoler un onglet de la barre 600 ms l'active, pour viser un autre onglet. Dès J4b, le
  glisser suit les faits de gpui du §3 (relâché capté dans la fenêtre source, jamais `external_drag_payload`) : J4c
  n'a pas à le reprendre.
- **Glisser un panneau** (son en-tête, J2c1, à partir de deux panneaux) : sur un bord d'un autre panneau = déplacé ;
  sur la barre = devient un onglet.
- **Équivalents clavier et menus** : « Déplacer vers un split › à droite / en bas / à gauche / en haut de l'onglet <N> »,
  « Déplacer le panneau vers un nouvel onglet ».
- **Zoom du panneau** (Orca `terminal.expandPane`) : `zoomed` dans l'onglet, le panneau occupe tout l'onglet, un
  bandeau discret « Panneau agrandi — ⌘⇧↩ pour revenir ». **Égaliser** (Orca `equalizePaneSizes`, sans raccourci) :
  tailles égales par axe.
- **Séparateurs au clavier** (Orca : `PaneSplitResizeHandle.tsx`) : focusables (Tab dans la zone), rôle `Splitter`,
  ←/→ ou ↑/↓ 2 %, avec Maj 10 %, Début / Fin aux bornes. Décision : une poignée focusable maison dans `nyris-ui`, qui
  pilote `ResizableState` — pourquoi : la poignée de gpui-base n'est ni focusable ni `Splitter`, et la corriger
  dans gpui-kit forcerait à forker un crate de crates.io.
- Fermer le panneau actif rend le focus au voisin qui touche le bord libéré (Orca : `pane-close-focus-successor.ts`).

### 5.8 Fenêtres

- **Document `ui.windows`** (app, versionné, opaque pour le démon) :
  `{"windows": [{"id": "w-…", "kind": "full" | "tabs", "space": "<id>" | "" | null, "bounds": {x, y, w, h},
  "state": "windowed" | "maximized" | "fullscreen", "display": "<uuid>", "active_tab": "t-…"}], "focused": "w-…"}`.
  Écrit par `Link` seul (un écrivain), 500 ms après le dernier déplacement ou redimensionnement, jamais pendant une
  fermeture ni en plein écran ou réduit (Orca : `remembered-window-bounds.ts`).
- **Restauration** : au lancement, l'app lit `ui.windows` avant d'ouvrir (300 ms au plus ; au-delà, une fenêtre par
  défaut puis les autres à la connexion — budget de démarrage de l'architecture). Écran retrouvé par son UUID
  (`cx.displays()`, `PlatformDisplay::uuid`) ; absent ou fenêtre visible sur moins de la moitié de sa taille minimale
  : écran principal, centrée, ramenée à sa zone visible (Orca : même règle). Ce recadrage est à écrire : gpui retombe
  sans rien dire sur l'écran principal quand `display_id` est introuvable et ne recadre pas l'origine
  (`gpui_platform_macos window.rs:1086-1099`). Premier lancement : 1200×760 comme J1.
- **Wayland**. Décision : un onglet lâché hors de la fenêtre ouvre toujours une nouvelle fenêtre d'onglets ; le
  déposer sur une autre fenêtre de Nyris passe par le menu ; seules la taille et l'état (agrandie, plein écran) sont
  restaurés, pas la position — pourquoi : le protocole ne donne ni position globale de fenêtre ni position du
  pointeur hors de la fenêtre (§3) ; c'est aussi la pratique de Zed sous Wayland. La CI le note « position non
  restaurée ».
- **Un espace, une fenêtre complète**. Décision : un espace n'est montré que par une fenêtre complète à la fois —
  pourquoi : deux fenêtres sur les mêmes terminaux se disputeraient le pilote et la taille (J2 §5.7 point 4) ; c'est
  le comportement de Zed et de VS Code pour un dossier déjà ouvert. Activer un espace montré ailleurs met cette fenêtre au premier plan ; sa carte dans la barre porte « Dans une autre
  fenêtre ».
- **Nouvelle fenêtre** (⌘⇧N) : fenêtre complète sans espace (état vide : « Choisir un espace », ⌘J). **Déplacer
  l'espace vers une nouvelle fenêtre** (menu de carte, menu Fenêtre ; Orca « Move Workspace to New Window ») : la
  fenêtre d'origine revient à l'espace précédent de son historique (§5.11), sinon à l'état vide.
- **Fenêtre d'onglets** (Orca : `tab-window-drop.ts`, « Move Tab to New Window ») : glisser un onglet et le lâcher
  hors de toute fenêtre ouvre une fenêtre d'onglets à cet endroit (1120×740, Orca) ; le lâcher sur une autre fenêtre
  de Nyris du même espace l'y déplace. Décision : lâché sur une fenêtre d'un autre espace, il ouvre une nouvelle
  fenêtre d'onglets — pourquoi : un onglet ne change jamais d'espace, ses terminaux ont leur `workspace_id` et leur
  dossier.
  gpui ne fait pas traverser un glisser typé : la fenêtre source suit le pointeur (`on_drag_move`, les événements
  restent chez elle), capte le relâché par son propre écouteur (`on_drop` ne se déclenche pas hors fenêtre, §3) et
  compare la position globale (`bounds().origin + mouse_position()`) aux `bounds()` des fenêtres. Le menu « Déplacer vers
  une nouvelle fenêtre / vers la fenêtre › » fait la même chose sans souris.
- Le déplacement n'écrit que `window` dans l'onglet (une écriture du `SpaceDoc`) ; aucun terminal ne bouge. La barre
  de la fenêtre complète montre une puce par onglet parti ailleurs (Orca : `TabWindowStripChips.tsx`) qui met sa
  fenêtre au premier plan ; « Revenir à la fenêtre principale » retire `window`.
- **Fermer une fenêtre d'onglets** : ses onglets reviennent dans la fenêtre complète de l'espace (la clé `window`
  désigne une fenêtre disparue) ; rien ne meurt. **Fermer une fenêtre complète qui n'est pas la dernière** : elle
  sort d'`ui.windows` ; les fenêtres d'onglets de son espace restent et se rattachent à la prochaine fenêtre complète
  qui montre cet espace. Décision : **fermer la dernière fenêtre complète quitte l'app**, même s'il reste des fenêtres
  d'onglets, et **quitter garde toutes les fenêtres**, fenêtres d'onglets comprises, pour la prochaine ouverture —
  pourquoi : règle J1 étendue et comportement d'Orca ; `QuitMode::Explicit` est gardé, la décision est à nous.
- **macOS**. Décision : pas d'onglets natifs (`tabbing_identifier` absent : `setAllowsAutomaticWindowTabbing` NO) —
  pourquoi :
  ils dupliqueraient notre barre d'onglets et la commande « Fusionner toutes les fenêtres » mêlerait des espaces.
- **Titre de la fenêtre** : `<indicateur><espace> — <onglet>` ; fenêtre d'onglets : `<onglet> — <espace>`.
  Indicateur (Orca : `window-title-status-coordinator.ts`) : `● ` si un onglet de la fenêtre ou un espace vivant
  qu'aucune fenêtre complète n'affiche est non lu ; `◌ ` (« travaille ») et l'attention des agents arrivent en J6
  au même endroit.
- **Zoom de l'interface** (Orca : 1,2^niveau, pas 0,5) : ⌘= / ⌘- / ⌘0 hors d'un terminal changent `rem_size` (pas de
  10 %, de 70 % à 200 %), réglage `ui.zoom` de `settings.json`, commun à toutes les fenêtres ; dans un terminal, les
  mêmes touches gardent la taille de police de J2 (Orca : même partage selon le focus). Un zoom par fenêtre
  (« companion window zoom ») est écarté : une seule valeur suffit, les fenêtres compagnes d'Orca (tableau de bord,
  espace disque) n'existent pas encore.

### 5.9 Apparence, thèmes clair et sombre

- **Atelier** : barre d'onglets sur le jeton `sidebar` (`#121316` en sombre), onglet actif sur le fond de la zone
  (`#0e0f11`), survol `#1d1f23`, bordure `#22252a` ; équivalents du thème clair par les mêmes jetons. L'ambre
  `#e0a458` reste réservé au focus clavier et au non-lu.
- **Couleurs d'onglet** : « aucune » plus les 9 pastilles d'Orca (`TabColorPickerRow.tsx:20-82` : bleu, violet, rose,
  rouge, orange, jaune, vert, sarcelle, gris), qu'Orca stocke en hexadécimal, remappées en tons sourds. Décision :
  stockées par nom — pourquoi : un thème les teinte, ce qu'un hexadécimal figé empêche ;
  affichées en trait de 2 px en haut de l'onglet, jamais en fond : le texte garde son contraste. Chaque ton est
  vérifié à 3:1 contre le fond de la barre dans les deux thèmes (`nyris-ui` `contrast`).
- Panneau inactif à 90 % d'opacité (J2), transition 140 ms (Orca) ; aperçu de dépôt aux couleurs de gpui-kit
  habillées par nos jetons.

### 5.10 Clavier, commandes, menus

**Régions** : F6 parcourt Barre de gauche → **Onglets** (nouvelle région) → Zone → Barre d'état. Dans la barre
d'onglets (`key_context("TabBar")`) : ←/→ sélection, Début / Fin, Entrée ou Espace active et rend le focus à la zone,
Alt-←/→ déplace l'onglet, F2 renomme, Suppr ferme, Maj-F10 ou la touche menu ouvre le menu.

**Raccourcis par défaut** (frappes en toutes lettres comme `default_bindings` ; jamais un Ctrl+lettre nu hors macOS) :

| Commande | macOS | Linux, Windows | Note |
|---|---|---|---|
| Nouvel onglet de terminal | `cmd-t` | `ctrl-shift-t` | `NewTerminal` change de sens (J2b point 12) |
| Fermer l'onglet | `cmd-w` | `ctrl-shift-w` | dans un terminal, ferme le panneau, puis l'onglet avec son dernier ; sans onglet, la fenêtre |
| Fermer la fenêtre | `cmd-shift-w` | Windows `alt-f4`, Linux aucun (gestionnaire de fenêtres) | §5.8 |
| Quitter | `cmd-q` | Linux `ctrl-shift-q` ; Windows : palette, ou fermer la dernière fenêtre complète | `alt-f4` passe à Fermer la fenêtre |
| Onglet suivant / précédent | `cmd-shift-]` / `cmd-shift-[`, `ctrl-pagedown` / `ctrl-pageup` | `ctrl-pagedown` / `ctrl-pageup` | Orca ; sous AZERTY, Ctrl-PgSuiv / PgPréc est le chemin qui marche toujours |
| Même sorte suivant / précédent | `cmd-alt-]` / `cmd-alt-[` | aucun | Ctrl+Alt = AltGr sous Windows |
| Onglet récent (Ctrl-Tab) | `ctrl-tab` / `ctrl-shift-tab` | idem | §5.11 |
| Aller à l'onglet 1–9 | `ctrl-1`…`ctrl-9` | `alt-1`…`alt-9` | Orca (`definitions-core-2.ts:247-258`) ; ⌘1–9 reste aux espaces (J3) |
| Renommer l'onglet | `cmd-r`, `f2` (barre) | `f2` (barre) | Ctrl-R reste la recherche du shell |
| Zoom du panneau | `cmd-shift-enter` | `ctrl-shift-enter` | Orca |
| Panneau suivant / précédent | `cmd-]` / `cmd-[` en plus de J2, contexte `Terminal` | J2 inchangé (`ctrl-alt-down/up`) | l'`Input` de gpui-base lie ⌘[ ⌘] (Outdent / Indent) ; Ctrl-] et Ctrl-[ (Échap) restent au terminal |
| Palette de saut | `cmd-j` | `ctrl-shift-j` | Orca (raccourci historique ; ⌘K est notre palette) |
| Nouvelle fenêtre | `cmd-shift-n` | aucun (menu, palette) | Ctrl-Maj-N est « Nouvel espace » (J3c) |
| Zoom de l'interface + / − / 100 % | `cmd-=`, `cmd--`, `cmd-0` hors terminal | `ctrl-=`, `ctrl--`, `ctrl-0` hors terminal | les liaisons de police passent dans le contexte `Terminal` |
| Déplacer l'onglet ← / → | `alt-left` / `alt-right` (barre) | idem | |

- **Collisions vérifiées** contre `defaults.rs` et J3c / J3d (`cmd-n`, `cmd-shift-backspace`, `alt-up/down` de la
  barre) : aucune frappe reprise. Changements de sens : `NewTerminal` (⌘T, onglet au lieu de split) ; ⌘W /
  `ctrl-shift-w` global (Fermer la fenêtre → Fermer l'onglet ; Linux n'a plus de raccourci de fermeture de fenêtre,
  le gestionnaire de fenêtres le donne) ; `alt-f4` (Quitter → Fermer la fenêtre) ; la police, propre au contexte
  `Terminal`. Mis à jour : la table de J1 §5.5, `defaults_cover_spec_table` et
  `close_pane_shortcut_beats_close_window` (précédent : J2 §5.7 point 7). Aucun chord ne commence par une touche liée
  seule. `KeymapBase` porte aussi les liaisons de gpui-kit (`alt-left/right` de l'`Input`, touches de `Tabs`) : un
  test vérifie qu'aucun défaut ne masque une liaison du kit dans un contexte qui recoupe le sien (`alt-left/right`
  est lié dans `TabBar` seulement, jamais dans un champ).
- **Génération du keymap d'Orca** : Orca a changé ses défauts (« Search everything » passé de ⌘J à ⌘K ; tous types
  et même sorte permutés pour les anciens profils, `LEGACY_TAB_SWITCH_BINDINGS`). Décision : les raccourcis suivent les
  défauts actuels d'Orca pour les onglets (⌘⇧[ ] tous types, ⌘⌥[ ] même sorte) et gardent ⌘J pour la palette de saut
  — pourquoi : ⌘K est déjà notre palette de commandes (J1), et en J4 tous les onglets sont des terminaux, donc « tous
  types » et « même sorte » désignent le même ensemble : une permutation n'aurait aucun effet visible avant J5.
  Orca lie aussi ⌘⇧N à « Nouvel espace » ; Nyris le donne à « Nouvelle fenêtre » (convention macOS), ⌘N suffisant
  pour un espace.
- **AZERTY** : `uses_key_equivalents` couvre aujourd'hui ⌘+chiffre sans Maj ; il s'étend à Ctrl+chiffre (macOS) et
  aux crochets avec ⌘ (avec ou sans Maj, Alt). Les tables françaises de gpui envoient `[` sur `^` (touche morte) et
  `]` sur `$` (`gpui_platform_macos keyboard.rs:551-588`), et avec Maj macOS rapporte le caractère majuscule (`¨`,
  `*`, `keymap/mod.rs:36-38`) : `cmd-shift-^` risque de ne jamais correspondre. Décision : avant J4a T11, un test
  automatique rejoue des frappes françaises enregistrées (`Keystroke` tel que macOS le livre pour ⌘⇧ sur les touches
  ^ et $) ; s'il montre qu'elles ne correspondent pas, la table dit que sous AZERTY le chemin est Ctrl-PgSuiv /
  PgPréc et Ctrl-Tab — pourquoi : un raccourci affiché qui ne répond pas est pire qu'un raccourci absent, et ces
  touches marchent sur toute disposition. Sous Linux, Alt+chiffre masque le `digit-argument` de readline, comme
  GNOME Terminal. *Erratum (pré-vol J4, J4a) : règle remplacée par les errata C15 et C16 (fin du document) : sous
  macOS, onglet suivant / précédent sont liés à `cmd-}` / `cmd-{` (forme livrée de ⌘⇧] / ⌘⇧[), et le test rejoue des
  frappes françaises dérivées des règles de gpui, non enregistrées ; d'après elles, ⌘⇧ sur $ et ^ correspondent, la
  table ne renvoie donc pas à Ctrl-PgSuiv / PgPréc sous AZERTY. Ctrl-Tab arrive avec J4b ; la vérification à la main
  sous AZERTY reste (§6).*
- **Ctrl-1–9 sous macOS**. Décision : gardé (Orca) — pourquoi : les doigts du propriétaire le connaissent. Il
  entre en collision avec Mission Control « Passer au bureau N » quand le propriétaire a plusieurs bureaux et a
  activé ces raccourcis : le système prend la frappe avant l'app. Vérification à la main (§6) et une ligne dans
  l'aide des réglages.
- **Commandes** (catégorie « Onglets », plus « Fenêtres ») : nouvel onglet, fermer, fermer les autres, fermer à
  droite, renommer, effacer le titre, épingler, couleur, suivant, précédent, même sorte, récent, aller à 1–9, déplacer
  à gauche / droite, zoom du panneau, égaliser, déplacer vers un split, panneau vers un nouvel onglet, nouvelle
  fenêtre, déplacer l'espace / l'onglet vers une nouvelle fenêtre, revenir à la fenêtre principale, zoom de
  l'interface (3), barre d'état, espace précédent / suivant (historique). Chacune passe `every_command_is_wired` et
  le décompte par catégorie.
- **Menus** (Orca : `register-app-menu.ts`) : Fichier (Nouvel onglet, Nouvelle fenêtre, Fermer l'onglet, Fermer la
  fenêtre) ; Affichage (Zoom avant / arrière / taille réelle, Plein écran, Afficher la barre d'état, Palette de saut) ;
  Fenêtre (Réduire, Zoom, Déplacer l'espace / l'onglet vers une nouvelle fenêtre, Revenir à la fenêtre principale,
  liste des fenêtres, Tout ramener au premier plan). Les menus affichent les raccourcis du keymap (J1).
- **Touche morte du menu macOS** (Orca : `macos-menu-dead-key.ts`) : sous macOS 27, `NSMenu performKeyEquivalent:`
  plante sur une frappe morte marquée pavé numérique ; gpui passe par `NSMenu`. Tâche de vérification sur la machine
  du propriétaire (^ puis e, menus ouverts) ; si elle plante, le même contournement (méthode remplacée pour ce seul
  cas) est ajouté au démarrage de l'app.

### 5.11 Ctrl-Tab, navigation et palette de saut

- **Ctrl-Tab** (Orca : `recent-switcher/`) : une surcouche liste les onglets de l'espace par `mru` (l'actif en tête),
  ceux des fenêtres d'onglets compris ; Tab avance, Maj recule, en boucle ; **relâcher Ctrl valide**
  (`on_modifiers_changed`), Échap ou perte de focus annule. Réglage `tabs.ctrl_tab_order` : `mru` (défaut) ou
  `sequential`. Valider un onglet qui vit dans une fenêtre d'onglets met cette fenêtre au premier plan. Annoncée au
  lecteur d'écran (titre de l'onglet sélectionné).
- **Aller à l'onglet N** : N-ième onglet dans l'ordre affiché de la fenêtre ; 9 = le neuvième (Orca), pas le dernier.
- **Historique des espaces par fenêtre** : précédent / suivant (pile de 50), sur `MouseButton::Navigate` (boutons 4/5
  de souris, balayage système de macOS que gpui traduit) et dans la palette ; aucun raccourci clavier par défaut
  (⌘⌥←/→ est déjà « région », J1).
- **Palette de saut ⌘J** (Orca : `worktree-jump/`, `cmd-j/`) :
  - champ vide : « Onglets récents » (6, par `mru` de tous les espaces chargés, l'onglet courant omis) puis
    « Espaces récents » (5, par activation) ;
  - saisie : espaces groupés par projet, projets, groupes, onglets ouverts (titre d'abord, puis dossier), tri de la
    palette J1 ; 50 lignes par section, « Voir plus » +20 ; requête ≤ 2 Kio ;
  - Tab ouvre un filtre par projet (puces) ; Ctrl-N / Ctrl-P naviguent aussi ;
  - ligne « Créer l'espace « <saisie> » » quand aucun espace ne correspond : dialogue « Nouvel espace » de J3c
    prérempli (projet du filtre, sinon de l'espace actif) ;
  - actions rapides : Nouvel onglet de terminal, Nouvel espace, Supprimer l'espace ; « Ouvrir dans une nouvelle
    fenêtre » est ajoutée par J4c (pas de bouton mort avant les fenêtres) ;
  - les documents `ws:` non chargés sont lus à l'ouverture (une vingtaine de `LayoutGet` en parallèle, puis gardés et
    tenus à jour par `LayoutChanged`) ; liste figée pendant que la palette est ouverte (Orca).

### 5.12 Barre d'état, ressources et budgets

- **Barre d'état à éléments** : chaque élément a un identifiant ; clic droit = liste à cocher (Orca : « Customize ») ;
  masqués gardés dans `settings.json` (`status_bar.hidden`) ; « Afficher la barre d'état » dans Affichage.
  Éléments J4 : état du démon (J1), **Ressources** (« 14 terminaux · 3 affichés · démon 310 Mo », relu par
  `GetStatus` toutes les 5 s tant qu'il est visible ; infobulle : chauds, stationnés, plafond
  `terminal.max_terminals`).
- **Budgets** (mesurés par des tests de banc au plan, rapportés au rapport final) :

  | Mesure | Budget |
  |---|---|
  | Passer à un onglet chaud | une image (16 ms) |
  | Passer à un onglet stationné jusqu'à la première image | ≤ 100 ms pour 120×40 et 5 000 lignes |
  | Mémoire de l'app par onglet stationné | ≤ 4 Kio (son entrée du document) |
  | Mémoire de l'app par vue chaude cachée | ≤ 8 Mio à 200×50 |
  | Peindre une barre de 200 onglets | ≤ 4 ms |
  | Terminaux vivants confortables | 50 (plafond dur : `terminal.max_terminals`, J2c2) |
  | Mémoire du démon par terminal plein (5 000 lignes × 200 colonnes) | ≤ 20 Mio, mesurée en J4a |
  | Première fenêtre au lancement, fenêtres restaurées | < 500 ms (architecture), les suivantes après la connexion |

  Le stationnement libère la mémoire de l'app, pas celle du démon : il garde l'émulateur et l'historique de chaque
  terminal vivant (le prix de « rien ne meurt »). Décharger un terminal inactif du démon (journal seul, émulateur
  relu à la demande) → **J11**, avec les plafonds des machines distantes qui font tourner beaucoup d'agents (même
  report que J2 §8).

### 5.13 `defaultTabs` (reporté de J3 §5.8)

- À la création d'un worktree (pipeline J3c, après le lancement du setup), le démon crée un terminal par entrée de
  `defaultTabs`, dans l'ordre, `background`, `workspace_id` de l'espace, `tab_title` = `title`, `tab_color` = nom de
  la couleur la plus proche parmi les 9 (une couleur hexadécimale d'Orca est ramenée au plus proche) ; l'app les
  adopte en onglets (§5.2, étape 2). Le `config::Tab` de J3c ne garde que `{title, command}` : la couleur est validée
  puis jetée (`config.rs:50-56,88`) ; J4b T7 étend ce lecteur et son test `normalizes_like_orca`.
- Décision : `command` est écrite dans le terminal suivie d'un retour chariot dès le premier repère OSC 133 A
  (`shell_ready`, `TerminalInfo` 8), sinon après 2 s — pourquoi : c'est le repère que notre intégration au shell pose
  déjà ; Orca attend son propre marqueur `OSC 777;orca-shell-ready`. Côté démon, puisque l'app peut être fermée.
- **Seulement un contenu approuvé** : ces commandes font déjà partie de l'empreinte de confiance de J3c
  (`# defaultTabs[i+1]`). Fichier non approuvé ou changé dans la branche : onglets ouverts sans commande et toast
  « Commandes des onglets par défaut non lancées » avec « Revoir ».
- Décision : les onglets démarrent sans attendre la fin du setup — pourquoi : l'attente est l'affaire de
  `setupAgentStartupPolicy` / `wait-for-setup`, reportée en J6 par J3 §8.

### 5.14 Accessibilité

- Barre : `Role::TabList` (orientation horizontale), onglets `Role::Tab` avec `aria_selected`, position et taille de
  l'ensemble (`aria_position_in_set`, `aria_size_of_set`) et un libellé « <titre>, épinglé, non lu, 2 panneaux » ;
  zone : `Role::TabPanel` avec `aria_label` = titre de l'onglet (gpui n'a pas `aria_controls`).
- Séparateurs : `Role::Splitter`, valeur en pourcentage, pas de 2 %.
- Surcouche Ctrl-Tab et palette ⌘J : liste avec `aria_active_descendant`. Chaque geste de glisser a son équivalent
  clavier ou menu (§5.6, §5.7, §5.8).
- Titre de fenêtre et pastille non-lu lus par VoiceOver ; carte de survol jamais seule porteuse d'une information
  (son contenu est dans le libellé).

### 5.15 Reprise (condition de J4)

| Événement | Ce qui revient | Par quoi |
|---|---|---|
| Quitter, relancer l'app | fenêtres (position, écran, état), espace de chaque fenêtre, onglets, splits et tailles, onglet et panneau actifs, épingles, couleurs, titres ; terminaux vivants | `ui.windows`, documents `ws:` / `main`, démon vivant |
| `nyris daemon stop` ou `kill -9` du démon | idem ; terminaux repris du pty-host, écran exact | J2 §5.1, §5.7 point 1 |
| Redémarrage de la machine | idem ; chaque terminal revient avec le **même identifiant**, son historique, le séparateur « Session précédente » et un shell neuf dans son dossier | J2 §5.4 (`terminals/restore.rs`) |

Un terminal sorti avec 0 avant l'arrêt n'est pas restauré et son onglet disparaît s'il était seul (règle J2). Les
agents relancés sur leur session : J6.

## 6. Tests

- **`nyris-runtime` (fonctions pures)** : lecture v2 et d'un arbre nu (un onglet), aller-retour avec clés inconnues,
  feuilles `view` gardées, bornes ; `reconcile` v2 : terminal d'un onglet caché jamais réadopté, orphelin → onglet en
  fin avec `label` et `color`, sortie 0 qui vide et retire l'onglet, actif retombé sur `mru`, un actif par onglet ;
  `add_tab` / `--split` de la CLI ; document à groupes imbriqués tenu pour illisible.
- **Démon** : garde (connexion sans `layout.tabs.v1` : `layout_too_new`, rien d'écrit, aucun `LayoutChanged` v2 reçu ;
  document nu toujours écrivable) ; `ui.windows` accepté et filtré ; migration `0008` sur une base `0007` ;
  `TerminalCreate` → `TerminalInfo` avec titre et couleur, gardés après redémarrage ; `defaultTabs` approuvés lancés
  (commande reçue par le shell), non approuvés ouverts sans commande ; `Status` rend mémoire et compte.
- **App (GPUI, `TestAppContext`)** : ⌘T ouvre un onglet, ⌘W ferme panneau puis onglet, épinglé confirmé, clic
  milieu ; Ctrl-Tab : relâcher Ctrl valide, Échap annule ; ⌘1–9 vs Ctrl-1–9 ; stationnement (horloge du test : vues
  lâchées après 30 s, 4 chaudes 5 min, rattachement à l'instantané au retour, `TerminalDetach` envoyé) ; glisser un
  onglet sur un bord (simulation souris) → split en une seule écriture ; panneau → onglet ; deux fenêtres : un espace
  dans une seule, onglet déplacé par menu puis fenêtre fermée → onglet revenu ; `ui.windows` relu (bornes ramenées,
  écran absent) ; démon sans `layout.tabs.v1` : document nu → arbre nu écrit, barre masquée ; document v2 → aucune
  écriture, même après un geste, toast avec « Redémarrer le démon » ; document `"v": 3` ou illisible → lecture seule ;
  écritures retenues vidées par `on_app_quit` et à la fermeture d'une fenêtre ; glisser relâché hors fenêtre sans
  `external_drag_payload` ; écritures d'`active` et de
  `mru` retenues 300 ms ; `every_command_is_wired`, comptes de catégories, rôles AccessKit.
- **Clavier** : `defaults_cover_spec_table` (table du §5.10), `no_default_chord_shadows_a_single_key`,
  `uses_key_equivalents` (Ctrl+chiffre et crochets sous macOS seulement), frappes françaises enregistrées pour ⌘⇧[ ⌘⇧]
  et ⌘[ ⌘] (§5.10) ; ⌘[ ⌘] liés dans `Terminal` seulement.
- **Garde du démon** : nom `""` normalisé en `main` avant la garde ; `conflict` rendu avant `layout_too_new` ; niveau
  1 refusé sur `v` 2, niveau 2 refusé sur `v` 3. **CLI** : démon sans la capacité → `term new` en `--split right`,
  document v2 jamais écrit ; document v2 déjà là → refus.
- **Bornes** : `parse` et `reconcile` acceptent 250 onglets ; seul le geste est refusé.
- **Reprise de bout en bout** (vrais démon et pty-host, comme J2a) : trois onglets dont un scindé, démon tué
  (`kill -9`) puis relancé : document identique, mêmes identifiants vivants ; pty-host tué (redémarrage simulé) :
  mêmes identifiants restaurés aux mêmes places avec leur séparateur.
- **Budgets** : bancs du §5.12 (`cargo bench` ou test `#[ignore]` chronométré), chiffres au rapport final.
- **Thèmes** : contraste des 9 couleurs d'onglet et des états (actif, survol, non-lu) dans les deux thèmes.
- **3 OS** en CI ; sous Wayland, la CI note « position non restaurée » ; le reste à la main.

### Vérification manuelle : non vérifiée, à faire par le propriétaire

Mac AZERTY, `NYRIS_HOME` temporaire.

- **Clavier** : ⌘T, ⌘W (terminal puis barre), ⌘⇧W, Ctrl-Tab tenu puis relâché, Ctrl-1–9 (Ctrl-& …), avec Mission
  Control réglé avec plusieurs bureaux et « Passer au bureau N » activé puis désactivé, ⌘⇧[ ⌘⇧] et ⌘[ ⌘] sous AZERTY
  (sinon Ctrl-PgSuiv / PgPréc), ⌘J, ⌘⇧↩, ⌘= / ⌘- / ⌘0 dans et hors d'un terminal, F6 jusqu'aux onglets puis ←/→, Alt-←/→, F2.
- **Glisser** : réordonner, fusionner en split sur les quatre bords, panneau vers la barre, arracher un onglet hors de
  la fenêtre, le déposer sur une autre fenêtre, le renvoyer.
- **Fenêtres** : deux écrans, débrancher l'écran secondaire puis relancer ; plein écran ; fermer la dernière fenêtre
  complète avec une fenêtre d'onglets ouverte, puis rouvrir : toutes reviennent ; positions et tailles retrouvées.
- **Reprise** : changer d'onglet puis ⌘Q aussitôt : l'onglet rouvert est le dernier ; quitter et rouvrir ;
  `nyris daemon stop` ; redémarrage de la machine avec trois fenêtres ; mise à jour avec un démon J3 encore lancé :
  toast et « Redémarrer le démon ».
- **Stationnement** : 30 onglets avec `yes | head -c 50M`, mémoire de l'app (Moniteur d'activité) avant et après 30 s.
- **Menu** : touche morte (^ puis e) avec la barre de menus active, sous macOS 27.
- **VoiceOver** : barre d'onglets, Ctrl-Tab, palette ⌘J ; thèmes clair et sombre.

## 7. Découpage en plans (décision)

Ordre : **J4a → (J4b ∥ J4d) → J4c**. Chaque plan se livre seul (app utilisable à chaque étape), coche ses lignes de
`docs/features.md`, crédite Orca, se relit tâche par tâche puis en entier. Au plus deux voies lourdes en parallèle
(règle de la machine).

- **J4a — Socle des onglets** (12 tâches) : 1. format v2, `reconcile` v2, `add_tab` dans `nyris-runtime` (contrat,
  seul ; `"v": 2`, lecture seule, bornes aux gestes) ; 2. CLI `term new` (onglet, `--split`, `--title`, repli
  `--split right` sans la capacité) ; 3. démon : `CAP_LAYOUT_TABS`, garde `layout_too_new`
  (après `layout_name` et `conflict`, par version), filtrage de `LayoutChanged`, nom `ui.windows` ; 4. migration `0008`, `TerminalCreate` / `TerminalInfo` 8–11 ;
  5. `Status` 7–8 ; 6. app : `Link` global (connexion, reconnexion, projets sortis de `Shell`, toast « Redémarrer le démon ») ; 7. `SpaceDoc` et son
  registre (mécanique d'écriture de `Workspace` déplacée, lecture seule, vidage à la sortie) ; 8. `TabArea` et barre d'onglets (créer, fermer, activer,
  renommer, épingler, couleur, réordonner souris et clavier, région F6) ; 9. titres automatiques, carte au survol,
  non-lu d'onglet ; 10. stationnement (30 s, 4 chauds, 5 min) ; 11. raccourcis ⌘T / ⌘W / ⌘⇧W / suivant / précédent /
  1–9, table J1, `uses_key_equivalents` et test des frappes françaises (avant le reste de la tâche) ; 12. reprise de
  bout en bout, bancs, notices.
  **Voies** : 1 d'abord ; puis démon (3–5) ∥ app (6–7) ; 8–11 sur l'app ; 2 et 12 en dernier.
  **Reprise vérifiée en J4a** : onglets, splits, onglet et panneau actifs, historique ; la fenêtre unique rouvre à sa
  taille par défaut (`ui.windows` n'est lu qu'en J4c).
- **J4b — Splits partout et navigation** (9 tâches) : 1. feuilles `view` et emplacement des vues typées ; 2. glisser
  un onglet (zones, aperçu, une écriture ; relâché capté dans la fenêtre source, sans `external_drag_payload`) ; 3. glisser un panneau, panneau → onglet, menus « Déplacer vers un split » ;
  4. zoom du panneau, égaliser, séparateurs au clavier (poignée de `nyris-ui`) ; 5. Ctrl-Tab (surcouche MRU, relâcher Ctrl) ; 6. même sorte,
  ⌘[ ⌘], ⌘⇧↩ ; 7. `defaultTabs` (démon : lecteur J3c étendu à la couleur, création, commande, confiance) ; 8. accessibilité des onglets et
  séparateurs ; 9. couleurs et contrastes, revue des thèmes.
  **Voies** : démon (7) ∥ app (1–6, 8–9).
- **J4d — Palette de saut, barre d'état, menus** (7 tâches) : 1. palette ⌘J (sections, tri, filtre, ligne de
  création, actions) ; 2. lecture paresseuse des documents `ws:` ; 3. barre d'état à éléments, Ressources ;
  4. menus Fichier / Affichage / Fenêtre (sans les entrées de fenêtres, ajoutées par J4c) ; 5. zoom de l'interface et
  liaisons de police dans `Terminal` ; 6. historique des espaces, `MouseButton::Navigate` ; 7. vérification de la
  touche morte et contournement si besoin.
  **Voies** : J4d ne touche ni `TabArea` ni le glisser : il part en parallèle de J4b dès la fin de J4a.
- **À la fusion de J4b et J4d** : tous deux modifient `keymap/defaults.rs` (table `SPEC`, `defaults_cover_spec_table`)
  et les comptes de catégories de `commands.rs`. J4b possède les lignes « Onglets » et « Panneaux » de la table et le
  compte « Onglets » ; J4d possède « Palette », « Affichage » et la police dans `Terminal`, et le compte « Fenêtres »
  hors entrées de J4c. Le second à fusionner garde les lignes des deux et additionne les comptes, comme J3c et J3d.
- **J4c — Fenêtres** (8 tâches) : 1. `ui.windows` (lecture au lancement, écriture différée, écrans) ; 2. plusieurs
  fenêtres complètes, un espace par fenêtre, nouvelle fenêtre, fermeture et sortie ; 3. déplacer l'espace vers une
  nouvelle fenêtre ; 4. fenêtres d'onglets (clé `window`, puces, retour) ; 5. arrachement au glisser (suivi hors
  fenêtre, cible par `bounds()`) ; 6. titre de fenêtre et indicateur ; 7. entrées de fenêtres des menus et action « Ouvrir dans une nouvelle fenêtre »
  de la palette ⌘J ; 8. reprise multi-fenêtres de bout en bout, **positions, tailles, états et écrans compris**
  (Wayland : taille et état seulement).
  **Voies** : après J4b (il réutilise son glisser) ; 1–2 d'abord, puis 3–4 ∥ 5–6.

J4 n'est fini qu'après les quatre plans ; la condition de reprise est vérifiée à la fin de J4a (une fenêtre) puis de
J4c (plusieurs).

## 8. Backlog : ce que J4 déplace

Entièrement en J4 : stationnement des onglets cachés (J4a), barre d'onglets par espace (J4a, J4b : terminal plus vues
typées transportées), splits de toute chose (J4b), plusieurs fenêtres et arrachement (J4c), restauration de session
(J4a, J4c), Ctrl-Tab et suivant / précédent (J4a, J4b), titre de fenêtre (J4c, indicateur de non-lu),
`defaultTabs` (J4b), fenêtre système d'un terminal (J2 §8 « si demandée » : une fenêtre d'onglets la donne, J4c). Le
reste, ligne par ligne :

- **Barre d'onglets, sortes** : terminal en J4 ; chat → **J7**, éditeur → **J9**, diff et PR → **J5**, navigateur →
  **J12**, plugin → **J8** — chaque jalon ajoute sa sorte de feuille `view`, le transport existe dès J4. Titre généré
  par l'agent (première invite) → **J6**. Rouvrir un onglet fermé (⌘⇧T d'Orca) → **J9** : un terminal fermé est tué,
  il n'y aurait que son dossier à rouvrir ; avec les fichiers, rouvrir a un sens.
- **Groupes d'onglets** : « across worktrees » (une barre et un arbre par espace) et « pinned boundaries » (séparateurs
  gardés par espace, Orca `tabs-panes-splits.mdx`) sont en J4 ; plusieurs barres côte à côte dans un espace → **J9** :
  utiles pour un éditeur à côté d'un autre ; le format les admet sans migration (§4).
- **Fenêtre « space »** : la ligne dit « un espace dans sa fenêtre », livré en J4c (« Déplacer l'espace vers une
  nouvelle fenêtre »). Dans Orca, `space.html` est en fait l'outil d'espace disque des worktrees (Orca :
  `workspace-space-window.ts`) : il va avec l'espace disque, en **J5** (ci-dessous).
- **Quick Open ⌘P (fichiers)** → **J9** (éditeur et fichiers) ; ⌘P reste libre en J4.
- **Palette ⌘J** : espaces, projets, groupes, onglets, création, actions locales en J4d ; hôtes et filtre d'hôte →
  **J11** ; correspondances PR / MR (`#123`) et actions git (PR, graphe) → **J5** ; « needs you » en tête et portée
  bot (`@`) → **J6** et **J13** ; fichiers → **J9**.
- **Omnibox du nouvel onglet** (onglets, historique, URL, moteur de recherche) → **J12** : c'est la page du navigateur
  intégré ; en J4, « + » ouvre un terminal et le menu ▾ n'a que ce qui existe.
- **Rail d'icônes** → **J8** : ses destinations (Tâches J10, Automatisations J13, Skills et Plugins J8, Mobile J11)
  n'existent pas avant J8 ; un rail à une seule entrée serait mort. Repli, personnalisation et masquage automatique
  viennent avec lui.
- **Barre de droite** → **J5** : ses premiers panneaux utiles au propriétaire sont Source control et Checks (J5) ;
  explorateur → **J9**, coffre des sessions d'agent → **J6**, panneaux de plugin → **J8**. **Ports par espace**
  (reporté de J3 §8 vers J4) → **J5**, avec la barre de droite qui porte leur panneau : le scanner et le compteur de
  carte vont avec ; `nyris ports` reste en **J8**. ⌘L reste libre en J4 pour la barre de droite.
- **Barre d'état** : cadre à éléments et Ressources en J4d ; comptes et limites d'usage → **J6** ; git blame → **J9** ;
  caffeinate → **J6** (garder la machine éveillée pendant que des agents travaillent) ; connexions d'hôtes → **J11** ;
  espace disque des espaces (reporté de J3 §8 vers J4) → **J5**, avec le nettoyage automatique : l'action après
  « voir où va la place » est de supprimer des worktrees, et la règle utile (« PR fusionnée ») est J5 ; mises à jour →
  **J14** ; plugins → **J8**.
- **Menu d'application** : entrées d'onglets et de fenêtres en J4 ; contournement de la touche morte en J4d s'il est
  nécessaire ; Recharger / DevTools : **écartés** (propres à Electron ; les outils du navigateur intégré → **J12**) ;
  panneau « accélération GPU » : **écarté** (GPUI dessine toujours sur le GPU) ; « À propos » avec les versions →
  **J14**.
- **Balayage à deux doigts de macOS** : historique des espaces en J4d sur `MouseButton::Navigate` (balayage système et
  boutons de souris) ; le geste à deux doigts lui-même → **J14** [platform] : gpui 0.3 ne donne pas les phases de
  défilement (Orca a dû écrire un module natif), à reprendre si gpui les expose ou avec l'empaquetage natif.
- **Titre de fenêtre** : `● ` sur non-lu en J4c ; « travaille » `◌ ` et attention des agents → **J6**.
- **Zoom** : zoom de l'interface en J4d ; zoom propre à une fenêtre compagne : **écarté** (une valeur pour toutes les
  fenêtres ; les fenêtres compagnes d'Orca — tableau de bord J6, espace disque J5 — suivront la valeur commune).
- **Stationnement côté démon** (décharger l'émulateur d'un terminal inactif) → **J11** (§5.12).
- **Tableau Kanban des espaces** : reste **écarté** (J3 §8) ; s'il revient, ce sera une sorte d'onglet.
- **CLI** : `nyris term new` en onglet, `--split`, `--title` en J4a ; `nyris tab …` et `nyris window list|focus` →
  **J8** (CLI complète).

## 9. Décisions prises par Claude (à relire)

Chaque décision porte son coût si elle est fausse.

1. Décision : **Onglets dans le document `ws:` existant, racine `tabs`**, arbre nu lu comme un onglet — pourquoi : une écriture
   par geste, `reconcile` sur tout l'espace, promesse de J3 §5.5. *Coût* : si un modèle par table s'imposait (J11),
   une migration de JSON vers SQL.
2. Décision : **Un seul niveau (une barre par espace, splits dans l'onglet)**, groupes côte à côte en J9 — pourquoi : usage
   terminal du propriétaire, format prêt. *Coût* : en attendant J9, pas deux barres côte à côte ; le format n'a pas à
   changer.
3. Décision : **Garde `layout_too_new` par version** (`"v": 2` à la racine, niveau annoncé par la capacité), appliquée
   après `layout_name` et `conflict`, plutôt qu'un nouveau nom de disposition — pourquoi : une app J3 effacerait sinon
   tous les onglets à son premier geste, et J9 réutilisera la même garde. *Coût* : le démon lit un entier de la racine ;
   une app J3 ne peut rien écrire tant qu'elle n'est pas mise à jour.
4. Décision : **Une liaison au démon par app et un `SpaceDoc` (seul écrivain) par document**, partagés par les fenêtres —
   pourquoi : deux écrivains sur un document se refusent en boucle. *Coût* : J4a déplace le code de connexion hors de
   `Shell` (la plus grosse tâche du jalon).
5. Décision : **Stationnement à 30 s, 4 onglets chauds 5 min, à l'échelle de l'app** (Orca : 6) ; l'espace quitté suit la même
   règle — pourquoi : Ctrl-Tab reste instantané et notre retour coûte peu. *Coût* : un retour à un onglet froid coûte un instantané (≤ 100 ms visé) ; deux réglages.
6. Décision : **Un espace dans une seule fenêtre complète** ; un onglet ne change jamais d'espace — pourquoi : pas de terminal
   piloté par deux fenêtres. *Coût* : pas de vue en miroir d'un même espace ; un onglet lâché sur la fenêtre d'un
   autre espace ouvre une fenêtre d'onglets.
7. Décision : **Raccourcis** : ⌘T nouvel onglet (sens changé), ⌘W panneau puis onglet puis fenêtre, ⌘⇧W fenêtre, Ctrl-Tab MRU,
   Ctrl-1–9 (macOS) / Alt-1–9 (ailleurs) pour les onglets parce que ⌘1–9 est aux espaces, ⌘J palette de saut,
   `alt-f4` ferme la fenêtre sous Windows, police dans le contexte `Terminal` et ⌘= hors terminal pour l'interface — pourquoi : habitudes d'Orca, ⌘1–9 déjà pris, aucun Ctrl+lettre nu hors macOS.
   *Coût* : réapprendre ⌘W hors terminal ; tout se change dans `keybindings.json`.
8. Décision : **`nyris term new` ouvre un onglet** (`--split` pour l'ancien sens) — pourquoi : même geste que ⌘T, annoncé
   par J2b. *Coût* : un script qui comptait sur un split ajoute `--split right`.
9. Décision : **Migration `0008` pour `tab_title` / `tab_color`** plutôt qu'aucune — pourquoi : les onglets par défaut créés app
   fermée gardent leur titre après un redémarrage. *Coût* : deux colonnes.
10. Décision : **Aucune requête nouvelle** (onglets et fenêtres par les dispositions) ; `Request` 47, `Response` 23,
    `Event` 12 restent libres — pourquoi : les dispositions portent déjà écritures versionnées, refus en `conflict` et
    diffusion, et le mobile (J11) lira les mêmes documents. *Coût* : la palette lit une vingtaine de documents à sa
    première ouverture.
11. Décision : **Pas d'onglets natifs macOS ; dernière fenêtre complète fermée = sortie** (règle J1 étendue) — pourquoi :
    la barre d'onglets est la nôtre, et J1 quittait déjà à la fermeture. *Coût* : une habitude macOS (« Fusionner
    toutes les fenêtres ») absente.
12. Décision : **Zoom d'interface unique** (`rem_size`, 70–200 %) partagé par les fenêtres — pourquoi : les fenêtres compagnes n'existent pas encore. *Coût* : pas de zoom par fenêtre.
13. Décision : **`defaultTabs` lancés par le démon, sans attendre le setup, seulement si approuvés** — pourquoi : l'app peut être fermée, l'attente est J6, la confiance est celle de J3c. *Coût* : un serveur de dev
    qui démarre avant la fin de `pnpm install` échoue une fois, comme dans Orca sans `wait-for-setup` (J6).
14. Décision : **Couleurs d'onglet par nom, en trait de 2 px**, 9 tons d'Orca remappés — pourquoi : un thème les teinte, le texte garde son contraste. *Coût* : une couleur hexadécimale
    d'Orca est approchée.
15. Décision : **Reports** : barre de droite et ports en J5, rail en J8, omnibox en J12, Quick Open et groupes en J9,
    stationnement côté démon en J11, geste à deux doigts en J14 — pourquoi : chacun dépend de son jalon (§8). *Coût* : ces vues manquent jusqu'à leur jalon ;
    aucune n'est nécessaire à la condition de reprise.
16. Décision : **Découpage J4a → (J4b ∥ J4d) → J4c**, 36 tâches — pourquoi : J4a livre seul une app à onglets restaurée, J4d ne touche pas au glisser. *Coût* : les fenêtres arrivent en dernier ; J4a seul donne déjà
    une app à onglets qui se restaure.
17. Décision : **Lecture seule plutôt qu'écriture d'un arbre nu** quand une app J4 trouve un document v2 sur un démon
    sans `layout.tabs.v1`, ou un document d'une version qu'elle ne sait pas lire ; toast avec « Redémarrer le démon »
    — pourquoi : c'est le premier lancement normal après une mise à jour, et l'écrivain effacerait sinon les onglets en
    silence. *Coût* : pas de modification d'onglet tant que le démon n'est pas relancé (un clic).
18. Décision : **la CLI J4 sans la capacité agit comme `--split right`** et n'écrit jamais de v2 — pourquoi : un démon
    J3 n'a pas de garde. *Coût* : un `nyris term new` scinde au lieu d'ouvrir un onglet jusqu'au redémarrage du démon.
19. Décision : **les bornes (200 onglets, 64 panneaux) ne refusent que les gestes** — pourquoi : un document refusé à la
    lecture resterait en lecture seule pour toujours. *Coût* : un document géant reste possible, borné par la trame.
20. Décision : **écritures retenues vidées à la sortie et à la fermeture d'une fenêtre** — pourquoi : le dernier
    changement d'onglet avant ⌘Q ne doit pas se perdre. *Coût* : une écriture synchrone à la fermeture.
21. Décision : **sous Wayland, lâcher hors de la fenêtre ouvre toujours une fenêtre d'onglets, et seules taille et
    état sont restaurés** — pourquoi : le protocole ne donne aucune position globale. *Coût* : déposer sur une autre
    fenêtre passe par le menu ; les fenêtres rouvrent où le compositeur les met.
22. Décision : **⌘⇧[ ] vérifiés par des frappes AZERTY enregistrées, Ctrl-PgSuiv / PgPréc comme chemin sûr ; ⌘[ ⌘]
    dans `Terminal` ; Ctrl-1–9 gardé malgré Mission Control** — pourquoi : un raccourci affiché doit répondre, l'`Input`
    de gpui-base lie ⌘[ ⌘], et Ctrl-1–9 est le geste d'Orca. *Coût* : sous AZERTY, les crochets peuvent manquer ;
    Ctrl-1–9 peut être pris par le système (vérification à la main).
23. Décision : **poignée de séparateur au clavier écrite dans `nyris-ui`** plutôt qu'un fork de gpui-kit — pourquoi :
    gpui-base n'a ni poignée focusable ni `Splitter`. *Coût* : un petit élément maison à suivre lors des montées de
    gpui-kit.
24. Décision : **fermer la dernière fenêtre complète quitte, et toutes les fenêtres, d'onglets comprises, reviennent
    au lancement** — pourquoi : règle J1 étendue, comportement d'Orca. *Coût* : fermer une fenêtre complète ne
    ferme pas seulement « la fenêtre » quand c'est la dernière.

## Errata (pré-vol J4, J4a, 2026-12-25)

- **§5.10, onglet suivant / précédent (C15, J4a T11)** : sous macOS, les liaisons sont `cmd-}` / `cmd-{`, et
  non `cmd-shift-]` / `cmd-shift-[`. macOS livre ⌘⇧] comme `cmd-}` (Maj retirée, caractère majuscule) :
  `cmd-shift-]` ne correspondrait jamais. `defaults_cover_spec_table` vérifie la forme livrée. Avec C16, cet erratum
  remplace la règle du paragraphe « AZERTY » du §5.10.
- **§5.10, AZERTY (C16, J4a T11)** : le test automatique `french_keystrokes_replay` rejoue des frappes
  **dérivées** des règles de `parse_keystroke` de gpui (aucun enregistreur n'existe), pas enregistrées. D'après
  ces règles, sous AZERTY (`com.apple.keylayout.French`), ⌘⇧ sur $ et ^ arriveraient comme `cmd-*` et `cmd-¨`,
  que `uses_key_equivalents` fait correspondre à `cmd-}` et `cmd-{`, et Ctrl sur & comme `ctrl-&`, qui
  correspond à `ctrl-1` ; aucune frappe réelle ne l'a confirmé. La vérification à la main « ⌘⇧[ ] sous
  AZERTY » reste (§6).
- **§5.2, document illisible (C14, J4a décision 8)** : un document illisible (JSON abîmé, forme inconnue)
  passe en lecture seule comme un document trop récent, mais avec son propre toast : « Disposition illisible :
  laissée telle quelle, rien n'est enregistré ». Le toast « Ces onglets viennent d'une version plus récente de
  Nyris » reste celui d'un document trop récent : pour un document abîmé, il serait faux.
- **§5.2, identifiant d'onglet (C18, J4a décision 11, J4b décision 6)** : un onglet adopté ou créé avec son
  terminal a pour identifiant `t-<identifiant du terminal>` (un UUIDv7 du démon), et non `t-` suivi d'un
  UUIDv7 neuf : deux clients qui adoptent le même orphelin convergent. Identifiant déjà pris : suffixe `-2`,
  `-3`… Les vues sans terminal (J4b T8 et suivantes) prennent `t-` suivi d'un UUIDv7 neuf.
- **§5.12, barre de 200 onglets (Erratum (contrôleur, J4a T12))** : budget porté de 4 ms à **≤ 8 ms**. Mesuré
  (`bench_paint_200_tabs`, fenêtre entière redessinée sans cache, `--release`) : ≈ 7,1 ms avec le
  `NoopTextSystem`, ≈ 6,9 ms sous CoreText. Les largeurs de titre sont déjà en cache ; la construction des
  éléments de la barre prend ≈ 1,4 ms, le reste est la mise en page et la peinture de gpui, ≈ 27 µs par onglet.
  Le fenêtrage reste interdit (§5.6).
- **§5.12, mémoire du démon par terminal plein (Erratum (contrôleur, J4a T12))** : budget porté de 20 Mio à
  **≤ 28 Mio** pour un terminal de 5 000 lignes × 200 colonnes. Mesuré (`bench_daemon_memory_per_terminal`, coût
  marginal d'un second terminal) : + 26,2 Mio, soit 27,3 o par cellule ; la cellule d'alacritty fait 24 o
  (1,01 million de cellules ≈ 23,1 Mio). Un historique compact est inscrit à J14h Task 8.
- **§5.10 « Fermer l'onglet » et « Panneau suivant / précédent », §6 « Clavier » (J4b T8, T9)** : ⌘W
  (`ClosePane`), ⌘] ⌘[ et ⌘⌥↓ ⌘⌥↑ (`FocusNextPane`, `FocusPrevPane`) marchent aussi dans la place focalisée
  d'une vue non terminal (contexte `ViewSlot`), pas dans `Terminal` seulement. Sous Linux et Windows : Ctrl-Maj-W
  (`ctrl-shift-w`) ferme, Ctrl-Alt-↓ / Ctrl-Alt-↑ (`ctrl-alt-down` / `ctrl-alt-up`) changent de panneau, comme
  dans un terminal ; ⌘] ⌘[ n'y ont pas d'équivalent (macOS seulement, §5.10). La touche de fermeture ferme la vue
  sans confirmation, même dans un onglet épinglé : c'est l'épingle qui ne demande rien, comme pour le dernier
  panneau d'un terminal ; un terminal occupé, lui, demande toujours (`close_guard`), une vue n'a rien à
  demander. La place ne contient aucun `Input`, la raison du contexte `Terminal` (Outdent / Indent du kit sur
  ⌘[ ⌘]) ne s'y applique pas.
- **§5.10, table des raccourcis (C22, J4d T4)** : deux lignes s'ajoutent, sous macOS seulement : « Réduire la
  fenêtre » `cmd-m` et « Plein écran » `ctrl-cmd-f` (conventions du menu « Fenêtre » de macOS). Rien sous Linux et
  Windows : Ctrl-M est Entrée dans un terminal, F11 reste aux programmes. `defaults_cover_spec_table` les vérifie.
- **§5.14, palette ⌘J et `aria_active_descendant` (J4d T1)** : gpui et gpui-kit ne peuvent pas l'exprimer, car gpui ne
  l'honore que sous un ancêtre focalisé, et le champ focalisé du `Command` du kit est voisin de la liste, pas son
  ancêtre. Chaque ligne expose son nom (« libellé, détail ») et son état sélectionné ; l'annonce de la ligne
  surlignée est une vérification à la main sous VoiceOver, listée dans le coffre (« Nyris - J4 vérifications
  manuelles »).
- **§5.8, titre de la fenêtre (J4c T6, fusion des voies A et B)** : « espace non affiché » devient « espace
  vivant non affiché ». Un espace disparu, ou d'un projet masqué (`jump::model::live`), n'allume pas le « ● » :
  rien ne pourrait l'effacer. « Un onglet de la fenêtre » se lit dans sa portée : une fenêtre d'onglets ne compte
  que ses onglets, la complète que les siens (`SpaceDoc::tabs_in`).
- **§5.8, titre de la fenêtre, fenêtres d'onglets (revue de la fusion J4c, I2)** : « non affiché » se lit « qu'aucune
  fenêtre **complète** n'affiche ». Une fenêtre d'onglets ne montre que ses onglets, pas son espace : un espace non
  lu tenu seulement par elle allume le « ● » des fenêtres complètes, comme la barre de gauche le signale. Coût
  accepté : après une sonnerie dans un onglet que la fenêtre d'onglets montre, le « ● » reste jusqu'à ce que
  l'espace soit activé dans une complète. Une fenêtre d'onglets ne porte jamais le « ● » d'un espace.
- **§5.8, Wayland (revue finale J4c, Minor 5)** : « La CI le note "position non restaurée" » est faux. Sur la
  plateforme de test de gpui, `compositor_name()` rend `""` : la branche Wayland n'y passe jamais, et la CI ne
  vérifie rien de Wayland. La règle (taille et état restaurés, pas la position) se vérifie à la main, listée dans
  le coffre (« Nyris - J4 vérifications manuelles »).
