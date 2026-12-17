# Nyris

Nyris est un environnement de développement pour agents, en Rust et GPUI. Un
démon (`nyris-daemon`) garde tout l'état durable dans SQLite ; l'application
(`nyris-app`) et la CLI (`nyris`) sont des clients du démon, qu'ils lancent s'il
ne tourne pas. Le protocole (`nyris-protocol`) est versionné et pensé pour qu'un
relais et des applications mobiles s'y branchent plus tard. Jalon en cours : J0
(socle), voir `docs/features.md`.

## Prérequis

- Rust : la version est lue dans `rust-toolchain.toml` (rustup l'installe seul).
- macOS : Xcode (ou les Command Line Tools).
- Linux : `sudo apt-get install -y build-essential pkg-config libfontconfig-dev libwayland-dev libxkbcommon-dev libxcb1-dev libxkbcommon-x11-dev libvulkan1`
- Windows : Visual Studio Build Tools (charge de travail « Développement Desktop en C++ », MSVC).

## Commandes

```sh
cargo build --workspace            # compile les 4 binaires dans target/debug
cargo test --workspace             # tests de tout l'espace de travail
./target/debug/nyris-app           # ouvre la fenêtre, lance le démon si besoin
./target/debug/nyris status        # interroge le démon
./target/debug/nyris daemon stop   # arrête le démon
```

`cargo test` doit se lancer avec `--workspace` : les tests d'un paquet cherchent
les binaires des autres à côté du leur.

Sur le Mac de l'auteur, les compilations passent par `nice -n 10 cargo … -j 3`
pour ne pas saturer la machine.

## Données

Tout vit dans un dossier de données : base `nyris.db`, `logs/`, et `daemon/`
(socket et jeton local, droits 0700). Par défaut c'est le dossier de données de
l'utilisateur pour `dev.nyris.Nyris` (macOS : `~/Library/Application
Support/dev.nyris.Nyris`, Linux : `~/.local/share/nyris`, Windows :
`%APPDATA%\nyris\Nyris\data`). La variable d'environnement `NYRIS_HOME` le
remplace, par exemple pour un essai jetable :

```sh
NYRIS_HOME=/tmp/nyris-essai ./target/debug/nyris status
```

## Licence

MIT, voir `LICENSE`. Code tiers repris et politique des licences de dépendances :
`THIRD_PARTY_NOTICES.md`.
