# J11 — Relay, machines distantes et apps mobiles : conception

Date : 2026-12-28. **Remplace** `2026-12-24-j11-relay-distant-mobile-design.md` et les treize plans `2026-12-24-j11*.md`
(même sujet) : ceux-ci restent dans le dépôt comme trace, mais ne se construisent plus. **Le §15 (réponses au contrôle
de constructibilité) est normatif et l'emporte sur toute phrase antérieure qui le contredit.** Ce qui change, en bref : les
numéros du protocole sont ceux que le coordinateur a fixés (§3) ; les secrets vont dans le **trousseau du système**
(§5.2) ; les lignes que l'ancienne spec renvoyait à J14 alors qu'elles sont dans la section J11 de
`docs/features.md` (WSL, iPad, widgets, Live Activities, dictée, poursuite d'un fil sur une autre machine…) sont
construites ici (« on ne sort pas l'app en v1 avec des features en moins ») ; le cœur mobile n'utilise plus UniFFI
(MPL-2.0) mais une petite interface C écrite à la main (§4) ; quatorze sous-plans au lieu de treize (§10).

Spec parente : `2026-12-17-nyris-architecture-design.md` (§2 « télécommande mobile », non-objectif « backend hébergé »,
§5 « plusieurs démons, plusieurs machines », §6 protocole, poignée de main et modèle « appareil », §7 aucun secret en
clair, §8 `rustls`, §12 distribution sans compte Apple, §13 « Relay et mobile, cadré dès maintenant »). Specs voisines
dont J11 reprend les règles ou les reports : J2 (§4 pilote et observateurs du terminal, §8 commandes rapides
synchronisées, plafonds Linux), J3 (§5 emplacements `checkouts.host_id`, `setup_state`, `setup_method` : « J11 ajoute
des lignes, pas de colonnes » ; §8 « Exécuter sur », `environmentRecipes`, `scripts.initialize`, `scripts.refresh`), J4
(§5.12 stationnement, §8 machines dans la palette et la barre d'état, destination « Mobile » du rail), J5 (§8 PR entre
environnements, URL transférées), J6 (détection, notifications « app fermée », hibernation, présence, filtres par
machine, pression, dictée), J7 (`ChatSend.message_id`, flux de chat), J8 (§5.2 « qui répond », accès complet, sortie 3,
`--approve` ; §8 `serve`, `pair`, `auth`, `host`, `environment`, `--pairing-code`), J9 (§5.2 garde de chemin,
`files.write_outside` refusé à distance ; §8 Remote-SSH, copie entre hôtes, routage WSL), J10 (expéditeurs,
consentement, appel `curl` gardé, travailleurs sur une autre machine, activité). Les specs J10, J12, J13 et J14 sont
réécrites en parallèle de celle-ci : J11 ne s'appuie que sur ce que leurs versions du 2026-12-24 posent déjà, et le
dit à chaque fois (« J10 (version du 2026-12-24) »).

**Dépôt lu** (branche `main` à `788e0d1`, J0 à J5 fusionnés ; `j6a` à `a33a4a2` ; `j6b` et `j6c` n'existent pas encore
sur le dépôt distant) :
- `proto/nyris/v1/daemon.proto` : `Hello.auth` = `local_token` | `DeviceProof { device_id, signature }` (« réservé J11,
  refusé en J0 ») ; `ClientKind` `DESKTOP|CLI|MOBILE` ; `DeviceScope` `READ|CONTROL|ADMIN` ; message `Device`
  (`public_key` commenté « Ed25519 ») ; `Request` jusqu'à 84, `Response` jusqu'à 44, `Event` jusqu'à 13.
- `crates/nyris-daemon/src/server.rs` : `handshake()` refuse `DeviceProof` (`REJECT_REASON_UNSUPPORTED_AUTH`) ;
  `ClientCaps::from_hello` et `forwards()` filtrent les événements par capacité ; `mutates()` et la `WriteGate` ;
  `ConnHandle { tx, id, kind, caps }` ; `dispatch()` est un grand `match` sur `Method`.
- `crates/nyris-daemon/migrations/0001_init.sql` : tables `meta` et `devices` (`id`, `name`, `public_key`, `scopes`,
  `created_at_ms`, `revoked_at_ms`) ; `0006_projects.sql` : `checkouts (project_id, host_id, path, setup_state,
  setup_method, …)` avec `UNIQUE (project_id, host_id)` ; `0009_git.sql` : `daemon_settings (key, json)`.
- `crates/nyris-runtime/src/{endpoint.rs,client.rs,token.rs,paths.rs}` : trait `Stream` (`AsyncRead + AsyncWrite`),
  `Listener::accept() -> Box<dyn Stream>`, `client::connect(paths, kind)`, `Connection` (requêtes multiplexées,
  `events()`, `subscribe(stream_id)`), jeton local de 32 octets en fichier 0600.
- `crates/nyris-app/src/daemon_link.rs` : `Link`, entité globale **unique** de l'app vers **un** démon ;
  `sidebar/`, `status_bar.rs`, `palette/`, `commands.rs`, `settings.rs`, `terminal/quick_commands.rs` (clé racine
  `quick_commands` de `settings.json`) ; `crates/nyris-ui/src/zoom.rs` (`zoom::scaled(px, cx)`) et `tokens.rs`
  (`NyrisTokens`, `TAB_TONES`).
- `Cargo.lock` : `ring 0.17.14`, `rustls 0.23.49`, `hkdf 0.13.0`, `sha2`, `subtle`, `getrandom` déjà présents ;
  **absents** : `snow`, `tokio-tungstenite`, `keyring`, `qrcode`, `jni`.
- Plans J6 à J9 (`docs/superpowers/plans/2026-12-24-j{6,7,8,9}*.md`) : tables des numéros, pour les champs ajoutés à des
  messages partagés (§3).

**Code d'Orca lu** (clone hors du dépôt, commit `aa011193`, MIT, « Copyright (c) 2026 Lovecast Inc. ») :
`src/shared/remote-runtime/pairing/{device-key-proof,mobile-pairing-protocol-limits,mobile-device-label}.ts`
(preuves `orca-device-proof/v1\0<usage>\0<empreinte>`, limites des codes),
`src/shared/remote-runtime/paired-request-budget.ts`, `src/main/runtime/rpc/server/runtime-rpc-pairing-types.ts`
(port 6768), `src/main/runtime/terminal/layout/terminal-desktop-reclaim.ts` (taille tenue par le téléphone, retour au
bureau au plus tôt 5 s après, au plus tard 1 h), `src/main/runtime/mobile-cloud-relay/` (course des chemins de
contrôle décalée de 1,5 s), `src/main/runtime/push/`, `mobile/src/{transport,notifications}`, `src/main/wsl/`
(`discovery/`, `host-lifecycle/`, `networking/`, `orcad/`), `src/wsl-guest/wsl-agent-hook-relay.ts`, et, par
l'ancienne spec J11 qui les citait ligne à ligne, `src/main/ssh/system-transport/`, `src/shared/remote-runtime/e2ee/`,
`docs/site/content/docs/{remote-servers,mobile,ssh,ways-to-run}.mdx`. **T3Code n'a pas été lu** (absent de `.refs`) :
ses lignes sont conçues d'après le texte de `docs/features.md`.

**Aucun code GPL lu** : ni les crates `terminal`, `terminal_view`, `settings`, `workspace`, `editor`, `language`,
`project`, `git`, `git_ui`, `pane`, `remote`, `remote_server`, `rpc`, `collab` de Zed, ni Kitty, ni Ghostty. Aucune
donnée d'Orca ni d'agent lue sur la machine, aucun `~/.ssh`.

**Mode de décision.** Le propriétaire est absent et a délégué. Habitudes retenues : Orca tous les jours ; **il pilote
ses agents depuis son téléphone par le relais d'Orca**, donc aussi en 4G ; un worktree par tâche, beaucoup d'agents
Claude et Codex en parallèle ; Mac AZERTY ; pas de compte Apple Developer connu (architecture §12 : iOS par
SideStore, notifications par ntfy) ; plateforme du téléphone inconnue, donc **les deux apps sont de première
classe**. Chaque choix est noté `Ruling: <décision> — <pourquoi> — <coût si faux>` et relevé au §13 ; ce qui exige
vraiment le propriétaire est au §14, avec une recommandation, sans bloquer la suite. Le dépôt est public : aucune
adresse, aucun nom de machine ni compte du propriétaire n'apparaît ici ; les adresses d'exemple sont génériques
(`100.64.x.y`, `192.0.2.x`).

## 1. Intention

- **Piloter ses agents depuis son téléphone, partout.** Au bureau en Wi-Fi, dans le train en 4G : voir qui a besoin de
  lui, lire le terminal ou le chat d'un agent, répondre à une permission, lancer un agent, relire un diff, committer.
  Ce que le relais d'Orca lui donne aujourd'hui, **sans compte ni backend hébergé** : Tailscale, le réseau local, ou un
  relais qu'il héberge lui-même.
- **Une machine travaille, les autres regardent.** Un Mac mini, un serveur Linux, une VM ou une distribution WSL fait
  tourner les agents ; le portable et le téléphone s'y branchent. Les agents continuent quand le portable dort.
- **Chiffré de bout en bout, fermé par défaut.** Un relais ne voit que des octets chiffrés ; rien n'écoute le réseau
  sans qu'on l'ait demandé ; un appareil perdu se révoque en un geste et tombe dans la seconde.
- **Plusieurs machines dans une fenêtre.** La barre de gauche montre les projets de chaque machine ; on choisit où
  lancer un espace ; un coordinateur fait travailler un agent ailleurs.
- **Ce qui tourne ailleurs se comporte comme ce qui tourne ici.** Fichiers, git, terminaux et agents d'une machine
  distante passent par **son** démon (architecture §4) : l'app et les téléphones parlent le même protocole partout.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs.** À la fin de J11 :
1. **Le lien** : transport chiffré de bout en bout entre appareils et démons (Noise sur WebSocket), clés d'appareil non
   exportables, rejeu impossible, limites de débit, écoute fermée par défaut, secrets dans le trousseau du système
   (l. 625, 626).
2. **L'appairage** par QR, lien ou code collé, toujours confirmé sur l'hôte par un code à 6 chiffres ; liste des
   appareils, révocation immédiate ; « Partager cette machine » ; `nyris pair`, `nyris auth`, `--pairing-code`
   (l. 585, 586, 607, 621, 683).
3. **Le serveur** `nyris serve` et son service, Tailscale détecté, **relais auto-hébergeable** `nyris-relay`, bascule
   entre chemins direct et relayé, versions décalées (l. 573, 587, 588, 604, 614, 622, 624, 691–693, 696).
4. **Les notifications** du téléphone par UnifiedPush (Android) et ntfy (iOS), la présence, les filtres par machine,
   classer et reporter (l. 649, 675, 694).
5. **Plusieurs machines dans l'app** : registre des hôtes, barre de gauche par machine, « Exécuter sur »,
   répartition, instantanés hors ligne, routage, pression, taille tenue par un téléphone, écho prédictif, commandes
   rapides dans le démon, emplacements par hôte, pilotage de l'interface accordé, fenêtres par projet, liens d'invite
   (l. 563, 568, 577, 578, 580, 589, 594–598, 603, 605, 609).
6. **Les hôtes SSH** par le `ssh` du système : import de `~/.ssh/config`, clé d'hôte, invites, démon géré installé et
   tenu à jour, terminal SSH simple, ports, transferts, Remote-SSH (l. 569–572, 574–576).
7. **WSL** : distributions comme hôtes, découverte, connexion au lancement, déplacement des projets
   `\\wsl.localhost`, dossiers Windows ouverts depuis WSL, WSL d'un autre ordinateur (l. 579, 581–584, 598).
8. **La fédération** : travailleurs sur une autre machine, délégation, poursuite d'un fil ailleurs, skills et MCP par
   machine, `--host` partout, agents extérieurs par un serveur MCP de Nyris (l. 606, 610, 611).
9. **La charge et l'exploitation** : plafonds des terminaux sous Linux, protection OOM, stationnement, hibernation,
   `nyris doctor`, profils (racines de données séparées) (l. 564, 599, 615).
10. **Les environnements à recettes** (VM, conteneurs) par un pilote de scripts, leurs docteurs, le plugin Multipass
    livré (l. 590–593).
11. **Les apps natives** `nyris-android` (Kotlin, Compose) et `nyris-ios` (Swift, SwiftUI) sur un cœur Rust commun
    (`nyris-link`) : piloter (machines, agents, terminal, chat, approbations, file hors ligne, notifications) puis
    l'atelier (fichiers, git, revue, PR, tâches, nouvel espace, historique, comptes, MCP, commandes rapides) et les
    intégrations du système (widgets, Live Activities et Live Updates, feuille de partage, raccourcis, dictée, lecture
    à voix haute, iPad) (l. 621–641, 643, 647–654, 657, 658, 662–666, 669–671, 674–687).
12. Chaque ligne des l. 559 à 697 de `docs/features.md` et chaque report vers J11 a sa place (§11).

**Non-objectifs** (avec leur jalon, §11) :
- ce qui demande le moteur de navigateur de J12 : navigateur sur le téléphone, navigateur distant diffusé, aperçu d'un
  serveur de dev dans un navigateur flottant, simulateur diffusé, onglets de navigateur pilotés par un hôte, relais
  réseau du navigateur dans WSL, fournisseurs de navigateur du démon sans fenêtre → **J12** ;
- ce qui demande le moteur d'automatisations et de bots de J13 : écrans Automatisations, Bots, discussions de groupe,
  chronologie des flux, éditeur de tâches planifiées, réveil des connecteurs → **J13** ;
- ce qui demande l'outil de mise à jour de J14 : mise à jour de l'**app de bureau** d'une autre machine, canaux Stable
  et Nightly → **J14** ;
- les lignes `[cloud]` sans équivalent auto-hébergeable : liens invités lisibles par un navigateur sans compte
  (l. 608), client web hébergé (l. 613) ; les lignes `[cloud]` qui en ont un sont **remplacées** (relais, notifications,
  appairage sans compte : §11).

**Anti-objectifs** :
- un démon qui écoute le réseau sans que l'utilisateur l'ait allumé ; une écoute sur `0.0.0.0` ou `::` par défaut
  (Orca le fait pour l'appairage mobile : pas Nyris) ;
- le jeton local de J0 accepté depuis le réseau ;
- un relais, un serveur ntfy ou un réseau qui lit un octet de terminal, de fichier, de message ou de clé ;
- une cryptographie écrite à la main : poignée de main, chiffrement et signatures viennent de crates revus (`snow`,
  `ring`) ; le cadrage maison d'Orca (`secretbox` à nonce tiré) n'est pas repris ;
- un secret (clé privée, secret d'hôte, secret d'admission du relais, `psk` d'offre) dans SQLite, le dépôt, un
  journal, un argument de processus ou une variable d'environnement ;
- un code d'appairage qui sert deux fois, qui vit plus de 5 minutes, ou qui suffit seul à appairer ;
- une mutation rejouée seule après une reconnexion (architecture §13), hors des envois dédoublonnés par identifiant ;
- un appareil qu'on ne peut pas révoquer tout de suite, ou dont la révocation laisse une session vivante ;
- un geste humain de J8 et J10 (accès complet, confiance d'un dépôt, connexion d'une source) accordé à une CLI
  distante, à un démon pair, ou par un `--yes` venu du réseau ;
- une surface HTTP lisible par un navigateur ouverte par J11 ;
- un agent qui tourne sur le téléphone (architecture §2) ;
- une app qui gèle parce qu'une machine est injoignable ;
- un crate GPL, LGPL, AGPL ou MPL ; du code GPL lu ou repris.

## 3. Contraintes

**Numéros réservés par le coordinateur** (on n'en sort pas) :

| Ressource | Bloc de J11 |
|---|---|
| `Request` (oneof de `daemon.proto`) | 260–319 |
| `Response` (oneof) | 130–154 |
| `Event` (oneof) | 45–54 |
| `AppCommand` (`cli.proto`) | 30–34 |
| Migration | `0016` (une seule pour tout le jalon) |
| Champ ajouté à un message partagé existant | premier numéro libre après les plans J6 à J9, **+10 à +19** (J10 : +0–9, J12 : +20–29, J13 : +30–39, J14 : +40–49) |

Libres après J6 à J9 (relevés dans les tables des plans J6a à J9d) et blocs de J11 qui en découlent :

| Message (fichier) | Libre après J9 | Bloc de J11 |
|---|---|---|
| `Hello` (`daemon.proto`) | 7 | 17–26 |
| `HelloAck` (`daemon.proto`) | 8 (J8a : « J11 : `link` ») | 18–27 |
| `Status` (`daemon.proto`) | 12 | 22–31 |
| `Device` (`daemon.proto`) | 7 | 17–26 |
| `TerminalInfo` (`terminal.proto`) | 28 | 38–47 |
| `TerminalCreate` (`terminal.proto`) | 23 | 33–42 |
| `Checkout` (`project.proto`) | 13 | 23–32 |
| `Workspace` (`project.proto`) | 54 | 64–73 |
| `WorkspaceCreate` (`worktree.proto`) | 23 | 33–42 |
| `Error` (`worktree.proto`) | 6 | 16–25 |
| `TerminalAttach` (`terminal.proto`) | 5 | 15–24 |
| enum `ClientKind` (`daemon.proto`) | 4 | 14–23 |
| enum `RejectReason` (`daemon.proto`) | 4 | 14–23 |
| message de lancement de `pty_host.proto` | relevé par J11i T1 | libre + 10 à + 19 |

Ruling: **un champ que J11 ajoute à un message né en J10 (affectation de travailleur, événement d'activité) prend les
numéros 1010 à 1019 de ce message (« 1000 + décalage du coordinateur »)** — pourquoi : la règle du coordinateur ne
couvre que les messages existants après J9, et J10, réécrit en parallèle, peut remplir ses propres messages sans borne
connue ; 1000 est hors de portée d'un message réel ; J12 à J14 suivent avec 1020, 1030, 1040 — coût si faux : si un
autre jalon choisit une autre règle, la tâche 1 du plan concerné renumérote, ce qui ne casse rien (aucune donnée n'a
encore été écrite avec ces numéros). Ruling : **le champ `human_proof` de `Request` (hors du `oneof method`) prend 319,
dernier numéro du bloc `Request` de J11** — pourquoi : `Request` est un message partagé dont le `oneof` et les champs
ordinaires partagent la même numérotation ; prendre dans son propre bloc ne gêne aucun autre jalon — coût si faux :
nul, le bloc reste à J11.

La répartition des numéros entre sous-plans est au §10.

**Protocole additif.** Trois fichiers neufs : `proto/nyris/v1/link.proto` (lien, appairage, appareils, tunnels,
registre des hôtes, notifications), `proto/nyris/v1/hosts.proto` (pression, commandes rapides, emplacements, SSH, WSL,
fédération, charge, environnements), importés par `daemon.proto` ; `proto/nyris/v1/relay.proto` (contrôle du relais,
jamais dans `Envelope`). Une capacité par sous-plan qui sert des requêtes : `link.v1` (J11a2, J11b), `link.relay.v1`
(J11c), `notify.v1` (J11d), `hosts.v1` (J11e), `ssh.v1` (J11f), `wsl.v1` (J11g), `federation.v1` (J11h), `load.v1`
(J11i), `environments.v1` (J11j). Sans elles, l'app masque les pages, la CLI refuse avec la phrase de J8a (« Ce démon ne
gère pas <capacité> : mettez-le à jour »), les apps mobiles masquent l'écran pour cet hôte.

**Dépôts.** Démon, app, CLI, relais et cœur réseau partagé (`crates/nyris-link`, `crates/nyris-link-ffi`) vivent dans
ce dépôt. Les apps vivent dans `nyris-android` et `nyris-ios` (en-tête de `docs/features.md`), qui prennent `proto/` et
`nyris-link-ffi` à une étiquette de ce dépôt (architecture §6). Créer ces deux dépôts est une question au propriétaire
(§14, Q1), avec un repli qui ne bloque rien.

**Crates neufs, nommés** (aucun autre ; versions et licences vérifiées par la tâche qui les ajoute, refus si la licence
n'est pas MIT, Apache-2.0, BSD ou ISC) :
- `snow` **≥ 0.9.5** (« Apache-2.0 OR MIT » ; RUSTSEC-2024-0011 corrigé en 0.9.5) — poignée de main et chiffrement ;
- `tokio-tungstenite` (MIT) avec `rustls` (déjà au lock) — WebSocket du lien et du relais ;
- `ring` (déjà au lock par `rustls`) en dépendance directe — signatures ECDSA P-256, aléa ;
- ~~`keyring`~~ : *(réconciliation du 2026-12-28, §17)* aucun crate neuf pour le trousseau : `keyring-core` 1.1 et les
  trois magasins posés par J10e (workspace), service `dev.nyris.app` ;
- `qrcode` (« MIT OR Apache-2.0 ») — QR dans l'app et le terminal ;
- `hkdf` (au lock) en dépendance directe — dérivations (routes, sujets, code à 6 chiffres) ; le chiffrement des
  notifications (RFC 8291 : ECDH P-256 éphémère, HKDF, AES-128-GCM) se fait entièrement par `ring` ;
- `jni` (« MIT OR Apache-2.0 ») dans `nyris-link-ffi`, cible Android seulement.

Côté apps : Wire (Kotlin, Apache-2.0) et swift-protobuf (Apache-2.0) pour le protobuf (architecture §6), connecteur
UnifiedPush Android (Apache-2.0), le reste vient du système (Jetpack Compose, SwiftUI, Keystore, Secure Enclave,
WidgetKit, ActivityKit, Speech). **Aucun client HTTP dans le démon** : ntfy et UnifiedPush passent par l'appel `curl`
gardé de J10 (§5.16).

**Outils du système** : `ssh` (OpenSSH) comme `git`, `gh` et `curl` ; `wsl.exe` sous Windows ; `systemd-run` sous
Linux (plafonds) ; `tailscale` lu s'il est là, jamais exigé.

**Sortie de la CLI** : règles de J8 (objets nus, codes 0, 1, 2, 3, 124) ; tout geste humain demandé par une CLI
distante sort avec 3.

**Interface** : direction « Atelier » (§5.33) ; textes en français ; **toute taille fixe en pixels passe par
`nyris_ui::zoom::scaled`** ; pas de JavaScript ni de vue web dans l'app de bureau (J7, J8) ; apps mobiles natives.

**Crédits.** Valeurs et règles d'Orca reprises, créditées dans `THIRD_PARTY_NOTICES.md` et dans l'en-tête de chaque
fichier qui les reprend : préfixe des preuves d'appareil par usage, nettoyage des noms d'appareil, refus des adresses
publiques, 6 échecs en 15 minutes du superviseur, taille tenue par le téléphone (5 s à 1 h) et « Tout reprendre »,
course des chemins à 1,5 s, options de `ssh` (`ControlPersist 300`, `ServerAliveInterval 15`), import par `ssh -G`,
champs d'`environmentRecipes`, `scripts.initialize` et `scripts.refresh`, limites d'`orca.yaml` (256 recettes).

**Machine du propriétaire.** Au plus deux agents lourds pendant la construction ; les apps mobiles se construisent en CI
(runners GitHub) ; le Mac ne construit l'app iOS que pour l'essai à la main (`nice -n 10`, `-j 3`).

## 4. Approches envisagées et choix

**Quelle couche chiffre de bout en bout.** L'architecture prévoit d'un côté un WebSocket dans TLS à clés épinglées
(§6, §8), de l'autre « X25519 + HKDF sur la transcription » et un relais qui ne voit que des trames chiffrées (§13). La
même implémentation doit tourner dans le démon, l'app, la CLI, Android et iOS, et traverser un relais qui recopie des
octets.

| | Pour | Contre |
|---|---|---|
| A. TLS 1.3 de bout en bout, mTLS pour les appareils | piles revues partout | à travers un relais WSS, il faut du TLS dans du TLS, ce que ni `URLSession` ni OkHttp ne font ; mTLS avec une clé du Secure Enclave passe par `SecIdentity`, lourd |
| B. Cadrage maison d'Orca (X25519, `secretbox`, compteurs) | prouvé chez Orca | cryptographie écrite à la main, à porter trois fois |
| **C. Noise (`snow`) dans un cœur Rust partagé (`nyris-link`), lié aux apps par une petite interface C** | un protocole formel, une implémentation revue, un seul jeu de vecteurs ; le relais recopie des octets | Rust dans la chaîne de construction des apps |
| D. Tailscale seul (WireGuard) | rien à chiffrer | rien pour le réseau local ni le relais ; pas d'identité d'appareil |

Ruling: **Noise `NK` pour les sessions et `NKpsk0` pour l'appairage, suite `25519_ChaChaPoly_SHA256`, par `snow`, dans
`crates/nyris-link` ; l'appareil prouve son identité dans le canal par une signature ECDSA P-256 de l'empreinte de la
poignée de main (le `DeviceProof` de J0)** — pourquoi : l'hôte est authentifié par sa clé statique épinglée à
l'appairage (le « X25519 + HKDF sur la transcription » de l'architecture, mis en forme par un protocole revu) ; la
preuve dans le canal permet une clé d'appareil non exportable du Secure Enclave et du Keystore, qui ne font que du
P-256 ; Orca lie aussi ses preuves à la transcription — coût si faux : un audit de `nyris-link` pèse sur trois
plateformes ; changer de protocole demanderait un réappairage (aucune négociation, §5.4).

**Liaison du cœur aux apps.**

| | Pour | Contre |
|---|---|---|
| UniFFI | liaisons Kotlin et Swift générées | MPL-2.0 liée dans les apps : exception à la règle de licences de l'architecture |
| **Interface C écrite à la main (`nyris-link-ffi`), JNI par le crate `jni` sous Android, module C importé par Swift** | aucune licence nouvelle ; la surface est petite (ouvrir, envoyer une trame, recevoir, fermer, signer par rappel, appairer, ≈ 15 fonctions) | glue écrite et testée à la main dans deux langages |
| Réécrire le lien en Kotlin et en Swift | pas de Rust dans les apps | trois implémentations de la sécurité |

Ruling: **interface C écrite à la main, sans UniFFI** — pourquoi : le cœur n'expose qu'un tuyau d'octets et un rappel
de signature ; une exception de licence pour générer quinze fonctions coûte plus qu'elle ne rapporte — coût si faux :
quelques centaines de lignes de glue de plus par app, couvertes par les tests de contrat (§9).

**Où vivent les transports sur un ordinateur.**

| | Pour | Contre |
|---|---|---|
| L'app et la CLI ouvrent chacune leurs liens | « client multi-connexions » de J0 à la lettre | clés lues par chaque processus ; `ssh` lancé par l'app ; la fédération (démon à démon) a besoin du lien dans le démon de toute façon |
| **Le démon local porte les transports ; l'app et la CLI ouvrent un tunnel par hôte, dans lequel elles parlent le protocole ordinaire** | clés et processus `ssh` en un seul endroit ; l'app garde une session par démon ; la garde du « genre humain » se vérifie là | un saut local de plus (quelques dizaines de µs) |

Ruling: **tunnels par le démon local : une connexion locale ordinaire qui, après `HostTunnelOpen` accepté, devient un
tuyau d'octets vers le démon distant** — pourquoi : un seul porteur de secrets ; `nyris_runtime::client::Connection`
se construit alors sur ce flux sans rien changer d'autre (§5.12) — coût si faux : une socket locale par hôte connecté,
ce qui reste négligeable.

**Joindre une machine en SSH.**

| | Pour | Contre |
|---|---|---|
| Crate SSH (`russh`) | tout en Rust | refaire config OpenSSH, `known_hosts`, agent, FIDO2, GSSAPI, `ProxyJump`, multiplexage |
| Démon distant qui écoute un port | un seul transport | un port ouvert de plus sur l'hôte |
| **`ssh` du système et pont stdio `nyris bridge` sur l'hôte** | tout `~/.ssh/config` gratuitement ; aucun port sur l'hôte ; même forme pour WSL (`wsl.exe -d … -- nyris bridge`) et les environnements (`docker exec -i …`) | sous Windows, OpenSSH n'a pas de multiplexage |

Ruling: **`ssh` du système, pont stdio aux arguments fixes, aucune écoute sur l'hôte** — pourquoi : la l. 569 entière
vient d'OpenSSH ; le même pont sert WSL et les recettes ; qui peut s'y connecter est déjà maître du compte — coût si
faux : sous Windows, une connexion SSH par pont (pas de `ControlMaster`).

**Le chemin en 4G sans backend hébergé** (aujourd'hui : relais d'Orca, qui exige un compte).

| | Pour | Contre |
|---|---|---|
| Relais hébergé par le projet | marche sans rien installer | backend hébergé : non-objectif de l'architecture ; coût récurrent |
| Tailscale seul | gratuit, chiffré, traverse les NAT | une app de plus et un VPN actif sur le téléphone |
| **Tailscale conseillé, `nyris-relay` auto-hébergé en option, bascule automatique entre les deux et le réseau local** | marche avec ou sans Tailscale ; relais = petit binaire sans état | il faut une machine joignable (petit VPS) pour le relais |

Ruling: **Tailscale d'abord, relais auto-hébergeable ensuite, sans compte, avec bascule automatique (T3Code
« multi-route »)** — pourquoi : architecture §2 et §13 ; seul moyen de garder le pilotage en 4G que le propriétaire a
aujourd'hui sans dépendre d'un tiers — coût si faux : sans Tailscale ni VPS, le téléphone ne joint la machine que sur
le même réseau (question §14, Q3).

**Notifications** (pas d'APNs sans compte Apple).

| | Pour | Contre |
|---|---|---|
| ntfy partout, sujet secret | une seule voie | sous Android, texte en clair chez ntfy ; l'app ne gère pas la notification |
| **Android : UnifiedPush (ntfy ou autre distributeur), contenu chiffré pour l'appareil ; iOS : app ntfy sur un sujet secret, texte générique** | Android reçoit dans l'app Nyris, retire ce qui est lu, met à jour les Live Updates ; iOS marche sans compte Apple | deux voies ; texte générique par défaut sous iOS |
| APNs et FCM | natif | compte Apple payant, projet Firebase : tiers (§14, Q2) |

Ruling: **UnifiedPush chiffré sous Android, ntfy générique sous iOS ; APNs seulement si le propriétaire prend un compte
Apple** — pourquoi : rien de lisible ne sort par défaut, aucun compte exigé — coût si faux : sous iOS, notifications
vagues et pas de mise à jour à distance d'une Live Activity (§5.28).

**Technique des apps.**

| | Pour | Contre |
|---|---|---|
| React Native comme Orca | une base | JavaScript, que Nyris fuit (architecture §1) ; modules natifs quand même pour le chiffrement |
| Kotlin Multiplatform | une base pour la logique | Swift appelle du Kotlin ; la cryptographie resterait à trouver |
| **Kotlin + Compose, Swift + SwiftUI, cœur réseau en Rust** | natif (décision de J0, référence « Nitro » de T3Code l. 687) ; la sécurité écrite une fois | deux interfaces à écrire |

Ruling: **apps natives sur le cœur `nyris-link`** — pourquoi : architecture §1 et §6 — coût si faux : deux interfaces à
tenir.

**Partages lisibles par un navigateur** (liens invités, client web appairé, coque web mobile). Ruling: **J11 n'ouvre
aucune surface HTTP lisible par un navigateur ; le client web appairé et la coque web d'Orca sont remplacés par les
apps natives et l'app de bureau appairée** — pourquoi : Nyris n'a pas d'interface web (architecture §1), et une page
servie à un navigateur demande sa propre politique de sécurité ; ce que ces lignes donnent (piloter depuis un autre
écran) existe par l'app de bureau appairée — coût si faux : un utilisateur sans Nyris installé sur l'autre ordinateur
ne peut rien faire (question §14, Q7).

## 5. Design détaillé

### 5.1 Vocabulaire

- **Hôte** : une machine (ou une distribution WSL, ou un environnement) dont le démon fait tourner des projets. Chaque
  démon a un `host_id` stable (`HelloAck.host_id`, J0). **Hôte local** : celui de la machine où l'on est.
- **Appareil** : un client authentifié auprès d'un hôte qui n'est pas le sien : un téléphone, ou une autre machine (son
  démon, qui porte les tunnels de son app et de sa CLI). Une ligne de la table `devices` de J0.
- **Lien** : la connexion chiffrée entre un appareil et un hôte (Noise sur WebSocket, §5.4). **Chemin** : une façon de
  joindre l'hôte (adresse du réseau local, adresse Tailscale, relais). **Relais** : `nyris-relay`, qui recopie des
  octets entre deux WebSocket sortantes (§5.13).
- **Offre d'appairage** : ce que porte le QR ou le lien `nyris://pair?c=…` : clé publique de l'hôte, chemins, secret à
  usage unique (§5.8).
- **Tunnel** : une session du protocole ordinaire (`Hello`, requêtes, flux) qu'un client ouvre vers un hôte distant à
  travers son démon local (§5.12). **Pont** : le processus `nyris bridge` lancé sur un hôte par `ssh`, `wsl.exe` ou une
  commande d'exécution, qui relie stdio au démon de cet hôte (§5.23).
- **Genre de client** : `desktop` (l'app GPUI), `cli`, `mobile`, `peer` (un démon qui agit pour la fédération,
  §5.25). **Genres humains** : `desktop` et `mobile`.
- **Geste humain** : ce que J8 et J10 réservent à un humain (§5.11).
- **Verrou** : sur le téléphone, l'écran de verrouillage de l'app (§5.28).

### 5.2 Secrets et trousseau du système

Ruling: **tout secret de J11 vit dans le trousseau du système par `keyring-core` et les magasins de J10e : Trousseau sous macOS,
Gestionnaire d'informations d'identification sous Windows, Secret Service (D-Bus) sous Linux ; jamais en base, dans un
journal, un argument ou une variable d'environnement** — pourquoi : consigne du propriétaire (jetons dans le trousseau
du système) et architecture §7 ; un fichier 0600 se copie avec une sauvegarde du dossier personnel, un élément du
trousseau non — coût si faux : un démon lancé hors session (service sans trousseau déverrouillé) ne lit plus ses clés,
d'où le repli ci-dessous.

- **Éléments** : service `dev.nyris.app` (commun à tout le coffre, posé par J10e) ; compte `<empreinte de NYRIS_HOME>/<nom>`, où l'empreinte est les 16 premiers
  caractères hexadécimaux de SHA-256 du chemin canonique de `NYRIS_HOME` (deux profils ou deux tests n'ont jamais le
  même élément). Noms : `link/host-static` (clé statique X25519 de l'hôte, 32 octets), `link/host-secret` (32 octets,
  racine des dérivations : routes du relais, clés et sujets de notification), `link/machine-key` (clé P-256 de ce démon
  quand il est appareil d'un autre hôte, PKCS#8), `relay/admission` (secret d'admission auprès du relais),
  `relay/server` (clé du relais, dans `nyris-relay` seulement).
- **Module** : `crates/nyris-link/src/secrets.rs` (partagé par le démon et `nyris-relay`), trait `SecretStore { get, set, delete }`, deux
  implémentations : `Keychain` (`keyring-core` et les magasins de J10e ; dans le démon, il délègue au `vault::Vault` de J10e, qui
  écrit aussi la ligne de `vault_entries`) et `FileStore` (repli fichier `<NYRIS_HOME>/link/secrets` : dans le démon quand le trousseau manque, ci-dessous
  et P11a1 `open_store`, et dans `nyris-relay` côté serveur sans démon). Tout accès passe par lui ; les valeurs sont des
  `Zeroizing<Vec<u8>>`.
- **Repli.** Ruling: **si le trousseau n'est pas joignable au démarrage (Linux sans Secret Service, serveur sans session
  graphique, Windows en service), le démon passe au fichier `<NYRIS_HOME>/link/secrets` (0600, dossier 0700) et le dit :
  ligne au journal, `LinkSettings.secret_store = "file"`, avertissement dans Réglages > Appareils et dans `nyris
  doctor` (« Trousseau indisponible : clés gardées dans un fichier protégé ») ; il ne repasse jamais seul d'un magasin à
  l'autre ; `nyris serve secrets migrate` (local, humain) déplace les secrets vers le trousseau quand il revient** —
  pourquoi : un serveur Linux sans bureau est le premier hôte d'un relais ou de `nyris serve` ; refuser de démarrer
  y tuerait J11 ; changer seul de magasin ferait perdre des clés — coût si faux : sur un tel serveur, la clé d'hôte
  n'est protégée que par les droits de fichier, comme le jeton local de J0.
- **Tests** : `NYRIS_SECRET_STORE=file` force le repli (aucun test ne touche le vrai trousseau) ; un test lit le
  journal, la base et `ps` d'un démon en cours d'appairage et n'y trouve aucun secret.
- Le jeton local de J0 (fichier 0600 recréé à chaque démarrage) ne change pas : il ne quitte jamais la machine.

### 5.3 Identités et clés

- **Clé d'hôte.** Tirée au premier partage (pas avant : une machine qui ne partage jamais n'a pas de clé) ; X25519
  statique de Noise et secret d'hôte de 32 octets (§5.2). Aucune requête ne la lit, sur aucune connexion.
- **Clés d'appareil.** Ruling: **ECDSA P-256 partout, signatures DER vérifiées par `ring`
  (`ECDSA_P256_SHA256_ASN1`)** — pourquoi : le Secure Enclave et StrongBox ne font que du P-256 ; `ring` est déjà au
  lock — coût si faux : aucun ; la courbe ne se négocie pas, une autre demanderait un réappairage. Clé publique
  enregistrée en SEC1 non compressée (`04‖X‖Y`) ; l'app Android convertit le SubjectPublicKeyInfo du Keystore.
  - **Téléphone : deux clés non exportables.** Ruling: **la clé de lien (preuve `auth`) ne demande aucune
    vérification par usage, utilisable après le premier déverrouillage (iOS
    `kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`, Android sans authentification de l'utilisateur, StrongBox s'il
    existe) ; la clé humaine (preuve `human`) exige la biométrie à chaque usage (iOS `.biometryCurrentSet`, Android
    `BIOMETRIC_STRONG` à délai 0 lié à l'objet cryptographique) ; le code du téléphone n'est admis pour la clé humaine
    que si aucune biométrie n'est enrôlée à l'appairage, ce que `key_hw` note et que la liste des appareils affiche** —
    pourquoi : la clé de lien signe chaque session, bascules de chemin comprises ; une invite biométrique à chaque
    passage Wi-Fi/4G rendrait la 4G inutilisable ; la vraie barrière est la clé humaine — coût si faux : une biométrie
    changée invalide la clé humaine et impose un réappairage (l'app le dit).
  - **Signature par rappel** : le cœur demande une signature à l'app par un rappel asynchrone (§5.28) ; aucun fil Rust
    ne reste bloqué pendant l'invite biométrique.
  - **Machine** (un démon appairé à un autre) : clé P-256 logicielle `link/machine-key` dans le trousseau. La clé
    matérielle du Mac (Secure Enclave) et Windows Hello : J14 (`[platform]`, coffre matériel).
- **Noms d'appareil** nettoyés (règle d'Orca `mobile-device-label.ts`) : caractères de contrôle, de format, bidi et
  séparateurs retirés, espaces réduits, 64 caractères au plus, « Appareil » si vide. Un nom n'entre jamais dans une
  ligne de commande (§5.23).
- **Copies d'une image** (VM clonées) : `NYRIS_INSTANCE_ID` dans l'environnement du démon ; une valeur différente de la
  valeur enregistrée tire une nouvelle identité et révoque les appareils de cette copie ; `nyris serve identity reset`
  (local, humain) fait de même à la demande ; l'ancienne identité est gardée (5 dernières) sous
  `link/backup/<n>/…` dans le magasin de secrets ; `nyris serve identity restore` la remet.

### 5.4 Le lien

- **Transport** : WebSocket binaire (`tokio-tungstenite`) sur TCP ; chemins `/v1/link` (session) et
  `/v1/pair/<offer_id>` (appairage). Ruling: **pas de TLS sur un chemin direct ; TLS (`rustls`, clé publique brute
  épinglée, RFC 7250) seulement vers un relais** — pourquoi : Noise authentifie et chiffre ; vers le relais, TLS cache
  au réseau l'identifiant de route — coût si faux : un réseau qui filtre le WebSocket en clair sur un port non standard
  bloque le chemin direct (le relais en 443 reste).
- **Navigateurs.** Ruling: **une mise à niveau WebSocket qui porte un en-tête `Origin` est refusée (`403` sans corps)
  avant toute poignée de main ; toute autre requête HTTP reçoit `404` sans corps ; même règle dans `nyris-relay`** —
  pourquoi : `NK` n'authentifie pas l'initiateur ; une page web visitée (ou une reliaison DNS) atteindrait sinon
  l'analyseur de `Hello` ; aucun client légitime n'envoie `Origin` — coût si faux : aucun client web possible sans
  une autre porte (J11 n'en veut pas, §4).
- **Poignée de main** : `Noise_NK_25519_ChaChaPoly_SHA256`, prologue `nyris-link/v1`, initiateur = l'appareil, qui
  connaît la clé statique de l'hôte depuis l'offre. Messages 1 et 2 sans charge utile. Puis l'appareil envoie le `Hello`
  de J0 avec `auth = DeviceProof { device_id, signature }`, signature P-256 de
  `nyris-device-proof/v1\0auth\0<empreinte>` (`get_handshake_hash` de `snow` ; forme d'Orca). Le démon vérifie :
  appareil connu, non révoqué, signature juste sur **cette** empreinte ; sinon `HelloRejected` et fermeture.
- **Version.** Ruling: **nom du protocole et prologue dans l'empreinte, aucune négociation ; une future v2 n'acceptera
  jamais v1 en silence** — pourquoi : pas de repli de version — coût si faux : une v2 impose une mise à jour simultanée.
- **Jamais le jeton local sur le lien** : un `Hello` portant `local_token` sur un lien est refusé
  (`REJECT_REASON_UNSUPPORTED_AUTH`) et compté comme échec de la source.
- **Trames** : chaque message WebSocket porte un message de transport Noise (65 535 octets au plus) ; les clairs mis
  bout à bout forment le flux ordinaire du protocole (trames préfixées par leur longueur, 16 Mio au plus,
  `nyris_protocol::frame`). Rien ne change au-dessus.
- **Durée** : une session vit 24 h au plus ; le client en rouvre une à la suite comme une bascule de chemin (§5.14).
  Pas de changement de clé en cours de session.
- **Vie** : ping WebSocket toutes les 15 s, session morte sans réponse à 45 s.
- **`HelloAck.link`** (18, `LinkInfo { device_id, client_kind, scope, host_name, os, tunnel_depth }`) : le client sait
  ce qu'il a le droit de faire et masque le reste.

### 5.5 Rejeu

Ruling: **cinq gardes, chacune nommée et testée** — pourquoi : « protection contre le rejeu » est une propriété de bout
en bout, pas un réglage de crate — coût si faux : aucun.
1. **Message 1 sans effet** : la charge du premier message est vide ; un message 1 rejoué reçoit une éphémère neuve,
   sans suite possible.
2. **Preuve liée à la session** : `DeviceProof` signe l'empreinte de **cette** poignée de main.
3. **Transport** : nonces de Noise en compteurs stricts sur un flux ordonné ; un message dupliqué, perdu ou réordonné
   échoue au déchiffrement et ferme la session ; éphémères neuves à chaque session.
4. **Mutations** : aucune requête n'est renvoyée seule après une coupure. Les seules files du téléphone (envois de chat,
   marques d'attention) portent un identifiant client dédoublonné par le démon : `message_id` de `ChatSend` (J7),
   `client_op_id` (reçus gardés 24 h dans `client_ops`, §5.30). Le reste remonte « résultat inconnu ».
5. **Preuves humaines et notifications** : défi à usage unique de 60 s lié aux octets exacts de la requête (§5.11) ;
   compteur strictement croissant dans chaque notification chiffrée (§5.16).

### 5.6 Écoute et exposition

- **Fermée par défaut.** Ruling: **le démon n'ouvre aucune écoute réseau tant que « Partager cette machine »
  (Réglages > Appareils) ou `nyris serve` ne l'a pas allumée** — pourquoi : pas de surface sans besoin — coût si faux :
  un geste de plus la première fois.
- **Adresses explicites, jamais de joker.** Le démon se lie à chaque adresse choisie : l'adresse Tailscale si elle
  existe (proposée en premier), une adresse du réseau local seulement si l'utilisateur la coche (« Tout appareil de ce
  Wi-Fi pourra tenter de se connecter »). Ruling: **`0.0.0.0` et `::` refusés (`bind_wildcard_refused`) sauf `nyris
  serve --bind-any`, écrit au démarrage et dans Réglages ; aucune écoute sur la boucle locale sauf `--bind 127.0.0.1`
  écrit (pour un `ssh -L`)** — pourquoi : consigne du propriétaire ; Orca lie `0.0.0.0` pour l'appairage mobile, Nyris
  diverge ; les tunnels locaux passent par le socket de J0 — coût si faux : un réseau dont l'adresse change attend la
  relecture des interfaces (30 s).
- **Pairs admis par écoute** : la socket Tailscale admet `100.64.0.0/10` et `fd7a:115c:a1e0::/48` ; celle du réseau
  local, le préfixe privé de son interface (RFC 1918, lien local, ULA `fc00::/7`) ; une IPv4 dans IPv6 est normalisée
  (`to_canonical`) avant tout test. Une adresse publique est refusée avant toute poignée de main, sauf
  `--allow-public` (écrit au démarrage) ; le premier refus de chaque heure est journalisé. Écart avec Orca : une
  adresse publique du même préfixe que l'interface n'est pas admise (voisins d'un centre de données).
- **Port** : 6870 par défaut (`link.port`) ; 6768 reste à Orca, qui peut tourner sur la même machine.
- **Interfaces** relues toutes les 30 s : une adresse disparue est relâchée, une adresse revenue reliée.
- **Pare-feu** : Réglages rappelle sous Windows de n'autoriser Nyris que sur les profils « Privé » ; Nyris ne modifie
  aucun pare-feu.

### 5.7 Limites

Ruling: **limites fixes dans le démon, seaux à jetons de quelques lignes, aucun crate** — pourquoi : chaque connexion
avant authentification coûte un Diffie-Hellman — coût si faux : un usage hors norme touche une limite ; les valeurs
sont des constantes nommées dans `link/limits.rs`.

| Mesure | Limite |
|---|---|
| Message WebSocket avant authentification | 1 Kio |
| Délai pour finir poignée de main et `Hello` | 10 s, puis fermeture |
| Poignées de main par adresse source | 10 par minute (rafale 5) ; au-delà fermeture sans réponse |
| Poignées de main en tout | 120 par minute ; 32 sockets non authentifiées à la fois |
| Échecs d'appairage | 5 échecs d'une même source sur une offre vivante la brûlent **pour cette source** ; suspension de tout appairage 1 h (alerte) après 20 échecs par heure venus d'au moins 3 sources |
| Sessions | 8 par appareil, 64 distantes en tout |
| Requêtes par appareil | 100/s soutenues, rafale 400 ; au-delà `rate_limited` avec `Error.retry_after_ms` (17), la session reste |
| Transferts de fichiers | 20 Mio/s, 2 Gio et 10 000 fichiers par opération |
| Défis humains | 10 par minute et par appareil |

Les terminaux gardent la contre-pression de J0 : la lecture du PTY se met en pause, rien ne se perd.

### 5.8 Appairage

- **Créer une offre** : Réglages > Appareils > « Appairer un appareil » (téléphone ou ordinateur ; lecture seule ou
  contrôle ; chemins proposés), `nyris pair [--mobile] [--address …] [--relay] [--read-only]`, ou `nyris serve` au
  démarrage. Ruling: **une offre ne se crée que sur l'hôte, par un humain (l'app locale, ou `nyris pair` quand le test
  de J8 dit qu'un humain répond ; sinon sortie 3)** — pourquoi : règle d'Orca (« paired clients cannot create
  pairings ») ; un agent ne doit pas pouvoir ajouter un appareil — coût si faux : appairer une machine sans écran
  demande un terminal sur elle (ou SSH).
- **Contenu** (`PairOfferPayload`, base64url dans `nyris://pair?c=…`, paramètre de requête que les intents de caméra
  gardent) : version, `host_id`, clé statique de l'hôte, `offer_id` (128 bits, public), `psk` (256 bits), chemins
  (adresses, relais avec URL, clé épinglée et route), nom de la machine, OS, genre et portée offerts, échéance. Moins
  de 400 octets : un QR lisible sur un écran.
- **Durée** : 5 minutes à l'horloge du démon ; le `psk` ne vit qu'en mémoire ; l'offre meurt avec le démon, Ctrl-C de
  `nyris pair` ou la fermeture du dialogue.
- **Poignée de main** : `Noise_NKpsk0_25519_ChaChaPoly_SHA256` sur `/v1/pair/<offer_id>` ; un `psk` faux échoue au
  premier message et compte un échec pour la source. Puis `PairRequest { kind, name, public_key, human_key?, key_hw,
  proof }`, `proof` = signature de `nyris-device-proof/v1\0register\0<empreinte>` par la clé de lien (et par la clé
  humaine pour `human_key`).
- **Consommation.** Ruling: **l'offre est consommée à la première poignée de main valide ; une seconde poignée de main
  valide la brûle et refuse les deux (`pairing_contested`, « Deux appareils ont utilisé ce code : appairage
  annulé »)** — pourquoi : si quelqu'un a photographié le QR et passe le premier, le vrai téléphone voit l'échec — coût
  si faux : refaire une offre.
- **Confirmation.** Ruling: **l'appairage n'aboutit qu'après « Accepter » sur l'hôte (dialogue de l'app, ou invite de
  `nyris pair`) ou sur un appareil appairé de genre humain avec preuve humaine ; les deux écrans montrent le même code à
  6 chiffres tiré de l'empreinte (HKDF, `nyris-pair-sas/v1`) ; refus ou 2 minutes sans réponse → `pairing_refused`** —
  pourquoi : un QR qui a fuité ne suffit pas ; c'est aussi « approuver un nouvel appareil depuis le téléphone » de
  T3Code (l. 683) et la « new-device approval » du relais géré (l. 607), sans compte — coût si faux : un geste de plus
  à chaque appairage.
- **Fin** : l'appareil est enregistré, `PairResult { device_id, host_name, routes }` lui est rendu, `LinkChanged
  {devices}` part, une notification « Nouvel appareil appairé : … — Révoquer » s'affiche sur l'hôte.
- **Genres d'offre** : une offre « téléphone » refuse un ordinateur et inversement (`pairing_kind_mismatch`).
- **`--pairing-code <code>`** et `nyris auth login <code>` : la CLI d'un ordinateur appaire son démon local à l'hôte de
  l'offre (genre `machine`), même confirmation. `auth logout <hôte>` oublie l'hôte et demande sa révocation s'il est
  joignable ; `auth status [--verbose]` liste les hôtes et l'état de chaque lien. Aucun compte.

### 5.9 Appareils et révocation

- **Liste** (Réglages > Appareils, `nyris pair devices`) : nom, genre, portée, clé matérielle et mode de vérification
  déclarés, chemin du dernier lien, dernière connexion, sessions ouvertes, notifications ; jamais de clé ni de secret.
- **Révoquer** (`nyris pair revoke <id>`, bouton, `DeviceAction { revoke }`) : `revoked_at_ms` et `revoked_by` posés,
  sessions et tunnels de l'appareil fermés en ≤ 1 s, défis annulés, sa route retirée du relais (une route par
  appareil, §5.13), notifications arrêtées et effacées (§5.16). Une ligne révoquée reste (pierre tombale) ; un appareil
  révoqué qui revient reçoit `device_revoked`.
- **Qui révoque** : l'hôte (app locale, `nyris pair revoke` si un humain répond) ou un appareil appairé en `control` de
  genre humain (téléphone avec preuve humaine ; app d'un autre ordinateur par son tunnel).
- **Annuler une révocation.** Ruling: **une révocation venue d'un autre appareil est immédiate mais l'hôte peut la
  lever localement par un humain (« Annuler la révocation ») ; une révocation faite sur l'hôte ne s'annule pas** —
  pourquoi : un voleur qui a un téléphone et sa biométrie pourrait révoquer tous les autres appareils ; la coupure
  reste immédiate, la réparation ne réappaire pas tout le monde — coût si faux : un appareil réellement compromis
  ne doit pas être « réparé » par erreur : le dialogue rappelle qui a révoqué et quand.
- **Portée figée** : la portée ne change que par réappairage.
- **Expiration** : un appareil sans connexion depuis 180 jours est révoqué (vérifié au démarrage puis chaque jour).
- **Journal d'accès** (`link_audit`) : appareil, requête, cible, résultat, instant, pour chaque mutation et chaque
  refus venus d'un lien ; 30 jours, 50 000 lignes ; Réglages > Appareils > Journal, `nyris pair log`.

### 5.10 Portées

- **Portées** (énumération de J0) : `read` (observer), `control` (tout ce qu'on fait dans l'app), `admin` (local
  seulement). Ruling: **un appareil distant n'a jamais `admin` ; `admin` n'existe que pour le jeton local** — pourquoi :
  exposition, offres, arrêt du démon et identité se règlent sur la machine — coût si faux : changer le partage exige
  d'être devant la machine ou en SSH.
- **Déclaration.** Ruling: **la règle de chaque requête est donnée par une fonction `link::scope::rule(&Method) ->
  Rule` au `match` exhaustif, sans bras `_` ; ajouter une variante à `Request` ne compile pas tant qu'elle n'est pas
  classée ; une requête que sa spec ne classe pas est `LocalOnly`** — pourquoi : le compilateur force un choix (une
  option protobuf demanderait un crate de réflexion absent du lock) ; par défaut rien n'est exposé — coût si faux : les
  plans J12 à J14 qui ajoutent des requêtes touchent aussi ce fichier (règle de fusion §10). J11a2 classe toutes les
  requêtes de J0 à J10 :

  | Règle | Familles |
  |---|---|
  | `Read` | lectures d'état et listes (projets, espaces, onglets, agents, chats, activité, tâches, git, diff, fichiers des espaces), recherche, attache de terminal **en observateur** (jamais pilote ; peut perdre des octets, `DataGap`), attache de chat en lecture, pression, `NotifyRegister`, `PresenceReport` |
  | `Control` | saisie dans un terminal, onglets et terminaux, lancer et arrêter un agent à la permission par défaut, envois de chat, réponses ordinaires aux cartes de permission, courrier et portes de J10, écriture de fichiers dans l'espace, git (indexer, committer, pousser, PR), créer et supprimer des espaces (destructif confirmé), comptes d'agents, marques d'attention, `SshConnect` vers une cible existante, `HostTransfer`, `DeviceList`, `LinkAuditList` |
  | `ControlHuman` (genres humains seulement) | `HumanChallenge`, `QuickCommandEdit`, `AgentSessionImport`, `HostTunnelOpen` sur un lien |
  | `HumanGesture` (§5.11) | accès complet, élargir une permission, confiance d'un dépôt ou d'une recette, sources de tickets, plan de skill ou de plugin, accepter ou révoquer un appareil, `ManagedServerAction`, `PortForwardOpen` |
  | `LocalOnly` | `Shutdown`, `LinkSettingsSet`, `PairOfferCreate`, `IdentityAction`, `RelayConfigure`, `AppControlSet`, `LoadSettingsSet`, `RemoteHostAdd`, `SshTargetEdit` (sauf `test`), `WslHostAction { add }`, réglages de sécurité de J8 (intégrations, catalogues), `files.write_outside` (J9) ; computer use et CDP de J12 : classés par J12 |

- **Portée `peer`.** Ruling: **un démon pair n'a pas `control` : il a les lectures, le courrier et les portes de son
  exécution (J10), le départ et l'arrêt de ses travailleurs, la saisie dans les seuls terminaux qu'il a ouverts** —
  pourquoi : c'est ce dont la fédération a besoin, rien de plus — coût si faux : une fonction de fédération future
  demandera une règle de plus.
- **Interdits de lecture.** Ruling: **sur un lien ou un tunnel, les chemins absolus de J9 (`FileRef { absolute }`) sont
  refusés à `read` et `peer` ; pour toute portée, une liste d'interdits s'applique après résolution des liens
  symboliques : `<NYRIS_HOME>/link/`, le jeton local, `~/.ssh/`, `<NYRIS_HOME>/ssh/`, les trousseaux du système, les
  fichiers d'identifiants des agents (`~/.claude/.credentials.json`, `~/.codex/auth.json` et ceux que J6 nomme) ;
  `forbidden_path` ; même règle pour la recherche, les transferts et `SkillCopy`** — pourquoi : J9 lit un chemin
  absolu et « lire à travers un lien est permis » ; sans cette règle un appareil `read` lirait `~/.ssh/id_*` par un lien
  symbolique posé dans un dépôt — coût si faux : un appareil `read` ne voit plus les fichiers hors des espaces.
- **Parité avec J8 sur le lien** : les terminaux ouverts par `cli` ou `peer` sont marqués (`TerminalInfo.opened_by`,
  40) ; la saisie vers un terminal `blocked{permission}` ou tenu par une question de Nyris est refusée à `cli` et
  `peer` (`term_send_refused`) ; « Oui » une fois sort avec 3 pour eux ; `agent send` et `ChatSend` vers un agent en
  accès complet portent l'encadré « Contenu non fiable » (J8).
- **Ce que `control` veut dire, honnêtement.** Taper dans un terminal, c'est lancer n'importe quelle commande sous le
  compte de l'utilisateur : un appareil `control` a le pouvoir de l'utilisateur sur cet hôte (Orca : « Pairing is not a
  sandbox »). La sécurité tient à la clé d'appareil non exportable, au verrou de l'app, à la révocation, à l'exposition
  fermée et au journal. Les gestes humains gardent leur sens de **consentement** : ils écartent un agent qui suit les
  règles, pas un programme qui lit les fichiers de l'utilisateur. Un appareil `read` est une vraie frontière : aucune
  saisie, aucune mutation, aucun chemin absolu.

### 5.11 Gestes humains à distance

Le test de J8 (« un humain répond » : terminal, `CLAUDECODE`, état de J6) ne se vérifie pas à travers un réseau.
Ruling: **sur un lien ou un tunnel, un geste humain n'est accordé qu'à un genre humain : `mobile` avec une preuve
humaine fraîche ; `desktop` quand le tunnel vient de l'exécutable de l'app (§5.12). Jamais à `cli` ni à `peer` :
sortie 3, `human_required`, « Confirmez dans l'app ou sur le téléphone » ; `--yes` et `--approve` n'y changent rien** —
pourquoi : règle de J8 (décision 5 bis) et de J10 portée au réseau : un agent d'une autre machine est un agent — coût si
faux : un script de l'utilisateur lancé à distance ne peut pas donner l'accès complet ; il passe par l'app ou le
téléphone.

- **Preuve humaine du téléphone.** Ruling: **le téléphone envoie `HumanChallenge { request_bytes }` (les octets exacts
  du corps de la requête qu'il exécutera) ; le démon garde `sha256(request_bytes)` avec un défi de 32 octets (usage
  unique, 60 s, lié à l'appareil et à la session) et rend le texte à montrer, calculé depuis ces octets ; la requête
  finale renvoie les mêmes octets avec `Request.human_proof` (319) `= HumanProof { challenge, signature }`, signature
  de `nyris-device-proof/v1\0human\0<host_id>\0<device_id>\0<challenge>\0<sha256(request_bytes)>` ; le démon compare
  les empreintes avant de décoder ; les cibles sont nommées par identifiants immuables** — pourquoi : protobuf n'a pas
  d'encodage canonique entre prost, Wire et swift-protobuf ; signer des octets ferme l'écart entre l'action montrée et
  l'action exécutée — coût si faux : le client garde les octets de la requête entre défi et envoi.
- **Réponses ordinaires** (« Oui » une fois, « Non », courrier, portes `--human`, `HumanAnswer` de J10) : `control`
  de genre humain, sans preuve — pourquoi : équivalent de taper la réponse dans le terminal de l'agent, ce que
  `control` permet ; une biométrie à chaque « Oui » rendrait le téléphone inutilisable pour l'usage du propriétaire.
- **Récapitulatif** :

  | Demande venue du réseau | `mobile` | `desktop` distant | `cli` distante, `peer` |
  |---|---|---|---|
  | accès complet, élargir une permission | preuve humaine | tunnel de l'app | sortie 3 |
  | confiance d'un dépôt ou d'une recette, source de tickets, plan de skill ou plugin | preuve humaine | tunnel de l'app | sortie 3 (`--approve` de J8 garde son sens local) |
  | « Oui » une fois, `HumanAnswer`, porte `--human` | oui | oui | sortie 3 |
  | « Non » | oui | oui | oui |
  | saisie vers une permission ou une question de Nyris | oui | oui | `term_send_refused` |
  | commandes rapides, importer une session d'agent | oui | oui | non |
  | destructif (supprimer un espace, fermer un onglet) | confirmé dans l'interface | confirmé | `--yes` exigé (J8) |
  | démon géré, ouvrir un port | preuve humaine | tunnel de l'app | sortie 3 |
  | accepter, révoquer un appareil | preuve humaine | tunnel de l'app | non |
  | créer une offre, exposition, arrêt, identité, ajouter une machine | non | non | non |

### 5.12 Tunnels et délégation

- **Ouverture d'un tunnel** (forme exacte au §15, R1) : le client ouvre une connexion locale neuve dont le `Hello`
  porte `local_token` et `Hello.tunnel` (18, `TunnelRequest { host_id, client_version, capabilities }`) ; le démon
  local ouvre une **session de lien neuve** vers l'hôte (lien direct, relais, pont SSH ou WSL, §5.14, §5.23, §5.24),
  y fait lui-même Noise, `DeviceProof` et `delegation`, puis rend au client le `HelloAck` **de l'hôte distant** ; dès
  lors **la connexion locale est un tuyau d'octets**, jamais inscrite aux événements du démon local. `nyris_runtime::client::Connection` gagne un constructeur sur un flux déjà
  ouvert (`Connection::over(stream, kind, caps)`). L'app garde ainsi une session par démon ; la CLI ouvre un tunnel par
  commande `--host`.
- **Genre humain prouvé localement.** Ruling: **un tunnel ne porte le genre `desktop` que si le processus pair du socket
  local est l'exécutable de l'app (`LOCAL_PEERPID` sous macOS, `SO_PEERCRED` sous Linux,
  `GetNamedPipeClientProcessId` sous Windows ; chemin comparé au binaire `nyris-app` voisin du démon ou au paquet
  `Nyris.app`) ; sinon `cli`** — pourquoi : sinon un agent du portable ouvrirait un tunnel « app » et accorderait
  l'accès complet sur le Mac mini — coût si faux : garde d'interface, pas frontière : un programme local qui lit la clé
  de machine dans le trousseau de l'utilisateur la contourne (J14 : clé matérielle).
- **Délégation** : le démon local déclare au démon distant, dans `Hello.delegation` (17) du tunnel (ou la première
  trame du pont), `Delegation { client_kind, scope, origin_label, human_key? }` ; le démon distant prend la plus petite
  des portées et vérifie lui-même les preuves humaines. La clé humaine déléguée vaut la clé de machine de
  l'intermédiaire (garde de consentement, dite comme telle).
- **Rebond.** Ruling: **sur un lien, `HostTunnelOpen` (rebond vers une machine que l'hôte joint, ou vers une de ses
  distributions WSL) n'est servi qu'aux genres `mobile` et `desktop`, et jamais au-delà d'un intermédiaire
  (`tunnel_depth`)** — pourquoi : un agent d'ailleurs n'a pas à traverser un hôte ; c'est aussi ce qui sert « WSL d'un
  autre ordinateur » (l. 579) et « téléphone → bureau → hôte SSH » — coût si faux : une chaîne de trois machines
  demande un appairage direct.
- **Fermeture** : révoquer un appareil ferme ses tunnels ; un tunnel fermé ne ferme pas les autres.

### 5.13 Relais auto-hébergeable `nyris-relay`

- **Rôle** : un binaire Rust (`crates/nyris-relay` : tokio, `tokio-tungstenite`, `rustls`) qui soude un appareil et un
  hôte qui ne se joignent pas directement (4G sans Tailscale). Il remplace le relais d'Orca (directeur, cellules, edge
  Cloudflare, ingress, courtier de baux : l. 691–693) par **une instance sans état** : ni base, ni compte, ni journal de
  contenu.
- **Admission des hôtes.** Ruling: **au premier lancement le relais tire un secret d'admission ; `nyris-relay pin`
  imprime la clé publique (`--relay-pin`) et le secret (`--relay-key`) ; l'hôte présente le secret dans `RelayHostHello` ;
  les appareils n'en ont pas besoin** — pourquoi : sans lui, n'importe qui se servirait du VPS comme relais gratuit ;
  Orca le ferme par un compte, Nyris par un secret — coût si faux : un secret de plus à copier sur chaque hôte (une
  fois).
- **Routes, une par appareil.** Pour chaque appareil (et chaque offre en cours), l'hôte dérive un secret de route (HKDF
  du secret d'hôte, `nyris-route/v1`, identifiant d'appareil ou d'offre) ; `route_id` = SHA-256 de ce secret tronqué à
  128 bits, donné à l'appareil. L'hôte tient une WebSocket de contrôle `wss://<relais>/v1/host` sur laquelle il déclare
  ses routes (`RouteAdd { secret }`, `RouteRemove`) ; le relais ne garde que l'empreinte. Un appareil ouvre
  `wss://<relais>/v1/client?route=<route_id>` ; le relais prévient l'hôte (`Incoming { session }`), qui ouvre
  `…/v1/accept?session=…` ; le relais soude les deux sockets. Ruling: **seul qui connaît le secret d'une route la sert ;
  une socket qui le prouve reprend la route à une socket plus ancienne ; révoquer retire la route de cet appareil
  seulement** — pourquoi : un curieux ou un appareil révoqué ne peut pas se faire passer pour l'hôte ; un démon qui se
  reconnecte ne perd pas ses routes derrière une socket à moitié ouverte — coût si faux : aucun ; au pire un appareil
  frappe à la porte et Noise le refuse.
- **TLS par clé brute.** Ruling: **le relais sert une clé publique brute (RFC 7250, `rustls` 0.23) ; hôtes et appareils
  l'épinglent depuis l'offre, sans autorité de certification ni certificat** — pourquoi : architecture §8 (« `rustls`
  avec clés épinglées ») ; `rustls` vérifie lui-même `CertificateVerify` — coût si faux : un relais derrière un
  mandataire TLS doit le laisser passer en TCP brut.
- **Écoute** : `nyris-relay --bind <adresse> [--port 443] [--data <dossier>]`, `--bind` sans valeur par défaut ; refus
  d'`Origin` et `404` comme le démon. La clé du relais va dans le trousseau de la machine du relais (§5.2), avec le même
  repli ; `--data` n'est utilisé que par le repli.
- **Limites** : 20 connexions par minute et par adresse source, 16 sessions par route, 10 Mio/s par session, messages de
  64 Kio, 10 s pour que l'hôte accepte, 120 s d'inactivité, 1 000 sessions en tout. Journal : connexions et refus avec
  la route tronquée, jamais un octet de contenu.
- **Ce que voit le relais** : adresses IP, tailles et instants, un identifiant de route stable par appareil. Il ne peut
  que couper ou retarder. Documenté dans `docs/relay.md` (héberger son relais, systemd, pare-feu, ce qu'il voit).
- **Contrat** : `proto/nyris/v1/relay.proto`, paquet `nyris.relay.v1` (`RelayHostHello`, `RelayRouteAdd`,
  `RelayRouteRemove`, `RelayIncoming`, `RelayAccept`,
  `Refused`) ; le flux soudé ne porte que des messages binaires opaques.
- **Côté hôte** : Réglages > Appareils > Relais (URL, clé, secret, « Tester »), `RelayConfigure`, `nyris serve --relay
  <url> --relay-pin <clé> --relay-key-stdin` (le secret se lit sur l'entrée standard, jamais en argument) ; le démon
  tient la socket de contrôle, se reconnecte de 1 s à 60 s.

### 5.14 Chemins et bascule

- **Candidats** : chaque hôte connu porte ses chemins (Tailscale, nom MagicDNS, réseau local, relais). Le client les
  essaie à la manière « happy eyeballs » : directs d'abord, décalés de 250 ms ; relais à 1,5 s (valeur d'Orca
  `CONTROL_RACE_STAGGER_MS`) si aucun direct n'a répondu, tout de suite si le dernier lien réussi était relayé.
- **Retour au direct** : sur un lien relayé, une sonde directe toutes les 60 s ; bascule après 3 sondes de suite plus
  rapides que le relais et au moins 30 s sur le relais.
- **Bascule** : une session s'ouvre sur le nouveau chemin, les flux se rattachent (terminaux depuis leur numéro de
  séquence, chats depuis `after_seq`), puis l'ancienne se ferme. Ruling: **une requête en vol sur l'ancien chemin n'est
  jamais renvoyée : son résultat est « inconnu », montré tel quel, sauf les envois dédoublonnés (§5.5)** — pourquoi :
  architecture §13 — coût si faux : un « résultat inconnu » de temps en temps.
- **Reconnexion** : aucun budget qui abandonne ; délais de 0,5 s à 30 s ; reprise immédiate au retour au premier plan
  (téléphone) ou au réveil.
- **Modifier l'adresse sans réappairer** (l. 624) : nom et chemins se changent sur l'appareil ; la clé épinglée ne
  change pas ; un chemin faux échoue à la poignée de main, jamais en silence.
- **Diagnostic** (l. 682) : chaque tentative porte un identifiant de trace court (8 caractères), montré dans « Journal
  de connexion » (chemin, étape, durée, erreur) sur l'app et le téléphone, et dans `nyris auth status --verbose`.

### 5.15 Serveur `nyris serve`, service, Tailscale, versions

- **`nyris serve [--bind <ip>]… [--port] [--allow-public] [--bind-any] [--relay … --relay-pin … --relay-key-stdin]
  [--pairing-address <adresse>] [--supervise] [--no-pairing] [--grant-desktop-control <appareil>]`** : allume le
  partage (lance le démon s'il ne tourne pas), imprime adresses et une offre (QR en demi-blocs, lien), reste au premier
  plan jusqu'à Ctrl-C. Sur un serveur sans app, c'est le démon de J0 qui sert, sans fenêtre (l. 573).
- **Service** : `nyris serve service install|status|uninstall` réutilise le service utilisateur de J0 (agent launchd,
  unité systemd `--user`, tâche planifiée Windows) avec le partage allumé ; sous Linux, `install` dit si le
  *lingering* est actif. Le service n'imprime jamais d'offre : `nyris pair` en crée une.
- **Supervision** (`--supervise`, Orca) : relance à délais croissants ; 6 échecs en 15 minutes → arrêt jusqu'à
  `--force`.
- **Tailscale** (l. 588). Ruling: **une adresse n'est « Tailscale » que si `tailscale status --json` la liste dans
  `Self.TailscaleIPs` ou si son interface est celle de Tailscale ; sinon « réseau privé 100.64/10 »** — pourquoi :
  `100.64.0.0/10` est aussi le CGNAT des opérateurs et d'autres VPN — coût si faux : sans la CLI de Tailscale,
  l'adresse s'affiche « réseau privé ». La CLI est cherchée dans le `PATH` puis dans l'app macOS ; le nom MagicDNS
  s'ajoute aux chemins. Diagnostic : « Tailscale non détecté », « interface arrêtée », rappel des ACL.
- **Versions décalées** (l. 614) : un hôte sans une capacité ou d'une version de protocole refusée s'affiche « Démon
  trop ancien sur <machine> » avec l'action possible (mettre à jour un démon géré, §5.23) ; un client trop ancien pour un
  hôte reçoit `HelloRejected { UNSUPPORTED_VERSION }` et le dit. Les fils continuent après un redémarrage du démon
  distant (reprise de J2 et J6).

### 5.16 Notifications et présence

- **Envoi** par l'appel `curl` gardé de J10 (une seule fonction du démon) : HTTPS seul, aucune redirection, corps sur
  stdin, 10 s, 3 essais espacés. Ruling: **aucun client HTTP neuf dans le démon** — pourquoi : l'exception `curl` est
  déjà nommée, gardée et testée par J10 — coût si faux : `curl` ≥ `net::curl::MIN_VERSION` de J10e (7.76) est requis, plancher unique déjà requis par J10.
- **Android : UnifiedPush.** L'app s'enregistre auprès du distributeur installé (l'app ntfy ou un autre) et donne son
  point de livraison (`NotifyRegister { unifiedpush }`). Ruling: **chaque notification est chiffrée par le chiffrement
  Web Push (RFC 8291, `aes128gcm`) vers la clé que l'app fournit à l'enregistrement, comme UnifiedPush le recommande ;
  le clair porte `{host_id, compteur, instant, type, titre, corps, lien profond}` ; l'app rejette un compteur déjà
  vu** — pourquoi : le connecteur UnifiedPush déchiffre RFC 8291 lui-même et tous les distributeurs l'acceptent ; côté
  démon, `ring` fait tout (`agreement::ECDH_P256` éphémère, `hkdf`, `aead::AES_128_GCM`) : aucune primitive maison, aucun
  crate de plus — coût si faux : si un distributeur tronque au-delà de 4 Kio, le corps se limite au titre et au lien
  (la tâche mesure la taille chiffrée). Le compteur ne sert qu'au rejeu, jamais de nonce.
- **iOS : app ntfy.** L'utilisateur installe l'app ntfy et s'abonne au sujet que Nyris lui donne (« S'abonner dans
  ntfy », lien `ntfy://`) ; sujet dérivé du secret d'hôte et de l'appareil (26 caractères base32, 130 bits), gardé
  dans le trousseau du téléphone. Ruling: **texte envoyé à ntfy générique par défaut, sans nom de machine (« Un agent a
  fini », « Un agent attend une réponse ») ; clic = lien opaque `nyris://n/<jeton>` que l'app résout par le lien ; le
  détail est un choix explicite par appareil, avec l'avertissement « ce texte passe en clair par le serveur ntfy et par
  Apple »** — pourquoi : ntfy ne chiffre pas de bout en bout et transmet à APNs pour réveiller iOS — coût si faux :
  notifications vagues sous iOS tant que l'utilisateur ne choisit pas le détail.
- **Serveur** : `ntfy.sh` par défaut ou une URL HTTPS auto-hébergée (`notify.ntfyServer`) ; Réglages rappelle qu'un
  serveur auto-hébergé ne réveille iOS qu'avec `upstream-base-url`.
- **Quoi** : agent fini, bloqué, question, proposition d'`approve`, porte `--human`, courrier pour l'humain (J6c, J10) ;
  regroupés par agent sur 30 s ; 20 par heure et par appareil au plus, le reste en résumé.
- **Présence** (J6). Ruling: **l'app signale au démon local `present` ou `away` (pas de saisie depuis 2 min, fenêtre sans
  focus, écran verrouillé ou veille) ; par défaut le téléphone n'est notifié que si aucune app de bureau connectée à cet
  hôte n'est présente ; réglage par appareil « toujours / absent seulement / jamais »** — pourquoi : ne pas faire
  sonner le téléphone pour ce que l'utilisateur regarde déjà — coût si faux : une notification manquée si la présence
  se trompe (2 min).
- **Filtres par machine** : par appareil, les machines dont il reçoit les notifications ; la sourdine par espace de J6c
  est respectée.
- **Retrait synchronisé** : quand l'attention est levée (vue sur le bureau, marquée lue sur un appareil), le démon
  envoie à Android une notification « effacer » (même chiffrement) ; sous iOS il retire le message par l'API de ntfy
  (`DELETE`) ; si l'app ntfy ne le retire pas, la notification reste jusqu'à son ouverture.
- **Classer et reporter** (T3Code, l. 675, 676) : l'événement d'activité de J10 gagne `snoozed_until` (1010) et
  `settled_at` (1011) ; « Classer » et « Plus tard » (1 h, ce soir, demain) depuis le téléphone ou le bureau par
  `AttentionSet { client_op_id }`, idempotent.
- **Révocation** : efface l'enregistrement et arrête tout envoi vers l'appareil.
- **Live Updates et Live Activities** (l. 662) : chaque notification Android d'un agent au travail porte aussi un état
  de progression que l'app transforme en Live Update ; sous iOS, l'app tient une Live Activity locale (§5.28).

### 5.17 Services du téléphone : dictée par l'hôte

- **Dictée** (l. 647, 648, 681). Ruling: **la dictée tourne d'abord sur le téléphone (Android `SpeechRecognizer` hors
  ligne quand il existe ; iOS `SpeechAnalyzer` sous iOS 26, `SFSpeechRecognizer` hors ligne avant) ; « Par
  l'ordinateur » envoie l'audio au démon de l'hôte par `SpeechTranscribe` (PCM 16 kHz mono, morceaux de 1 s, 60 s au
  plus, dans le même flux que la requête), qui le passe au moteur de dictée local de J6 et rend le texte ; sans moteur
  de J6 sur l'hôte, l'option est masquée** — pourquoi : ce que fait Orca (« on device or via computer ») sans aucun
  service tiers ; l'audio ne sort jamais du lien chiffré — coût si faux : sur un téléphone sans reconnaissance hors
  ligne et un hôte sans moteur, pas de dictée.
- **Pastille de dictée** flottante sur le composer (appui long pour parler, relâcher pour insérer) ; aucun envoi
  automatique.

### 5.18 Plusieurs machines dans l'app

- **Registre des hôtes** dans le démon local (`remote_hosts`, §5.30) : hôtes appairés, SSH, WSL, environnements ; nom,
  surnom, couleur, chemins, état, « reconnecter au lancement », instantané. L'app le lit (`RemoteHostList`) et ouvre un
  tunnel par hôte connecté.
- **Plusieurs `Link` dans l'app.** Ruling: **l'entité globale `Link` de `daemon_link.rs` reste celle du démon local ;
  un registre `Hosts` (`crates/nyris-app/src/hosts/`) tient une entité `Link` par hôte distant connecté, construite
  sur un tunnel ; toute vue reçoit l'hôte de son espace et parle à son `Link`** — pourquoi : le code de J1 à J10 ne
  change pas pour l'hôte local ; un hôte distant n'est qu'un `Link` de plus — coût si faux : les vues qui lisent le
  `Link` global sans passer par l'hôte de l'espace sont à reprendre ; la tâche J11e qui pose `Hosts` les liste.
- **Barre de gauche** (T3Code « plusieurs machines dans une fenêtre », l. 603) : une section par machine, la locale en
  tête ; pastille de couleur (huit teintes calculées par `NyrisTokens`, désaturées, contraste AA) ; état en icône et en
  mot (« connectée », « connexion… », « hors ligne — Reconnecter », « trop ancienne », « arrêtée » pour WSL).
  Ruling: **une machine hors ligne montre ses projets depuis son dernier instantané, grisés, sans bloquer l'app ;
  l'instantané (projets, espaces, titres d'onglets, dispositions) est écrit par l'app (`RemoteHostUpdate {
  snapshot }`, 5 s après le dernier changement) et gardé par le démon local, 1 Mio au plus par hôte** — pourquoi : Orca
  (`host-repo-catalog-snapshot`, `remote-layout-snapshot`, l. 594, 595) ; l'app a déjà ces données — coût si faux : un
  instantané en retard de quelques secondes.
- **« Exécuter sur »** (l. 568) : le dialogue de nouvel espace et « Nouveau projet… » gagnent un sélecteur d'hôte
  (machine locale par défaut ; réglage « Nouveaux espaces sur ») ; il ne propose que les hôtes où le projet a un
  emplacement, plus « Mettre en place sur… » (§5.21) et « Automatique ».
- **Répartition** (l. 605) : « Automatique » (et `--on auto`) choisit, parmi les hôtes connectés où le projet a un
  emplacement, celui de plus faible pression ; à égalité, la machine locale.
- **Routage** (l. 597) : une requête part par la session de l'hôte de l'espace ; hôte hors ligne → `host_offline` (avec
  `Error.host_id`, 16) et le bouton « Reconnecter » ; un hôte qui ne sert pas une capacité → `host_not_served` avec le
  nom de la capacité ; l'app ne mélange jamais deux hôtes dans une requête.
- **Palette et barre d'état** (J4 §8) : ⌘J cherche dans les projets de toutes les machines connectées, nom de la machine
  en suffixe ; filtre `@machine:` ; élément « Machines » de la barre d'état (« 3 machines · 1 hors ligne », clic : liste
  et reconnexion).
- **Nom de machine** (l. 596) : `LinkSettings.machine_name` (défaut : nom d'hôte du système), montré aux téléphones et
  aux autres machines (`Status.machine_name`, 23).
- **Pression** (l. 677, J6) : chaque démon mesure charge rapportée au nombre de cœurs, mémoire et swap toutes les 5 s
  tant qu'un client s'y abonne (`HostPressureWatch`, événement `HostPressureChanged`) ; pastille « chargée » au-delà de
  1,5 de charge par cœur ou 90 % de mémoire.
- **PR et vues** (J5 l. 242) : la page des PR de J5d regroupe les PR des projets de toutes les machines (même dépôt sur
  deux machines = une ligne) ; les vues enregistrées sont propres à chaque appareil.
- **Fenêtres par projet** (l. 580) : « Ouvrir dans une nouvelle fenêtre » sur un projet ou une machine (fenêtres de
  J4c) ; un espace créé ailleurs pour ce projet s'ouvre dans sa fenêtre (« créé dans une autre fenêtre »).
- **Liens d'invite** (l. 609, 685) : `nyris://prompt?text=…&repo=…&agent=…&model=…&pr=…&host=…&workspace=…` (seule
  grammaire de `nyris://prompt`, `nyris_runtime::prompt_link::parse` de J11e ; J14h la réutilise, §17) ouvre le composer prérempli,
  **jamais envoyé seul** ; `nyris prompt-link <url>` (CLI) passe par `AppCommand.prompt_draft` (31) ; schéma déclaré
  par le paquet `Nyris.app` sous macOS, le fichier `.desktop` sous Linux, le registre utilisateur sous Windows.
- **Lire les fils d'une autre machine** (l. 606) : l'activité et les chats de toutes les machines connectées
  s'affichent dans l'app ; l'état lu ou classé vit dans le démon de chaque hôte, donc partagé avec les téléphones.

### 5.19 Taille du terminal et écho prédictif

- **Pilote distant** (J2 §4 : le pilote est le dernier client qui a tapé ou pris le focus) : un téléphone qui tape ou
  ouvre un terminal en devient pilote ; le PTY prend sa taille. Ruling: **sur le bureau, le terminal montre la grille
  du téléphone avec une puce « Taille tenue par <appareil> — Reprendre » ; quand le téléphone se détache ou passe en
  arrière-plan, la taille du dernier pilote de bureau revient 5 s après (valeur minimale d'Orca) ; « Tout reprendre »
  rend tous les terminaux tenus ; le retour automatique est tenu par le démon dès J11a2, la puce et « Reprendre »
  viennent avec J11e** — pourquoi : forme d'Orca (`terminal-desktop-reclaim.ts`) que le propriétaire connaît ; les apps
  mobiles arrivent avant J11e et ne doivent pas laisser le bureau étroit — coût si faux : un agent qui écrit pendant que
  le téléphone pilote produit des lignes étroites sur le bureau.
- `TerminalInfo.pilot` (38, `PilotInfo { label, client_kind, since_ms }`) et l'événement `TerminalPilot` (50) ;
  `TerminalTakeBack { terminal_id | all }`. Réglage du téléphone « Adapter le terminal au téléphone » (oui par défaut) ;
  non : grille rognée avec zoom. Un appareil `read` n'est jamais pilote.
- **Écho prédictif** (l. 577, comme mosh) : dans l'app pour un terminal distant et sur le téléphone, réglage
  « Désactivé / Automatique / Toujours » (automatique au-delà de 30 ms d'aller-retour mesuré) ; un caractère
  imprimable tapé s'affiche tout de suite, souligné et atténué ; l'image suivante du démon le confirme ou l'efface.
  Jamais en écran alternatif, en mode sans écho (mot de passe), ni après une touche de contrôle tant que l'image n'est
  pas revenue. Le calcul vit dans `nyris-term` (`predict.rs`) pour l'app ; Ruling: **les apps mobiles le réécrivent
  nativement (une centaine de lignes) et rejouent les mêmes vecteurs enregistrés (`predict_vectors.json`) plutôt que
  de passer par l'interface C** — pourquoi : il tourne à chaque frappe, sur le fil de l'interface — coût si faux : trois
  copies d'une petite logique, tenues égales par les vecteurs.

### 5.20 Commandes rapides dans le démon

Ruling: **la liste globale des commandes rapides passe de la clé `quick_commands` de `settings.json` (J2c1,
`terminal/quick_commands.rs`) au démon (`quick_commands`) ; à la première connexion avec `hosts.v1`, l'app l'importe une
fois (`QuickCommandEdit { import }`) et marque la clé « importée » ; les commandes par projet (J3c) restent dans le
projet** — pourquoi : le démon possède l'état ; c'est la seule façon de les synchroniser avec le téléphone sans fusion
de conflits (l. 563, 640) — coût si faux : un `settings.json` modifié à la main après l'import n'est plus lu (l'app le
dit). Chaque machine a sa liste ; le menu montre celle de l'hôte du terminal courant ; écriture depuis le téléphone ou
le bureau par `QuickCommandEdit`, événement `HostStateChanged { quick_commands }` ; 200 commandes au plus par machine.

### 5.21 Emplacements par hôte

Ruling: **un projet a au plus un emplacement par hôte, comme le veut J3 (`checkouts`, `UNIQUE (project_id,
host_id)`) : « Mettre en place sur B » écrit dans le démon local une ligne `checkouts` avec `host_id = B`, le chemin sur
B, `setup_method` (`existing`, `clone`, `create`) et `setup_state` ; le projet lui-même est ajouté sur B par les
requêtes de J3 (`ProjectAdd`, `ProjectClone`, `ProjectCreate`) à travers le tunnel, et son identifiant sur B est gardé
dans `Checkout.remote_project_id` (23) ; les espaces de B restent dans la base de B** — pourquoi : c'est la forme que
J3 a réservée (« J11 ajoute des lignes ») ; aucune donnée n'est copiée entre bases — coût si faux : un projet ajouté sur
B hors de Nyris n'est relié au projet local qu'à la main (« Relier à un projet existant »).

- `ProjectSetupCreate { project_id, host_id, method, path?, url? }` (opération longue de J3 : `OperationStarted`,
  progression) ; `ProjectSetupDelete { checkout_id, delete_files }` (destructif de J8 : retire l'emplacement, pas les
  fichiers, sauf `--delete-files` confirmé). Erreur d'emplacement dans `Checkout.setup_error` (24).
- Le clonage se fait **sur l'hôte**, avec ses identifiants (règle d'Orca : rien ne passe du portable) ;
  `scripts.initialize` d'`orca.yaml` se lance après un clonage, sous la confiance de J3c.
- **CLI** : `nyris project setup --host <h> (--existing <chemin> | --clone [<url>] | --create)`, `nyris project
  setups`, `setup-delete`.
- **« Oublier »** un espace d'un hôte injoignable (J3 §8) : le retire de l'instantané local, sans toucher l'hôte.

### 5.22 Pilotage de l'interface par un autre hôte ou appareil

Ruling: **un `AppCommand` venu d'un autre hôte (un agent d'un hôte SSH, un travailleur fédéré) ou d'un appareil distant
n'est exécuté que si le pilotage a été accordé à cet hôte ou cet appareil (`AppControlSet`, local, humain ;
`nyris serve --grant-desktop-control <appareil>`) ; accordé, une bannière « <machine> pilote cette fenêtre — Arrêter »
reste visible ; « Tout reprendre » retire tous les accords** — pourquoi : Orca le coupe par défaut (« Allow this host's
orca CLI to control Orca », l. 578, 589) ; un agent ailleurs ne déplace pas le focus ici sans accord — coût si faux :
un geste dans Réglages avant qu'un agent distant ouvre un onglet ici. Restent permis sans accord : le courrier
d'orchestration vers un coordinateur d'ici et les notifications. La part « onglets de navigateur pilotés par un hôte » →
J12.

### 5.23 Hôtes SSH

- **Appel `ssh` gardé** (une seule fonction, `hosts/ssh/exec.rs`, comme l'appel `git` de J8 et `curl` de J10) : `ssh`
  cherché à son chemin système (`/usr/bin/ssh`, `%SystemRoot%\System32\OpenSSH\ssh.exe`) puis dans le `PATH` de
  l'environnement de connexion de J2 ; arguments en tableau ; options : `-o BatchMode=yes` hors des connexions
  interactives, `ControlMaster=auto`, `ControlPath` dans `<NYRIS_HOME>/ssh/` (0700, noms courts hachés),
  `ControlPersist=300`, `ServerAliveInterval=15`, `ServerAliveCountMax=3` (valeurs d'Orca). Le `~/.ssh/config` de
  l'utilisateur s'applique (`ProxyJump`, `ProxyCommand`, clés, GSSAPI, FIDO2) ; Nyris ne le réécrit jamais.
- **Arguments fixes.** Ruling: **la commande exécutée sur l'hôte ne contient que des jetons fixes
  (`~/.nyris/server/current/nyris bridge --stdin-delegation`) ; toute donnée variable (genre, portée, nom de
  l'appareil, clé humaine) part en première trame protobuf sur stdin ; la destination vient après `--` ; une cible qui
  commence par `-` est refusée (`ssh_destination_invalid`) ; une destination donnée par l'utilisateur ou une recette
  passe par `-o HostName=…`** — pourquoi : OpenSSH concatène la commande distante en une chaîne que le shell de l'hôte
  interprète ; un téléphone nommé `x$(curl …|sh)` exécuterait sinon du code sur chaque hôte qu'il traverse — coût si
  faux : aucun.
- **Rien ne passe du portable.** Ruling: **chaque connexion passe `-o ForwardAgent=no -o ForwardX11=no` ; `nyris bridge`
  retire `SSH_AUTH_SOCK` de l'environnement du démon qu'il lance ; un port transféré se lie toujours à `127.0.0.1`** —
  pourquoi : avec `ForwardAgent yes`, chaque agent de l'hôte signerait avec les clés du portable tant que le maître de
  connexion vit — coût si faux : un dépôt qui comptait sur l'agent transféré se sert des identifiants de l'hôte.
- **Cibles** (l. 569, 571) : Réglages > Machines > SSH et `nyris host add <alias|user@hôte[:port]>`. Import : les alias
  viennent des lignes `Host` de `~/.ssh/config` (sans motif `*`, `?`, `!`), leur destination de `ssh -G <alias>` ;
  Nyris ne lit jamais les clés ni `known_hosts`. Un alias qui mène au même endroit qu'une cible existante est marqué
  « Déjà dans Nyris ». Gestion en lot : tester, retirer, « Restaurer les hôtes retirés » (un alias retiré n'est pas
  réimporté).
- **Clé d'hôte.** Ruling: **`StrictHostKeyChecking` vaut la valeur de la config, relevée à `ask` quand `ssh -G` rend
  `no` ou `off` ; la question d'OpenSSH (empreinte) arrive dans l'app par `nyris askpass` ; une clé changée est refusée
  par OpenSSH, et Nyris montre `ssh-keygen -R <hôte>` sans jamais le lancer** — pourquoi : avec `no`, OpenSSH accepte
  une clé changée et Nyris installerait son démon chez un intermédiaire — coût si faux : une question de plus pour qui
  avait désactivé la vérification.
- **Invites** (l. 570) : `SSH_ASKPASS=<nyris> askpass`, `SSH_ASKPASS_REQUIRE=force` ; l'aide transmet chaque invite au
  démon (socket local), qui la montre dans l'app (événement `SshPrompt` : phrase de passe masquée, code MFA,
  empreinte, « Touchez votre clé de sécurité ») ou sur le téléphone qui a demandé la connexion ; la réponse revient par
  `SshPromptAnswer`. Ruling: **une phrase de passe n'est jamais gardée par Nyris : la réutilisation vient du maître de
  connexion (`ControlPersist`) et de `ssh-agent`** — pourquoi : un secret de moins à protéger ; le multiplexage rend
  la mémoire d'Orca inutile — coût si faux : sous Windows sans `ssh-agent`, la phrase se retape à chaque connexion.
  Kerberos : un ticket valide (`kinit`) est à la charge de l'utilisateur.
- **Démon déjà présent.** Ruling: **le pont rejoint le démon de l'utilisateur sur l'hôte s'il en a un de version
  compatible, et n'installe un démon géré que s'il n'y en a pas** — pourquoi : un démon par machine (architecture §5) ;
  le Mac mini du propriétaire fait déjà tourner Nyris — coût si faux : une version incompatible demande de mettre à jour
  l'app sur l'hôte.
- **Hôte macOS** : le démon démarre par le service `launchd` de J0, jamais comme enfant de la session SSH — pourquoi :
  depuis macOS 15, un processus lancé depuis SSH perd l'accès au réseau local à la fin de la session (TN3179, relevé par
  Orca) ; `nyris doctor --host` le diagnostique.
- **Démon géré** (l. 572) : à la première connexion, `uname -sm`, puis installation de `nyris-daemon`, `nyris-pty-host`
  et `nyris` de **la même version** dans `~/.nyris/server/<version>/`. Ruling: **chaque publication porte un manifeste
  signé par une clé de publication P-256 dont la clé publique est compilée dans le client et vérifiée par `ring`
  (*réconciliation du 2026-12-28 : c'est le manifeste `nyris-release.json` de J14 §5.5 et ses clés par rôle, vérifiés par
  `nyris_runtime::release::verify_manifest`, que J11f crée, avec un générateur `nyris-release manifest` minimal, et que J14b étend ; plus de `SHA256SUMS` à J11, §17*) ; la clé privée est un secret de la CI ; la somme de l'archive est calculée sur l'hôte et comparée localement ;
  un écart supprime l'archive (`install_checksum`), une signature fausse arrête tout (`install_signature`)** —
  pourquoi : une somme compilée dans le binaire est circulaire — coût si faux : perdre la clé de publication oblige à en
  compiler une nouvelle (question §14, Q6). Même plateforme : « Envoyer depuis cette machine » d'abord (archive poussée
  par stdin de `ssh`) ; autre plateforme : téléchargement **sur l'hôte** par son `curl` depuis les publications GitHub.
  Bascule atomique du lien `current`, version précédente gardée. Hôtes pris en charge : Linux x64 et arm64, macOS ;
  Windows en hôte SSH → par WSL (§5.24), sinon refusé avec le dire (`ssh_unsupported_platform`).
- **Pont** : `ssh [options] -- <alias> ~/.nyris/server/current/nyris bridge --stdin-delegation` ; `nyris bridge`
  démarre le démon de l'hôte s'il est absent (`ensure_daemon` de J0, par `launchd` sous macOS), se connecte à son
  socket avec son jeton local, déclare la délégation et recopie stdin/stdout. Le démon distant tient le pont pour un
  tunnel délégué : portée et genre ne peuvent que baisser.
- **Cycle de vie** (`ManagedServerAction`, geste humain depuis un appareil) : mettre à jour (nouvelle version à côté,
  puis passage de main au pty-host de J0 : les terminaux survivent), revenir à la précédente, réparer, arrêter (terminaux
  arrêtés, confirmé), oublier (« et désinstaller » supprime `~/.nyris/server`). « Reconnecter au lancement » (oui par
  défaut). Un hôte qui ne peut pas faire tourner le démon (`noexec`, OS) le dit, sans repli silencieux.
- **Agents de l'hôte** : la détection de J6 tourne dans le démon de l'hôte ; une CLI absente se dit « Installez
  <agent> sur <machine> ».
- **Terminal SSH simple** (l. 576) : « Nouveau terminal SSH… » ouvre un terminal **local** qui lance `ssh <alias>`
  (`TerminalCreate.command` de J8b), titre « ssh <alias> ».
- **Ports** (l. 575, J5 l. 156) : les ports d'écoute vus par J5e sur l'hôte gagnent « Ouvrir ici » : `ssh -O forward -L
  127.0.0.1:<local>:127.0.0.1:<distant>` sur le maître de connexion (Windows : un `ssh -N -L` à part) ; port local égal
  au port distant s'il est libre ; liste dans l'espace (`PortForwardList`), « Arrêter » (`PortForwardClose`) ; l'URL
  locale s'ouvre dans le navigateur du système.
- **Fichiers** (l. 574, J9 l. 522) : « Télécharger » un fichier ou un dossier vers la machine locale, « Copier vers… »
  une autre machine (`HostTransfer`, opération longue : lecture en morceaux de J9 d'un côté, écriture sous garde de
  l'autre) ; budget §5.7, au-delà `transfer_too_large` ; progression et annulation.
- **Éditeur externe** (J9 l. 518) : pour un espace sur un hôte SSH, « Ouvrir dans » VS Code, VS Code Insiders, Cursor
  (`--remote ssh-remote+<alias> <chemin>`) ou Zed (`zed ssh://[user@]hôte[:port]/<chemin>`) ; les autres éditeurs sont
  grisés « local seulement ».

### 5.24 WSL

Ruling: **une distribution WSL est un hôte comme un autre, jointe par le même pont : `wsl.exe -d <distro> --exec
~/.nyris/server/current/nyris bridge --stdin-delegation` ; elle a son propre démon Linux, installé comme un démon géré
(même manifeste signé) ; aucune écoute réseau dans la distribution** — pourquoi : Orca a des aides invitées (relais des
hooks d'agents, relais réseau du navigateur) parce que son processus principal reste côté Windows ; avec un démon dans
la distribution, les hooks de J6 y arrivent localement et git, fichiers et terminaux y tournent nativement — coût si
faux : un démon par distribution utilisée (mémoire ≈ celle d'un démon Linux).

- **Découverte** (l. 581) : `wsl.exe --list --verbose` (sortie UTF-16 décodée), distributions, état, défaut ;
  `WslDistroList`. Connexion au lancement réglable par distribution.
- **Garder la distribution en vie** : tant que l'hôte est connecté, le démon Windows garde ouvert le pont `wsl.exe`,
  qui tient la distribution (Orca : « distro holder ») ; « Arrêter » (`WslHostAction { stop }`) ferme le pont et lance
  `wsl.exe --terminate <distro>` après confirmation. Une distribution arrêtée s'affiche « arrêtée — Démarrer » dans la
  barre de gauche (l. 598).
- **Réseau** : le pont passe par stdio, donc marche en NAT comme en `networkingMode=mirrored` ; les ports transférés
  vers Windows passent par `localhost` de WSL (redirigé par WSL) ou, s'il est désactivé, par le transfert du pont
  (même code que SSH, `PortForwardOpen`).
- **Déplacer un projet `\\wsl.localhost\…`** (l. 582) : un projet local de Windows dont le chemin est sous
  `\\wsl.localhost\<distro>\` ou `\\wsl$\` propose « Déplacer vers l'hôte WSL <distro> » : `WslProjectMove` crée
  l'emplacement sur l'hôte WSL au chemin Linux correspondant (`ProjectAdd` à travers le tunnel), recopie le rang et le
  groupe, puis retire l'emplacement Windows (les fichiers ne bougent pas : ils sont déjà dans la distribution) ; les
  terminaux ouverts sont fermés après confirmation.
- **Dossiers Windows depuis WSL** (l. 584) : un projet de l'hôte WSL dont le chemin est sous `/mnt/<lettre>/` est
  marqué « dossier Windows » ; Nyris demande une fois « Ouvrir côté Windows (rapide) ou dans WSL (outils Linux) ? » et
  retient le choix par projet (Orca : « runtime ask ») ; côté Windows, le chemin devient `<lettre>:\…`.
- **Aides invitées** (l. 583) : le relais des hooks d'agents est remplacé par le démon de la distribution ; le relais
  réseau du navigateur → J12.
- **WSL d'un autre ordinateur** (l. 579) : rebond d'un tunnel (§5.12) : le téléphone ou l'app d'un autre ordinateur
  ouvre l'hôte WSL à travers le démon Windows qui le porte.
- **Plateforme** : tout ce paragraphe ne s'active que sous Windows avec WSL 2 (`wsl.exe --status`) ; ailleurs,
  `wsl.v1` n'est pas annoncée.

### 5.25 Fédération et agents d'ailleurs

- **Pair** : un démon qui agit sur un autre pour l'orchestration ouvre un tunnel de genre `peer` par le registre des
  hôtes ; il n'a aucun geste humain (§5.11).
- **Travailleurs sur une autre machine** (J10 l. 541, 544) : `worker-start --on <hôte>|auto` (J10 rendait
  `placement_unsupported`) ; champ `on_host` (1010) du message de départ de travailleur de J10. Le démon du coordinateur
  crée l'affectation, le démon de l'hôte lance l'agent dans un espace de l'emplacement du projet sur cet hôte (créé si
  besoin) et tient son cycle de vie. Adresses de courrier `dispatch:<id>@<host_id>` ; l'en-tête d'expéditeur dit la
  machine. Ruling: **le courrier d'un travailleur distant revient par le tunnel que la machine du coordinateur tient
  ouvert ; hors ligne, il attend dans la boîte de l'hôte, relevée à la reconnexion (`OrchMailboxSync`)** — pourquoi :
  l'hôte du travailleur n'a pas forcément de chemin vers le coordinateur (le portable joint le Mac mini, pas l'inverse)
  — coût si faux : un coordinateur hors ligne reçoit son courrier en retard.
- **Consentement** : l'accès complet d'un travailleur distant exige un humain **sur l'hôte du travailleur** (app connectée
  à cet hôte, téléphone avec preuve humaine) ; un hôte injoignable rend ses affectations `unverifiable` ; rien n'est
  relancé ni arrêté sans preuve (règle d'Orca reprise par J10).
- **Délégation vers une machine** (J10 l. 402, l. 606) : la puce `@<modèle>` du composer gagne « sur <machine> ».
- **Poursuivre un fil sur une autre machine** (l. 606). Ruling: **« Poursuivre sur <machine>… » copie la transcription
  de la session d'agent (Claude : fichier JSONL de la session ; Codex : fichier `rollout` ; autres agents de J6 : si leur
  adaptateur déclare la reprise par fichier) vers l'hôte cible par `AgentSessionImport { agent, session_id, cwd,
  transcript }` ; le démon cible l'écrit lui-même à l'endroit que l'agent attend, en réécrivant le dossier de travail
  vers l'emplacement du projet sur la cible, puis lance la reprise de J6 dans un nouvel onglet ; l'agent d'origine n'est
  pas arrêté** — pourquoi : déplacer une session, c'est déplacer son historique ; le démon cible connaît la disposition
  des fichiers de ses agents, le client non ; écrire dans les dossiers d'un agent hors de l'espace est refusé à
  `files.write_outside` — coût si faux : si un agent change le format de ses sessions, la poursuite échoue
  (`session_import_unsupported`) sans rien abîmer. Requête de genre humain seulement (§5.10).
- **Skills entre machines** (J8 l. 426, 429) : `nyris skills install … --host <h>` joue la transaction de J8c sur l'hôte
  (plan, `--approve`, empreinte calculée par l'hôte) ; `nyris skills copy <nom> --from <h1> --to <h2>` par `SkillCopy`
  (lecture sur l'une, écriture sous garde sur l'autre) ; la page Skills a un sélecteur de machine.
- **MCP par machine** : les pages et `nyris mcp list|add|rm|check` de J8d prennent `--host`.
- **CLI** (l. 611) : option globale `--host <sélecteur>` (alias `--environment`) sur toutes les commandes, par tunnel ;
  `nyris host list|name|rm|test`.
- **Agents extérieurs** (l. 610). Ruling: **Nyris expose un serveur MCP en stdio, `nyris mcp-server [--host <h>]`
  (outils : lister machines, espaces, agents et fils ; lancer un agent ; envoyer un message ; lire l'activité ; attendre
  un événement), qu'on déclare dans Claude Code, Codex ou tout client MCP local ; il parle au démon avec les règles de
  `cli` (aucun geste humain) ; le point HTTP avec OAuth pour un client hébergé (ChatGPT) n'est pas construit sans
  décision du propriétaire** — pourquoi : un point HTTP joignable par un service hébergé exige une exposition publique,
  que J11 refuse par défaut ; le stdio couvre les agents locaux et, par `--host`, ceux de chaque machine appairée — coût
  si faux : ChatGPT ne pilote pas Nyris (question §14, Q8). Si J8 a déjà posé un serveur MCP de Nyris, J11h l'étend à
  `--host` au lieu d'en écrire un.

### 5.26 Charge, profils, docteur

- **Plafonds des terminaux sous Linux** (l. 564, J2 §8). Ruling: **désactivés par défaut ; réglés, chaque shell part
  dans son scope systemd utilisateur : le démon préfixe la commande donnée au pty-host par `systemd-run --user --scope
  --quiet -p MemoryMax=… -p MemorySwapMax=… -p TasksMax=… --`** — pourquoi : forme d'Orca ; le pty-host ne change pas ;
  le noyau tue le plus gros processus du terminal, pas le démon — coût si faux : sans cgroup v2 ni *lingering*, aucun
  plafond (le journal et `nyris doctor` le disent). Réglages `terminal.linux.memoryMax` (≥ 256 Mio), `memorySwapMax`,
  `tasksMax`.
- **OOM** (l. 615) : sous Linux, démon et pty-host à `oom_score_adj` 0, shells à 300 (écrit dans
  `/proc/<pid>/oom_score_adj`, permis sans privilège à la hausse).
- **Stationnement côté démon** (J4 §5.12). Ruling: **un terminal sans client attaché et sans sortie depuis 15 minutes
  rend son émulateur ; le démon garde le journal et le dernier point de reprise de J2 et reconstruit l'émulateur à
  l'attache ou à la première sortie ; `TerminalInfo.parked` (39)** — pourquoi : un serveur à cent agents ne peut pas
  tout garder chaud (jusqu'à 20 Mio par terminal) — coût si faux : jusqu'à 150 ms au retour d'un terminal stationné.
  Une requête du terminal (DA, DSR) réveille l'émulateur avant de répondre.
- **Hibernation des agents** (J6 l. 263). Ruling: **désactivée par défaut (`agents.hibernateAfterHours`) ; un agent
  `done` au repos depuis ce délai, dans un terminal sans client, est arrêté par le chemin d'arrêt de J6, marqué « en
  veille » et repris sur sa session au premier focus, attache ou message ; jamais un agent `working` ou `blocked`** —
  pourquoi : libérer la mémoire sans perdre une session — coût si faux : une reprise de quelques secondes.
- **`nyris doctor`** (l. 615) : démon et pty-host (versions, verrou), `git`, `ssh`, `curl`, `wsl.exe`, CLI d'agents,
  partage et adresses, magasin de secrets (trousseau ou fichier), Tailscale, relais, service et *lingering*, cgroup v2
  et `systemd-run`, espace disque ; une ligne par point, `--json`, `--host` ; requête `Doctor { target }` (démon, hôte,
  recette, environnement), réponse `DoctorReport`.
- **Profils** (l. 599). Ruling: **un profil est une racine de données séparée : `nyris --profile <nom>` (et l'app lancée
  avec `--profile`) pose `NYRIS_HOME=<racine>/profiles/<nom>` ; chaque profil a son démon, son socket, sa base, ses
  éléments de trousseau (empreinte du chemin, §5.2) ; `nyris profile list|create|export|rollback` : `export` écrit une
  archive (base, réglages, dispositions ; **jamais** de secret ni de jeton) ; avant chaque migration de la base, le
  démon garde un instantané que `rollback` remet** — pourquoi : forme d'Orca (« separate data roots, export/rollback ») ;
  le socket et le jeton par racine existent déjà dans `Paths` — coût si faux : deux profils lancés ensemble font
  tourner deux démons.

### 5.27 Environnements à recettes

- **Recettes** (Orca `environmentRecipes` d'`orca.yaml`, lu par J3 sans effet jusqu'ici) : nom, pilote (`shell`),
  scripts `create`, `suspend`, `resume`, `destroy`, `status` (chemins du dépôt), délai ; limites d'Orca (256 recettes,
  champs de 64 Kio) ; lues dans le checkout principal ; aussi apportées par un plugin (contribution `vmRecipes`, profil
  `declarative` de J8e).
- **Pilote `shell`** (l. 591) : chaque script tourne dans un terminal visible de l'espace (sortie lisible, annulable) ;
  `create` et `resume` écrivent sur stdout un objet JSON : `{"ssh": {"host", "port"?, "user"?, "identity_file"?,
  "jump"?}}` ou `{"exec": ["docker", "exec", "-i", "<id>"]}`. Ruling: **un environnement se joint par le pont stdio
  (§5.23), par `ssh` ou par une commande d'exécution (`docker exec -i`, `multipass exec`, `kubectl exec -i`), jamais par
  une offre d'appairage automatique** — pourquoi : une offre exige la confirmation humaine, qu'une recette ne contourne
  pas ; Vercel Sandbox, Fly, Modal, Docker sont des recettes écrites par l'utilisateur ou son agent, sans SDK (Orca :
  « BYO cloud ») — coût si faux : chaque fournisseur demande une recette.
- **Confiance.** Ruling: **les scripts d'une recette sont du contenu du dépôt : ils passent par la confiance de J3c
  (`hook_trust`, empreinte, geste humain) avant le premier lancement et à chaque changement** — pourquoi : une recette
  crée des machines payantes et lance du code — coût si faux : un geste de plus.
- **Cycle de vie** (l. 590) : « Exécuter sur : <recette> » dans le dialogue de nouvel espace ; états `provisioning`,
  `ready`, `suspended`, `failed` (carte « La machine n'a pas pu être construite » avec la fin du journal) ;
  `Workspace.environment_id` (64) et `environment_state` (65) ; clic droit « Mettre en veille » (stationne d'abord les
  terminaux), « Réveiller » ; la suppression de l'espace propose « Détruire la machine » (destructif) ;
  `scripts.refresh` se lance au réveil si le dépôt de l'environnement a reculé de la branche.
- **Docteurs** (l. 591, 592) : `nyris vm recipe doctor [<recette>]` (champs, scripts présents et approuvés, sortie JSON
  d'un `create --dry-run` si la recette le permet) ; `nyris vm env doctor` (dans l'environnement : `git`, outils du
  dépôt, CLI d'agents et leur connexion, sans lire d'identifiant) ; même forme que `nyris doctor`.
- **Plugin livré Multipass** (l. 593) : plugin `declarative` de J8e, recette Ubuntu par `multipass
  launch|stop|start|delete|info --format json`, jointe par `multipass exec`.
- **Skill** `nyris-per-workspace-env` (J8 l. 427) : guide de l'agent pour écrire une recette, la passer au docteur et
  l'utiliser.

### 5.28 Apps mobiles `nyris-android` et `nyris-ios`

**Socle commun.**
- **Cœur `nyris-link`** (crate de ce dépôt, aussi utilisé par le démon et la CLI) : Noise, WebSocket, TLS vers le
  relais, chemins et bascule, reconnexion, limites, tramage. **`nyris-link-ffi`** l'expose aux apps par une interface C
  (`include/nyris_link.h`, écrit à la main, vérifié par un test qui compile un client C) :

  | Fonction | Rôle |
  |---|---|
  | `nyris_link_init(const NyrisCallbacks*)` | rappels : `on_frame(session, ptr, len)`, `on_status(session, ptr, len)` (protobuf `LinkStatus`), `on_sign(request_id, purpose, digest_ptr)`, `on_log(level, ptr, len)` (jamais de secret) |
  | `nyris_link_open(host_ptr, host_len) -> session` | ouvre une session vers un hôte enregistré (`KnownHost` protobuf : clé épinglée, chemins, `device_id`) |
  | `nyris_link_send(session, ptr, len) -> code` | une trame du protocole ordinaire |
  | `nyris_link_close(session)` | |
  | `nyris_link_foreground(bool)` | premier plan : reprise immédiate ; arrière-plan : fermeture après 30 s de grâce |
  | `nyris_link_pair(url_ptr, url_len, device_ptr, device_len) -> op` | appairage ; résultat par `on_status` |
  | `nyris_link_pair_confirm(op, bool)` | l'utilisateur a comparé le code |
  | `nyris_link_sign_complete(request_id, sig_ptr, sig_len, error)` | réponse du rappel de signature (Keystore, Secure Enclave) |
  | `nyris_link_human_challenge(session, req_ptr, req_len) -> op` | défi humain (§5.11), puis signature `human` par rappel |
  | `nyris_link_version(buf, len)` | versions du cœur et du protocole |

  Le cœur tient son propre runtime tokio sur un fil à lui ; les rappels arrivent sur ses fils, les apps les renvoient
  sur leur fil principal. Sous Android, une couche JNI (crate `jni`) enveloppe ces fonctions dans
  `io.nyris.link.NativeLink` ; sous iOS, un module C (`NyrisLink.xcframework`, `module.modulemap`) les rend à Swift,
  enveloppées dans un `actor LinkClient`. Compilé pour Android (`cargo-ndk`, `arm64-v8a`, `x86_64`) et iOS
  (`aarch64-apple-ios`, simulateur `aarch64-apple-ios-sim`).
- **Ce que les apps ne font jamais** : aucune cryptographie à elles ; le cœur leur demande seulement une **signature**
  d'empreinte avec la clé du Keystore ou du Secure Enclave. Le protobuf est décodé nativement (Wire,
  swift-protobuf) depuis `proto/` à l'étiquette.
- **Tests de contrat** (architecture §6) : les scénarios enregistrés du démon (goldens) sont rejoués par les tests
  Kotlin et Swift contre un faux hôte de `nyris-link` (feature `test-host`, exposé par `nyris_link_test_host_start`
  dans les seules constructions de test) ; la CI de chaque app tourne à chaque étiquette du protocole.
- **Clés et verrou** (§5.3). Ruling: **« Verrou » est l'écran de verrouillage de l'app, actif par défaut : après
  5 minutes en arrière-plan, l'app se cache (cache des messages et brouillons compris) jusqu'à une biométrie ; la clé de
  lien ne demande rien par usage ; la clé humaine demande la biométrie à chaque geste humain** — pourquoi : protéger ce
  qu'un voleur verrait sans invite à chaque bascule de chemin — coût si faux : un téléphone volé ouvert dans les
  5 minutes a la main sur `control` jusqu'à la révocation (jamais sur les gestes humains).
- **Vie de l'app** : liens ouverts au premier plan seulement ; 30 s de grâce en arrière-plan ; reprise immédiate au
  retour ; les notifications arrivent sans lien (§5.16).
- **Cache local** : SQLite du système (Room sous Android, SwiftData sous iOS) pour les derniers messages, la liste des
  machines et des agents, les brouillons et la file hors ligne ; protégé par le chiffrement du système (iOS
  `completeUntilFirstUserAuthentication`, Android FBE) et caché par le Verrou.
- **Plateformes** : Android 11 (API 30) et plus, sans Google Play Services requis ; iOS 17 et plus (iPadOS compris).
  Kotlin + Jetpack Compose ; Swift + SwiftUI. Français et anglais, textes à part, pluriels du système.
- **Distribution** : Android sur Google Play (§14, Q2) et APK signé sur les publications GitHub ; iOS par une source
  AltStore / SideStore (JSON et IPA sur les publications GitHub) tant qu'il n'y a pas de compte Apple (§14, Q2). La CI
  construit l'APK, l'AAB et l'IPA non signée ; les clés de signature sont des secrets de la CI (§14, Q6), jamais dans un
  dépôt. `fastlane` (MIT) pour la publication Play (l. 658).
- **Nouvelle version disponible** (l. 653) : l'app compare sa version à la dernière publication (API publique des
  publications GitHub, sans jeton ; Play : API de mises à jour dans l'app quand Play est présent) et propose la mise à
  jour ; un changement de fiche se dit par la même voie.

**Piloter** (J11k2 Android, J11l iOS).
- **Accueil et appairage** (l. 621, 622, 652, 683) : écran d'accueil au premier lancement (ce que fait l'app,
  appairer, notifications) ; scanner le QR, coller un code, ouvrir `nyris://pair?c=…` ; confirmation (nom et OS de la
  machine, chemins, code à 6 chiffres à comparer, portée), nom de l'appareil modifiable ; carte « Nouvel appareil » pour
  accepter un appareil d'un hôte avec preuve humaine.
- **Machines** (l. 624, 682) : toutes les machines appairées et celles qu'elles joignent (rebond) : nom ou surnom, OS,
  état, chemin (« Wi-Fi », « Tailscale », « relais »), pastille de pression ; « ⋯ » : Modifier (surnom, chemins),
  Connecter, Retirer (retirer ici ne révoque pas) ; « Journal de connexion » avec identifiants de trace.
- **Espaces** (l. 628) : par machine, espaces par projet et groupe (J3), pastilles d'agents.
- **Agents** (l. 627, 675, 676, 678) : tous les agents de toutes les machines, « a besoin de vous » en tête, puis au
  travail, puis finis ; glisser : Classer, Plus tard, Archiver, avec « Annuler » ; marquer lu ; carte « Besoin de vous » :
  questions et permissions, propositions d'`approve` et portes `--human` de J10, demandes des sous-agents vues depuis le
  fil parent.
- **Session terminal** (l. 623, 629, 577) : rendu natif des images de lignes du démon (police du terminal de Nyris),
  historique chargé à l'ouverture (2 000 lignes, plus au défilement) ; sélection et copie à l'appui long ; rangée de
  touches (Échap, Tab, ⇧Tab, flèches, Ctrl, Alt, ⇧ verrouillables) ; « rail intelligent » (réponses fréquentes : `1`,
  `2`, `y`, `continue`) ; mode « En direct » (chaque touche part) ou ligne (envoi à Entrée) ; autocorrection coupée ;
  écho prédictif ; taille tenue (§5.19) ; zoom au pincement de 50 % à 200 %.
- **Session chat** (l. 630, 680) : flux de J7 ; composer avec `@` fichiers, commandes `/`, photo (photothèque ou
  appareil photo), puce modèle et options ; vue chat ou terminal par défaut pour l'appareil, et par onglet.
- **Onglets d'un espace** (l. 632, 638) : panneau groupé « besoin de vous / au travail / au repos », fermer en lot (sauf
  épinglés), nouvel onglet (terminal ou agent : agent, modèle, invite) ; lancer un agent sans déplacer la fenêtre du
  bureau ; gestes humains (accès complet) par biométrie.
- **Hors ligne** (l. 631, 675). Ruling: **messages de chat et marques d'attention en file, envoyés dans l'ordre à la
  reconnexion et dédoublonnés (`message_id`, `client_op_id`) ; brouillons gardés sur l'appareil ; derniers messages
  montrés au relancement ; la saisie de terminal ne se met jamais en file (rangée grisée « hors ligne »)** — pourquoi :
  des touches rejouées plus tard tomberaient dans un autre état de l'écran — coût si faux : aucune saisie de terminal
  hors ligne.
- **Notifications** (l. 649, 657) : Android, UnifiedPush et canaux par type, retrait synchronisé, Live Updates ; iOS,
  assistant « S'abonner dans ntfy » ; un clic ouvre l'agent ou la carte visée.
- **Réglages** (l. 651) : apparence (clair, sombre, système), langue, chat ou terminal par défaut, terminal (taille,
  police, touches, écho prédictif), notifications (filtres par machine, présence, détail iOS), voix (dictée sur
  l'appareil ou par l'ordinateur), Verrou, à propos (versions de l'app, du cœur, du protocole), journal de connexion,
  dépannage (pare-feu, Tailscale, relais). Les réglages de navigateur → J12.

**Atelier et système** (J11m Android, J11n iOS).
- **Fichiers** (l. 633, 686) : arbre complet, recherche (J9), aperçu par le système (Quick Look sous iOS ;
  `ACTION_VIEW` par `FileProvider` sous Android : images, PDF, audio, vidéo, EPUB si un lecteur est là ; CSV et Markdown
  rendus par l'app), texte modifiable et enregistré (garde de conflit de J9), créer, renommer, supprimer (confirmé),
  envoyer un fichier du téléphone dans un dossier, télécharger vers le téléphone.
- **Git** (l. 634) : fichiers changés, indexer, désindexer, committer, commits de la branche et leurs fichiers.
- **Revue et PR** (l. 635, 669, 670) : diff natif par fichier, sélection de lignes et notes de revue (J5b), commentaires
  ; écran PR ou MR (J5d) : état, discussion, vérifications, réviseurs, approuver, fusionner, éditer titre et description,
  espaces et agents liés.
- **Nouvel espace** (l. 636) : modes Smart, GitHub, GitLab, Linear, Jira, Branche, Nom (J5d, J10), machine si
  plusieurs ; « Ajouter un projet » : dossier existant, cloner, créer (§5.21).
- **Tâches** (l. 637, 671, 684) : page Tâches de J10 (sources, filtres, détail, état, assignés, étiquettes,
  commentaires), vues enregistrées par appareil, « Démarrer un espace », « Cloner vers » pour un élément de Projects ;
  « Trier avec un agent » (texte des tickets encadré « Contenu non fiable »).
- **Historique** (l. 638, 639) : sessions d'agent d'un espace (J6e, J7f), reprendre, passer à un autre agent, « Confier
  l'espace » à un agent avec un objectif, « Poursuivre sur <machine> » (§5.25).
- **Commandes rapides** (l. 640) : lanceur (commande de terminal avec ou sans Entrée ; invite d'agent), ajout,
  édition, suppression, portée globale ou projet.
- **Comptes et usage** (l. 641, 674) : compte actif de chaque agent et changement (J6d), fenêtres d'usage, décomptes,
  crédits de remise de Codex (« Utiliser », idempotent) ; graphiques de coût par jour et limites mises en commun ;
  avertissement dans le composer quand une limite approche.
- **MCP** (l. 643) : serveurs de chaque agent de la machine (J8d), état, vérifier, activer par projet.
- **Machine** (l. 650, 677) : pression, version du démon, « Mettre à jour » un démon géré (preuve humaine), mises à jour
  des CLI d'agents par la requête de J6 qui les sert ; mise à jour de l'app de bureau d'une autre machine → J14.
- **Liens** (l. 685) : `nyris://prompt?…` ouvre un brouillon, jamais envoyé seul ; liens profonds vers une machine, un
  espace, un agent, une PR.
- **Dictée** (l. 647, 648, 681) : pastille flottante, sur l'appareil ou par l'ordinateur (§5.17).
- **Lecture à voix haute** (l. 664) : un message de l'agent se lit par la synthèse du système (`TextToSpeech`,
  `AVSpeechSynthesizer`), le mot lu surligné (rappels de plage du système).
- **Feuille de partage** (l. 665) : un texte, une image ou un fichier partagé vers Nyris devient un **brouillon** de
  nouveau fil (machine, projet, agent à choisir, pièces jointes), jamais envoyé seul.
- **Raccourcis d'écran d'accueil** (l. 666) : « Besoin de vous », « Nouvel agent », « Dernier espace » (raccourcis
  d'app Android, `UIApplicationShortcutItem` iOS).
- **Widgets** (l. 663). Ruling: **Android : widgets Glance (« Besoin de vous », usage des abonnements) mis à jour à
  chaque notification UnifiedPush et à chaque ouverture de l'app ; iOS : widgets WidgetKit qui montrent le dernier
  instantané écrit par l'app (au premier plan, et par une tâche `BGAppRefreshTask` qui ouvre le lien quelques secondes
  quand iOS l'accorde)** — pourquoi : sans APNs, iOS ne réveille pas l'app à chaque événement — coût si faux : sous iOS,
  un widget en retard de quelques dizaines de minutes au pire.
- **Live Activities et Live Updates** (l. 662). Ruling: **Android : notification de progression promue (Live Update
  d'Android 16, notification en cours avant) par agent au travail, mise à jour par chaque message UnifiedPush ; iOS :
  Live Activity démarrée par l'app pour les agents au travail, mise à jour tant que l'app tourne ou reçoit du temps
  d'arrière-plan, terminée quand l'agent finit ou après 8 h ; mises à jour à distance seulement avec APNs** — pourquoi :
  sans compte Apple, pas de jeton de mise à jour à distance — coût si faux : sous iOS, une Live Activity figée quand
  l'app dort (question §14, Q2).
- **iPad** (l. 654, 679, J11n) : disposition `NavigationSplitView` à trois colonnes (machines, espaces, session) ;
  clavier matériel : palette ⌘K, ⌘1 à ⌘9 pour les machines, ⌘N nouvel agent, ⌘↩ envoyer, ⌘. interrompre, liste des
  raccourcis à ⌘ maintenu.
- **Hors des apps mobiles de J11** : navigateur et aperçus par tunnel (l. 646, 668), simulateur diffusé (l. 667) → J12 ;
  automatisations, bots, discussions de groupe, flux, tâches planifiées (l. 642, 644, 645, 672, 673) → J13 : leurs
  requêtes n'existent qu'à J13, qui passe après J11 ; **J13i (tâches 8 et 9) construit ces écrans dans `nyris-android` et
  `nyris-ios`** en étendant l'atelier de J11m et J11n (réconciliation du 2026-12-28, §17).

### 5.29 CLI

| Commande | Verbes | Plan |
|---|---|---|
| `pair` | (sans verbe : offre et QR), `--mobile`, `--address`, `--relay`, `--read-only` ; `devices`, `revoke`, `unrevoke` (local, humain), `rename`, `log` | J11b |
| `auth` | `login <code>`, `logout <hôte>`, `status [--verbose]` | J11b |
| options globales | `--host <sélecteur>` (alias `--environment`), `--pairing-code <code>`, `--profile <nom>` | J11b (`--host`, `--pairing-code`), J11i (`--profile`) |
| `serve` | (sans verbe), `--bind`, `--port`, `--allow-public`, `--bind-any`, `--relay`, `--relay-pin`, `--relay-key-stdin`, `--pairing-address`, `--supervise`, `--no-pairing`, `--grant-desktop-control` ; `identity reset|restore`, `secrets migrate`, `service install|status|uninstall` | J11c (J11e pour `--grant-desktop-control`) |
| `nyris-relay` (binaire) | `--bind`, `--port`, `--data`, `pin` | J11c |
| `bridge` (caché) | `--stdin-delegation` | J11f |
| `askpass` (caché) | invite d'OpenSSH transmise au démon | J11f |
| `host` | `add`, `import`, `list`, `name`, `test`, `rm`, `restore` ; `forward`, `unforward` ; `download`, `copy` | J11f (`list`, `name`, `rm`, `test` pour tous les hôtes : J11h) |
| `wsl` | `list`, `add`, `start`, `stop`, `move <projet>` | J11g |
| `environment` | `list`, `show`, `status`, `stop`, `update`, `rollback`, `recover`, `forget` (hôtes gérés) ; `create`, `suspend`, `resume`, `destroy` (recettes) | J11f, J11j |
| `orchestration` | `worker-start --on <hôte>|auto` | J11h |
| `skills` | `install --host`, `copy --from --to` | J11h |
| `agent` | `continue-on <machine>` (poursuivre un fil) | J11h |
| `mcp-server` | `[--host <h>]` (serveur MCP stdio de Nyris) | J11h |
| `project` | `setup --host`, `setups`, `setup-delete` | J11e |
| `quick-command` | `list`, `add`, `edit`, `rm`, `run` | J11e |
| `prompt-link` | `<url>` (ouvre un brouillon dans l'app) | J11e |
| `doctor` | (sans verbe), `--host`, `--json` | J11i |
| `profile` | `list`, `create`, `export`, `rollback` | J11i |
| `vm` | `recipe doctor`, `env doctor` | J11j |

`pair`, `serve` (hors lecture), `pair revoke` et `serve identity …` exigent qu'un humain réponde (test de J8), sinon 3.

### 5.30 Données (migration `0016`, posée par J11a2)

Ruling: **une seule migration, `crates/nyris-daemon/migrations/0016_link_hosts.sql`, posée par J11a2 avec toutes les
tables et colonnes du jalon** — pourquoi : consigne du coordinateur ; les plans parallèles ne se disputent pas un numéro
— coût si faux : J11a2 porte des tables que d'autres plans remplissent plus tard (vides jusque-là, sans effet).

| Table | Colonnes |
|---|---|
| `devices` (J0) | `public_key` = clé de lien P-256 SEC1 ; `+ kind` (`mobile`, `machine`), `human_key`, `key_hw`, `last_seen_at_ms`, `paired_via`, `revoked_by`, `revoked_locally` (0/1), `notify_kind` (`unifiedpush`, `ntfy`), `notify_endpoint`, `notify_p256dh`, `notify_auth`, `notify_presence` (`always`, `away`, `never`), `notify_hosts` (JSON), `notify_detailed`, `last_notify_counter` |
| `link_audit` | `id`, `device_id`, `method`, `target`, `outcome`, `at_ms` (30 jours, 50 000 lignes) |
| `client_ops` | `device_id`, `op_id`, `result` (protobuf), `created_at_ms` ; clé `(device_id, op_id)` ; `device_id = 'local'` pour l'app locale ; purge à 24 h |
| `remote_hosts` | `host_id`, `name`, `nickname`, `kind` (`paired`, `ssh`, `wsl`, `environment`), `host_static_pub`, `routes` (JSON), `device_id` (le nôtre chez lui), `accent`, `reconnect_on_launch`, `app_control`, `snapshot` (protobuf, 1 Mio), `snapshot_at_ms`, `last_connected_at_ms`, `removed_at_ms`, `ssh_target_id`, `wsl_distro`, `environment_id` |
| `ssh_targets` | `id`, `alias`, `destination` (JSON de `ssh -G` : hôte, port, utilisateur, rebond), `from_config`, `removed_from_config`, `created_at_ms` |
| `managed_servers` | `host_id`, `version`, `previous_version`, `state`, `platform`, `joined_existing`, `installed_at_ms`, `last_error` |
| `quick_commands` | `id`, `kind` (`terminal`, `agent`), `title`, `body`, `agent`, `submit`, `sort`, `updated_at_ms` |
| `environments` | `id`, `workspace_id`, `project_id`, `recipe`, `recipe_hash`, `state`, `connect` (JSON), `host_id`, `last_error`, `created_at_ms`, `suspended_at_ms` |
| `checkouts` (J3) | `+ remote_project_id`, `setup_error` |
| ajouts par `ensure_j11_columns` (§16) | `devices.last_route` (J11a2) ; `remote_hosts.os` (J11b) ; `orch_dispatches.coordinator_device` (J11h) ; `environments.remote_workspace_id` (J11j) |
| tables de J10 | affectations de travailleurs `+ host_id`, `coordinator_host` ; événements d'activité `+ snoozed_until`, `settled_at` (noms exacts relus sur J10 fusionné par la tâche 1 de J11a2) |

Réglages du démon dans `daemon_settings` (J5a) : `link.*` (partage, adresses, port, public, nom de machine), `relay.*`
(URL, clé publique épinglée), `notify.*`, `terminal.linux.*`, `agents.hibernateAfterHours`, `park.*`. **Aucun secret en
base** (§5.2). Les identifiants de route, points UnifiedPush et clés publiques de notification ne sont pas des secrets
de chiffrement : ils restent en base.

### 5.31 Protocole

Fichiers : `link.proto` (J11a2 à J11d), `hosts.proto` (J11e à J11j), chacun en sections commentées par sous-plan
(`// J11a2 (link.v1)` …) pour que deux plans parallèles ne touchent pas les mêmes lignes ; `relay.proto` (J11c, hors
`Envelope`). Écritures par la `WriteGate` de J3 (`mutates()` : toute requête qui écrit en base). Toute requête de J11
a sa règle de portée au §5.10, posée par le plan qui l'ajoute dans `link/scope.rs`.

| Plan | `Request` (260–319) | `Response` (130–154) | `Event` (45–54) | Champs, autres |
|---|---|---|---|---|
| J11a2 `link.v1` | 260 `link_settings_get`, 261 `link_settings_set`, 262 `link_audit_list` | 130 `link_settings`, 131 `link_audit` | 45 `link_changed` (`kinds` : `settings`, `devices`, `audit`, `serve`, `relay`, `notify`) | `Hello.delegation` 17, `Hello.tunnel` 18, `Hello.bridge` 19 (J11b, J11f) ; `HelloAck.link` 18, `HelloAck.bridge_nonce` 19 ; `ClientKind.PEER` 14 ; `RejectReason` 14 `DEVICE_UNKNOWN`, 15 `DEVICE_REVOKED`, 16 `RATE_LIMITED` ; `TerminalAttach.observer` 15 ; `Request.human_proof` 319 ; `Device` 17–26 ; `Status.link_addresses` 22, `machine_name` 23 ; `Error.host_id` 16, `retry_after_ms` 17 ; `TerminalInfo.opened_by` 40 ; messages du canal d'appairage (`PairOfferPayload`, `PairRequest`, `PairResult`) hors `Envelope` |
| J11b `link.v1` | 263 `pair_offer_create`, 264 `pair_offer_cancel`, 265 `pair_decision`, 266 `device_list`, 267 `device_action` (`rename`, `revoke`, `unrevoke`), 268 `human_challenge`, 269 réservé à J11b (le tunnel s'ouvre par `Hello.tunnel`, §15 R1), 270 `remote_host_list`, 271 `remote_host_add`, 272 `remote_host_update` (surnom, couleur, chemins, reconnexion, instantané, oublier) | 132 `pair_offer`, 133 `devices`, 134 `challenge`, 135 réservé à J11b, 136 `remote_hosts` | 46 `pair_pending`, 47 `remote_hosts_changed` | `AppCommand` 30 `show_devices` |
| J11c `link.relay.v1` | 273 `serve_status`, 274 `relay_configure`, 275 `identity_action` (`reset`, `restore`, `migrate_secrets`) | 137 `serve_info` | — | `relay.proto` |
| J11d `notify.v1` | 276 `notify_register`, 277 `notify_unregister`, 278 `notify_settings_set`, 279 `notify_test`, 280 `presence_report`, 281 `attention_set`, 282 `speech_transcribe`, 312 `notify_resolve` (pris dans la réserve, §15 R24) | 138 `notify_registration`, 139 `transcript`, 149 `notify_target` | — | événement d'activité de J10 : `snoozed_until` 1010, `settled_at` 1011 |
| J11e `hosts.v1` | 283 `host_pressure_watch`, 284 `project_setup_create`, 285 `project_setup_delete`, 286 `quick_command_list`, 287 `quick_command_edit` (`upsert`, `delete`, `import`, `reorder`), 288 `terminal_take_back`, 289 `app_control_set` | 140 `host_pressure`, 141 `quick_commands` | 48 `host_pressure_changed`, 49 `host_state_changed` (`kinds` : `quick_commands`, `app_control`, `forwards`, `wsl`, `environments`), 50 `terminal_pilot` | `TerminalInfo.pilot` 38 ; `Checkout.remote_project_id` 23, `setup_error` 24 ; `AppCommand` 31 `prompt_draft`, 32 `show_host` |
| J11f `ssh.v1` | 290 `ssh_target_list`, 291 `ssh_target_edit` (`add`, `import`, `update`, `remove`, `restore`), 292 `ssh_target_test`, 293 `ssh_connect`, 294 `ssh_prompt_answer`, 295 `managed_server_action`, 296 `port_forward_open`, 297 `port_forward_close`, 298 `port_forward_list`, 299 `host_transfer` | 142 `ssh_targets`, 143 `ssh_test_result`, 144 `port_forwards` | 51 `ssh_prompt` | — |
| J11g `wsl.v1` | 300 `wsl_distro_list`, 301 `wsl_host_action` (`add`, `start`, `stop`, `forget`, `set_reconnect`), 302 `wsl_project_move` | 145 `wsl_distros` | — | — |
| J11h `federation.v1` | 303 `orch_mailbox_sync`, 304 `skill_copy`, 305 `agent_session_import`, 311 `agent_session_export` (pris dans la réserve, §15 R22) | 146 `mailbox_batch` | — | départ de travailleur de J10 : `on_host` 1010 ; affectation de J10 : `host_id` 1011 |
| J11i `load.v1` | 306 `load_settings_set`, 307 `doctor` | 147 `doctor_report` | — | `TerminalInfo.parked` 39 |
| J11j `environments.v1` | 308 `environment_list`, 309 `environment_create`, 310 `environment_action` (`suspend`, `resume`, `destroy`, `recover`, `refresh`) | 148 `environments` | — | `Workspace.environment_id` 64, `environment_state` 65 ; `WorkspaceCreate.environment_recipe` 33 |
| Réserve de J11 | 313–318 | 150–154 | 52–54 | `AppCommand` 33–34 |

- **Opérations longues** (`ssh_connect`, `host_transfer`, `project_setup_create`, `environment_create`,
  `wsl_project_move`) : réponse `OperationStarted` de J3, progression `OperationProgress`, fin `OperationDone`.
- **Réponses communes** : `Empty` (3) pour les écritures sans retour ; `Error` (worktree.proto) pour les refus.
- **Codes d'erreur stables** : `link_disabled`, `bind_wildcard_refused`, `public_refused`, `secret_store_unavailable`,
  `pairing_expired`, `pairing_used`, `pairing_refused`, `pairing_burned`, `pairing_contested`,
  `pairing_kind_mismatch`, `pairing_suspended`, `device_unknown`, `device_revoked`, `scope_denied`, `local_only`,
  `forbidden_path`, `human_required`, `human_proof_invalid`, `challenge_expired`, `rate_limited`, `tunnel_refused`,
  `tunnel_depth`, `host_unknown`, `host_offline`, `host_not_served`, `host_version`, `relay_unreachable`,
  `relay_pin_mismatch`, `relay_admission_refused`, `route_unknown`, `ssh_missing`, `ssh_destination_invalid`,
  `ssh_hostkey_changed`, `ssh_auth_failed`, `ssh_unsupported_platform`, `install_checksum`, `install_signature`,
  `install_failed`, `forward_failed`, `transfer_too_large`, `notify_failed`, `speech_unavailable`, `wsl_unavailable`,
  `wsl_distro_stopped`, `session_import_unsupported`, `env_recipe_untrusted`, `env_failed`, `env_invalid_output`. Codes
  réutilisés : `confirmation_required` et `term_send_refused` (J8), `outside_workspace` (J9), `placement_unsupported`
  (J10, retiré quand `federation.v1` est là).
- **Capacités** dans `nyris_protocol` : `CAP_LINK`, `CAP_LINK_RELAY`, `CAP_NOTIFY`, `CAP_HOSTS`, `CAP_SSH`, `CAP_WSL`,
  `CAP_FEDERATION`, `CAP_LOAD`, `CAP_ENVIRONMENTS` ; `ClientCaps` gagne les champs correspondants et `forwards()` ne
  pousse les événements 45 à 51 qu'aux clients qui annoncent la capacité.

### 5.32 Clavier, commandes, menus

Ruling: **aucun raccourci global par défaut** (règle de J8 et J10) — pourquoi : l'AZERTY du propriétaire et les
raccourcis des agents dans le terminal — coût si faux : une commande de palette à taper. Commandes de palette :
« Appairer un appareil… », « Appareils », « Partager cette machine », « Ajouter une machine… » (code d'appairage, SSH,
WSL), « Machines », « Reconnecter <machine> », « Tout reprendre (terminaux et pilotage) », « Nouveau terminal SSH… »,
« Mettre en place sur… », « Ouvrir dans une nouvelle fenêtre », « Poursuivre sur… », « Docteur ». Rail d'icônes :
entrée « Appareils » (destination « Mobile » d'Orca : QR, appareils, journal). Menus : clic droit sur une machine
(Reconnecter, Renommer, Couleur, Mettre à jour, Arrêter (WSL), Oublier…), sur un espace distant (Oublier, Ouvrir dans
VS Code en SSH, Télécharger…), sur un port (Ouvrir ici, Arrêter le transfert). Tout est atteignable au clavier : Tab
et flèches dans Réglages > Appareils et > Machines, Entrée pour « Accepter », Échap pour « Refuser » dans le dialogue
d'appairage (le refus ne demande jamais de confirmation).

### 5.33 Apparence (direction « Atelier »)

- Fond graphite `#0e0f11`, barre de gauche `#121316` ; **un seul accent ambre `#e0a458`**, réservé au focus, au non-lu
  (« a besoin de vous »), à un setup en cours (installation d'un démon géré, environnement qui se construit, mise en
  place sur un hôte) et à la ligne de dépôt (glisser). Rien d'autre n'est ambre : ni le QR, ni une machine connectée, ni
  le relais.
- **Machines** : une pastille de couleur de 8 px (`zoom::scaled(8., cx)`) devant le nom, huit teintes désaturées calculées
  par `NyrisTokens` (`HOST_TONES`, contraste AA sur `#121316`), jamais une teinte de toute l'interface ; état en icône et
  en mot.
- **Dense** : lignes de 24 px dans la barre de gauche, 28 px dans les listes de Réglages, toutes par `zoom::scaled`.
- **Dialogue d'appairage** : QR noir sur fond clair dans les deux thèmes (lecture des caméras), 192 px
  (`zoom::scaled(192., cx)`), code à 6 chiffres en chasse fixe groupé 3 + 3, nom et OS de l'appareil, portée en mot.
- **Bannières** (« pilote cette fenêtre », « Taille tenue par… ») : fond `#121316`, texte secondaire, bouton
  d'action ; l'ambre seulement quand la bannière a le focus.
- **Apps mobiles** : mêmes jetons (`nyris-ui/themes/atelier.json` exporté par un script de la CI en thèmes Compose et
  SwiftUI) ; police du terminal identique au bureau ; aucune bulle de chat (J7).

## 6. Budgets de performance

Mesurés par les tests nommés (§9) sur la CI Linux ou, pour les apps, sur l'émulateur et le simulateur ; un budget
dépassé fait échouer le test, sauf ceux marqués « relevé » (mesurés et écrits dans le rapport du plan).

| Mesure | Budget |
|---|---|
| Poignée de main Noise et `Hello` sur la boucle locale | ≤ 20 ms (test) ; ≤ 50 ms sur un réseau local (relevé) |
| Reconnexion d'un téléphone revenu au premier plan jusqu'à l'état à jour | ≤ 1 s sur Wi-Fi ou Tailscale (relevé) |
| Première image d'un terminal ouvert sur le téléphone | ≤ 300 ms sur Tailscale (relevé) |
| Surcoût d'un passage par le relais (même machine en test) | ≤ 5 ms par aller-retour (test) ; ≤ 20 ms même région (relevé) |
| Débit d'un terminal à travers lien et tunnel | ≥ 20 Mio/s sur la boucle locale (test) |
| Révocation jusqu'à la fermeture des sessions et tunnels | ≤ 1 s (test) |
| Bascule de chemin, flux rattaché sans trou | ≤ 2 s après la coupure détectée (test, horloge simulée) |
| Notification après la fin d'un agent | ≤ 5 s jusqu'à l'appel `curl` (test) |
| Mémoire du démon par session distante | ≤ 1 Mio hors flux (test) |
| Mémoire du relais par session | ≤ 64 Kio (test) |
| Reconstruction d'un émulateur stationné (5 000 lignes) | ≤ 150 ms (test) |
| Barre de gauche à 4 machines × 50 espaces, une image | ≤ 4 ms de mise en page (test GPUI) |
| App mobile, démarrage à froid jusqu'à la liste des machines | ≤ 1 s sur un appareil de milieu de gamme (relevé) |
| Écho prédictif, frappe jusqu'à l'affichage | ≤ 16 ms (une image) |

## 7. Accessibilité

- **Bureau** : sections de machines lues « mac-mini, connectée, 3 agents dont 1 a besoin de vous » ; dialogue
  d'appairage lu en entier, code épelé chiffre par chiffre ; bannières (« pilote cette fenêtre », « taille tenue ») dans
  une région vivante ; aucune information par la couleur seule (état d'une machine en mot, pastille doublée d'un nom) ;
  tout au clavier (§5.32) ; tailles par `zoom::scaled`, donc suivies de ⌘= et ⌘- (70 % à 200 %) ; contraste AA de
  chaque teinte de machine vérifié par le test de `nyris-ui` (`contrast.rs`).
- **Téléphones** : VoiceOver et TalkBack sur tous les écrans ; tailles de texte du système (Dynamic Type, échelle de
  police Android) hors de la grille du terminal, qui a son zoom ; cibles de 44 points (48 dp) au moins ; état des agents
  en mot ; rangée de touches du terminal nommée (« Contrôle, verrouillé ») ; actions de glisser aussi dans le menu
  d'accessibilité (actions personnalisées) ; « Réduire les animations » respecté ; Live Activities et widgets lisibles
  par VoiceOver et TalkBack.
- **Gestes humains** : l'invite biométrique dit l'action en clair (« Lancer Claude en accès complet dans api-fix, sur
  mac-mini »), lue par le lecteur d'écran avant la biométrie.

## 8. Sécurité

**Ce qu'on protège** : le pouvoir de l'utilisateur sur ses machines (un terminal est un shell), le contenu (code,
messages, sorties), les clés (hôte, appareils, relais), la vie privée (où est le téléphone, quels agents tournent).

| Menace | Défense | Où |
|---|---|---|
| Écoute ou altération sur le réseau, le relais, ntfy | Noise `NK` de bout en bout ; RFC 8291 vers UnifiedPush ; texte générique vers ntfy sous iOS | §5.4, §5.16 |
| Faux hôte | clé statique épinglée à l'appairage ; `psk` d'offre | §5.4, §5.8 |
| Faux appareil, appareil rejoué | `DeviceProof` lié à l'empreinte de la session ; clés non exportables | §5.3, §5.5 |
| QR photographié, code qui fuit | usage unique, 5 min, `pairing_contested`, confirmation par code à 6 chiffres sur l'hôte | §5.8 |
| Force brute de l'appairage | `psk` 256 bits ; 5 échecs par source et par offre ; suspension sur 3 sources | §5.7 |
| Déni de service avant authentification | 1 Kio, 10 s, seaux par source et globaux, 32 sockets non authentifiées | §5.7 |
| Page web qui vise le démon (WebSocket, reliaison DNS) | `Origin` → 403, autre HTTP → 404, aucune écoute sur la boucle locale | §5.4, §5.6 |
| Exposition accidentelle à Internet | écoute fermée par défaut, adresses explicites, jokers et adresses publiques refusés sans option écrite | §5.6 |
| Téléphone volé | Verrou de l'app ; clé humaine biométrique pour les gestes humains ; révocation depuis l'hôte ou un autre appareil en ≤ 1 s ; expiration à 180 jours | §5.9, §5.28 |
| Voleur qui révoque tous les autres appareils | annulation locale d'une révocation venue d'un appareil | §5.9 |
| Agent d'une autre machine qui s'accorde l'accès complet | gestes humains refusés à `cli` et `peer` (sortie 3) ; genre `desktop` prouvé par le processus pair | §5.11, §5.12 |
| Appareil `read` qui lit des secrets | chemins absolus refusés, interdits après résolution des liens | §5.10 |
| Injection par un nom d'appareil ou une recette dans `ssh` | commande distante à jetons fixes, données en première trame, `--`, `-o HostName` | §5.23 |
| Clés du portable utilisées par les agents d'un hôte | `ForwardAgent=no`, `SSH_AUTH_SOCK` retiré | §5.23 |
| Hôte SSH usurpé | `StrictHostKeyChecking` relevé à `ask`, clé changée refusée | §5.23 |
| Binaire piégé installé sur un hôte | `nyris-release.json` signé par une clé de publication compilée (J11f, format J14), somme calculée sur l'hôte | §5.23 |
| Relais utilisé par n'importe qui | secret d'admission des hôtes ; routes à secret ; reprise par preuve | §5.13 |
| Secrets qui fuient (journal, base, argument, sauvegarde) | trousseau du système ; repli fichier 0600 dit ; aucun secret en argument (`--relay-key-stdin`) ; test qui cherche les secrets dans journaux, base et `ps` | §5.2 |
| VM clonée avec la même identité | `NYRIS_INSTANCE_ID` | §5.3 |
| Recette qui lance du code non relu | confiance de J3c par empreinte | §5.27 |
| Agent distant qui pilote l'interface locale | accord local, bannière, « Tout reprendre » | §5.22 |

- **Ce qui n'est pas une frontière, dit tel quel** : `control` donne le pouvoir de l'utilisateur ; le genre `desktop` d'un
  tunnel et la clé humaine déléguée sont des gardes de consentement (un programme local qui lit le trousseau de
  l'utilisateur les contourne) ; J14 les durcit par une clé matérielle de machine.
- **Journalisation** : jamais un secret, une clé, un `psk`, un sujet ntfy, un point UnifiedPush complet (tronqué à
  l'hôte) ni un octet de contenu ; les identifiants d'appareil et de route sont tronqués à 8 caractères dans les
  journaux.
- **Relectures adverses** : J11a2, J11b et J11c finissent par une tâche de relecture de sécurité (relecteur neuf, sans le
  contexte de l'implémenteur, qui lit le diff, `docs/security-link.md` et cette section) ; ses constats bloquants sont
  corrigés avant la fusion.
- **Documentation** : `docs/security-link.md` (modèle de menace, ce que voit le relais, ce que voit ntfy, que faire si
  un téléphone est perdu) et `docs/relay.md`.

## 9. Tests

Fonctions pures dans `nyris-link` et le démon, intégration avec deux démons dans le même test (`HOME`, `NYRIS_HOME`,
`NYRIS_SECRET_STORE=file` temporaires ; l'un « distant » sur la boucle locale ; faux `ssh`, faux `wsl.exe`, faux
`curl` de J10, faux `systemd-run`, faux `tailscale`, qui enregistrent leurs arguments). Noms des tests à reprendre tels
quels par les plans :

- **Pures** : `noise_nk_vectors`, `noise_nkpsk0_wrong_psk_fails_first_message`, `proof_message_golden`,
  `proof_auth_refused_as_human`, `proof_other_session_refused`, `transport_duplicate_closes`, `client_op_replayed_same_receipt`,
  `human_challenge_reused_refused`, `human_bytes_mismatch_refused_before_decode`, `bind_wildcard_refused`,
  `admit_ranges_per_listener`, `ipv4_mapped_normalized`, `origin_header_403`, `plain_http_404`, `token_buckets`,
  `offer_contested`, `offer_burned_per_source_only`, `sas_same_both_sides`, `device_label_sanitized`,
  `scope_rule_exhaustive` (compile + table), `forbidden_paths_after_symlinks`, `race_direct_then_relay_1500ms`,
  `back_to_direct_after_3_probes`, `ssh_argv_golden`, `ssh_destination_dash_refused`, `ssh_import_host_lines`,
  `manifest_signature`, `webpush_rfc8291_vector` (vecteur de l'annexe de la RFC), `ntfy_text_generic`,
  `predict_vectors`, `recipe_parse_limits`, `wsl_list_utf16`, `secret_store_file_fallback`.
- **Intégration démon** : `link_pair_confirm`, `link_local_token_refused`, `link_read_secrets` (appareil `read` :
  `link/`, jeton local, `~/.ssh/id_*`, directement et par un lien symbolique posé dans un dépôt → `forbidden_path`),
  `link_j8_parity`, `link_human_rules`, `link_scope_read`, `link_no_listener_default`, `link_revoke_closes`,
  `revoke_undo`, `secrets_never_logged` (journal, base, `ps` pendant un appairage), `tunnel_passthrough`,
  `tunnel_delegation`, `tunnel_desktop_kind_by_peer_pid`, `relay_admission`, `relay_splice_never_plaintext` (le test
  cherche une chaîne connue dans tout ce que voit le relais), `route_failover`, `serve_service_install`,
  `notify_unifiedpush_encrypted`, `notify_presence_skips`, `attention_set_idempotent`, `speech_transcribe_via_engine`,
  `hosts_snapshot_offline`, `pilot_auto_restore_5s`, `quick_commands_import_once`, `project_setup_clone_on_host`,
  `app_control_requires_grant`, `bridge_name_injection`, `ssh_askpass_prompt`, `ssh_install_checksum`,
  `managed_update_keeps_terminals`, `port_forward_loopback_only`, `transfer_budget`, `wsl_bridge_holder`,
  `wsl_project_move`, `federation_worker`, `federation_mailbox_offline`, `agent_session_import_claude`,
  `mcp_server_stdio_tools`, `linux_caps`, `oom_score`, `park_terminal`, `hibernate_agent`, `doctor_report`,
  `profile_export_has_no_secret`, `environment_recipe_untrusted`, `environment_exec_bridge`.
- **CLI** (`assert_cmd`) : chaque verbe du §5.29 en texte et en JSON ; `pair` sans humain → 3 ; `--host` vers un hôte
  hors ligne → `host_offline` ; `--pairing-code` expiré → `pairing_expired` ; `serve --relay-key` en argument refusé.
- **App** (fenêtres sans écran de gpui-kit, faux démons) : Réglages > Appareils ; dialogue d'appairage (lecture du code,
  Entrée, Échap) ; barre de gauche à deux machines dont une hors ligne grisée depuis l'instantané ; « Exécuter sur » ;
  puce « Taille tenue » et « Reprendre » ; bannière de pilotage ; dialogues SSH ; « Ouvrir ici » ; zoom 200 % sans
  débordement.
- **Apps mobiles** : tests unitaires Kotlin et Swift (vues-modèles, file hors ligne, dédoublonnage, écho prédictif par
  les vecteurs), goldens du protocole rejoués contre le faux hôte, tests d'interface (Compose UI Test, XCUITest) sur
  l'appairage (QR simulé), la liste des machines, un terminal et un chat simulés, l'accessibilité (vérifications
  automatiques d'Espresso et de XCUITest) ; CI de chaque dépôt sur émulateur et simulateur.

**Vérification manuelle** (non faite, à faire par le propriétaire ; chaque plan liste la sienne) : partage allumé,
`lsof -iTCP -sTCP:LISTEN -P` ne montre que l'adresse Tailscale ; appairer le téléphone, le même code sur les deux
écrans ; ouvrir un Claude depuis le téléphone, la puce « Taille tenue » sur le Mac, « Reprendre » ; lancer en accès
complet : Face ID demandé ; couper le Wi-Fi : la session passe par Tailscale ou le relais sans perdre le terminal ;
quitter l'app de bureau : notification de fin d'agent ; révoquer le téléphone : coupé dans la seconde ; ajouter un hôte
SSH depuis `~/.ssh/config` ; VoiceOver et TalkBack sur l'appairage et un terminal.

## 10. Découpage en sous-plans

Seize plans, `docs/superpowers/plans/2026-12-28-j11<lettre>-<sujet>.md` (découpage revu après le contrôle de
constructibilité, §15 R28). Ruling: **ordre J11a1 → J11a2 → J11b → (J11c ∥ J11d) → J11k1 → (J11k2 ∥ J11l) → (J11e ∥
J11f) → (J11m ∥ J11n) → (J11g ∥ J11i) → (J11h ∥ J11j)** — pourquoi : le propriétaire pilote ses agents depuis le
téléphone dès la fin de J11l (lien, appairage, relais, notifications, apps « piloter »), avant que le bureau apprenne
les machines multiples ; l'atelier mobile vient après les contrats de J11e et J11f qu'il utilise — coût si faux : SSH et
WSL arrivent tard ; J11i ne dépend que de J11a2 et peut partir plus tôt si un agent est libre.

| Plan | Sujet | Dépend de | Tâches | Dépôt |
|---|---|---|---|---|
| J11a1 | Cœur `nyris-link` : Noise, WebSocket, preuves, limites, magasin de secrets, enregistreur de goldens | J10 fusionné | 8 | nyris |
| J11a2 | Lien dans le démon : contrat, migration, `Hello` sur le lien, portées, interdits, écoute | J11a1 | 9 | nyris |
| J11b | Appairage, appareils, tunnels, gestes humains | J11a2 | 10 | nyris |
| J11c | Service utilisateur, serveur, relais et chemins | J11b | 10 | nyris |
| J11d | Notifications, présence, dictée par l'hôte | J11b | 8 | nyris |
| J11e | Plusieurs machines dans l'app | J11b (J11c pour les chemins) | 13 | nyris |
| J11f | Hôtes SSH | J11c (service utilisateur) | 12 | nyris |
| J11g | WSL | J11f | 7 | nyris |
| J11h | Fédération et agents d'ailleurs | J11e, J11f | 8 | nyris |
| J11i | Charge, profils, docteur | J11a2 | 7 | nyris |
| J11j | Environnements à recettes | J11f | 8 | nyris |
| J11k1 | Cœur mobile : `nyris-link-ffi`, JNI, XCFramework, CI des bibliothèques | J11c, J11d | 6 | nyris |
| J11k2 | Android : socle et piloter | J11k1 | 11 | nyris-android |
| J11l | iOS : socle et piloter | J11k1 | 12 | nyris-ios |
| J11m | Android : atelier et intégrations du système | J11k2, J11e, J11f | 12 | nyris-android |
| J11n | iOS : atelier, intégrations du système, iPad | J11l, J11e, J11f | 13 | nyris-ios |

Total : 154 tâches. J11 n'est fini qu'après les seize plans.

**Numéros par plan** (reprise du §5.31, table fixe que chaque plan recopie) :

| Ressource | J11a2 | J11b | J11c | J11d | J11e | J11f | J11g | J11h | J11i | J11j | Réserve |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `Request` | 260–262, 319 (champ) | 263–272 (269 non utilisé) | 273–275 | 276–282, 312 | 283–289 | 290–299 | 300–302 | 303–305, 311 | 306–307 | 308–310 | 313–318 |
| `Response` | 130–131 | 132–136 (135 non utilisé) | 137 | 138–139, 149 | 140–141 | 142–144 | 145 | 146 | 147 | 148 | 150–154 |
| `Event` | 45 | 46–47 | — | — | 48–50 | 51 | — | — | — | — | 52–54 |
| `AppCommand` | — | 30 | — | — | 31–32 | — | — | — | — | — | 33–34 |
| Champs partagés | `Hello.delegation` 17, `HelloAck.link` 18, `Device` 17–26, `Status` 22–23, `Error` 16–17, `TerminalInfo.opened_by` 40, `ClientKind.PEER` 14, `RejectReason` 14–16, `TerminalAttach.observer` 15 | `Hello.tunnel` 18 | — | activité de J10 1010–1011 | `TerminalInfo.pilot` 38, `Checkout` 23–24 | `Hello.bridge` 19, `HelloAck.bridge_nonce` 19 | — | travailleur de J10 1010–1011 | `TerminalInfo.parked` 39, lancement du pty-host (§3) | `Workspace` 64–65, `WorkspaceCreate` 33 | voir §3 |
| Migration | `0016_link_hosts.sql` (tout J11, §15 R26) | — | — | — | — | — | — | — | — | — | — |
| Capacité | `link.v1` | `link.v1` | `link.relay.v1` | `notify.v1` | `hosts.v1` | `ssh.v1` | `wsl.v1` | `federation.v1` | `load.v1` | `environments.v1` | — |

J11a1 n'ajoute que les messages du canal d'appairage (section `// J11a1` de `link.proto`, hors `Envelope`) ; les plans
mobiles n'ajoutent aucun numéro. **Règles** : un plan qui manque de place prend dans la réserve par un amendement écrit
dans ce tableau, dans son propre plan **et** dans cette spec, avant tout code ; il ne déborde jamais sur le bloc d'un
autre ; si un numéro a été pris par un plan amont à sa fusion, la tâche 1 du plan qui le découvre renumérote et met à
jour les tables avant tout le reste. La spec J10 réécrite doit tenir dans `Request` 216–259, `Response` 109–129,
`Event` 35–44, `AppCommand` 25–29 (les plans J10 du 2026-12-24 allaient au-delà : J10d et J10e jusqu'à 275, `Response`
jusqu'à 131) ; la tâche 1 de J11a2 le vérifie sur J10 fusionné. La note de J8a « `HelloAck` 8 (J11 : `link`) » est
remplacée par 18.

**Fichiers partagés entre plans parallèles** (le second fusionné garde les lignes des deux, règle de J6) :
`proto/nyris/v1/{link,hosts}.proto` (sections par plan), `daemon.proto` (bras du `oneof`),
`crates/nyris-daemon/src/server.rs` (`dispatch`, `ClientCaps`, `mutates`), `crates/nyris-daemon/src/link/scope.rs`
(règles), `crates/nyris-protocol/src/lib.rs` (capacités), `crates/nyris-runtime/src/client.rs` (méthodes),
`crates/nyris-cli/src/main.rs` (sous-commandes), `crates/nyris-app/src/commands.rs` (commandes de palette),
`THIRD_PARTY_NOTICES.md`, `docs/features.md`.

**Contenu des plans** (les plans détaillent fichiers, interfaces et tests) :
- **J11a1** : 1 crate `nyris-link` (squelette, messages du canal d'appairage, dépendances et fonctions exactes) ;
  2 Noise `NK` et `NKpsk0` par `snow`, vecteurs ; 3 WebSocket, tramage, `Origin` → 403, 404, pings ; 4 preuves d'appareil
  (messages par usage, encodages fixés, `ring`) ; 5 seaux à jetons et limites (§15 R19, R20) ; 6 magasin de secrets
  (`nyris_link::secrets`, trousseau, repli, espace de noms) ; 7 enregistreur de goldens et faux hôte `test-host` ;
  8 relecture adverse du crate.
- **J11a2** : 1 contrat et numéros ; 2 migration `0016` et `ensure_j11_columns` ; 3 `Hello` sur le lien
  (`DeviceProof`, refus du jeton local, capacités locales retirées, `caller_*` à faux) ; 4 table des portées (toutes les
  requêtes de J0 à J10 et de J11, variante par variante, §15 R5) ; 5 interdits de lecture, parité J8, retour automatique
  de la taille ; 6 `checkouts` d'autres hôtes ignorés localement (§15 R10) ; 7 écoute fermée, adresses, plages ;
  8 `LinkSettings*`, `LinkAuditList`, `LinkChanged`, `docs/security-link.md` ; 9 relecture adverse, bout en bout.
- **J11b** : 1 contrat ; 2 offres et canal d'appairage ; 3 confirmation et enregistrement ; 4 appareils et révocation ;
  5 gestes humains (octets signés, §15 R2) ; 6 registre des hôtes et `RemoteHostAdd` ; 7 tunnels (`Hello.tunnel`,
  session par tunnel, délégation, `Connection::over`) ; 8 CLI `--host`, `--pairing-code`, `nyris pair`, `nyris auth` ;
  9 app : Réglages > Appareils ; 10 relecture adverse, bout en bout.
- **J11c** : 1 contrat et `relay.proto` ; 2 service utilisateur des trois OS (§15 R7) ; 3 `nyris serve`, supervision ;
  4 identité et secrets ; 5 Tailscale ; 6 binaire `nyris-relay` ; 7 client du relais dans le démon ; 8 chemins et
  bascule dans `nyris-link` ; 9 versions décalées ; 10 relecture adverse, bout en bout.
- **J11d** : 1 contrat ; 2 envoi par `curl`, file, plafonds ; 3 UnifiedPush (RFC 8291, VAPID) ; 4 ntfy et
  `NotifyResolve` ; 5 présence sur chaque `Link`, filtres ; 6 retrait synchronisé, classer et reporter ;
  7 `SpeechTranscribe` ; 8 bout en bout.
- **J11e** : 1 contrat ; 2 `Hosts` dans l'app (registre, sessions par tunnel) ; 3 vues passées à l'hôte de leur espace
  (par familles : barre de gauche, onglets et terminaux, git et revue ; §15 R28) ; 4 barre de gauche par machine et
  instantanés ; 5 « Exécuter sur », automatique, routage ; 6 palette et barre d'état ; 7 pression, nom de machine ;
  8 taille tenue et écho prédictif ; 9 commandes rapides ; 10 emplacements par hôte ; 11 pilotage de l'interface ;
  12 fenêtres par projet, liens d'invite, PR et fils de toutes les machines ; 13 bout en bout, accessibilité.
- **J11f** : 1 contrat ; 2 appel `ssh` gardé ; 3 cibles et import ; 4 `askpass` et invites ; 5 démon géré et manifeste
  signé ; 6 `nyris bridge`, tunnel SSH ; 7 cycle de vie ; 8 terminal SSH simple ; 9 ports ; 10 transferts ;
  11 Remote-SSH, Réglages > Machines > SSH, `nyris host`, `nyris environment` (hôtes gérés) ; 12 bout en bout.
- **J11g** : 1 contrat ; 2 découverte ; 3 pont `wsl.exe`, démon dans la distribution, garde en vie ; 4 barre de gauche
  et rebond ; 5 déplacement des projets `\\wsl.localhost` ; 6 dossiers Windows, ports ; 7 bout en bout.
- **J11h** : 1 contrat et genre `peer` ; 2 travailleurs distants et courrier ; 3 consentement et vie ; 4 délégation « sur
  <machine> » ; 5 poursuivre un fil ; 6 skills et MCP par machine ; 7 `--host` partout, `nyris host`, `nyris
  mcp-server` ; 8 bout en bout.
- **J11i** : 1 contrat ; 2 plafonds Linux ; 3 OOM ; 4 stationnement ; 5 hibernation ; 6 `nyris doctor` et profils ;
  7 bout en bout.
- **J11j** : 1 contrat et lecture des recettes ; 2 pilote `shell` ; 3 confiance ; 4 jonction par le pont,
  `scripts.refresh` ; 5 cycle de vie dans l'interface ; 6 docteurs ; 7 plugin Multipass, skill, CLI ; 8 bout en bout.
- **J11k1** : 1 crate `nyris-link-ffi` et en-tête C (§15 R6) ; 2 client C de test ; 3 couche JNI ; 4 module C et
  XCFramework ; 5 CI des bibliothèques Android et iOS à chaque étiquette ; 6 export des jetons d'« Atelier » en thèmes
  Compose et SwiftUI, vecteurs de l'écho prédictif.
- **J11k2** : 1 projet Android, CI, Wire, thème ; 2 clés, biométrie, Verrou ; 3 accueil et appairage ; 4 machines et
  journal de connexion ; 5 espaces ; 6 agents ; 7 terminal ; 8 chat, onglets, lancer un agent, gestes humains ; 9 hors
  ligne ; 10 notifications UnifiedPush, liens, réglages ; 11 accessibilité, goldens, publication, bout en bout.
- **J11l** : 1 faisabilité de la signature SideStore avec extensions et App Group (§15 R27) ; puis les onze tâches de
  J11k2 sous iOS ; notifications par l'assistant ntfy ; publication par la source SideStore.
- **J11m** : 1 fichiers ; 2 git ; 3 revue et PR ; 4 nouvel espace et ajout de projet ; 5 Tâches ; 6 historique,
  confier, poursuivre ; 7 commandes rapides ; 8 comptes et usage ; 9 MCP, machine, liens ; 10 dictée et lecture à voix
  haute ; 11 partage, raccourcis, widgets, Live Updates ; 12 accessibilité, bout en bout.
- **J11n** : mêmes douze tâches sous iOS (Live Activities, WidgetKit) et 13 iPad (disposition, clavier matériel).

**Fin de chaque plan** : bout en bout, lignes de `docs/features.md` cochées (`[x]`, ou `[~]` avec le renvoi écrit),
crédits d'Orca dans `THIRD_PARTY_NOTICES.md`, relecture tâche par tâche puis du plan entier ; au plus deux agents
lourds sur la machine ; les apps mobiles se construisent en CI.

## 11. Couverture de `docs/features.md`

Lignes de `main` (`788e0d1`). « Remplacé » : ligne `[cloud]` servie par un équivalent sans backend hébergé.

| Lignes | Où |
|---|---|
| 563 commandes rapides vers le mobile | J11e (démon), J11m, J11n |
| 564 plafonds Linux | J11i |
| 568 modèle d'hôte, sélecteur | J11e (appairé), J11f (SSH), J11g (WSL), J11j (VM) |
| 569, 570, 571, 572 SSH, invites, lot, démon géré | J11f |
| 573 démon sans fenêtre | J11c ; fournisseurs de navigateur → J12 ; profil servi → J11i |
| 574, 575, 576 transferts, ports, terminal SSH simple | J11f |
| 577 écho prédictif | J11e (app), J11k2, J11l |
| 578 pilotage de Nyris par un hôte | J11e ; onglets de navigateur → J12 |
| 579 WSL d'un autre ordinateur | J11g (rebond, J11b) |
| 580 fenêtres par projet | J11e |
| 581, 582, 584 WSL, déplacement, dossiers Windows | J11g |
| 583 aides invitées WSL | J11g (relais des hooks remplacé par le démon de la distribution) ; relais réseau du navigateur → J12 |
| 585, 586 serveurs distants, « Partager cette machine » | J11b ; mise à jour d'un démon géré J11f ; d'une app de bureau → J14 |
| 587, 588 `serve`, Tailscale | J11c |
| 589 accord de pilotage | J11e |
| 590–593 environnements, pilote, docteurs, Multipass | J11j |
| 594, 595 instantanés | J11e |
| 596 nom de machine | J11a2 (réglage), J11e (affichage) |
| 597 routage | J11e |
| 598 hôte hors ligne, WSL arrêté | J11e, J11g |
| 599 profils | J11i ; identité du lien J11c |
| 603 plusieurs machines dans une fenêtre | J11e |
| 604 bascule entre chemins | J11c |
| 605 répartition | J11e |
| 606 lire, poursuivre, déléguer | J11e (lire), J11h (poursuivre, déléguer) |
| 607 `[cloud]` relais géré, approbation des appareils | remplacé : `nyris-relay` (J11c), confirmation et approbation depuis un appareil (J11b) |
| 608 `[cloud]` liens invités | hors v1 (`[cloud]`, aucun équivalent sans page web publique) |
| 609 liens d'invite | J11e, J11m, J11n |
| 610 agents extérieurs par MCP | J11h (`nyris mcp-server` stdio) ; point OAuth public : §14, Q8 |
| 611 scripts depuis le shell | J8 (CLI), J11h (`--host`) |
| 612 navigateur distant diffusé | J12 |
| 613 `[cloud]` client web hébergé | hors v1 (`[cloud]`) ; la CLI qui sert une interface web : non construite (§4), §14, Q7 |
| 614 versions décalées, mise à jour des serveurs | J11c, J11f ; canaux Stable et Nightly → J14 |
| 615 OOM, `doctor` | J11i |
| 621 appairage LAN, Tailscale, direct | J11b, J11k2, J11l |
| 622 `[cloud]` appairage par le relais | remplacé : J11c, J11k2, J11l (relais auto-hébergé) |
| 623 taille tenue par le téléphone | J11a2 (retour), J11e (puce), J11k2, J11l |
| 624 plusieurs hôtes, modifier sans réappairer | J11c, J11k2, J11l |
| 625 serveur WebSocket, jetons, révocation | J11a2, J11b |
| 626 `[cloud]` transport relayé E2E | remplacé : J11a2 (Noise), J11c (relais) |
| 627–632 agents, espaces, terminal, chat, hors ligne, onglets | J11k2, J11l |
| 633–637 fichiers, git, revue, nouvel espace, Tâches | J11m, J11n |
| 638 lancer un agent, confier un espace | J11k2, J11l (lancer), J11m, J11n (confier) |
| 639, 640, 641, 643 historique, commandes rapides, comptes, MCP | J11m, J11n |
| 642, 644, 645 automatisations, bots, groupes | J13i T8 (Android), T9 (iOS), sur l'atelier de J11m, J11n |
| 646 navigateur sur le téléphone | J12 |
| 647, 648 dictée, audio | J11d (hôte), J11m, J11n |
| 649 `[cloud]` notifications | remplacé : J11d, J11k2, J11l (UnifiedPush, ntfy) ; APNs : §14, Q2 |
| 650 mises à jour depuis le téléphone | J11m, J11n (démons gérés, CLI d'agents par J6) ; app de bureau → J14 |
| 651, 652 réglages, accueil | J11k2, J11l (navigateur → J12) |
| 653 nouvelle version mobile | J11k2, J11l |
| 654 iPad | J11n |
| 655, 656 coque web, client web appairé | non construits : remplacés par les apps natives et l'app de bureau appairée (§4) ; §14, Q7 |
| 657 modules natifs | J11k2, J11l (retrait de notification, marges du système ; le codec gzip est remplacé par le protobuf binaire ; présence du Play Store : J11k2) |
| 658 outils de publication | J11k2, J11l (CI, APK, IPA, `fastlane`) ; fiche Play : §14, Q2 |
| 662, 663, 664, 665, 666 Live Activities, widgets, lecture, partage, raccourcis | J11m, J11n |
| 667, 668 simulateur diffusé, aperçu par tunnel | J12 |
| 669, 670, 671 revue native, PR, tickets | J11m, J11n |
| 672, 673 flux, tâches planifiées | J13i T8 (Android), T9 (iOS), sur l'atelier de J11m, J11n |
| 674 usage et alertes | J11m, J11n |
| 675 file hors ligne, classer et reporter | J11d (démon), J11k2, J11l |
| 676, 678 glisser, sous-agents | J11k2, J11l |
| 677 pression | J11e (démon), J11m, J11n |
| 679 iPad, palette au clavier | J11n |
| 680 appareil photo | J11k2, J11l |
| 681 transcription sur l'appareil | J11m, J11n (repli par l'hôte : J11d) |
| 682 liste des environnements, diagnostic à traces | J11c (traces), J11k2, J11l |
| 683 approuver un appareil depuis le téléphone | J11b, J11k2, J11l |
| 684, 685, 686 triage, liens, aperçus | J11m, J11n |
| 687 client natif à runtime partagé | J11k2, J11l (`nyris-link`) |
| 691, 692, 693 `[cloud]` relais Orca, edge, courtier | remplacés : `nyris-relay` sans état (J11c) |
| 694 `[cloud]` passerelle de notifications | remplacée : ntfy et UnifiedPush (J11d) |
| 695 `[cloud]` réveil des connecteurs | J13 |
| 696 `[cloud]` contrats | remplacés : `link.proto` (J11a2, J11b), `relay.proto` (J11c) ; aucune base Postgres |
| 697 `[cloud]` services privés d'Orca | remplacés par l'appairage sans compte (J11b) ; artefacts partagés et connecteurs : J13, J14 selon leurs specs |

**Reports vers J11 des specs précédentes** : J2 (commandes rapides → J11e ; plafonds → J11i) ; J3 (emplacements par
hôte, « Exécuter sur », « Oublier » → J11e ; `environmentRecipes`, `scripts.refresh` → J11j ; `scripts.initialize` →
J11e) ; J4 (machines dans la palette et la barre d'état → J11e ; stationnement → J11i ; destination « Mobile » →
J11b) ; J5 (URL transférées → J11f ; PR entre machines, vues par appareil → J11e, J11m, J11n) ; J6 (détection sur un
hôte distant → J11f, J11g ; hibernation → J11i ; présence, filtres par machine, « app fermée » → J11d ; pression →
J11e) ; J7 (chat sur le téléphone → J11k2, J11l) ; J8 (`pair`, `auth`, `--pairing-code` → J11b ; `serve` → J11c ;
`host` → J11f, J11h ; `environment` → J11f, J11j ; skills vers un hôte et entre machines → J11h ; `vmRecipes`, `vm …
doctor`, skill `nyris-per-workspace-env` → J11j ; `project setups` → J11e ; `mcp list --host` → J11h ; `skills share`,
`artifacts`, `mcp connect|env|exec` : leur spec J8 ou J14 les garde, J11 n'ouvre aucune page web) ; J9 (Remote-SSH,
copie entre hôtes → J11f ; routage WSL de la recherche → J11g ; `allow_outside` refusé à distance → J11a2) ; J10
(travailleurs sur une autre machine, délégation → J11h ; activité entre appareils → J11d, J11e).

## 12. Écarts avec les specs précédentes

- **Ancienne spec J11 (2026-12-24)** : remplacée ; numéros arrêtés par le coordinateur au lieu de « à la suite de J10 » ;
  secrets dans le trousseau au lieu de fichiers 0600 ; UniFFI (MPL-2.0) abandonné pour une interface C ; WSL, iPad,
  widgets, Live Activities, dictée, lecture à voix haute, partage, raccourcis, profils, poursuite d'un fil et serveur MCP
  stdio ramenés de J14 dans J11 ; chiffrement des notifications Android par RFC 8291 au lieu de XChaCha maison ; retour
  de la taille du terminal à 5 s (valeur d'Orca) au lieu de 3 s.
- **Architecture §6, §8** (WebSocket dans TLS, clés épinglées) : Noise sur WebSocket sans TLS en direct ; TLS à clé brute
  épinglée vers le relais seulement. **§13** (« clé publique Ed25519 » des téléphones ; commentaire de
  `Device.public_key`) : P-256. « X25519 + HKDF sur la transcription » : tenu par Noise `NK`.
- **J0 `DeviceProof`** : `signature` signe `nyris-device-proof/v1\0auth\0<empreinte>` ; le message ne change pas.
- **J2c1** : les commandes rapides globales passent de `settings.json` au démon (import une fois).
- **J9** (`FileRef { absolute }`, « lire à travers un lien est permis ») : sur un lien, chemins absolus refusés à `read`
  et `peer`, interdits après résolution des liens pour toute portée.
- **J10 (version du 2026-12-24)** : `placement_unsupported` cesse avec `federation.v1` ; l'exception `curl` sert aussi
  ntfy et UnifiedPush.
- **J14 (version du 2026-12-24)** : « coffre » et trousseau du système : J11 pose le magasin de secrets (§5.2) que J14
  étend (clé matérielle, Windows Hello) ; J14 ne reprend plus WSL ni les intégrations mobiles du système.

## 13. Rulings (récapitulatif)

Chaque Ruling est écrit en entier à sa section ; ici, la liste pour relecture.

1. Numéros sur les messages nés en J10 : 1010–1019 (§3).
2. `Request.human_proof` = 319 (§3).
3. Noise `NK` / `NKpsk0` par `snow`, preuve d'appareil P-256 dans le canal (§4).
4. Interface C écrite à la main, sans UniFFI (§4).
5. Tunnels par le démon local, connexion locale passée en tuyau d'octets (§4, §5.12).
6. `ssh` du système et pont stdio aux arguments fixes (§4, §5.23).
7. Tailscale d'abord, relais auto-hébergeable, bascule automatique (§4).
8. UnifiedPush chiffré sous Android, ntfy générique sous iOS, APNs seulement avec un compte Apple (§4).
9. Apps natives sur le cœur `nyris-link` (§4).
10. Aucune surface HTTP pour navigateur ; client web et coque web remplacés par les apps natives (§4).
11. Secrets dans le trousseau du système par `keyring-core` et le `Vault` de J10e (§5.2).
12. Repli sur un fichier 0600 dit, jamais de bascule silencieuse, `secrets migrate` (§5.2).
13. P-256 partout, `ring` (§5.3).
14. Clé de lien sans vérification par usage, clé humaine biométrique (§5.3).
15. Pas de TLS en direct, TLS à clé brute vers le relais (§5.4).
16. `Origin` → 403, autre HTTP → 404 (§5.4).
17. Aucune négociation de version du lien (§5.4).
18. Cinq gardes de rejeu (§5.5).
19. Écoute fermée par défaut (§5.6).
20. Jokers et boucle locale refusés sans option écrite (§5.6).
21. Limites fixes par seaux à jetons (§5.7).
22. Offre créée sur l'hôte par un humain seulement (§5.8).
23. Offre consommée une fois, `pairing_contested` (§5.8).
24. Confirmation par code à 6 chiffres sur l'hôte ou un appareil humain (§5.8).
25. Révocation d'un autre appareil annulable localement, pas celle de l'hôte (§5.9).
26. `admin` local seulement (§5.10).
27. Règle de portée par `match` exhaustif, `LocalOnly` par défaut (§5.10).
28. Portée `peer` restreinte à l'exécution (§5.10).
29. Interdits de lecture après résolution des liens (§5.10).
30. Gestes humains à distance : `mobile` avec preuve, `desktop` par tunnel de l'app, jamais `cli` ni `peer` (§5.11).
31. Preuve humaine sur les octets exacts de la requête (§5.11).
32. Genre `desktop` prouvé par le processus pair (§5.12).
33. Rebond réservé aux genres humains, profondeur 1 (§5.12).
34. Secret d'admission des hôtes sur le relais (§5.13).
35. Routes à secret, une par appareil (§5.13).
36. TLS du relais par clé brute RFC 7250 (§5.13).
37. Requête en vol jamais renvoyée après une bascule (§5.14).
38. « Tailscale » seulement si `tailscale status` le dit (§5.15).
39. Aucun client HTTP neuf dans le démon (§5.16).
40. RFC 8291 par `ring` vers UnifiedPush (§5.16).
41. Texte ntfy générique par défaut (§5.16).
42. Présence : le téléphone sonne quand le bureau est absent (§5.16).
43. Dictée sur l'appareil d'abord, par l'hôte ensuite (§5.17).
44. Un `Link` par hôte dans l'app, le `Link` global reste le local (§5.18).
45. Instantané hors ligne écrit par l'app (§5.18).
46. Taille tenue par le téléphone, retour à 5 s tenu par le démon dès J11a2 (§5.19).
47. Écho prédictif réécrit nativement, vecteurs partagés (§5.19).
48. Commandes rapides globales dans le démon (§5.20).
49. Emplacements par hôte dans `checkouts`, projet ajouté sur l'hôte par J3 (§5.21).
50. Pilotage de l'interface désactivé par défaut, accordé localement (§5.22).
51. Commande SSH distante à jetons fixes (§5.23).
52. `ForwardAgent=no`, `SSH_AUTH_SOCK` retiré, ports sur `127.0.0.1` (§5.23).
53. `StrictHostKeyChecking` relevé à `ask` (§5.23).
54. Aucune phrase de passe gardée (§5.23).
55. Le pont rejoint le démon existant (§5.23).
56. `nyris-release.json` signé par une clé de publication compilée (§5.23, format de J14 depuis la réconciliation).
57. WSL par le même pont, démon dans la distribution (§5.24).
58. Courrier distant relevé par le coordinateur (§5.25).
59. Poursuivre un fil par import de la transcription sur l'hôte cible (§5.25).
60. Serveur MCP stdio de Nyris, pas de point OAuth public sans décision (§5.25).
61. Plafonds Linux par `systemd-run`, désactivés par défaut (§5.26).
62. Stationnement à 15 min (§5.26).
63. Hibernation désactivée par défaut (§5.26).
64. Profils = racines de données séparées, export sans secret (§5.26).
65. Environnements joints par le pont, jamais par une offre (§5.27).
66. Recettes sous la confiance de J3c (§5.27).
67. Verrou de l'app à 5 minutes (§5.28).
68. File hors ligne pour le chat et l'attention, jamais pour le terminal (§5.28).
69. Widgets : Android à chaque notification, iOS par instantané (§5.28).
70. Live Updates Android par UnifiedPush, Live Activities iOS locales (§5.28).
71. Une seule migration `0016_link_hosts.sql` posée par J11a2 (§5.30).
72. Aucun raccourci global par défaut (§5.32).
73. Ordre des sous-plans (§10).
74. Réponses R1 à R40 du contrôle de constructibilité, dont les Rulings de R1, R2, R3, R6, R7, R8, R10, R11, R14, R15, R26 (§15).
75. Amendements venus des plans (§16).

## 14. Questions au propriétaire

Aucune ne bloque la suite : chaque question a une recommandation et un repli déjà écrit dans la spec.

| # | Question | Recommandation | Si pas de réponse |
|---|---|---|---|
| Q1 | Créer les dépôts publics `nyris-android` et `nyris-ios` (MIT) ? | Oui, comme le prévoit l'en-tête de `docs/features.md`. | Les plans J11k1 à J11n commencent dans `mobile/android` et `mobile/ios` de ce dépôt, avec le même contenu ; un `git subtree split` les sortira plus tard sans perte d'historique. |
| Q2 | Prendre un compte Apple Developer (99 $/an) ? Publier sur Google Play (compte, fiche, politique de confidentialité) ? | Apple : pas pour v1 (SideStore et ntfy suffisent à l'usage du propriétaire) ; à prendre si les Live Activities figées ou les notifications génériques gênent. Play : oui en test interne d'abord, l'APK sur GitHub restant la voie libre. | iOS par SideStore, notifications par ntfy, Live Activities locales ; Android par APK sur les publications GitHub. Avec un compte Apple, J11l et J11n ajoutent APNs et les mises à jour à distance des Live Activities sans rien changer au démon (un nouveau `notify_kind`). |
| Q3 | Héberger un relais (petit VPS, quelques euros par mois) ou s'en tenir à Tailscale ? | Tailscale d'abord ; un relais seulement si le VPN gêne sur le téléphone. | Tailscale et réseau local ; `nyris-relay` est livré et documenté, prêt à lancer. |
| Q4 | Serveur ntfy : `ntfy.sh` public ou un serveur à soi ? | `ntfy.sh` avec des sujets secrets de 130 bits et le texte générique par défaut. | `ntfy.sh`. |
| Q5 | Le téléphone est-il Android ou iPhone ? | Sans effet sur la spec (deux apps de première classe) ; ordonnerait seulement J11k2 et J11l si un seul agent est libre. | Les deux en parallèle. |
| Q6 | Générer et garder la clé de publication P-256 (manifestes `nyris-release.json`) et la clé de signature Android comme secrets de la CI ? | Oui : générées hors de la CI par le propriétaire, gardées dans son gestionnaire de mots de passe, copiées dans les secrets GitHub. | Les plans écrivent le code et les tests avec une clé de test ; l'installation d'un démon géré depuis les publications attend la vraie clé (« Envoyer depuis cette machine » marche sans). |
| Q7 | Veut-il un client web (piloter depuis un navigateur sans Nyris installé, l. 613, 655, 656) ? | Non : Nyris est natif ; l'app de bureau appairée et les apps mobiles couvrent l'usage. | Non construit ; à rouvrir en J14 avec une politique de page web dédiée. |
| Q8 | Exposer un point MCP HTTP avec OAuth pour des agents hébergés (ChatGPT, l. 610) ? | Non pour v1 : il exige une exposition publique ; `nyris mcp-server` en stdio sert Claude Code, Codex et les agents de chaque machine appairée. | Non construit. |

## 15. Contrôle de constructibilité : réponses adoptées (normatif)

Un relecteur neuf a lu cette spec comme un constructeur, contre le code de `main` et les tables des plans J6 à J10 ;
quarante constats (Q1 à Q40). Chaque réponse ci-dessous (R*n* répond à Q*n*) **l'emporte** sur le texte des §1 à §14 ;
les sections concernées ont été corrigées quand la correction tenait en une phrase.

**R1 — Tunnel (bloquant).** Ruling: **le tunnel s'ouvre à la place d'une session locale : le client envoie `Hello {
local_token, client_kind, tunnel = TunnelRequest { host_id, client_version, capabilities } }` (`Hello.tunnel`, 18) ; le
démon local ne lance ni `serve()` ni `push_pty_host_state` pour cette connexion ; il ouvre une session de lien neuve
vers l'hôte, y fait Noise, `DeviceProof` (sa clé de machine, ou le pont, R3) et `Hello.delegation`, puis renvoie au
client, comme sa propre réponse, le `HelloAck` de l'hôte (avec `link`) ou son `HelloRejected` ; ensuite il ne fait que
recopier des octets. Une session de lien par tunnel, jamais de multiplexage ; la limite de sessions vaut 64 pour un
appareil `machine` (8 pour un téléphone)** — pourquoi : seul le démon local a les clés et l'empreinte Noise ; une
connexion jamais inscrite aux événements ne peut pas glisser une trame dans le tuyau — coût si faux : une poignée de
main Noise par tunnel (≈ 1 ms). `nyris_runtime::client::Connection::over(stream, ack: v1::HelloAck)` construit la
connexion sur ce flux. La requête 269 et la réponse 135 ne servent plus (réserve de J11b). Sur un lien, le rebond d'un
téléphone se fait de même : une session de lien neuve dont le `Hello` porte `tunnel`.

**R2 — Octets de la preuve humaine (bloquant).** Ruling: **`HumanProof { bytes challenge = 1; bytes signature = 2;
bytes method = 3; }` ; une requête prouvée laisse `Request.method` vide et met dans `human_proof.method` l'encodage
d'un `Request` qui n'a que son `oneof` (ni `id`, ni `human_proof`) ; le démon hache `method`, vérifie la preuve, puis
décode `method` ; `HumanChallenge { bytes method }` porte les mêmes octets. Message signé :
`"nyris-device-proof/v1" 0x00 "human" 0x00 host_id(UTF-8) 0x00 device_id(UTF-8) 0x00 challenge(32 octets bruts)
sha256(method)(32 octets bruts)`, figé par `proof_message_golden`** — pourquoi : prost décode l'`Envelope` entière et
ne rend pas les octets d'un champ ; des octets portés tels quels se vérifient avant tout décodage — coût si faux : aucun.

**R3 — Délégation par un pont (bloquant, sécurité).** Ruling: **`nyris bridge` se connecte au démon de l'hôte avec le
jeton local et `Hello.bridge` (19) ; le démon rend `HelloAck.bridge_nonce` (19, 32 octets) ; le pont recopie ce
`HelloAck` sur stdout ; le démon local distant (celui du portable) répond, à travers le pont, par une trame
`BridgeAuth { delegation, device_id, signature }`, signature de la clé de machine sur `nyris-device-proof/v1\0bridge\0
<host_id>\0<nonce>` ; valide contre `devices` de l'hôte → genre et portée de la délégation (bornés par la portée de
l'appareil) ; absente ou fausse → genre `cli`, portée `control`. L'inscription de la clé de machine dans `devices` de
l'hôte se fait à la première connexion par le pont (`BridgeAuth { enroll: public_key }`), confiance au premier usage :
inscrite au journal d'accès, montrée dans la liste des appareils de l'hôte (« inscrit par SSH le … »), révocable** —
pourquoi : un agent de l'hôte qui lance lui-même `nyris bridge` ne connaît pas la clé de machine du portable ; il peut,
lui, s'inscrire une clé (il est déjà l'utilisateur sur cet hôte), ce qui reste une garde de consentement, dite comme
telle au §8 — coût si faux : sans clé inscrite, les gestes `desktop` à travers SSH et WSL sont refusés (sortie 3), ce
qui est le bon défaut. Le genre `desktop` du côté portable reste celui de J8a (`effective_kind`, R35).

**R4 — Noms du relais.** Fait au §5.13 : paquet `nyris.relay.v1`, messages préfixés `Relay`.

**R5 — Portées de J11, variante par variante.** Complète le §5.10 ; `scope.rs` porte une règle par variante d'action.

| Requête | Règle |
|---|---|
| `link_settings_get`, `serve_status`, `remote_host_list`, `ssh_target_list`, `port_forward_list`, `wsl_distro_list`, `quick_command_list`, `host_pressure_watch`, `environment_list`, `notify_resolve` | `Read` |
| `link_settings_set`, `relay_configure`, `identity_action` (toutes), `app_control_set`, `load_settings_set`, `pair_offer_create`, `remote_host_add`, `ssh_target_edit` (toutes), `wsl_host_action { add, forget, set_reconnect }` | `LocalOnly` |
| `pair_offer_cancel` | `LocalOnly` (seul l'hôte crée une offre) |
| `pair_decision`, `device_action { revoke }` | `HumanGesture` |
| `device_action { unrevoke }` | `LocalOnly` + humain |
| `device_action { rename }`, `device_list`, `link_audit_list` | `Control` |
| `human_challenge`, `quick_command_edit`, `agent_session_import`, `agent_session_export`, `speech_transcribe`, `ssh_prompt_answer`, `remote_host_update` | `ControlHuman` |
| `notify_register`, `notify_unregister`, `notify_settings_set`, `notify_test`, `presence_report` | `Control`, et seulement pour l'appareil qui appelle (son propre enregistrement) |
| `attention_set`, `terminal_take_back`, `ssh_target_test`, `ssh_connect` (cible existante, démon déjà installé), `port_forward_close`, `host_transfer`, `project_setup_create`, `project_setup_delete` (destructif confirmé), `orch_mailbox_sync` (`peer` aussi, pour son exécution), `skill_copy`, `doctor`, `environment_create`, `environment_action { suspend, resume, refresh }`, `wsl_host_action { start, stop }`, `wsl_project_move` | `Control` |
| `ssh_connect` qui installe un démon géré (première fois), `managed_server_action`, `port_forward_open`, `environment_action { destroy, recover }` | `HumanGesture` |

Capacités annoncées : un `Hello` reçu par un lien ou un tunnel perd les capacités réservées au local
(`files.write_outside` et toute capacité que sa spec dit « locale ») avant `ClientCaps::from_hello` ; `HelloAck.caller_*`
(J8a, 5–7) valent faux sur un lien.

**R6 — Interface C.** Ruling: **`nyris_link_open(host_ptr, host_len, client_ptr, client_len)` avec `ClientInfo {
version, capabilities, kind }` (protobuf) ; `on_sign(request_id, purpose, msg_ptr, msg_len)` donne le message complet
(préfixe ‖ empreinte), que l'app signe en ECDSA P-256 **avec** hachage SHA-256 (Android `SHA256withECDSA`, iOS
`.ecdsaSignatureMessageX962SHA256`), signature DER ; `nyris_link_human_challenge` est retiré : l'app envoie
`HumanChallenge` comme toute requête et signe le message de R2 avec sa clé humaine native** — pourquoi : `ring`
`ECDSA_P256_SHA256_ASN1` hache le message ; l'app numérote seule ses `id` — coût si faux : aucun.

**R7 — Service utilisateur.** Le service de J0 n'existe pas dans le code (le démon est lancé par `spawn_detached`).
Ruling: **J11c tâche 2 l'écrit pour les trois OS (agent launchd chargé par `launchctl bootstrap gui/<uid>`, ou
`user/<uid>` sans session graphique ; unité `systemd --user` ; tâche planifiée Windows à l'ouverture de session) et
`ensure_daemon` le préfère quand il est installé ; J11f en dépend** — coût si faux : sans lui, un hôte macOS lancé par
SSH perd le réseau local (TN3179).

**R8 — Pont et démon existant.** Ruling: **l'app de bureau et la CLI installées posent un lien stable
`~/.nyris/bin/nyris` ; la commande distante est l'un de deux jetons fixes, essayés dans l'ordre :
`~/.nyris/bin/nyris bridge --stdin-delegation`, puis `~/.nyris/server/current/nyris bridge --stdin-delegation`
(chacun par `sh -c 'exec …'` avec une chaîne constante) ; un démon géré a son propre `NYRIS_HOME`
(`~/.nyris/server/home`) et ne démarre jamais sur un `NYRIS_HOME` qui porte la marque d'une app installée** — coût si
faux : un hôte où l'utilisateur a Nyris installé et un démon géré aurait deux démons ; la marque l'empêche.

**R9 — WSL.** `wsl.exe -d <distro> --cd ~ --exec .nyris/server/current/nyris bridge --stdin-delegation` (puis
`.nyris/bin/nyris` selon R8).

**R10 — Emplacements distants.** Ruling: **seules les lignes `checkouts.host_id = meta.host_id` sont actives
localement ; `Db::checkouts()` garde sa forme mais chaque appelant qui touche au disque (découverte, confiance, git,
entretien, `missing`, suppression) passe par `Db::local_checkouts()` ; test `remote_checkout_ignored_locally`** —
coût si faux : un appelant oublié traiterait un chemin de B comme local ; J11a2 tâche 6 les liste tous.

**R11 — Reprise et observation.** Ruling: **une bascule ouvre une nouvelle session du protocole ; le client se rattache
à chaque terminal par `TerminalAttach` et reçoit un instantané (pas de reprise par numéro de séquence) ; chat par
`after_seq` de J7 ; `TerminalAttach.observer` (15) attache sans jamais devenir pilote ; un observateur en retard reçoit
un instantané neuf au lieu des différences perdues (pas de `DataGap`)** — coût si faux : quelques Kio de plus à chaque
bascule.

**R12 — Énumérations et `Device`.** `ClientKind.CLIENT_KIND_PEER = 14` ; `RejectReason` `DEVICE_UNKNOWN = 14`,
`DEVICE_REVOKED = 15`, `RATE_LIMITED = 16` ; `Device` : 17 `kind`, 18 `human_key`, 19 `key_hw`, 20 `last_seen_at_ms`,
21 `paired_via`, 22 `revoked_by`, 23 `revoked_locally`, 24 `sessions`, 25 `last_route`, 26 `notify_kind` ; `public_key`
(3) redéfini « P-256 SEC1 ».

**R13 — J10.** Fait au §10.

**R14 — `keyring`.** *(Réconciliation du 2026-12-28 : pas de `keyring` ; les trois magasins de `keyring-core` posés par
J10e, `zbus-secret-service-keyring-store` avec `crypto-rust`.)* Ruling: **magasins natifs macOS et Windows et Secret
Service par `zbus` (sans `libdbus`), jamais `linux-native` (keyutils, perdu au redémarrage) ; chaque appel dans `spawn_blocking`
sous un délai de 2 s ; trousseau choisi puis indisponible plus tard (verrouillé, invite non validée) → le lien seul est
désactivé (`secret_store_unavailable`, Réglages : « Déverrouillez le trousseau, puis Réessayer »), le reste du démon
tourne ; sous macOS sans signature Developer ID, une mise à jour du binaire redemande l'accès : l'app le dit à la
première invite, et un démon lancé sans session graphique passe au repli fichier** — coût si faux : une invite du
trousseau à chaque mise à jour sous macOS tant qu'il n'y a pas de compte Apple (§14, Q2).

**R15 — Espace de noms des secrets.** Ruling: **le compte du trousseau est `<secret_namespace>/<nom>`, où
`secret_namespace` est 16 caractères aléatoires gardés dans `meta` au premier usage** (au lieu de l'empreinte du
chemin) — coût si faux : une base restaurée ailleurs retrouve les noms mais pas les secrets ; le démon le dit et
tire une identité neuve.

**R16 — RFC 8291 et VAPID.** `p256` (« Apache-2.0 OR MIT ») en dépendance **de test** seulement, pour rejouer le vecteur
de la RFC ; VAPID (RFC 8292, ES256 par `ring`, clé `notify/vapid` dans le magasin de secrets) envoyé à chaque
livraison UnifiedPush.

**R17 — Secrets de notification.** `notify_auth` et le point UnifiedPush complet vont dans le magasin de secrets
(`notify/<device_id>/auth`, `notify/<device_id>/endpoint`) ; la base ne garde que l'hôte du point (affichage) ;
`profile export` et les journaux ne les contiennent jamais (test `profile_export_has_no_secret`).

**R18 — Dictée par l'hôte.** La spec J6 renvoie la dictée à J14 : `SpeechTranscribe { bytes pcm }` (une requête, tout
le PCM 16 kHz mono 16 bits, 60 s au plus soit 1,92 Mo) rend `speech_unavailable` tant qu'aucun moteur n'est déclaré
sur l'hôte ; J11d pose la requête et le point d'accroche (`trait SpeechEngine`), J14 le moteur ; test conditionnel.

**R19 — Limites derrière le relais.** Pour une session relayée, la « source » est le `route_id` ; plafond global de
60 poignées de main par minute pour l'ensemble des sessions relayées ; la suspension de l'appairage compte les sources
ainsi définies.

**R20 — Taille avant authentification.** 1 Kio par message Noise de poignée de main, 4 Kio pour le message qui porte le
`Hello`.

**R21 — Invites SSH.** `ssh_prompt_answer` est `ControlHuman` (`desktop` par `effective_kind` de J8a, ou téléphone) ;
`nyris askpass` s'authentifie auprès du démon par un jeton à usage unique écrit dans un fichier 0600
(`<NYRIS_HOME>/ssh/askpass-<id>`), dont seul le chemin passe dans l'environnement d'OpenSSH ; le fichier est effacé à
la fin de la connexion.

**R22 — Poursuivre un fil.** `agent_session_export { agent, session_id }` (311, pris dans la réserve, opération longue)
sur l'hôte source dépose la transcription dans son dossier de transfert ; le démon local la copie en morceaux vers
l'hôte cible par le mécanisme de `host_transfer` (budget §5.7), puis appelle `agent_session_import { agent,
session_id, cwd, staged_path }` ; aucune trame ne dépasse 16 Mio.

**R23 — Sortie des recettes.** Les scripts `create` et `resume` écrivent leur JSON dans le fichier
`$NYRIS_ENV_RESULT` (chemin donné par le démon), jamais sur la sortie du terminal ; les démons gérés Linux sont
publiés aussi en binaires statiques musl (conteneurs Alpine).

**R24 — Présence et liens de notification.** L'app envoie `presence_report` sur **chaque** `Link` (local et tunnels) ;
`notify_resolve { token }` (312, réserve) → `notify_target` (149, réserve) résout `nyris://n/<jeton>` sous iOS.

**R25 — Dispositions d'un espace distant.** `ws:<id>` vit chez l'hôte de l'espace (partagé par les bureaux qui s'y
connectent) ; `ui.windows` et `ui.sidebar` restent locales, avec des références `host_id:workspace_id`.

**R26 — Migration unique.** Ruling: **`0016_link_hosts.sql` est posée par J11a2 ; un plan J11 suivant qui découvre un
besoin de schéma l'ajoute à `ensure_j11_columns()` de `db.rs` (ajouts idempotents `ALTER TABLE … ADD COLUMN` et
`CREATE TABLE IF NOT EXISTS`, joués à chaque ouverture après les migrations) et l'écrit dans la table du §5.30** —
pourquoi : une migration fusionnée ne se rejoue pas, et le coordinateur n'a donné qu'un numéro — coût si faux : un
petit code de schéma hors du fichier de migration, testé (`j11_columns_idempotent`).

**R27 — SideStore.** J11l tâche 1 vérifie la signature d'un compte Apple gratuit avec l'app, une extension (widgets
et Live Activities) et un App Group ; la feuille de partage est une seconde extension, abandonnée sous un compte
gratuit si la limite de 10 App ID par semaine l'empêche (dit dans l'aide) ; l'app se re-signe tous les 7 jours par
SideStore.

**R28 — Découpage.** Fait au §10 : J11a coupé en J11a1 et J11a2, J11k en J11k1 et J11k2, la tâche « `Hosts` » de J11e
coupée par familles de vues.

**R29** : `secrets migrate` est en J11c partout. **R30** : la première installation d'un démon géré est un geste humain
(R5). **R31** : connexion « interactive » = à la demande d'un humain (sans `BatchMode`) ; reconnexion au lancement, tests
et fédération = `BatchMode=yes`, un échec affiche « Reconnecter ». **R32** : `--pairing-code` prend la charge complète
`nyris://pair?c=…` (ou sa seule valeur `c`). **R33** : Ctrl-C sur `nyris serve` éteint le partage, sauf si le service
porte le partage. **R34** : l'enregistreur de goldens est une tâche de J11a1. **R35** : le genre `desktop` réutilise
`effective_kind` et `identify` de J8a (`ConnHandle.peer`), rien n'est réécrit. **R36** : dépendances transitives
admises si leur licence est MIT, Apache-2.0, BSD ou ISC ; `tokio-tungstenite` sans `webpki-roots` ni
`native-tls`, avec `rustls-tls` seul. **R37** : `attention_set { target = activity_event_id | terminal_id, action =
read | settle | snooze(until) }` ; une cible terminal s'applique à tous ses événements d'activité ouverts et appelle le
« vu » de J6c. **R38** : `PairRequest.proof` (clé de lien) et `PairRequest.human_proof` (clé humaine). **R39** :
`oom_score_adj` posé dans le `pre_exec` du pty-host, par un champ du message de lancement de `pty_host.proto` (§3).
**R40** : `zoom::scaled(px, cx)`, corrigé au §5.33.

## 16. Amendements venus des plans (normatif)

Les seize plans ont été écrits contre cette spec ; en les écrivant, leurs auteurs ont tranché des détails que la spec
laissait ouverts ou qu'un fait du code contredisait. Ceux qui touchent un autre plan ou la spec sont recopiés ici ;
chacun est écrit en entier, avec son pourquoi et son coût, dans la section « Écarts du plan avec la spec » du plan cité.

**Faits du code.**
- J3 écrit `checkouts.host_id = 'local'` (constante `LOCAL_HOST` de `projects/add.rs`), pas `meta.host_id` :
  `Db::local_checkouts()` accepte les deux (J11a2, corrige R10) ; un `clippy.toml` interdit `Db::checkouts` hors des
  sites permis.
- La dictée et la mise à jour des CLI d'agents sont renvoyées à J14 par la spec J6 : `speech_transcribe` n'est servi que
  si un moteur est inscrit (capacité `speech.host.v1`, J11d) ; le bouton « Mettre à jour les CLI d'agents » reste masqué
  et la l. 650 reste `[~]` (J11m, J11n).
- Aucun serveur MCP de Nyris n'existe dans J8 : J11h l'écrit à la main (tâche 7).

**Protocole** (tous dans les blocs de J11, aucun numéro de réserve pris) :
- `ClientKind` passe dans `link.proto`, `daemon.proto` fait `import public` (J11a2) ; énumération `LinkScope { READ = 1,
  CONTROL = 2 }` sans `admin` dans `link.proto` (J11a1) ; message `PairDeviceConfirm { accepted }` du canal
  d'appairage (J11a1) ; `RelayRoute.pin` = SHA-256 du SPKI du relais (J11a1, J11c).
- Un tunnel qui ne s'ouvre pas répond `Response { id: 0, error }` à la place du `HelloAck` (J11b) ; `Delegation.depth`
  (J11b) ; l'événement 46 a pour type `PairNotice` (le nom `PairPending` est pris par le canal, J11b).
- `RemoteHost.traces` 30, `RemoteHost.better_path` 31, `RemoteHostList.with_traces` 30 (J11c) ; `RemoteHost.state`
  gagne `stopped` (J11g).
- `HostTransfer` (299) porte un `oneof { start, read, write }` (J11f) ; `AgentSessionImport.workspace_id` 5 (J11h).
- `ExternalEditorOpen` (`files.proto`, J9a, libre après J9 : 5) gagne `ssh_host_id` 15 et `remote_path` 16 (J11f,
  règle du §3).
- Message de lancement du pty-host : `Spawn.oom_score_adj = 18`, capacité du pty-host `pty.oom_score_adj.v1` (J11i).
- `AttentionSet` gagne l'action `reopen` (« Annuler », J11d).
- Interface C : rappels avec `void *ctx`, `NyrisCallbacks.abi_version`, fonction pure `nyris_link_human_message`,
  `generation` de session (J11k1).

**Règles.**
- Une signature d'appareil fausse rend `DEVICE_UNKNOWN`, comme un appareil inconnu ; `DEVICE_REVOKED` seulement après
  une signature valide (J11a2).
- Un `LinkSettingsSet` qui élargit l'exposition exige un geste humain local ; restreindre reste libre (J11a2).
- Les interdits de lecture s'étendent aux identifiants courants (`gh`, `.git-credentials`, `.netrc`, `.gnupg`, AWS,
  Docker, Kubernetes) et se vérifient aussi par `(dev, inode)` (J11a2).
- `device_action { revoke }` visant l'appareil appelant lui-même est `Control` sans preuve (`nyris auth logout`, J11b).
- Le démon ne coupe jamais un tunnel qui marche pour changer de chemin : il pose `better_path`, l'app ouvre un tunnel
  neuf, se rattache, puis ferme l'ancien (J11c, précise §5.14).
- Le secret d'admission du relais est dérivé de sa clé (HKDF) ; un seul élément `relay/server` (J11c).
- `curl` reçoit URL et en-têtes par `-K -` sur stdin et le corps par un fichier 0600 éphémère, le point UnifiedPush et le
  sujet ntfy étant des secrets (J11d, remplace « corps sur stdin » du §5.16).
- `PresenceReport` est réservé au genre `desktop` : un rapport toutes les 30 s, périmé à 90 s (J11d).
- Un dossier de transfert `<NYRIS_HOME>/transfer/` est la seule écriture absolue admise d'une connexion distante dans
  la garde de J9, purgé à 24 h (J11h, sert R22 et J11m).
- `skills install --host --approve` et `skills copy --approve` depuis une CLI distante sortent avec 3 (§5.11 l'emporte
  sur la phrase du §5.25, J11h).
- Un espace distant se nomme `host_id:workspace_id` dans les documents locaux (J11e, précise R25).
- `profile export` écrit un dossier, pas une archive (J11i) ; un environnement garde son espace dans le démon du projet
  et désigne l'espace réel sur la machine par `environments.remote_workspace_id` (J11j).

**Ordre.** Ruling: **les parties « app » des tâches 9 à 11 de J11f et sa tâche 12 partent après la fusion de J11e** —
pourquoi : elles ont besoin de `Hosts` — coût si faux : J11f et J11e ne sont parallèles que pour le démon.

## 17. Réconciliation inter-jalons (2026-12-28)

Cette section vient de la relecture croisée des specs et plans J10 à J14 (`.superpowers/sdd/docs-j10-j14-cross-review.md`
dans l'arbre de travail du coordinateur). **Elle prime sur le texte qui précède** là où elle le précise ou le contredit ;
les plans du 2026-12-28 de ce jalon sont corrigés en conséquence. Règle générale : le premier jalon de la chaîne
J10 → J11 → J12 → J13 → J14 qui pose un module, une capacité, une table, un message ou une grammaire le possède ; les
suivants l'étendent (« Modify », `ALTER`, variantes neuves) et ne le recréent jamais.

### 17.1 Portées (C1)

`link::scope::rule(&Method) -> Rule` (§5.10, J11a2) est **le seul** mécanisme de portée de Nyris : ni option
`(nyris.scope)`, ni `Scope` propre à un domaine. J11a2 classe les requêtes de J0 à J10 sous leurs noms réels ; pour J10,
ceux de la spec J10 du 2026-12-28 (§10.1), et non ceux du 2026-12-24 (`worker_stop`, `approval_answer`, `orch_brief`…
n'existent plus). J12, J13 et J14 ajoutent chacun le bras de chaque requête qu'ils créent, dans la tâche qui la crée,
d'après la table de leur spec (J12 §11, J13 §12, J14 §15).

### 17.2 Ce que J11 possède et ce qui a changé

- **WSL (C4)** : J11g possède WSL (`hosts/wsl/`, démon invité par distribution, `wsl_distro_list` 300,
  `wsl_host_action` 301, `wsl_project_move` 302, `WslDistro`, `CAP_WSL`, `nyris wsl`). J14j n'y ajoute que la variante
  `register_cli = 7` de `WslHostAction` (inscription de la commande `nyris` dans la distribution), le champ
  `WslDistro.cli_registered`, `nyris wsl register` et le bouton de la page WSL ; la `Request` 402 de J14 reste `reserved`.
- **Manifeste des publications (I6)** : J11f crée `nyris_runtime::release` au format de J14 §5.5 (`nyris-release.json`,
  clés par rôle en hexadécimal, `signed_bytes`, `verify_manifest`) et l'outil `nyris-release` minimal (`manifest`,
  `signed-bytes`, `verify`) pour le démon géré ; J14b l'étend
  (fraîcheur, rotation, révocation, rangs de signature) et fond `server-release.yml` dans `release.yml`. Plus de
  `crates/nyris-daemon/keys/release-p256.pub`.
- **`nyris://prompt` (I7)** : la seule grammaire est celle de J11e (`nyris_runtime::prompt_link::parse`), qui gagne le
  paramètre `workspace` ; J14h la réutilise dans `deep_link::parse`.
- **Docteur (I1)** : `Doctor` 307, `DoctorReport` 147 et `nyris doctor` sont à J11i ; J14g y ajoute ses lignes
  (`DoctorLine`) sans message neuf.
- **Dictée (I4)** : `speech_transcribe` 281 et le point d'accroche `SpeechEngine` sont à J11d ; J14m4 (tâche 8b) y inscrit
  le moteur `sherpa-onnx` du démon.
- **Écrans mobiles de J13 (I3)** : les lignes 642, 644, 645, 672 et 673 sont construites par J13i (tâches 8 et 9) dans
  `nyris-android` et `nyris-ios`, sur l'atelier de J11m et J11n : leurs requêtes n'existent qu'à J13.
- **Coffre et réseau (C2, C3)** : J11 ne prend pas `keyring` ; ses secrets passent par `keyring-core` et le `vault::Vault`
  de J10e (service `dev.nyris.app`) ; le repli fichier des clés du lien (`FileStore`, `<NYRIS_HOME>/link/secrets`)
  reste dans le démon quand le trousseau manque (`open_store` de J11a1, R14) et dans `nyris-relay`. Les notifications passent par `net/curl.rs` de
  J10e (étendu, jamais recréé).
- **Noms de J10** : les plans J11 suivent les noms de J10 du 2026-12-28 (`HumanAnswer`, `WorkerPermission`, `WorkerEnd`,
  `orch_dispatch`), non ceux du 2026-12-24.
- **Ancienne spec (I8)** : la spec et les treize plans J11 du 2026-12-24 portent l'encart « Remplacé ».
