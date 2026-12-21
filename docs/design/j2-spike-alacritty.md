# Spike : instantané/restauration d'un `Term` alacritty_terminal 0.26, en plein alt-screen

Date : 2026-12-18. Code jetable : `src/main.rs`, sortie brute : `run.txt`. Build : `nice -n 10 cargo build --release --offline -j 3`.

## Verdict

- **Restaurer est entièrement possible par l'API publique.** Un instantané pris en plein alt-screen, restauré dans un `Term` neuf, donne une grille **identique cellule par cellule** (historique, tampon principal caché, curseurs, `saved_cursor`, modes, forme du curseur, titre), **à condition d'avoir lu l'état complet**.
- **Lire l'état complet n'est pas possible par l'API publique.** Le tampon principal caché, lui, se lit sans patch, par une « danse `swap_alt` » publique dont le spike prouve qu'elle est sans perte. Restent illisibles : tabulations, région de défilement, charset actif (SO/SI) et pile de titres. Les piles clavier kitty sont dans le même cas (lecture du code, non testé).
- **Recommandation : le démon est le seul émulateur ; l'app est un rendu mince** (instantané de grille à nous, puis diffs). Le live n'a besoin d'aucun fork. **Décision à prendre (coordinateur)** : un redémarrage du démon (PTY vivants chez `nyris-pty-host`) reconstruit un `Term`.
  - Sans fork, ce `Term` reconstruit perd tabulations, région, charset actif et pile de titres, **en alt comme hors alt**.
  - Avec le patch de 9 lignes de getters, la reconstruction est exacte.
  - La seule voie exacte sans patch : rejouer tout le journal d'octets depuis le début de la session, redimensionnements compris. Ce journal n'a pas de borne.

## Protocole

Le flux (80x24, historique 1000) se déroule en cinq temps :
1. Primaire : titre OSC 0 ; 40 tours d'invite colorée et de sortie (256 couleurs, truecolor, souligné et italique, `café 日本語 e+U+0301`). Une ligne de 79 `x` suivie de `日本` force un retour à la ligne avec la largeur double à cheval sur le bord. Viennent ensuite un DECSC, puis le curseur s'arrête en milieu de ligne. On obtient 69 lignes d'historique.
2. Alt, avant l'instantané : `\e[?1049h`, push du titre (`CSI 22 t`), nouveau titre, modes à la vim (`?1`, `DECKPAM`, `?2004`, `?1006`, `?1002`, `DECSCUSR 2`). Le dessin comprend des couleurs, des déplacements, `日本 é`, **DECSTBM 2;20**, **des tabulations personnalisées (colonnes 4 et 12)**, **`ESC ) 0` puis SO (G1 actif, tracé de lignes)**, `lqqk`, un DECSC en alt, puis un déplacement.
3. **Instantané** dans une struct à nous (`Snap` : cellules `c`, `zerowidth`, `fg`, `bg`, `flags` ; curseurs avec stylo, charsets et `input_needs_wrap` ; `TermMode` brut ; forme du curseur ; titre ; grille principale si alt ; état privé si disponible). L'instantané passe par JSON, puis est restauré dans un `Term` neuf.
4. Suite en alt : `xqqx` sous SO, puis SI, `\t` sur les tabulations perso, 3 LF en bas de région, DECRC, pop du titre.
5. Sortie : `\e[r`, reset des modes, `\e[?1049l`, DECRC primaire, 30 lignes de shell.

La comparaison porte sur toutes les cellules, de `topmost_line` à `bottommost_line`, sur la grille active et sur la grille inactive (cette dernière lue comme oracle via le patch), ainsi que sur `cursor`, `saved_cursor`, `mode()`, `cursor_style()`, le titre, et sur l'état privé (lu par les getters du patch). Elle se fait juste après la restauration, avant `1049l` et à la fin.

La restauration passe uniquement par l'API publique. Le parseur sert à faire pousser l'historique (`\n` × (lignes − 1 + historique)), à `?1049h`, aux modes, à DECSTBM, à `ESC H`, à SO et à DECSCUSR. Le trait `Handler` sert à `set_title` et `push_title`. Les cellules s'écrivent par `grid_mut()[Line][Column]`, les curseurs par les champs publics `cursor` et `saved_cursor`. Les `Event::PtyWrite` du `Term` restauré sont jetés.

## Résultats (extraits de `run.txt`)

| Stratégie de lecture | Juste après la restauration | Après d'autres dessins en alt | Fin (après `1049l`) | Original perturbé ? |
|---|---|---|---|---|
| Public seul (primaire illisible) | primaire caché vide (69 lignes d'historique perdues, 730 cellules) + état privé | 325 cellules **visibles** différentes | historique 100 contre 8, `saved_cursor` primaire faux, titre, tabulations | non |
| Public + danse `swap_alt` | état privé seul (tabulations, région, charset, pile de titres) | 325 cellules visibles (région + charset), titre | primaire **identique** ; titre et tabulations faux | **non** (jumeau identique) |
| Public + interception de `1049h` (tronçons de 5 octets) | comme la danse | comme la danse | comme la danse | non |
| Patch des getters | **IDENTIQUE** | **IDENTIQUE** | **IDENTIQUE** | non |
| Danse après un `resize` à 70 colonnes en alt | état privé seul | 14 cellules (charset), titre | primaire identique | **non** (jumeau identique) |

### Pourquoi ça diverge

| État | Accès | Effet observé si absent |
|---|---|---|
| Grille principale pendant l'alt (`inactive_grid`) | privé ; lisible par la danse ou l'interception | primaire vide et historique perdu après `1049l` |
| `saved_cursor` du principal | **invariant** : `swap_alt` à l'entrée le fixe à `cursor`, et le principal ne bouge plus pendant l'alt | rien, dès que la grille principale est restaurée avant `?1049h` |
| `saved_cursor` de l'alt (DECSC en alt) | public (`grid().saved_cursor`) | rien |
| Région de défilement (`scroll_region`) | privé | les LF défilent tout l'écran au lieu des lignes 2 à 20 |
| Charset **actif** (`active_charset`, SO/SI) | privé ; les désignations G0 à G3 sont publiques (`cursor.charsets`) | `xqqx` est rendu en ASCII au lieu de `│──│` |
| Tabulations (`tabs`) | privé, et persistent **après** la sortie de l'alt | `\t` va en 8/16 au lieu de 4/12, y compris dans le shell |
| Pile de titres (`title_stack`) | privé | `CSI 23 t` ne restaure pas le titre |
| Titre courant | privé, mais suivi via `Event::Title` | rien |
| Piles clavier kitty | privé ; seul le sommet est dans `mode()` | non testé (`kitty_keyboard: false`) |
| Partie du flux qui n'est pas dans le `Term` | état du parseur `vte` (séquence coupée), tampon de mise à jour synchronisée | hors `Term` : instantané uniquement à une frontière de tronçon, après `stop_sync` |

## Repli (a) : patch vendu, **prouvé**

`vendor/alacritty_terminal` est une copie du registre, branchée par `[patch.crates-io] alacritty_terminal = { path = "vendor/alacritty_terminal" }`. Le patch fait **9 lignes ajoutées, 0 modifiée**, dans `src/term/mod.rs`, juste avant `swap_alt` :

```rust
pub fn inactive_grid(&self) -> &Grid<Cell> { &self.inactive_grid }
pub fn tab_stops(&self) -> Vec<usize> { /* index des self.tabs.tabs à true */ }
pub fn scroll_region(&self) -> &Range<Line> { &self.scroll_region }
pub fn active_charset(&self) -> CharsetIndex { self.active_charset }
pub fn title(&self) -> Option<&str> { self.title.as_deref() }
pub fn title_stack(&self) -> &[Option<String>] { &self.title_stack }
pub fn keyboard_mode_stacks(&self) -> (&[KeyboardModes], &[KeyboardModes]) { .. }
```

Il ne contient que des getters : les setters existent déjà via `Handler` et l'ANSI. **Liste exacte des champs privés nécessaires** pour un `Term` reconstruit à l'identique : `inactive_grid`, `tabs`, `scroll_region`, `active_charset`, `title_stack`, `keyboard_mode_stack`, `inactive_keyboard_mode_stack`. (`title` peut se passer du patch grâce à `Event::Title`, et `inactive_grid` grâce à la danse.)

## Repli (b) : le démon comme seul émulateur

- `Term::mode()` est **public** ; la détection de l'alt passe par `mode().contains(TermMode::ALT_SCREEN)`. Tout ce qu'un rendu mince consomme est public : `grid()` et l'historique, `cursor`, `cursor_style()`, `mode()` (encodage clavier et souris : `APP_CURSOR`, `APP_KEYPAD`, `BRACKETED_PASTE`, `MOUSE_*`, `SGR_MOUSE`, `FOCUS_IN_OUT`, `ALTERNATE_SCROLL`, bits kitty), `colors()`, `damage()` pour les diffs, et le titre par les événements.
- **Interception de `\e[?1049h`** : elle fonctionne (testée avec des tronçons de 5 octets, la séquence coupée en deux). Il suffit d'alimenter le parseur jusqu'au `h` final exclu, de cloner `grid()`, puis d'alimenter la suite : la bascule n'a lieu qu'au dispatch du `h`. Limites : un scanner littéral rate `\e[?1049;2004h` (paramètres combinés), et le clone (environ 14 Mo à 120x40+5000) doit être gardé pendant toute la durée de l'alt. **La danse fait mieux** : clone seulement au moment de l'instantané, sans scanner.
- **Danse `swap_alt` (publique)** : `let alt = grid().clone(); swap_alt(); let prim = grid().clone(); swap_alt(); *grid_mut() = alt;`. Le second `swap_alt` passe par la branche « entrée » : il écrase le curseur de l'alt (restauré par le clone), remet le `saved_cursor` du principal à `cursor` (ce qu'il valait déjà, par l'invariant ci-dessus) et efface l'alt (restauré par le clone). Résultat : un `Term` jumeau non touché reste identique, y compris après un `resize` en alt. Effets de bord : `selection = None` et dommages complets. Risque (déduit, non testé) : avec `kitty_keyboard: true`, des bits kitty posés par `CSI = … u` (sans push) seraient remplacés par le sommet de pile ; il suffit de les reposer par `Handler::set_keyboard_mode(.., Replace)` (public).
- **Diffs** : `damage()` (`&mut self`) est un état **unique par `Term`**, remis à zéro par `reset_damage()`, limité aux lignes du viewport, et il ne compte pas les lignes poussées dans l'historique (`term/mod.rs:178-200`, `:458-491`). Il convient comme signal « sale depuis le dernier tick » pour une diffusion commune, mais un démon multi-clients qui sert des diffs par client devra tenir son propre suivi (dernières lignes envoyées + compteur de défilement). **Mécanisme de diff à définir (déduit, non testé).**
- Dans le modèle du rendu mince, le client n'a **pas besoin** de l'état caché : il n'interprète aucun octet, donc tabulations, région, charset et piles ne le concernent pas. Le primaire caché ne sert pas non plus pendant l'alt (alacritty n'affiche pas l'historique du primaire en alt). Quand `ALT_SCREEN` bascule, le démon pousse un cadre complet.

## Taille et temps (120x40, historique 4991 lignes, alt actif, primaire et alt inclus)

Densité du flux de test : environ **39 cellules occupées par ligne sur 120** (197 324 cellules sur 5071 lignes), soit une sortie de shell typique. Une sortie pleine largeur (logs larges, `cat` de fichiers longs) occupe environ 3 fois plus de cellules : le binaire tronqué tend alors vers la borne de 8,5 Mo du non tronqué, et les plages vers ~2 Mo (déduit).

| Mesure | Valeur |
|---|---|
| Journal brut d'octets alimenté | 364 Ko |
| JSON serde (format de preuve seulement, `Color` verbeux) | 15,1 Mo |
| Binaire de type bincode, lignes tronquées (14 o/cellule, 197 324 cellules, 5071 lignes) | ≈ 2,8 Mo |
| Binaire non tronqué (14 o × toutes les cellules) | 8,5 Mo |
| Encodage par plages de style (39 637 plages × 10 o + 218 Ko d'UTF-8) | ≈ 625 Ko, avant compression |
| Grilles `Cell` en mémoire (24 o/cellule) | 14,6 Mo |
| Écran visible seul (rendu mince, 4800 cellules) | ≤ 67 Ko en fixe, ≈ 10 Ko en plages (déduit) |
| Danse `swap_alt` (2 clones) | 2,8 à 4,3 ms |
| Prise d'instantané | 6 à 10 ms |
| Restauration dans un `Term` neuf | **5,6 à 22 ms** (machine chargée, load ≈ 5) |
| Décodage JSON | 33 à 85 ms : JSON à proscrire, prendre du binaire (protobuf ou plages) |

Après restauration, le `Term` est identique à l'original (contrôle `diff` vide).

## Recommandation et raisons

1. **Le démon est l'unique émulateur `Term`.** L'app GPUI, puis Kotlin et Swift, rendent un instantané de grille à nous suivi de diffs par lignes (`damage()`), et non des octets bruts. Raisons :
   - c'est la seule voie où l'état privé (région, tabulations, charset, piles, état du parseur, mise à jour synchronisée) n'a **jamais** besoin de sortir du démon ;
   - les clients mobiles n'embarqueront de toute façon pas alacritty ;
   - il y a une seule source de vérité pour les réponses aux requêtes (DA, DSR).
2. **Le live ne demande pas de fork.** Tout ce que le rendu mince consomme est public. Le primaire caché ne sert que pour un historique consulté pendant l'alt ou pour un point de reprise : la danse publique le couvre.
3. **Le patch n'est conditionné qu'au redémarrage du démon, pas à l'alt-screen.** Tout `Term` reconstruit depuis un point de reprise (redémarrage du démon avec des PTY vivants, ou un client qui exécute son propre `Term`) perd sans patch les tabulations, la région, le charset actif et la pile de titres, **dans le shell comme en alt** : les tabulations persistent après la sortie de l'alt, et des outils du shell posent aussi DECSTBM (barre de progression d'apt). Deux options :
   - accepter cette perte pour J2 (effets mesurés plus haut ; une partie s'auto-répare au prochain redraw de l'application, **(déduit)**) ;
   - prendre le patch de 9 lignes (`[patch.crates-io]`, à réappliquer à chaque montée de version).
   L'alternative sans patch, rejouer tout le journal d'octets, n'a pas de borne.
4. Écarté : le client qui exécute son propre `Term` restauré. Il a besoin du patch **et** doit hériter d'un parseur au repos. C'est plus de surface, sans gain pour le rendu.

Non couvert : liens OSC 8 et couleur de soulignement (getters et setters publics sur `Cell`, à ajouter au format), couleurs dynamiques OSC 4/10/11 (`colors()` et `set_color`, publics), piles clavier kitty, DECSCUSR `Hidden`/`HollowBlock`.
