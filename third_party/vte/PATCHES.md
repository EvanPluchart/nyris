# Correctif Nyris sur `vte` 0.15.0

Copie de la crate publiée `vte` 0.15.0 (crates.io, commit amont
`3b3da71c34cc1256c7e20981cf03f8eb95e08ffc`, voir `.cargo_vcs_info.json`), branchée par `[patch.crates-io]`
dans le `Cargo.toml` racine. Licence MIT ou Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`).

Retraits (inutiles à la compilation comme dépendance) : `tests/`, `doc/`, `.builds/`, `Cargo.lock`,
`.cargo-ok`, `.gitignore`.

Ajout (J2a tâche 7) : 2 lignes d'accesseurs publics, aucune ligne existante modifiée. L'état de
l'analyseur (séquence entamée, caractère UTF-8 coupé) n'est pas dans l'instantané de `crates/nyris-term` :
le démon ne prend un point de reprise que lorsque l'analyseur est au repos (`Emulator::at_safe_point`),
pour que point de reprise + journal redonnent exactement l'écran.

```rust
// src/lib.rs, dans `impl Parser`, avant `advance_until_terminated`
    pub fn is_ground(&self) -> bool { self.state == State::Ground && self.partial_utf8_len == 0 } // nyris-patch: no sequence or UTF-8 char pending
// src/ansi.rs, dans `impl Processor`, avant `sync_bytes_count`
    pub fn is_ground(&self) -> bool { self.parser.is_ground() } // nyris-patch: see `Parser::is_ground`
```

Montée de version : recopier la nouvelle version publiée, réappliquer ces lignes (`grep nyris-patch`),
puis `cargo test -p nyris-term`.
