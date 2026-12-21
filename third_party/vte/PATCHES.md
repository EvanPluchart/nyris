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

Ajout (J2c2 tâche 1a) : borne de l'OSC avec la fonctionnalité `std` (tampon `osc_raw` sans limite en
amont : un programme pouvait faire grossir la mémoire du démon sans fin). Au-delà de 160 Kio (au-dessus des
128 Kio de base64 d'un OSC 52 accepté par `crates/nyris-term`), la séquence est ignorée jusqu'à son
terminateur (BEL, CAN, SUB ou ESC, dont ST : un ESC nu ouvre la séquence suivante, comme en amont
pour tout OSC), sans être transmise, et l'analyseur repart propre. Le chemin `no_std`
d'amont tronque au lieu d'ignorer : inchangé. Test : `oversized_osc_is_dropped_and_parser_recovers` dans
`crates/nyris-term/tests/roundtrip.rs` (`third_party/vte` est hors du workspace).

```rust
// src/lib.rs, après `const MAX_OSC_RAW`
#[cfg(feature = "std")] const MAX_OSC_RAW_STD: usize = 160 * 1024; // nyris-patch: above OSC 52's 128 KiB of base64
// src/lib.rs, dans `struct Parser`, avant `ignoring`
    osc_oversized: bool, // nyris-patch: OSC over MAX_OSC_RAW_STD, skipped until its terminator
// src/lib.rs, dans `action_osc_put`, avant `self.osc_raw.push(byte)`
        #[cfg(feature = "std")] if self.osc_raw.len() >= MAX_OSC_RAW_STD { self.osc_oversized = true; return; } // nyris-patch
// src/lib.rs, dans `osc_end`, à la place de `self.osc_dispatch(performer, byte);`
        if !self.osc_oversized { self.osc_dispatch(performer, byte); } // nyris-patch: oversized OSC dropped
        self.osc_oversized = false; // nyris-patch
```

Montée de version : recopier la nouvelle version publiée, réappliquer ces lignes (`grep nyris-patch`),
puis `cargo test -p nyris-term`.
