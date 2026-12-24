# J11 — Relay, machines distantes et apps mobiles : conception

Date : 2026-12-24. Spec parente : `2026-12-17-nyris-architecture-design.md` (§2 « télécommande mobile », non-objectif
« backend hébergé », §5 « plusieurs démons, plusieurs machines », cycle de vie du démon en service, cohabitation avec
Orca, §6 protocole, poignée de main et modèle « appareil », §7 aucun secret en clair, §8 `rustls`, §12 distribution sans
compte Apple, §13 « Relay et mobile, cadré dès maintenant », §18 tri des cases `[cloud]`). Specs voisines, pour ce que
J11 reprend et pour leurs reports vers J11 :
- `2026-12-18-j2-terminal-design.md` §4 (démon seul émulateur, images de lignes, client « pilote » qui seul
  redimensionne, flux d'observation qui peut perdre des octets) et §8 (synchronisation des commandes rapides, plafonds
  des terminaux sous Linux) ;
- `2026-12-21-j3-projets-sidebar-design.md` §5 (emplacements `host_id`, `setup_state`, `setup_method` : « J11 ajoute des
  lignes, pas de colonnes ») et §8 (« Exécuter sur », mise en place sur une autre machine, « Oublier » un espace distant,
  clés `environmentRecipes`, `scripts.initialize`, `scripts.refresh` d'`orca.yaml`) ;
- `2026-12-24-j4-onglets-splits-fenetres-design.md` §5.12 (stationnement côté démon) et §8 (hôtes dans la palette,
  connexions d'hôtes dans la barre d'état, destination « Mobile » du rail) ;
- `2026-12-24-j5-git-design.md` §8 (l. 242 PR entre environnements et vues par appareil, l. 156 URL transférées) ;
- `2026-12-24-j6-agents-design.md` §5 (détection, notifications « app fermée : ntfy en J11 ») et §8 (hibernation, présence,
  filtres par machine, pression mémoire dans les clients, détection sur hôtes distants) ;
- `2026-12-24-j7-chat-design.md` §5 (les clients mobiles passent par le même flux ; `ChatSend.message_id`) ;
- `2026-12-24-j8-skills-mcp-cli-design.md` §5.2 (codes de sortie, « qui répond à la question », **accès complet**,
  décision 5 bis, `--approve`) et §8 (`serve`, `pair`, `auth`, `host`, `environment`, `--environment`,
  `--pairing-code`, `skills share`, `artifacts`, `mcp connect|env|exec`, `vm … doctor`, configurations par hôte,
  `per-workspace-env`, `vmRecipes`, envoi de skills vers un hôte) ;
- `2026-12-24-j9-editeur-fichiers-design.md` §5.2 (garde de chemin ; `files.write_outside` refusé sur une connexion
  distante) et §8 (Remote-SSH, copie entre hôtes, routage WSL) ;
- `2026-12-24-j10-orchestration-design.md` : modèle de cette spec ; §5.2 (expéditeurs), §5.7 et §5.9 (consentement),
  §5.15 (appel `curl` gardé), §8 (travailleurs sur un serveur appairé, fédération, délégation vers une machine, activité
  entre appareils).

État du dépôt lu sur la branche `j3-projets` : `proto/nyris/v1/daemon.proto` (`Hello.auth` = `local_token` ou
`DeviceProof { device_id, signature }` « réservé J11 », `ClientKind` `DESKTOP|CLI|MOBILE`, `DeviceScope`
`READ|CONTROL|ADMIN`, message `Device`), `crates/nyris-daemon/migrations/0001_init.sql` (table `devices` : `id`,
`name`, `public_key` « Ed25519 », `scopes`, `created_at_ms`, `revoked_at_ms`), les `Cargo.toml` du démon et de l'app
(aucun crate réseau ni cryptographique direct ; `rustls 0.23.49`, `ring 0.17.14`, `hkdf`, `sha2`, `zeroize` présents au
`Cargo.lock` par dépendances), et les champs `license` de crates du registre local (`rustls` « Apache-2.0 OR ISC OR
MIT », `ring` « Apache-2.0 AND ISC », `ed25519-dalek` « BSD-3-Clause », `russh` « Apache-2.0 », `keyring` « MIT OR
Apache-2.0 », `p256`). `snow`, `uniffi`, `tokio-tungstenite`, `qrcode`, `rcgen` ne sont pas dans le registre local :
**versions et licences à vérifier au plan**.

Code lu :
- Orca, commit `aa011193` (MIT, « Copyright (c) 2026 Lovecast Inc. ») :
  - documentation : `docs/site/content/docs/{remote-servers,mobile,ssh,ways-to-run}.mdx`,
    `model/orca-yaml.mdx` (`environmentRecipes`) ;
  - chiffrement : `mobile/src/transport/encryption/{e2ee,mobile-paired-e2ee-primitives,
    mobile-device-key-auth-contract}.ts`, `src/shared/remote-runtime/e2ee/{paired-e2ee-v2-key-schedule,
    mobile-e2ee-v2-contract,mobile-e2ee-v2-framing}.ts` ;
  - appairage : `src/shared/remote-runtime/pairing/{pairing,mobile-relay-pairing-offer,ticket-exchange-contract,
    device-key-proof,mobile-pairing-protocol-limits}.ts`, `mobile/src/pairing/mobile-pairing-offer-scope.ts` ;
  - `src/shared/remote-runtime/paired-request-budget.ts`, `src/shared/workspace-setup/orca-yaml-hook-types.ts`
    (`scripts.initialize`, `scripts.refresh`) ;
  - SSH : `src/main/ssh/system-transport/{ssh-transport-selection,system-ssh-args}.ts` (options passées à `ssh`) ;
  - `src/renderer/src/components/terminal-pane/mobile-driver/MobileDriverOverlay.tsx` (taille tenue par le téléphone) ;
  - listes : `src/main/{ssh,server,network,remote-policies,runtime}`, `mobile/src/{transport,pairing}`,
    `cloud/apps`, `src/shared/remote-runtime`.
- **T3Code n'est pas dans `.refs`** : ses lignes (l. 603–615, 662–687) sont conçues d'après le texte de
  `docs/features.md` seul, sans son code.

Aucun code GPL lu (crates `remote`, `remote_server`, `rpc`, `collab`, `terminal`, `settings`, `workspace` de Zed,
Kitty, Ghostty). Aucune donnée d'Orca ni d'agent lue sur la machine, aucun dossier `~/.ssh`, `~/.claude`, `~/.codex`,
aucune commande réseau.

**Mode de décision.** Le propriétaire est absent et a délégué toutes les décisions de J11 (« tu peux répondre à tes
questions toi-même en regardant mes habitudes, en tranchant entre Orca, T3Code, etc. »). Habitudes : Orca tous les
jours ; **il pilote aujourd'hui ses agents depuis son téléphone par le relais d'Orca**, donc aussi en 4G ; un worktree
par tâche, beaucoup d'agents Claude et Codex en parallèle ; Mac AZERTY sous macOS 27 ; pas de compte Apple Developer
(architecture §12 : iOS par SideStore, notifications par ntfy) ; compte Google Play payant. La plateforme de son
téléphone n'est pas connue : les deux apps sont de première classe. Chaque choix est écrit « Décision : … — pourquoi »
et relevé au §9 avec son coût en cas d'erreur. Le dépôt est public : aucune adresse, aucun nom de machine, compte ni
réglage du propriétaire n'apparaît ici ; les adresses d'exemple sont génériques (`100.64.x.y`).

## 1. Intention

- **Piloter ses agents depuis son téléphone, partout.** Au bureau sur le Wi-Fi, dans le train en 4G : voir qui a besoin
  de lui, lire le terminal ou le chat d'un agent, répondre, lancer un agent, relire un diff, committer. Comme avec le
  relais d'Orca, mais **sans compte ni backend hébergé** : Tailscale, le réseau local, ou un relais que l'on héberge
  soi-même.
- **Une machine travaille, les autres regardent.** Un Mac mini, un serveur Linux ou une machine joignable en SSH fait
  tourner les agents ; le portable et le téléphone s'y branchent. Les agents continuent quand le portable dort.
- **Tout est chiffré de bout en bout, rien n'écoute sans qu'on l'ait demandé.** Un relais ne voit que des octets
  chiffrés ; un appareil perdu se révoque en un clic et se déconnecte dans la seconde.
- **Plusieurs machines dans une fenêtre.** La barre de gauche montre les projets de chaque machine, avec sa couleur ; on
  choisit où lancer un espace ; un coordinateur fait travailler un agent sur une autre machine.
- **Ce qui tourne ailleurs se comporte comme ce qui tourne ici.** Fichiers, git, terminaux et agents d'une machine
  distante passent par son démon (architecture §4) : l'app et les téléphones n'ont rien de spécial à faire.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs.** À la fin de J11 :
1. le **lien** : transport chiffré de bout en bout entre clients et démons (Noise sur WebSocket), clés d'appareil,
   protection contre le rejeu, limites de débit, écoute fermée par défaut (l. 625, 626) ;
2. l'**appairage** par code QR, lien ou code collé, avec confirmation sur l'hôte ; la liste des appareils et leur
   révocation ; « Partager cette machine » ; `nyris pair`, `nyris auth`, `--pairing-code` (l. 447, 448, 495, 585,
   586, 596, 621, 683) ;
3. le **serveur** `nyris serve` et son service, la détection de Tailscale, un **relais auto-hébergeable**
   (`nyris-relay`) et la bascule entre chemins direct et relayé (l. 446, 573, 587, 588, 604, 607, 614, 622, 691–693,
   696) ;
4. les **notifications** vers le téléphone par ntfy et UnifiedPush, la présence, les filtres par machine (l. 649, 694 ;
   J6 l. 338, 339) ;
5. **plusieurs machines dans l'app** : barre de gauche par machine, « Exécuter sur », palette et barre d'état, mise en
   place d'un projet sur une autre machine, pression des machines et répartition, taille du terminal tenue par un
   téléphone, écho prédictif, commandes rapides dans le démon, pilotage de l'interface accordé (l. 563, 568, 577, 578,
   580, 589, 594–597, 603, 605, 623 ; J3, J4, J5 l. 242, J6 l. 356) ;
6. les **hôtes SSH** par le `ssh` du système, démon installé et tenu à jour sur l'hôte, invites d'identification, ports
   transférés, fichiers téléchargés et copiés entre hôtes, éditeur externe en Remote-SSH (l. 569–572, 574–576 ; J5
   l. 156, J9 l. 518, 522) ;
7. la **fédération** : travailleurs d'orchestration sur une autre machine, délégation vers une machine, skills et
   serveurs MCP gérés sur un autre hôte, `nyris host` et `nyris environment` (l. 426, 429, 456, 457, 473, 541, 544,
   606 ; J10 l. 402) ;
8. la **charge des machines** : plafonds des terminaux sous Linux, protection contre l'OOM, stationnement côté démon,
   hibernation des agents, `nyris doctor` (l. 564, 615 ; J4 §5.12, J6 l. 263) ;
9. les **environnements à recettes** (VM, conteneurs) par un pilote de scripts, leur docteur, le plugin Multipass livré
   (l. 434, 460, 590–593 ; J3 `environmentRecipes`, `scripts.refresh`) ;
10. les **apps mobiles natives** `nyris-android` (Kotlin) et `nyris-ios` (Swift), qui partagent le cœur réseau en Rust :
    piloter (machines, agents, terminal, chat, approbations, file hors ligne, notifications) puis l'atelier (fichiers,
    git, revue, PR, tâches, nouvel espace, historique, comptes, MCP, commandes rapides) (l. 621–641, 643, 649–652, 657,
    669–671, 674–678, 680, 682–687) ;
11. tout le reste des lignes 561 à 697 de `docs/features.md` et des reports vers J11, ou déplacé avec sa raison (§8).

**Non-objectifs** :
Rien n'est abandonné : chaque ligne de `docs/features.md` a un jalon (règle du propriétaire). Hors de J11, avec leur
jalon :
- navigateur sur le téléphone, navigateur distant diffusé, aperçu d'un serveur de dev par tunnel dans un navigateur
  flottant, simulateur diffusé, onglets de navigateur pilotés par un hôte SSH → **J12** ;
- bots, automatisations, discussions de groupe, éditeur de tâches planifiées, réveil des connecteurs → **J13** ;
- WSL (hôtes, relais, assistant de migration, aides invitées, dossiers Windows), profils de données, client web
  appairé et coque web mobile, liens de partage lisibles par un navigateur (`skills share`, `artifacts`, liens
  invités), point MCP OAuth pour agents extérieurs, `mcp connect|env|exec`, poursuivre un fil sur une autre machine,
  APNs, Live Activities, widgets, raccourcis d'écran d'accueil, feuille de partage, iPad, dictée, lecture à voix haute,
  audio bidirectionnel, mise à jour de l'app de bureau et des CLI d'agents, canaux Stable et Nightly, outils de
  publication en boutique → **J14** (§8).

**Anti-objectifs** :
- un démon qui écoute le réseau sans que l'utilisateur ait allumé le partage ; une écoute sur `0.0.0.0` ou `::` par
  défaut (Orca le fait pour `--mobile-pairing` : pas Nyris) ;
- un jeton local (fichier 0600 de J0) accepté depuis le réseau ;
- un relais, un serveur ntfy ou un réseau qui lit un octet de terminal, de fichier, de message ou de clé ;
- une cryptographie écrite à la main : poignée de main, chiffrement et signatures viennent de crates revus (`snow`,
  `ring`) ; le cadrage maison d'Orca (`secretbox` à nonce tiré) n'est pas repris ;
- un code d'appairage qui sert deux fois, qui vit plus de 5 minutes, ou qui suffit seul à appairer sans confirmation ;
- une mutation rejouée automatiquement après une reconnexion (architecture §13), hors des envois dédoublonnés par
  identifiant client (§5.25) ;
- un appareil qu'on ne peut pas révoquer tout de suite, ou dont la révocation laisse une session vivante ;
- un geste humain de J8 et J10 (accès complet, réponse humaine, confiance d'un dépôt, connexion d'une source) accordé
  par une CLI distante, un démon pair ou un `--yes` venu du réseau ;
- une clé privée dans SQLite, le dépôt, un journal ou le coffre Obsidian ; une clé d'appareil du téléphone lisible sans
  le déverrouillage de l'utilisateur ;
- une surface HTTP lisible par un navigateur ouverte par J11 (§4, partages) ;
- un agent qui tourne sur le téléphone (architecture §2) ;
- une app qui gèle parce qu'une machine est injoignable ;
- un crate GPL ; du code GPL lu ou repris.

## 3. Contraintes

- **Numéros du protocole et migration.** Ils **suivent ceux de J10** et sont arrêtés par J11a à son contrat. Cette spec
  ne donne que des noms.
- **Protocole additif**, trois fichiers neufs importés par `daemon.proto` : `proto/nyris/v1/link.proto` (appareils,
  appairage, preuves, tunnels, hôtes connus), `proto/nyris/v1/hosts.proto` (SSH, environnements, pression, charge),
  `proto/nyris/v1/relay.proto` (le petit protocole de contrôle du relais). Une capacité par plan du démon :
  `link.v1` (J11a), `link.relay.v1` (J11b), `notify.v1` (J11c), `hosts.v1` (J11f), `ssh.v1` (J11i),
  `federation.v1` (J11j), `load.v1` (J11k), `environments.v1` (J11l). Sans elles, l'app masque les pages et la CLI
  refuse avec la phrase de J8a (« Ce démon ne gère pas <capacité> … »). Les apps mobiles lisent les capacités de chaque
  hôte et masquent ce qu'il ne sert pas.
- **Dépôts.** Le démon, l'app, la CLI, le relais et le cœur réseau partagé (`crates/nyris-link`) vivent dans ce dépôt.
  Les apps vivent dans `nyris-android` et `nyris-ios` (en-tête de `docs/features.md`) ; elles prennent `proto/` et
  `nyris-link` à une étiquette de ce dépôt (architecture §6).
- **Crates neufs, nommés** (licences et versions à vérifier au plan, aucune autre entrée) :
  - `snow` (Noise, attendu Apache-2.0 ou MIT) — poignée de main et chiffrement du lien ;
  - `tokio-tungstenite` (WebSocket, attendu MIT) avec `rustls` (déjà au lock) — lien et relais ;
  - `ring` (déjà au lock par `rustls`, « Apache-2.0 AND ISC ») — signatures ECDSA P-256 des appareils, aléa ;
  - `qrcode` (attendu MIT ou Apache-2.0) — QR dans l'app et dans le terminal ;
  - `rcgen` (attendu MIT ou Apache-2.0) — certificat auto-signé du relais seulement ;
  - `chacha20poly1305` (attendu Apache-2.0 ou MIT, déjà tiré par `snow`) et `hkdf` (déjà au lock) en dépendances
    directes du démon — chiffrement des notifications et dérivations (§5.21, §5.12) ;
  - `uniffi` (MPL-2.0, **non modifié** : admis par la règle de licences de J0, comme `cbindgen`) — liaisons Kotlin et
    Swift de `nyris-link`, dans les seules cibles mobiles.
  Côté apps : Wire (Kotlin) et swift-protobuf (architecture §6), connecteur UnifiedPush (Android, attendu Apache-2.0),
  le reste vient du système (Jetpack Compose, SwiftUI, Keystore, Secure Enclave). Aucun client HTTP dans le processus :
  ntfy passe par l'appel `curl` gardé de J10 (§5.21).
- **Outils du système** : `ssh` (OpenSSH) comme `git`, `gh`, `glab` et `curl` (§4) ; `systemd-run` sous Linux pour les
  plafonds (§5.23) ; `tailscale` lu s'il est présent, jamais exigé (§5.14).
- **Sortie de la CLI** : règles de J8 décision 4 (objets nus, codes 0, 1, 2, 3, 124). Tout geste humain demandé par
  une CLI distante sort avec 3 (§5.10).
- **Pas de JavaScript, pas de vue web** dans l'app (J7 §5.7, J8 §3) ; les apps mobiles sont natives.
- **Licences.** Valeurs et règles d'Orca créditées dans `THIRD_PARTY_NOTICES.md` : refus des adresses publiques et
  liste des plages admises, 6 échecs en 15 minutes du superviseur, preuves d'appareil séparées par usage
  (`…/v1\0usage\0empreinte`), nettoyage des noms d'appareil, taille tenue par le téléphone et « Tout reprendre »,
  import de `~/.ssh/config` par `ssh -G`, options de `ssh` (`ControlPersist 300`, `ServerAliveInterval 15`), commandes
  Remote-SSH des éditeurs, champs de recette d'`environmentRecipes`, `scripts.initialize` et `scripts.refresh`, limites
  d'`orca.yaml` (256 recettes).
- **Machine du propriétaire.** Au plus deux agents lourds pendant la construction ; les apps se construisent en CI
  (runners GitHub), le Mac ne construit que l'app iOS pour l'essai à la main (`nice -n 10`, `-j 3`).

## 4. Approches considérées

**Quelle couche chiffre de bout en bout.** Deux phrases de J0 tirent en sens contraire : §6 et §8 prévoient un
WebSocket dans TLS (`rustls`, clés épinglées) ; §13 prévoit X25519 + HKDF sur la transcription et un relais qui ne voit
que des trames chiffrées. Contraintes : la même implémentation revue doit tourner dans le démon, l'app, Kotlin et Swift,
et traverser un relais qui ne fait que recopier des octets.

| | Pour | Contre |
|---|---|---|
| A. TLS 1.3 de bout en bout (serveur `rustls`, TLS natif des téléphones, clé épinglée, appareils par mTLS) | piles revues partout | dans un relais WSS il faut du TLS dans du TLS, que ni `URLSession` ni OkHttp ne font ; l'mTLS avec une clé du Secure Enclave passe par `SecIdentity`, lourd ; aucun accès à l'exportateur TLS depuis `URLSessionWebSocketTask` ni OkHttp pour lier une preuve |
| B. Cadrage maison façon Orca (X25519, `secretbox`, compteurs) | prouvé chez Orca | cryptographie écrite à la main, refusée par les anti-objectifs ; à porter trois fois |
| **C. Noise (`snow`) dans un cœur Rust partagé (`nyris-link`), lié aux apps par UniFFI** (décision) | un protocole formel, une seule implémentation revue pour le démon, l'app, la CLI, Android et iOS ; le relais recopie des octets ; vecteurs de test communs | Rust dans la chaîne de construction des apps ; UniFFI est MPL-2.0 (admis non modifié) |
| D. Ne compter que sur Tailscale (WireGuard) | rien à chiffrer | rien pour le réseau local ni le relais ; l'authentification d'un appareil n'existerait pas |

Décision : **Noise `NK` (session) et `NKpsk0` (appairage), suite `25519_ChaChaPoly_SHA256`, par `snow`, dans le crate
`nyris-link` ; l'appareil prouve son identité dans le canal par une signature ECDSA P-256 de l'empreinte de la poignée
de main (`DeviceProof` de J0)** — pourquoi : l'hôte est authentifié par sa clé statique épinglée à l'appairage (c'est le
« X25519 + HKDF sur la transcription » de §13, mis en forme par un protocole revu) ; la preuve d'appareil dans le canal
garde le schéma de J0 (`Hello.auth.DeviceProof`) et permet une clé **non exportable** dans le Secure Enclave et le
Keystore, qui ne font que du P-256 ; Orca lie de même ses preuves à la transcription. TLS (`rustls`) ne sert plus que
pour joindre un relais (§5.12). Écart avec J0 relevé au §8.

**Où vivent les transports sur un ordinateur** :

| | Pour | Contre |
|---|---|---|
| L'app et la CLI ouvrent elles-mêmes chaque lien | « client multi-connexions » de J0 au pied de la lettre | clés lues par chaque processus ; SSH lancé par l'app ; la fédération (démon à démon) a besoin du lien dans le démon de toute façon |
| **Le démon local porte les transports ; l'app et la CLI ouvrent un tunnel par hôte où elles parlent le protocole ordinaire** (décision) | clés et processus `ssh` en un seul endroit ; l'app garde une session par démon (J0) ; la CLI, les agents et la fédération passent par le même chemin ; le démon vérifie qui ouvre un tunnel (§5.11) | un saut local de plus (socket local, quelques dizaines de µs) |

Décision : **tunnels par le démon local (`HostTunnelOpen`)** — pourquoi : un seul porteur de clés et de chemins, et la
garde du « genre humain » (§5.10) ne se vérifie que là.

**Comment joindre une machine en SSH** :

| | Pour | Contre |
|---|---|---|
| Crate SSH (`russh`, Apache-2.0) | tout en Rust | refaire config OpenSSH, `known_hosts`, agent, FIDO2, GSSAPI, `ProxyJump`, multiplexage : Orca garde le `ssh` du système pour ces cas |
| Démon distant qui écoute un port, joint par le lien | un seul transport | un port de plus ouvert sur l'hôte |
| **`ssh` du système et pont stdio `nyris bridge` sur l'hôte** (décision) | tout `~/.ssh/config` gratuitement ; aucun port sur l'hôte ; même place que `git`, `gh`, `curl` | sous Windows, OpenSSH n'a pas de multiplexage (une connexion par pont) |

Décision : **`ssh` du système, pont stdio, aucune écoute sur l'hôte** — pourquoi : l. 569 entière (config, clé d'hôte,
phrases de passe, MFA, Kerberos, FIDO2, rebonds, réutilisation) vient d'OpenSSH ; l'utilisateur qui peut s'y connecter
est déjà maître de ce compte.

**Le chemin en 4G sans backend hébergé** (aujourd'hui : relais d'Orca, qui exige un compte Orca) :

| | Pour | Contre |
|---|---|---|
| Relais hébergé par Nyris | marche sans rien installer | backend hébergé : non-objectif de l'architecture |
| Tailscale seul | gratuit, chiffré, traverse les NAT, déjà conseillé par Orca | une app de plus sur le téléphone ; un VPN actif |
| **Tailscale conseillé, `nyris-relay` auto-hébergé en option, les deux dans la même offre** (décision) | marche avec ou sans Tailscale ; le relais est un petit binaire sans état ; bascule automatique (§5.13) | le relais demande une machine joignable (un petit VPS) ; à l'utilisateur de l'héberger |

Décision : **Tailscale d'abord, relais auto-hébergeable ensuite, sans compte** — pourquoi : architecture §2 et §13 ;
c'est le seul moyen de garder le pilotage en 4G que le propriétaire a aujourd'hui. *Coût* : sans Tailscale ni relais,
le téléphone ne joint la machine que sur le même réseau.

**Notifications** (pas d'APNs sans compte Apple, architecture §12) :

| | Pour | Contre |
|---|---|---|
| ntfy partout (sujet secret) | une seule voie | sous Android le texte passe en clair par le serveur ntfy ; l'app ne gère pas la notification |
| **Android : UnifiedPush (ntfy comme distributeur), contenu chiffré pour l'appareil ; iOS : app ntfy sur un sujet secret, texte générique** (décision) | Android reçoit dans l'app Nyris et retire les notifications lues ; iOS marche sans compte Apple | deux voies ; sous iOS le texte reste générique par défaut |

**Technique des apps** :

| | Pour | Contre |
|---|---|---|
| React Native comme Orca | une base | Node.js et JavaScript, ce que Nyris fuit (architecture §1) ; Orca a dû écrire des modules natifs pour le chiffrement |
| Kotlin Multiplatform | une base pour la logique | Swift appelle du Kotlin ; la cryptographie resterait à trouver |
| **Kotlin + Compose, Swift + SwiftUI, cœur réseau commun en Rust (`nyris-link` par UniFFI)** (décision) | natif (décision de J0) ; le chemin de sécurité est écrit et testé une fois | trois langages ; deux interfaces à écrire |

**Partages par lien** (`skills share`, `artifacts`, liens invités de T3Code) : J8 les voulait « servis par Nyris sur le
LAN ou Tailscale ». Décision : **J11 n'ouvre aucune surface HTTP lisible par un navigateur ; ces partages vont en J14
avec le client web appairé, qui demande la même surface** — pourquoi : une page servie à un navigateur demande sa
propre politique (CSP en bac à sable, types forcés, liens à capacité, expiration) ; elle se conçoit et se relit une
fois, pour les trois usages ; sur un réseau privé, ces liens n'atteignent de toute façon que soi-même. Le partage de
skills **entre ses propres machines** (l. 429) reste en J11 par le lien (§5.22).

## 5. Conception

### 5.1 Vocabulaire

- **Hôte** : une machine dont le démon fait tourner des projets (architecture §5). Chaque démon a un `host_id` stable
  (`HelloAck.host_id`, J0). **Hôte local** : celui de la machine où l'on est.
- **Appareil** : un client authentifié auprès d'un hôte distant : un téléphone, ou une autre machine (son démon, qui
  porte les tunnels de son app et de sa CLI). Ligne de la table `devices` de J0.
- **Lien** : la connexion chiffrée entre un appareil et un hôte (Noise sur WebSocket, §5.3). **Chemin** : une façon de
  joindre l'hôte (adresse directe sur le réseau local, adresse Tailscale, relais). **Relais** : `nyris-relay`, qui
  recopie des octets entre deux WebSocket sortantes (§5.12).
- **Offre d'appairage** : ce que montre le code QR ou le lien `nyris://pair?c=…` : clé publique de l'hôte, chemins,
  secret à usage unique (§5.7).
- **Tunnel** : une session du protocole ordinaire (`Hello`, requêtes, flux) qu'un client ouvre vers un hôte distant à
  travers son démon local (§5.11).
- **Genre de client** : `desktop` (l'app GPUI), `cli`, `mobile`, `peer` (un démon qui agit pour la fédération, §5.22).
  **Genre humain** : `desktop` et `mobile`.
- **Geste humain** : ce que J8 et J10 réservent à un humain (§5.10).
- **Verrou** : sur le téléphone, la clé d'appareil ne s'utilise qu'après un déverrouillage récent de l'utilisateur
  (biométrie ou code, §5.25).

### 5.2 Identités et clés

- **Clé d'hôte.** Décision : **chaque démon tire au premier partage une clé statique X25519 et un secret de 32 octets,
  gardés dans `<NYRIS_HOME>/link/host.key` (0600, dossier 0700, règle 4 de l'architecture §5), jamais en base** —
  pourquoi : architecture §7 ; le jeton local de J0 vit déjà ainsi et donne déjà tout pouvoir à qui lit les fichiers de
  l'utilisateur. Le coffre du système viendra avec J14 (même report que J10 décision 19). Le secret sert à dériver, sans
  rien stocker par appareil, les clés et sujets de notification (§5.21) et le secret de route du relais (§5.12).
- **Clés d'appareil.** Décision : **ECDSA P-256 partout ; signatures et vérifications par `ring`** — pourquoi : le Secure
  Enclave et le Keystore (StrongBox) ne font que du P-256 ; une seule courbe, un seul code ; `ring` est déjà au lock.
  - **Téléphone** : deux clés non exportables. La **clé de lien** (preuve `auth`) s'utilise pendant 5 minutes après un
    déverrouillage de l'utilisateur (iOS : `SecAccessControl` `.privateKeyUsage` + `.userPresence` avec un `LAContext`
    à réutilisation de 300 s ; Android : `setUserAuthenticationParameters(300, BIOMETRIC_STRONG | DEVICE_CREDENTIAL)`,
    StrongBox s'il existe). La **clé humaine** (preuve `human`) exige une vérification à chaque usage (iOS : contexte
    neuf ; Android : délai 0, `BiometricPrompt` lié à l'objet cryptographique). Réglage « Verrou » (§5.25) : désactivé,
    la clé de lien est utilisable dès le premier déverrouillage du téléphone ; la clé humaine garde toujours sa
    vérification.
  - **Machine** (le démon d'un ordinateur appairé à un autre) : une clé P-256 logicielle dans
    `<NYRIS_HOME>/link/client.key` (0600). Le Secure Enclave du Mac et Windows Hello → J14 (§8).
- **Table `devices`** (J0) : `public_key` devient la clé de lien P-256 (SEC1 non compressée) ; colonnes ajoutées (§5.27) :
  `kind` (`mobile`, `machine`), `human_key`, `key_hw` (matériel déclaré par l'app, affiché, non attesté), `last_seen_at_ms`,
  `paired_via`, `app_control`, réglages de notification, filtres. Le commentaire « Ed25519 » de J0 est corrigé (§8).
- **Noms d'appareil** nettoyés (règle d'Orca `sanitizeDeviceLabel`) : caractères de contrôle, de format, bidi et
  séparateurs retirés, espaces réduits, 64 caractères au plus ; un nom vide devient « Appareil ». Un appareil ne peut
  pas se faire passer pour un autre dans une liste.
- **Copies d'une image de machine** (Orca) : deux VM clonées partageraient clé d'hôte et appareils. `NYRIS_INSTANCE_ID`
  dans l'environnement du démon : une valeur différente de celle enregistrée tire une nouvelle identité et retire les
  appareils de cette copie (la première valeur vue est seulement enregistrée) ; `nyris serve reset-identity` (question,
  ou `--yes` ; local seulement) fait de même à la demande, l'ancienne identité rangée dans
  `<NYRIS_HOME>/link/backups/` (5 dernières).

### 5.3 Le lien

- **Transport** : WebSocket binaire (`tokio-tungstenite`) sur TCP, chemin `/v1/link` (session) ou `/v1/pair/<offer_id>`
  (appairage). Décision : **pas de TLS sur un chemin direct ; TLS (`rustls`, clé épinglée) seulement vers un relais** —
  pourquoi : Noise authentifie et chiffre ; une seconde poignée de main TLS n'ajoute rien qu'un certificat auto-signé à
  gérer ; vers le relais, TLS cache au réseau l'identifiant de route.
- **Poignée de main** : `Noise_NK_25519_ChaChaPoly_SHA256`, prologue `nyris-link/v1`, initiateur = l'appareil, qui
  connaît la clé statique de l'hôte depuis l'offre. Message 1 sans charge utile ; message 2 sans charge utile. Puis
  l'appareil envoie le `Hello` ordinaire de J0 dont `auth` = `DeviceProof { device_id, signature }`, signature P-256 de
  `nyris-device-proof/v1\0auth\0<empreinte de la poignée de main>` (forme d'Orca `device-key-proof.ts`). Le démon
  vérifie : appareil connu, non révoqué, signature juste sur **cette** empreinte ; sinon `HelloRejected` et
  fermeture.
- **Jamais le jeton local sur le lien.** Décision : **un `Hello` portant `local_token` sur un lien est refusé
  (`REJECT_REASON_UNSUPPORTED_AUTH`) et compté comme échec** — pourquoi : un jeton local copié ailleurs ne doit ouvrir
  aucune porte réseau.
- **Trames** : chaque message WebSocket porte un message de transport Noise (65 535 octets au plus) ; les clairs mis bout
  à bout forment le flux ordinaire du protocole, trames préfixées par leur longueur, 16 Mio au plus (architecture §6 :
  « même enveloppe et même tramage »).
- **Durée** : une session vit 24 h au plus ; le client en rouvre une à la suite, comme une bascule de chemin (§5.13).
  Pas de changement de clé en cours de session.
- **Vie** : ping WebSocket toutes les 15 s, session morte sans réponse à 45 s (détection des sockets à moitié ouverts,
  architecture §13).
- **`HelloAck`** gagne `link { device_id, kind, scope, host_name, os }` ; le client sait ce qu'il a le droit de faire et
  masque le reste.

### 5.4 Rejeu

Décision : **cinq gardes, chacune nommée** — pourquoi : « replay protection » est une propriété de bout en bout, pas un
réglage d'un crate.
1. **Message 1 sans effet** : le démon ne fait rien de la charge du premier message (vide par construction) ; un
   message 1 rejoué reçoit une réponse avec une éphémère neuve, et l'attaquant n'a aucune clé pour continuer.
2. **Preuve liée à la session** : `DeviceProof` signe l'empreinte de **cette** poignée de main (qui contient
   l'éphémère du démon) ; une preuve capturée ne vaut pour aucune autre session.
3. **Transport** : les nonces de Noise sont des compteurs stricts (`snow` en mode à états) sur un flux ordonné ; un
   message dupliqué, perdu ou réordonné échoue au déchiffrement et ferme la session.
4. **Mutations** : aucune requête n'est renvoyée seule après une coupure (architecture §13). Les seules files du
   téléphone (envois de chat, marques d'attention) portent un identifiant client que le démon dédoublonne : `message_id`
   de `ChatSend` (J7), `client_op_id` des marques (reçus de 24 h, forme des reçus de J10 §5.3). Le reste remonte
   « résultat inconnu » à l'humain (§5.13).
5. **Preuves humaines et notifications** : un défi à usage unique de 60 s lié à l'empreinte de l'action (§5.10) ; un
   compteur strictement croissant dans chaque notification chiffrée (§5.21).

### 5.5 Écoute et exposition

- **Fermée par défaut.** Décision : **le démon n'ouvre aucune écoute réseau tant que « Partager cette machine »
  (Réglages > Appareils) ou `nyris serve` ne l'a pas demandé** — pourquoi : architecture §2 (pas de surface sans
  besoin) ; la plupart des machines ne servent qu'en local.
- **Adresses explicites, jamais de joker.** Le démon se lie à chaque adresse choisie, une par une : l'adresse Tailscale
  si elle existe (proposée en premier, §5.14), une adresse du réseau local seulement si l'utilisateur la coche (« Tout
  appareil de ce réseau Wi-Fi pourra tenter de se connecter »), la boucle locale pour un tunnel. Décision : **`0.0.0.0`
  et `::` sont refusés (`bind_wildcard_refused`), sauf `nyris serve --bind-any`, qui l'écrit au démarrage et dans
  Réglages** — pourquoi : règle du propriétaire ; Orca lie `0.0.0.0` pour `--mobile-pairing`, Nyris diverge ici. Une
  adresse qui disparaît (Tailscale coupé, DHCP) est relâchée ; le démon relit les interfaces toutes les 30 s et se relie.
- **Pairs admis** (règle d'Orca) : boucle locale, RFC 1918, lien local, CGNAT `100.64.0.0/10` (Tailscale), ULA
  `fc00::/7` et `fd7a:115c:a1e0::/48`, et une adresse du même préfixe qu'une interface de la machine **si ce préfixe est
  privé** (sur un VPS à adresse publique, les voisins du centre de données ne sont pas admis). Une adresse
  publique est refusée à l'acceptation (avant toute poignée de main), sauf `--allow-public` (écrit au démarrage) ; le
  premier refus de chaque heure est journalisé. Ne jamais rediriger ce port vers Internet : la documentation le dit.
- **Port** : 6870 par défaut, réglable (`link.port`). 6768 reste à Orca, qui tourne encore sur la machine (cohabitation,
  architecture §5).
- **Pare-feu** : sous Windows, la première écoute déclenche l'invite du pare-feu ; Réglages > Appareils rappelle de
  n'autoriser Nyris que sur les profils « Privé » (règle d'Orca) ; rien n'est modifié par Nyris.

### 5.6 Limites

Décision : **limites fixes dans le démon, par des seaux à jetons de quelques lignes, aucun crate** — pourquoi : chaque
connexion avant authentification coûte un échange Diffie-Hellman.

| Mesure | Limite |
|---|---|
| Message WebSocket avant authentification | 1 Kio (les deux messages de poignée de main et le `Hello` tiennent) |
| Délai pour finir poignée de main et `Hello` | 10 s, puis fermeture |
| Poignées de main par adresse source | 10 par minute (rafale 5) ; au-delà, fermeture sans réponse |
| Poignées de main en tout | 120 par minute ; 32 sockets non authentifiées à la fois |
| Échecs d'appairage | 5 sur une offre : l'offre est brûlée ; 20 par heure en tout : appairage suspendu 1 h et alerte dans l'app |
| Sessions | 8 par appareil, 64 sessions distantes en tout |
| Requêtes par appareil | 100 par seconde soutenues, rafale 400 ; au-delà `rate_limited` (la session reste) |
| Transferts de fichiers par appareil | 20 Mio/s, 2 Gio par opération (§5.20) |
| Défis humains | 10 par minute et par appareil |

Les terminaux gardent la contre-pression de J0 (§6) : la lecture du PTY se met en pause, rien ne se perd.

### 5.7 Appairage (l. 447, 585, 586, 621, 683)

- **Créer une offre** : Réglages > Appareils > « Appairer un appareil » (choix : téléphone ou ordinateur ; lecture seule
  ou contrôle ; chemins proposés), `nyris pair [--mobile] [--address …] [--relay] [--read-only]`, ou `nyris serve` au
  démarrage. Décision : **une offre ne se crée que sur l'hôte lui-même, par un humain (l'app locale, ou `nyris pair`
  quand le test de J8 §5.2 dit qu'un humain répond ; sinon sortie 3)** — pourquoi : règle d'Orca (« paired clients and
  phones cannot create pairings ») ; un agent ne doit pas pouvoir ajouter un appareil.
- **Contenu** (protobuf `PairOffer`, en base64url dans `nyris://pair?c=…` ; paramètre de requête et non fragment, que
  les intents de caméra Android perdent, architecture §13) : version, `host_id`, clé statique de l'hôte, `offer_id`
  (128 bits, public), secret `psk` (256 bits), chemins (adresses directes, relais avec URL, empreinte de clé et
  identifiant de route), nom de machine, OS, genre et portée offerts, échéance. Moins de 400 octets : un QR lisible
  sur un écran de téléphone.
- **Durée** : 5 minutes (architecture §13), vérifiée à l'horloge du démon. Usage unique. Décision : **le `psk` ne vit
  qu'en mémoire du démon ; une offre meurt avec lui, avec la fermeture de `nyris pair` (Ctrl-C) ou de la fenêtre** —
  pourquoi : rien à protéger sur le disque. Le QR imprimé par `nyris pair` reste dans le journal du terminal (J2) : la
  courte durée et l'usage unique le rendent inerte.
- **Poignée de main** : `Noise_NKpsk0_25519_ChaChaPoly_SHA256` sur `/v1/pair/<offer_id>` ; un `psk` faux échoue au
  premier message et compte un échec (§5.6). Puis `PairRequest { kind, name, public_key, human_key?, key_hw, proof }`,
  `proof` signée `nyris-device-proof/v1\0register\0<empreinte>` par la clé de lien (et par la clé humaine pour
  `human_key`).
- **Confirmation.** Décision : **l'appairage n'aboutit qu'après un « Accepter » sur l'hôte : l'app (ou le terminal de
  `nyris pair`) montre « Appairer « iPhone de … » (téléphone, contrôle) ? Code 482 913 », le même code à 6 chiffres
  s'affiche sur l'appareil ; refus ou 2 minutes sans réponse → `pairing_refused`** — pourquoi : un QR qui a fuité (photo,
  journal, capture) ne suffit pas ; le code, tiré de l'empreinte de la poignée de main (HKDF, `nyris-pair-sas/v1`),
  prouve que les deux écrans parlent du même échange. Un téléphone déjà appairé peut aussi accepter, par une preuve
  humaine (§5.10) : c'est « approuver un nouvel appareil depuis le téléphone » de T3Code (l. 683), sans qu'il puisse
  créer l'offre.
- **Qui accepte** : l'hôte, ou un appareil appairé en `control` de genre humain (téléphone par preuve humaine, app
  d'un autre ordinateur par son tunnel).
- **Fin** : le démon enregistre l'appareil, rend `PairAccepted { device_id, host_name, routes }`, publie
  `DevicesChanged`, et affiche une notification « Nouvel appareil appairé : … — Révoquer ».
- **Genres d'offre** (Orca `mobile` / `runtime`) : une offre « téléphone » refuse un ordinateur et inversement
  (`pairing_kind_mismatch`), pour qu'un lien d'ordinateur collé dans le téléphone échoue clairement.
- **`--pairing-code <code>`** (l. 495) et `nyris auth login <code>` (l. 448) : la CLI d'un ordinateur appaire son démon
  local à l'hôte de l'offre (genre `machine`), avec la même confirmation, puis lance la commande. `auth logout <hôte>`
  oublie l'hôte localement et demande la révocation à l'hôte s'il est joignable ; `auth status` liste les hôtes
  appairés et l'état de chaque lien. Pas de compte : `auth` ne parle que d'appairage (J8 §8).

### 5.8 Appareils et révocation (l. 447, 625)

- **Liste** (Réglages > Appareils, `nyris pair devices`) : nom, genre, portée, clé matérielle déclarée, chemin du
  dernier lien, dernière connexion, sessions ouvertes ; jamais de clé ni de secret affichés.
- **Révoquer** (`nyris pair revoke <id>`, bouton) : `revoked_at_ms` posé, sessions de l'appareil fermées (≤ 1 s),
  tunnels ouverts pour lui fermés, défis annulés, sa route sur le relais retirée (les routes sont par appareil, §5.12 :
  les autres appareils ne sont pas touchés). Décision : **une ligne révoquée reste en base (pierre tombale) ; un appareil révoqué
  qui revient est refusé (`device_revoked`) et doit être réappairé** — pourquoi : la liste dit ce qui s'est passé.
- **Qui révoque** : l'hôte (app locale, `nyris pair revoke` si un humain répond), ou un appareil appairé en `control`
  de genre humain : un téléphone par une preuve humaine, l'app d'un autre ordinateur par son tunnel (§5.10) — pourquoi : un portable volé se coupe depuis le téléphone quand on est loin
  de l'hôte. Un appareil ne peut ni se donner plus de portée, ni changer celle d'un autre.
- **Expiration** : un appareil sans connexion depuis 180 jours est révoqué au démarrage du démon, avec une ligne au
  journal.
- **Journal d'accès** (`link_audit`) : appareil, famille de requête, cible (espace, terminal), résultat, instant ; pour
  chaque mutation et chaque refus venus du lien, pas pour les lectures. 30 jours, 50 000 lignes. Vue Réglages >
  Appareils > Journal, `nyris pair log`.

### 5.9 Ce qu'un appareil distant peut faire

- **Portées** (énumération de J0) : `read` (observer), `control` (tout ce qu'on fait dans l'app), `admin` (réservé au
  local). Décision : **un appareil distant n'a jamais `admin` ; `admin` n'existe que pour le jeton local** — pourquoi :
  l'exposition réseau, la création d'offres, l'arrêt du démon et l'identité se règlent sur la machine.
- **Table méthode → portée** (architecture §6 : « chaque méthode déclare la portée qu'elle exige, vérifiée côté
  démon ») : J11a l'écrit pour toutes les requêtes de J0 à J10 par un `match` exhaustif (une requête nouvelle sans portée
  ne compile pas), par familles :

  | Portée | Familles |
  |---|---|
  | `read` | lectures d'état et listes (projets, espaces, onglets, agents, chats, activité, tâches, git, diff, fichiers), recherche, attache de terminal **en observateur** (J2 : jamais pilote, peut perdre des octets avec `DataGap`), attache de chat en lecture, pression |
  | `control` | saisie dans un terminal, création et fermeture d'onglets et de terminaux, lancement et arrêt d'agents à la permission par défaut, envois de chat, réponses aux cartes de permission (« Oui », « Non »), courrier et portes de J10, réponses aux propositions de J10 (`ApprovalAnswer`), écriture de fichiers dans l'espace, git (indexer, committer, pousser, PR), création et suppression d'espaces (destructives confirmées dans l'interface), comptes d'agents, commandes rapides, marques d'attention |
  | local seulement | `Shutdown`, réglages du lien et de l'exposition, création d'offres, identité, service, installation de démons sur d'autres hôtes depuis cette machine, réglages de sécurité de J8 (intégrations, catalogues), `files.write_outside` (J9 §5.2, déjà refusé à distance), toute capacité déclarée « locale » |

- **Gestes humains** (§5.10) : permis à un appareil `control` de genre humain, avec ses conditions.
- **Ce qu'un téléphone appairé ne peut pas faire** : créer une offre ; changer l'exposition (adresses, `--allow-public`,
  relais) ; arrêter le démon, réinitialiser l'identité, installer ou désinstaller un service ; se donner ou donner une
  portée ; écrire hors de l'espace à travers un lien (J9) ; piloter l'interface du bureau sans accord (§5.19) ; lire une
  clé, un jeton local ou le secret d'hôte (aucune requête ne les sert) ; un geste humain sans preuve humaine fraîche.
- **Ce qu'il peut faire** : tout le reste de `control`, et, avec une preuve humaine, les gestes humains, révoquer un
  autre appareil, accepter un nouvel appareil.
- **Ce que `control` veut dire, honnêtement.** Taper dans un terminal, c'est lancer n'importe quelle commande sous le
  compte de l'utilisateur : un appareil `control` a donc le pouvoir de l'utilisateur sur cet hôte (Orca : « Pairing is
  not … a sandbox »). La sécurité repose sur la clé d'appareil (non exportable, verrou), la révocation, l'exposition
  fermée et le journal ; les gestes humains gardent leur sens de **consentement** : ils écartent un agent qui suit
  les règles (CLI, pair), pas un programme qui lit les fichiers de l'utilisateur. Côté téléphone, la clé humaine est
  matérielle et exige une biométrie : c'est une vraie barrière. Côté ordinateur, le genre `desktop` d'un tunnel est
  une **garde d'interface, pas une frontière** (mot de J9 §5.2) : un programme local peut lire `link/client.key` (0600,
  à l'utilisateur) et ouvrir un lien lui-même, ou lancer `nyris bridge --kind desktop` par `ssh`. J14 ferme ce trou
  (clé de machine dans le Secure Enclave ou Windows Hello, délégations signées par elle). Un appareil `read` est, lui, une vraie frontière : aucune
  saisie, aucune mutation.

### 5.10 Gestes humains à distance (règles de J8 et J10)

Le test de J8 §5.2 (« un humain répond » : terminal, `CLAUDECODE`, état de J6) ne se vérifie pas à travers un réseau.
Décision : **sur un lien ou un tunnel, un geste humain n'est accordé qu'à un client de genre humain, et seulement :
(a) `mobile` : avec une preuve humaine fraîche ; (b) `desktop` : quand le tunnel vient de l'exécutable de l'app (§5.11).
Jamais à `cli` ni à `peer` : sortie 3, `human_required`, « Confirmez dans l'app ou sur le téléphone » ; `--yes` et
`--approve` n'y changent rien** — pourquoi : c'est la règle de J8 (décision 5 bis) et de J10 (§5.7, §5.9) portée au
réseau : un agent d'une autre machine (CLI distante, travailleur fédéré) est un agent.

- **Gestes humains** : accès complet (lancer, adopter, passer en `bypassPermissions`, J8 §5.2, J10 §5.7) ; réponse qui
  élargit une permission au-delà de la demande (« Oui, et ne plus demander », J7) ; confiance des scripts de setup
  (J3c `hook_trust`) et des chats (J7 `ChatTrust`) ; connexion, modification et retrait d'une source Linear ou Jira
  (J10 §5.15) ; approbation d'un plan de skill ou de plugin quand l'app la demande (J8 `--approve`) ; accepter un
  nouvel appareil, révoquer un appareil (§5.7, §5.8) ; accorder le pilotage de l'interface (§5.19) ; mettre à jour,
  arrêter ou oublier un démon géré (§5.20).
- **Preuve humaine du téléphone.** Le téléphone demande `HumanChallenge { action }` ; le démon rend un défi de 32 octets
  (usage unique, 60 s, lié à l'appareil et à la session) et le texte de l'action qu'il exécutera, qu'il calcule lui-même
  (« Lancer Claude en accès complet dans api-fix, sur mac-mini ») ; l'app montre ce texte, l'utilisateur valide par
  biométrie ou code (clé humaine, §5.2) ; la requête part avec `HumanProof { challenge, signature }`, signature de
  `nyris-device-proof/v1\0human\0<host_id>\0<challenge>\0<empreinte canonique de la requête>`. Le démon vérifie le défi,
  la clé humaine de l'appareil et l'empreinte de **la requête reçue** : une preuve ne vaut que pour cette action.
- **Réponses ordinaires** (« Oui » une fois, « Non », courrier, portes `--human` de J10, `ApprovalAnswer`) : `control`
  de genre humain, sans preuve — pourquoi : c'est l'équivalent de taper la réponse dans le terminal de l'agent, ce que
  `control` permet déjà ; exiger une biométrie à chaque « Oui » rendrait le téléphone inutilisable pour ce qu'en fait
  le propriétaire.
- **Récapitulatif** (règles de J8 et J10 appliquées au réseau) :

  | Demande venue du réseau | `mobile` | `desktop` distant | `cli` distante, `peer` |
  |---|---|---|---|
  | accès complet, élargir une permission | preuve humaine | tunnel de l'app | sortie 3 |
  | confiance d'un dépôt, source de tickets, plan de skill ou plugin | preuve humaine | tunnel de l'app | sortie 3 (le plan `--approve` de J8 reste possible pour `cli`, comme en local) |
  | « Oui » une fois, « Non », `ApprovalAnswer`, porte `--human` | oui | oui | sortie 3 pour `ApprovalAnswer` et `--human` ; « Non » permis (refuser est sûr, J10) |
  | destructive (supprimer un espace, fermer un onglet…) | confirmée dans l'interface | confirmée | `--yes` exigé (J8) |
  | créer une offre, exposition, arrêt, identité | non | non | non |
  | révoquer, accepter un appareil | preuve humaine | tunnel de l'app | non |

### 5.11 Tunnels du démon local et délégation

- **`HostTunnelOpen { host_id, client_kind }`** sur le socket local : le démon local ouvre (ou réutilise) le transport
  vers l'hôte (lien direct, relais ou pont SSH, §5.13 et §5.20) et rend un flux d'octets dans lequel le client parle le
  protocole ordinaire (`Hello`, requêtes, flux de terminaux) avec le démon distant. L'app garde ainsi une session par
  démon (J0) ; la CLI ouvre un tunnel par commande `--host`.
- **Genre humain prouvé localement.** Décision : **un tunnel ne porte le genre `desktop` que si le processus pair du
  socket local est l'exécutable de l'app (chemin résolu par l'identifiant de processus du pair : `LOCAL_PEERPID` sous
  macOS, `SO_PEERCRED` sous Linux, `GetNamedPipeClientProcessId` sous Windows, comparé au binaire `nyris-app` voisin du
  démon ou au paquet `Nyris.app`) ; sinon le tunnel est de genre `cli`** — pourquoi : sans cela, un agent du portable
  ouvrirait un tunnel « app » par le chemin normal et accorderait l'accès complet sur le Mac mini ; c'est la garde de J8
  portée au réseau. Garde d'interface, pas frontière (§5.9) : un programme qui contourne le démon local en lisant la
  clé de machine n'est pas arrêté avant J14. En
  local, la règle de J9 §5.2 (« garde d'interface ») ne change pas.
- **Délégation.** Le démon local signe ses tunnels de son identité de machine et déclare au démon distant, dans le
  `Hello` du tunnel, `Delegation { client_kind, scope, origin_label, human_key? }` : le genre (vérifié ci-dessus),
  une portée qui ne peut que baisser, le nom de l'appareil d'origine, et la clé humaine d'un téléphone qui passe à
  travers lui. Le démon distant prend la plus petite des portées et vérifie lui-même les preuves humaines.
- **Téléphone → bureau → hôte SSH** : le téléphone ouvre un tunnel par le démon de son hôte vers une machine que cet
  hôte joint (Orca : « connected remote runtimes made available through it ») ; l'hôte SSH voit `mobile`, la portée du
  téléphone et sa clé humaine. Pas de rebond au-delà d'un intermédiaire (`tunnel_depth`).
- **Fermeture** : révoquer un appareil ferme ses tunnels ; un hôte qui ferme un tunnel ne ferme pas les autres.

### 5.12 Relais auto-hébergeable `nyris-relay` (l. 607, 622, 626, 691–693, 696)

- **Rôle** : un binaire Rust (`crates/nyris-relay`, tokio, `tokio-tungstenite`, `rustls`, `rcgen`) qui recopie des
  octets entre un appareil et un hôte qui ne peuvent pas se joindre directement (4G sans Tailscale). Il remplace le
  relais d'Orca (directeur, cellules, edge Cloudflare, ingress, courtier de baux) par **une seule instance sans état** :
  ni base, ni compte, ni journal de contenu.
- **Routes, une par appareil.** Pour chaque appareil (et chaque offre en cours), l'hôte dérive un secret de route
  (HKDF du secret d'hôte, `nyris-route/v1`, identifiant d'appareil ou d'offre) ; `route_id` = SHA-256 de ce secret,
  tronqué à 128 bits, est donné à l'appareil (offre, puis `PairAccepted`). L'hôte tient une WebSocket de contrôle
  `wss://<relais>/v1/host` sur laquelle il déclare ses routes en donnant leurs secrets (`RouteAdd`, `RouteRemove`) ; le
  relais ne garde que l'empreinte et refuse une route déjà tenue par une autre socket. Un appareil ouvre
  `wss://<relais>/v1/client?route=<route_id>` ; le relais prévient l'hôte (`Incoming { session }`), qui ouvre
  `…/v1/accept?session=…`, et le relais soude les deux sockets. Décision : **seul qui connaît le secret d'une route peut
  la servir ; un appareil n'en connaît que l'empreinte ; révoquer retire la route de cet appareil seulement** —
  pourquoi : un appareil révoqué ou un curieux ne peut pas se faire passer pour l'hôte ; au pire il frappe à la porte,
  et Noise le refuse ; faire tourner une route commune couperait les téléphones qui ne joignent l'hôte que par le
  relais, sans moyen de leur donner la nouvelle.
- **TLS.** Le relais tire au premier lancement une clé et un certificat auto-signé (`rcgen`) et imprime l'empreinte
  SHA-256 de sa clé publique (SPKI) ; l'hôte et les appareils la reçoivent dans l'offre et n'acceptent que cette clé
  (vérificateur `rustls` à épinglage seul). Décision : **épinglage obligatoire, aucune autorité de certification** —
  pourquoi : architecture §8 (« `rustls` avec clés épinglées à l'appairage ») ; aucune dépendance aux racines du
  système. *Plafond* : un relais derrière un mandataire TLS doit le laisser passer en TCP brut.
- **Écoute** : `nyris-relay --bind <adresse> [--port 443] [--data <dossier>]`. Décision : **`--bind` n'a pas de valeur
  par défaut** — pourquoi : un relais est fait pour Internet, mais personne ne doit l'exposer sans l'avoir écrit.
- **Limites** : 20 connexions par minute et par adresse source, 16 sessions par route, 10 Mio/s par session, messages de
  64 Kio, 10 s pour que l'hôte accepte, 120 s d'inactivité (pings), 1 000 sessions en tout par défaut. Journal :
  connexions et refus avec l'empreinte tronquée de la route, jamais les octets.
- **Ce que voit le relais** : adresses IP, tailles et instants des messages, identifiant de route. Jamais un clair :
  Noise est de bout en bout (§5.3). Documenté dans `docs/relay.md` (héberger son relais, service systemd, pare-feu).
- **Contrat** : `proto/nyris/v1/relay.proto` (`HostHello`, `RouteAdd`, `RouteRemove`, `Incoming`, `Accept`, `Refused`) ; le flux soudé ne porte
  que des messages WebSocket binaires opaques.
- **Côté hôte** : réglage Réglages > Appareils > Relais (URL, empreinte, bouton « Tester »), `nyris serve --relay
  <url> --relay-pin <empreinte>` ; le démon tient la socket de contrôle, se reconnecte avec un délai croissant (1 s à
  60 s) et n'ouvre de session que pour une route à lui.

### 5.13 Chemins et bascule (l. 604, 624)

- **Candidats** : chaque hôte connu porte ses chemins (adresses directes : Tailscale, nom MagicDNS, réseau local ;
  relais). Le client les essaie à la façon « happy eyeballs » : les directs d'abord, décalés de 250 ms ; le relais à
  1,5 s si aucun direct n'a répondu, ou tout de suite si le dernier lien réussi était relayé (mémoire du chemin).
- **Retour au direct** (architecture §13) : sur un lien relayé, une sonde directe toutes les 60 s ; bascule après 3
  sondes de suite plus rapides que le relais et au moins 30 s sur le relais.
- **Bascule** : une nouvelle session s'ouvre sur le nouveau chemin, les flux se rattachent (terminaux depuis leur
  numéro de séquence, chats depuis `after_seq`, J2 et J7), puis l'ancienne se ferme. Décision : **une requête en vol sur
  l'ancien chemin n'est jamais renvoyée ; son résultat est « inconnu », montré tel quel, sauf les envois dédoublonnés
  (§5.4)** — pourquoi : architecture §13.
- **Reconnexion** : aucun budget de tentatives qui abandonne ; reprise au retour au premier plan (téléphone) ou au
  réveil de la machine ; délais de 0,5 s à 30 s.
- **Modifier l'adresse sans réappairer** : nom et chemins d'un hôte se changent sur l'appareil (« Modifier »), la clé
  épinglée ne change pas ; un chemin faux échoue à la poignée de main, jamais en silence.
- **Diagnostic** (l. 682) : chaque tentative porte un identifiant de trace court, montré dans « Journal de connexion »
  (chemin, étape, durée, erreur) sur l'app et le téléphone, et dans `nyris auth status --verbose`.

### 5.14 Serveur `nyris serve`, service, Tailscale (l. 446, 573, 587, 588, 614)

- **`nyris serve [--bind <ip>]… [--port] [--allow-public] [--bind-any] [--relay <url> --relay-pin <pin>]
  [--pairing-address <adresse>] [--supervise] [--no-pairing]`** : allume le partage du démon (le lance s'il ne tourne
  pas), imprime l'adresse et une offre (QR en demi-blocs Unicode, lien), puis reste au premier plan jusqu'à Ctrl-C
  (l'écoute reste allumée si le service la porte). Sur une machine sans app (serveur Linux), c'est le démon de J0 qui
  sert, sans fenêtre.
- **Service** : `nyris serve service install|status|uninstall` réutilise le service utilisateur de J0 (agent launchd,
  unité systemd `--user`) avec le partage allumé ; sous Linux, `install` dit si le *lingering* est actif (`loginctl
  enable-linger`), sans quoi le service s'arrête à la déconnexion. Windows : tâche planifiée de J0 ; `service` → J14
  comme chez Orca. Le service n'imprime jamais d'offre dans ses journaux : `nyris pair` en crée une.
- **Supervision** (`--supervise`, Orca) : relance avec délais croissants ; 6 échecs en 15 minutes → arrêt, jusqu'à un
  `nyris serve --supervise --force` sur la machine.
- **Tailscale** (l. 588) : les adresses des interfaces dans `100.64.0.0/10` et `fd7a:115c:a1e0::/48` sont proposées en
  premier ; si la commande `tailscale` existe, `tailscale status --json` (socket local de `tailscaled`, sans réseau)
  donne le nom MagicDNS, ajouté aux chemins. Diagnostic dans Réglages > Appareils : « Tailscale non détecté », « adresse
  Tailscale présente mais l'interface est arrêtée », rappel des ACL.
- **Versions** (l. 614) : un hôte trop ancien (capacité absente, version de protocole refusée) s'affiche « Démon trop
  ancien sur <machine> » avec l'action possible : mettre à jour un démon géré (§5.20) ou un serveur `--supervise`
  installé depuis une archive ; une app de bureau distante se met à jour elle-même → J14. Les fils continuent après un
  redémarrage du démon distant (reprise de J2 et J6, rien de neuf).

### 5.15 Plusieurs machines dans l'app (l. 568, 594–597, 603, 605 ; J3, J4, J5 l. 242, J6 l. 356)

- **Registre des hôtes** dans le démon local (`remote_hosts`, §5.27) : hôtes appairés, SSH, environnements ; nom,
  couleur d'accent, chemins, état, « reconnecter au lancement ». L'app le lit (`RemoteHostList`) et ouvre un tunnel par
  hôte connecté.
- **Barre de gauche** (T3Code « plusieurs machines dans une fenêtre », l. 603) : une section par machine, en tête la
  machine locale ; pastille de couleur d'accent (huit teintes calculées par `NyrisTokens`, une par machine, choisie à
  l'ajout) ; état « connectée », « connexion… », « hors ligne — Reconnecter », « trop ancienne ». Décision : **une
  machine hors ligne montre ses projets depuis son dernier instantané, grisés, sans bloquer l'app** — pourquoi : Orca
  (`host-repo-catalog-snapshot`, l. 595) ; anti-objectif « une app qui gèle ». L'instantané (projets, espaces, titres
  d'onglets, dispositions de J4, l. 594) est gardé par le démon local, 1 Mio au plus par hôte.
- **« Exécuter sur »** (l. 568, J3 §8) : le dialogue de nouvel espace et « Nouveau projet… » gagnent un sélecteur
  d'hôte (machine locale par défaut, réglage « Nouveaux espaces sur ») ; il ne propose que les hôtes où le projet a un
  emplacement, plus « Mettre en place sur… » (§5.18).
- **Routage** (l. 597) : toute vue connaît l'hôte de son espace ; une requête part par la session de cet hôte. Hôte
  hors ligne → `host_offline`, le bouton « Reconnecter » ; l'app ne mélange jamais deux hôtes dans une requête.
- **Palette et barre d'état** (J4 §8) : la palette ⌘J cherche dans les projets de toutes les machines connectées, avec
  le nom de la machine en suffixe ; filtre `@machine:` ; élément « Machines » de la barre d'état (« 3 machines · 1 hors
  ligne », clic : liste et reconnexion).
- **Nom de machine** (l. 596) : réglage `machine.name` (défaut : nom d'hôte du système), montré aux téléphones et aux
  autres machines ; le changer met à jour les appareils à leur prochaine connexion.
- **Pression** (l. 356, l. 677) : chaque démon mesure charge moyenne rapportée au nombre de cœurs, mémoire et swap
  (sonde de J4d), toutes les 5 s tant qu'un client s'y abonne (`HostPressure`) ; pastille dans la section de la machine
  et sur le téléphone : « chargée » au-delà de 1,5 de charge par cœur ou 90 % de mémoire.
- **Répartition** (l. 605) : « Exécuter sur : automatique » (et `--on auto`) choisit, parmi les hôtes connectés où le
  projet a un emplacement, celui de plus faible pression ; à égalité, la machine locale.
- **PR et vues** (l. 242) : la page des PR de J5d regroupe les PR des projets de toutes les machines (même dépôt sur deux
  machines = une seule ligne, avec ses espaces) ; les vues enregistrées sont propres à chaque appareil (réglage de l'app,
  et du téléphone pour le sien).
- **Fenêtres par projet** (l. 580) : « Ouvrir dans une nouvelle fenêtre » sur un projet ou une machine (fenêtres de
  J4c) ; un espace créé ailleurs pour ce projet s'ouvre dans sa fenêtre (« créé dans une autre fenêtre », Orca).
- **Liens d'invite** (l. 609) : `nyris://prompt?…` (invite, dépôt, agent, modèle, PR) ouvre le composer prérempli dans
  l'app, **jamais envoyé seul** ; schéma déclaré dans le paquet `Nyris.app` de J6c sous macOS ; Linux et Windows → J14
  (installateurs).

### 5.16 Taille du terminal et écho prédictif (l. 577, 623)

- **Pilote distant** (J2 §4 : le pilote est le dernier client qui a tapé ou pris le focus) : un téléphone qui tape ou
  ouvre un terminal en devient pilote ; le PTY prend sa taille. Décision : **sur le bureau, le terminal montre la grille
  du téléphone avec une puce « Taille tenue par iPhone de … — Reprendre » ; quand le téléphone se détache ou passe en
  arrière-plan, la taille du dernier pilote de bureau revient après 3 s ; « Tout reprendre » rend tous les terminaux
  tenus** — pourquoi : forme d'Orca (« remote viewport held », « Take back all ») ; un agent qui écrit pour 50 colonnes
  n'abîme pas le bureau plus que nécessaire. Réglage du téléphone « Adapter le terminal au téléphone » (oui par défaut) ;
  non : le téléphone affiche la grille rognée avec zoom. Un appareil `read` n'est jamais pilote.
- **Écho prédictif** (l. 577, comme mosh) : dans l'app pour un terminal distant et sur le téléphone, réglage
  « Désactivé / Automatique / Toujours » (automatique : aller-retour mesuré au-delà de 30 ms) ; un caractère imprimable
  tapé s'affiche tout de suite, souligné et atténué, à la place du curseur ; l'image suivante du démon le confirme ou
  l'efface. Jamais en écran alternatif, ni en mode mot de passe (écho coupé), ni après une touche de contrôle tant que
  l'image n'est pas revenue.

### 5.17 Commandes rapides dans le démon (l. 111, 563, 640)

Décision : **la liste globale des commandes rapides passe de `settings.json` de l'app (J2c1) au démon
(`quick_commands`) ; à la première connexion avec la capacité `hosts.v1`, l'app l'importe une fois dans le démon local
et marque la clé `terminal.quickCommands` « importée » ; les commandes par projet (J3c) restent dans le projet** —
pourquoi : architecture §4 (le démon possède l'état) ; une synchronisation à deux sens entre un fichier de l'app et un
téléphone est la seule autre voie, et elle fusionnerait des conflits. Chaque machine a sa liste ; le menu montre celle de
l'hôte du terminal courant. Modifier depuis le téléphone ou le bureau écrit dans le démon (`QuickCommandSet`,
`QuickCommandsChanged`) ; plafond de 200 commandes par machine (Orca : l'hôte tient le plafond).

### 5.18 Emplacements par hôte (l. 134, 136, 473 ; J3 §8)

- **Mettre en place un projet sur un autre hôte** : « Mettre en place sur… » (dialogue, `nyris project setup
  --host <h> (--existing <chemin> | --clone [<url>] | --create)`) crée une ligne d'emplacement de J3a (`host_id`,
  `setup_method`, `setup_state`) : dossier existant sur l'hôte, clonage de l'URL du dépôt d'origine, ou dépôt neuf.
  Le clonage se fait sur l'hôte, avec les identifiants de l'hôte (règle d'Orca : rien ne passe du portable).
- **`scripts.initialize`** d'`orca.yaml` (Orca : « au premier checkout ») se lance après un clonage sur un hôte, sous la
  confiance de J3c (`hook_trust`, geste humain) ; `scripts.refresh` va avec les environnements (§5.24).
- **CLI** (l. 473) : `nyris project setups [<projet>]`, `setup-update`, `setup-delete` (destructive de J8 : retire
  l'emplacement, pas les fichiers, sauf `--delete-files` confirmé).
- **« Oublier »** (J3 §8) un espace d'un hôte qu'on ne peut plus joindre : le retire du registre local et de
  l'instantané, sans toucher l'hôte ; « Supprimer » reste celui de J3 quand l'hôte répond.

### 5.19 Pilotage de l'interface par un autre hôte ou appareil (l. 578, 589)

- **Relais d'interface** : J8a relaie des commandes vers l'app (`AppCommand` : ouvrir un onglet, montrer un espace,
  donner le focus). Décision : **un `AppCommand` venu d'un autre hôte (un agent d'un hôte SSH, un travailleur fédéré) ou
  d'un appareil distant n'est exécuté par l'app que si ce pilotage a été accordé à cet hôte ou cet appareil ; accordé,
  une bannière « <machine> pilote cette fenêtre — Arrêter » reste visible** — pourquoi : Orca le coupe par défaut
  (« Allow this host's orca CLI to control Orca », `--grant-desktop-control`) ; un agent ailleurs ne doit pas déplacer
  le focus de l'utilisateur ici. L'accord est un geste humain local (Réglages > Machines ou > Appareils) ; « Tout
  reprendre » retire tous les accords en cours.
- **Ce qui reste permis sans accord** : le courrier d'orchestration qui revient vers un coordinateur d'ici (§5.22) et les
  notifications. Un hôte n'atteint jamais un troisième hôte par la machine locale (pas de rebond).
- La part « onglets de navigateur pilotés par un hôte SSH » → J12.

### 5.20 Hôtes SSH (l. 569–576 ; J5 l. 156, J6 l. 256, J9 l. 518, 522)

- **Appel `ssh` gardé** (une seule fonction du démon, comme l'appel `git` de J8 §5.7 et `curl` de J10 §5.15) : `ssh`
  cherché d'abord à son chemin système (`/usr/bin/ssh`, `%SystemRoot%\System32\OpenSSH\ssh.exe`), puis dans le `PATH`
  de l'environnement de connexion de J2 ; arguments en tableau, jamais par un shell local ; options d'Orca :
  `-o BatchMode=yes` hors des connexions interactives, `ControlMaster=auto`, `ControlPath` dans
  `<NYRIS_HOME>/ssh/` (0700, noms courts hachés), `ControlPersist=300`, `ServerAliveInterval=15`,
  `ServerAliveCountMax=3`. Le `~/.ssh/config` de l'utilisateur s'applique tel quel (rebonds `ProxyJump`,
  `ProxyCommand`, clés, agent, GSSAPI, clés FIDO2 `-sk`) : Nyris ne le réécrit jamais.
- **Cibles** (l. 569, 571) : Réglages > Machines > SSH et `nyris host add <alias|user@host[:port]>`. Import depuis
  `~/.ssh/config` : Décision : **les alias viennent des lignes `Host` (sans motif `*`, `?`, `!`), leur destination de
  `ssh -G <alias>` ; Nyris ne lit jamais les clés ni `known_hosts` lui-même** — pourquoi : règle d'Orca ; OpenSSH résout
  `Include`, `Match` et ses défauts mieux que tout analyseur. Un alias qui mène au même endroit qu'une cible existante
  est marqué « Déjà dans Nyris ». Gestion en lot : tester, retirer, « Restaurer les hôtes retirés » (un alias retiré
  n'est pas réimporté).
- **Clé d'hôte.** Décision : **`StrictHostKeyChecking=ask` (ou la valeur de la config) : à la première connexion, la
  question d'OpenSSH (empreinte) arrive dans l'app par l'aide `nyris askpass` et l'utilisateur répond ; une clé changée
  est refusée par OpenSSH avant toute phrase de passe, et Nyris montre la commande `ssh-keygen -R <hôte>` sans jamais la
  lancer** — pourquoi : `known_hosts` reste celui d'OpenSSH ; Nyris ne décide jamais à la place de l'utilisateur.
- **Invites** (l. 570) : `SSH_ASKPASS=<nyris> askpass`, `SSH_ASKPASS_REQUIRE=force` ; l'aide transmet chaque invite au
  démon (socket local), qui la montre dans l'app (dialogue : phrase de passe masquée, code MFA, confirmation d'empreinte,
  « Touchez votre clé de sécurité ») ou sur le téléphone qui a demandé la connexion ; la réponse repart par le même
  chemin. Décision : **une phrase de passe n'est jamais gardée par Nyris : la réutilisation vient du maître de connexion
  (`ControlPersist`) et de `ssh-agent`** — pourquoi : aucun secret avant le coffre de J14 ; Orca la garde en mémoire, ce
  que le multiplexage rend inutile. Kerberos : un ticket valide (`kinit`) est à la charge de l'utilisateur.
- **Démon géré sur l'hôte** (l. 572) : à la première connexion, Nyris détecte l'OS et l'architecture (`uname -sm`), puis
  installe `nyris-daemon`, `nyris-pty-host` et `nyris` de **la même version** dans `~/.nyris/server/<version>/` :
  - téléchargement **sur l'hôte** par son `curl` (ou `wget`) depuis les publications GitHub du projet ; Décision : **la
    somme SHA-256 attendue de chaque archive est compilée dans le client ; une archive qui ne correspond pas est
    supprimée (`install_checksum`)** — pourquoi : l'hôte ne fait confiance ni au réseau ni à un fichier de sommes
    téléchargé à côté ;
  - repli : « Envoyer depuis cette machine » pousse une archive locale (même plateforme, ou `--from <archive>`) par
    l'entrée standard de `ssh`, vérifiée de même ; une version de développement s'envoie toujours ainsi ;
  - bascule atomique du lien `current`, version précédente gardée ; OS pris en charge : Linux x64 et arm64 (glibc
    récente, à arrêter au plan), macOS ; Windows en hôte SSH → J14 (avec WSL et les installateurs).
- **Pont** : `ssh <alias> ~/.nyris/server/current/nyris bridge --kind <genre> --scope <portée> [--origin <nom>]
  [--human-key <clé>]` ; `nyris bridge` lance le démon de l'hôte s'il est absent (`ensure_daemon` de J0), se connecte à
  son socket local avec son jeton local, déclare la délégation (§5.11) et recopie stdin/stdout. Aucune écoute réseau sur
  l'hôte. Décision : **le démon distant tient le pont pour un tunnel délégué : portée et genre ne peuvent que baisser**.
- **Cycle de vie** : « Mettre à jour » (nouvelle version installée à côté, puis le démon passe la main au pty-host par
  le *handover* de J0 : les terminaux survivent), « Revenir à la version précédente », « Réparer » (réinstaller la
  version courante), « Arrêter… » (`nyris daemon stop` sur l'hôte ; terminaux arrêtés, confirmé), « Oublier… » (retire
  l'hôte du registre ; « et désinstaller » supprime `~/.nyris/server`). Gestes humains (§5.10). « Reconnecter au
  lancement » (oui par défaut). Un hôte qui ne peut pas faire tourner le démon (OS, `noexec`) le dit dans Réglages, sans
  repli silencieux (Orca).
- **Agents et outils de l'hôte** (J6 l. 256) : la détection de J6 tourne dans le démon de l'hôte, avec son `PATH` ;
  l'app montre les agents de chaque machine ; une CLI absente se dit « Installez <agent> sur <machine> ».
- **Terminal SSH simple** (l. 576) : « Nouveau terminal SSH… » ouvre un terminal **local** qui lance `ssh <alias>` (pas
  de démon distant), titre « ssh <alias> ».
- **Ports** (l. 575 ; J5 l. 156) : les ports d'écoute vus par J5e sur l'hôte gagnent « Ouvrir ici » : `ssh -O forward
  -L <port local>:127.0.0.1:<port>` sur le maître de connexion (Windows : un `ssh -N -L` à part), puis l'URL locale dans
  le navigateur du système ; liste des transferts dans l'espace, « Arrêter ». Port local choisi égal au port distant
  s'il est libre.
- **Fichiers** (l. 574, 522) : « Télécharger » un fichier ou un dossier d'un hôte vers la machine locale (dossiers : liste
  récursive puis fichier par fichier, par les lectures de J9 en morceaux), « Copier vers… » une autre machine (lecture
  sur l'une, écriture sur l'autre, garde de chemin de J9 des deux côtés) ; budget : 20 Mio/s, 2 Gio et 10 000 fichiers
  par opération, au-delà `transfer_too_large` ; progression et annulation (opération longue de J5a).
- **Éditeur externe** (J9 l. 518) : pour un espace sur un hôte SSH, « Ouvrir dans » VS Code, VS Code Insiders, Cursor
  (`--remote ssh-remote+<alias> <chemin>`) ou Zed (`zed ssh://[user@]hôte[:port]/<chemin>`) ; autres éditeurs grisés
  « local seulement ».
- **CLI de l'hôte** (l. 578) : sur un hôte SSH, `nyris` parle au démon de cet hôte ; ce qu'il peut faire sur la machine
  cliente suit §5.19.

### 5.21 Notifications et présence (l. 649, 694 ; J6 l. 338, 339)

- **Envoi** par l'appel `curl` gardé de J10 §5.15, sans jeton (le sujet ou le point UnifiedPush est la capacité) :
  HTTPS seul, aucune redirection, corps sur stdin, délai 10 s, 3 essais espacés. Décision : **aucun client HTTP neuf : la
  première requête HTTP sortante du démon hors des tickets passe par le même `curl`** — pourquoi : l'exception est déjà
  nommée, gardée et testée ; la pile `rustls` de J11 ne sert qu'au relais.
- **Android : UnifiedPush.** L'app s'enregistre auprès du distributeur installé (l'app ntfy, ou un autre) et donne au
  démon son point de livraison (`NotifyRegister { unifiedpush: endpoint }`). Le démon chiffre chaque notification pour
  l'appareil : XChaCha20-Poly1305 (crate `chacha20poly1305`, déjà tiré par `snow`), clé dérivée du secret d'hôte et de
  l'identifiant d'appareil (HKDF, `nyris-notify/v1`), donnée à l'appareil à l'enregistrement par le lien, gardée chiffrée par une clé AES du Keystore **sans
  authentification de l'utilisateur** (le récepteur UnifiedPush tourne sans lui ; *à préciser au plan*) ; le clair porte
  `{host_id, compteur, instant, type, titre, corps, lien profond}`. L'app rejette un compteur déjà vu.
- **iOS : app ntfy.** Pas d'APNs sans compte Apple (architecture §12) : l'utilisateur installe l'app ntfy et s'abonne au
  sujet que Nyris lui donne (« S'abonner dans ntfy », lien `ntfy://`) ; le sujet, dérivé du secret d'hôte et de
  l'appareil (26 caractères base32, 130 bits), est gardé dans le trousseau du téléphone. Décision : **le texte envoyé à
  ntfy est générique par défaut (« Un agent a fini sur <machine> », « Un agent attend une réponse ») ; le détail (agent,
  espace, dernière phrase) est un choix explicite, avec l'avertissement « ce texte passe en clair par le serveur
  ntfy »** — pourquoi : ntfy ne chiffre pas de bout en bout ; l'action de clic ouvre `nyris://h/<host>/…`, et l'app
  Nyris lit le détail par le lien.
- **Serveur** : `ntfy.sh` par défaut, ou une URL HTTPS auto-hébergée (`notify.ntfyServer`).
- **Quoi** : les événements de J6c et J10 (agent fini, agent bloqué, question, proposition d'`approve`, porte `--human`,
  courrier pour l'humain) ; regroupés par agent sur 30 s ; 20 par heure et par appareil au plus (le reste en résumé).
- **Présence** (J6 l. 338). Décision : **l'app signale au démon local `present` ou `away` (pas de saisie depuis 2 min,
  fenêtre sans focus, écran verrouillé ou mise en veille) ; par défaut, le téléphone n'est notifié que si aucune app de
  bureau connectée à cet hôte n'est présente** — pourquoi : ne pas faire sonner le téléphone pour ce que l'utilisateur
  regarde déjà ; réglage par appareil « toujours / seulement absent / jamais ».
- **Filtres par machine** (J6 l. 339) : par appareil, cocher les machines dont il reçoit les notifications ; sourdine
  par espace de J6c respectée.
- **Retrait synchronisé** : quand l'attention est levée (vue sur le bureau, marquée lue sur un appareil), le démon envoie
  à Android une notification « effacer » (même chiffrement) ; ntfy sous iOS ne sait pas retirer : la notification reste
  jusqu'à son ouverture (*à vérifier au plan* : l'API de suppression de ntfy récente).
- **Régler, sonner, classer** (T3Code, l. 675, 676) : `activity_events` (J10) gagne `snoozed_until` et `settled_at` ;
  « Classer » (réglé) et « Plus tard » (1 h, ce soir, demain) depuis le téléphone ou le bureau, par `AttentionSet`
  idempotent (`client_op_id`, §5.4).
- Activité « synchronisée entre appareils » (J10 l. 395) : l'état lu ou réglé vit dans le démon, donc partagé ; l'app et
  le téléphone fusionnent l'activité de toutes les machines connectées.

### 5.22 Fédération (l. 426, 429, 456, 457, 541, 544, 606 ; J10 l. 402)

- **Pair** : un démon qui agit sur un autre pour l'orchestration ouvre un tunnel de genre `peer`, de portée `control`,
  par le même registre d'hôtes (§5.15). Il n'a aucun geste humain (§5.10).
- **Travailleurs sur une autre machine** (l. 541, 544) : `worker-start --on <hôte>|auto` (J10 rendait
  `placement_unsupported`). Le démon du coordinateur crée l'affectation, le démon de l'hôte lance l'agent (§5.6 de J10,
  dans un espace de l'emplacement du projet sur cet hôte, créé si besoin) et tient le cycle de vie. Adresses de courrier
  `dispatch:<id>@<host_id>` ; l'en-tête d'expéditeur dit la machine (« [Nyris] Message de Codex · terminal 3 · espace
  api-fix · sur mac-mini »). Décision : **le courrier d'un travailleur distant revient par le tunnel que la machine du
  coordinateur tient ouvert ; hors ligne, il attend dans la boîte de l'hôte, relevée à la reconnexion** — pourquoi :
  l'hôte du travailleur n'a pas forcément de lien vers le coordinateur (le portable joint le Mac mini, pas l'inverse).
- **Consentement** : J10 §5.9 tient tel quel ; l'accès complet d'un travailleur distant exige un humain **sur
  l'hôte du travailleur** (app connectée à cet hôte, téléphone avec preuve humaine) ; un coordinateur n'adopte pas un
  agent d'une autre machine en accès complet.
- **Vie** : un hôte injoignable rend ses affectations `unverifiable` ; rien n'est relancé ni arrêté sans preuve (règle
  d'Orca reprise par J10) ; à la reconnexion, l'état réel de l'hôte fait foi.
- **Délégation vers une machine** (J10 l. 402, l. 606) : la puce `@<modèle>` du composer gagne « sur <machine> » ;
  `worker-start --agent … --on <hôte> --keep-open`. Lire les fils d'une autre machine : l'activité et les chats de toutes
  les machines connectées sont dans l'app (§5.21). Poursuivre un fil sur une autre machine (déplacer une session
  d'agent) → J14 (§8).
- **Skills entre machines** (l. 426, 429) : `nyris skills install … --host <h>` joue la transaction de J8c sur l'hôte
  (plan et `--approve` de J8, empreinte calculée par l'hôte) ; `nyris skills copy <nom> --from <h1> --to <h2>` copie une
  skill privée par les lectures et écritures de fichiers de J9 ; la page Skills a un sélecteur de machine.
- **MCP par machine** (l. 458, part `list`) : les pages et `nyris mcp list|add|rm|check` de J8d prennent `--host` ;
  chaque machine garde ses serveurs. `connect`, `env`, `exec` → J14 (§8).
- **CLI** (l. 456, 457) : option globale `--host <sélecteur>` (alias `--environment`, l. 495) sur toutes les commandes,
  par tunnel ; `nyris host list|name|rm|test` ; `nyris environment list|show|status|stop|update|rollback|recover|forget`
  (hôtes gérés, §5.20, et environnements, §5.24) ; `agent-context` et le guide `nyris-cli` les décrivent.
- **Agents d'ailleurs** (l. 610, 611) : un agent sur une autre machine appairée pilote Nyris par `nyris --host`, avec
  les règles de `cli` ; un point MCP avec OAuth pour des agents extérieurs (ChatGPT) → J14 (§8).

### 5.23 Charge des machines (l. 564, 615 ; J4 §5.12, J6 l. 263)

- **Plafonds des terminaux sous Linux** (l. 564, J2 §8). Décision : **désactivés par défaut ; réglés, chaque shell
  part dans son propre scope systemd utilisateur : le démon préfixe la commande donnée au pty-host par `systemd-run
  --user --scope --quiet -p MemoryMax=… -p MemorySwapMax=… -p TasksMax=… -p OOMScoreAdjust=300 --`** — pourquoi : forme
  d'Orca (`ORCA_TERMINAL_MEMORY_MAX`) ; le pty-host ne change pas (architecture §5 : il « ne change presque jamais ») ;
  le noyau tue le plus gros processus du terminal, pas le démon. Il faut cgroup v2 et un gestionnaire utilisateur
  (*lingering*) : sinon le démon démarre le terminal sans plafond, le journal et `nyris doctor` le disent. Réglages
  `terminal.linux.memoryMax` (≥ 256 Mio), `memorySwapMax`, `tasksMax`. Sans effet sous macOS et Windows.
- **OOM** (l. 615) : avec ou sans plafonds, sous Linux, le démon et le pty-host restent à `oom_score_adj` 0 et les
  shells passent à 300 (écrit dans `/proc/<pid>/oom_score_adj`, permis sans privilège à la hausse) : en manque de
  mémoire, le noyau tue un job avant le démon.
- **Stationnement côté démon** (J4 §5.12). Décision : **un terminal sans client attaché, sans sortie depuis 15 minutes,
  rend son émulateur : le démon garde le journal et le dernier point de reprise (J2) et reconstruit l'émulateur à
  l'attache ou à la première sortie** — pourquoi : « rien ne meurt » coûte jusqu'à 20 Mio par terminal (J4 §5.12) ; un
  serveur à cent agents ne peut pas tout garder chaud. Budget de reconstruction ≤ 150 ms pour 5 000 lignes. Les
  requêtes du terminal (DA, DSR) d'un terminal stationné réveillent l'émulateur avant de répondre.
- **Hibernation des agents** (J6 l. 263, Orca `src/main/memory`). Décision : **réglage désactivé par défaut
  (`agents.hibernateAfterHours`) ; un agent `done` et au repos depuis ce délai, dans un terminal sans client, est arrêté
  par le chemin d'arrêt de J6, marqué « en veille », et relancé sur sa session (commande de reprise de J6) au premier
  focus, attache ou message** — pourquoi : libérer la mémoire des serveurs chargés sans perdre une session ; jamais
  pour un agent `working` ou `blocked`.
- **`nyris doctor`** (l. 615, T3Code `t3 doctor`) : démon et pty-host (versions, verrou), `git`, `ssh`, `curl`, CLI
  d'agents, partage et adresses liées, Tailscale, relais (test), service et *lingering*, cgroup v2 et `systemd-run`,
  espace disque de `<NYRIS_HOME>` ; une ligne par point, `--json`, `--host`.

### 5.24 Environnements à recettes (l. 434, 460, 590–593 ; J3 §8, J8 §8)

- **Recettes** (Orca `environmentRecipes` d'`orca.yaml`, lu par J3 sans effet jusqu'ici) : nom, pilote (`shell`),
  scripts `create`, `suspend`, `resume`, `destroy`, `status` (chemins du dépôt), délai. Limites d'Orca : 256 recettes,
  champs de 64 Kio ; lues dans le checkout principal (Orca). Aussi apportées par un plugin (contribution `vmRecipes`,
  profil `declarative` de J8e).
- **Pilote `shell`** (l. 591) : chaque script tourne dans un terminal visible de l'espace (sortie lisible, annulable) ;
  `create` et `resume` écrivent sur stdout un objet JSON : `{"ssh": {"host", "port"?, "user"?, "identity_file"?,
  "jump"?}}` ou `{"exec": ["docker", "exec", "-i", "<id>"]}`. Décision : **un environnement se joint par le pont stdio de
  §5.20, soit par `ssh`, soit par une commande d'exécution (`docker exec -i`, `multipass exec`, `kubectl exec -i`) ;
  jamais par une offre d'appairage automatique** — pourquoi : une offre exige la confirmation humaine (§5.7), qu'une
  recette ne doit pas contourner ; le pont par commande installe et joint le démon de la même façon que SSH. Vercel
  Sandbox, Fly, Modal, Docker : des recettes écrites par l'utilisateur ou son agent, aucun SDK dans Nyris (Orca :
  « BYO cloud »).
- **Confiance.** Décision : **les scripts d'une recette sont du contenu du dépôt : ils passent par la confiance de J3c
  (`hook_trust`, empreinte des fichiers, geste humain) avant le premier lancement et à chaque changement** — pourquoi :
  une recette crée des machines payantes et lance du code.
- **Cycle de vie** (l. 590) : « Exécuter sur : <recette> » dans le dialogue de nouvel espace ; états `provisioning`,
  `ready`, `suspended`, `failed` (carte « La machine n'a pas pu être construite » avec la fin du journal, Orca) ; clic
  droit « Mettre en veille » (stationne d'abord les terminaux), « Réveiller » ; la suppression de l'espace propose
  « Détruire la machine » (destructive) ; `scripts.refresh` (Orca : « quand un checkout en cache passe à un commit plus
  récent ») se lance au réveil si le dépôt de l'environnement a reculé de la branche.
- **Docteurs** (l. 460, 592) : `nyris vm recipe doctor [<recette>]` valide la recette (champs, scripts présents et
  approuvés, sortie JSON d'un `create --dry-run` si la recette le permet) ; `nyris vm env doctor` vérifie dans
  l'environnement `git`, les outils du dépôt, les CLI d'agents et leur connexion (détection de J6, sans lire
  d'identifiant) ; même sortie que `nyris doctor`.
- **Plugin livré Multipass** (l. 593) : plugin `declarative` de J8e qui contribue une recette Ubuntu par
  `multipass launch|stop|start|delete|info --format json`, joint par `multipass exec`.
- **Skill** `nyris-per-workspace-env` (J8 l. 427) : guide de l'agent pour écrire une recette, la tester au docteur et
  l'utiliser (`nyris environment …`), livrée avec la capacité `environments.v1`.

### 5.25 Apps mobiles `nyris-android` et `nyris-ios` (l. 617–687)

**Socle commun.**
- **Cœur `nyris-link`** (crate de ce dépôt) : Noise, WebSocket, TLS vers le relais, chemins et bascule, reconnexion,
  limites, tramage du protocole ; compilé pour Android (`cargo-ndk`, `arm64-v8a`, `x86_64` pour l'émulateur) et iOS
  (XCFramework `aarch64-apple-ios` et simulateur), liaisons Kotlin et Swift générées par UniFFI. Les apps n'ont aucune
  cryptographie à elles : le cœur leur demande seulement de **signer** une empreinte avec la clé du Secure Enclave ou du
  Keystore (interface de rappel), et leur rend des trames en clair. Le protobuf est décodé natif (Wire, swift-protobuf,
  architecture §6) depuis `proto/` à l'étiquette.
- **Tests de contrat** (architecture §6) : les scénarios enregistrés du démon (`goldens`) sont rejoués par les tests
  Kotlin et Swift contre un faux hôte fourni par `nyris-link` (feature `test-host`) ; la CI de chaque app tourne sur
  chaque étiquette du protocole.
- **Clés et verrou** (§5.2) : clés de lien et humaine tirées à l'appairage dans le Secure Enclave ou le Keystore
  (StrongBox si présent) ; « Verrou » activé par défaut (Face ID, Touch ID, empreinte ou code toutes les 5 minutes
  d'usage) ; réglable. Sous iOS, les éléments du trousseau suivent l'identifiant d'équipe de la signature SideStore :
  changer d'identifiant Apple impose de réappairer (écrit dans l'aide).
- **Vie de l'app** : liens ouverts au premier plan seulement ; 30 s de grâce en arrière-plan, puis fermeture (aucun
  service au premier plan sous Android, aucune tâche de fond sous iOS) ; reprise immédiate au retour. Les notifications
  arrivent sans lien (§5.21).
- **Langues** : français et anglais (architecture §18) ; textes d'interface à part, pluriels du système.
- **Plateformes** : Android 11 (API 30, pour `setUserAuthenticationParameters`) et plus ; iOS 17 et plus. Kotlin +
  Jetpack Compose ; Swift + SwiftUI. Rien de Google Play Services requis (UnifiedPush passe par le distributeur
  installé).
- **Distribution** : Android sur Google Play (compte du propriétaire) et APK signé sur les publications GitHub ; iOS par
  une source AltStore Classic / SideStore (JSON et IPA sur les publications GitHub, note « publication iOS sans compte
  Apple payant »). La CI construit l'APK et l'IPA non signée ; la clé de signature Android est un secret de la CI,
  jamais dans un dépôt. Outils de boutique (fastlane, fiche) → J14.

**Piloter** (J11d Android, J11e iOS).
- **Appairer** (l. 621, 622, 683) : scanner le QR (caméra), coller un code, ouvrir un lien `nyris://pair?c=…` ; écran
  de confirmation (nom et OS de la machine, chemins, code à 6 chiffres à comparer avec l'hôte, portée), nom de
  l'appareil modifiable ; accepter un nouvel appareil d'un hôte depuis la carte « Nouvel appareil » avec preuve humaine.
- **Machines** (l. 624, 628, 682) : liste de toutes les machines appairées (et de celles qu'elles joignent, §5.11) :
  nom de la machine ou surnom local, OS, état, chemin (« Wi-Fi », « Tailscale », « relais »), pastille de pression ;
  menu « ⋯ » : Modifier (surnom, chemins), Connecter, Retirer (rappel : retirer ici ne révoque pas, révoquer se fait
  sur l'hôte ou depuis un autre appareil) ; « Journal de connexion » avec identifiants de trace. Accueil d'une machine :
  espaces par projet et groupe (J3), pastilles d'agents.
- **Agents** (l. 627, 675, 676, 678) : onglet de tous les agents de toutes les machines, « a besoin de vous » en tête,
  puis au travail, puis finis ; glisser : Classer, Plus tard, Archiver, avec « Annuler » ; marquer lu. Carte « Besoin
  de vous » : questions et permissions des agents, propositions d'`approve` et portes `--human` de J10, demandes des
  sous-agents vues depuis le fil parent.
- **Session terminal** (l. 623, 629, 577) : rendu natif de la grille envoyée par le démon (images de lignes de J2, police
  du terminal de Nyris), historique chargé à l'ouverture (2 000 lignes, plus au défilement) ; sélection et copie par
  appui long ; rangée de touches (Échap, Tab, ⇧Tab, flèches, Ctrl, Alt, ⇧ verrouillables) ; « rail intelligent »
  (réponses fréquentes de l'agent : `1`, `2`, `y`, `continue`) ; mode « En direct » (chaque touche part) ou ligne de
  commande (envoi à Entrée) ; autocorrection coupée par défaut ; écho prédictif ; taille du terminal (§5.16) ; zoom au
  pincement par paliers (50 % à 200 %).
- **Session chat** (l. 630, 680) : flux de J7 (transcription, outils, cartes de permission) ; composer avec `@` fichiers
  et dossiers, commandes `/` de l'agent, photo de la photothèque ou de l'appareil photo, puce modèle et options ; vue chat
  ou terminal par défaut pour l'appareil, et par onglet (appui long).
- **Onglets d'un espace** (l. 632, 638) : panneau groupé « besoin de vous / au travail / au repos », fermer en lot
  (sauf épinglés), nouvel onglet (terminal ou agent : agent, modèle, invite) ; lancer un agent sur un espace sans
  déplacer la fenêtre du bureau.
- **Hors ligne** (l. 631, 675) : messages de chat en file, envoyés dans l'ordre à la reconnexion, dédoublonnés par
  `message_id` (J7) ; marques d'attention en file (`client_op_id`) ; brouillons (chat, invites, commit, revue, nouvel
  espace) gardés sur l'appareil ; derniers messages montrés au relancement pendant la reconnexion. Décision : **la saisie
  de terminal ne se met jamais en file : hors ligne, la rangée de saisie est grisée « hors ligne »** — pourquoi : des
  touches rejouées plus tard tomberaient dans un autre état de l'écran (architecture §13).
- **Notifications** (l. 649, 657) : Android, UnifiedPush et notifications de l'app (canaux par type, retrait
  synchronisé) ; iOS, assistant « S'abonner dans ntfy » ; un clic ouvre l'agent ou la carte visée (`nyris://h/…`).
- **Réglages et accueil** (l. 651, 652) : apparence (clair, sombre, système), langue, chat ou terminal par défaut,
  terminal (taille, touches, écho prédictif, autocorrection), notifications (filtres par machine, présence), verrou,
  à propos (versions de l'app, du cœur, protocole), journal de connexion, dépannage (pare-feu, Tailscale, relais). Écran
  d'accueil au premier lancement : ce que fait l'app, appairer, notifications.

**Atelier** (J11g Android, J11h iOS).
- **Fichiers** (l. 633, 686) : arbre complet, recherche (J9), aperçu par le système (Quick Look sous iOS ; `ACTION_VIEW`
  par `FileProvider` sous Android : images, PDF, audio, vidéo, EPUB s'il y a un lecteur), texte et Markdown modifiables
  et enregistrés (garde de conflit de J9), créer, renommer, supprimer (confirmé), envoyer un fichier du téléphone dans un
  dossier, télécharger vers le téléphone.
- **Git** (l. 634) : fichiers changés, indexer, désindexer, committer, commits de la branche et leurs fichiers.
- **Revue et PR** (l. 635, 669, 670) : diff natif par fichier, plier le contexte, sélection de lignes et notes de revue
  (J5b), commentaires de PR ; écran PR ou MR (J5d) : état, discussion, vérifications, réviseurs, approuver, fusionner,
  éditer titre et description, espaces et agents liés.
- **Nouvel espace** (l. 636) : modes Smart, GitHub, GitLab, Linear, Jira, Branche, Nom (J5d, J10e), choix de la machine
  si plusieurs ; « Ajouter un projet » : dossier existant, cloner, créer (§5.18).
- **Tâches** (l. 637, 671, 684) : page Tâches de J10 (sources, filtres, détail, éditer état, assigné, étiquettes,
  commentaires), vues enregistrées par appareil (l. 242), « Démarrer un espace », « Cloner vers » pour un élément de
  Projects v2 hors de Nyris ; « Trier avec un agent » : sélectionner des éléments et lancer un agent avec une consigne de
  tri (texte des tickets encadré « Contenu non fiable », J5).
- **Historique** (l. 638, 639) : sessions d'agent d'un espace (J6e, J7f), reprendre, passer à un autre agent ; « Confier
  l'espace » à un agent avec un objectif.
- **Commandes rapides** (l. 640) : lanceur (commande de terminal, avec ou sans Entrée ; invite d'agent), ajout,
  édition, suppression, portée globale ou projet, copier le corps (§5.17).
- **Comptes et usage** (l. 641, 674) : compte actif de chaque agent et changement (J6d), fenêtres d'usage, décomptes
  avant remise à zéro, crédits de remise de Codex (« Utiliser », idempotent par l'hôte comme chez Orca) ; graphiques de
  coût par jour et limites mises en commun (J6d) ; avertissement dans le composer quand une limite approche.
- **MCP** (l. 643) : serveurs de chaque agent de la machine (J8d), état, vérifier, activer par projet.
- **Machine** (l. 650, 677) : pression, version du démon, « Mettre à jour » un démon géré (§5.20, preuve humaine) ;
  mises à jour des CLI d'agents et de l'app de bureau → J14.
- **Liens** (l. 609, 685) : `nyris://prompt?…` ouvre un brouillon prérempli (invite, dépôt, agent, modèle, PR),
  jamais envoyé seul ; liens profonds vers une machine, un espace, un agent, une PR.

### 5.26 CLI

| Commande | Verbes | Plan |
|---|---|---|
| `pair` | (sans verbe : offre et QR), `--mobile`, `--address`, `--relay`, `--read-only` ; `devices`, `revoke`, `rename`, `log` | J11a |
| `auth` | `login <code>`, `logout <hôte>`, `status [--verbose]` | J11a |
| options globales | `--host <sélecteur>` (alias `--environment`), `--pairing-code <code>` | J11a |
| `bridge` (caché) | pont stdio vers le démon local, délégation | J11a |
| `serve` | (sans verbe), `--bind`, `--port`, `--allow-public`, `--bind-any`, `--relay`, `--relay-pin`, `--pairing-address`, `--supervise`, `--no-pairing` ; `reset-identity`, `restore` (remet la dernière identité sauvegardée, local, humain) ; `service install|status|uninstall` | J11b |
| `nyris-relay` (binaire) | `--bind`, `--port`, `--data`, `pin` | J11b |
| `host` | `add`, `import`, `list`, `name`, `test`, `rm`, `restore` ; `forward`, `unforward` ; `download`, `copy` | J11i |
| `askpass` (caché) | invite d'OpenSSH transmise au démon | J11i |
| `environment` | `list`, `show`, `status`, `stop`, `update`, `rollback`, `recover`, `forget` ; `create`, `suspend`, `resume`, `destroy` | J11i (hôtes gérés), J11l (recettes) |
| `orchestration` | `worker-start --on <hôte>|auto` | J11j |
| `skills` | `install --host`, `copy --from --to` | J11j |
| `project` | `setup --host`, `setups`, `setup-update`, `setup-delete` | J11f |
| `quick-command` | `list`, `add`, `edit`, `rm`, `run` | J11f |
| `doctor` | (sans verbe), `--host` | J11k |
| `vm` | `recipe doctor`, `env doctor` | J11l |

Les gestes humains venus d'une CLI distante sortent avec 3 (§5.10) ; `pair`, `serve` (hors lecture), `pair revoke` et
`serve reset-identity` exigent qu'un humain réponde (test de J8 §5.2), sinon 3.

### 5.27 Données (migration de J11, posée par J11a)

Décision : **une seule migration pour tout J11**, numéro suivant celle de J10 — pourquoi : plans parallèles (J10
décision 23).

| Table | Colonnes |
|---|---|
| `devices` (J0) | `public_key` = clé de lien P-256 ; `+ kind`, `human_key?`, `key_hw`, `last_seen_at_ms?`, `paired_via`, `app_control`, `notify_kind?` (`unifiedpush`, `ntfy`), `notify_endpoint?`, `notify_presence` (`always`, `away`, `never`), `notify_hosts` (JSON), `last_notify_counter` |
| `link_audit` | `id`, `device_id`, `method`, `target?`, `outcome`, `at_ms` (30 jours, 50 000 lignes) |
| `remote_hosts` | `host_id`, `name`, `nickname?`, `kind` (`paired`, `ssh`, `environment`), `host_static_pub?`, `routes` (JSON), `device_id?`, `accent`, `reconnect_on_launch`, `app_control`, `snapshot` (JSON, 1 Mio), `last_connected_at?`, `removed_at?`, `ssh_target_id?`, `environment_id?` |
| `ssh_targets` | `id`, `alias`, `destination` (JSON de `ssh -G` : hôte, port, utilisateur, rebond), `from_config`, `removed_from_config`, `created_at` |
| `managed_servers` | `host_id`, `version`, `previous_version?`, `state`, `platform`, `installed_at`, `last_error?` |
| `quick_commands` | `id`, `project_id?`, `kind` (`terminal`, `agent`), `title`, `body`, `agent?`, `submit`, `sort`, `updated_at` |
| `environments` | `id`, `workspace_id`, `project_id`, `recipe`, `recipe_hash`, `state`, `connect` (JSON), `host_id?`, `last_error?`, `created_at`, `suspended_at?` |
| `client_ops` | `op_id`, `device_id`, `result` (JSON), `created_at` (purge à 24 h) |
| `orch_dispatches` (J10) | `+ host_id?` (travailleur distant), `coordinator_host?` |
| `activity_events` (J10) | `+ snoozed_until?`, `settled_at?` |

Réglages du démon dans `daemon_settings` (J5a) : `link.*` (partage, adresses, port, public), `relay.*` (URL, empreinte), `notify.*`, `machine.name`, `terminal.linux.*`, `agents.hibernateAfterHours`. **Aucun secret en base** : clé
et secret d'hôte, clé de machine dans `<NYRIS_HOME>/link/` (0600) ; `psk` des offres et défis en mémoire ; les
identifiants de route, points UnifiedPush et chemins ne sont pas des secrets de chiffrement (Noise protège le contenu),
ils restent en base.

### 5.28 Protocole

Noms indicatifs ; numéros **à la suite de J10**, arrêtés par plan.

| Plan | Requêtes | Réponses | Événements, champs |
|---|---|---|---|
| J11a (`link.v1`) | `LinkSettingsGet`, `LinkSettingsSet` (local), `PairOfferCreate` (local, humain), `PairOfferCancel`, `PairDecision` (humain), `DeviceList`, `DeviceRename`, `DeviceRevoke` (humain), `LinkAuditList`, `HumanChallenge`, `HostTunnelOpen`, `RemoteHostList`, `RemoteHostAdd { offer }`, `RemoteHostUpdate`, `RemoteHostRemove` ; sur le lien : `PairRequest` | `LinkSettings`, `PairOffer { url, qr, expires_at }`, `PairAccepted`, `Devices`, `LinkAudit`, `Challenge`, `TunnelOpened { stream_id }`, `RemoteHosts` | `DevicesChanged`, `PairPending { sas, label, kind }`, `RemoteHostsChanged`, `RemoteHostStatus` ; `Hello.auth.DeviceProof` servi ; `Hello.delegation` ; `HelloAck.link` ; `Request.human: HumanProof` |
| J11b (`link.relay.v1`) | `RelayTest`, `ServeStatus`, `IdentityReset` (local) | `RelayStatus`, `ServeInfo` | `PairAccepted.relay_route` ; `PairOffer.routes` avec relais ; `relay.proto` |
| J11c (`notify.v1`) | `NotifyRegister`, `NotifyUnregister`, `NotifyTest`, `NotifySettingsSet`, `PresenceReport` (app locale), `AttentionSet { client_op_id }` | `NotifyRegistration { key?, topic? }` | `ActivityChanged` élargi (`snoozed_until`, `settled_at`) |
| J11f (`hosts.v1`) | `HostPressureSubscribe`, `MachineNameSet` (local), `ProjectSetupCreate`, `ProjectSetupList`, `ProjectSetupUpdate`, `ProjectSetupDelete`, `QuickCommandList`, `QuickCommandSet`, `QuickCommandDelete`, `QuickCommandImport`, `TerminalTakeBack`, `AppControlSet` (local, humain) | `HostPressure`, `ProjectSetups`, `QuickCommands` | `HostPressureChanged`, `QuickCommandsChanged`, `TerminalPilot { label, client_kind }`, `AppControlBanner` |
| J11i (`ssh.v1`) | `SshTargetList`, `SshTargetAdd`, `SshTargetImport`, `SshTargetUpdate`, `SshTargetRemove`, `SshTargetRestore`, `SshTargetTest`, `SshConnect` (opération longue), `SshPromptAnswer`, `ManagedServerAction { update|rollback|recover|stop|forget }` (humain), `PortForwardOpen`, `PortForwardClose`, `PortForwardList`, `HostTransfer` (opération longue) | `SshTargets`, `SshTestResult`, `ManagedServer`, `PortForwards` | `SshPrompt`, `SshStatus`, `ManagedServerChanged` |
| J11j (`federation.v1`) | `WorkerStart.on`, `OrchSend` vers `…@<host>`, `SkillInstall.host`, `SkillCopy` | `Worker.host_id` | courrier inter-hôtes relevé à la reconnexion (`OrchMailboxSync`) |
| J11k (`load.v1`) | `LoadSettingsSet` (local), `Doctor` | `DoctorReport` | `TerminalParked`, `AgentHibernated`, `AgentWoken` |
| J11l (`environments.v1`) | `EnvironmentList`, `EnvironmentCreate` (opération longue), `EnvironmentSuspend`, `EnvironmentResume`, `EnvironmentDestroy` (destructive), `EnvironmentRecover`, `RecipeDoctor`, `EnvironmentDoctor` | `Environments`, `DoctorReport` | `EnvironmentChanged` |

- Écritures par la `WriteGate` de J3.
- **Portée de chaque requête** : J11a ajoute l'annotation à toutes les requêtes existantes (§5.9) ; chaque requête
  nouvelle de cette table déclare la sienne ; « local » = refusée sur un lien ou un tunnel (`local_only`).
- **Codes d'erreur stables** : `link_disabled`, `bind_wildcard_refused`, `public_refused`, `pairing_expired`,
  `pairing_used`, `pairing_refused`, `pairing_burned`, `pairing_kind_mismatch`, `pairing_suspended`, `device_unknown`,
  `device_revoked`, `scope_denied`, `local_only`, `human_required`, `human_proof_invalid`, `challenge_expired`,
  `rate_limited`, `tunnel_refused`, `tunnel_depth`, `host_unknown`, `host_offline`, `host_version`, `relay_unreachable`,
  `relay_pin_mismatch`, `route_unknown`, `ssh_missing`, `ssh_hostkey_changed`, `ssh_auth_failed`,
  `ssh_unsupported_platform`, `install_checksum`, `install_failed`, `forward_failed`, `transfer_too_large`,
  `notify_failed`, `caps_unavailable`, `env_recipe_untrusted`, `env_failed`, `env_invalid_output`. Les codes de J8
  (`confirmation_required`, sortie 3), de J9 (`outside_workspace`) et de J10 (`placement_unsupported`, retiré quand
  `federation.v1` est là) sont réutilisés.

### 5.29 Clavier, commandes, menus

Décision : **aucun raccourci global par défaut** (règle de J8 décision 18, J10 §5.23). Commandes de palette : « Appairer
un appareil… », « Appareils », « Partager cette machine », « Ajouter une machine… » (code d'appairage ou SSH),
« Machines », « Reconnecter <machine> », « Tout reprendre (terminaux et pilotage) », « Nouveau terminal SSH… »,
« Mettre en place sur… », « Ouvrir dans une nouvelle fenêtre ». Rail d'icônes (J4 §8, J8) : entrée « Appareils »
(destination « Mobile » d'Orca : QR, appareils, journal). Menus : clic droit sur une machine (Reconnecter, Renommer,
Couleur, Mettre à jour, Oublier…), sur un espace distant (Oublier, Ouvrir dans VS Code en SSH, Télécharger…), sur un
port (Ouvrir ici, Arrêter le transfert).

### 5.30 Apparence

Atelier de J10 : graphite `#0e0f11`, un seul accent ambre `#e0a458` pour le focus et « a besoin de vous ». Les machines
portent une **pastille** de couleur (huit teintes désaturées calculées par `NyrisTokens`, contraste AA contre le fond),
jamais une teinte de toute l'interface : l'ambre reste seul accent. État d'une machine en icône et en mot. Dialogue
d'appairage : QR sur fond clair dans les deux thèmes (lisibilité des caméras), code à 6 chiffres en chasse fixe,
groupé 3 + 3. Les apps mobiles reprennent les jetons de `nyris-ui` (couleurs, rayons, espacements) traduits en thèmes
Compose et SwiftUI ; police du terminal identique au bureau ; aucune bulle de chat (J7 décision 10).

### 5.31 Budgets

| Mesure | Budget |
|---|---|
| Poignée de main et `Hello` sur le réseau local | ≤ 50 ms |
| Reconnexion d'un téléphone revenu au premier plan (Wi-Fi ou Tailscale) | ≤ 1 s jusqu'à l'état à jour |
| Première image d'un terminal ouvert sur le téléphone | ≤ 300 ms sur Tailscale |
| Surcoût d'un passage par le relais (même région) | ≤ 20 ms par aller-retour |
| Révocation jusqu'à la fermeture des sessions | ≤ 1 s |
| Notification après la fin d'un agent | ≤ 5 s (hors délai du serveur ntfy) |
| Mémoire du démon par session distante | ≤ 1 Mio hors flux |
| Mémoire du relais par session | ≤ 64 Kio |
| Reconstruction d'un émulateur stationné (5 000 lignes) | ≤ 150 ms |
| App mobile, démarrage à froid jusqu'à la liste des machines | ≤ 1 s |

### 5.32 Accessibilité

- Bureau : sections de machines lues « mac-mini, connectée, 3 agents dont 1 a besoin de vous » ; dialogue d'appairage
  lu en entier (code épelé chiffre par chiffre) ; bannières « pilote cette fenêtre » dans une région vivante.
- Téléphones : VoiceOver et TalkBack sur tous les écrans ; tailles de texte du système (Dynamic Type, échelle de police
  Android) hors grille du terminal, qui a son propre zoom ; cibles de 44 points au moins ; état des agents en mot, jamais
  par la seule couleur ; rangée de touches du terminal nommée (« Contrôle, verrouillé »).

## 6. Tests

- **Fonctions pures** (`nyris-link`, démon) :
  - poignées de main `NK` et `NKpsk0` : vecteurs enregistrés (clés fixes, aléa injecté), prologue, `psk` faux refusé
    au premier message ;
  - preuves : message `nyris-device-proof/v1\0<usage>\0…` (goldens), une preuve `auth` refusée comme `human` et
    inversement, une preuve d'une autre session refusée ;
  - rejeu : message 1 rejoué sans effet ; message de transport dupliqué ou réordonné → session fermée ; `client_op_id`
    rejoué → même reçu ; défi humain réutilisé ou expiré → refusé ; compteur de notification rejoué → rejeté ;
  - adresses : joker refusé, plages admises et refusées (IPv4, IPv6, même préfixe), `--allow-public` ;
  - limites : seaux à jetons, message de 1 Kio avant authentification, 10 s, plafonds de sessions ;
  - offres : encodage, durée, usage unique, brûlée après 5 échecs, genre refusé, code à 6 chiffres identique des deux
    côtés ;
  - noms d'appareil nettoyés (contrôle, bidi, longueur) ;
  - table méthode → portée : chaque requête a une portée (test de compilation par `match` exhaustif) ; `read` refuse
    toute mutation ; `local_only` refusé sur un tunnel ;
  - chemins : ordre des candidats, relais à 1,5 s, retour au direct après 3 sondes et 30 s (horloge simulée) ;
  - arguments de `ssh` (goldens), lignes `Host` importées (motifs exclus), délégation qui ne fait que baisser ;
  - écho prédictif : confirmé, effacé, coupé en écran alternatif et sans écho ;
  - recettes : lecture d'`environmentRecipes`, limites, sortie JSON `ssh` et `exec`.
- **Intégration démon** (`HOME`, `NYRIS_HOME` temporaires ; deux démons dans le même test, l'un « distant » sur la
  boucle locale ; faux `ssh` qui enregistre `argv` et joue un pont ; faux `curl` de J10 ; faux `systemd-run`) :
  - `link_pair_confirm` : offre, appairage, code affiché, « Accepter » → appareil enregistré ; sans réponse → refusé ;
    seconde utilisation de l'offre → `pairing_used` ;
  - `link_local_token_refused` : `Hello` avec jeton local sur le lien → refusé ;
  - `link_revoke_closes` : révoquer pendant un flux de terminal → session fermée en ≤ 1 s, reconnexion refusée ;
  - `link_scope_read` : appareil `read` : attache en observateur, saisie refusée, aucune mutation ;
  - `link_human_rules` : `agent launch --full-access` par un tunnel `cli` → 3 ; par un tunnel ouvert par un faux
    processus qui se dit `desktop` → genre `cli`, 3 ; par `mobile` sans preuve → `human_required`, avec preuve d'une
    autre action → `human_proof_invalid`, avec la bonne → accepté ; `--yes` sans effet ;
  - `link_no_listener_default` : démon neuf, aucune socket d'écoute réseau ; `--bind 0.0.0.0` → refusé ;
  - `relay_splice` : relais local, hôte et appareil par le relais, Noise de bout en bout, octets du relais jamais en
    clair (le test cherche une chaîne connue dans tout ce que voit le relais) ; mauvaise empreinte → refusé ; hôte qui
    n'a pas le secret de la route → refusé ; révoquer un appareil retire sa route, celle d'un autre appareil marche encore ;
  - `route_failover` : direct coupé → relais, direct revenu → retour, terminal rattaché sans trou de séquence ; requête
    en vol → « résultat inconnu », jamais renvoyée ;
  - `tunnel_delegation` : téléphone → démon A → démon B : portée du téléphone appliquée sur B, preuve humaine vérifiée
    par B ;
  - `ssh_install_checksum` : archive altérée → supprimée, `install_checksum` ; archive juste → démon lancé par le pont ;
    mise à jour → terminaux vivants (handover) ;
  - `ssh_askpass` : invite de phrase de passe et d'empreinte → événement `SshPrompt`, réponse → connexion ;
  - `notify_unifiedpush` : corps envoyé à `curl` chiffré, déchiffrable avec la clé de l'appareil ; sujet ntfy sans
    détail par défaut ; présence `present` → aucun envoi ;
  - `federation_worker` : coordinateur sur A, travailleur sur B, `worker_done` revient à A ; A hors ligne → courrier
    gardé, relevé à la reconnexion ; `--full-access` par un pair → 3 ;
  - `quick_commands_import` : liste de `settings.json` importée une fois, modifiée par un appareil, événement reçu par
    l'app ;
  - `linux_caps` (CI Linux) : faux `systemd-run` reçoit les propriétés ; absent → terminal lancé sans plafond, journal ;
  - `park_terminal` : terminal stationné, attache → écran identique (comparaison de grilles), requête DA servie ;
  - `hibernate_agent` : agent `done` au repos → arrêté, message → repris sur sa session ;
  - `environment_recipe` : recette non approuvée → `env_recipe_untrusted` ; approuvée, faux `create` qui rend `exec` →
    démon joint par le pont.
- **CLI** (`assert_cmd`) : chaque verbe du §5.26 en texte et en JSON ; `pair` sans humain → 3 ; `--host` vers un hôte
  hors ligne → `host_offline` ; `--pairing-code` expiré → `pairing_expired`.
- **App** (fenêtres headless de gpui-kit) : Réglages > Appareils (partage, adresses, QR, liste, révoquer, journal) ;
  barre de gauche à deux machines, hors ligne grisée depuis l'instantané ; « Exécuter sur » ; puce « Taille tenue par… »
  et « Reprendre » ; bannière de pilotage ; dialogues SSH (empreinte, phrase de passe) ; ports « Ouvrir ici ».
- **Apps mobiles** : tests unitaires Kotlin et Swift (vues-modèles, file hors ligne, dédoublonnage), goldens du
  protocole rejoués contre le faux hôte de `nyris-link`, tests d'interface (Compose UI Test, XCUITest) sur l'appairage
  (QR simulé), la liste des machines, un terminal et un chat simulés ; CI de chaque dépôt sur émulateur et simulateur.

### Vérification manuelle : non vérifiée, à faire par le propriétaire

`NYRIS_HOME` et `HOME` de test, Nyris lancé depuis `target/Nyris.app` (J6c), téléphone sur le même réseau puis en 4G.
- Allumer le partage : `lsof -iTCP -sTCP:LISTEN -P` ne montre que l'adresse Tailscale (et non `*:6870`).
- Appairer le téléphone par le QR : le même code sur les deux écrans ; refuser une fois, accepter la seconde.
- Ouvrir un Claude depuis le téléphone : le terminal prend la taille du téléphone, la puce apparaît sur le Mac,
  « Reprendre » rend la taille ; répondre à une permission ; lancer en accès complet : Face ID demandé.
- Couper le Wi-Fi du téléphone (4G) : la session passe par Tailscale ou le relais sans perdre le terminal ; revenir au
  Wi-Fi : retour au direct.
- Quitter l'app de bureau : un agent qui finit envoie une notification au téléphone (ntfy sous iOS, UnifiedPush sous
  Android) ; l'ouvrir mène à l'agent.
- Révoquer le téléphone depuis le Mac : il est déconnecté dans la seconde.
- Ajouter un hôte SSH depuis `~/.ssh/config` : empreinte demandée à la première fois, démon installé, terminal ouvert ;
  quitter et rouvrir l'app : le terminal distant est là ; transférer un port de serveur de dev et l'ouvrir.
- Lancer un travailleur d'orchestration `--on` le Mac mini depuis un coordinateur du portable.
- VoiceOver sur Réglages > Appareils ; VoiceOver (iOS) ou TalkBack (Android) sur l'appairage et un terminal.

## 7. Découpage en plans (décision)

Ordre : **J11a → (J11b ∥ J11c) → (J11d ∥ J11e) → (J11f ∥ J11i) → (J11g ∥ J11h) → (J11j ∥ J11k) → J11l**, 115 tâches.
Les numéros de protocole et de migration suivent J10. Chaque plan se livre seul, coche ses lignes de `docs/features.md`,
crédite Orca et se relit tâche par tâche puis en entier. Au plus deux agents lourds sur la machine ; deux plans
parallèles ont chacun un seul agent lourd ; les plans mobiles se construisent en CI. **À la fusion de deux plans
parallèles** du dépôt principal : les deux ajoutent des blocs à `link.proto` ou `hosts.proto` (numéros disjoints,
arrêtés à chaque contrat), des sous-commandes à `crates/nyris-cli/src/main.rs`, des entrées à `commands.rs` ; le second
fusionné garde les lignes des deux (règle de J6). Les plans mobiles vivent dans leurs dépôts et partent d'une étiquette
du dépôt principal (`proto/` et `nyris-link`).

Les plans d'atelier mobiles (J11g, J11h) partent après J11f (commandes rapides, pression) et J11i (démons gérés), dont
ils utilisent les contrats : un écran dont la capacité manque sur l'hôte reste masqué, et ses tests rejouent les goldens
de ces contrats. J11f et J11i, tous deux dans le dépôt principal, suivent la règle de fusion ci-dessus.

L'ordre sert le propriétaire : le téléphone pilote ses agents (Tailscale ou relais, notifications) dès la fin de J11e,
avant que le bureau apprenne les machines multiples.

- **J11a — Lien chiffré, appairage et appareils** (12 tâches), seul :
  1. contrat `link.proto` (blocs J11a), capacité `link.v1`, codes d'erreur, champs de `Hello` et `HelloAck` ;
  2. migration de J11 (toutes les tables) ;
  3. crate `nyris-link` : Noise `NK` et `NKpsk0` par `snow`, WebSocket, tramage, vecteurs de test ;
  4. rejeu et limites : preuves liées, seaux à jetons, plafonds, délais, pings ;
  5. écoute du démon : fermée par défaut, adresses explicites, pairs admis, `--allow-public`, relecture des interfaces ;
  6. clés d'hôte et de machine (fichiers 0600), `NYRIS_INSTANCE_ID` ;
  7. appareils : portées, table méthode → portée exhaustive, `local_only`, journal d'accès, expiration à 180 jours ;
  8. appairage : offres en mémoire, QR (`qrcode`), confirmation à code, genres, `nyris pair`, `auth`, `--pairing-code` ;
  9. révocation, gestes humains (§5.10), défis et preuves humaines ;
  10. tunnels du démon local (`HostTunnelOpen`), genre prouvé par le processus pair, délégation, `bridge`, `--host` ;
  11. app : Réglages > Appareils (partage, adresses, QR, confirmation, liste, révoquer, journal), rail « Appareils » ;
      cœur mobile : liaisons UniFFI, XCFramework et bibliothèques Android en CI, faux hôte `test-host` ;
  12. bout en bout, notices, `docs/security-link.md` (modèle de menace), `features.md`.

  **Voies** : 1–3 d'abord ; puis démon (4–9) ∥ client (10–11) ; 12. **Livré** : deux machines appairées, `nyris --host`
  fonctionne, un appareil se révoque.
- **J11b — Serveur, relais et chemins** (9 tâches) :
  1. contrat (blocs J11b), capacité `link.relay.v1`, `relay.proto` ;
  2. `nyris serve`, QR dans le terminal, `--supervise`, `service install|status|uninstall`, *lingering* ;
  3. `serve reset-identity` et copies d'image ;
  4. détection et diagnostic de Tailscale ;
  5. binaire `nyris-relay` : routes, épinglage, limites, `docs/relay.md` ;
  6. client du relais dans le démon : socket de contrôle, routes par appareil, acceptation ;
  7. chemins dans `nyris-link` : candidats, course, relais, retour au direct, bascule et rattachement, journal de
     connexion ;
  8. versions : hôte trop ancien, bannière ;
  9. bout en bout, `features.md`.

  **Voies** : 2–4 ∥ 5–7 dans le même agent ; un seul agent lourd, J11c à côté.
- **J11c — Notifications et présence** (6 tâches) :
  1. contrat, capacité `notify.v1`, enregistrement des appareils, dérivation des clés et sujets ;
  2. envoi par `curl` gardé, file, regroupement, plafonds ;
  3. UnifiedPush chiffré et ntfy générique, liens de clic ;
  4. présence de l'app, routage, filtres par machine, sourdine ;
  5. retrait synchronisé, `AttentionSet` (classer, plus tard), activité de plusieurs machines ;
  6. bout en bout, `features.md`.
- **J11d — Android : piloter** (12 tâches, dépôt `nyris-android`) et **J11e — iOS : piloter** (12 tâches, dépôt
  `nyris-ios`), en parallèle, mêmes tâches :
  1. projet, CI, cœur `nyris-link` et protobuf à l'étiquette, thème depuis les jetons ;
  2. clés (Keystore / Secure Enclave), verrou, preuves `auth` et `human` ;
  3. appairage : caméra, collage, lien, confirmation ;
  4. machines : liste, modifier, retirer, états, journal de connexion ;
  5. accueil d'une machine : espaces par projet et groupe ;
  6. agents : liste de toutes les machines, glisser, « Besoin de vous » ;
  7. session terminal : rendu, historique, sélection, touches, rail, en direct, écho prédictif, taille ;
  8. session chat : transcription, cartes, composer (`@`, `/`, photo, appareil photo), puce modèle ;
  9. onglets d'un espace, nouvel onglet, lancer un agent ; gestes humains (accès complet) ;
  10. hors ligne : file de chat et marques, brouillons, derniers messages ;
  11. notifications (UnifiedPush / ntfy) et liens profonds ; réglages, accueil ;
  12. accessibilité, goldens, construction publiée (APK / IPA SideStore), bout en bout.

  **Voies** : un agent par dépôt ; 1–2 d'abord.
- **J11f — Plusieurs machines dans l'app** (12 tâches) :
  1. contrat `hosts.proto` (blocs J11f), capacité `hosts.v1` ;
  2. registre des hôtes et sessions de l'app par tunnel, reconnexion, versions ;
  3. barre de gauche par machine, couleurs, états, instantanés (projets, dispositions) ;
  4. « Exécuter sur », automatique, routage par hôte, `host_offline` ;
  5. palette (`@machine:`), élément « Machines » de la barre d'état ;
  6. nom de machine, pression (`HostPressure`), pastilles ;
  7. taille tenue par un appareil : pilote distant, puce, « Reprendre », « Tout reprendre » ; écho prédictif dans l'app ;
  8. commandes rapides dans le démon, import de `settings.json`, `nyris quick-command` ;
  9. emplacements par hôte, `scripts.initialize`, « Oublier », `nyris project setup…` ;
  10. pilotage de l'interface accordé, bannières ;
  11. fenêtres par projet, liens d'invite `nyris://prompt`, PR de toutes les machines ;
  12. bout en bout, `features.md`.
- **J11g — Android : atelier** (9 tâches) et **J11h — iOS : atelier** (9 tâches), en parallèle, **après J11f et
  J11i**, mêmes tâches :
  1. fichiers (arbre, recherche, aperçu système, édition, envoi, téléchargement) ;
  2. git (changements, indexer, committer, commits) ;
  3. revue et PR (diff, notes, commentaires, vérifications, fusion) ;
  4. nouvel espace et ajout de projet, choix de machine ;
  5. Tâches (détail, édition, vues par appareil, cloner vers, trier avec un agent) ;
  6. historique des sessions, reprendre, confier l'espace ; commandes rapides ;
  7. comptes, usage, crédits de Codex, avertissements du composer ;
  8. MCP, machine (pression, mise à jour d'un démon géré), liens d'invite ;
  9. accessibilité, bout en bout.
- **J11i — Hôtes SSH** (12 tâches) :
  1. contrat (blocs J11i), capacité `ssh.v1` ;
  2. appel `ssh` gardé, maître de connexion, Windows sans multiplexage ;
  3. cibles : ajout, import par lignes `Host` et `ssh -G`, gestion en lot, restauration ;
  4. `nyris askpass`, invites dans l'app et sur le téléphone, empreinte à la première connexion, clé changée ;
  5. installation du démon géré : plateforme, téléchargement vérifié, envoi depuis la machine ;
  6. pont stdio, tunnel SSH dans le démon local, reconnexion au lancement ;
  7. cycle de vie : mettre à jour (handover), revenir, réparer, arrêter, oublier ;
  8. terminal SSH simple ;
  9. ports transférés, « Ouvrir ici » ;
  10. téléchargement et copie entre machines (budget, progression) ;
  11. Remote-SSH des éditeurs ; Réglages > Machines > SSH ; `nyris host …`, `nyris environment` (hôtes gérés) ;
  12. bout en bout, `features.md`.
- **J11j — Fédération et CLI distante** (7 tâches) :
  1. contrat (blocs J11j), capacité `federation.v1`, genre `peer` ;
  2. `worker-start --on`, affectations distantes, courrier `…@<host>`, relève à la reconnexion ;
  3. consentement et vie des travailleurs distants (`unverifiable`, rien sans preuve) ;
  4. délégation vers une machine (`@<modèle>` sur <machine>), activité des autres machines ;
  5. skills sur une autre machine (`install --host`, `copy`), MCP par machine ;
  6. `--host` partout, `nyris host list|name|rm|test`, `agent-context`, guide `nyris-cli`, `nyris-orchestration` ;
  7. bout en bout, `features.md`.
- **J11k — Charge des machines** (7 tâches) :
  1. capacité `load.v1`, réglages ;
  2. plafonds Linux par `systemd-run`, détection cgroup v2 et *lingering* ;
  3. `oom_score_adj` des shells ;
  4. stationnement côté démon ;
  5. hibernation des agents ;
  6. `nyris doctor` ;
  7. bout en bout, `features.md`.
- **J11l — Environnements à recettes** (8 tâches) — **après J11i** :
  1. contrat (blocs J11l), capacité `environments.v1`, lecture d'`environmentRecipes` et de `vmRecipes` ;
  2. pilote `shell` : scripts dans un terminal, sortie JSON, délais ;
  3. confiance des recettes (J3c) ;
  4. jonction : `ssh` ou `exec` par le pont, installation, `scripts.refresh` ;
  5. cycle de vie dans l'interface (états, veille, réveil, destruction, carte d'échec) ;
  6. docteurs `vm recipe doctor`, `vm env doctor` ;
  7. plugin livré Multipass, skill `nyris-per-workspace-env`, `nyris environment create|suspend|resume|destroy` ;
  8. bout en bout, `features.md`.

J11 n'est fini qu'après les douze plans. Total : 12 + 9 + 6 + 12 + 12 + 12 + 9 + 9 + 12 + 7 + 7 + 8 = 115.

## 8. Backlog : ce que J11 déplace

Numéros de `docs/features.md` sur `j3-projets`. Les lignes de T3Code sont conçues d'après leur texte seul (en-tête).

**Orca : machines distantes** :
- l. 563 commandes rapides synchronisées vers le mobile → J11f (démon), J11g, J11h (lanceur).
- l. 564 plafonds des terminaux sous Linux → J11k.
- l. 568 modèle d'hôte et sélecteur → J11f (local, appairé), J11i (SSH), J11l (VM) ; hôtes WSL → **J14**.
- l. 569 cibles SSH (config, clé d'hôte, phrases de passe, MFA, Kerberos, FIDO2, rebonds, réutilisation) → J11i.
- l. 570 invites SSH, récupération, reconnexion au lancement → J11i.
- l. 571 gestion en lot des hôtes SSH → J11i.
- l. 572 serveur géré sur chaque hôte SSH (mettre à jour, revenir, réparer, arrêter, oublier) → J11i.
- l. 573 démon sans fenêtre → J11b (`nyris serve`, le démon de J0 sert seul) ; fournisseurs de navigateur → **J12** ;
  profil servi → **J14** (avec l. 599).
- l. 574 téléchargement de fichiers et dossiers, budget de transfert → J11i.
- l. 575 transfert de ports → J11i.
- l. 576 terminal SSH simple → J11i.
- l. 577 écho prédictif → J11f (app), J11d, J11e (téléphones).
- l. 578 pilotage de Nyris par un hôte (accord, bannière) → J11f ; onglets de navigateur pilotés par un hôte SSH →
  **J12**.
- l. 579 hôtes WSL relayés → **J14**.
- l. 580 fenêtres par projet → J11f.
- l. 581 hôtes WSL → **J14** : J6 et J10 laissaient déjà WSL à J14 ; un pont `wsl.exe -d <distro> -- nyris bridge`
  (§5.20) le rendra simple.
- l. 582 migration des projets `\\wsl.localhost` → **J14**.
- l. 583 aides invitées WSL → **J14**.
- l. 584 dossiers Windows ouverts depuis WSL → **J14**.
- l. 585 serveurs distants : appairage par lien ou code, liste, état → J11a, J11f ; mise à jour → J11i (démons gérés) ;
  mise à jour d'une app de bureau distante → **J14**.
- l. 586 « Partager cette machine » → J11a.
- l. 587 `serve` (adresses, adresse d'appairage, liste LAN et Tailscale, public, supervision, service) → J11b.
- l. 588 détection et diagnostic de Tailscale → J11b.
- l. 589 accord de pilotage du bureau (`--grant-desktop-control`) → J11f.
- l. 590 environnements par recette (créer, suspendre, reprendre, détruire) → J11l ; Vercel Sandbox, Fly, Modal,
  Docker par recettes de l'utilisateur, aucun SDK (§5.24).
- l. 591 pilote `shell` et docteur de recette → J11l.
- l. 592 docteur d'environnement, carte d'échec → J11l.
- l. 593 plugin Multipass → J11l.
- l. 594 instantané de disposition d'un hôte → J11f.
- l. 595 catalogue des projets d'un hôte hors ligne → J11f.
- l. 596 nom de la machine → J11a (montré à l'appairage), J11f (réglage).
- l. 597 routage vers l'hôte d'exécution → J11f.
- l. 598 hôte hors ligne dans la barre de gauche → J11f ; WSL arrêté → **J14**.
- l. 599 profils (racines de données), export et retour → **J14** ; identité et sauvegardes de l'identité du lien →
  J11b (`reset-identity`, `restore`).

**T3Code : environnements** :
- l. 603 plusieurs machines dans une fenêtre, couleurs par machine → J11f.
- l. 604 bascule entre chemins → J11b.
- l. 605 répartition des nouveaux fils → J11f.
- l. 606 environnements liés : lire les fils d'une autre machine → J11f, J11c ; déléguer → J11j ; **poursuivre un fil
  sur une autre machine → J14** (déplacer une session d'agent et son historique entre machines).
- l. 607 relais avec approbation des nouveaux appareils, ajouter une machine sans compte → J11a (confirmation),
  J11b (relais auto-hébergé).
- l. 608 liens invités dans un navigateur → **J14** (surface HTTP pour navigateur, §4).
- l. 609 liens d'invite → J11f (app, macOS), J11g, J11h (téléphones) ; schéma sous Linux et Windows → **J14**.
- l. 610 agents extérieurs : par la CLI d'une machine appairée → J11j ; point MCP OAuth → **J14**.
- l. 611 scripts `t3 thread` → déjà J8 (CLI), J11j (`--host`).
- l. 612 navigateur distant diffusé → **J12**.
- l. 613 client web hébergé et CLI qui sert l'interface web → **J14**.
- l. 614 versions décalées, mettre à jour les serveurs depuis le client, fils qui survivent → J11b, J11i ; canaux Stable
  et Nightly → **J14**.
- l. 615 protection OOM, `doctor` → J11k.

**Orca : apps mobiles** :
- l. 621 appairage LAN, Tailscale, direct (QR, collage, lien, confirmation) → J11a, J11d, J11e.
- l. 622 appairage par le relais en 4G → J11b, J11d, J11e, **sans compte** (relais auto-hébergé, §4).
- l. 623 taille tenue par le téléphone → J11f (bureau), J11d, J11e.
- l. 624 plusieurs hôtes, modifier sans réappairer, OS et nom → J11b (chemins), J11d, J11e.
- l. 625 serveur WebSocket du bureau, jetons d'appareil, révocation → J11a (port 6870, §5.5).
- l. 626 transport relayé, chiffré de bout en bout → J11a (Noise), J11b (relais).
- l. 627–632 agents, espaces, terminal, chat, file hors ligne, onglets → J11d, J11e.
- l. 633 fichiers → J11g, J11h.
- l. 634 git → J11g, J11h.
- l. 635 revue, diff, vérifications de PR → J11g, J11h.
- l. 636 nouvel espace depuis le téléphone → J11g, J11h.
- l. 637 Tâches → J11g, J11h.
- l. 638 lancer un agent, confier un espace → J11d, J11e (lancer), J11g, J11h (confier).
- l. 639 historique et reprise → J11g, J11h.
- l. 640 lanceur de commandes rapides, dans les deux sens → J11f, J11g, J11h.
- l. 641 comptes, usage, crédits de Codex → J11g, J11h.
- l. 642 automatisations → **J13**.
- l. 643 serveurs MCP → J11g, J11h.
- l. 644 bots → **J13**.
- l. 645 discussions de groupe → **J13**.
- l. 646 navigateur sur le téléphone → **J12**.
- l. 647 dictée → **J14**.
- l. 648 audio bidirectionnel → **J14**.
- l. 649 notifications de fin et retrait synchronisé → J11c, J11d, J11e par ntfy et UnifiedPush ; APNs et FCM → **J14**
  (compte Apple, §4).
- l. 650 mises à jour d'un hôte depuis le téléphone → J11g, J11h (démons gérés) ; CLI d'agents et app de bureau →
  **J14**.
- l. 651 réglages → J11d, J11e ; navigateur et voix → **J12**, **J14** avec leurs fonctions.
- l. 652 accueil → J11d, J11e.
- l. 653 « nouvelle version disponible », déménagement de fiche → **J14**.
- l. 654 iPad → **J14**.
- l. 655 coque web mobile poussée par le bureau → **J14**.
- l. 656 client web appairé → **J14**.
- l. 657 modules natifs : retrait de notification et marges des régions réservées → J11d, J11e ; codec gzip remplacé par
  le protobuf binaire ; présence du Play Store → **J14** (avec l. 653).
- l. 658 outils de publication (fastlane) → **J14** ; APK sur les publications GitHub → J11d.

**T3Code : mobile** :
- l. 662 Live Activities, Live Updates → **J14**.
- l. 663 widgets → **J14**.
- l. 664 lecture à voix haute → **J14**.
- l. 665 feuille de partage → **J14**.
- l. 666 raccourcis d'écran d'accueil → **J14**.
- l. 667 simulateur diffusé → **J12**.
- l. 668 aperçu par tunnel, navigateur flottant → **J12**.
- l. 669 revue native, sélection de lignes, commentaires → J11g, J11h.
- l. 670 gestion des PR → J11g, J11h.
- l. 671 tickets (éditer, assignés, étiquettes, vues, commentaires) → J11g, J11h.
- l. 672 chronologie d'exécution de flux et approbations d'étapes → **J13** (avec les automatisations ; *à vérifier au
  plan* : si ce sont les exécutions de GitHub Actions, la vue de lecture va en J11g, J11h).
- l. 673 éditeur de tâches planifiées → **J13**.
- l. 674 graphiques d'usage, alertes du composer → J11g, J11h.
- l. 675 file hors ligne, classer et reporter hors ligne → J11c (démon), J11d, J11e.
- l. 676 gestes de glissement avec annulation → J11d, J11e.
- l. 677 pastille de pression → J11f (démon), J11g, J11h.
- l. 678 approuver les demandes des sous-agents depuis le fil parent → J11d, J11e.
- l. 679 iPad, palette au clavier matériel → **J14**.
- l. 680 appareil photo dans le composer → J11d, J11e.
- l. 681 transcription sur l'appareil → **J14**.
- l. 682 liste des environnements, diagnostic avec identifiants de trace → J11b (traces), J11d, J11e.
- l. 683 approuver un nouvel appareil depuis le téléphone → J11a (preuve humaine), J11d, J11e.
- l. 684 trier depuis le téléphone → J11g, J11h.
- l. 685 liens d'invite et liens profonds → J11g, J11h.
- l. 686 aperçus EPUB, audio, vidéo, CSV, Markdown → J11g, J11h (visionneuses du système).
- l. 687 client entièrement natif partageant le runtime → J11d, J11e : les apps sont natives et partagent
  `nyris-link` ; la référence de T3Code n'a pas été lue (absente de `.refs`).

**Orca : cloud** :
- l. 691 relais (directeur, cellules) → **remplacé** par `nyris-relay` (J11b), une instance sans état.
- l. 692 bord Cloudflare et entrée du relais → **remplacé** par `nyris-relay` (J11b) : rien d'hébergé par Nyris.
- l. 693 courtier de baux du relais → **remplacé** : sans cellules ni Terraform, rien à départager (J11b).
- l. 694 passerelle de notifications (APNs, FCM, Postgres) → **remplacée** par ntfy et UnifiedPush (J11c) ; APNs →
  **J14**.
- l. 695 réveil des connecteurs → **J13** (avec les connecteurs).
- l. 696 contrats du relais, des notifications et des connecteurs → J11a (`link.proto`), J11b (`relay.proto`), J11c ;
  base Postgres : aucune (le démon et SQLite) ; connecteurs → **J13**.
- l. 697 comptes `login.onorca.dev` et console → remplacés par l'appairage (J11a), sans compte ; artefacts
  `share.onorca.dev` → **J14** (avec l. 455) ; déploiement des notifications → J11c ; service de connecteurs →
  **J13**.

**Reportés vers J11 par les specs précédentes** :
- J2 : l. 111 synchronisation des commandes rapides → J11f (§5.17) ; l. 116 plafonds sous Linux → J11k.
- J3 : l. 134 emplacements par hôte → J11f (§5.18) ; l. 136 « Exécuter sur » → J11f ; « Oublier » un espace distant →
  J11f ; `environmentRecipes` → J11l ; `scripts.initialize` → J11f ; `scripts.refresh` → J11l.
- J4 : hôtes dans la palette, connexions dans la barre d'état → J11f ; stationnement côté démon → J11k ; destination
  « Mobile » du rail → J11a (« Appareils »).
- J5 : l. 156 URL transférées → J11i (§5.20) ; l. 242 PR entre environnements et vues par appareil → J11f, J11g, J11h.
- J6 : l. 256 détection sur hôtes distants → J11i (WSL → **J14**) ; l. 263 hibernation → J11k ; l. 338 présence →
  J11c ; l. 339 filtres par machine → J11c ; l. 356 pression → J11f ; notifications « app fermée » par ntfy → J11c.
- J7 : chat sur les téléphones par le même flux → J11d, J11e.
- J8 : l. 426 skills vers un hôte → J11j ; l. 427 skill `nyris-per-workspace-env` → J11l ; l. 428 `skills share` →
  **J14** ; l. 429 skills entre machines → J11j ; l. 434 contribution `vmRecipes` → J11l ; l. 446 `serve` (avec
  `reset-identity`, `restore`, `service`) → J11b ; l. 447 `pair` → J11a ; l. 448 `auth` → J11a (appairage, aucun
  compte) ; l. 454 `skills share` → **J14** ; l. 455 `artifacts` → **J14** ; l. 456 `host` → J11j, J11i ; l. 457
  `environment` → J11i (hôtes gérés), J11l (recettes) ; l. 458 `mcp list --host` → J11j, `connect|env|exec` →
  **J14** (ils lancent un serveur MCP avec un environnement enregistré, qui attend le coffre de secrets) ; l. 460
  `vm … doctor` → J11l ; l. 473 `project setups…` → J11f ; l. 495 `--environment`, `--pairing-code` → J11a.
- J9 : l. 513 routage WSL de ripgrep → **J14** ; l. 518 Remote-SSH → J11i ; l. 522 copie entre hôtes → J11i ; l. 526
  appareils par SSH → **J12** (avec les émulateurs).
- J10 : l. 541 travailleurs sur un serveur appairé → J11j ; l. 544 travailleurs fédérés → J11j ; l. 402 délégation
  vers une machine → J11j ; l. 395 activité synchronisée entre appareils → J11c.

**Non repris d'Orca** (aucune ligne de `docs/features.md`) : le jeton d'appareil choisi par le client lors de
l'échange de ticket (Nyris enregistre une clé publique, aucun jeton) ; le cadrage maison `secretbox` et AES-GCM ;
`ORCA_INSTANCE_ID` devient `NYRIS_INSTANCE_ID` ; l'écoute sur toutes les interfaces de `--mobile-pairing` ; la phrase
de passe SSH gardée en mémoire.

### Écarts relevés dans les specs précédentes

- **Architecture §6 et §8** : « WebSocket dans TLS (`tokio-tungstenite` + `rustls`), clés épinglées » ; J11 chiffre par
  Noise sur un WebSocket sans TLS, et garde `rustls` (épinglé) pour le relais seulement (§4). L'enveloppe, le tramage,
  16 Mio et les portées par méthode ne changent pas.
- **Architecture §13** : « chaque téléphone enregistre une clé publique Ed25519 » et le commentaire de `Device.public_key`
  et de `devices.public_key` (J0) : P-256, pour le Secure Enclave et le Keystore (§5.2). « X25519 + HKDF sur la
  transcription » : tenu par Noise `NK`. Le jeton à usage unique de ~5 min dans un paramètre de requête : tenu (`psk`).
- **J0 `DeviceProof`** : `signature` signe `nyris-device-proof/v1\0auth\0<empreinte de la poignée de main>` ; le champ
  ne change pas.
- **Architecture §5** : le démon « écoute un socket local », le réseau « en J11 » ; J11 ajoute l'écoute fermée par
  défaut et liée à des adresses explicites (§5.5).
- **J2c1** gardait les commandes rapides globales dans `settings.json` de l'app : elles passent dans le démon (§5.17) ;
  le plan J2c1 n'a rien à refaire, J11f importe.
- **J9 §8** envoyait « le routage WSL » à J11 : il va en J14, comme J6 et J10 (§8, l. 513, 581).
- **J8 §8** prévoyait `skills share`, `artifacts` et le partage « servi par Nyris sur le LAN ou Tailscale » en J11 : ils
  vont en J14 avec le client web (§4) ; `mcp connect|env|exec` aussi.
- **J10 §5.15** nomme `curl` « exception » pour Linear et Jira : J11c la réutilise pour ntfy et UnifiedPush, sans
  nouveau client HTTP.
- **J10** rendait `placement_unsupported` pour `--on` : J11j le sert quand `federation.v1` est là.
- **Architecture §12-13** : notifications « par ntfy » ; sous Android, J11c passe par UnifiedPush avec ntfy comme
  distributeur, pour chiffrer le contenu.

## 9. Décisions prises par Claude (à relire)

Chaque décision porte son coût si elle est fausse.

1. Décision : **Noise `NK` (session) et `NKpsk0` (appairage) par `snow`, dans un crate `nyris-link` partagé par le
   démon, la CLI et les deux apps (UniFFI) ; l'appareil prouve son identité par une signature P-256 de l'empreinte de la
   poignée de main** — pourquoi : un protocole revu, une seule implémentation, des clés non exportables sur les
   téléphones. *Coût* : Rust dans la construction des apps ; un audit de `nyris-link` pèse sur trois plateformes.
2. Décision : **TLS seulement vers le relais, avec une clé épinglée, sans autorité de certification** — pourquoi : Noise
   chiffre déjà ; TLS cache la route au réseau. *Coût* : un relais derrière un mandataire TLS qui termine le chiffrement
   ne marche pas.
3. Décision : **écoute fermée par défaut, adresses explicites (Tailscale d'abord), jamais `0.0.0.0` ni `::` sans
   `--bind-any`, adresses publiques refusées sans `--allow-public`, port 6870** — pourquoi : règle du propriétaire ;
   cohabitation avec Orca sur 6768. *Coût* : un réseau local qui change d'adresse demande 30 s avant la nouvelle
   écoute.
4. Décision : **une offre d'appairage à usage unique, 5 min, en mémoire, brûlée après 5 échecs, et confirmée sur l'hôte
   par un code à 6 chiffres (ou sur un téléphone appairé avec preuve humaine)** — pourquoi : un QR qui fuit ne suffit
   pas. *Coût* : un geste de plus à chaque appairage, et appairer seul une machine sans écran exige `nyris pair` dans
   un terminal.
5. Décision : **un appareil distant n'a que `read` ou `control` ; `admin` reste local ; une table méthode → portée
   exhaustive** — pourquoi : l'exposition, l'identité et les offres se règlent sur la machine. *Coût* : changer le
   partage exige d'être devant la machine (ou en SSH).
6. Décision : **dire que `control` donne le pouvoir de l'utilisateur (un terminal est un shell) ; la sécurité tient aux
   clés, au verrou, à la révocation, à l'exposition fermée et au journal** — pourquoi : promettre une frontière qui
   n'existe pas serait pire. *Coût* : un téléphone volé et déverrouillé pendant la fenêtre de 5 min a la main jusqu'à
   sa révocation.
7. Décision : **les gestes humains de J8 et J10 à distance : téléphone par biométrie et clé humaine sur un défi lié à
   l'action ; app distante seulement si le tunnel vient de l'exécutable de l'app (processus pair) ; CLI distante et
   pairs jamais (sortie 3), `--yes` sans effet** — pourquoi : un agent d'une autre machine est un agent. *Coût* : un
   script lancé à distance par l'utilisateur lui-même ne peut pas lancer d'accès complet ; il passe par l'app ou le
   téléphone. Le genre `desktop` d'un ordinateur reste une garde d'interface : un programme local qui lit la clé de
   machine (fichier 0600) ou lance `nyris bridge --kind desktop` par `ssh` le contourne, jusqu'à la clé matérielle de
   J14.
8. Décision : **les réponses ordinaires (« Oui » une fois, « Non », `ApprovalAnswer`, portes `--human`) sans biométrie
   depuis un appareil humain** — pourquoi : c'est l'usage quotidien du propriétaire au téléphone. *Coût* : un
   téléphone ouvert répond à une permission sans nouvelle vérification ; le verrou de 5 min reste la barrière.
9. Décision : **clés P-256 partout, signatures par `ring` ; clé d'hôte et clé de machine en fichiers 0600** —
   pourquoi : Secure Enclave et Keystore ; `ring` est au lock ; règle du jeton local de J0. *Coût* : le coffre du
   système (et le Secure Enclave du Mac) attend J14.
10. Décision : **le démon local porte tous les transports ; l'app et la CLI ouvrent des tunnels** — pourquoi : un seul
    porteur de clés, et la garde du genre humain se vérifie là. *Coût* : un saut local de plus.
11. Décision : **relais auto-hébergé `nyris-relay`, sans état, routes à secret, et Tailscale conseillé pour la 4G** —
    pourquoi : aucun backend hébergé (architecture §2) ; le propriétaire pilote en 4G aujourd'hui. *Coût* : sans
    Tailscale ni VPS, le téléphone ne joint la machine que sur le même réseau.
12. Décision : **course des chemins (directs à 250 ms, relais à 1,5 s), retour au direct après 3 sondes et 30 s ;
    une requête en vol n'est jamais renvoyée** — pourquoi : architecture §13. *Coût* : un « résultat inconnu » de temps
    en temps après une bascule.
13. Décision : **rejeu : cinq gardes nommées, dont des identifiants clients dédoublonnés pour la seule file hors ligne
    (chat, marques)** — pourquoi : un message rejoué ne doit rien faire deux fois. *Coût* : la saisie de terminal ne
    se met jamais en file.
14. Décision : **limites fixes : 10 poignées de main par minute et par adresse, 120 en tout, 1 Kio avant
    authentification, 100 requêtes/s par appareil, 8 sessions par appareil** — pourquoi : chaque poignée de main coûte
    un Diffie-Hellman. *Coût* : un usage hors norme (beaucoup d'onglets sur un téléphone) peut toucher la limite ;
    les valeurs sont des constantes à ajuster au plan.
15. Décision : **révocation immédiate (sessions fermées en ≤ 1 s, route de l'appareil retirée du relais ; une route par
    appareil), pierres tombales, expiration à 180 jours** — pourquoi : un appareil perdu se coupe tout de suite. *Coût* : un téléphone oublié 6 mois doit se
    réappairer.
16. Décision : **notifications : UnifiedPush chiffré sous Android, ntfy générique sous iOS, envoyées par l'appel `curl`
    gardé, seulement quand aucune app de bureau n'est présente** — pourquoi : pas d'APNs sans compte Apple, pas de client
    HTTP. *Coût* : sous iOS, une notification ne se retire pas seule et son texte reste vague sans réglage.
17. Décision : **SSH par le `ssh` du système, `nyris askpass`, pont stdio, aucune écoute sur l'hôte, démon téléchargé
    par l'hôte et vérifié contre des sommes compilées** — pourquoi : toute la config OpenSSH gratuitement. *Coût* :
    sous Windows, pas de multiplexage ; un hôte sans accès à GitHub passe par « Envoyer depuis cette machine ».
18. Décision : **aucune phrase de passe SSH gardée par Nyris ; réutilisation par `ControlPersist` et `ssh-agent`** —
    pourquoi : aucun secret avant le coffre de J14. *Coût* : sous Windows, la phrase de passe se retape à chaque
    nouvelle connexion sans `ssh-agent`.
19. Décision : **apps natives Kotlin et Swift dans leurs dépôts, cœur `nyris-link` par UniFFI, protobuf natif** —
    pourquoi : architecture §1 et §6 ; pas de JavaScript. *Coût* : deux interfaces à écrire et tenir.
20. Décision : **la taille du terminal suit le téléphone qui pilote, avec la puce « Reprendre » et un retour à 3 s** —
    pourquoi : forme d'Orca, que le propriétaire connaît. *Coût* : un agent qui écrit pendant que le téléphone pilote
    produit des lignes étroites sur le bureau.
21. Décision : **les commandes rapides globales passent de `settings.json` au démon, importées une fois** — pourquoi :
    le démon possède l'état. *Coût* : un `settings.json` modifié à la main après l'import n'est plus lu.
22. Décision : **WSL entier en J14** — pourquoi : J6 et J10 l'y mettaient ; le propriétaire est sur Mac. *Coût* : un
    utilisateur Windows attend J14 pour WSL.
23. Décision : **aucune surface HTTP pour navigateur en J11 : liens invités, partages, artefacts, client web et point
    MCP OAuth en J14** — pourquoi : une seule conception sécurisée pour toutes ces pages. *Coût* : `skills share` et
    `artifacts` attendent J14.
24. Décision : **fédération : un tunnel `peer` sans geste humain ; le courrier distant revient par le tunnel de la
    machine du coordinateur, gardé si elle est hors ligne** — pourquoi : le travailleur n'a pas toujours de chemin
    vers le coordinateur. *Coût* : un coordinateur hors ligne reçoit son courrier en retard.
25. Décision : **plafonds Linux par `systemd-run --user --scope`, désactivés par défaut ; shells à `oom_score_adj`
    300** — pourquoi : forme d'Orca ; le pty-host ne change pas. *Coût* : sans *lingering* ni cgroup v2, pas de
    plafond (signalé).
26. Décision : **stationnement des émulateurs côté démon à 15 min, hibernation des agents désactivée par défaut** —
    pourquoi : serveurs à beaucoup d'agents. *Coût* : un terminal stationné prend jusqu'à 150 ms à revenir.
27. Décision : **environnements par recettes de scripts, joints par `ssh` ou une commande d'exécution, jamais par une
    offre d'appairage automatique ; recettes sous la confiance de J3c** — pourquoi : pas de SDK de cloud ; une recette
    ne contourne pas la confirmation d'appairage. *Coût* : chaque fournisseur demande une recette écrite.
28. Décision : **pilotage de l'interface par un autre hôte ou appareil désactivé par défaut, accordé localement,
    bannière visible** — pourquoi : règle d'Orca. *Coût* : un geste dans Réglages avant qu'un agent distant puisse
    ouvrir un onglet ici.
29. Décision : **une seule migration pour tout J11, posée par J11a ; numéros à la suite de J10** — pourquoi : plans
    parallèles. *Coût* : J11a porte des tables que d'autres plans remplissent plus tard.
30. Décision : **ordre J11a → (J11b ∥ J11c) → (J11d ∥ J11e) → (J11f ∥ J11i) → (J11g ∥ J11h) → (J11j ∥ J11k) →
    J11l** — pourquoi : le téléphone pilote ses agents dès la fin de J11e ; l'atelier mobile vient après les contrats de
    J11f et J11i qu'il utilise. *Coût* : les machines multiples sur le bureau et SSH arrivent après le pilotage mobile,
    et l'atelier mobile après eux.
