# J14b — Empaquetage, signature et publication : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** deuxième plan de la chaîne de sortie (spec §10.1). Part de J14a fusionné ; tourne en parallèle de J14d,
J14e, J14g. J14c (mises à jour) et J14h (cycle de vie) l'attendent. Numéros : table de
`2026-12-28-j14a-socle.md` (`Request` 394, `Response` 183, capacité `install.v1`).

**Portées (réconciliation du 2026-12-28, spec §15.1).** Chaque tâche de ce plan qui ajoute une requête (ou une variante
d'une requête existante) ajoute au même commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc
`// J14B`), selon la table du §15.1 de la spec, avec sa ligne de `scope_rule_exhaustive`.

**Goal :** « des paquets pour les trois OS dont l'origine se vérifie, un manifeste signé par une clé de rôle, des flux de
publication où aucun secret ne fuit, et un démon qui sait comment il a été installé » (spec §4.1, §5.3, §5.4, §5.5).

**Architecture :**
- **Runtime** : `crates/nyris-runtime/src/release/{mod.rs,manifest.rs,keys.rs,verify.rs,version.rs}` (format du
  manifeste, clés publiques compilées, vérification pure, comparaison de versions) — J14c les consomme.
- **Outil de publication** (jamais livré) : crate `crates/nyris-release` **posé par J11f** (binaire `nyris-release` :
  `manifest` réduit aux archives serveur, `signed-bytes`, `verify`), que J14b étend : `manifest` (tous les artefacts,
  écrit `nyris-release.json`, et `SHA256SUMS` ajouté ici), `verify` (vérifie un manifeste et sa
  signature avec les clés compilées), `freshness`, `keys` (écrit `keys.json`).
- **Empaquetage** : `packaging/{macos,windows,linux,homebrew}/`, scripts `scripts/package/{macos.sh,windows.ps1,
  linux.sh}`, `scripts/release/gen-keys.sh`.
- **Lanceurs Windows** : crate neuf `crates/nyris-launcher` (binaires `Nyris.exe` stable et `nyris.exe` de `bin\`),
  Windows seulement, sans dépendance hors `windows-sys`.
- **Flux** : `.github/workflows/{release.yml,nightly.yml,freshness.yml}` ; `ci.yml` gagne `package-check`.
- **Démon** : `crates/nyris-daemon/src/install.rs` (`InstallInfoGet`, lecture de `install.json` posé par le paquet).
- **Protocole** : section `// J14b (install.v1)` de `update.proto` ; `Request` 394, `Response` 183.

**Tech Stack :** Rust 1.100.1 ; `ring` 0.17 (au lock : `ECDSA_P256_SHA256_ASN1` pour vérifier, `EcdsaKeyPair` dans les
tests seulement) ; `sha2` 0.11 ; `serde_json` ; `hex`, `base64`, `time` (au lock). Outils de CI de la spec §3.4. Aucun
crate neuf dans l'app ni le démon ; `cargo about` installé par la CI (outil, pas dépendance).

**Spec :** §2 objectif 2 ; §3.4, §3.5 ; §4.1, §4.3, §4.6 ; §5.1 ; §5.3 ; §5.4 ; §5.5 (format, vérification,
fraîcheur ; la pose est à J14c) ; §8 (clés hors dépôt) ; §9 (`release_verify_*`, `release_workflow_never_echoes_secrets`) ;
§11.1 l. 780 (livraison), 785, 797, 805 (Windows), 819 (schéma), 821 ; §13 Q1–Q6. Plan modèle :
`2026-12-24-j9a-socle-fichiers.md`.

**Sources (MIT) :** Orca, commit `aa011193` : `Casks/orca.rb` (forme du cask : `auto_updates true`, `binary`,
`depends_on macos:`), `src/main/updater/mac-install/` (ordre de signature, agrafage). Windows Terminal (MIT, Microsoft) :
`conpty.dll`, `OpenConsole.exe` d'une publication épinglée par SHA-256.

**Écarts du plan avec la spec (faits du code) :**
1. `scripts/macos-dev-app.sh` vient de J6c (branche `j6c`) ; s'il n'est pas sur `main` au début de la tâche 4, la tâche
   l'écrit sous ce nom (même rôle : assembler `target/Nyris.app`) et le dit.
2. La vérification du manifeste (spec §5.5, « J14b écrit, J14c lit ») est **écrite ici** : le flux `manifest` la rejoue
   sur ce qu'il vient de signer avant de publier, et J14c l'appelle telle quelle.

## Amendements de la relecture (spec §14, font foi sur les tâches)

- **R24** : une Nightly porte `<prochaine mineure>.0-nightly.AAAAMMJJ.N` ; `Version::cmp` ne compare que dans un canal (`fn newer_in_channel`) ; la CI réécrit `version` du `Cargo.toml` du workspace par `sed` avant le build et vérifie l'égalité avec l'étiquette (test `workflow_sets_version_from_tag`).
- **R25** : signature `ECDSA_P256_SHA256_ASN1` (DER d'`openssl`) ; clés publiques en point non compressé de 65 octets **en hexadécimal** dans `keys.rs` (et non `include_bytes!` de fichiers `.pub` binaires ; les fichiers `packaging/keys/*.pub.hex` restent la source lue par le script de génération) ; `Trust` en paramètre ; ordre de `signing` par OS : macOS `developer-id > adhoc > none`, Windows `authenticode > none`, Linux `gpg > none` (AppImage : `none`) — remplace l'ordre de la tâche 2.
- **R37** : `release.yml` construit par `-p nyris-app -p nyris-daemon -p nyris-pty-host -p nyris-cli -p nyris-launcher` ; test `no_fake_forge_in_packages` (liste des fichiers de chaque paquet) ; les actions de `ci.yml` sont aussi épinglées par SHA (`actions_pinned_by_sha` couvre `ci.yml`).
- **R1, R2** : `install.json` porte aussi `version` (lu par J14c pour le « paquet remplacé » et la copie stable) ; la disposition `bin/` est celle de `Paths::bin_dir()` (J14c), le paquet n'y écrit rien.
- **R26** : `scripts/package/macos.sh` embarque un `Info.plist` dans `nyris-daemon` et `nyris-pty-host` (`-sectcreate __TEXT __info_plist`, identifiants `dev.nyris.daemon`, `dev.nyris.pty-host`) ; test `daemon_has_embedded_plist` (`otool -s __TEXT __info_plist`).
- **R21** : `sherpa-onnx` est construit hors ligne en CI (`SHERPA_ONNX_LIB_DIR` vers une archive épinglée par SHA-256) : J14b prépare l'étape et sa somme dans `packaging/third_party/sherpa-onnx.sha256` quand J14m4 l'ajoute (étape sautée tant que le crate est absent).

## Carte du parallélisme

Ordre : **1 → 2 → (3 ∥ 4 ∥ 5 ∥ 6) → 7 → 8 → 9 → 10**. 3 (runtime et outil), 4 (macOS), 5 (Windows), 6 (Linux) touchent
des dossiers disjoints ; un seul agent lourd à la fois sur la machine, les constructions Windows et Linux tournent en CI.

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{update,daemon}.proto`, `nyris-protocol`, `client.rs`, `server.rs`, `nyris-daemon/src/install.rs` |
| 2 | runtime | 2, 3 | `nyris-runtime/src/release/*`, `crates/nyris-release/*` |
| 3 | paquets | 4, 5, 6 | `packaging/*`, `scripts/package/*`, `crates/nyris-launcher/*` |
| 4 | flux | 7, 8 | `.github/workflows/*`, `about.toml`, `about.hbs`, `scripts/release/*` |
| 5 | seule | 9, 10 | docs, `README.md`, `docs/features.md` |

## Global Constraints

**Sécurité (spec §8, mot pour mot)**
- « clés privées seulement dans les secrets des environnements GitHub (`release`, `nightly`, `freshness`), exposées aux
  seules étapes de signature ; clé de secours et clé maîtresse OpenPGP hors ligne ; les pull requests n'ont aucun secret
  (`pull_request`, jamais `pull_request_target`) ; actions épinglées par SHA ; test de flux « aucun `echo` d'un secret » ».
- « Les secrets ne sont jamais écrits sur le disque d'un job hors d'un fichier temporaire 0600 supprimé à la fin de
  l'étape ; `set -x` interdit dans les étapes de signature ».
- « les étapes Apple et Windows s'activent quand leurs secrets existent dans l'environnement protégé de la CI » : une
  étape dont le secret manque est **sautée et le dit** (`::notice::`), jamais en échec ; le manifeste écrit alors
  `signing: adhoc` (macOS) ou `none` (Windows).
- Les tests n'utilisent que des clés de test générées à la volée (`EcdsaKeyPair::generate_pkcs8`) ; **aucune** clé, même
  de test, n'est commitée sous forme privée.

**Manifeste (spec §5.5)** : forme exacte de la spec ; signature sur `nyris-release/v1\0<usage>\0` suivi des octets ;
usages `manifest`, `freshness`, `sums`, `rotation` ; manifeste ≤ 64 Kio ; `expires_at` = `published_at` + 120 jours ;
fraîcheur + 14 jours.

**Paquets (spec §5.4)** : identifiant `dev.nyris.app` ; NSIS par utilisateur, aucune élévation, `/S` silencieux ;
`bin\nyris.exe` jamais `.cmd` ; Linux dans `/usr/lib/nyris/` ; dépôts Stable et RC seulement, deux versions gardées ;
`Signed-By` (deb822), `gpgcheck=1`, `repo_gpgcheck=1`.

**Licences** : liste admise de la spec §5.4 « Notices » ; échec de la publication sinon.

**Machine et tests** : portes de J14a ; le Mac du propriétaire ne construit que `Nyris.app` (`nice -n 10`, `-j 3`) ; les
paquets Windows et Linux sont vérifiés par `package-check` en CI ; aucun test ne touche le réseau.

## Review Focus

1. **Aucun secret ne peut fuir d'un flux** : pas de `echo` ni de `set -x` dans une étape qui voit `secrets.*`, pas de
   secret dans une étape d'un job déclenché par `pull_request`. → tâche 7 (`release_workflow_never_echoes_secrets`,
   `pr_jobs_have_no_secrets`).
2. **Un manifeste Stable signé par la clé Nightly est refusé**, une clé révoquée aussi, un `keys.json` de `seq` plus bas
   aussi. → tâche 2 (`release_verify_wrong_role`, `release_verify_revoked`, `keys_rotation_seq_never_goes_back`).
3. **Le flux ne publie jamais un manifeste qu'il ne sait pas relire** : `nyris-release verify` tourne après la signature
   et avant `publish`. → tâche 7 (`manifest_job_verifies_before_publish`).
4. **L'installateur Windows n'élève jamais** et le lanceur stable lance la version de `current` sans shell. → tâche 5
   (`nsis_requests_user_level`, `launcher_reads_current_no_shell`).
5. **`InstallInfo` dit vrai** : un binaire nu n'annonce jamais `can_self_update`. → tâche 1 (`install_info_bare`).

---

### Task 1 : contrat `install.v1` et `InstallInfo`

**Files :** Modify `proto/nyris/v1/{update.proto,daemon.proto}`, `crates/nyris-protocol/src/lib.rs`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs` ; Create `crates/nyris-daemon/src/install.rs` ;
Test : `#[cfg(test)]` de `install.rs`, `server.rs`, `client.rs`.

**Interfaces :**
- Consumes : section `// J14b (install.v1)` (J14a), `Paths`, `std::env::current_exe`.
- Produces :
  - `update.proto` : `InstallInfoGet {}` ; `InstallInfo { string version = 1; string channel = 2; string package_kind =
    3; string install_root = 4; string signing = 5; bool can_self_update = 6; string os = 7; string arch = 8; string
    min_os = 9; string os_version = 10; }` ;
  - `daemon.proto` : `Request` 394 `install_info_get`, `Response` 183 `install_info` ; `CAP_INSTALL = "install.v1"` ;
  - `install.json` (posé par chaque paquet à côté des binaires : `Contents/Resources/install.json`, `app-<version>\
    install.json`, `/usr/lib/nyris/install.json`, et dans l'AppImage) : `{ "package_kind", "channel", "signing" }` ;
    absent → `package_kind: "bare"` (binaire nu) ou `"dev"` (si `NYRIS_DEV=1` ou chemin sous `target/`) ;
  - `pub fn install_info(exe: &Path) -> InstallInfo` ; `can_self_update` = `dmg | nsis | appimage` et racine inscriptible ;
  - `client.install_info()` (`require(CAP_INSTALL)`).
- [ ] **Step 1 : tests rouges** : `install_info_bare` (aucun `install.json` → `bare`, `can_self_update` faux) ;
  `install_info_dmg` (dossier temporaire imitant `Nyris.app/Contents/{MacOS,Resources/install.json}`) ;
  `install_info_deb_never_self_updates` ; `install_info_needs_cap`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-runtime --
  --test-threads=3 install_info` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes ; porte Windows. **Step 5 :** commit « démon :
  install.v1 ».

### Task 2 : format du manifeste, clés, vérification (`nyris-runtime::release`)

**Files :** Modify `crates/nyris-runtime/src/release/{mod.rs,manifest.rs,keys.rs,verify.rs,version.rs}` (**posés par
J11f** au format ci-dessous : format complet, clés par rôle, `signed_bytes`, `verify_manifest` avec signature, rôle,
schéma, canal et taille ; réconciliation du 2026-12-28) ; Modify `packaging/keys/*.pub` (J11f) ; Test : `#[cfg(test)]` de
chacun. J14b ajoute : `Signing` et ses rangs, `Seen` et `NotNewer`, `FromFuture`, `Replayed`, `Expired` (sautée quand
`allow_older`), `WeakerSigning`, `Revoked`, `verify_freshness`, `verify_rotation` ; les tests de J11f restent.

**Interfaces :**
- Produces :
  - `pub struct Manifest { schema: u32, version: Version, channel: Channel, published_at: i64, expires_at: i64,
    notes_url: String, min_os: MinOs, pty_protocol: u32, min_pty_protocol: u32, db_schema: Vec<i64>,
    reads_newer_schema: bool, min_safe_version: Option<Version>, security: bool, artifacts: Vec<Artifact> }` ; `Artifact
    { name, platform, arch, kind: ArtifactKind, size: u64, sha256: [u8; 32], signing: Signing }` ; `enum Signing { None,
    Adhoc, Gpg, Authenticode, DeveloperId }` avec `Ord` (None < Adhoc < Gpg = rang Linux à part, comparé seulement entre
    paquets Linux ; Authenticode et DeveloperId au rang le plus haut de leur OS) — `fn at_least(&self, installed:
    &Signing, os: Os) -> bool` ;
  - `pub enum Channel { Stable, Rc, Nightly }` ; `pub struct Version` (semver `MAJ.MIN.COR[-rc.N|-nightly.AAAAMMJJ.N]`,
    `Ord` semver) ;
  - `keys.rs` : `pub enum KeyRole { Stable, Nightly, Freshness, Recovery }` ; `pub static COMPILED_KEYS: &[(KeyRole,
    &[u8; 65])]` (points P-256 non compressés, en hexadécimal dans `keys.rs` selon R25 ; source
    `packaging/keys/<rôle>.pub.hex` ; **posé par J11f**) ; au départ des **clés de remplacement** marquées `PLACEHOLDER` dont la vérification échoue
    toujours (`KeyError::Placeholder`) tant que le propriétaire n'a pas commité les vraies (spec §13 Q4) ; `pub static
    REVOKED: &[[u8; 32]]` (empreintes SHA-256) ;
  - `pub fn signed_bytes(usage: Usage, body: &[u8]) -> Vec<u8>` ; `pub enum Usage { Manifest, Freshness, Sums, Rotation
    }` ;
  - `verify.rs` : `pub struct Trust { keys: Vec<(KeyRole, PublicKey)>, revoked: Vec<[u8; 32]>, keys_seq: u64 }` ;
    `pub struct Seen { highest_published_at: i64, installed: Version, installed_signing: Signing }` ; `pub fn
    verify_manifest(body: &[u8], sig: &[u8], channel: Channel, trust: &Trust, seen: &Seen, now: i64, allow_older: bool)
    -> Result<Manifest, ReleaseError>` ; `pub fn verify_freshness(body, sig, manifest_sha256, trust, now) -> Result<(),
    ReleaseError>` ; `pub fn verify_rotation(body, sig, trust) -> Result<Trust, ReleaseError>` ; `ReleaseError::{
    Signature, WrongRole, Revoked, Schema, Channel, NotNewer, FromFuture, Replayed, Expired, NoFreshness, TooLarge,
    WeakerSigning, Placeholder }` → codes `update_signature`, `update_stale` (Expired, NoFreshness, Replayed), …
- [ ] **Step 1 : tests rouges** (clés de test générées) : `release_verify_ok` ; `release_verify_wrong_role` (Stable
  signé par Nightly) ; `release_verify_nightly_key_only_for_nightly` ; `release_verify_revoked` ;
  `release_verify_channel_mismatch` ; `release_verify_not_newer` (et accepté avec `allow_older`) ;
  `release_verify_from_future` (+2 jours) ; `release_verify_replayed` (`published_at` < vu) ; `release_verify_expired` ;
  `release_verify_too_large` (65 Kio) ; `release_verify_weaker_signing` (installé `developer-id`, proposé `adhoc`) ;
  `release_verify_usage_separation` (signature `sums` présentée comme `manifest` → refus) ;
  `freshness_must_match_manifest_sha` ; `keys_rotation_seq_never_goes_back` ; `keys_rotation_needs_recovery_key` ;
  `placeholder_keys_never_verify` ; `version_order` (`1.0.0-rc.1 < 1.0.0-rc.2 < 1.0.0`, nightly ordonnées par date).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-runtime -- --test-threads=3 release_ freshness_ keys_rotation
  placeholder_keys version_order` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes. **Step 5 :** commit « runtime : manifeste de publication
  et vérification ».

### Task 3 : outil `nyris-release` (manifeste, sommes, fraîcheur, clés)

**Files :** Modify `crates/nyris-release/{Cargo.toml,src/main.rs}` (**posés par J11f** : `manifest` réduit aux archives
serveur, `signed-bytes`, `verify` ; réconciliation du 2026-12-28) ; Modify `scripts/release/sign-manifest.sh` (J11f) ;
Test : `crates/nyris-release/tests/cli.rs` (J11f, complété).

**Interfaces :**
- Consumes : `nyris_runtime::release::*`.
- Produces : sous-commandes (`clap`) :
  - `nyris-release manifest --dir <artefacts> --version <v> --channel <c> --notes-url <u> --pty-protocol <n>
    --min-pty-protocol <n> --min-os-macos <v> --min-os-windows <v> --min-glibc <v> [--security] [--min-safe <v>] --out
    <fichier>` : liste les artefacts par motif de nom (`Nyris-<v>-macos-universal.{dmg,zip}`, `Nyris-<v>-windows-x64-
    setup.exe`, `Nyris-<v>-linux-<arch>.{AppImage,deb,rpm}`, `nyris-server-<v>-<plateforme>.tar.gz` de J11f et J11j : `linux-x64`,
    `linux-arm64`, `macos-x64`, `macos-arm64`, `linux-x64-musl`, `linux-arm64-musl`), lit `signing` dans
    `<artefact>.signing` écrit par l'étape de signature, écrit le JSON (clés triées) et `SHA256SUMS` ;
  - `nyris-release signed-bytes --usage <u> <fichier>` : écrit sur stdout les octets à signer (préfixe + corps), pour
    `openssl dgst -sha256 -sign` ;
  - `nyris-release verify --manifest <f> --sig <s> --channel <c> [--keys-dir packaging/keys]` : code 0 ou 1 avec la
    raison ;
  - `nyris-release freshness --manifest <f> --channel <c> --out <f>` ; `nyris-release keys --seq <n> --out <f>`.
- [ ] **Step 1 : tests rouges** : `manifest_lists_artifacts_and_sums` (dossier de faux artefacts) ;
  `manifest_refuses_unknown_artifact_name` ; `signed_bytes_prefix` ; `verify_cli_exit_codes` (clé de test passée par
  `--keys-dir` d'un dossier temporaire) ; `sha256sums_matches_manifest`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-release -- --test-threads=3` → FAIL.
- [ ] **Step 3 :** implémenter. **Step 4 :** → PASS ; portes. **Step 5 :** commit « outil nyris-release ».

### Task 4 : macOS — `Nyris.app` universel, `Info.plist`, signature, notarisation, `.dmg`

**Files :** Create `packaging/macos/{Info.plist.tmpl,entitlements.plist,dmg-background.png}`,
`scripts/package/macos.sh` ; Modify (ou Create, écart 1) `scripts/macos-dev-app.sh` ; Test :
`scripts/package/tests/macos_plist_test.sh` (lancé par `package-check` sur `macos-latest`).

**Interfaces :**
- Produces : `scripts/package/macos.sh --version <v> --channel <c> --sign adhoc|developer-id [--notarize] --out <dir>` :
  1. `cargo build --release --target aarch64-apple-darwin` et `x86_64-apple-darwin`, `lipo -create` des quatre
     binaires ; 2. assemble `Nyris.app` (`Contents/MacOS/{nyris-app,nyris-daemon,nyris-pty-host,nyris}`,
     `Contents/Resources/{nyris.icns,install.json}`, `Info.plist` depuis le modèle : `CFBundleIdentifier`
     `dev.nyris.app`, `CFBundleShortVersionString`, `CFBundleURLTypes` (`nyris`), `CFBundleDocumentTypes` (dossiers
     `public.folder`, texte `public.text`, rôle `Viewer`), `LSMinimumSystemVersion` (valeur arrêtée en Step 0),
     `NSMicrophoneUsageDescription`, `NSLocalNetworkUsageDescription`) ; 3. signe de l'intérieur vers l'extérieur
     (`codesign --force --options runtime --timestamp --entitlements … -s <identité|->`) ; 4. si `--notarize` et les
     variables `NOTARY_KEY_ID`, `NOTARY_ISSUER`, `NOTARY_KEY_PATH` existent : `xcrun notarytool submit --wait` puis
     `xcrun stapler staple` ; sinon `::notice::notarisation sautée` ; 5. `ditto -c -k --keepParent` →
     `Nyris-<v>-macos-universal.zip` ; 6. `.dmg` (`hdiutil create -format UDZO`, lien `/Applications`) ; 7. écrit
     `<artefact>.signing`.
  - `entitlements.plist` : `com.apple.security.device.audio-input` seulement (ajouts : décision écrite dans le commit).
  - `scripts/macos-dev-app.sh` gagne `--universal` et `--sign adhoc|developer-id` en appelant les étapes 2 et 3.
- [ ] **Step 0 :** relever la version minimale de macOS exigée par gpui 0.3 (`gpui` `Cargo.toml` ou son `build.rs` :
  `MACOSX_DEPLOYMENT_TARGET`) ; l'écrire dans le modèle et dans `docs/release/README.md`.
- [ ] **Step 1 : tests rouges** : `macos_plist_test.sh` (`plutil -lint` ; `CFBundleIdentifier` = `dev.nyris.app` ; schéma
  `nyris` présent ; aucune clé de droit hors de la liste) ; `macos_adhoc_bundle_verifies` (sur `macos-latest` :
  `codesign --verify --deep --strict` passe sur le paquet ad hoc ; `codesign -d --entitlements -` ne montre que
  `audio-input`).
- [ ] **Step 2 :** `bash scripts/package/tests/macos_plist_test.sh` → FAIL. **Step 3 :** écrire. **Step 4 :** → PASS
  (localement : `nice -n 10 scripts/package/macos.sh --sign adhoc` une fois, `uptime` d'abord). **Step 5 :** commit
  « paquet macOS : app universelle, signature, dmg ».

### Task 5 : Windows — lanceurs, NSIS, ConPTY livré

**Files :** Create `crates/nyris-launcher/{Cargo.toml,src/{stable.rs,cli.rs,common.rs}}`, `packaging/windows/{nyris.nsi,
conpty.sha256,app.manifest}`, `scripts/package/windows.ps1` ; Test : `#[cfg(test)]` de `common.rs`,
`scripts/package/tests/nsis_check.ps1`.

**Interfaces :**
- Produces :
  - `common.rs` : `pub fn read_current(root: &Path) -> Result<String, LaunchError>` (fichier `current` : une ligne
    `app-<version>` ; nom validé `^app-[0-9A-Za-z.\-]+$`) ; `pub fn target(root, which: Which) -> PathBuf` ;
  - `stable.rs` (`Nyris.exe`, sous-système `windows`) : lit `current`, lance `app-<v>\nyris-app.exe` avec ses arguments
    par `CreateProcessW` (ligne de commande construite par la règle de citation de `CommandLineToArgvW`), jamais par un
    shell ; en cas d'échec trois fois de suite dans les 60 s (compteur dans `%LOCALAPPDATA%\Nyris\launcher.json`),
    lance la version de `previous` (retour d'urgence de la spec §5.7 ; la logique fine est à J14c) ;
  - `cli.rs` (`bin\nyris.exe`, console) : même lecture, lance `app-<v>\nyris.exe`, attend, rend son code ;
  - `nyris.nsi` : `RequestExecutionLevel user`, `InstallDir $LOCALAPPDATA\Programs\Nyris`, pose de la disposition de la
    spec §5.4, `PATH` de l'utilisateur (`HKCU\Environment` puis `SendMessageTimeout(WM_SETTINGCHANGE)`), schéma `nyris`
    et associations sous `HKCU\Software\Classes`, entrée de désinstallation `HKCU\…\Uninstall\Nyris`, raccourci du menu
    Démarrer avec AppUserModelID `dev.nyris.app` ; `/S` silencieux ; mise à jour : écrit `app-<v>\` puis remplace
    `current` par écriture dans un fichier voisin et `Rename` ;
  - `conpty.sha256` : version et SHA-256 de `conpty.dll` et `OpenConsole.exe` de la publication épinglée de Windows
    Terminal ; `windows.ps1` les télécharge, vérifie la somme (`Get-FileHash`), les copie dans `app-<v>\conpty\` ;
    somme différente → échec ;
  - signature : si `WINDOWS_SIGNING_*` existe, appel de l'outil du service (spec §13 Q2) sur chaque `.exe` et sur
    l'installateur, sinon `::notice::Authenticode sauté` ; `<artefact>.signing`.
- [ ] **Step 1 : tests rouges** : `launcher_reads_current_no_shell` (un `current` avec `app-1.0.0 & calc` → refus
  `LaunchError::BadName`) ; `launcher_falls_back_to_previous_after_three_failures` (horloge injectée) ;
  `nsis_requests_user_level` (`nsis_check.ps1` : `RequestExecutionLevel user`, aucune écriture `HKLM`) ;
  `conpty_sums_pinned` (fichier présent, sommes de 64 caractères hexadécimaux).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-launcher -- --test-threads=3` (cible hôte : les fonctions de
  `common.rs` sont portables ; `stable.rs` et `cli.rs` derrière `cfg(windows)`) → FAIL.
- [ ] **Step 3 :** écrire. **Step 4 :** → PASS ; porte Windows (`cargo clippy --target x86_64-pc-windows-msvc -p
  nyris-launcher`). **Step 5 :** commit « paquet Windows : lanceurs, NSIS, ConPTY livré ».

### Task 6 : Linux — AppImage, `.deb`, `.rpm`, dépôts signés

**Files :** Create `packaging/linux/{nyris.desktop,nyris-archive-keyring.asc.PLACEHOLDER,nyris.repo.tmpl,
nyris.sources.tmpl,AppRun}`, `scripts/package/linux.sh`, `scripts/release/linux-repos.sh` ; Test :
`scripts/package/tests/linux_check.sh`.

**Interfaces :**
- Produces : `linux.sh --version <v> --arch x86_64|aarch64 --out <dir>` : arbre `usr/lib/nyris/{nyris-app,nyris-daemon,
  nyris-pty-host,nyris,install.json}`, liens `usr/bin/{nyris,nyris-app}`, `.desktop` (`MimeType=x-scheme-handler/nyris;
  inode/directory;text/plain;`), icônes PNG 16 à 512 depuis `assets/brand/png/` ; `.deb` par `dpkg-deb --build` (fichier
  `control` écrit par le script) ; `.rpm` par `rpmbuild -bb` (fichier `.spec` écrit par le script) puis `rpmsign` si la
  sous-clé existe ; AppImage par `appimagetool` (épinglé par SHA) ; `linux-repos.sh` : dépôt `apt` (`apt-ftparchive`,
  `InRelease` signé) et `dnf` (`createrepo_c`, `repomd.xml.asc`) dans `site/repos/`, deux versions gardées par canal
  (Stable, RC) ; modèles clients `nyris.sources` (deb822, `Signed-By: /usr/share/keyrings/nyris-archive-keyring.gpg`) et
  `nyris.repo` (`gpgcheck=1`, `repo_gpgcheck=1`).
- [ ] **Step 1 : tests rouges** (`linux_check.sh`, sur `ubuntu-24.04` en CI) : `.deb` installable dans un conteneur
  (`dpkg -i` puis `nyris --version`) ; `desktop-file-validate` passe ; `rpm -qlp` liste `/usr/lib/nyris/nyris-daemon` ;
  l'AppImage s'extrait (`--appimage-extract`) et contient `install.json` avec `package_kind: appimage`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** écrire. **Step 4 :** → PASS en CI. **Step 5 :** commit « paquets Linux et
  dépôts signés ».

### Task 7 : flux `release.yml`, `nightly.yml`, `freshness.yml`, `package-check`

**Files :** Remove `.github/workflows/server-release.yml` (J11f, J11j : ses jobs `debian:bullseye`, musl et contrôle glibc passent dans `release.yml`, archives `nyris-server-*` gardées comme artefacts `kind: server` du manifeste ; réconciliation du 2026-12-28) ; Create `.github/workflows/{release.yml,nightly.yml,freshness.yml}`, `scripts/release/publish.sh` (Modify `sign-manifest.sh` de J11f), `crates/nyris-release/tests/workflows.rs` ; Modify `.github/workflows/ci.yml`.

**Interfaces :**
- Produces :
  - `release.yml` (sur `push: tags: ['v*']`) : jobs `build-macos`, `build-windows`, `build-linux` (matrice `x86_64` sur
    `ubuntu-24.04`, `aarch64` sur `ubuntu-24.04-arm`), artefacts non signés ; `sign` (environnement `release`) : macOS,
    Windows, `rpmsign` — chaque secret écrit dans un fichier `mktemp` 0600 supprimé par `trap` ; `manifest` (environnement
    `release`) : `nyris-release manifest`, `sign-manifest.sh` (`nyris-release signed-bytes | openssl dgst -sha256 -sign
    "$KEY_FILE"`), **puis `nyris-release verify`** ; `publish` (seul job avec `permissions: contents: write`) : publication
    GitHub (via `gh release create`), déplace `channel-<canal>` (étiquette déplacée, publication glissante qui porte
    `nyris-release.json`, `.sig`, `freshness.json`, `keys.json`), tap Homebrew (tâche 8), dépôts Linux (Pages) ;
    canal tiré de l'étiquette (`-rc.` → `rc`, sinon `stable`) ;
  - `nightly.yml` (`schedule` quotidien + `workflow_dispatch`, sur `main` seulement, sauté si aucun commit depuis la
    dernière Nightly) : environnement `nightly`, paquets `adhoc`/`none`, clé Nightly, `channel-nightly` ; ni tap ni
    dépôts Linux ;
  - `freshness.yml` (`schedule` hebdomadaire) : environnement `freshness`, signe `freshness.json` de chaque canal à partir
    du manifeste publié ;
  - `ci.yml` : job `package-check` (sur `pull_request` et `push`) : construit les paquets **non signés** des trois OS et
    lance les tests des tâches 4 à 6 ; aucun secret ;
  - toutes les actions tierces épinglées par SHA (commentaire avec la version).
  - `workflows.rs` (lit les YAML comme du texte, ligne par ligne, sans crate YAML) : `release_workflow_never_echoes_secrets`
    (aucune ligne `run:` d'une étape qui contient `secrets.` ne contient `echo`, `printf` ou `set -x` qui le vise ; aucun
    `ACTIONS_STEP_DEBUG`) ; `pr_jobs_have_no_secrets` (dans `ci.yml`, aucune occurrence de `secrets.` ; aucun flux sur
    `pull_request_target`) ; `actions_pinned_by_sha` (chaque `uses:` hors `./` finit par `@<40 hex>`) ;
    `manifest_job_verifies_before_publish` (dans `release.yml`, l'étape `nyris-release verify` précède `publish`, et
    `publish` `needs: manifest`) ; `only_publish_job_can_write` (`contents: write` n'apparaît que dans `publish`).
- [ ] **Step 1 : tests rouges** : les cinq de `workflows.rs`. **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-release
  --test workflows` → FAIL. **Step 3 :** écrire. **Step 4 :** → PASS ; `actionlint` s'il est installé (sinon noté).
  **Step 5 :** commit « flux de publication, Nightly, fraîcheur ».

### Task 8 : tap Homebrew et notices

**Files :** Create `packaging/homebrew/{nyris.rb.tmpl,nyris@rc.rb.tmpl}`, `scripts/release/update-tap.sh`, `about.toml`,
`about.hbs`, `scripts/release/notices.sh`, `crates/nyris-release/tests/notices.rs`.

**Interfaces :**
- Produces : modèles de cask (forme d'Orca créditée : `version`, `sha256`, `url` de la publication GitHub, `name`,
  `desc`, `homepage`, `auto_updates true`, `depends_on macos: ">= :<version minimale>"`, `app "Nyris.app"`, `binary
  "#{appdir}/Nyris.app/Contents/MacOS/nyris"`, `zap trash:` sur le dossier de données) ; `update-tap.sh` (clone le tap
  par le jeton à portée limitée de l'environnement `release`, écrit, `git commit`, `git push` ; jeton absent → sauté
  avec `::notice::`) ; `notices.sh` : `cargo about generate about.hbs` + notices écrites à la main
  (`packaging/notices/{orca,t3code,windows-terminal}.md`) → `THIRD_PARTY_NOTICES.md` ; `about.toml` : liste admise de la
  spec ; une licence hors liste → échec.
- [ ] **Step 1 : tests rouges** : `cask_templates_render` (rendu avec des valeurs d'exemple : `auto_updates true`,
  `binary` présent) ; `about_accepts_only_listed_licenses` (lecture de `about.toml`) ; `notices_include_handwritten`.
- [ ] **Step 2 :** → FAIL. **Step 3 :** écrire. **Step 4 :** → PASS. **Step 5 :** commit « tap Homebrew et notices ».

### Task 9 : génération des clés (hors ligne) et documentation de publication

**Files :** Create `scripts/release/gen-keys.sh`, `docs/release/README.md`, `docs/release/first-launch.md` ; Modify
`README.md`.

**Interfaces :**
- Produces : `gen-keys.sh <dossier hors du dépôt>` : refuse un dossier à l'intérieur d'un dépôt git (`git rev-parse` y
  réussit → code 1) ; génère les quatre clés P-256 (`openssl ecparam -name prime256v1 -genkey`) et la clé OpenPGP
  (maîtresse + sous-clé de signature, `gpg --batch`) ; écrit les **publiques** au format attendu par `keys.rs` (65 octets
  non compressés) dans `<dossier>/public/` à copier dans `packaging/keys/` ; ne lit ni n'écrit rien d'autre ;
  `docs/release/README.md` : environnements GitHub (`release` avec validation manuelle, `nightly`, `freshness`), liste
  des secrets par environnement (noms seulement), procédure de rotation, procédure de publication d'une RC ;
  `first-launch.md` : étapes du chemin B de la spec §5.3, mot pour mot ; `README.md` : section « Installer ».
- [ ] **Step 1 : test** : `gen_keys_refuses_repo_dir` (script lancé sur un dossier du dépôt → code 1, rien écrit).
- [ ] **Step 2–4 :** écrire, vérifier. **Step 5 :** commit « clés de publication : script hors ligne et documentation ».

### Task 10 : bout en bout et `features.md` (seule)

**Files :** Modify `docs/features.md`.

- [ ] **Step 1 :** une étiquette d'essai `v0.0.0-rc.0` poussée sur une **copie** du dépôt n'est pas permise ici : le bout
  en bout est `package-check` vert sur les trois OS plus `nyris-release manifest` et `verify` sur ses artefacts (clé de
  test), relancés par `crates/nyris-release/tests/e2e.rs` sur des artefacts factices.
- [ ] **Step 2 :** `docs/features.md` : l. 785 `[~]` (« J14b : paquets et flux ; signature Apple et Windows selon les
  comptes du propriétaire, spec §13 Q1–Q2 ») ; l. 821 `[~]` (tap ; `homebrew/cask` reste après v1) ; l. 780 note
  « livré par l'installateur (J14b) ; choix dans les réglages → J14j ».
- [ ] **Step 3 :** portes. **Step 4 :** commit « J14b : features.md ».

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Téléchargement, pose, santé, retour ; usage de `verify_manifest` | J14c |
| Hôtes de stockage réels de GitHub dans `net::hosts::Update` (relevés en tâche 7 sur une vraie publication RC) | J14c T1 |
| Choix du ConPTY livré dans les réglages ; `nyris-elevate.exe` | J14j (le binaire est ajouté à `nyris.nsi` par J14j) |
| `nyris` dans le `PATH` sous macOS et l'AppImage | J14h |
| Vraies clés publiques dans `packaging/keys/` | propriétaire (spec §13 Q4) |

## Self-review

- **Couverture** : §5.3 → 4, 5, 6, 9 (chemins A et B, clés, rotation, usages) ; §5.4 → 4, 5, 6, 7, 8 ; §5.5 format et
  vérification → 2, 3 ; `InstallInfo` → 1 ; §8 clés hors dépôt → 7, 9 ; §13 Q1–Q6 → étapes sautées et dites (4, 5, 7,
  8). Hors J14b : pose (J14c), page Mises à jour (J14c), `PATH` macOS (J14h).
- **Types** : `Manifest`, `Signing`, `Channel`, `Version`, `Trust`, `Seen` (T2) repris par J14c ; `install.json` (T1)
  écrit par T4–T6 ; `<artefact>.signing` (T4–T6) lu par T3.
- **Review Focus** : cinq lignes, cinq tests nommés.
- **Proportion** : scripts et flux décrits par leurs étapes et leurs contrôles ; aucun corps.
