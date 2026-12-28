# J12e — Données du navigateur réel : import, DPAPI, coffre de mots de passe, extensions, clés d'accès : plan d'implémentation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** J12 compte quinze plans, dans l'ordre de R55 : **J12a → (J12b ∥ J12c) → (J12d ∥ J12e) → (J12f ∥
J12i) → (J12g ∥ J12h) → J12j → (J12k ∥ J12l) → J12m → (J12n ∥ J12o)**, 158 tâches (spec §7, après R58). **J12e** (ce
plan, **13 tâches**, capacité `browser.data.v1`) est un **plan neuf** (R2, R56 : aucun ancêtre dans les plans du
2026-12-24, dont les lignes partaient en J14). Il part de `main` **après la fusion de J12b et de J12c**, en parallèle
de **J12d** (un agent lourd chacun).

Dépendances (§7 : J12b, J12c ; §3 : tout J12 suppose fusionnés J6a, J7a, J7d, J8a à J8e, J9a à J9d, J10). **À la date
de ce plan (2026-12-28), aucun d'eux n'est fusionné** : `main` est à `788e0d1` (J0 à J5) ; J6a est poussé sur
`origin/j6a` ; J7 à J11 n'existent qu'en plans du 2026-12-24 ; J12a, J12b, J12c sont en cours d'écriture
(`2026-12-28-j12a-moteur-profils.md` lu à la rédaction ; `2026-12-28-j12b-onglet-navigateur.md`). Ce plan reprend
leurs noms : de J12a `Engines::get`, `Tabs::{ensure_live, note_human_gesture, note_agent_action}`, `TabSession`,
`Grants::revoke_profile`, `Actor`, `ConsentCards`, `browser_tabs.agent_acted_ms`, `browser_profiles.vault_id`,
`browser_imports`, `browser_history`, `Db::extra_*`, `spawn::isolated`, `private::{dir, open}` ; de J12b
`require_desktop`, `Views::emit`, `BrowserPageEvent`, `BrowserEditableFocus { form_username_node,
form_password_node, password_like }`, op `detach`, `SetupSource`, `register`, volet `settings_window/browser.rs` ; de
J12c les verbes `network`, `capture`, `intercept`, `cookie`, `extension list`, `browser/agent/mask.rs`
(`mask_body`, `is_secret_field`, R32 côté agent) et l'envoi par la CLI de `cookie import|refresh|sources` à
`BrowserData` (écart 6 de J12c) ; de J8a
`peer::effective_kind`, `exit_for` ; de J9a `FileRef`, `FileWritten`, `files::guard::write_allowed`. **La tâche 1
relève leurs noms réels** (Step 0) et corrige ce plan avant tout le reste si l'un a changé.

**Portées (réconciliation du 2026-12-28, spec §11.1).** Chaque tâche de ce plan qui ajoute une requête ajoute au même
commit son bras dans `crates/nyris-daemon/src/link/scope.rs` (J11a2, bloc `// J12E`) : lecture → `Read`, carte ou geste
humain → `HumanGesture`, reste → `LocalOnly` (J12m ouvre ensuite `Control` et `ControlHuman`) ; test : la ligne de
`scope_rule_exhaustive` (J11a2). Pas d'option `(nyris.scope)`.

**Goal :** par un geste humain seulement (R29), l'humain importe dans un profil de Nyris `ask` ou `deny` (R2) les
cookies, l'historique, la liste des extensions et les mots de passe de Chrome, Edge, Vivaldi, Brave ou Chromium, sur
les trois OS (DPAPI sous Windows) ; un gestionnaire de mots de passe intégré propose d'enregistrer, remplit à la
demande de l'humain, importe (Chromium, CSV), exporte, montre et copie après réauthentification ; le mot de passe ne
passe jamais par un agent, un journal, la base ni une trame d'événement ; les extensions du Web Store et les clés
d'accès USB vivent dans la fenêtre détachée du profil (spec §7, « Livré par plan »).

**Architecture :**
- **Protocole** : section `// J12e (browser.data.v1)` de `proto/nyris/v1/browser.proto` ; `Request` 338
  `browser_data`, `Response` 163 `browser_data_result` ; variantes `BrowserData.op` 1–29 (import), 30–59 (coffre),
  `BrowserPageEvent.kind` 40–49, `BrowserChanged.kind` 50–59 ; `CAP_BROWSER_DATA = "browser.data.v1"` ; `Debug` écrit à
  la main de `BrowserData` et `BrowserDataResult` (chemins `skip_debug` posés par J12a).
- **Démon** (`crates/nyris-daemon/src/`) :
  - `browser/import/` (neuf) : `mod.rs` (déroulé : sonder, revoir, importer), `sources.rs` (navigateurs, racines,
    profils de `Local State`), `snapshot.rs` (copie des bases), `crypt.rs` (déchiffrement Chromium, pur), `keys.rs`
    (clé du navigateur source : trousseau, Secret Service, KWallet, DPAPI), `cookies.rs`, `history.rs`,
    `extensions.rs`, `logins.rs` (`Login Data`) ;
  - `secrets/` (neuf, `daemon::secrets`, repris par J14 selon R6) : `mod.rs`, `seal.rs` (AES-256-GCM, données
    associées), `vault.rs` (`daemon::secrets::vault` : fichier, index, entrées, plusieurs coffres), `keystore.rs` (clé
    maîtresse rangée par `vault::Vault` de J10e, nom `browser/<vault_id>` : réconciliation du 2026-12-28) ;
  - `browser/passwords/` (neuf) : `mod.rs` (bras `vault_*`), `detect.rs` (scripts du monde isolé et liaisons),
    `offers.rs` (offres en mémoire, 60 s), `fill.rs` (remplissage), `csv.rs` (CSV au format de Chrome),
    `webauthn.rs` (§5.11) ; le masquage des corps (R32) est celui de J12c (`browser/agent/mask.rs`), que J12e
    reprend sans le refaire ;
  - `browser/webstore.rs` (neuf) : extensions proposées au Web Store, menu des extensions, bandeau R34 ;
  - touchés : `server.rs` (bras 338, `mutates`), `browser/{mod.rs,tabs.rs}` (scripts posés à la création d'un
    onglet), `db/browser.rs`.
- **App** (`crates/nyris-app/src/`) : `reauth.rs` (neuf : `LAContext` sous macOS, Windows Hello, rien sous Linux),
  `settings_window/{browser_import.rs,passwords.rs}` (neufs : revue d'import, page « Mots de passe »),
  `browser/{passwords.rs,extensions.rs}` (neufs : proposition, liste de remplissage, bandeau de clé d'accès, menu des
  extensions) ; touchés : `browser/leaf.rs`, `browser/bar.rs`, `settings_window/mod.rs`, `setup_guide.rs`,
  `commands.rs`, `Cargo.toml`.
- **CLI** : `crates/nyris-cli/src/output.rs` (`exit_for` : `import_human_only` → 3) ; `crates/nyris-cli/src/browser.rs`
  seulement si J12c n'a pas posé l'envoi de `cookie import|refresh|sources` à `BrowserData` (relevé au Step 0).

**Tech Stack :** Rust 1.100.1, tokio 1.54, prost 0.14.6, rusqlite 0.44 (lecture seule des copies), `serde_json` 1,
gpui `=0.3.0`, gpui-kit 1.0.0. **Crates du §3 de la spec**, et rien d'autre :
- déjà au `Cargo.lock`, pris en dépendance directe **à la même version** : `aes = "0.9.4"`, `cbc = "0.2.1"`, `pbkdf2 =
  "0.13.0"`, `hmac = "0.13.0"`, `sha2` (déjà direct), `zeroize = "1.9.2"` (Apache-2.0 OR MIT, nommé au §5.9),
  `getrandom` (déjà direct, clé maîtresse), `base64 = "0.22.1"`, `security-framework = "3.7.0"` (démon, macOS), `oo7 =
  "0.7.3"` (démon, Linux, **API D-Bus seulement**, `default-features = false`, features `tokio` et la cryptographie Rust
  du crate, jamais son coffre en fichier), `zbus` à la version que tire `oo7` (démon, Linux, KWallet), `windows =
  "0.62.2"` (démon : `Win32_Foundation`, `Win32_Security_Cryptography` ; app : `Foundation`, `Security_Credentials_UI`,
  `Win32_Foundation`), `raw-window-handle = "0.6.2"` (app, `HWND` de la fenêtre) ;
- **neufs** (seuls absents du lock, nommés par le §3) : `aes-gcm` (Apache-2.0 OR MIT ; coffre et cookies `v10` de
  Windows), `sha1` (Apache-2.0 OR MIT ; PBKDF2-HMAC-SHA1), `objc2-local-authentication` (Zlib OR Apache-2.0 OR MIT ;
  app, macOS, Touch ID). Versions arrêtées par la tâche qui les prend (le registre n'est pas joignable à la rédaction) :
  la série d'`aes-gcm` qui s'appuie sur `aes` 0.9 et `cipher` 0.5 déjà au lock (sans doublon de `aes` dans `cargo tree
  -d`), la série de `sha1` qui partage `digest` 0.11 avec `sha2` 0.11.3, `objc2-local-authentication` dans la famille
  `objc2-*` 0.3.2 du lock ; licences contrôlées par la commande de J12a.
Aucun crate CSV (aucun au lock, aucun au §3) : le lecteur CSV est écrit à la main. Aucun client HTTP.

**Spec :** `docs/superpowers/specs/2026-12-28-j12-navigateur-emulateur-computer-use-design.md` (version `cc4b3d8`).
Sections utilisées : §1 (« Un navigateur qui ne livre rien de l'humain aux agents ») ; §2 objectif 5,
anti-objectifs (profil réel jamais piloté, mot de passe jamais rendu à un agent ni écrit en clair) ; §3 (numéros,
crates, secrets, `skip_debug`, licences, machine) ; §4 « Données du navigateur réel » et « Coffre des mots de passe »
(R2, R6) ; §5.3 (profils `ask`/`deny`, ce qu'ils veulent dire, aucun mot de passe enregistré par Chrome, R18) ;
**§5.9, §5.10, §5.11 en entier** ; §5.7 (`cookie import|refresh|sources` refusés à un agent) ; §5.21 (ligne du magasin
de secrets) ; §5.24 (import, voir, copier, exporter : humain seulement, sans carte) ; §5.25 (`import_human_only`,
`import_source_locked`, `vault_unavailable`) ; §5.26 (`browser_imports`, `browser_profiles.vault_id`) ; §5.27
(`BrowserData`, trames qui portent un mot de passe) ; §5.28 (palette) ; §5.30 (proposition de mot de passe au
clavier) ; **§5.31** ; §6 (vecteurs `v10`, `v11`, `DPAPI`, `v20` ; coffre ; CSV ; `import_human_only`,
`import_never_targets_allow`, `vault_no_agent_path`, `vault_never_logged`, `password_fill_revokes_agent_grants`,
`password_never_in_network_body`, `no_secret_in_logs`, `headless_extensions_load`) ; §7 ; §8 (report Firefox, Safari
→ J14) ; vérification manuelle (invite du trousseau, Touch ID). Rulings : **R2, R6, R17, R18, R29, R31, R32, R34**,
R23 (fenêtre détachée), R26, R40, R55, R56, R58.

**Sources (MIT) :** Orca, « Copyright (c) 2026 Lovecast Inc. », commit `aa011193`, clone en lecture à
`/tmp/claude-0/-home-user-nyris/a3ca6a01-e9ac-5074-9852-d2480c117466/scratchpad/orca` :
- `src/main/browser/cookies/sources/` : `browser-cookie-source-profiles.ts` (navigateurs, racines par OS, services
  « … Safe Storage », comptes, attributs `application` de libsecret, entrées KWallet, garde des noms de dossier de
  profil), `browser-cookie-key.ts` (PBKDF2 : 1 003 tours sous macOS, 1 tour sous Linux, sel `saltysalt`, 16 octets ;
  clé `peanuts` ; clé du mot de passe vide vérifiée par l'empreinte de l'hôte), `browser-cookie-decryption.ts`
  (préfixes `v10`/`v11`/`v12`/`v20`, IV de 16 espaces, AES-256-GCM « nonce 12, texte, étiquette 16 », empreinte
  SHA-256 de `host_key` depuis `meta.version` 24, décodage UTF-8 strict), `chromium-cookie-time.ts` (1601),
  `linux-browser-secret-lookup.ts`, `linux-browser-secrets.ts`, `linux-browser-kwallet.ts` (`kwalletd6`, `kwalletd5`) ;
- `src/main/browser/cookies/chromium/` : `chromium-cookie-path.ts` (`Network/Cookies`, puis `Cookies`),
  `chromium-cookie-snapshot.ts` (copie avec son WAL, état du fichier stable), `scan-source-rows.ts` (`samesite`,
  `priority`, lignes expirées sautées) ;
- `src/main/browser/import/` : `browser-history-import.ts`, `browser-extensions-discovery.ts` (`Preferences` et `Secure
  Preferences` ≤ 32 Mio, `messages.json` ≤ 2 Mio, nom ≤ 128 caractères, `__MSG_…__`, emplacements 4, 5, 8, 10 écartés,
  hôte de mise à jour du Web Store), `import-browser-data.ts` ;
- `src/main/windows-dpapi/` : `chromium-local-state-key.ts` (`os_crypt.encrypted_key`, base64, préfixe `DPAPI`),
  `current-user-unprotect.ts` (`CryptUnprotectData` de l'utilisateur courant, sans entropie) ;
- `src/main/browser-passwords/` : `browser-password-vault-file.ts` (index scellé, un scellé par mot de passe et par
  note), `browser-password-reauth.ts` (5 min ; Touch ID ne libère aucune clé), `browser-password-csv-import.ts`
  (RFC 4180, 1 Mio, 3 000 lignes, URL ≤ 2 048, champ ≤ 1 000), `browser-password-chromium-import.ts` (`Login Data`,
  `Login Data For Account`, `blacklisted_by_user`, schéma HTML 0, blob vide fédéré, `v20` compté),
  `browser-password-import-merge.ts`, `browser-password-origin.ts`, `browser-password-login-tracker.ts`,
  `browser-password-save-decision.ts` ;
- `src/renderer/src/components/browser-pane/{import,passwords}/` (revue d'import, liste de remplissage, bouton
  d'enregistrement).
Valeurs et formes seulement ; chaque fichier qui en reprend une le dit dans son en-tête ; notices en tâche 13. Aucun
code GPL lu ; **rien lu d'un profil de navigateur réel, d'un trousseau, d'un identifiant ni d'une donnée d'Orca** ;
tous les vecteurs de test sont factices (`factice-…`), calculés par les primitives standard.

**Écarts du plan avec la spec** (justifiés ; à reprendre par le coordinateur dans la spec s'il les accepte) :
1. **Chemin du coffre** : le §5.10 dit d'abord `<NYRIS_HOME>/secrets/browser-passwords.vault`, puis « un fichier par
   coffre, `<NYRIS_HOME>/secrets/vaults/<vault_id>.vault` ». Le plan prend la seconde forme (plusieurs coffres) ; le
   coffre « Commun » a l'identifiant `common`.
2. **Données associées** : la spec écrit `vault_id ‖ entry_id ‖ "password" | "note" | "index"`. Le plan fixe un
   encodage sans ambiguïté : `b"nyris-vault-v1" 0x00 vault_id 0x00 entry_id 0x00 kind` (identifiants sans `0x00`,
   vérifiés ; `entry_id` vide pour l'index).
3. **Remarque sur Orca** : la spec dit l'échange de scellés « défaut présent chez Orca ». Le code d'Orca
   (`sealBrowserVaultValue`, `unsealVaultValue`) scelle `[kind, id, origin, valeur]` et vérifie les trois à
   l'ouverture : l'échange y est déjà détecté. Le choix du plan (données associées) est équivalent et ne change rien ;
   la phrase de la spec est à corriger.
4. **Magasin Linux** : le §5.10 dit « (`zbus`, collection par défaut) » puis « un élément Secret Service par `oo7` ».
   Le plan prend `oo7` par son API D-Bus (qui repose sur `zbus`), collection par défaut, **jamais** le coffre en fichier
   d'`oo7` (sinon une clé finirait dans un fichier).
5. **Clés d'accès** : le §5.11 dit que « le script du monde isolé de §5.10 enveloppe `navigator.credentials.create` et
   `get` ». Un monde isolé a ses propres objets JavaScript : y envelopper `navigator.credentials` ne voit pas les appels
   de la page. Le plan pose une enveloppe **dans le monde principal** (script fixe, `Page.addScriptToEvaluateOnNewDocument`
   sans `worldName`) qui appelle une liaison de ce monde ; la page peut appeler cette liaison elle-même : seul effet,
   le bandeau « Cette page demande une clé — Ouvrir dans une fenêtre Chrome », n'acceptant que `{ "op": "create" |
   "get" }`, une fois par 5 s. La détection des mots de passe reste dans le monde isolé (le DOM et ses événements y
   sont visibles).
6. **Copie des bases** : le §5.9 dit « copiée (avec son `-journal`) ». Les bases de Chromium récentes sont en WAL (Orca
   copie le WAL : « an open browser may hold recent logins only in the WAL ») : le plan copie `-journal` **et** `-wal`
   s'ils existent, contrôle que la taille et la date de la base n'ont pas bougé pendant la copie (5 essais).
7. **Opérations ajoutées à `BrowserData`** (message créé par J12e, plages du §7) : `import_cancel`,
   `import_extensions_open`, `vault_edit` (nommée au §5.27 parmi les trames, absente de la liste du `oneof`),
   `vault_offer_later` (« Plus tard »), `vault_manage` (créer, renommer, supprimer un coffre, l'associer à un profil,
   changer la clé), `vault_status` (ligne de la Mise en place).
8. **Réauthentification manquante** : aucun code neuf au §5.25 ; `vault_reveal`, `vault_copy`, `vault_export_csv`,
   `vault_manage.rotate_key` sans `reauth_at_ms` valable rendent `confirmation_required` (J8a) avec le message
   « reauthentication required ». Remplissage qui exige un rechargement : variante `fill { needs_reload: true }` de la
   réponse, pas une erreur.
9. **Partage de R32 avec J12c** : la spec range « les corps de requête […] rendus `••••` par `network`, `capture` et
   `intercept` » dans le gestionnaire (§5.10) ; J12c les pose déjà avec ses verbes (`mask_body`, test
   `password_never_in_network_body`). J12e ne refait pas ce masquage : il vérifie qu'il tient quand ses propres scripts
   tournent dans la page (`masking_holds_with_manager`) et garde pour lui les autres parts de R32 (gestionnaire hors
   `allow`, accords qui tombent, rechargement).
10. **Linux, clé du mot de passe vide** : Chromium chiffre avec la clé du mot de passe vide quand son trousseau rend un
    mot de passe vide ; le plan l'essaie (forme d'Orca) **seulement** quand l'empreinte de l'hôte la confirme (base
    `meta.version` ≥ 24). `v12` (portail XDG) est compté « non importable », comme le dit le §5.9.
11. **Windows Hello** : `IUserConsentVerifierInterop` est une interface d'interop du crate `windows` dont la feature
    (attendue `Win32_System_WinRT`) n'est pas dans la liste du §3 ; la tâche 12 la relève ; si elle est requise, ajout
    par amendement du §3 (question au coordinateur).
12. **Valeurs du plan** que la spec ne fixe pas : revue d'import valable 10 min ; 200 000 cookies au plus par import ;
    un seul import à la fois ; CSV au seul format de Chrome (`name,url,username,password,note`, en-tête sans casse,
    colonnes dans tout ordre ; bornes d'Orca : 1 Mio, 3 000 lignes, URL ≤ 2 048, champ ≤ 1 000) ; au plus 64 coffres ;
    5 000 entrées par coffre ; note ≤ 4 Kio.
13. **`browser_tabs.agent_acted_ms`** (§5.26, posé par J12a) sert « un agent a agi sur l'onglet depuis la dernière
    navigation humaine » ; l'instant de la dernière navigation humaine est gardé en mémoire par `Tabs` (J12a), relevé
    au Step 0.

## Numéros de J12e

Ligne de J12e dans la table du §7, recopiée telle quelle (colonnes de J12e de la table des numéros et des variantes
imbriquées) :

| Plan | Sujet | Tâches | Dépend de | Capacité |
|---|---|---|---|---|
| J12e | Import, DPAPI, coffre de mots de passe, extensions, clés d'accès | 13 | J12b, J12c | `browser.data.v1` |

| Ressource | J12e |
|---|---|
| `Request` | 338 |
| `Response` | 163 |
| `Event` | — |
| `AppCommand` | — |
| `ProjectSettings` / `Set` | — |
| `Status` | — |
| `Error` | — |
| Migration | — |

| `oneof` ou énumération | Plage de J12e |
|---|---|
| `BrowserChanged.kind` | 50–59 |
| `BrowserPageEvent.kind` | 40–49 |
| `BrowserPage.op` | 50–59 |
| `BrowserData.op` | 1–29 (import), 30–59 (coffre) |

Noms : `Request` 338 `browser_data` ; `Response` 163 `browser_data_result`.

**Règles de la table** (spec §7) : une case vide n'ajoute rien ; un plan qui manque de place s'arrête et le signale,
sans déborder ; si un plan amont a pris un numéro à sa fusion, la tâche 1 du plan qui le découvre renumérote dans son
bloc et met à jour la table avant tout le reste, dans la spec et dans son plan. Chaque plan écrit dans sa section
commentée de `browser.proto`. `BrowserPage.op` 50–59 : **aucune variante** (le coffre passe par `BrowserData`), plage
gardée. **Aucune `ConsentKind`** : R29 interdit toute carte d'import ; le coffre n'a aucun chemin d'agent.

**Codes d'erreur de J12e** (§5.25, sortie 1 sauf mention ; ajoutés à `exit_for` de J8a) : `import_human_only` (3),
`import_source_locked`, `vault_unavailable`. Réutilisés : `confirmation_required` (3, J8a), `invalid_argument`,
`not_found`, `browser_url_refused` (J12a).

## Lignes de docs/features.md

| Ligne | Ce qui la sert | Tâche qui la coche |
|---|---|---|
| 709 profils, import des cookies (Chrome, Edge, Vivaldi), identité, clés USB | T2–T5, T7 (import des cookies) ; T10 (clés d'accès : bandeau, fenêtre détachée de J12b) ; J12a (profils, identité) | T13 `[x]` « import des cookies de Chrome, Edge, Vivaldi, Brave, Chromium par geste humain vers un profil `ask` ou `deny` ; `v20` non importés (R31) ; clés d'accès et clés USB dans la fenêtre détachée (J12e) » |
| 710 import de l'historique et des extensions | T6, T7 | T13 `[x]` « historique (100 000 entrées) et liste des extensions ; aucun code d'extension copié, installation par le Web Store (J12e) » |
| 711 gestionnaire de mots de passe (propositions, coffres, import Chromium et CSV) | T8–T12 ; J12a (Chrome n'enregistre rien) | T13 `[x]` « coffre chiffré par Nyris, clé dans le magasin du système ; proposition, remplissage, import Chromium et CSV, export ; aucun chemin d'agent (J12e) » |
| 712 DPAPI pour l'import des cookies Chromium | T4 | T13 `[x]` « `CryptUnprotectData` de la clé de `Local State`, AES-256-GCM (J12e) » |
| 713 extensions du Web Store, panneau latéral | T6 (proposition, R34, menu des extensions) ; J12b (fenêtre détachée) | T13 `[x]` |
| 730 aides Windows (DPAPI) | T4, T9 (DPAPI) | T13 complète la note « DPAPI : J12e » ; reste `[~]` (part J14) |
| 491 commandes cachées (`cookie import|refresh|sources`) | T1 (refus humain seulement, sortie 3) | T13 `[x]` si J12c a posé le reste, sinon complète la note « `cookie import|refresh|sources` : geste humain dans l'app (J12e) » |
| 723 guide de mise en place | T9 (ligne du magasin du coffre) | aucune coche (J12l T14 `[x]`) |

**Ligne de report** (§8, [J12e]) écrite par la tâche 13 dans `docs/features.md`, section **J14**, sous le titre
`### Reporté de J12 (spec J12 §8)` créé par J12a :
- `- [ ] Import des cookies, de l'historique et des mots de passe de Firefox et de Safari (formats et clés propres ; reporté de J12e)`.

## Carte du parallélisme

Ordre : **1 → (voie I : 2 → 3 → 4 → 5 → 6 → 7 ∥ voie V : 8 → 9 → 10 → 11 → 12) → 13.**

| Phase | Voie | Tâches | Fichiers touchés |
|---|---|---|---|
| 1 | seule | 1 | `proto/nyris/v1/{browser.proto,daemon.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`, `crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/{browser.rs,output.rs}` |
| 2 | **I** (import) | 2–7 | `crates/nyris-daemon/{Cargo.toml,src/browser/import/*,src/browser/webstore.rs,src/db/browser.rs,tests/browser_import.rs}`, `crates/nyris-app/src/{settings_window/browser_import.rs,browser/extensions.rs}` |
| 2 | **V** (coffre) | 8–12 | `crates/nyris-daemon/{src/secrets/*,src/browser/passwords/*,src/browser/tabs.rs,tests/browser_vault.rs}`, `crates/nyris-app/{Cargo.toml,src/reauth.rs,src/settings_window/passwords.rs,src/browser/passwords.rs,src/setup_guide.rs}` |
| 3 | seule | 13 | `crates/nyris-daemon/tests/{browser_data_e2e.rs,browser_live.rs}`, `THIRD_PARTY_NOTICES.md`, `docs/features.md` |

- Deux voies, **deux agents lourds au plus**, et seulement si J12d ne compile pas en même temps sur la machine (sinon
  J12e passe en série : 1 à 13 dans l'ordre). Fichiers partagés par les deux voies : `crates/nyris-daemon/Cargo.toml`
  (I ajoute `aes`, `cbc`, `pbkdf2`, `hmac`, `sha1`, `aes-gcm`, `zeroize`, `security-framework`, `oo7`, `zbus`,
  `windows` en tâches 3–4 ; V les **reprend** sans les redéclarer : si V arrive avant, il les ajoute et I les garde),
  `crates/nyris-daemon/src/server.rs` (I : ops 1–29 ; V : ops 30–59 — un seul bras 338 qui délègue à
  `import::dispatch` ou `passwords::dispatch` selon la plage, écrit en tâche 1), `logins.rs` (I l'écrit en tâche 7 ;
  V l'appelle en tâche 12 : V attend la fusion de la tâche 7 avant la tâche 12). `crypt.rs` et `keys.rs` (voie I,
  tâches 3–4) sont repris par la tâche 7 (mots de passe de Chromium) : la voie V n'en a pas besoin avant la tâche 12.
- **Plan parallèle J12d** : fichiers communs `proto/nyris/v1/{browser,daemon}.proto` (sections, bras et plages
  disjoints), `crates/nyris-protocol/{src/lib.rs,build.rs}`, `crates/nyris-runtime/src/client.rs`,
  `crates/nyris-daemon/src/{server.rs,browser/mod.rs,db/browser.rs}`, `crates/nyris-app/src/{browser/leaf.rs,
  browser/bar.rs,commands.rs,keymap/defaults.rs}`, `crates/nyris-cli/src/browser.rs`, `THIRD_PARTY_NOTICES.md`,
  `docs/features.md`. Règle (§7, J6) : le second fusionné garde les lignes des deux ; `leaf.rs` et `bar.rs` ne sont
  touchés que par **un appel** au module du plan.

**Fichiers que J12e crée :**
- démon : `crates/nyris-daemon/src/browser/import/{mod.rs,sources.rs,snapshot.rs,crypt.rs,keys.rs,cookies.rs,
  history.rs,extensions.rs,logins.rs}`, `crates/nyris-daemon/src/secrets/{mod.rs,seal.rs,vault.rs,keystore.rs}`,
  `crates/nyris-daemon/src/browser/passwords/{mod.rs,detect.rs,offers.rs,fill.rs,csv.rs,webauthn.rs}`,
  `crates/nyris-daemon/src/browser/webstore.rs`, `crates/nyris-daemon/tests/{browser_import.rs,browser_vault.rs,
  browser_data_e2e.rs}`, `crates/nyris-daemon/tests/support/chromium_fixture.rs` (fabrique de profils Chromium
  factices) ;
- app : `crates/nyris-app/src/{reauth.rs,settings_window/browser_import.rs,settings_window/passwords.rs,
  browser/passwords.rs,browser/extensions.rs}`.

## Global Constraints

Toutes celles de `2026-12-28-j12a-moteur-profils.md` et de `2026-12-28-j12b-onglet-navigateur.md` valent. S'y ajoutent,
mot pour mot entre guillemets pour ce qui touche J12e :

**Geste humain, cibles, agents**
- R29 : « aucune requête d'import n'est acceptée d'une connexion dont le genre effectif (J8a) n'est pas `Desktop` ; la
  CLI d'un agent sort avec 3 `import_human_only` et ne montre pas de carte ». Toutes les opérations de `BrowserData`
  exigent `Desktop` (`peer::effective_kind`) : import → `import_human_only` ; coffre → `confirmation_required`.
- R2 : « l'import (cookies, historique, extensions, mots de passe), DPAPI et le gestionnaire de mots de passe sont en
  J12 (plan J12e), derrière un geste humain, vers un profil `ask` ou `deny` ; jamais vers un profil `allow` ». « **Cible**
  : un profil de Nyris choisi dans la revue, `ask` ou `deny` ; un profil `allow` n'est pas proposé ; « Nouveau profil
  « <navigateur> — <profil> » » par défaut (naît `ask`, R17). »
- « **Agents** : aucune commande `nyris browser` ni `nyris` n'atteint le coffre ; `password` n'est pas un verbe de la
  CLI ». « `cookie import|refresh|sources` : **refusés à un agent**, sortie 3 `import_human_only` ».
- « jamais le profil réel de son navigateur n'est ouvert ni piloté » ; « l'import lit une **copie** des fichiers du
  profil réel, par geste humain (R29) […] ; jamais d'écriture dans le profil réel ; aucune extension copiée ».
- R31 : « pas de contournement de l'app-bound (service élevé, injection dans Chrome) » ; « valeurs `v20` […] : **non
  déchiffrées** ; la revue les compte (« 312 cookies protégés par Chrome — non importables ») ».
- R32 : « le gestionnaire ne marche que dans les profils `ask` et `deny` ; dans un profil `allow`, ni proposition
  d'enregistrement ni remplissage (le bandeau R18 explique) ; quand un mot de passe est rempli dans un profil `ask`, et
  dès le premier focus humain d'un champ mot de passe d'un tel profil, les accords d'agents en cours sur ce profil
  tombent et la prochaine carte dit « Un mot de passe a été saisi dans ce profil » ; si un agent a agi sur l'onglet
  depuis la dernière navigation humaine, le remplissage demande d'abord « Recharger la page — un agent y a exécuté du
  code » ; les corps de requête d'un document qui a un champ mot de passe, et tout corps
  `application/x-www-form-urlencoded` ou `multipart` qui porte un nom de champ de mot de passe, sont rendus `••••` par
  `network`, `capture` et `intercept`, même sur un profil `allow` ».
- R34 : « ouvrir le Web Store dans un profil `allow` montre « Les agents pilotent ce profil : une extension installée
  ici leur est visible » ; aucune installation par un agent ; `extension list|reload` seulement ».
- « Ce que `ask` et `deny` veulent dire, honnêtement » (§5.3) : la revue d'import le dit (« Un processus de votre
  session peut lire le dossier d'un profil : l'accord borne ce que Nyris fait pour un agent ») avec le texte en clair
  du §5.9 : « Ces cookies vous connectent à ces sites. Un agent n'y aura accès qu'avec votre accord, une fois par
  session. »

**Secrets** (architecture §7, spec §3, §5.31)
- « aucun mot de passe, cookie, en-tête d'autorisation, valeur saisie ni clé dans un journal (`tracing`), la base, une
  trame d'événement, un rapport de plantage ou le dépôt ; les tests utilisent des valeurs factices nommées
  `factice-…` ». « Les octets déchiffrés ne vivent qu'en mémoire (`zeroize` à la sortie de portée […]) ; aucun journal
  ne porte de nom ni de valeur de cookie, seulement des comptes. » « **Journal d'import** : `browser_imports` (source,
  cible, comptes, date ; jamais de nom de site ni de valeur). »
- « **Trames qui portent un mot de passe** : réponses de `vault_reveal` et `vault_copy` […], requêtes de
  `vault_save { manual }` et `vault_edit` ; toutes `Desktop` seulement, masquées en `Debug`, jamais journalisées ;
  `vault_save { offer_id }` et `vault_fill` n'en portent pas. » « `BrowserPageEvent.password_offer { offer_id, origin,
  username }`, **sans le mot de passe** ». « Le mot de passe va du coffre au moteur sans passer par l'app. »
- R6 : « clé maîtresse dans le magasin du système, coffre chiffré par Nyris, un scellé par entrée » ; « Pas de magasin
  (Linux sans Secret Service) : le coffre est désactivé avec une ligne du guide ; **jamais de clé dans un fichier en
  clair**. » « écriture atomique (temporaire, `fsync`, `rename`) ».
- Réauthentification « **faite dans l'app** (le démon n'a pas de fenêtre) » ; « valable 5 min » ; « Le démon n'exige
  que le genre effectif `Desktop` et un `reauth_at_ms` de moins de 5 min déclaré par l'app. Limite écrite : la
  frontière est la connexion `Desktop` ; la réauthentification est un garde d'interface (comme chez Orca). » « Le mot
  de passe copié part dans le presse-papiers 30 s, puis est effacé s'il n'a pas changé. »
- Tests `no_secret_in_logs` (abonné `tracing` de test sur tout le scénario), `vault_never_logged`,
  `debug_never_prints_values` (chaque message porteur de valeur).

**Atelier** (R40) : revue d'import, page « Mots de passe », barre de proposition et liste de remplissage aux jetons de
`nyris-ui/src/tokens.rs`, Lucide (`key-round`, `download`, `eye`, `copy`), rangées de 22 px avant zoom, toutes les
tailles par `zoom::scaled`, textes en français ; l'ambre seulement au focus et à l'import en cours (« setup en
cours ») ; proposition et liste « clavier d'abord, libellés, focus visible » (§5.30) ; la proposition **ne prend pas le
focus** (règle R13 étendue : une frappe destinée à la page ne doit pas enregistrer un mot de passe).

**Dépendances et licences** : seulement les crates du Tech Stack ; `nice -n 10 cargo tree -p nyris-daemon -e normal
--prefix none --format '{p} {l}' | sort -u` et de même pour `nyris-app` : MIT, Apache-2.0, BSD, ISC, Zlib, Unicode ou
une alternative `OR` qui en contient une ; pas de GPL ; aucune LGPL ; `oo7` sans sa cryptographie OpenSSL.

**Machine et tests** : règles de J12a ; **aucune lecture d'un profil de navigateur réel, d'un trousseau réel ni d'un
Secret Service réel en test** : profils Chromium factices créés sous un `HOME` temporaire par
`tests/support/chromium_fixture.rs`, magasins de clés derrière des traits injectés (`SourceKeys`, `MasterKeyStore`) avec
des doubles en mémoire ; tests des vrais magasins seulement en CI de leur OS, sous la feature `live-engines`, dans un
trousseau de test (macOS : trousseau créé par le test dans `$TMPDIR`, jamais celui de l'utilisateur ; Linux : Secret
Service de test lancé par la CI ; Windows : DPAPI de l'utilisateur de CI) ; aucune commande réseau ; portes : build,
test, clippy `-D warnings`, `cargo fmt --all --check`, porte Windows du démon (faux compilateur C de J12a). Aucun code
GPL lu.

## Review Focus

1. **Un agent qui importe ou lit le coffre** : CLI d'agent `nyris browser cookie import`, connexion `Cli` qui envoie
   `BrowserData { import_run }`, `{ vault_reveal }` avec un `reauth_at_ms` frais, `{ vault_fill }`, une page qui affiche
   « Cliquez Importer » : sortie 3 `import_human_only` sans carte, `confirmation_required` pour le coffre, rien lu. →
   tâche 1 (`import_human_only`, `vault_no_agent_path`, `cli_cookie_import_exit_3`).
2. **Un import vers un profil que les agents pilotent** : cible `agents` (allow), profil `ask` passé `allow` entre la
   revue et l'import, profil créé par un agent : refusé, rien écrit. → tâche 7 (`import_never_targets_allow`,
   `target_flipped_to_allow_refused`).
3. **Un mot de passe qui fuit** : proposition dont l'événement porterait le mot de passe ; mot de passe d'un
   formulaire de connexion lu par `network --show-secrets` sur un profil `allow` ; `Debug` d'une `VaultSecret` ; journal
   d'un remplissage ; base SQLite après un import de `Login Data` : jamais `factice-motdepasse`. → tâche 10
   (`offer_event_has_no_password`), tâche 11 (`masking_holds_with_manager`, avec `password_never_in_network_body` de
   J12c), tâche 1 (`debug_never_prints_values`),
   tâche 13 (`no_secret_in_logs`, `vault_never_logged`).
4. **Un agent qui a posé un écouteur puis laisse l'humain remplir** : agent `eval` sur l'onglet, puis l'humain choisit
   un identifiant : « Recharger la page — un agent y a exécuté du code » avant tout remplissage ; après le remplissage,
   l'accord de l'agent sur le profil est tombé et sa commande suivante rouvre une carte qui dit « Un mot de passe a été
   saisi dans ce profil ». → tâche 11 (`fill_needs_reload_after_agent`, `password_fill_revokes_agent_grants`,
   `password_focus_revokes_agent_grants`).
5. **Un fichier coffre trafiqué ou une clé absente** : deux scellés échangés entre deux sites, index remplacé par celui
   d'un autre coffre, mauvaise clé, Linux sans Secret Service : refus `vault_unavailable`, aucune valeur rendue, aucune
   clé écrite sur le disque. → tâche 8 (`swapped_seals_refused`, `index_from_other_vault_refused`), tâche 9
   (`wrong_key_vault_unavailable`, `no_store_no_key_file`).
6. **Une base source piégée ou verrouillée** : profil dont le dossier s'appelle `../../.ssh`, `Local State` de 200 Mio,
   base `Cookies` verrouillée sous Windows, base qui change pendant la copie, valeur `v20` : nom refusé, lecture bornée,
   `import_source_locked` (« Fermez Chrome puis réessayez »), copie reprise, `v20` comptée jamais tentée. → tâche 2
   (`unsafe_profile_dir_refused`, `local_state_bounded`, `locked_source_windows`, `snapshot_retries_on_change`),
   tâche 3 (`v20_counted_never_decrypted`).

---

### Task 1 : contrat `browser.data.v1`, garde R29, codes, refus de la CLI (seule)

**Files :** Modify `proto/nyris/v1/{browser.proto,daemon.proto}`, `crates/nyris-protocol/{build.rs,src/lib.rs}`,
`crates/nyris-runtime/src/client.rs`, `crates/nyris-daemon/src/server.rs`, `crates/nyris-cli/src/{browser.rs,
output.rs}` ; Test : `#[cfg(test)]` de `crates/nyris-protocol/src/lib.rs`, `client.rs`, `server.rs`, `output.rs`,
`crates/nyris-cli/tests/browser.rs`.

**Interfaces :**
- Consumes : `FileRef`, `FileWritten` (J9a), `BrowserPageEvent`, `BrowserChanged`, `require_desktop` (J12b),
  `peer::effective_kind`, `exit_for`, `Failure` (J8a), `CAP_BROWSER` (J12a), forme du verbe `cookie` de J12c dans
  `crates/nyris-cli/src/browser.rs`.
- Produces :
  - `browser.proto`, section `// J12e (browser.data.v1)` :
    - `enum ImportCategory { IMPORT_CATEGORY_UNSPECIFIED = 0; IMPORT_COOKIES = 1; IMPORT_HISTORY = 2;
      IMPORT_EXTENSIONS = 3; IMPORT_PASSWORDS = 4; }` ; `enum PasswordMerge { PASSWORD_MERGE_KEEP = 0;
      PASSWORD_MERGE_REPLACE = 1; PASSWORD_MERGE_KEEP_BOTH = 2; }` (même site et même identifiant : garder, remplacer,
      garder les deux) ;
    - `BrowserData { oneof op { ImportScan import_scan = 1; ImportPreview import_preview = 2; ImportRun import_run = 3;
      string import_cancel = 4; ImportExtensionsOpen import_extensions_open = 5; VaultList vault_list = 30; VaultSave
      vault_save = 31; VaultEdit vault_edit = 32; VaultRef vault_delete = 33; VaultReveal vault_reveal = 34; VaultCopy
      vault_copy = 35; VaultFill vault_fill = 36; VaultImportCsv vault_import_csv = 37; VaultExportCsv vault_export_csv =
      38; VaultNever vault_never = 39; string vault_offer_later = 40; VaultManage vault_manage = 41; bool vault_status =
      42; } }` (6–29 et 43–59 : réserve de J12e) ;
    - import : `ImportScan {}` ; `ImportSourceProfile { string dir = 1; string name = 2; }` ; `ImportSource { string
      browser = 1; string label = 2; repeated ImportSourceProfile profiles = 3; bool installed = 4; }` (`browser` :
      `chrome`, `edge`, `vivaldi`, `brave`, `chromium`) ; `ImportSources { repeated ImportSource sources = 1; }` ;
      `ImportPreview { string browser = 1; string profile_dir = 2; repeated ImportCategory categories = 3; }` ;
      `ImportSiteCount { string site = 1; uint32 cookies = 2; }` ; `ImportExtension { string id = 1; string name = 2;
      string version = 3; bool web_store = 4; }` ; `ImportPreviewResult { string preview_id = 1; repeated
      ImportSiteCount sites = 2; uint32 cookies_total = 3; uint32 cookies_app_bound = 4; uint32 cookies_unsupported =
      5; uint32 history_entries = 6; int64 history_from_ms = 7; int64 history_to_ms = 8; repeated ImportExtension
      extensions = 9; uint32 passwords_total = 10; uint32 passwords_app_bound = 11; string suggested_profile_name = 12;
      repeated string target_profile_ids = 13; int64 expires_at_ms = 14; }` (`site` : hôte sans point initial, montré
      à l'humain seulement ; `target_profile_ids` : profils `ask` et `deny`) ; `ImportRun { string preview_id = 1;
      oneof target { string profile_id = 2; string new_profile_name = 3; } repeated string excluded_sites = 4; repeated
      ImportCategory categories = 5; PasswordMerge merge = 6; }` ; `ImportCounts { uint32 cookies_imported = 1; uint32
      cookies_expired = 2; uint32 cookies_app_bound = 3; uint32 cookies_unsupported = 4; uint32 cookies_undecryptable
      = 5; uint32 cookies_excluded = 6; uint32 history_imported = 7; uint32 extensions_listed = 8; uint32
      passwords_imported = 9; uint32 passwords_duplicates = 10; uint32 passwords_conflicts = 11; uint32
      passwords_undecryptable = 12; uint32 passwords_app_bound = 13; }` ; `ImportReport { string import_id = 1; string
      target_profile_id = 2; ImportCounts counts = 3; repeated ImportExtension to_install = 4; repeated ImportExtension
      manual = 5; }` ; `ImportExtensionsOpen { string profile_id = 1; repeated string extension_ids = 2; }` ;
    - coffre : `VaultEntry { string id = 1; string origin = 2; string username = 3; bool has_note = 4; int64
      created_at_ms = 5; int64 updated_at_ms = 6; int64 last_used_at_ms = 7; }` ; `VaultRef { string vault_id = 1;
      string entry_id = 2; }` ; `VaultList { string vault_id = 1; string origin = 2; string query = 3; }` ;
      `VaultEntries { string vault_id = 1; repeated VaultEntry entries = 2; repeated string never = 3; }` ;
      `VaultManual { string origin = 1; string username = 2; string password = 3; string note = 4; }` ; `VaultSave {
      string vault_id = 1; oneof from { string offer_id = 2; VaultManual manual = 3; } }` ; `VaultEdit { string vault_id
      = 1; string entry_id = 2; optional string origin = 3; optional string username = 4; optional string password = 5;
      optional string note = 6; }` ; `VaultReveal { string vault_id = 1; string entry_id = 2; bool note = 3; int64
      reauth_at_ms = 4; }` ; `VaultCopy { string vault_id = 1; string entry_id = 2; int64 reauth_at_ms = 3; }` ;
      `VaultSecret { string entry_id = 1; string value = 2; }` ; `VaultFill { string tab_id = 1; string entry_id = 2;
      int64 username_node = 3; int64 password_node = 4; }` ; `VaultFillResult { bool filled = 1; bool needs_reload = 2;
      }` ; `VaultImportCsv { string vault_id = 1; string path = 2; PasswordMerge merge = 3; bool dry_run = 4; bool
      delete_file = 5; }` ; `VaultCsvReport { uint32 rows = 1; uint32 imported = 2; uint32 duplicates = 3; uint32
      conflicts = 4; uint32 invalid = 5; bool deleted = 6; }` ; `VaultExportCsv { string vault_id = 1; FileRef to = 2;
      int64 reauth_at_ms = 3; }` ; `VaultNever { string vault_id = 1; oneof what { string offer_id = 2; string origin =
      3; } bool remove = 4; }` ; `VaultInfo { string id = 1; string name = 2; uint32 entries = 3; repeated string
      profile_ids = 4; }` ; `VaultRename { string vault_id = 1; string name = 2; }` ; `VaultAssign { string profile_id =
      1; string vault_id = 2; }` (vide = dissocier) ; `VaultRotate { string vault_id = 1; int64 reauth_at_ms = 2; }` ;
      `VaultManage { oneof op { string create = 1; VaultRename rename = 2; string delete = 3; VaultAssign assign = 4;
      VaultRotate rotate_key = 5; } }` ; `VaultStoreStatus { bool available = 1; string store = 2; string reason = 3;
      repeated VaultInfo vaults = 4; }` (`store` : `keychain`, `credential-manager`, `secret-service` : magasins de `keyring-core`) ;
    - `BrowserDataResult { oneof result { ImportSources sources = 1; ImportPreviewResult preview = 2; ImportReport
      report = 3; VaultEntries entries = 4; VaultSecret secret = 5; VaultFillResult fill = 6; VaultCsvReport csv = 7;
      VaultStoreStatus store = 8; FileWritten exported = 9; VaultEntry saved = 10; } }` ;
    - `BrowserPageEvent.kind` (plage 40–49) : `PasswordOffer password_offer = 40;` `PasswordFillChoices fill_choices =
      41;` `WebAuthnRequest webauthn = 42;` `string agent_grants_revoked = 43;` (44–49 réserve) ; `PasswordOffer {
      string offer_id = 1; string origin = 2; string username = 3; bool update = 4; string vault_id = 5; }` (**aucun
      champ de mot de passe**) ; `PasswordFillChoices { string origin = 1; repeated VaultEntry entries = 2; int64
      username_node = 3; int64 password_node = 4; float x = 5; float y = 6; float w = 7; float h = 8; }` (`entries` :
      `id`, `username`, `origin` seuls) ; `WebAuthnRequest { string origin = 1; string op = 2; }` ;
    - `BrowserChanged.kind` (plage 50–59) : `VaultChanged vault_changed = 50;` `ImportProgress import_progress = 51;`
      (52–59 réserve) ; `VaultChanged { string vault_id = 1; }` ; `ImportProgress { string preview_id = 1; string phase =
      2; uint32 done = 3; uint32 total = 4; }` ;
    - `BrowserPage.op` 50–59 : aucune variante.
  - `daemon.proto` : `Request` 338 `BrowserData browser_data` ; `Response` 163 `BrowserDataResult
    browser_data_result`.
  - `nyris-protocol` : `pub const CAP_BROWSER_DATA: &str = "browser.data.v1";` ; `Debug` écrit à la main de
    `BrowserData` et `BrowserDataResult` (chemins `skip_debug` posés par J12a) : variante et identifiants ; `password`,
    `value`, `note` → `"••••"` ; `path` d'un CSV réduit à son nom de fichier ; `ImportSiteCount.site` → nombre de sites
    seulement ; le `Debug` de `BrowserPageEvent` (J12b) gagne ses variantes 40–43.
  - `client.rs` : `browser_data(&self, req: v1::BrowserData) -> Result<v1::BrowserDataResult, ClientError>`
    (`require(CAP_BROWSER_DATA)`).
  - `server.rs` : `CAPABILITIES` gagne `CAP_BROWSER_DATA` ; bras 338 : `effective_kind` ≠ `Desktop` → ops 1–29
    `import_human_only` (« L'import se fait dans Nyris : Réglages > Navigateur > Importer »), ops 30–59
    `confirmation_required` (« réservé à l'app Nyris ») ; **aucune carte ouverte, aucun `consent_id`** ; sinon délégué à
    `import::dispatch` (1–29) ou `passwords::dispatch` (30–59), `unsupported` jusqu'à leur tâche ; `mutates()` vrai pour
    `import_run`, `vault_save`, `vault_edit`, `vault_delete`, `vault_import_csv`, `vault_never`, `vault_manage` ;
    aucune journalisation du message (le bras ne passe que le nom de l'opération à `tracing`).
  - `output.rs` (CLI, J8a) : `exit_for` rend 3 pour `import_human_only`, 1 pour `import_source_locked` et
    `vault_unavailable`.
  - `browser.rs` (CLI, J12c) : `nyris browser cookie import|refresh|sources` envoie `BrowserData { import_scan }`
    (posé par J12c, écart 6 de J12c ; ajouté ici seulement s'il manque) ; le refus du démon sort avec 3 et l'objet d'erreur de J8a (`{"error": {"code": "import_human_only", "message": …}}`,
    sans `consent_id`) ; texte « L'import des données d'un navigateur se fait dans Nyris (Réglages > Navigateur >
    Importer). » ; **aucun verbe `password`** n'est ajouté.
- [ ] **Step 0 : relevé des noms réels** (aucun code) : `git log --oneline -1 main` ; J12b et J12c fusionnés (sinon
  arrêt) ; `grep -rn` des noms de l'en-tête (« Découpage », « Architecture ») et des fichiers de J12c qui rendent
  `network`, `capture`, `intercept`, `cookie`, `extension list` ; colonne `vault_id` de `browser_profiles`,
  `browser_imports`, `browser_tabs.agent_acted_ms` dans `0017_browser.sql` ; l'instant de la dernière navigation
  humaine d'un onglet dans `tabs.rs` (écart 13) ; un nom changé est corrigé **dans ce plan** et signalé ; `grep -n` de
  338 et 163 dans `daemon.proto`, des plages 40–49, 50–59 et du `oneof` de `BrowserData` dans `browser.proto` → libres
  (sinon règle de la table).
- [ ] **Step 1 : tests rouges** :
  - `nyris-protocol` : `data_messages_roundtrip` (`BrowserData { import_run { new_profile_name, excluded_sites } }`,
    `{ vault_save { offer_id } }`, `BrowserDataResult { preview }` identiques après encodage et décodage) ;
    `j12e_numbers` (338, 163 ; `BrowserData.op` 1–5 et 30–42 ; `BrowserPageEvent.kind` 40–43 ; `BrowserChanged.kind`
    50–51) ; `debug_never_prints_values` (`VaultManual { password: "factice-motdepasse", note: "factice-note" }`,
    `VaultEdit { password: Some("factice-motdepasse") }`, `VaultSecret { value: "factice-motdepasse" }`,
    `VaultImportCsv { path: "/tmp/factice-dossier/export.csv" }`, `ImportPreviewResult { sites: [{ site:
    "factice-site.test" }] }` → aucune chaîne `factice-` dans `format!("{:?}")`) ; `offer_has_no_password_field`
    (descripteur de `PasswordOffer` : aucun champ dont le nom contient `pass` ou `secret`).
  - `client.rs` : `data_methods_need_cap`.
  - `server.rs` : `hello_ack_announces_data` ; `import_human_only` (connexion `Cli` : `import_scan`, `import_preview`,
    `import_run` → `import_human_only`, aucune carte ouverte (`ConsentList` vide), aucun `consent_id`) ;
    `vault_no_agent_path` (connexion `Cli`, et connexion qui déclare `Desktop` depuis un terminal (règle 0 de J8a) :
    chaque op 30–42, `reauth_at_ms` frais compris → `confirmation_required`, aucune lecture du coffre (double de
    `MasterKeyStore` jamais appelé)) ; `data_mutates_by_op`.
  - `output.rs` : `j12e_exit_codes` (`import_human_only` → 3 ; `import_source_locked`, `vault_unavailable` → 1).
  - CLI : `cli_cookie_import_exit_3` (`nyris browser cookie import` au démon réel → sortie 3, `code` =
    `import_human_only`, pas de `consent_id`) ; `cli_has_no_password_verb` (`nyris browser password …` et `nyris
    password …` → erreur d'usage de clap, aucune requête envoyée).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-protocol -p nyris-runtime -p
  nyris-daemon -p nyris-cli -- --test-threads=3 data_messages j12e_ debug_never_prints offer_has_no_password
  data_methods hello_ack_announces_data import_human_only vault_no_agent_path data_mutates cli_cookie_import
  cli_has_no_password` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « protocole : browser.data.v1 (import, coffre), import et coffre réservés à l'app (R29) ».

### Task 2 : sources — navigateurs, profils de `Local State`, instantané des bases (voie I)

**Files :** Create `crates/nyris-daemon/src/browser/import/{mod.rs,sources.rs,snapshot.rs}`,
`crates/nyris-daemon/tests/support/chromium_fixture.rs`, `crates/nyris-daemon/tests/browser_import.rs` ; Modify
`crates/nyris-daemon/src/browser/mod.rs` ; Test : `#[cfg(test)]` de `sources.rs`, `snapshot.rs`,
`tests/browser_import.rs`.

**Interfaces :**
- Consumes : `private::dir` (J0 : dossier 0700), `default_data_dirs` (J12a `discover.rs` : mêmes racines, pour ne pas
  les décrire deux fois), `discover::Os`.
- Produces :
  - `sources.rs` (en-tête : `browser-cookie-source-profiles.ts` d'Orca) : `pub(crate) struct SourceBrowser { pub id:
    &'static str, pub label: &'static str, pub mac_root: &'static str, pub win_root: &'static str, pub linux_root:
    &'static str, pub keychain_service: &'static str, pub keychain_account: &'static str, pub linux_applications:
    &'static [&'static str], pub kwallet: (&'static str, &'static str) }` ; `pub(crate) const SOURCES: [SourceBrowser;
    5]` : `chrome` « Google Chrome » (`Google/Chrome`, `Google/Chrome/User Data`, `google-chrome`, « Chrome Safe
    Storage » / « Chrome », `["chrome"]`, (« Chrome Keys », « Chrome Safe Storage »)) ; `edge` « Microsoft Edge »
    (`Microsoft Edge`, `Microsoft/Edge/User Data`, `microsoft-edge`, « Microsoft Edge Safe Storage » / « Microsoft Edge
    », `["chromium", "microsoft-edge"]`, (« Chromium Keys », « Chromium Safe Storage »)) ; `vivaldi` « Vivaldi »
    (`Vivaldi`, `Vivaldi/User Data`, `vivaldi`, « Vivaldi Safe Storage » / « Vivaldi », `["chrome"]`, (« Chrome Keys »,
    « Chrome Safe Storage »)) ; `brave` « Brave » (`BraveSoftware/Brave-Browser`, `BraveSoftware/Brave-Browser/User
    Data`, `BraveSoftware/Brave-Browser`, « Brave Safe Storage » / « Brave », `["brave"]`, (« Brave Keys », « Brave Safe
    Storage »)) ; `chromium` « Chromium » (`Chromium`, `Chromium/User Data`, `chromium`, « Chromium Safe Storage » /
    « Chromium », `["chromium"]`, (« Chromium Keys », « Chromium Safe Storage ») ; racines : macOS `~/Library/Application
    Support/<mac_root>`, Windows `%LOCALAPPDATA%\<win_root>`, Linux `$XDG_CONFIG_HOME` ou `~/.config/<linux_root>` ;
    **snap et Flatpak non lus** (même règle que §5.2) ;
  - `pub(crate) fn root(src: &SourceBrowser, os: Os, home: &Path, env: &dyn Fn(&str) -> Option<OsString>) ->
    Option<PathBuf>` (pur) ; `pub(crate) const LOCAL_STATE_MAX: u64 = 32 * 1024 * 1024;` ; `pub(crate) fn
    profiles(local_state: &[u8]) -> Vec<(String, String)>` (pur : `profile.info_cache` → `(dossier, nom)`, ordre de
    `profile.profiles_order` s'il existe, sinon `Default` d'abord ; dossiers refusés par `safe_profile_dir`) ;
    `pub(crate) fn safe_profile_dir(dir: &str) -> bool` (pur : non vide, ni `.`, ni `..`, ni `/`, `\`, `\0`, ni `:` ;
    forme d'Orca `isSafeBrowserProfileDirectory`) ; `pub(crate) fn scan(os, home, env) -> Vec<v1::ImportSource>` (lit
    seulement l'existence des racines et `Local State`, borné à `LOCAL_STATE_MAX`, ouvert `O_NONBLOCK` comme un
    fichier ordinaire (garde de J9a : FIFO refusée)) ;
  - `snapshot.rs` (en-tête : `chromium-cookie-snapshot.ts` d'Orca) : `pub(crate) struct Snapshot { dir: TempDir0700,
    pub db: PathBuf }` (dossier temporaire 0700 sous `<NYRIS_HOME>/tmp/import-<uuid>/`, effacé au `Drop`, même en cas
    d'erreur) ; `pub(crate) fn take(source_db: &Path) -> Result<Snapshot, v1::Error>` : copie de la base, de `-journal`
    et de `-wal` s'ils existent (écart 6), sous le même nom de fichier ; état (taille, date, inode) relevé avant et
    après, recommencé jusqu'à 5 fois si l'état bouge, sinon `import_source_locked` ; copie refusée par le système
    (Windows : `ERROR_SHARING_VIOLATION` 32 ou `ERROR_LOCK_VIOLATION` 33) → `import_source_locked` « Fermez <navigateur>
    puis réessayez » ; un fichier qui n'est pas ordinaire → `invalid_argument` ; `pub(crate) fn open_read_only(s:
    &Snapshot) -> rusqlite::Result<Connection>` (`SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NO_MUTEX`, sur la copie) ;
    `pub(crate) fn cookies_path(profile: &Path) -> Option<PathBuf>` (`Network/Cookies`, puis `Cookies` : Chromium 96 et
    suivants, puis avant) ;
  - `tests/support/chromium_fixture.rs` : `pub fn chromium_profile(home: &Path, browser: &str, dir: &str) -> PathBuf`
    (crée sous le `HOME` temporaire la racine du navigateur, un `Local State` factice et le dossier de profil) ; `pub fn
    cookies_db(path: &Path, schema: u32, rows: &[FakeCookie])` (table `meta(key, value)` avec `version` = `schema`, table
    `cookies` aux colonnes de Chromium : `creation_utc`, `host_key`, `top_frame_site_key`, `name`, `value`,
    `encrypted_value`, `path`, `expires_utc`, `is_secure`, `is_httponly`, `last_access_utc`, `has_expires`,
    `is_persistent`, `priority`, `samesite`, `source_scheme`, `source_port`, `has_cross_site_ancestor`) ; `pub fn
    history_db(…)`, `pub fn login_db(…)`, `pub fn preferences(…)` (mêmes formes pour les tâches 6 et 7) ; mode WAL
    activable ; valeurs `factice-…` seulement.
- [ ] **Step 1 : tests rouges** : `source_roots_per_os` (trois OS : chemins exacts des cinq navigateurs sous un `HOME`
  de test ; Linux avec et sans `XDG_CONFIG_HOME`) ; `profiles_from_local_state` (`info_cache` à trois profils et
  `profiles_order` → ordre et noms) ; `unsafe_profile_dir_refused` (`../../.ssh`, `a/b`, `C:x`, `""`, `.` → écartés) ;
  `local_state_bounded` (fichier de 33 Mio → source listée sans profils, aucune lecture au-delà de 32 Mio) ;
  `local_state_fifo_refused` (Unix) ; `snapshot_copies_wal` (base en WAL avec une ligne seulement dans le WAL → lue sur
  la copie) ; `snapshot_retries_on_change` (écrivain qui change la base pendant les deux premières copies → réussite à
  la troisième ; changement permanent → `import_source_locked`) ; `snapshot_removed_on_drop` (erreur au milieu → dossier
  temporaire absent) ; `snapshot_dir_0700` ; `locked_source_windows` (Windows, CI : base ouverte sans partage par le
  test → `import_source_locked`, message exact) ; `source_never_written` (dates de modification et contenu des fichiers
  de la source identiques avant et après).
- [ ] **Step 2 :** `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host` puis `NYRIS_REQUIRE_DAEMON_TESTS=1
  nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 source_roots profiles_from unsafe_profile_dir
  local_state_ snapshot_ locked_source source_never_written` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « import : navigateurs, profils de Local State, instantané des bases ».

### Task 3 : déchiffrement Chromium — `v10`, `v11`, AES-GCM de Windows, empreinte d'hôte, `v20` compté (voie I)

**Files :** Create `crates/nyris-daemon/src/browser/import/crypt.rs` ; Modify `crates/nyris-daemon/Cargo.toml` ; Test :
`#[cfg(test)]` de `crypt.rs`.

**Interfaces :**
- Consumes : `aes` 0.9.4, `cbc` 0.2.1, `pbkdf2` 0.13.0, `hmac` 0.13.0, `sha1` (neuf), `sha2`, `aes-gcm` (neuf),
  `zeroize` 1.9.2.
- Produces (`crypt.rs`, pur ; en-tête : `browser-cookie-key.ts` et `browser-cookie-decryption.ts` d'Orca) :
  - `pub(crate) const SALT: &[u8] = b"saltysalt"; pub(crate) const MAC_ITERATIONS: u32 = 1003; pub(crate) const
    LINUX_ITERATIONS: u32 = 1; pub(crate) const CBC_IV: [u8; 16] = [b' '; 16]; pub(crate) const HOST_HASH_SCHEMA: u32 =
    24; pub(crate) const HOST_HASH_LEN: usize = 32;` ;
  - `pub(crate) fn derive_cbc_key(secret: &[u8], iterations: u32) -> Zeroizing<[u8; 16]>` (PBKDF2-HMAC-SHA1, 16
    octets) ;
  - `pub(crate) enum KeySet { Cbc { v10: Option<Zeroizing<[u8; 16]>>, v11: Option<Zeroizing<[u8; 16]>>,
    empty_fallback: Option<Zeroizing<[u8; 16]>> }, Gcm(Zeroizing<[u8; 32]>) }` (macOS : `Cbc { v10: clé du trousseau }`
    ; Linux : `Cbc { v10: peanuts, v11: secret du Secret Service ou de KWallet, empty_fallback: mot de passe vide }` ;
    Windows : `Gcm(clé de Local State)`) ;
  - `pub(crate) enum Version { V10, V11, V12, V20, Other }` ; `pub(crate) fn version_of(blob: &[u8]) -> Version` ;
  - `pub(crate) enum Decrypted { Value(Zeroizing<Vec<u8>>), AppBound, Unsupported, Failed }` ;
  - `pub(crate) fn decrypt_value(blob: &[u8], keys: &KeySet) -> Decrypted` (sans empreinte : `Login Data`) ; règles :
    `V20` → `AppBound` **sans aucune tentative** (R31) ; `V12` → `Unsupported` (§5.9) ; `Other` ou vide → `Failed` ;
    `Gcm` : charge après le préfixe = nonce 12 octets, texte, étiquette 16 octets, AES-256-GCM sans données associées ;
    `Cbc` : AES-128-CBC, IV `CBC_IV`, bourrage PKCS#7 vérifié à la main (1 à 16, tous égaux), clé de la version ;
  - `pub(crate) fn decrypt_cookie(blob: &[u8], keys: &KeySet, host_key: &str, schema: Option<u32>) -> Decrypted`
    (`schema` ≥ 24 : le clair commence par SHA-256(`host_key`), vérifié puis retiré, sinon `Failed` (mauvaise clé) ;
    `schema` < 24 : aucune empreinte ; `schema` inconnu : retirée seulement si elle correspond ; `empty_fallback`
    essayée seulement si la clé principale échoue **et** que l'empreinte confirme la clé de repli, écart 10) ;
  - `pub(crate) fn decode_text(bytes: &[u8], verified: bool) -> Option<String>` (UTF-8 strict ; si `verified`
    (empreinte confirmée ou GCM), repli latin-1, sinon `None`) ;
  - **vecteurs factices** (calculés par les primitives standard à la rédaction, gardés en constantes du test ;
    `host_key = ".exemple.test"`, SHA-256 = `01e9588723971b1886c63bccf08f2e866782d2b22050b71966425e78eb7d58f3`) :
    - clés : `derive_cbc_key(b"factice-safe-storage", 1003)` = `d09e4769f3b5efbb0b25b5d9876eb283` ;
      `derive_cbc_key(b"peanuts", 1)` = `fd621fe5a2b402539dfa147ca9272778` ; `derive_cbc_key(b"", 1)` =
      `d0d0ec9c7d77d43ac54187fa4818d17f` ; `derive_cbc_key(b"factice-secret-service", 1)` =
      `5d8edba2746f04ecbf8bee933dd05317` ;
    - `V10_MAC` (schéma 24, clé macOS, clair = empreinte ‖ `factice-cookie`) =
      `763130f98971ae17ea08b2341d308896f008eed771cad056d2958bcfec69f11f037ddd51c86aa0d2676e8841b658ecaf62e70a` ;
    - `V10_MAC_SCHEMA23` (sans empreinte) = `763130feb3c3797796eff009b1a6f7451d45cb` ;
    - `V10_LINUX` (clé `peanuts`, schéma 24) =
      `763130179c8cf131e0c54f3ea3dfdf75948bd9bd17a993098ad4c3cba74e9b555f4c0be4516c1c19caf11b009c85493c5bc76f` ;
    - `V11_LINUX` (clé de `factice-secret-service`, schéma 24) =
      `763131a852ab80d8da689e9f07d20d8ad498d5a7bfbcbbea288e659e65b8305c1dc989e04320f8bad78fc701af0f0d9b00e7fa` ;
    - `V10_WINDOWS` (AES-256-GCM, clé = octets 0x01 à 0x20, nonce = 0xa0 à 0xab, schéma 24) =
      `763130a0a1a2a3a4a5a6a7a8a9aaabb83865e1de22411cf9c899a7010a0e02305562ab7838d79d41198b85b93380c657b0fabc86b1d5194e19aff2cf53934d7c321436fac82dc77520a30210b7`
      ;
    - `LOGIN_V10_MAC` (`Login Data`, clé macOS, clair `factice-motdepasse`, sans empreinte) =
      `763130e879a6ccac8662cdd23d6db532cad4368008dce8c7ff6de0a3217fed088994b5` ;
    - `V20` : `b"v20"` suivi de 60 octets quelconques.
- [ ] **Step 1 : tests rouges** : `derive_keys_vectors` (les quatre clés) ; `v10_mac_vector` (`decrypt_cookie(V10_MAC,
  Cbc{v10: clé mac}, ".exemple.test", Some(24))` → `factice-cookie`) ; `v10_schema23_no_hash` ; `v10_linux_vector` ;
  `v11_linux_vector` ; `dpapi_gcm_vector` (`V10_WINDOWS` avec `Gcm`) ; `host_hash_mismatch_fails` (même blob, `host_key
  = ".autre.test"` → `Failed`) ; `wrong_key_fails` (clé `peanuts` sur `V10_MAC` → `Failed`, jamais de texte faux) ;
  `empty_fallback_needs_hash` (blob chiffré par la clé du mot de passe vide : schéma 24 → valeur ; schéma inconnu sans
  empreinte → `Failed`) ; `v20_counted_never_decrypted` (`V20` → `AppBound` ; un double de clé qui compte ses usages
  n'est jamais lu) ; `v12_unsupported` ; `bad_padding_fails` ; `gcm_tag_tamper_fails` ; `login_value_vector`
  (`LOGIN_V10_MAC` → `factice-motdepasse`) ; `decode_text_rules` ; `decrypted_is_zeroizing` (type `Zeroizing`,
  vérifié par signature).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 derive_keys v10_ v11_ dpapi_gcm
  host_hash_mismatch wrong_key empty_fallback v20_counted v12_unsupported bad_padding gcm_tag login_value decode_text
  decrypted_is` → FAIL.
- [ ] **Step 3 : implémenter** ; `sha1` et `aes-gcm` ajoutés (version de l'en-tête « Tech Stack », `cargo tree -d` sans
  doublon d'`aes`, de `cipher` ni de `digest`), licences contrôlées.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « import : déchiffrement Chromium v10, v11 et AES-GCM, v20 jamais tenté ».

### Task 4 : clé du navigateur source — trousseau macOS, Secret Service et KWallet sous Linux, DPAPI sous Windows (voie I)

**Files :** Create `crates/nyris-daemon/src/browser/import/keys.rs` ; Modify `crates/nyris-daemon/Cargo.toml` ; Test :
`#[cfg(test)]` de `keys.rs`, `tests/browser_import.rs` (CI par OS, `live-engines`).

**Interfaces :**
- Consumes : `SourceBrowser`, `root` (tâche 2), `KeySet`, `derive_cbc_key` (tâche 3), `security-framework` 3.7.0
  (`passwords::get_generic_password`), `oo7` 0.7.3 (API D-Bus : `dbus::Service`, recherche par attributs), `zbus`
  (KWallet), `windows` 0.62.2 (`Win32::Security::Cryptography::CryptUnprotectData`, `LocalFree`), `base64`.
- Produces (`keys.rs`, en-tête : `browser-cookie-key.ts`, `linux-browser-secret-lookup.ts`, `linux-browser-kwallet.ts`,
  `chromium-local-state-key.ts`, `current-user-unprotect.ts` d'Orca) :
  - `pub(crate) trait SourceKeys: Send + Sync { fn key_set(&self, src: &SourceBrowser, root: &Path) -> Result<KeySet,
    KeyError>; }` (injecté : les tests passent un double en mémoire, jamais un vrai magasin) ; `pub(crate) enum KeyError
    { Denied, Unavailable, Malformed }` ;
  - macOS `MacKeychain` : `get_generic_password(keychain_service, keychain_account)` dans le trousseau de connexion de
    l'utilisateur ; **le système demande l'accord** (invite attribuée au démon, à chaque version : signature ad hoc,
    §10 Q1) ; refus ou délai de 60 s → `Denied` ; clé = `derive_cbc_key(mot de passe, 1003)` ; le mot de passe lu est
    `Zeroizing` ;
  - Linux `LinuxSecrets` : Secret Service par `oo7` (collection par défaut, éléments recherchés par `{ "application":
    <a> }` pour chaque `a` de `linux_applications`, forme d'Orca), déverrouillage demandé une fois (invite du système) ;
    sinon KWallet par D-Bus (`org.kde.kwalletd6` `/modules/kwalletd6`, puis `org.kde.kwalletd5` `/modules/kwalletd5` ;
    `isEnabled`, `networkWallet`, `open(wallet, 0, "Nyris")`, `readPassword(handle, dossier, clé, "Nyris")`, `close`) ;
    `Cbc { v10: peanuts, v11: secret trouvé, empty_fallback: mot de passe vide }` ; aucun secret → `v11: None` (les
    valeurs `v11` comptent « non déchiffrées ») ; aucune variable d'environnement lue hors `DBUS_SESSION_BUS_ADDRESS` ;
  - Windows `WindowsDpapi` (DPAPI, l. 712, 730) : `Local State` (≤ 32 Mio) → `os_crypt.encrypted_key` (base64) → préfixe
    ASCII `DPAPI` vérifié et retiré (sinon `Malformed`) → `CryptUnprotectData` de l'utilisateur courant, sans entropie,
    `CRYPTPROTECT_UI_FORBIDDEN` → 32 octets (sinon `Malformed`) → `Gcm` ; tampon de sortie effacé puis `LocalFree` ;
  - `pub(crate) fn system_keys() -> Box<dyn SourceKeys>` (le magasin de l'OS) ;
  - journal : nom du navigateur et issue (`ok`, `denied`, `unavailable`) seulement ; jamais la clé ni le mot de passe.
- [ ] **Step 1 : tests rouges** : `local_state_key_parsing` (pur : `os_crypt.encrypted_key` = base64(`DPAPI` ‖
  blob) → blob ; sans préfixe → `Malformed` ; absent → `Malformed`) ; `linux_attributes_per_browser` (pur : Edge →
  `chromium` puis `microsoft-edge` ; Vivaldi → `chrome`) ; `kwallet_entries_per_browser` ; `keys_never_logged` (double
  qui rend `factice-safe-storage` : abonné `tracing` sans `factice-`) ; CI par OS (`live-engines`) :
  `mac_keychain_test_item` (macOS : trousseau **créé par le test** dans `$TMPDIR`, élément « Chrome Safe Storage » =
  `factice-safe-storage`, lu par `MacKeychain` réglé sur ce trousseau → clé `d09e4769…`) ; `dpapi_roundtrip_ci`
  (Windows : `CryptProtectData` d'une clé de 32 octets factice par le test, `Local State` factice écrit sous un
  `LOCALAPPDATA` de test → `Gcm` égal) ; `secret_service_test_item` (Linux : service de test de la CI, élément
  `application=chrome` = `factice-secret-service` → `v11` = `5d8edba2…`).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3 local_state_key linux_attributes
  kwallet_entries keys_never_logged` → FAIL.
- [ ] **Step 3 : implémenter** ; `security-framework`, `oo7` (features de l'en-tête), `zbus`, `windows` ajoutés sous
  leurs cibles, à la version du lock ; licences contrôlées.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon (`CryptUnprotectData` compilé) ; séries CI par OS.
- [ ] **Step 5 : commit** « import : clé du navigateur source (trousseau, Secret Service, KWallet, DPAPI) ».

### Task 5 : cookies — lecture, conversions, écriture par CDP, comptes (voie I)

**Files :** Create `crates/nyris-daemon/src/browser/import/cookies.rs` ; Modify
`crates/nyris-daemon/src/browser/import/mod.rs` ; Test : `#[cfg(test)]` de `cookies.rs`, `tests/browser_import.rs`
(faux Chrome de J12a).

**Interfaces :**
- Consumes : `Snapshot`, `open_read_only`, `cookies_path` (tâche 2), `decrypt_cookie`, `decode_text`, `KeySet`
  (tâche 3), `Engines::get(profile_id)` et `Cdp::call` sur la cible navigateur (`Cdp::browser_session`, J12a).
- Produces (`cookies.rs`, en-tête : `chromium-cookie-time.ts`, `scan-source-rows.ts` d'Orca) :
  - `pub(crate) const MAX_COOKIES: usize = 200_000; pub(crate) const BATCH: usize = 500; pub(crate) const
    CHROME_EPOCH_OFFSET_S: i64 = 11_644_473_600;` ;
  - `pub(crate) fn unix_seconds(expires_utc: i64) -> Option<f64>` (pur : microsecondes depuis 1601 → secondes Unix ; 0
    → `None`, cookie de session) ; `pub(crate) fn same_site(v: i64) -> Option<&'static str>` (pur : −1 → `None`, 0 →
    `"None"`, 1 → `"Lax"`, 2 → `"Strict"`) ; `pub(crate) fn priority(v: i64) -> &'static str` (0 `Low`, 1 `Medium`, 2
    `High`) ; `pub(crate) fn source_scheme(v: i64) -> &'static str` (0 `Unset`, 1 `NonSecure`, 2 `Secure`) ;
  - `pub(crate) struct SourceCookie` (ligne lue ; `value` en `Zeroizing<String>`) ; `pub(crate) fn read(conn:
    &Connection) -> rusqlite::Result<(Option<u32>, Vec<RawRow>)>` (`meta.version` ; colonnes lues par `PRAGMA
    table_info`, absentes tolérées ; 200 000 lignes au plus, au-delà comptées) ;
  - `pub(crate) fn site_of(host_key: &str) -> String` (pur : point initial retiré, minuscules) ; `pub(crate) fn
    preview_counts(rows: &[RawRow]) -> (Vec<v1::ImportSiteCount>, u32, u32)` (par site, sans valeur ; `v20` →
    app-bound ; `v12` → non pris en charge ; **sans clé ni déchiffrement** : la revue ne demande pas le trousseau) ;
  - `pub(crate) fn to_cdp(row: &SourceCookie) -> serde_json::Value` (pur : `name`, `value`, `path`, `secure`,
    `httpOnly`, `sameSite`, `expires`, `priority`, `sourceScheme`, `sourcePort` ; `host_key` à point initial → `domain`
    ; sinon cookie d'hôte : `url` = `https://<hôte><path>` si `secure`, sinon `http://…`, sans `domain` ;
    `top_frame_site_key` non vide → `partitionKey { topLevelSite, hasCrossSiteAncestor }`) ;
  - `pub(crate) async fn import(engine: &Engine, rows: Vec<RawRow>, keys: &KeySet, excluded: &HashSet<String>, now_s:
    f64) -> Result<CookieCounts, v1::Error>` (sites exclus comptés `excluded` ; expirés comptés `expired` ; `v20`
    `app_bound` ; `v12` `unsupported` ; échec `undecryptable` ; le reste par `Storage.setCookies { cookies }` par lots de
    `BATCH` sur la cible navigateur du moteur **du profil cible** (jamais dans sa base) ; chaque lot construit,
    envoyé, puis effacé (`zeroize` des valeurs) ; `ImportProgress` toutes les 2 000 lignes) ;
  - journal : comptes seulement.
- [ ] **Step 1 : tests rouges** : `expires_conversion` (`13_300_000_000_000_000` → secondes exactes ; 0 → session) ;
  `samesite_mapping` ; `priority_and_scheme_mapping` ; `host_only_vs_domain` (`.exemple.test` → `domain` ;
  `exemple.test` sécurisé → `url` `https://exemple.test/`) ; `partition_key_mapped` ; `preview_counts_no_key`
  (fixture de 3 sites dont 2 cookies `v20` → comptes exacts, double de `SourceKeys` jamais appelé) ;
  `import_writes_via_cdp` (faux Chrome : `Storage.setCookies` reçu avec `factice-cookie` déchiffré, par lots de 500 pour
  1 200 lignes ; profil cible lancé ; aucune écriture dans `Cookies` du profil cible) ; `excluded_sites_skipped` ;
  `expired_skipped` ; `cookie_values_never_logged` (abonné `tracing` : aucun nom ni valeur de cookie, comptes
  présents).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  expires_conversion samesite_mapping priority_and host_only partition_key preview_counts import_writes_via_cdp
  excluded_sites expired_skipped cookie_values_never` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « import : cookies écrits par CDP dans le profil cible, comptes seulement ».

### Task 6 : historique, extensions, Web Store et menu des extensions (voie I)

**Files :** Create `crates/nyris-daemon/src/browser/import/{history.rs,extensions.rs}`,
`crates/nyris-daemon/src/browser/webstore.rs`, `crates/nyris-app/src/browser/extensions.rs` ; Modify
`crates/nyris-daemon/src/{browser/import/mod.rs,db/browser.rs}`, `crates/nyris-app/src/browser/bar.rs` (un appel au
menu) ; Test : `#[cfg(test)]` des quatre, `tests/browser_import.rs`, `tests/browser_live.rs` (`live-engines`).

**Interfaces :**
- Consumes : `Snapshot` (tâche 2), `browser_history` et ses déclencheurs FTS (J12a), `Db::history_*` (J12a),
  liste des extensions d'un profil de Nyris (J12c `extension list` : lecture de `Preferences` et `Secure Preferences`),
  op `detach` (J12b T11 : carte R23 puis fenêtre), `BrowserTabOpen` (J12a), `BrowserPageState.agent_access` (J12b).
- Produces :
  - `history.rs` (en-tête : `browser-history-import.ts` d'Orca) : `pub(crate) const MAX_HISTORY: usize = 100_000;` ;
    `pub(crate) fn read(conn: &Connection) -> rusqlite::Result<Vec<HistoryRow>>` (`SELECT urls.url, urls.title,
    visits.visit_time FROM visits JOIN urls ON urls.id = visits.url WHERE urls.hidden = 0 ORDER BY visits.visit_time
    DESC LIMIT 100000` ; colonne `hidden` absente tolérée ; schémas `http` et `https` seulement ; titre ≤ 512 caractères)
    ; `pub(crate) fn visit_ms(visit_time: i64) -> i64` (microsecondes depuis 1601 → ms Unix) ; `pub(crate) fn
    preview(rows) -> (u32, i64, i64)` (nombre, période) ; `pub(crate) fn import(db, profile_id, rows) -> usize`
    (`Db::history_add` en une transaction, élagage à 100 000 par profil, règle de J12a) ;
  - `extensions.rs` (en-tête : `browser-extensions-discovery.ts` d'Orca) : `pub(crate) const PREFS_MAX: u64 = 32 << 20;
    pub(crate) const MESSAGES_MAX: u64 = 2 << 20; pub(crate) const NAME_MAX: usize = 128;` ; `pub(crate) fn list(profile:
    &Path) -> Vec<v1::ImportExtension>` (`extensions.settings` de `Preferences` et `Secure Preferences`, et dossiers de
    `Extensions/<id>/<version>/` ; emplacements 4 (décompressée), 5 (composant), 8 (ligne de commande), 10 (composant
    externe) écartés ; `__MSG_<clé>__` résolu dans `_locales/<default_locale>/messages.json` (≤ 2 Mio) ; nom ≤ 128
    caractères ; `web_store` vrai si `from_webstore` et hôte de mise à jour `clients2.google.com`) ; **aucun fichier
    d'extension copié** ;
  - `webstore.rs` : `pub(crate) fn store_url(id: &str) -> Option<String>` (pur : identifiant de 32 lettres `a`–`p`, sinon
    `None` → `https://chromewebstore.google.com/detail/<id>`) ; op `import_extensions_open { profile_id, extension_ids
    }` (profil `ask` ou `deny`, `Desktop`) → op `detach` de J12b (carte R23) puis, fenêtre ouverte, un onglet par
    extension à son URL du Web Store (l'humain clique « Ajouter ») ; extension hors Web Store → listée « à installer à
    la main » ; bandeau R34 : script fixe d'un monde isolé posé par `Page.addScriptToEvaluateOnNewDocument { worldName:
    "nyris-webstore" }` sur les onglets d'un profil `allow`, qui n'agit que sur l'origine
    `https://chromewebstore.google.com` et y insère un bandeau de texte fixe « Les agents pilotent ce profil : une
    extension installée ici leur est visible » (fermable) ; aucune installation par un agent (aucun verbe) ;
  - app `extensions.rs` : menu ⋯ > « Extensions » (liste du profil, J12c) ; l'action d'une extension et son panneau
    latéral ouvrent la fenêtre détachée (§5.11 : `Extensions.triggerAction` exige `--enable-unsafe-extension-debugging`,
    jamais posé) ; « Extensions du Web Store… » : profil `allow` → dialogue « Les agents pilotent ce profil : une
    extension installée ici leur est visible » (« Continuer », « Annuler ») avant la fenêtre détachée.
- [ ] **Step 1 : tests rouges** : `history_newest_first_capped` (fixture de 100 010 visites → 100 000, plus récentes
  d'abord, `file:` et `chrome:` écartés) ; `visit_time_conversion` ; `history_imported_searchable` (après import, la
  recherche FTS de J12b trouve un titre importé) ; `extensions_listed` (fixture : une du Web Store, une décompressée,
  une composante, une avec `__MSG_appName__` → deux listées, nom résolu, décompressée « à la main ») ;
  `prefs_bounded` ; `extension_code_never_copied` (aucun fichier créé sous le profil cible) ; `store_url_validated`
  (`../x`, majuscules, 31 lettres → `None`) ; `webstore_banner_allow_only` (faux Chrome : script posé sur un onglet
  `allow`, absent sur `ask`) ; `extensions_open_goes_through_detach_card` ; app `webstore_dialog_on_allow` ; live
  `headless_extensions_load` (`live-engines` : extension de test locale chargée dans un profil de test par la fenêtre,
  rattachée → son service worker apparaît dans `Target.getTargets` du moteur sans tête ; spec §5.11, §6).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 history_newest visit_time history_imported extensions_listed prefs_bounded extension_code_never
  store_url webstore_banner extensions_open webstore_dialog` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; `headless_extensions_load` en CI ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « import : historique, extensions, Web Store dans la fenêtre détachée (R34) ».

### Task 7 : revue et déroulé de l'import — `import_scan`, `import_preview`, `import_run`, mots de passe de Chromium, journal (voie I)

**Files :** Create `crates/nyris-daemon/src/browser/import/logins.rs`,
`crates/nyris-app/src/settings_window/browser_import.rs` ; Modify `crates/nyris-daemon/src/{browser/import/mod.rs,
db/browser.rs,server.rs}`, `crates/nyris-app/src/{settings_window/mod.rs,settings_window/browser.rs,commands.rs}` ;
Test : `#[cfg(test)]` des deux, `tests/browser_import.rs`.

**Interfaces :**
- Consumes : tâches 2 à 6 ; `profiles::upsert { create }` (J12a : un profil créé par l'humain naît `ask`, R17) ;
  `browser_profiles.agent_access`, `vault_id` (J12a) ; `browser_imports` (J12a) ; `vault::merge` (tâche 8, pour les
  mots de passe : la tâche 7 attend la fusion de la tâche 8 pour sa seule part « mots de passe », sinon elle compte les
  lignes et rend `passwords_imported = 0` avec la note « coffre indisponible ») ; `BrowserChanged.import_progress`.
- Produces :
  - `logins.rs` (en-tête : `browser-password-chromium-import.ts` d'Orca) : `pub(crate) const LOGIN_FILES: [&str; 2] =
    ["Login Data", "Login Data For Account"];` ; `pub(crate) fn read(conn) -> rusqlite::Result<Vec<RawLogin>>`
    (`origin_url`, `username_value`, `password_value`, `blacklisted_by_user`, `scheme`, `date_created` ; colonnes
    absentes tolérées ; lignes « jamais » (`blacklisted_by_user` ≠ 0), schéma ≠ 0 (HTML) et mot de passe vide (fédéré)
    écartées) ; `pub(crate) fn decrypt_all(rows, keys: &KeySet) -> (Vec<ImportRow>, LoginCounts)` (`decrypt_value` de
    la tâche 3 ; `v20` comptés `app_bound`) ;
  - `import/mod.rs` : `pub(crate) struct Imports` (dans `Browser`) : un import à la fois (`invalid_argument` « import
    en cours ») ; `pub(crate) const PREVIEW_TTL: Duration = Duration::from_secs(600);` ; op `import_scan` → `sources::scan`
    ; op `import_preview { browser, profile_dir, categories }` (`safe_profile_dir` ; instantanés de `Cookies`,
    `History`, `Login Data` ; comptes **sans clé ni déchiffrement** ; extensions ; copies effacées aussitôt ; nom
    proposé « <navigateur> — <nom du profil> » ; `target_profile_ids` = profils `ask` et `deny` ; revue gardée en mémoire
    `PREVIEW_TTL`) ; op `import_run` : revue connue et non expirée ; cible relue **au moment de l'import** : `allow` →
    `invalid_argument` « un profil que les agents pilotent ne reçoit pas d'import » (R2) ; `new_profile_name` → profil
    créé par l'humain (`ask`) ; instantanés repris ; clé lue **une fois** (`SourceKeys::key_set` : c'est là que macOS
    montre son invite) ; cookies (tâche 5), historique et extensions (tâche 6), mots de passe (`logins.rs` puis
    `vault::merge` dans le coffre du profil cible, créé et associé s'il n'en a pas, politique `merge`) ; clé effacée à la
    fin ; ligne `browser_imports` (`source` = `<navigateur>/<dossier du profil>`, `target_profile_id`, `counts_json` =
    `ImportCounts` sans site ni valeur, `created_at_ms`) ; `ImportReport` ; op `import_cancel` (arrêt entre deux lots,
    revue oubliée) ;
  - app `browser_import.rs` (Réglages > Navigateur > Importer, et « Importer… » du menu ⋯ d'un profil ; palette
    « Importer des données de navigateur… ») : 1) source (navigateur, profil), catégories cochées ; 2) revue : nombre de
    cookies par site (cases pour exclure), « 312 cookies protégés par Chrome — non importables » (`cookies_app_bound`)
    avec « Connectez-vous à la main sur ces sites », historique (nombre, période), extensions (noms), mots de passe
    (nombre) et politique de fusion (« Remplacer », « Garder », « Garder les deux ») ; cible (profils `ask` et `deny`,
    « Nouveau profil « Chrome — Personnel » » par défaut ; aucun profil `allow` proposé) ; textes du §5.9 et du §5.3 en
    clair ; 3) déroulé (progression, « Annuler ») ; 4) rapport (comptes, « Installer les extensions dans une fenêtre
    Chrome », extensions « à installer à la main ») ; aucune valeur affichée.
- [ ] **Step 1 : tests rouges** : `import_never_targets_allow` (cible `agents` → refus, rien écrit, aucun
  `Storage.setCookies`) ; `target_flipped_to_allow_refused` (cible `ask` passée `allow` entre revue et import → refus) ;
  `preview_reads_no_key` (double de `SourceKeys` jamais appelé à la revue) ; `run_reads_key_once` ;
  `new_profile_is_ask` (`new_profile_name` → profil `ask`, `created_by = human`) ; `preview_expires_10min` (horloge
  simulée) ; `one_import_at_a_time` ; `logins_filtered` (fixture : ligne « jamais », schéma 1, blob vide, `v20`, deux
  valides → deux lignes, un `app_bound`) ; `import_journal_has_no_sites` (`browser_imports.counts_json` sans aucun nom
  de site, `source` = `chrome/Default`) ; `import_end_to_end_fixture` (profil Chrome factice complet sous un `HOME` de
  test → cookies écrits par CDP, historique en base, extensions listées, mots de passe dans le coffre de test,
  rapport exact) ; app `review_shows_counts_not_values` ; `review_offers_no_allow_target`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 import_never_targets target_flipped preview_reads_no_key run_reads_key new_profile_is_ask
  preview_expires one_import logins_filtered import_journal import_end_to_end review_shows review_offers` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « import : revue, déroulé vers un profil ask ou deny, mots de passe de Chromium, journal ».

### Task 8 : coffre — format, scellés à données associées, écriture atomique, plusieurs coffres (voie V)

**Files :** Create `crates/nyris-daemon/src/secrets/{mod.rs,seal.rs,vault.rs}`,
`crates/nyris-daemon/tests/browser_vault.rs` ; Modify `crates/nyris-daemon/{Cargo.toml,src/lib.rs,src/db/browser.rs}`
; Test : `#[cfg(test)]` de `seal.rs`, `vault.rs`, `tests/browser_vault.rs`.

**Interfaces :**
- Consumes : `aes-gcm`, `getrandom`, `zeroize`, `base64`, `serde_json`, `private::{dir, open}` (J0),
  `browser_profiles.vault_id` (J12a ; `invalid_argument` de J12a sur `set_access allow` d'un profil à coffre),
  `MasterKeyStore` (tâche 9 ; ici un double en mémoire).
- Produces :
  - `seal.rs` : `pub(crate) const NONCE_LEN: usize = 12; pub(crate) const TAG_LEN: usize = 16;` ; `pub(crate) enum Kind
    { Index, Password, Note }` ; `pub(crate) fn aad(vault_id: &str, entry_id: &str, kind: Kind) -> Vec<u8>` (pur, écart
    2 : `b"nyris-vault-v1\0" ‖ vault_id ‖ b"\0" ‖ entry_id ‖ b"\0" ‖ ("index" | "password" | "note")` ; identifiant
    contenant `\0` → refus) ; `pub(crate) fn seal(key: &MasterKey, aad: &[u8], plain: &[u8]) -> String` (nonce
    aléatoire de 96 bits par `getrandom`, base64(nonce ‖ chiffré ‖ étiquette)) ; `pub(crate) fn open(key, aad, sealed:
    &str) -> Result<Zeroizing<Vec<u8>>, SealError>` ; `pub(crate) struct MasterKey(Zeroizing<[u8; 32]>)` (jamais
    `Debug`, jamais `Serialize`) ; **vecteur factice** : clé = 32 octets `0x42`, nonce = `0x10…0x1b`, `aad("common",
    "e-1", Password)` = `nyris-vault-v1\0common\0e-1\0password`, clair `factice-motdepasse` → nonce ‖ chiffré ‖ étiquette
    = `101112131415161718191a1b3498cadcc6695a08cbf028a2194320ac7087f1ef3147765e756b57ea8d28c66d83ab` ;
  - `vault.rs` (`daemon::secrets::vault` ; en-tête : `browser-password-vault-file.ts` d'Orca) : fichier
    `<NYRIS_HOME>/secrets/vaults/<vault_id>.vault` (dossier 0700, fichier 0600), JSON `{ "version": 1, "index":
    <scellé>, "passwords": { <entry_id>: <scellé> }, "notes": { <entry_id>: <scellé> } }` ; index scellé = JSON `{
    "name": "<nom du coffre>", "entries": [{ "id", "origin", "username", "created_at_ms", "updated_at_ms",
    "last_used_at_ms" }], "never": [<origines>] }` ; `pub(crate) const COMMON: &str = "common"; pub(crate) const
    MAX_VAULTS: usize = 64; pub(crate) const MAX_ENTRIES: usize = 5000; pub(crate) const NOTE_MAX: usize = 4096;` ;
    `pub(crate) fn origin_of(url: &str) -> Option<String>` (pur, forme de `browser-password-origin.ts` : `http` ou
    `https` seulement, `scheme://hôte[:port]` en minuscules, hôte IDN en punycode, sans chemin, utilisateur ni
    fragment) ; `pub(crate) struct Vault` : `open(id, key) -> Result<Vault, v1::Error>` (fichier absent → coffre vide ;
    index illisible avec cette clé ou ces données associées → `vault_unavailable`) ; `entries(&self, origin:
    Option<&str>, query: &str) -> Vec<v1::VaultEntry>` (rien de descellé hors de l'index) ; `password(&self, entry_id)
    -> Result<Zeroizing<String>, v1::Error>` (**un seul** scellé ouvert) ; `note(…)` ; `save(&mut self, origin, username,
    password: &str, note: Option<&str>) -> Result<v1::VaultEntry, v1::Error>` (même origine et identifiant → mise à jour
    du mot de passe) ; `edit(…)` ; `delete(entry_id)` ; `never(origin, remove)` ; `merge(rows, policy) -> MergeCounts`
    (forme de `browser-password-import-merge.ts` : même origine et identifiant et même mot de passe → doublon ; mot de
    passe différent → `KEEP` garde, `REPLACE` remplace, `KEEP_BOTH` ajoute une entrée « <identifiant> (importé) » ; ligne
    sans origine `http(s)` ou sans mot de passe → invalide) ; `write(&self)` (écriture atomique : `.<id>.vault.tmp-<rand>`
    0600 en `O_CREAT | O_EXCL`, écrit, `fsync`, `rename`, `fsync` du dossier) ; `pub(crate) struct Vaults` (dans
    `State`) : coffres ouverts gardés en mémoire avec leur clé ; `list() -> Vec<v1::VaultInfo>` ; `create(name)`,
    `rename`, `delete` (fichier et clé du magasin retirés ; profils associés dissociés) ; `assign(profile_id, vault_id)`
    (humain ; profil `ask` ou `deny` seulement, sinon `invalid_argument` (R32) ; vide = dissocier) ; `vault_for_profile(
    profile_id) -> Option<String>` (le coffre du profil, sinon « Commun » pour un profil `ask`/`deny`, `None` pour
    `allow`) ;
  - ops 30–33, 37–39 et 41 (parties sans réauthentification) branchées dans `passwords::dispatch` (tâche 10 pour les
    offres) : `vault_list`, `vault_save { manual }`, `vault_edit`, `vault_delete`, `vault_never`, `vault_manage { create,
    rename, delete, assign }` ; `BrowserChanged.vault_changed` à chaque écriture.
- [ ] **Step 1 : tests rouges** : `aad_encoding` (octets exacts ; `\0` dans un identifiant → refus) ;
  `seal_vector_factice` (descellé du vecteur → `factice-motdepasse`) ; `seal_roundtrip_random_nonce` (deux scellés du
  même clair diffèrent) ; `swapped_seals_refused` (deux entrées : leurs scellés échangés dans le fichier → `password`
  des deux → `vault_unavailable`) ; `index_from_other_vault_refused` (index du coffre `a` copié dans `b` → refus) ;
  `note_vs_password_kind_bound` (scellé de note posé en mot de passe → refus) ; `wrong_key_refused` ;
  `unseal_one_entry_only` (compteur d'ouvertures : `password(e1)` ouvre un scellé) ; `origin_rules` (`https://A.test/x?y`
  → `https://a.test` ; `android://…`, `ftp://…` → `None` ; port gardé) ; `atomic_write_crash` (échec simulé entre
  l'écriture et le `rename` → ancien fichier intact) ; `vault_file_modes` (0700, 0600) ; `merge_policies` (doublon,
  conflit × trois politiques, invalides) ; `assign_refuses_allow_profile` ; `vault_never_list` ; `no_password_in_db`
  (après des enregistrements : `SELECT` de toutes les tables texte de la base → aucun `factice-motdepasse`).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -- --test-threads=3
  aad_encoding seal_ swapped_seals index_from_other note_vs_password wrong_key_refused unseal_one origin_rules
  atomic_write vault_file_modes merge_policies assign_refuses vault_never_list no_password_in_db` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « secrets : coffre chiffré, un scellé par entrée, données associées, plusieurs coffres ».

### Task 9 : clé maîtresse dans le magasin du système (`Vault` de J10e) ; rotation ; Mise en place (voie V)

**Réconciliation (2026-12-28, spec §11).** La clé maîtresse ne va plus au magasin par `security-framework`, DPAPI ou
`oo7` : `MasterKeyStore` a **une** implémentation système, `VaultKeyStore`, qui appelle `vault::Vault` de J10e
(`keyring-core`, service `dev.nyris.app`, nom `browser/<vault_id>` puis `browser/<vault_id>.next`, clé encodée en
base64, ligne `vault_entries` `{ kind: key, owner: browser }`) sans repli fichier. **Cette tâche pose `pub(crate) enum Fallback { File, Refuse }`
sur `Vault` (J10e)** : `put`, `get`, `delete` gagnent un argument `Fallback` ; `File` est le comportement de J10e (sources
de tickets), `Refuse` rend `vault_unavailable` au lieu d'écrire un fichier ; J12e est le premier de la chaîne à en avoir
besoin (tour 2 de la réconciliation), J13a et J14d le réutilisent. `keyring-core` et ses magasins couvrent macOS,
Windows (Gestionnaire d'identifiants) et Linux (Secret Service) : il n'y a ni DPAPI, ni `oo7`, ni fichier `.key.dpapi`
pour la clé maîtresse. `security-framework`, `oo7` et `windows` restent pour `keys.rs` (clés des navigateurs sources).

**Files :** Create `crates/nyris-daemon/src/secrets/keystore.rs` ; Modify `crates/nyris-daemon/{Cargo.toml,
src/secrets/{mod.rs,vault.rs},src/vault/{mod.rs,store.rs},src/trackers/{sources.rs,linear.rs,jira.rs},src/link/mod.rs}`
(appelants de `Vault::put/get/delete` : sources de tickets de J10e et `KeyringOps` délégué de J11a2 T3, qui passent
`Fallback::File`), `crates/nyris-app/src/setup_guide.rs` (une source enregistrée) ; Test : `#[cfg(test)]`
de `keystore.rs`, `tests/browser_vault.rs`, CI par OS (`live-engines`).

**Interfaces :**
- Consumes : `MasterKey`, `Vault`, `Vaults` (tâche 8), `vault::Vault`, `db::vault` (J10e T2), `getrandom`, `SetupSource`, `register` (J12b T14).
- Produces (`keystore.rs`) :
  - `pub(crate) trait MasterKeyStore: Send + Sync { fn name(&self) -> &'static str; fn available(&self) -> Result<(),
    String>; fn load(&self, vault_id: &str) -> Result<Option<MasterKey>, StoreError>; fn store(&self, vault_id: &str,
    key: &MasterKey) -> Result<(), StoreError>; fn delete(&self, vault_id: &str) -> Result<(), StoreError>; }` ;
  - `VaultKeyStore` (seule implémentation système) : `vault.put(&format!("browser/{vault_id}"), base64(clé),
    Fallback::Refuse)`, `get`, `delete` par `vault::Vault` de J10e (service `dev.nyris.app`, magasin du système choisi par
    `keyring-core` : Trousseau de connexion sous macOS, Gestionnaire d'identifiants sous Windows, Secret Service sous
    Linux) ; magasin absent (`NoDefaultStore`, Linux sans Secret Service) → `available()` rend `Err` : **coffre
    désactivé**, `vault_unavailable` (« Aucun magasin de secrets : installez et démarrez GNOME Keyring ou KWallet ») ;
    **jamais de clé dans un fichier** ;
  - `pub(crate) fn system_store() -> Box<dyn MasterKeyStore>` ; clé neuve : 256 bits de `getrandom` à la création du
    coffre ; clé chargée une fois puis gardée en mémoire (`Zeroizing`) jusqu'à l'arrêt du démon ;
  - rotation (op `vault_manage.rotate_key`, réauthentification exigée, tâche 12) : nouvelle clé rangée sous le compte
    `<vault_id>.next` ; coffre entier descellé puis rescellé sous la nouvelle clé, écrit atomiquement ; puis `<vault_id>`
    remplacé et `.next` retiré ; à l'ouverture, `<vault_id>` qui échoue et `.next` qui réussit → rotation terminée
    (reprise après plantage) ;
  - op `vault_status` → `VaultStoreStatus` ; source « Mise en place » (J12b `register`) : ligne « Magasin de secrets du
    coffre » (macOS « Trousseau », Windows « Gestionnaire d'identifiants », Linux « Secret Service » ou rouge avec la
    commande `sudo apt install gnome-keyring` et le texte « ou KWallet »).
- [ ] **Step 1 : tests rouges** : `missing_store_disables_vault` (double `available() = Err` → `vault_list`
  `vault_unavailable`, aucun fichier `.vault` ni `.key*` créé) ; `no_store_no_key_file` (après création et rotation
  avec le double en mémoire : aucun fichier sous `secrets/` ne contient les 32 octets de la clé, ni en clair ni en
  base64) ; `wrong_key_vault_unavailable` (clé du magasin remplacée → `vault_unavailable`, fichier intact) ;
  `rotation_reseals_all` ; `rotation_resumes_after_crash` (plantage simulé après l'écriture du fichier → ouverture par
  `.next`, puis compte normal) ; `key_loaded_once` (compteur du double : une lecture pour dix opérations) ;
  `setup_vault_line` (app : trois états, texte exact) ; CI par OS (`live-engines`) : `keychain_store_ci` (macOS,
  trousseau de test dans `$TMPDIR`), `credential_manager_store_ci` (Windows : Gestionnaire d'identifiants par `Vault`, élément lié au
  `vault_id` : un autre `vault_id` → refus), `secret_service_store_ci` (Linux, service de test de la CI).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 missing_store no_store_no_key wrong_key_vault rotation_ key_loaded_once setup_vault_line` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; séries CI par OS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « secrets : clé maîtresse par le coffre du système (keyring-core), rotation ».

### Task 10 : détection, proposition d'enregistrement, « Jamais », clés d'accès (voie V)

**Files :** Create `crates/nyris-daemon/src/browser/passwords/{mod.rs,detect.rs,offers.rs,webauthn.rs}`,
`crates/nyris-app/src/browser/passwords.rs` ; Modify `crates/nyris-daemon/src/{browser/tabs.rs,server.rs}`,
`crates/nyris-app/src/browser/leaf.rs` (un appel) ; Test : `#[cfg(test)]` des cinq, `tests/browser_vault.rs` (faux
Chrome).

**Interfaces :**
- Consumes : création d'un onglet (`tabs.rs`, J12a : scripts posés avant la première navigation), `Cdp::{call,
  subscribe}` (`Runtime.bindingCalled`), `Views::emit` (J12b), `Vaults`, `vault_for_profile`, `origin_of` (tâche 8),
  `browser_profiles.agent_access` (J12a).
- Produces :
  - `detect.rs` : **script du gestionnaire**, fixe (constante du code ; en-tête : `browser-password-login-tracker.ts`
    et `browser-password-save-decision.ts` d'Orca pour la forme), posé seulement sur les onglets des profils `ask` et
    `deny` (R32) : `Page.addScriptToEvaluateOnNewDocument { source, worldName: "nyris-passwords", runImmediately: true }`
    et `Runtime.addBinding { name: "__nyrisPw", executionContextName: "nyris-passwords" }` ; il relève les formulaires à champ mot de passe, l'envoi (`submit`, ou navigation qui suit un clic
      sur le bouton du formulaire), et appelle la liaison avec `{ "kind": "submit", "origin", "username", "password" }`
      (identifiant : champ `autocomplete="username"`, sinon dernier champ texte ou courriel avant le mot de passe) ;
  - `pub(crate) fn parse_binding(payload: &str) -> Option<SubmitEvent>` (pur : JSON ≤ 8 Kio, champs attendus seulement,
    `password` en `Zeroizing<String>` ; tout autre forme → `None`) ; l'origine retenue est celle du **cadre** relevée
    par le démon (`frameId` → URL du cadre), jamais celle que dit le script ;
  - `offers.rs` : `pub(crate) const OFFER_TTL: Duration = Duration::from_secs(60);` ; `pub(crate) struct Offers` (en
    mémoire seulement : `offer_id` → `{ tab_id, vault_id, origin, username, password: Zeroizing<String>, expires }` ;
    effacé à l'expiration, au choix, à la fermeture de l'onglet) ; règle : origine dans `never` → rien ; même origine,
    même identifiant, même mot de passe → rien ; mot de passe différent → offre `update` ; sinon offre ; événement
    `password_offer { offer_id, origin, username, update, vault_id }` (**sans mot de passe**) adressé aux vues de
    l'onglet ; ops `vault_save { offer_id }` (enregistre, efface l'offre), `vault_never { offer_id }` (origine ajoutée à
    `never`), `vault_offer_later` (offre effacée) ; offre expirée → `not_found` ;
  - `webauthn.rs` (§5.11, écart 5) : enveloppe **du monde principal** (script fixe sans `worldName`) de
    `navigator.credentials.create` et `get` qui appelle la liaison `__nyrisWebAuthn` avec `{ "op": "create" | "get" }`
    puis laisse l'appel suivre son cours (rien bloqué) ; le domaine CDP `WebAuthn` n'est **jamais** activé par ce chemin
    (l'authentificateur virtuel reste l'outil d'agent `set credentials` de J12c) ; une fois par 5 s et par onglet →
    `webauthn { origin, op }` ;
  - app `passwords.rs` : barre de proposition sous la barre d'adresse « Enregistrer le mot de passe pour <site> ? »
    (« Enregistrer », « Jamais pour ce site », « Plus tard » ; « Mettre à jour le mot de passe… » si `update`) ; **ne
    prend jamais le focus** ; Tab l'atteint ; bandeau de clé d'accès « Cette page demande une clé — Ouvrir dans une
    fenêtre Chrome » (op `detach` de J12b, carte R23).
- [ ] **Step 1 : tests rouges** : `manager_script_ask_deny_only` (`nyris-passwords` absent d'un profil `allow`) ; `binding_parse_strict`
  (charge de 9 Kio, champs en trop, types faux → `None`) ; `origin_from_frame_not_script` (script qui ment sur
  l'origine → origine du cadre) ; `offer_event_has_no_password` (événement reçu par la vue : aucun champ ne vaut
  `factice-motdepasse` ; `Debug` de l'événement non plus) ; `offer_expires_60s` (horloge simulée → `vault_save` →
  `not_found`, mot de passe effacé de la mémoire : `Offers` vide) ; `save_from_offer` ; `never_suppresses_offers` ;
  `same_password_no_offer` ; `update_offer_on_change` ; `webauthn_banner_rate_limited` (dix appels en 1 s → un
  événement) ; `webauthn_domain_never_enabled` (journal du faux Chrome sans `WebAuthn.enable`) ; app
  `offer_bar_no_focus` (terminal focalisé, offre arrivée → focus inchangé) ; `offer_bar_texts`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 manager_script binding_parse origin_from_frame offer_event_has_no offer_expires
  save_from_offer never_suppresses same_password update_offer webauthn_ offer_bar` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « mots de passe : détection, proposition sans mot de passe dans l'événement, clés d'accès ».

### Task 11 : remplissage, accords d'agents qui tombent, rechargement ; masquage de J12c vérifié (R32) (voie V)

**Files :** Create `crates/nyris-daemon/src/browser/passwords/fill.rs` ; Modify
`crates/nyris-daemon/src/browser/passwords/mod.rs`, `crates/nyris-app/src/browser/passwords.rs` ; Test :
`#[cfg(test)]` de `fill.rs`, `tests/browser_vault.rs`.

**Interfaces :**
- Consumes : `BrowserEditableFocus { backend_node_id, password_like, origin, form_username_node, form_password_node, x,
  y, w, h }` (J12b), `Tabs::note_human_gesture` et l'instant de la dernière navigation humaine (J12a),
  `browser_tabs.agent_acted_ms` (J12a), `Grants::revoke_profile(profile_id, reason)` (J12a : « la prochaine carte du
  profil porte `detail` « Un mot de passe a été saisi dans ce profil » »), `Vault::password` (tâche 8), détecteur de
  `mask_body`, `is_secret_field` (J12c `browser/agent/mask.rs`), script du gestionnaire (tâche 10), `Cdp::call`.
- Produces :
  - `fill.rs` : sur `editable_focus` d'un profil `ask` ou `deny` dont l'origine du cadre a des entrées → événement
    `fill_choices { origin, entries (id, identifiant), username_node, password_node, rect }` (aucun mot de passe) ; sur
    le **premier focus humain** (`password_like` et geste humain de moins de 2 s, `note_human_gesture`) d'un champ mot de
    passe d'un profil `ask` ou `deny` → `Grants::revoke_profile(profile_id, "password_focus")` et événement
    `agent_grants_revoked` (une fois par onglet et par navigation) ; op `vault_fill { tab_id, entry_id, username_node,
    password_node }` (`Desktop` ; profil `ask` ou `deny`, sinon `invalid_argument` (R32) ; origine du cadre de chaque
    nœud (`DOM.describeNode` → `frameId` → URL) **égale** à l'origine de l'entrée, sinon `browser_url_refused` ;
    `agent_acted_ms` postérieur à la dernière navigation humaine → `VaultFillResult { needs_reload: true }` sans rien
    remplir ; sinon : `DOM.focus`, valeur vidée par une expression fixe sur le nœud, `Input.insertText(identifiant)`,
    puis de même `Input.insertText(mot de passe)` dans le champ mot de passe ; le mot de passe descellé, envoyé, puis
    effacé ; `last_used_at_ms` mis à jour ; `Grants::revoke_profile(profile_id, "password_fill")` ; `filled: true`) ;
  - masquage des corps (R32, tous les profils, `allow` compris) : **celui de J12c** (`mask_body` dans `network`,
    `capture`, `intercept`, même avec `--show-secrets`) ; J12e ne le refait pas (écart 9) et vérifie qu'il tient quand
    le script du gestionnaire tourne dans la page (le script ne change ni le DOM ni les requêtes) ;
  - app : liste GPUI sous le champ (identifiants seulement), clavier (↑, ↓, Entrée, Échap) ; choix → `vault_fill` ;
    `needs_reload` → dialogue « Recharger la page — un agent y a exécuté du code » (« Recharger », « Annuler ») puis
    `BrowserTabNavigate { reload }` (J12a) ; toast « Les accords d'agents sur ce profil sont retirés » à
    `agent_grants_revoked`.
- [ ] **Step 1 : tests rouges** : `fill_inserts_without_app` (faux Chrome : deux `Input.insertText` reçus ; aucune
  trame vers l'app ne contient `factice-motdepasse` : enregistreur de trames de la connexion de test) ;
  `fill_refused_on_allow` ; `fill_origin_must_match` (nœud d'un `iframe` d'une autre origine → `browser_url_refused`) ;
  `fill_needs_reload_after_agent` (`agent_acted_ms` après la dernière navigation humaine → `needs_reload`, aucun
  `insertText`) ; `password_fill_revokes_agent_grants` (accord de profil d'une session d'agent, remplissage → la ligne
  `browser_profile_grants` disparaît ; la commande suivante de l'agent → sortie 3 avec une carte dont `detail` = « Un
  mot de passe a été saisi dans ce profil ») ; `password_focus_revokes_agent_grants` (focus humain d'un champ mot de
  passe → mêmes effets ; focus posé par un agent → rien) ; `fill_choices_have_no_password` ;
  `masking_holds_with_manager` (profil `ask` avec le script du gestionnaire et accord d'agent, formulaire de connexion
  de la page du test envoyé puis enregistré par une offre → `network`, `capture` et `intercept list` de l'agent ne
  rendent jamais `factice-motdepasse` ; même chose sur un profil `allow` ; `password_never_in_network_body` de J12c
  reste vert).
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 fill_ password_fill_revokes password_focus_revokes masking_holds_with_manager` → FAIL.
- [ ] **Step 3 : implémenter.**
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon.
- [ ] **Step 5 : commit** « mots de passe : remplissage par le démon, accords retirés, rechargement (R32) ».

### Task 12 : réauthentification dans l'app, page « Mots de passe », voir, copier, CSV (voie V)

**Files :** Create `crates/nyris-app/src/{reauth.rs,settings_window/passwords.rs}`,
`crates/nyris-daemon/src/browser/passwords/csv.rs` ; Modify `crates/nyris-app/{Cargo.toml,src/settings_window/mod.rs,
src/commands.rs}`, `crates/nyris-daemon/src/browser/passwords/mod.rs` ; Test : `#[cfg(test)]` de `reauth.rs`,
`passwords.rs`, `csv.rs`, `tests/browser_vault.rs`.

**Interfaces :**
- Consumes : `Vault`, `Vaults` (tâche 8), `keystore` (tâche 9), `logins.rs` (tâche 7, pour « Importer de Chrome… » depuis
  la page), `FileRef`, `write_allowed`, `FileWritten` (J9a), `objc2-local-authentication` (macOS),
  `windows` 0.62.2 (`Security::Credentials::UI::UserConsentVerifier`, interop `IUserConsentVerifierInterop`),
  `raw-window-handle` 0.6.2, presse-papiers de gpui.
- Produces :
  - `reauth.rs` (app ; en-tête : `browser-password-reauth.ts` d'Orca) : `pub(crate) const REAUTH_VALIDITY: Duration =
    Duration::from_secs(300);` ; `pub(crate) enum Reauth { Verified { at_ms: i64 }, Unavailable, Cancelled }` ;
    `pub(crate) async fn verify(reason: &str, window: &Window, cx: &mut AsyncApp) -> Reauth` : succès de moins de 5 min
    réutilisé ; macOS `LAContext` `evaluatePolicy(LAPolicyDeviceOwnerAuthentication, reason)` (Touch ID, mot de passe de
    session en repli) ; Windows `IUserConsentVerifierInterop::RequestVerificationForWindowAsync(hwnd, message)` sur le
    `HWND` de la fenêtre (`raw-window-handle`), résultat `Verified` seulement ; Linux `Unavailable` (la page dit « Aucune
    vérification : verrouillez votre session », et l'app envoie l'instant courant : limite écrite du §5.10) ; aucune API
    TCC (R7 : `LocalAuthentication` n'en est pas une) ;
  - démon : ops `vault_reveal`, `vault_copy`, `vault_export_csv`, `vault_manage.rotate_key` : `Desktop` **et**
    `reauth_at_ms` dans `[now − 300 000, now + 5 000]`, sinon `confirmation_required` « reauthentication required »
    (écart 8) ; `vault_reveal` → `VaultSecret` (mot de passe ou note) ; `vault_copy` → `VaultSecret` (le démon n'a pas
    le presse-papiers de la session) ; **ces réponses, `vault_save { manual }` et `vault_edit` sont les seules trames qui
    portent un mot de passe** ;
  - `csv.rs` (démon ; en-tête : `browser-password-csv-import.ts` d'Orca) : `pub(crate) const CSV_MAX_BYTES: u64 = 1 <<
    20; pub(crate) const CSV_MAX_ROWS: usize = 3000; pub(crate) const URL_MAX: usize = 2048; pub(crate) const FIELD_MAX:
    usize = 1000;` ; `pub(crate) fn parse(text: &str) -> Result<Vec<CsvRow>, CsvError>` (pur, RFC 4180 écrit à la main :
    champs entre guillemets, guillemets doublés, retours à la ligne dans un champ, CRLF ou LF, BOM retiré ; en-tête au
    format de Chrome `name,url,username,password,note`, sans casse, colonnes dans tout ordre, `note` facultative ;
    autre en-tête → `invalid_argument` « format de Chrome attendu (name,url,username,password,note) » ; guillemet non
    fermé → erreur ; ligne trop longue → comptée invalide) ; op `vault_import_csv { path, merge, dry_run, delete_file }`
    (`Desktop` ; chemin absolu choisi par l'humain dans le dialogue du système ; fichier ordinaire ≤ 1 Mio, lu en
    mémoire, **jamais copié** ; `dry_run` → comptes seulement ; sinon `merge` ; `delete_file` → fichier supprimé après
    un import réussi) → `VaultCsvReport` ; `pub(crate) fn write(entries: …) -> Zeroizing<String>` (en-tête de Chrome,
    guillemets RFC 4180) ; op `vault_export_csv { to, reauth_at_ms }` → écrit par la garde de J9a (`write_allowed` ;
    chemin hors espace accepté pour `Desktop`, règle `files.write_outside`), fichier 0600 → `FileWritten` ;
  - app `settings_window/passwords.rs` (Réglages > Mots de passe ; palette « Mots de passe ») : choix du coffre
    (« Commun », coffres des profils), liste (site, identifiant, date), recherche, modifier, supprimer (confirmation),
    note ; « Voir » (icône `eye`) et « Copier » derrière `reauth::verify` ; mot de passe montré masqué par défaut, révélé
    30 s puis remasqué ; copie : `cx.write_to_clipboard`, empreinte SHA-256 du texte gardée, **30 s** après, si le
    presse-papiers a encore cette empreinte → effacé ; « Importer un CSV… » (revue `dry_run`, politique de fusion, case
    « Supprimer le fichier CSV après l'import ») ; « Importer de Chrome… » (ouvre la revue de la tâche 7, catégorie mots
    de passe seule) ; « Exporter en CSV… » (réauthentification, dialogue d'enregistrement, avertissement « Ce fichier
    contiendra vos mots de passe en clair ») ; « Changer la clé » (réauthentification) ; état du magasin ; profils
    associés (`vault_manage.assign`, profils `ask` et `deny` seulement).
- [ ] **Step 1 : tests rouges** : démon `reveal_needs_fresh_reauth` (`reauth_at_ms` absent, vieux de 301 s, dans le
  futur de 10 s → `confirmation_required` ; frais → valeur) ; `copy_returns_secret_desktop_only` ; `csv_rfc4180_cases`
  (guillemets doublés, saut de ligne dans un champ, CRLF, BOM, colonnes permutées, `note` absente) ;
  `csv_other_header_refused` (en-tête de Bitwarden → message exact) ; `csv_bounds` (1 Mio + 1 octet ; 3 001 lignes ;
  URL de 2 049 caractères → invalide) ; `csv_unclosed_quote_fails` ; `csv_duplicates_and_merge` ;
  `csv_file_never_copied` (aucun fichier créé sous `NYRIS_HOME` pendant l'import) ; `csv_delete_after_import` ;
  `export_csv_roundtrip` (export puis `parse` → mêmes lignes ; fichier 0600) ; `export_needs_reauth` ; app
  `reauth_cache_5min` (horloge simulée) ; `reauth_linux_unavailable_text` ; `clipboard_cleared_after_30s` (presse-papiers
  de test inchangé à 30 s → vidé) ; `clipboard_kept_if_changed` ; `password_page_masks_by_default`.
- [ ] **Step 2 :** `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 -p nyris-daemon -p nyris-app --
  --test-threads=3 reveal_needs copy_returns csv_ export_csv export_needs reauth_ clipboard_ password_page` → FAIL.
- [ ] **Step 3 : implémenter** ; relever la feature du crate `windows` où vit `IUserConsentVerifierInterop` (écart 11) ;
  `objc2-local-authentication` ajouté (version de l'en-tête), licence contrôlée.
- [ ] **Step 4 :** → PASS ; portes ; porte Windows du démon ; clippy de l'app pour Windows (même faux compilateur C,
  `-p nyris-app` si gpui le permet, sinon noté au rapport et laissé à la CI Windows).
- [ ] **Step 5 : commit** « mots de passe : réauthentification dans l'app, page Mots de passe, CSV ».

### Task 13 : bout en bout, journaux sans secret, notices, `features.md`, report vers J14 (seule)

**Files :** Create `crates/nyris-daemon/tests/browser_data_e2e.rs` ; Modify `crates/nyris-daemon/tests/browser_live.rs`,
`THIRD_PARTY_NOTICES.md`, `docs/features.md` ; Test : `tests/browser_data_e2e.rs`, suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - `import_and_vault_end_to_end` (démon réel, faux Chrome, `HOME` de test avec un profil Chrome factice complet,
    doubles de `SourceKeys` et `MasterKeyStore`) : `import_scan` → Chrome ; `import_preview` → comptes, `v20` comptés ;
    `import_run` vers « Chrome — Personnel » (neuf, `ask`) → cookies par `Storage.setCookies`, historique, mots de passe
    dans le coffre « Commun » ; page du test avec un formulaire → `password_offer` (sans mot de passe) →
    `vault_save { offer_id }` ; agent avec accord sur le profil → remplissage par l'humain → accord retiré, commande de
    l'agent → sortie 3, carte « Un mot de passe a été saisi dans ce profil » ; `vault_reveal` sans réauthentification →
    refus ; avec → valeur ;
  - `no_secret_in_logs` (abonné `tracing` de test pendant tout le scénario, journaux du démon au niveau `trace` : aucune
    ligne ne contient `factice-motdepasse`, `factice-cookie`, `factice-safe-storage`, `factice-secret-service`, un nom
    de site importé, ni les 32 octets d'une clé, en clair ou en base64) ; `vault_never_logged` (même règle sur le seul
    chemin du coffre, avec un `vault_edit` et un `vault_copy`) ; `vault_no_agent_path` repris sur le démon de bout en
    bout (CLI d'agent : aucune commande n'atteint le coffre) ;
  - live (`live-engines`, Chrome réel) : `import_cookies_live` (cookies factices importés puis `document.cookie` lu par
    la page du test sur `http://exemple.localhost:<port>` → présents ; cookie `HttpOnly` absent de `document.cookie`
    mais envoyé au serveur du test) ; `password_offer_live` (formulaire réel soumis → offre ; profil `allow` → aucune) ;
  - `THIRD_PARTY_NOTICES.md` : section Orca (MIT, `aa011193`) : sources de cookies, clés, déchiffrement, temps 1601,
    chemins, instantané, historique, extensions, DPAPI de `Local State`, coffre (format), réauthentification (5 min),
    CSV (bornes), import de `Login Data`, fusion, origine ; crates neufs `aes-gcm`, `sha1`, `objc2-local-authentication`
    (licences) ;
  - `docs/features.md` : lignes de la section « Lignes de docs/features.md » ; ligne de report Firefox et Safari dans
    `### Reporté de J12 (spec J12 §8)` de la section J14.
- [ ] **Step 1 :** écrire les tests de bout en bout → FAIL avant le dernier branchement s'il manque un fil ; corriger la
  tâche en cause, pas le test.
- [ ] **Step 2 :** notices, `features.md`, ligne de report.
- [ ] **Step 3 : suite complète une fois** : `nice -n 10 cargo build -j 3 -p nyris-daemon -p nyris-pty-host`, puis
  `NYRIS_REQUIRE_DAEMON_TESTS=1 nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, `nice -n 10 cargo clippy
  -j 3 --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, porte Windows du démon → verts ; séries CI
  par OS (`live-engines`, `--test-threads=1`) : trousseau de test, DPAPI, Secret Service de test, Chrome réel.
- [ ] **Step 4 : commit** « J12e : bout en bout, journaux sans secret, notices, features.md, report Firefox et Safari ».

**Vérification manuelle (propriétaire, non faite par les agents, sur une machine et des comptes de test, rien écrit
dans le dépôt) :** macOS : import depuis un Chrome de test → **invite du trousseau** « Nyris veut utiliser
« Chrome Safe Storage » » ; refus → message clair, rien importé ; **Touch ID** au « Voir le mot de passe » puis aucune
invite pendant 5 min ; première ouverture du coffre après une mise à jour du démon → une invite (R6) ; Windows : import
depuis Edge fermé (DPAPI) et depuis Chrome récent (cookies `v20` comptés « protégés par Chrome ») ; Windows Hello au
« Voir » ; Linux GNOME et KDE : Secret Service et KWallet ; un formulaire réel enregistré puis rempli ; une clé de
sécurité USB dans la fenêtre détachée.

## Reports et règles pour les plans suivants

| Sujet | Plan |
|---|---|
| Import des cookies, de l'historique et des mots de passe de Firefox et de Safari (report écrit, §8) | J14 |
| Reprise de `daemon::secrets` (`seal`, `vault`, `keystore`) pour le coffre général de J14 ; migration du fichier si le format change (R6) | J14 |
| Signature Developer ID : invites du trousseau stables d'une version à l'autre (§10 Q1) | J14 |
| Proposition et remplissage depuis le téléphone (preuve humaine de J11 §5.10) : hors v1 tant que la spec ne le prévoit pas | — |

## Self-review

- **Couverture de la spec** : §5.9 Geste humain, R29 → 1 ; Sources (Chrome, Edge, Vivaldi, Brave, Chromium, `Local
  State`) → 2 ; Cible `ask`/`deny`, nouveau profil → 7 ; Revue avant écriture et textes → 7 ; Cookies : copie,
  `-journal`, verrou Windows → 2 ; `meta.version` ≥ 24, conversions → 3, 5 ; macOS, Linux (`v10`, `v11`, KWallet,
  `v12`), Windows (DPAPI, GCM), `v20` et R31 → 3, 4 ; écriture par CDP, `zeroize`, journaux de comptes → 5 ;
  Historique → 6 ; Extensions (aucun code copié, Web Store dans la fenêtre détachée, « à la main ») → 6, 7 ; Journal
  d'import → 7. §5.10 Coffre (fichier, clé, magasins, pas de clé en clair) → 8, 9 ; plusieurs coffres, format, données
  associées, écriture atomique, « Changer la clé » → 8, 9 ; R32 → 10 (gestionnaire hors `allow`), 11 (remplissage,
  accords, rechargement, corps) ; Détection et proposition → 10 ; Remplir → 11 ; Voir, copier, modifier,
  réauthentification, 30 s → 12 ; Import (Chromium → 7 ; CSV → 12) ; Export → 12 ; Agents → 1, 13 ; corps masqués →
  J12c (vérifié en 11). §5.11 Web Store, R34,
  panneau latéral, action d'extension → 6 ; clés d'accès → 10 ; identité → J12a. §5.21 ligne du coffre → 9. §5.31 →
  1, 8, 9, 11, 13. §6 : vecteurs → 3, 8 ; CSV → 12 ; `import_human_only` → 1 ; `import_never_targets_allow` → 7 ;
  `vault_no_agent_path` → 1, 13 ; `vault_never_logged`, `no_secret_in_logs` → 13 ; `password_fill_revokes_agent_grants`
  → 11 ; `password_never_in_network_body` → J12c, repris par `masking_holds_with_manager` en 11 ; `headless_extensions_load` → 6. §8 report Firefox, Safari → 13. Hors
  plan et nommés : profils, `agent_access`, `Preferences` sans gestionnaire de Chrome (J12a) ; fenêtre détachée et sa
  carte (J12b) ; `network`, `capture`, `intercept`, `extension list|reload`, `set credentials` (J12c).
- **Types** : produits ici : `BrowserData`, `BrowserDataResult` et leurs messages (T1) ; `SourceBrowser`, `SOURCES`,
  `Snapshot` (T2) ; `KeySet`, `Decrypted`, `decrypt_cookie`, `decrypt_value` (T3), repris en T5, T7 ; `SourceKeys` (T4) ;
  `Imports` (T7) ; `seal::{aad, seal, open}`, `MasterKey`, `Vault`, `Vaults`, `origin_of`, `merge` (T8) ;
  `MasterKeyStore` (T9) ; `Offers`, script de `detect.rs` (T10) ;
  `reauth::verify` (T12) ; `daemon::secrets` repris par J14. Repris de J12a : `Engines::get`, `Cdp::browser_session`,
  `Tabs`, `Grants::revoke_profile`, `profiles::upsert`, `browser_imports`, `browser_profiles.vault_id`,
  `browser_tabs.agent_acted_ms`, `Db::history_*` ; de J12b : `require_desktop`, `Views::emit`, `BrowserEditableFocus`,
  op `detach`, `register` ; de J12c : `mask_body`, `is_secret_field`, rendus `network`, `capture`, `intercept`, envoi CLI
  de `cookie import|refresh|sources`. Numéros conformes à la table du §7
  (338, 163 ; `BrowserData.op` 1–5 et 30–42 ; `BrowserPageEvent.kind` 40–43 ; `BrowserChanged.kind` 50–51 ;
  `BrowserPage.op` 50–59 inutilisées).
- **Review Focus** : six lignes, chacune avec son test nommé (1 ; 7 ; 10, 11, 1, 13 ; 11 ; 8, 9 ; 2, 3).
- **Proportion** : messages et numéros, signatures, constantes (1 003, 1, `saltysalt`, IV, 24, 32, 60 s, 5 min, 30 s,
  bornes du CSV, 100 000, 200 000), vecteurs factices en hexadécimal, assertions ; aucun corps de fonction ; **13
  tâches**, nombre de la table du §7.
