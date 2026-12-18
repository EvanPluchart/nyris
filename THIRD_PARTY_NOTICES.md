# Mentions tierces

Nyris est publié sous licence MIT (voir `LICENSE`). Ce fichier liste le code tiers
repris tel quel dans ce dépôt, avec sa licence d'origine. Les dépendances Cargo
ne sont pas recopiées ici : elles se résolvent par `Cargo.lock`.

## Licences des dépendances

Seules des licences permissives sont acceptées : MIT, Apache-2.0, BSD, 0BSD, ISC,
Zlib, Unicode-3.0, BSL-1.0 (`xxhash-rust`, tirée par `notify`, texte dans
`LICENSES/BSL-1.0.txt`) et CC0-1.0 (`tiny-keccak`, `notify`). Le MPL-2.0 est
toléré pour des crates non modifiées (`option-ext`, `dwrote`, `cbindgen`, par
exemple). Aucune dépendance GPL, LGPL ou AGPL.

## `gpui_tokio` (Zed Industries)

- Fichier : `crates/nyris-app/src/gpui_tokio.rs`
- Origine : `crates/gpui_tokio/src/gpui_tokio.rs` du dépôt
  <https://github.com/zed-industries/zed>, commit
  `d544470d1d3770f0024651dbf121525564a2657c`
- Copyright 2022 - 2025 Zed Industries, Inc.
- Licence : Apache-2.0, texte complet dans `LICENSES/Apache-2.0.txt`
- Modifications : en-tête de licence et `#![allow(dead_code)]` ajoutés ; code inchangé.

## Icônes Lucide (`gpui-kit-assets`)

- Embarquées dans le binaire par la crate `gpui-kit-assets` 1.0.0 (dépendance de
  `gpui-kit`) ; non copiées dans ce dépôt.
- Origine : <https://lucide.dev>
- Copyright (c) 2026 Lucide Icons and Contributors
- Licence : ISC. Les icônes dérivées du projet Feather (Cole Bemis) sont sous MIT.
  Texte complet des deux dans `LICENSES/Lucide-ISC-MIT.txt`
