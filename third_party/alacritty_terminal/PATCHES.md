# Correctif Nyris sur `alacritty_terminal` 0.26.0

Copie de la crate publiée `alacritty_terminal` 0.26.0 (crates.io, commit amont
`94e7c8874e526b1e67b349d9ba30ddf81669119e`, voir `.cargo_vcs_info.json`), branchée par `[patch.crates-io]`
dans le `Cargo.toml` racine. Licence Apache-2.0 (`LICENSE-APACHE`).

Retraits (fichiers inutiles à la compilation comme dépendance) : `tests/` (46 Mo de références),
`Cargo.lock`, `.cargo-ok`.

Seul ajout : 9 lignes d'accesseurs publics dans `src/term/mod.rs`, juste avant `swap_alt`, aucune ligne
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
    // nyris-patch (end)
```

Montée de version : recopier la nouvelle version publiée, réappliquer ces lignes (`grep nyris-patch`),
changer l'épinglage `=0.26.0` du `Cargo.toml` racine, puis `cargo test -p nyris-term`.
