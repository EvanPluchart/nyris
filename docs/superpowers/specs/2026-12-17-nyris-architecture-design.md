# Nyris : conception d'ensemble

- **Date** : 2026-12-17
- **Statut** : validé par le propriétaire le 2026-12-17
- **Backlog** : `docs/features.md` (580 cases, jalons J0 à J14)
- **Recherches** : `docs/research/2026-12-17-stack-rust.md` et `docs/research/2026-12-17-orca-demon-relay.md`

## 1. Intention

Nyris est un ADE (environnement de développement piloté par des agents) natif et multiplateforme : projets et
worktrees dans une sidebar, terminaux, agents de code (Claude Code, Codex, etc.) en mode terminal et en mode chat,
git avec un graphe de qualité GitKraken, skills, CLI, limites d'usage.

Le propriétaire utilise Orca (Electron) tous les jours et l'aime. Le problème est Electron : poids, mémoire,
réactivité. Nyris reprend Orca et les bonnes idées de T3Code (tous deux sous MIT) en Rust avec GPUI.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs**
- Parité complète avec Orca, plus les idées T3Code retenues dans le backlog. Pas de v1 réduite : l'app sort quand
  elle est complète, même si cela prend un an.
- Desktop macOS, Linux, Windows depuis une seule base de code.
- Télécommande mobile plus tard : Android (Kotlin, Play Store) et iOS (Swift, source AltStore Classic / SideStore).
  Les agents tournent toujours sur le PC.
- Design, UI et ergonomie très soignés : thèmes clair et sombre propres, raccourcis entièrement modifiables, logo.
- Dépôt public sous MIT à terme (privé pour l'instant).

**Non-objectifs**
- Faire tourner des agents sur le téléphone.
- Un backend hébergé payant (comptes, relay managé, passerelle de push). Remplacés par LAN, Tailscale, un relay
  auto-hébergeable optionnel et ntfy.
- Un éditeur de code complet type VS Code. L'éditeur sert à lire, relire et retoucher (J9), pas à remplacer un IDE.

**Anti-objectifs** (échec même si « ça marche »)
- Une app qui rame : la fluidité est la raison d'être du projet. Cible : 120 fps sur le défilement du terminal et du
  graphe git, démarrage à froid de la fenêtre en moins de 500 ms.
- Des terminaux qui meurent à la fermeture de l'app ou à une mise à jour.
- Un protocole qu'il faut casser le jour où le mobile arrive.
- Une interface générique « faite par une IA ».

## 3. Contraintes

- **Licence MIT** : toute dépendance doit être MIT, Apache-2.0, BSD ou équivalent. Le code GPL (crate `terminal` de
  Zed, terminaux GPUI sous GPL) se lit, ne se copie pas. Le code repris d'Orca et de T3Code garde sa mention MIT dans
  `THIRD_PARTY_NOTICES.md`.
- **Pas de compte Apple Developer** (99 $/an) pour l'instant. Conséquences en section 12.
- **Machine du propriétaire** : builds locaux avec `nice -n 10 cargo build -j 3`, un seul serveur ou watcher à la fois.
- **Claude Code et le Claude Agent SDK sont propriétaires** : Nyris lance ce que l'utilisateur a installé, ne les
  embarque jamais.
- **Git doit être installé** sur la machine : Nyris n'embarque pas de binaire git (GPL).

## 4. Approches considérées

**A. Démon séparé dès le départ (retenue par le propriétaire le 2026-12-15).** Un démon Rust porte tout l'état et les
processus ; l'app GPUI, le CLI et les apps mobiles sont des clients d'un même protocole. Les terminaux survivent à
l'interface, le CLI et le mobile arrivent sans refonte. Coût : poser le protocole avant le premier écran.

**B. Tout dans l'app GPUI, serveur plus tard.** Premier écran plus rapide, mais le CLI (prévu) impose le découpage de
toute façon : on referait l'architecture avant la fin. Écartée.

**C. Partir d'un fork de Zed.** Terminal et chat ACP déjà faits en GPUI, mais l'éditeur est GPL : incompatible avec MIT.
Écartée.

## 5. Architecture des processus

```
nyris-app (GPUI)  ─┐
nyris (CLI)       ─┼─ socket local ──► nyris-daemon ──► nyris-pty-host ──► shells, agents TUI
apps mobiles      ─┘  (plus tard :        │  état SQLite, git, sessions ACP,
                      WebSocket chiffré)   │  émulateur VT, limites d'usage
                                           └──► agents ACP (claude-agent-acp, codex-acp, …)
```

- **`nyris-pty-host`** : tout petit processus qui ne détient que les PTY (descripteurs, ConPTY, waitpid, job objects)
  et sait se faire reprendre par un nouveau démon (handover). Il ne change presque jamais. C'est ce qui permet aux
  shells de survivre à une mise à jour du démon. Repris d'Orca `native/orca-terminal-host` (modules `unix_pty.rs`,
  `windows_conpty.rs`, `process_inspect.rs`, `server.rs`). *Mon choix* : l'alternative, accepter que les shells
  redémarrent à chaque mise à jour, contredit l'anti-objectif « terminaux qui meurent ».
- **`nyris-daemon`** : propriétaire de tout l'état durable et de tous les processus enfants. Tourne après la
  fermeture de l'app ; se retire seul quand plus rien ne tourne. Lancé par l'app ou le CLI s'il n'est pas là.
- **`nyris-app`** : client GPUI sans état durable propre (hors préférences d'affichage locales comme la taille de
  fenêtre). Ce que voit l'utilisateur vient du démon.
- **`nyris`** (CLI) : client du même protocole, pour l'humain et pour les agents (équivalent de `orca`).

**Plusieurs démons, plusieurs machines** (*mon choix*, imposé par la parité avec Orca qui installe `orcad` sur les
hôtes SSH, WSL et VM) : un même `nyris-daemon` tourne sur chaque machine qui exécute des projets. L'app est un client
multi-connexions dès J0 (une connexion par démon, même si J0 n'en ouvre qu'une). Chaque démon a un identifiant
d'hôte stable ; tous les identifiants (projets, worktrees, sessions, terminaux) sont des UUIDv7 et s'adressent par
`(hôte, id)`. L'authentification entre l'app et un démon distant réutilise le modèle « appareil » (section 6).

**Cycle de vie du démon** (*mon choix*, pour que le téléphone joigne le PC app fermée) : le démon démarre à
l'ouverture de session, comme service utilisateur (agent launchd sur macOS, unité systemd `--user` sur Linux,
tâche planifiée à l'ouverture de session sur Windows), désactivable dans les réglages. Sans service installé, l'app
et le CLI le lancent à la demande. Il ne s'arrête plus seul quand il est installé en service.

**Cohabitation avec Orca** (*mon choix*, le propriétaire garde Orca pendant le développement) : Nyris ne retire
jamais une entrée de configuration qu'il n'a pas écrite. Ses hooks dans `~/.claude/settings.json` et les configs des
autres agents s'ajoutent à ceux d'Orca, marqués comme appartenant à Nyris. Le CLI s'appelle `nyris`, aucun conflit
avec `orca`. Un import des projets, réglages et raccourcis d'Orca est ajouté au backlog (J3 et J1).

**Règles d'exploitation reprises des cicatrices d'Orca** (détail dans `docs/research/2026-12-17-orca-demon-relay.md`) :
1. Seul le processus qui publie le socket peut le remplacer, et seulement après avoir prouvé l'ancien mort. Personne
   ne supprime un nom qu'il n'a pas créé ; jamais d'`unlink` à l'arrêt ni dans un `Drop`.
2. « Je ne sais pas » n'est pas « mort » : seuls `refused` et `missing` prouvent la mort ; timeout et `EPERM`
   font reculer.
3. Publication par `link` exclusif puis `rename` ; jamais `unlink` puis `link` ; pas de balayeur de nettoyage.
4. Noms de socket, jeton et pid versionnés par protocole ; vérifier propriétaire et mode 0700 du dossier avant de
   se connecter.
5. Ne jamais tuer un processus trouvé par son nom ou son chemin.
6. macOS : le démon tourne depuis une copie stable lancée par launchd. Windows : depuis `%LOCALAPPDATA%`.

## 6. Protocole (`nyris-protocol`)

- **Format** : protobuf. Rust via `prost`, Kotlin via Square Wire, Swift via swift-protobuf. Les `.proto` vivent dans
  `proto/` de ce dépôt ; les dépôts mobiles les récupèrent à un tag donné et génèrent leurs clients. Raisons : octets
  bruts pour la sortie des terminaux sans échappement, évolution compatible par numéros de champ, `oneof` qui devient
  sealed class en Kotlin et enum en Swift.
- **Enveloppe** : `Envelope { oneof { Hello, Request, Response, Event, StreamData } }`, avec identifiant de requête et
  identifiant de flux. Trames préfixées par leur longueur (u32), taille max fixée (16 MiB).
- **Poignée de main** : `Hello { protocol_version, capabilities[], client_kind, auth }`. Le démon répond avec sa version
  et ses capacités. Chaque changement de protocole ajoute un champ ou une capacité ; une ligne de capacités publiée ne
  change plus. Les clients ignorent les événements inconnus.
- **Transport** : socket local via `interprocess` (Unix socket, named pipe Windows) maintenant ; WebSocket dans TLS
  (`tokio-tungstenite` + `rustls`) au jalon J11. Même enveloppe et même tramage sur les deux.
- **Authentification dès J0** : jeton local (fichier 0600) pour l'app et le CLI. Le modèle « appareil » existe dès le
  départ dans le schéma (identifiant, clé publique Ed25519, portées autorisées, révocation) même si seul le desktop
  s'en sert avant J11. Chaque méthode déclare la portée qu'elle exige, vérifiée côté démon.
- **Terminaux** : flux binaires avec numéro de séquence. Contre-pression par session : au-delà d'un seuil, le démon met
  en pause la lecture du PTY (le shell attend, rien n'est perdu). Seul un flux d'observation peut perdre des octets,
  avec un événement explicite `DataGap`.
- **Reconnexion** : à l'attache, le démon renvoie un instantané (écran, historique, curseur, modes, cwd, titre,
  séquence) puis le direct à partir de la séquence suivante.
- **Tests de contrat** : scénarios enregistrés (fichiers « golden ») rejoués côté Rust, puis côté Kotlin et Swift
  quand les apps mobiles existent (modèle : `mobile/rpc-foundation/goldens` d'Orca).

## 7. Données

- SQLite via `rusqlite` (SQLite embarqué), une base par installation, migrations versionnées numérotées, écrites par le
  démon seul. *Mon choix* : pas d'event sourcing à la T3Code au départ ; on l'ajoute si l'historique des tours d'agent
  l'exige (J7).
- Historique des terminaux : journal binaire en ajout seul plus points de reprise, pour restaurer l'affichage après un
  redémarrage de la machine (modèle : journal `OCKL` d'Orca).
- Aucun secret en clair dans SQLite : jetons d'API et identifiants dans le trousseau de l'OS.

## 8. Briques techniques

| Brique | Choix | Version | Licence |
|---|---|---|---|
| UI | `gpui` + `gpui_platform`, épinglés avec `=` | 0.3.0 | Apache-2.0 |
| Composants | `gpui-kit` (dock, onglets, thèmes, palette, listes virtualisées, éditeur, arbre, diff) | 1.0.0 | Apache-2.0 |
| Pont tokio ↔ GPUI | `gpui_tokio` de Zed, copié (~80 lignes) | — | Apache-2.0 |
| Émulateur terminal | `alacritty_terminal` (démon et rendu) | 0.26.0 | Apache-2.0 |
| PTY | code d'Orca repris dans `nyris-pty-host` | — | MIT |
| Agents (chat) | `agent-client-protocol` ; adaptateurs `@agentclientprotocol/claude-agent-acp`, `@agentclientprotocol/codex-acp` lancés à l'exécution | 5.9.0 | Apache-2.0 |
| Git | `gix` pour les lectures (graphe, statut, diff, worktrees) ; CLI `git` pour les écritures (rebase, cherry-pick, stash, checkout, push) | 0.91.0 | MIT/Apache |
| IPC | `interprocess` | 2.4.11 | 0BSD/Apache |
| Données | `rusqlite` (bundled) | 0.44.0 | MIT |
| Async | `tokio` | 1.54.2 | MIT |
| Relay (J11) | `rustls` avec clés épinglées à l'appairage | 0.23.49 | Apache/ISC/MIT |

Contraintes qui en découlent :
- `gpui-kit` épingle GPUI exactement : on monte de version GPUI quand `gpui-kit` le fait.
- `rust-toolchain.toml` épingle la version stable courante de Rust.
- `alacritty_terminal` ne sait pas resérialiser l'écran en séquences ANSI (ce qu'Orca obtient de xterm). L'instantané
  de reconnexion est donc un format à nous (grille de cellules + attributs) défini dans le protocole. Risque principal
  de J2.

## 9. Organisation du dépôt

```
nyris/
  Cargo.toml              workspace
  rust-toolchain.toml
  proto/                  .proto du protocole (source de vérité pour Rust, Kotlin, Swift)
  crates/
    nyris-protocol/       types générés, tramage, poignée de main
    nyris-daemon/         binaire du démon
    nyris-pty-host/       binaire PTY (code Orca repris)
    nyris-app/            binaire GPUI
    nyris-cli/            binaire `nyris`
    nyris-ui/             design system : tokens, thèmes, composants maison au-dessus de gpui-kit
  docs/
  THIRD_PARTY_NOTICES.md
  LICENSE                 MIT
```
On ajoute une crate quand du code est partagé par deux binaires, pas avant.

## 10. Design, thèmes, raccourcis (J1)

- **Démarche** : direction artistique et maquettes des écrans principaux (sidebar, terminal, chat, git graph,
  réglages) validées par le propriétaire avant d'être codées. Logo et icône d'app pour les 3 OS dans la foulée.
- **Tokens** dans `nyris-ui` : couleurs sémantiques, typographie, espacements, rayons, ombres, durées. Les composants
  `gpui-kit` sont habillés par ces tokens ; composants maison seulement là où `gpui-kit` ne suffit pas (terminal,
  graphe git).
- **Thèmes** : sombre et clair conçus ensemble, conformes WCAG AA, suivi du thème système, thèmes utilisateur en
  fichiers (format à définir en J1, import de thèmes de terminal en J2).
- **Raccourcis** : actions GPUI nommées, keymap par défaut par OS, `keybindings.json` utilisateur avec contextes
  (`when`) rechargé à chaud, éditeur de raccourcis avec détection de conflits, palette de commandes.
- **Accessibilité** : AccessKit via GPUI (rôles, libellés, navigation clavier) dès les premiers composants.

## 11. Jalon J0 : définition de « fini »

1. `cargo build` produit `nyris-app`, `nyris-daemon`, `nyris-pty-host` et `nyris` sur macOS, Linux (Wayland et X11)
   et Windows, en CI GitHub Actions, avec binaires téléchargeables.
2. Lancer `nyris-app` ouvre une fenêtre GPUI qui démarre le démon s'il est absent, se connecte, et affiche sa version,
   celle du démon et l'état de la connexion.
3. `nyris status` (CLI) affiche la même chose. `nyris daemon stop` l'arrête proprement.
4. Le démon applique les règles de publication du socket (section 5) ; un test couvre « deux démons démarrent en même
   temps » et « un démon mort laisse un socket orphelin ».
5. Poignée de main versionnée avec capacités et jeton local ; un client à mauvais jeton est refusé (test).
6. Le schéma « appareil » existe dans SQLite et dans le protocole, sans interface.
7. Logs locaux du démon et de l'app dans le dossier de données de l'OS.

Pas de terminal en J0 : `nyris-pty-host` démarre et répond à un ping ; les PTY arrivent en J2.

## 12. Distribution et signature

- **macOS sans Developer ID** : l'app n'est pas notarisée. À l'installation, l'utilisateur doit l'autoriser
  manuellement (Réglages > Confidentialité et sécurité > Ouvrir quand même). Avec une signature ad hoc, chaque mise
  à jour change l'identité de l'app : les autorisations macOS (accès aux dossiers, accessibilité pour le computer use)
  sont redemandées à chaque version. Acceptable pour un usage personnel ; gênant pour une diffusion publique.
- **Windows sans certificat de signature** : avertissement SmartScreen au premier lancement.
- **Linux** : AppImage, `.deb`, `.rpm`, sans contrainte de signature.
- Décision reportée à J14 : payer ou non le compte Apple et un certificat Windows avant la sortie publique.

## 13. Relay et mobile (J11, cadré dès maintenant)

- Appairage par QR code : point d'accès, clé publique X25519 du desktop (épinglée), jeton à usage unique de
  ~5 minutes, passé en paramètre de requête (les intents caméra Android perdent le fragment).
- Chaque téléphone enregistre ensuite sa propre clé Ed25519 ; révocable depuis le desktop.
- Chiffrement de bout en bout identique en direct et via relay : X25519 + HKDF sur la transcription de la poignée de
  main. Le relay ne voit que des trames chiffrées.
- Direct d'abord (LAN, Tailscale). Relay optionnel : un petit binaire auto-hébergeable qui ne fait que relayer. Retour
  du relay vers le direct après plusieurs sondes directes plus rapides et un délai minimum.
- Notifications : le démon publie sur ntfy (Android et iOS).
- Reconnexion mobile : pas de budget de tentatives qui abandonne, reconnexion au retour au premier plan, détection
  rapide des sockets à moitié ouverts, jamais de rejeu automatique d'une mutation.

## 14. Statut des agents (J6, cadré dès maintenant)

Mécanisme d'Orca repris : Nyris installe des hooks dans la configuration de chaque CLI d'agent (pour Claude :
`UserPromptSubmit`, `PreToolUse`, `PermissionRequest`, `Stop`, etc.). Chaque terminal reçoit des variables
d'environnement qui nomment son panneau et le point d'accès des hooks. Le hook envoie l'événement au démon (socket
local), ou l'écrit dans un dossier d'attente si le démon est absent. Le démon en déduit `working | blocked | waiting |
done` par panneau. Repli : séquence OSC de statut dans la sortie du terminal, puis titre de fenêtre.

## 15. Tests et qualité

- Tests unitaires et d'intégration Rust par crate ; tests du protocole par scénarios enregistrés.
- Tests d'interface avec les fenêtres headless de `gpui-kit` (entrées clavier et souris, focus, accessibilité).
- CI sur les 3 OS à chaque push. En local : `nice -n 10`, `-j 3`.
- Mesures de performance suivies dès J2 (débit du terminal, défilement) et J5 (graphe sur un dépôt de 100k+ commits).

## 16. Navigateur intégré (J12)

Décision du propriétaire (2026-12-17) : **webview du système** dans Nyris (WKWebView sur macOS, WebView2 sur Windows,
WebKitGTK sur Linux) pour l'aperçu et les pages courantes. Pour ce qui exige Chromium (outils de développement,
extensions, import de cookies, gestionnaire de mots de passe), Nyris pilote le Chrome installé de l'utilisateur via
le protocole DevTools. Pas de Chromium embarqué (CEF) : il ramènerait le poids d'Electron.

## 17. Plateformes de test

Décision du propriétaire (2026-12-17) : **macOS d'abord**. Chaque jalon est validé à la main sur macOS. Linux et
Windows sont couverts par la CI (compilation et tests à chaque push) et essayés en machines virtuelles avant la
sortie. La CI tourne sur les runners GitHub, gratuits sans limite pour un dépôt public : le dépôt passera public dès
que les runners macOS et Windows deviennent nécessaires.

## 18. Règles de tri du backlog

- Les cases taguées `[cloud]` sont remplacées par un équivalent local ou auto-hébergeable, ou abandonnées ; le
  propriétaire tranche au début du jalon concerné. Télémétrie hébergée (PostHog), partage d'artefacts et envoi de
  diagnostics vers un service : abandonnés (*mon choix*, pas de backend).
- Les cases taguées `[undocumented]` sont faites, avec un repli propre quand l'endpoint casse.
- Langues : français et anglais à la sortie ; les 11 langues d'Orca ne bloquent pas la sortie (*mon choix*).
- Le reste du backlog est la condition de sortie publique.

## 19. Agents en mode chat et Node.js

Les adaptateurs ACP sont des paquets npm lancés à l'exécution. Nyris utilise le Node.js de l'utilisateur s'il est
présent, sinon télécharge un Node géré dans son dossier de données au premier usage (comme Orca). *Mon choix* :
case ajoutée au backlog J7.

## 19 bis. Reprise du travail (décision du 2026-12-18)

Le propriétaire veut retrouver son travail où il l'a laissé, sessions d'agents comprises, comme dans Orca. C'est le ressenti premier de Nyris.

- Fermeture ou mise à jour de l'app : rien ne s'arrête, le démon garde terminaux et agents vivants ; l'app se reconnecte et réaffiche tout.
- Redémarrage de la machine ou du démon : projets, onglets, splits et historique des terminaux sont restaurés, puis **chaque agent est relancé automatiquement** sur sa session (commande de reprise propre à chaque CLI), sans clic. Les identifiants de session sont captés par les hooks (§14) pendant que l'agent tourne.
- L'app s'ouvre directement sur le dernier état : pas d'écran d'accueil.
- La reprise est une condition d'acceptation de J2 (terminaux), J4 (disposition) et J6 (agents), pas un jalon séparé.

## 20. Laissé au constructeur

- Découpage interne des modules du démon, noms exacts des messages protobuf, format du fichier de logs.
- Choix des crates utilitaires (`tracing`, `clap`, `thiserror`, etc.) tant que leur licence est compatible.
- Organisation des workflows CI.

## 21. Risques

1. **Sérialisation de l'écran avec `alacritty_terminal`** (J2) : à prototyper tôt. Repli : `libghostty-vt`
   (MIT/Apache, jeune, demande Zig).
2. **GPUI pré-1.0** : l'API casse entre versions, et `gpui-kit` dicte notre version.
3. **Endpoints de limites d'usage non documentés** (Anthropic, OpenAI) : peuvent casser sans prévenir.
4. **Ampleur** : 580 cases. L'ordre des jalons garde une app utilisable par le propriétaire dès J4 (terminal +
   projets + onglets), même si la sortie publique attend J14.
