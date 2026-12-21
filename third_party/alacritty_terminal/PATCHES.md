# Correctif Nyris sur `alacritty_terminal` 0.26.0

Copie de la crate publiée `alacritty_terminal` 0.26.0 (crates.io, commit amont
`94e7c8874e526b1e67b349d9ba30ddf81669119e`, voir `.cargo_vcs_info.json`), branchée par `[patch.crates-io]`
dans le `Cargo.toml` racine. Licence Apache-2.0 (`LICENSE-APACHE`).

Retraits (fichiers inutiles à la compilation comme dépendance) : `tests/` (46 Mo de références),
`Cargo.lock`, `.cargo-ok`.

Premier ajout : 9 lignes (10 depuis `cursor_style_set`) d'accesseurs publics dans `src/term/mod.rs`, juste avant `swap_alt`, aucune ligne
existante modifiée. Ils servent à l'instantané fidèle de `crates/nyris-term` : lire l'état privé du `Term`
(grille inactive, tabulations, région, jeu actif, titres) et écrire la grille inactive à la restauration
(passer par `swap_alt` écraserait le curseur sauvegardé du primaire).

```rust
    // nyris-patch: accessors for snapshot/restore (begin)
    pub fn inactive_grid(&self) -> &Grid<Cell> { &self.inactive_grid }
    pub fn inactive_grid_mut(&mut self) -> &mut Grid<Cell> { &mut self.inactive_grid }
    pub fn tab_stops(&self) -> Vec<usize> { self.tabs.tabs.iter().enumerate().filter(|t| *t.1).map(|t| t.0).collect() }
    pub fn scroll_region(&self) -> &Range<Line> { &self.scroll_region }
    pub fn active_charset(&self) -> CharsetIndex { self.active_charset }
    pub fn title(&self) -> Option<&str> { self.title.as_deref() }
    pub fn title_stack(&self) -> &[Option<String>] { &self.title_stack }
    pub fn cursor_style_set(&self) -> bool { self.cursor_style.is_some() } // nyris-patch: DECSCUSR seen
    // nyris-patch (end)
```

`cursor_style_set` (J2b tâche 6, une ligne de plus dans le même bloc) : vrai si le programme a posé la
forme du curseur (DECSCUSR), faux s'il suit le défaut de la configuration. `cursor_style()` ne les
distingue pas (un « bloc fixe » demandé vaut le défaut) ; l'app en a besoin pour appliquer ses réglages
de curseur seulement quand le programme n'a rien demandé. La restauration rétablit l'un ou l'autre par
`Handler::set_cursor_style(Some(..) | None)`, déjà public : aucun mutateur ajouté.

Bornes des titres (revue de sécurité, J2a tâche 4) : un flux hostile ne peut plus faire grossir la mémoire
par le titre (OSC 0/2) ni par sa pile (`CSI 22 t`). Lignes modifiées ou ajoutées, toutes marquées
`nyris-patch` sur la ligne même :

```rust
const TITLE_STACK_MAX_DEPTH: usize = 64; // nyris-patch: 4096 upstream
const MAX_TITLE: usize = 1024; // nyris-patch: bounded title, in bytes
const KEYBOARD_MODE_STACK_MAX_DEPTH: usize = 4096; // nyris-patch: was TITLE_STACK_MAX_DEPTH
        let title = title.map(|mut t| { let mut end = t.len().min(MAX_TITLE); while !t.is_char_boundary(end) { end -= 1; } t.truncate(end); t }); // nyris-patch
        for _ in 0..65 { // nyris-patch: 4097 upstream
        assert_eq!(term.title_stack.len(), 64); // nyris-patch: 4096 upstream
```

- La pile passe de 4096 à 64 entrées ; la pile des modes clavier garde 4096 (elle reprenait la même
  constante).
- `set_title` tronque le titre à 1024 octets sur une frontière de caractère avant de le garder et de
  l'annoncer (`Event::Title`) : `push_title` ne clone donc jamais plus de 1 Kio.
- Les deux dernières lignes adaptent le test unitaire amont de la pile (non exécuté par le
  workspace).

Invariant de `Row::occ` (J2a tâche 7), une ligne ajoutée dans `src/grid/row.rs`, `Row::grow` :

```rust
        self.occ = self.inner.len(); // nyris-patch: cells past `occ` must stay equal (restore stays exact)
```

`Row::reset` ne remet à zéro que les cellules `0..occ` quand le gabarit a la même couleur de fond que
la dernière cellule, en supposant les suivantes toutes égales. `grow` ajoutait des cellules par défaut
derrière des cellules remises au fond coloré sans avancer `occ` : l'invariant cassait, et le fond coloré
survivait à l'effacement suivant. L'instantané ne porte pas `occ` (état interne) : un terminal restauré
effaçait ces cellules, l'original non. Le test `random_bytes_always_roundtrip` de `nyris-term` (suite du
flux et redimensionnements après restauration) le trouvait ; avec l'invariant tenu, `occ` n'a plus
d'effet visible.

Compteur d'historique (J2b tâche 1), 4 lignes ajoutées dans `src/grid/mod.rs` : un champ de `Grid`, son
initialisation dans `Grid::new`, un accesseur et l'incrément dans `scroll_up`.

```rust
    history_pushed: u64, // nyris-patch: lines that entered history (full history included)
            history_pushed: 0, // nyris-patch
    pub fn history_pushed(&self) -> u64 { self.history_pushed } // nyris-patch
            if self.max_scroll_limit > 0 { self.history_pushed += positions as u64; } // nyris-patch
```

Total des lignes entrées dans l'historique depuis la création de la grille, compté là où elles y entrent
(`scroll_up` quand la région part du haut, effacement de l'écran compris), y compris quand l'historique
est plein et que les plus anciennes en sortent. Une grille sans historique (`max_scroll_limit` 0 : écran
alternatif, ou historique désactivé) ne compte rien. La taille de l'historique ne suffit pas : plein, elle
ne bouge plus, et le démon perdait le compte du défilement (`Frame.scrolled_into_history`).

Protocole clavier kitty (J2c1 tâche 12), dans `src/term/mod.rs` : une ligne corrigée et 7 lignes ajoutées
au bloc d'accesseurs, toutes marquées `nyris-patch`.

```rust
            let removed = self.keyboard_mode_stack.remove(0); // nyris-patch: was title_stack
    pub fn keyboard_mode_stacks(&self) -> (Vec<u8>, Vec<u8>) { (…) } // nyris-patch
    pub fn set_keyboard_mode_stacks(&mut self, active: &[u8], inactive: &[u8]) { // nyris-patch
        self.keyboard_mode_stack = active.iter().map(|&m| KeyboardModes::from_bits_truncate(m)).collect(); // nyris-patch
        self.inactive_keyboard_mode_stack = inactive.iter().map(|&m| KeyboardModes::from_bits_truncate(m)).collect(); // nyris-patch
        let mode = self.keyboard_mode_stack.last().copied().unwrap_or(KeyboardModes::NO_MODE).into(); // nyris-patch
        self.set_keyboard_mode(mode, KeyboardModesApplyBehavior::Replace); // nyris-patch
    } // nyris-patch
```

- Bogue amont : `push_keyboard_mode`, pile des modes pleine (4096), retirait l'entrée du bas de
  `title_stack` au lieu de `keyboard_mode_stack` : un titre perdu, et une panique (`remove(0)` sur un
  vecteur vide) sans titre empilé. Le démon pose `Config.kitty_keyboard`, un flux de 4097 `CSI > 1 u`
  l'aurait fait tomber.
- Les deux accesseurs servent l'instantané : piles des modes kitty de l'écran courant et de l'autre écran
  (bits de `KeyboardModes`), rendues à la restauration avec le mode courant recalculé depuis le haut de la
  pile, comme `swap_alt`.

Sauts de ligne de ConPTY (J2c2 tâche 5), 8 lignes ajoutées dans `src/term/mod.rs`, toutes marquées
`nyris-patch` : un champ de `Config` et sa valeur par défaut, un champ de `Term` et son initialisation, deux
lignes dans `carriage_return` et deux dans `linefeed`.

```rust
    crlf_join: Option<Line>, // nyris-patch: line of a `\r` at a full line, until the next linefeed
    pub join_crlf_at_margin: bool, // nyris-patch: ConPTY `\r\n` at a full line = soft wrap
            join_crlf_at_margin: false, // nyris-patch
            crlf_join: None, // nyris-patch
        let at_margin = self.config.join_crlf_at_margin && self.grid.cursor.input_needs_wrap && self.mode.contains(TermMode::LINE_WRAP); // nyris-patch
        self.crlf_join = at_margin.then_some(self.grid.cursor.point.line); // nyris-patch
        let cursor = self.grid.cursor.point; // nyris-patch
        if self.crlf_join.take() == Some(cursor.line) && cursor.column == 0 { let last = Column(self.columns() - 1); self.grid[cursor.line][last].flags.insert(Flags::WRAPLINE); } // nyris-patch
```

ConPTY repeint une ligne plus longue que l'écran en la coupant par `\r\n` à la marge : sans correctif, la
ligne logique est cassée en deux (copie, recherche, liens, redimensionnement). `Config.join_crlf_at_margin`
(faux par défaut, posé par le démon pour les terminaux Windows seulement) : un `\r` reçu quand la ligne est
pleine et le retour à la ligne en attente (`input_needs_wrap`, retour automatique actif) note sa ligne ; le
saut de ligne qui suit (LF, VT, FF), curseur toujours sur cette ligne en colonne 0, marque sa dernière
cellule `WRAPLINE` avant de descendre ou de faire défiler, comme un retour automatique. Tout autre `\r`, ou
tout saut de ligne, efface la note ; ailleurs, `\r\n` reste une coupure dure. La note n'est pas dans
l'instantané : un point de reprise pris entre le `\r` et le `\n` restaure une coupure dure (une ligne).
Limite connue : la note survit aux déplacements et défilements entre le `\r` et le `\n` (CUP revenu en
colonne 0 de la même ligne, `CSI S`/`CSI T`, changement d'écran) ; ConPTY n'émet pas ces suites-là.

Montée de version : recopier la nouvelle version publiée, réappliquer ces lignes (`grep nyris-patch`),
changer l'épinglage `=0.26.0` du `Cargo.toml` racine, puis `cargo test -p nyris-term`.

Analyseur (J2a tâche 7) : savoir l'analyseur au repos demande l'état privé de `vte`, qu'un correctif
d'`alacritty_terminal` n'atteint pas. `vte` 0.15.0 est donc vendu à son tour, avec 2 lignes listées dans
`third_party/vte/PATCHES.md`.
