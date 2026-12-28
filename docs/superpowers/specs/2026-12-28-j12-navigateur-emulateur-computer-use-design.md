# J12 — Navigateur intégré, émulateur, computer use : conception

Date : 2026-12-28. **Remplace** `2026-12-24-j12-navigateur-emulateur-computer-use-design.md` et ses quatorze plans
`2026-12-24-j12{a..n}-*.md`, qui restent dans le dépôt comme trace et ne se construisent plus (bandeau en tête de
l'ancienne spec). Ce qui change, en bref :
- **numéros fixés par le coordinateur** (§3, §7) au lieu de « suivent J11, arrêtés par J12a » : `Request` 320–359,
  `Response` 155–169, `Event` 55–60, `AppCommand` 35–37, migration `0017`, champs de messages partagés au bloc +20 ;
  ce budget serré impose des requêtes à `oneof` imbriqué par domaine (Ruling R1) ;
- **les lignes de la section J12 de `docs/features.md` restent en J12** : import des cookies, de l'historique et des
  extensions, gestionnaire de mots de passe, DPAPI, que l'ancienne spec envoyait en J14 (Ruling R2) ; un plan neuf,
  **J12e**, les porte ; les plans suivants sont re-lettrés (§7) ;
- **ancrage dans le code de `main`** (J0 à J5 fusionnés) et des branches J6 (`j6a` poussée) ; noms des modules et
  fichiers vérifiés (« Code lu ») ;
- **direction visuelle « Atelier »** appliquée : l'ambre n'est jamais la couleur d'un agent, d'une bordure de computer
  use ni d'une carte d'accord (Ruling R40) ;
- **décodage H.264 par Media Foundation sous Windows** plutôt qu'`openh264` (Ruling R33) ;
- chaque décision au format `Ruling: <décision> — <pourquoi> — <coût si faux>`, numérotée `R<n>` et relevée au §9 ;
  ce qui demande vraiment le propriétaire est au §10, avec une recommandation, sans bloquer.

Spec parente : `2026-12-17-nyris-architecture-design.md` (§1 Electron comme problème, §3 licences et outils du système,
§4 démon propriétaire de l'état et app client mince, §6 trames de 16 Mio et capacités, §7 aucun secret en clair, §12
signature ad hoc et autorisations macOS redemandées à chaque version, §16 **navigateur intégré : webview du système
pour l'aperçu, Chrome installé piloté par le protocole DevTools, pas de CEF**, §17 macOS d'abord). Specs voisines et
leurs reports vers J12 :
- J2 §8 : ouvrir un lien du terminal dans le navigateur de Nyris ; onglets navigateur du terminal flottant ;
- J3 §8 : onglets navigateur d'un espace en veille ; noms d'hôte `localhost` par worktree (l. 157) ;
- J4 §4, §8 : sorte d'onglet navigateur (feuille `view`), omnibox du nouvel onglet, outils (Recharger, DevTools),
  disposition `floating` (l. 173, 175) ;
- J5 §5.15, §5.17, §8 : icônes de projet par favicon et avatar (l. 155, aucun client HTTP avant J12), panneau Ports
  « Ouvrir dans le navigateur intégré », aperçu HTML du diff (l. 210) ;
- J6 §5.3 : `NYRIS_TERMINAL_ID`, `NYRIS_AGENT_TOKEN` (empreinte seule gardée, `agents/token.rs` de `j6a`) ;
- J7 §5.7 (aucun Node dans l'app), §8 : visuels en ligne, MCP Apps, aperçus de liens, outil d'artefact (l. 374–376,
  384, 411, 412) ;
- J8 §4 (profil `process` réservé), §5.2 (codes de sortie, test humain, terminaux marqués), §5.4 (relais `AppCommand`,
  garde du focus), §5.12, §5.13, §8 : `computer`, `emulator`, commandes du navigateur (l. 485, 488–491), plugins qui
  s'exécutent (l. 434, 435, 437, 459), skills servies par MCP (l. 431), skills `computer-use` et `emulator` ;
- J9 §5.2 (garde de chemin, `FileRead { raw }`, 10 Mio), §8 : HTML, Mermaid, PDF, audio, vidéo, EPUB, Jupyter, HEIC,
  export HTML → PDF, schémas JSON, éditeurs et grammaires de plugin, navigateur par défaut, enregistrements et
  préréglages, SnapShot (l. 506, 514, 516, 517, 521, 526–530) ;
- J10 §5.9 (récapitulatif du consentement), §5.15 (appel `curl` gardé, seule sortie réseau du démon) ;
- J11 §5.9 (portées), §5.10 (gestes humains à distance, preuve humaine du téléphone), §5.19 (pilotage par un autre
  hôte), §5.20 (hôtes SSH), §8 (l. 573, 578, 612, 646, 651, 667, 668, 716).

Les specs J10 et J11 sont réécrites en parallèle de celle-ci ; J12 ne s'appuie que sur ce que leurs versions du
2026-12-24 promettent et que le §3 nomme (appel `curl` gardé, lien chiffré, hôtes SSH, portées, preuve humaine). Si
leur réécriture change un de ces noms, le plan J12 concerné le relève à sa tâche 1 (règle des tables de numéros).

**Code lu** (branche `main` à `788e0d1`, et `origin/j6a`) :
- protocole : `proto/nyris/v1/{daemon,project,terminal,worktree,git,forge,upkeep,pty_host}.proto` ; `Request` finit
  à 84, `Response` à 44, `Event` à 13 sur `main` ; capacités par constantes `CAP_*` de
  `crates/nyris-protocol/src/lib.rs` (`CAP_UPKEEP = "workspace.upkeep.v1"` est la dernière) ; tables des plans J6 à
  J9 (« Libre après J9 » de `2026-12-24-j9a-socle-fichiers.md`, « Libre après J8 » de `2026-12-24-j8a-socle-cli.md`)
  pour les champs des messages partagés ;
- démon : `crates/nyris-daemon/src/server.rs` (aiguillage des `Method::*`, requêtes longues hors de la boucle de
  lecture), `db/` (un module par domaine), `migrations/0001…0010_*.sql`, `upkeep/ports/{scan,attribute,identity}.rs`
  (ports à l'écoute rattachés à un espace, J5e), `projects/` (réglages du projet, confiance), `detached.rs`
  (processus durables) ; sur `j6a` : `agents/{token,foreground,hooks,state}.rs`, `migrations/0011_agents.sql` ;
- app : `view_slot.rs` (fabrique des vues par sorte, `kind_label`, `view_title`, emplacement d'une sorte inconnue),
  `terminal/hyperlink.rs` (`open(uri, cx)` → `cx.open_url`, menu du lien, `find_urls`), `ports_panel.rs`
  (« Ouvrir dans le navigateur » = `cx.open_url(&url_of(p))`), `floating.rs`, `parking.rs` (stationnement J4),
  `keymap/`, `commands.rs`, `menus.rs`, `palette/`, `right_bar.rs`, `status_bar.rs`, `settings_window/` ;
  `nyris-ui/src/{tokens,zoom}.rs` (`TAB_TONES` à 9 tons, `zoom::scaled`) ;
- `Cargo.toml` (gpui `=0.3.0`, gpui-kit 1.0.0, tokio 1.54, rusqlite 0.44, prost 0.14) et `Cargo.lock` : déjà au lock
  `raw-window-handle` 0.6.2, `image` 0.25.10, `zune-jpeg` 0.5.17, `objc2` 0.6.5, `objc2-foundation` et
  `objc2-app-kit` 0.3.2, `core-graphics` 0.24.0, `security-framework` 3.7.0, `windows` 0.61.3 et 0.62.2,
  `windows-capture` 1.5.0, `atspi` 0.29.0, `zbus` 5.19.0 et 6.6.0, `x11rb` 0.13.2, `aes` 0.9.4, `cbc` 0.2.1,
  `pbkdf2` 0.13.0, `hmac` 0.13.0, `sha2` 0.11.3, `url` 2.5.9, `base64` 0.22.1, `notify` 9.0.0 ;
- l'ancienne spec J12 (sa revue de constructibilité, citée par elle, n'est pas dans le dépôt) : ce qu'elle établit sur
  gpui 0.3.0 (`NativeView` sous macOS seulement, composé **sous** GPUI, `reserve_action` ;
  `surface()` sur un `CVPixelBuffer` ; `Window::drop_image`) et sur les licences est repris ici et **revérifié au plan** (les sources de gpui 0.3.0 ne sont pas sur la machine de rédaction) ;
- Orca, commit `aa011193` (MIT, « Copyright (c) 2026 Lovecast Inc. »), clone hors du dépôt : `src/main/browser`
  (`backends`, `cdp`, `cookies/{chromium,sources,agent-approval}`, `import/{import-browser-data,
  browser-history-import,browser-extensions-import}.ts`, `extensions/{web-store,installation}`, `identity`,
  `routing`, `webauthn`, `downloads`), `src/main/browser-passwords` (`browser-password-vault-file.ts` : index scellé et
  un scellé par mot de passe ; `browser-password-reauth.ts` : Touch ID valable 5 min, aucune clé libérée ;
  `browser-password-csv-import.ts`, `browser-password-chromium-import.ts`), `src/main/windows-dpapi`
  (`chromium-local-state-key.ts` : `os_crypt.encrypted_key` préfixé `DPAPI`), `browser/cookies/sources/
  browser-cookie-decryption.ts` (valeurs `v10`/`v11` seulement ; les cookies chiffrés « app-bound » (`v20`) sont
  comptés en échec, jamais déchiffrés), `src/main/emulator`, `src/main/computer`, `src/main/macos-permissions`,
  `native/{computer-use-macos,computer-use-windows,computer-use-linux,provider-exec,journal-file-lock,
  keyboard-layout-macos,macos-history-swipe,menu-bar-macos,windows-security}` (listes et en-têtes),
  `src/renderer/src/components/setup-guide` ;
- **T3Code n'est pas cloné** : ses lignes (l. 411, 412, 526–530, 612, 667, 668) sont conçues d'après
  `docs/features.md` et l'ancienne spec.

**Relecture de constructibilité** (2026-12-28, sous-agent neuf, 38 points Q1–Q38) : toutes ses réponses sont
intégrées dans cette version ; les points qui changent le découpage sont au §7 (R57, R58).

Aucun code GPL lu (crates GPL de Zed, Kitty, Ghostty). Aucune donnée d'Orca, d'agent ni de navigateur lue sur la
machine, aucun profil de navigateur, aucun identifiant ; aucun Chrome, `simctl`, `adb` ni `idb` lancé.

**Mode de décision.** Le propriétaire est absent et a délégué : chaque choix part de ses habitudes. Il vient d'Orca,
dont il utilise tous les jours le navigateur intégré, que ses agents pilotent par la skill `orca-cli` pour ouvrir,
tester et capturer le serveur de développement de leur worktree ; `orca computer` pour les fenêtres que rien d'autre
n'atteint ; un worktree par tâche, plusieurs agents Claude et Codex en parallèle ; Mac au clavier AZERTY ; apps
mobiles Nyris en construction (J11), donc un simulateur et un émulateur à côté des agents. De T3Code on garde les
visuels vérifiés dans un Chromium sans tête, les MCP Apps confirmées, le navigateur diffusé par le serveur. Le dépôt
est public : aucun chemin, compte, site, appareil ni réglage du propriétaire n'apparaît ici.

## 1. Intention

- **Un navigateur par espace, partagé avec les agents.** Le serveur de développement d'un worktree s'ouvre dans un
  onglet à côté du terminal ; l'agent de l'espace lit la page, clique, remplit, capture, lit la console et le réseau
  **sur le même onglet** que l'humain regarde. L'humain pointe un élément (Design Mode) et l'agent reçoit son HTML,
  son CSS et une image.
- **Un navigateur qui ne livre rien de l'humain aux agents.** Le profil « Agents » démarre vide. L'humain peut importer
  ses cookies, son historique, ses extensions et ses mots de passe dans **un profil à lui**, que les agents ne pilotent
  qu'avec son accord ; jamais le profil réel de son navigateur n'est ouvert ni piloté.
- **Tout voir sans quitter Nyris.** HTML, Mermaid, PDF, audio, vidéo, EPUB, carnets Jupyter, visuels des agents, MCP
  Apps et panneaux de plugin s'affichent dans une vue isolée, sans réseau.
- **Les apps natives et les téléphones, quand rien d'autre ne suffit.** Un agent lit l'arbre d'accessibilité d'une app
  que l'humain lui a ouverte et y agit en arrière-plan ; un simulateur iOS ou un émulateur Android tourne dans un
  panneau à côté de l'agent.
- **Rien sans consentement.** Ni une app, ni un profil connecté, ni le premier plan, ni un mot de passe ne s'obtiennent
  par un agent : seul un geste humain les ouvre (J8 §5.2), et un coupe-circuit arrête tout.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs.** À la fin de J12 :
1. le **moteur** : Chrome, Chromium, Edge ou Brave installé, lancé par le démon dans des profils à Nyris, piloté par
   le protocole DevTools (CDP) sur un tube ; profils isolés, identité, onglets par espace, historique, règles d'accès,
   téléchargements (l. 708, 709) ;
2. l'**onglet navigateur** dans l'app : image diffusée, saisie, barre, omnibox, zoom, recherche, outils (Console,
   Réseau, Éléments), émulation d'appareil, fenêtre Chrome détachée (DevTools complets, Web Store, panneau latéral
   d'extension, clés USB), routage des liens, terminal flottant, noms d'hôte `localhost` par espace, geste
   d'historique (l. 157, 173, 175, 703, 704, 708, 709, 713, 717, 729) ;
3. l'**automatisation par les agents** : `nyris browser …` sur toutes les commandes d'Orca, instantanés à références,
   curseur de l'agent, consentement par profil (l. 489–491, 715) ;
4. le **Design Mode**, les annotations, les enregistrements et les préréglages de fenêtre (l. 528, 714) ;
5. les **données du navigateur réel**, par geste humain seulement : import des cookies (Chrome, Edge, Vivaldi, Brave,
   Chromium), de l'historique et de la liste des extensions ; DPAPI sous Windows ; gestionnaire de mots de passe
   intégré (proposition d'enregistrement, coffres, import Chromium et CSV) ; extensions du Web Store et clés d'accès
   USB dans un profil (l. 709–712, 730) ;
6. la **vue d'aperçu** isolée et les **visionneuses** : HTML, Mermaid, PDF, audio, vidéo, EPUB, HEIC, carnets
   Jupyter, aperçu HTML du diff, export HTML → PDF, Nyris navigateur par défaut (l. 210, 514, 516, 521, 527, 530) ;
7. le **HTML des agents** dans le chat : visuels, outil d'artefact, MCP Apps (l. 374, 375, 384, 411, 412) ;
8. les **plugins qui s'exécutent** : profil `process`, workers, panneaux isolés, événements, crochets, barre d'état,
   réglages, éditeurs personnalisés, grammaires neuves, outils de développement (l. 434, 435, 437, 459, 517) ;
9. la **pile réseau** : un seul appel gardé pour les icônes de projet, les aperçus de liens, les schémas JSON et les
   skills servies par MCP (l. 155, 376, 431, 506) ;
10. le **computer use** sous macOS, Windows et Linux : arbre d'accessibilité, actions en arrière-plan, captures,
    permissions et surveillance de TCC, SnapShot, guide de mise en place (l. 485, 529, 720–723, 727) ;
11. les **émulateurs** : simulateur iOS et émulateur Android dans un panneau, baux par espace, `nyris emulator …`
    (l. 488, 526, 719) ;
12. le **distant et le mobile** : navigateur d'un espace distant, navigation par un hôte SSH, onglets pilotés par un
    hôte, navigateur et simulateur diffusés sur le téléphone (l. 573, 578, 612, 646, 651, 667, 668, 716) ;
13. chaque autre ligne de la section J12 de `docs/features.md` (l. 701–732) livrée, cochée comme déjà livrée, ou
    reportée **en écrivant la ligne de report dans la section du jalon qui la reçoit** (§8).

**Non-objectifs** (rien n'est abandonné ; hors de J12, avec leur jalon et la ligne de report écrite par J12) :
- partager une page en artefact (l. 718, `[cloud]`) : hors v1 tant qu'aucun service n'est choisi (§10 Q5) ;
- noyaux Jupyter (exécuter des cellules) → J14 (« Reporté de J12 ») ;
- Nyris navigateur par défaut **sous Windows** (registre, installateur), icône de barre des menus, état des
  notifications macOS, planification de ShipIt, lanceur de la CLI Windows, notifications Windows, badge du lanceur
  Linux, verrou de journal → J14, avec l'installateur et les mises à jour ;
- accès complet au disque (Full Disk Access) → J13, avec le connecteur iMessage qui en a besoin ;
- entrées de synthèse du computer use sous Wayland (portail RemoteDesktop, `libei`) → J14 (Ruling R30).

**Anti-objectifs** :
- un agent qui lit le profil réel d'un navigateur du propriétaire, ou qui déclenche un import ;
- un Chrome lancé sur le dossier de données par défaut d'un navigateur, ou un Chrome déjà ouvert auquel Nyris
  s'attache ;
- un port de débogage TCP ouvert sur la machine ;
- un mot de passe du coffre lu, rempli ou rendu à la demande d'un agent ; un mot de passe dans un journal, la base,
  une trame d'événement ou un fichier en clair ;
- un agent qui agit sur une app que l'humain n'a pas ouverte au computer use, qui s'en ouvre une lui-même, ou qui
  pilote Nyris, ses aides, un navigateur, un gestionnaire de mots de passe, un terminal ou les réglages du système ;
- le pointeur ou le clavier de l'humain pris sans accord pour cette app, ou pendant qu'il s'en sert ;
- un fichier téléchargé ouvert ou lancé tout seul ; un fichier hors de l'espace envoyé à une page par un agent ;
- une vue d'aperçu, un visuel d'agent, une MCP App ou un panneau de plugin qui charge une ressource du réseau, lit un
  fichier par `file://` ou navigue ailleurs ;
- une requête réseau faite automatiquement vers une URL écrite par un agent ;
- un accès réseau du démon hors de l'appel gardé ; une adresse privée, de boucle ou de métadonnées atteinte par un
  aperçu de lien, un favicon ou un schéma ;
- un texte de page, d'app ou d'appareil passé à un agent sans l'encadré « Contenu non fiable » (J5) ;
- un binaire tiers téléchargé à l'exécution, ou livré sans empreinte vérifiée ;
- un symbole privé du système appelé par Nyris ;
- un plugin qui exécute du code dans l'app ou le démon ;
- un crate GPL ; du code GPL lu ou repris ; un Chromium embarqué ; une bibliothèque LGPL liée statiquement.

## 3. Contraintes

- **Numéros du protocole et migration**, fixés par le coordinateur ; J12 n'en sort pas. Table complète et découpage
  entre plans au §7.

  | Ressource | Bloc de J12 |
  |---|---|
  | `Request` (`oneof method` de `daemon.proto`) | 320–359 |
  | `Response` (`oneof result`) | 155–169 |
  | `Event` (`oneof kind`) | 55–60 |
  | `AppCommand` (`cli.proto`, J8a) | 35–37 |
  | Migration | `0017_browser.sql`, une seule pour tout J12, posée par J12a |
  | Champs ajoutés à un message partagé | premier numéro libre après J9 (+20), 10 au plus : `ProjectSettings` 43–52, `ProjectSettingsSet` 32–41, `Status` 32–41, `Error` 26–35 (seuls messages partagés que J12 touche) |
  | Fichiers neufs | `browser.proto`, `preview.proto`, `worker.proto`, `net.proto`, `computer.proto`, `emulator.proto` |

    Les numéros « libres après J9 » viennent des tables des plans J8a et J9a (`ProjectSettings` 23, `ProjectSettingsSet`
  12, `Status` 12, `Error` 6 ; `ProjectSettings` 20 et `ProjectSettingsSet` 9 sont déjà pris par `forge_remote` (J5d),
  J9b se décale en 21–22 et 10–11 : réconciliation du 2026-12-28) ; le bloc de J12 est ce numéro + 20 à + 29. La table du coordinateur n'est pas un
  fichier du dépôt : elle vient de la commande de ce jalon et s'impose aux plans du 2026-12-24. **Les numéros des
  plans J11 du 2026-12-24 (`Request` jusqu'à 369, `Response` jusqu'à 175, `Event` jusqu'à 66) et de l'ancien J14a
  (`AppCommand` 30–41) sont caducs** ; leurs réécritures se rangent dans les blocs que le coordinateur leur donne. La
  tâche 1 de J12a vérifie par `grep` sur `proto/nyris/v1/*.proto` qu'aucun numéro du bloc J12 n'est pris, et s'arrête
  au premier recoupement en le signalant.
- **Protocole additif**, derrière une capacité par sous-plan du démon (§7) : `browser.v1`, `browser.view.v1`,
  `browser.agent.v1`, `browser.design.v1`, `browser.data.v1`, `preview.v1`, `chat.html.v1`, `plugin.process.v1`,
  `net.v1`, `computer.v1`, `emulator.v1`, `browser.remote.v1`. Constantes `CAP_*` dans
  `crates/nyris-protocol/src/lib.rs`, comme `CAP_UPKEEP`. Sans la capacité, l'app masque la page et la CLI refuse avec
  la phrase de J8a (« Ce démon ne gère pas <capacité> … »).
- **Dépendances de jalons.** J12 suppose fusionnés J6a (jeton d'agent), J7a et J7d (chat, pièces jointes), J8a à J8e
  (CLI, `AppCommand`, test humain, classement de l'appelant, skills, MCP, plugins), J9a à J9d (garde de chemin,
  ouverture de fichiers, aperçu Markdown), J10 (appel `curl` gardé) et J11 en entier : tout J12 démarre après la fusion de J11. Aucun de ces
  plans n'est fusionné à la date de cette spec : chaque plan J12 le dit dans son en-tête et sa tâche 1 relève les noms
  réels.
- **Outils du système**, comme `git`, `gh` et `curl` (architecture §3) : un navigateur Chromium installé, `xcrun
  simctl` (Xcode), `idb` et `idb_companion` (facultatifs), `adb` et `emulator` du SDK Android, `ffmpeg` (facultatif),
  `hyprctl`, `swaymsg`, `grim` (Linux, facultatifs). Nyris n'installe aucun d'eux ; le guide de mise en place (§5.21)
  dit lequel manque.
- **Crates neufs, nommés** (licence vérifiée sur le registre au plan ; version arrêtée au plan ; aucune autre entrée) :
  - vue d'aperçu (app) : `objc2-web-kit` (Zlib OR Apache-2.0 OR MIT) sous macOS ; `wry` (Apache-2.0 OR MIT) et
    `webview2-com` (MIT) sous Windows ; rien sous Linux (Ruling R21) ;
  - aide de computer use (macOS) : `objc2-application-services`, `objc2-screen-capture-kit`, `objc2-video-toolbox`
    (Zlib OR Apache-2.0 OR MIT) ; `CGEventPostToPid` et `CGPreflightPostEventAccess` par `objc2-core-graphics` ;
    Carbon (`TISCopyCurrentKeyboardLayoutInputSource`, `UCKeyTranslate`, `RegisterEventHotKey`) par un bloc `extern`
    écrit à la main ;
  - mots de passe : `objc2-local-authentication` (Zlib OR Apache-2.0 OR MIT, Touch ID), `aes-gcm` (Apache-2.0 OR MIT,
    coffre et cookies `v10` de Windows), `sha1` (Apache-2.0 OR MIT, PBKDF2 des cookies Chromium sous macOS et Linux) ;
    `aes`, `cbc`, `pbkdf2`, `hmac`, `security-framework` sont déjà au lock et entrent en dépendance directe à la même
    version ;
  - `openh264` et `openh264-sys2` (BSD-2-Clause, compilés depuis les sources) **sous Linux seulement** (Ruling R33,
    §10 Q2) ;
  - `jsonschema` (MIT) **avec `default-features = false`** (sinon il tire un client HTTP et une lecture de fichiers) ;
  - features `Win32_UI_Accessibility`, `Win32_UI_Input_KeyboardAndMouse`, `Win32_Security_Cryptography`,
        `Win32_Media_MediaFoundation`, `Win32_System_Com`, `Win32_System_Variant`, `Win32_System_Ole`,
    `Win32_System_DataExchange`, `Win32_System_Threading`, `Win32_System_Pipes`, `Win32_Security`,
    `Win32_UI_WindowsAndMessaging`, `Win32_Graphics_Gdi`, `Foundation`, `Win32_System_WinRT` (Windows Hello), `Win32_Security_WinTrust` (Authenticode ;
    `windows-sys` 0.61 suffit pour elle et pour `CreateProcessW`), `Security_Credentials_UI` du crate `windows`
    **0.62.2** (celui de gpui, au lock) pris en dépendance directe (le workspace n'a que `windows-sys`, qui n'a ni COM ni
    WinRT) ; `atspi`, `zbus`, `x11rb` (feature `xtest`), `ashpd` (MIT, portails GlobalShortcuts et capture) et `oo7`
    (MIT, Secret Service), déjà au lock ;  - `objc2-foundation` 0.3.2 et `block2` 0.6.2, au lock, en dépendance directe de l'app (signatures
    d'`objc2-web-kit`) ;
  - `objc2-core-media` (Zlib OR Apache-2.0 OR MIT ; `CMVideoFormatDescription`, `CMSampleBuffer` pour VideoToolbox) ;
  - `syntect` (MIT, `default-features = false`, features `parsing`, `regex-fancy`, `yaml-load`, `plist-load` ; pas
    d'oniguruma) pour les grammaires de plugin : **gpui-component n'en a pas**, il n'a que tree-sitter.
    Aucun client CDP tout fait (du JSON sur un tube, écrit avec `serde_json`), aucun client HTTP (§5.16), aucune
  bibliothèque LGPL ; s'il en fallait une, elle serait liée dynamiquement et signalée ici, ce qui n'est pas le cas.
  Une entrée de plus est relevée dans le plan qui la prend, licence comprise, et ajoutée ici par amendement.
- **Ressources livrées** (créditées dans `THIRD_PARTY_NOTICES.md`, SHA-256 vérifié au build, jamais téléchargées à
  l'exécution) : `mermaid` (MIT), `epub.js` (BSD-2-Clause), `JSZip` (pris sous MIT, licence double MIT ou GPLv3) dans
  la vue d'aperçu ; `scrcpy-server` (Apache-2.0, fichier NOTICE joint) pour Android. Les notices listent ce que ces
  paquets embarquent, produits depuis le `package.json` verrouillé, pas de mémoire ; un paquet embarqué de licence non
  compatible est retiré du paquet livré (`mermaid` est livré **sans** `@mermaid-js/layout-elk`, dont `elkjs` est sous
  EPL-2.0 ; `dompurify` pris sous Apache-2.0). Les fichiers JavaScript sont vendus dans le dépôt
  (`crates/nyris-app/assets/preview/`, manifeste de SHA-256), jamais tirés par npm au build. Le chargeur du SDK
  WebView2 (licence Microsoft) est crédité.
- **Pas de JavaScript dans l'app ni dans le démon.** Le JavaScript ne tourne que dans un moteur web (Chrome, vue
  d'aperçu). Les workers de plugin sont des processus à part.
- **Sortie de la CLI** : règles de J8 (objets nus, codes 0, 1, 2, 3, 124). Tout consentement demandé par un agent
  sort avec 3.
- **Secrets** (architecture §7) : aucun mot de passe, cookie, en-tête d'autorisation, valeur saisie ni clé dans un
  journal (`tracing`), la base, une trame d'événement, un rapport de plantage ou le dépôt ; les tests utilisent des
  valeurs factices nommées `factice-…`. Le `Debug` que prost génère écrit tous les champs : J12a étend le `skip_debug`
  de `crates/nyris-protocol/build.rs` (déjà posé pour `ProjectClone`) à `BrowserInput`, `BrowserAct`, `BrowserData`,
  `BrowserDataResult`, `ComputerAct`, `HelperRequest`, `EmulatorAct`, `ChatHtml`, `PluginWorker`, `NetRequest`, avec un
  `Debug` écrit à la main qui masque les valeurs ; chaque plan qui ajoute un message porteur de valeur l'y ajoute
  (test `debug_never_prints_values` par message).
- **Licences.** Valeurs et règles d'Orca créditées dans `THIRD_PARTY_NOTICES.md` (formes des commandes `tab`,
  `snapshot` à références `@eN`, `--expect-url`, `computer`, `emulator`, raccourcis système refusés, bornes des skills
  MCP, Memory Saver à 4 h, routage des liens, préréglages d'appareils, validité de 5 min de la réauthentification).
- **Machine du propriétaire.** Au plus deux agents lourds pendant la construction ; un seul Chrome de test à la fois
  (`--test-threads=1` pour ces tests) ; les tests qui lancent Chrome, un simulateur ou un émulateur sont derrière la
  feature `live-engines`, en CI et à la main, pas en local par défaut.
- **Atelier.** Graphite `#0e0f11`, barre latérale `#121316`, accent ambre `#e0a458` réservé au focus, au non-lu, à un
  setup en cours et à la ligne de dépôt ; dense, clavier d'abord, textes en français, toute taille par
  `zoom::scaled` (§5.28).

## 4. Approches considérées

**Quel moteur web.** Une app GPUI ne peut pas embarquer Chromium comme Electron.

| | Pour | Contre |
|---|---|---|
| A. Vue web du système (`wry` : WKWebView, WebView2, WebKitGTK) | légère, native ; lecteur d'écran | aucun protocole d'automatisation sous WebKit (événements JavaScript `isTrusted` faux, ni console ni réseau sans injection, pas d'émulation d'appareil) ; trois moteurs ; WebKitGTK exige GTK et ne s'accroche pas à une surface Wayland |
| B. CEF | Chromium complet dans la fenêtre | ~200 Mio par OS, le poids qu'on fuit ; boucle de messages à marier à GPUI ; écarté par l'architecture §16 |
| **C. Chrome installé, piloté par CDP, dans un profil à Nyris** | le vrai Chromium à jour, rien à livrer ; tout ce qu'Orca expose aux agents passe par CDP ; marche sans l'app, sur un hôte distant, sous Wayland | un Chromium doit être installé ; image diffusée |
| D. Servo | Rust, MPL-2.0 | compatibilité incomplète, pas d'outils de développement |

Ruling R3: **deux moteurs aux rôles séparés : Chrome piloté par CDP pour toute page web (l'onglet navigateur, partagé
par l'humain et les agents), la vue web du système pour l'aperçu de contenu local sans réseau** — un agent ne pilote
pas WebKit avec des entrées de confiance, et le propriétaire veut que ses agents voient la page qu'il regarde ; la vue
du système lit le mieux un PDF ou une vidéo — si faux : l'aperçu passe aussi par Chrome (le chemin Linux, R21, existe
déjà), une vue native de moins.

**Comment l'image de Chrome arrive dans un panneau.**

| | Pour | Contre |
|---|---|---|
| Fenêtre Chrome collée au-dessus du panneau | rendu natif | suit mal le panneau (Spaces, plein écran), vole le focus, impossible sous Wayland |
| Fenêtre hors écran recopiée | rendu complet | Chrome freine les fenêtres cachées ; une fenêtre peut surgir |
| **Chrome sans tête, `Page.startScreencast`, entrées par `Input.dispatch*`** | aucune fenêtre ; GPUI dessine tout (palette et menus par-dessus) ; raccourcis de Nyris intacts ; même voie vers un hôte distant et le téléphone | images JPEG (décodage) ; `<select>`, sélecteurs et dialogues refaits en natif ; pas de son ; le lecteur d'écran ne lit pas l'image |

Ruling R4: **diffusion d'images d'un Chrome sans tête ; « Ouvrir dans une fenêtre Chrome » relance le profil avec une
fenêtre quand il faut le Chrome entier (DevTools complets, Web Store, panneau latéral, clé USB, son)** — seule voie
sur les trois OS sans fenêtre étrangère ni empilement cassé — si faux : la latence de l'image gêne le travail courant
et il faut une fenêtre collée par OS, refaite dans J12b seulement.

**Par où Nyris parle à Chrome.** `--remote-debugging-port` ouvre un port TCP que tout processus local, et toute page
par rebond DNS, peut joindre. Ruling R5: **tube seulement (`--remote-debugging-pipe` ; sous Windows
`--remote-debugging-io-pipes=<in>,<out>` avec deux poignées héritées, seules dans la liste
`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`), jamais de port, jamais d'attache à un Chrome déjà ouvert** — seul le démon, qui
tient le tube, pilote le navigateur des agents — si faux (tube refusé par un Chrome à venir) : `browser_missing` sur
cet OS jusqu'à un correctif, aucun repli par port.

**Données du navigateur réel** (l. 709–712, 730).

| | Pour | Contre |
|---|---|---|
| Aucun import (ancienne spec : tout en J14) | rien du profil réel n'est lu | lignes de la section J12 renvoyées hors de J12 alors que J14 est réécrit en parallèle : risque de ligne orpheline ; le propriétaire se reconnecte à chaque site |
| Import dans le profil « Agents » (Orca : dans la partition courante) | l'agent est connecté partout dès le premier jour | un agent lit alors les cookies importés (`cookie get`, `eval`) |
| **Import par geste humain seulement, dans un profil choisi par l'humain, qui naît `ask` ; mots de passe dans un coffre de Nyris, remplis par l'humain, jamais dans un profil `allow`** | les lignes J12 restent en J12 ; le profil importé n'est piloté qu'avec une carte par session d'agent | lire « Chrome Safe Storage » (macOS) ou la clé DPAPI (Windows) demande une invite du système ; un coffre à garder |

Ruling R2: **l'import (cookies, historique, extensions, mots de passe), DPAPI et le gestionnaire de mots de passe sont
en J12 (plan J12e), derrière un geste humain, vers un profil `ask` ou `deny` ; jamais vers un profil `allow`** — ces
lignes sont dans la section J12 et « on ne sort pas la v1 avec des features en moins » ; la règle « l'agent ne reçoit
rien de l'humain sans accord » tient par le profil `ask` — si faux (le propriétaire voulait ses cookies dans
« Agents ») : un réglage de plus sur la cible de l'import, et la carte de profil le prévient.

**Coffre des mots de passe.**

| | Pour | Contre |
|---|---|---|
| Un élément du trousseau du système par mot de passe | aucune cryptographie à nous | le démon, signé ad hoc, change de signature à chaque version : une invite du trousseau par élément après chaque mise à jour |
| **Une clé maîtresse dans le magasin du système (`keyring-core` de J10e : Trousseau macOS, Gestionnaire d'identifiants Windows, Secret Service Linux), un fichier coffre chiffré par AES-256-GCM, index et chaque mot de passe scellés à part (forme d'Orca)** | une seule invite par version ; un remplissage ne descelle qu'un mot de passe | `aes-gcm` à ajouter ; une clé à faire tourner |

Ruling R6: **clé maîtresse dans le magasin du système, coffre chiffré par Nyris, un scellé par entrée** — une invite
par mise à jour plutôt qu'une par mot de passe ; la forme d'Orca a fait ses preuves — si faux (le coffre de J14 en
fait un autre) : J14 reprend `daemon::secrets` et migre le fichier, une tâche.

**Computer use : où vit le code natif.**

| | Pour | Contre |
|---|---|---|
| Dans le démon | un processus de moins | les accords TCC suivent le processus responsable ; le démon change à chaque version (signature ad hoc), donc tout serait redemandé ; et les processus des terminaux hériteraient des accords |
| Aides en Swift, PowerShell, Python (Orca) | éprouvées | trois langages ; scripts = surface d'injection |
| **Une aide Rust par OS, `nyris-computer` ; sous macOS dans son paquet `Nyris Computer Use.app`, lancé par LaunchServices** | l'accord TCC tient à l'aide seule ; un langage ; crates au lock | un binaire de plus ; avec une signature ad hoc l'accord suit le cdhash (R28) |

Ruling R7: **aide Rust par OS, paquet propre sous macOS ; aucune API TCC dans l'app, le démon ni `nyris-pty-host`** —
sinon chaque version redemande les accords et les agents des terminaux en hériteraient — si faux : un binaire de
moins, mais une invite TCC par mise à jour et un accord partagé par tous les processus des terminaux.

Ruling R8: **API publiques seulement sous macOS : actions d'accessibilité d'abord, `CGEventPostToPid` pour le clavier
et les coordonnées, premier plan accordé sinon ; aucun symbole privé de SkyLight (Orca en ouvre par `dlopen`)** — un
symbole privé casse sans prévenir à une mise à jour de macOS — si faux : quelques apps (WebKit, glisser dans
Chromium) demandent le premier plan là où Orca restait derrière.

**Simulateur iOS.** `serve-sim` d'Orca est un paquet npm sur des API privées de CoreSimulator. Ruling R9: **`xcrun
simctl` pour le cycle de vie, `idb` et `idb_companion` (Meta, MIT) pour l'image MJPEG, les touches, le texte et
l'arbre, s'ils sont installés ; sinon captures `simctl io screenshot` à 2 images/s, lecture seule, avec le guide** —
seule voie publique et sans Node — si faux (`idb` abandonné ou incompatible avec le Xcode courant) : simulateur en
lecture seule tant qu'un remplaçant n'est pas choisi ; la ligne l. 719 reste servie par Android.

**Émulateur Android.** Ruling R10: **`adb` plus `scrcpy-server` (Apache-2.0) livré avec Nyris, version épinglée,
SHA-256 vérifié avant chaque `adb push` ; jamais téléchargé (Orca le télécharge depuis GitHub au premier usage)** —
flux H.264 et canal de commandes, appareils réels et AVD — si faux : `adb exec-out screencap` à quelques images/s.

**Pile réseau.** Ruling R11 *(corrigé le 2026-12-28 : `net::fetch` est la sortie à garde de destination ; les appels à
hôte fixe de J10e, J11d et J13a restent sur `net::curl::call` ; un jeton, quand il y en a, passe par l'`Auth` de J10e
sur l'entrée standard)* : **une seule fonction `net::fetch` du démon, au-dessus de l'appel `curl` gardé de J10,
sans jeton, plus une garde de destination ; aucun crate HTTP** — une seule voie de sortie à relire — si faux (curl
absent ou trop vieux) : `net_failed` et les fonctions réseau éteintes, l'app reste utilisable.

**Plugins qui s'exécutent.** Ruling R12: **workers en processus à part (JSON-RPC sur stdio, n'importe quel langage),
panneaux en HTML dans la vue d'aperçu, API d'hôte par messages, liste fermée de permissions** — c'est la règle
« aucun code d'un plugin dans l'app ou le démon » de J8 — si faux : le format TSX d'Orca n'est pas lu, les plugins
d'Orca à panneau se réécrivent.

**Protocole et budget de numéros.** 40 requêtes pour quatorze plans : une requête par geste typé, comme J5 à J9, ne
tient pas. Ruling R1: **une requête par domaine et par sens, dont le message porte un `oneof op` des opérations
(`BrowserAct`, `BrowserPage`, `BrowserData`, `ComputerAct`, `EmulatorAct`…) ; les variantes imbriquées sont numérotées
dans les fichiers de J12 par sections réservées à chaque plan (§7)** — le budget fixé tient avec une réserve de six
requêtes (339, 355–359), et chaque plan garde ses lignes — si faux (un client veut des requêtes plates) : rien à migrer côté démon,
c'est la forme du message, pas son sens.

## 5. Conception

### 5.1 Vocabulaire

- **Moteur** : un processus Chrome lancé par le démon pour un profil. **Profil** : un dossier de données à Nyris
  (`<NYRIS_HOME>/browser/profiles/<id>/`, 0700), avec ses cookies, son stockage, son cache et sa règle
  `agent_access` (`allow`, `ask`, `deny`).
- **Onglet navigateur** : une cible CDP (`targetId`) d'un moteur, rattachée à un espace, gardée par le démon (table
  `browser_tabs`). **Feuille `browser`** : la vue d'un onglet dans un panneau (`{"view": "browser", "tab": "<id>"}`,
  fabrique de `view_slot.rs`).
- **Diffusion** : le flux d'images JPEG d'un onglet que le démon pousse aux clients qui le regardent, par `StreamData`
  comme le terminal. **Fenêtre détachée** : le même profil relancé avec une fenêtre Chrome.
- **Vue d'aperçu** : une vue web du système dans un panneau, sans réseau, qui ne charge que le schéma de l'aperçu
  (§5.12). **Aide** : `nyris-computer`. **Pont d'émulateur** : le code du démon qui parle à `simctl`, `idb`, `adb` et
  `scrcpy-server`. **Coffre** : le fichier chiffré des mots de passe (§5.10).
- **Accord** : un consentement donné par un geste humain (J8 §5.2, J11 §5.10). **Carte d'accord** : la demande montrée
  dans l'app quand un agent en a besoin (`ConsentCard`, §5.24).

Ruling R13: **une carte d'accord ne prend jamais le focus clavier, ses boutons ne s'arment qu'après 1 s d'affichage,
et « Toujours » demande un clic (jamais Entrée)** — une frappe Entrée destinée à un terminal ne doit pas accorder une
app pour toujours (garde de J7 §5.9 et J8 §5.4) — si faux : une seconde de plus avant chaque accord.

### 5.2 Moteur Chrome (l. 708 ; architecture §16)

- **Découverte** (`daemon::browser::discover`). Ordre : réglage `browser.chromium_path` (humain seulement : sinon un
  script enveloppe ajouterait un port) ; puis Google Chrome, Chromium, Microsoft Edge, Brave, aux emplacements
  standard (paquets d'app sous macOS ; `Program Files` et `%LOCALAPPDATA%` sous Windows ; `PATH`, `/usr/bin`,
  `/snap/bin`, Flatpak exporté sous Linux), canal stable d'abord.
- Ruling R14: **version minimale Chromium 142, lue par `Browser.getVersion` juste après le lancement sans tête, jamais
  par `--version` ; plus ancienne : `browser_too_old`** — l'invite et le blocage de l'accès au réseau local (LNA), dont
  dépend le §5.4, arrivent en 142 ; `chrome.exe --version` n'écrit rien sous Windows et Brave affiche son propre
  numéro — si faux (142 trop haut pour une machine gelée) : un propriétaire coincé sur un vieux Chrome perd le
  navigateur intégré, pas le reste de Nyris.
- **Lancement** (une seule fonction, `daemon::browser::launch`) : `--user-data-dir=<profil>` (chemin canonisé ; un
  chemin égal à un dossier par défaut d'un navigateur détecté, situé dedans, ou qui y mène par un lien est refusé :
  `browser_profile_refused`), `--remote-debugging-pipe` (R5), `--headless`, `--no-first-run`,
  `--no-default-browser-check`, `--disable-sync`, `--metrics-recording-only`, `--password-store=basic` (Linux),
  `--use-mock-keychain` (macOS), `--use-fake-device-for-media-stream` (moteur sans tête seulement : caméra et micro
  ne s'accordent que dans la fenêtre détachée, lancée sans ce drapeau), `about:blank`. Jamais
  `--allow-file-access-from-files`, `--disable-web-security`, `--no-sandbox`, `--remote-allow-origins`,
  `--use-fake-ui-for-media-stream` (il **accepte** caméra et micro), `--disable-background-networking` ni
  `--disable-component-update` (ils coupent Safe Browsing et les CRLSet).
- **Processus** (module neuf `crates/nyris-daemon/src/spawn.rs`, `daemon::spawn::isolated`, créé par J12a ; J10
  peut y ranger son appel `curl`) : environnement par **liste blanche par OS**, jamais de variable `NYRIS_*` —
  macOS : `PATH`, `HOME`, `LANG`, `TMPDIR` ; Linux : les mêmes plus `XDG_RUNTIME_DIR`, `DBUS_SESSION_BUS_ADDRESS`, et
  `DISPLAY`/`WAYLAND_DISPLAY` pour la seule fenêtre détachée ; Windows : `PATH`, `SystemRoot`, `SystemDrive`,
  `USERPROFILE`, `LOCALAPPDATA`, `APPDATA`, `TEMP`, `TMP`, `ComSpec`. Avec `--remote-debugging-pipe`, Chrome **lit le
  descripteur 3 et écrit le 4** : ce sont les seuls hérités (sous Unix, `pre_exec` ferme tout le reste ; sous
  Windows, lancement par `CreateProcessW` avec `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`, que `std::process::Command` ne sait
  pas poser). Session propre (`setsid`), `nice` 10 sous macOS et Linux (règle de `provider-exec` d'Orca, l. 732),
  réutilisée par l'aide, les workers et les ponts. Un Chromium en **snap ou Flatpak** (fd non transmis, dossier caché
  de `$HOME` interdit) est découvert en dernier et refusé : `browser_missing`, raison « Chromium en bac à sable
  (snap/flatpak) : installez le paquet natif ».
- **Un moteur par profil utilisé**, lancé à la première demande, arrêté 10 min après la fermeture de son dernier
  onglet visible ; un moteur qui meurt passe ses onglets « Plantée — Recharger » ; trois morts en 60 s :
  `browser_crashed`, plus de relance automatique.
- **Client CDP** (`daemon::browser::cdp`) : messages JSON terminés par NUL, une file par moteur, sessions aplaties
  (`Target.setAutoAttach { flatten: true }`), délai de 30 s par commande. Ruling R15: **lecture plafonnée à 100 Mio
  par message ; au-delà, le message est lu jusqu'à son NUL sans être gardé et la seule commande concernée échoue en
  `browser_too_large` ; le moteur n'est jamais arrêté pour une taille ; `pdf` passe par `transferMode: ReturnAsStream`
  et `IO.read`, `full-screenshot` est borné à 16 384 px de haut** — tuer le moteur fermerait les onglets de tous les
  espaces du profil — si faux : une très longue page ne se capture pas entière. Un JSON cassé reste
  `browser_protocol` et arrête le moteur. Aucun CDP brut ne sort vers un client ou un agent.
- **Identité** (l. 709) : le jeton `HeadlessChrome` est retiré de l'agent utilisateur
  (`Emulation.setUserAgentOverride` avec les « client hints ») ; `nyris browser identity get|set` change l'agent
  utilisateur d'un profil (humain, ou agent sur un profil `allow`).
- **Onglets.** Ruling R16: **chaque onglet est créé par `Target.createTarget { newWindow: true }` avec
  `Emulation.setFocusEmulationEnabled(true)`** — deux panneaux en split montrent deux onglets du même moteur, et un
  onglet d'arrière-plan d'une fenêtre sans tête peut ne produire aucune image — si faux : un processus de rendu de
  plus par onglet, que Memory Saver rattrape. Test `two_tabs_stream` (`live-engines`) dès J12a.
- **Mémoire** (Memory Saver d'Orca) : un onglet invisible depuis 4 h (réglable, désactivable) est fermé
  (`Target.closeTarget`) et rouvert à son URL quand on y revient ou qu'un agent le vise ; historique de navigation
  gardé par Nyris (`browser_tabs.history_json`). Un espace mis en veille (J3d) vide tous ses onglets.

### 5.3 Profils et isolement (l. 709)

- Profils à Nyris seulement. Profil livré : **« Agents »**, défaut de tous les espaces, `allow`, vide. Profil par
  défaut d'un projet : `ProjectSettings.browser_profile_id` (champ 43), surchargé par `--profile`.
- Ruling R17: **un profil créé par l'humain naît `ask`, un profil créé par un agent naît `allow` ; seul l'humain change
  `agent_access` ; cloner un profil `ask` ou `deny` est un geste humain** — l'humain crée un profil pour s'y connecter,
  un agent n'a rien à y perdre ; sinon un agent se ferait un double `allow` — si faux : une carte de plus à la
  première commande d'agent sur un profil créé par l'humain.
- Actions : créer, renommer, supprimer (destructive de J8), vider les cookies (tout, ou un site ; jamais
  `Storage.clearDataForOrigin` sur une origine sans hôte, qui vide tout), cloner.
- **Ce que `ask` et `deny` veulent dire, honnêtement** : ils bornent ce que **Nyris** fait pour un agent. Un processus
  du même utilisateur peut lire le dossier du profil, et avec `--use-mock-keychain` et `--password-store=basic` la clé
  des cookies du profil est une valeur connue. Même forme que J9 décision 12 : un garde de consentement, pas une
  frontière contre l'utilisateur. La revue d'import (§5.9) et le guide `nyris-cli` le disent.
- **Le cloisonnement par espace vaut pour les onglets, pas pour les cookies** d'un profil partagé : après un `goto`,
  `cookie get` atteint toute origine du profil, y compris le `localhost` d'un autre espace. Les noms d'hôte par espace
  (§5.6) et un profil par projet sont les vraies séparations.
- Ruling R18: **au premier focus d'un champ mot de passe sur une origine non locale dans un profil `allow`, un bandeau
  « Les agents lisent ce profil — Créer un profil à vous » ; pas de blocage** — l'humain ouvre ses `localhost` dans
  « Agents » ; s'il s'y connecte à un back-office, il doit le savoir en tapant — si faux : un bandeau de trop pour qui
  le sait.
- **Aucun mot de passe enregistré par Chrome** : chaque profil a `credentials_enable_service: false`,
  `autofill.profile_enabled: false` et `download.extensions_to_open` vide dans ses `Preferences`, relus à chaque
  lancement (clés vérifiées au plan). Les mots de passe sont ceux du coffre de Nyris (§5.10).
- **Valeur d'un champ mot de passe jamais rendue à un agent** : `snapshot`, `get`, `find`, les résultats de `fill` et
  `type`, le journal et les captures du Design Mode rendent `••••` pour `input[type=password]` et les champs
  `autocomplete="current-password|new-password|one-time-code"`, même sur un profil `allow` ; `eval` reste la seule voie
  et suit la règle du profil.

### 5.4 Règles d'accès : URL, local, fichiers, permissions, téléchargements (l. 708)

- **Navigation** : `Fetch.enable` est posé sur la session de la **cible navigateur** (toutes les cibles, service
  workers et workers partagés compris, pas la seule page) ; toute requête de document (cadre principal et
  sous-cadres) y passe et le démon applique la table. Les motifs de `Fetch` sont des globs (`*`, `?`) : les plages ne
  s'y écrivent pas ; ils servent de préfiltre large (`*://[*`, `*://0*` … `*://9*`, `*://localhost*`,
  `*://*.localhost*`, `*://metadata.google.internal*`) et la décision est prise par `range_of` dans le démon. « Humain » : navigation qui suit un geste humain dans l'onglet depuis moins
  de 2 s (barre, clic transmis par l'app) ; toute autre (agent, page, redirection) prend « Agent ou page ».

  | Destination | Humain | Agent ou page |
  |---|---|---|
  | `https:`, `http:` vers une adresse publique | oui | oui |
  | boucle locale (`localhost`, `*.localhost`, `127.0.0.0/8`, `::1`) | oui | port vu ouvert par l'espace (`upkeep/ports`, rescan avant refus), port accordé, ou origine déjà ouverte par l'humain dans l'onglet ; sinon sortie 3, carte « Ouvrir localhost:<port> » |
  | réseau privé (`10/8`, `172.16/12`, `192.168/16`, `100.64/10`, `fc00::/7`) | oui | hôte:port accordé ; sinon sortie 3 et carte |
  | lien local et métadonnées (`169.254/16`, `fe80::/10`, `fd00:ec2::254`, `metadata.google.internal`) | non | non |
  | `file:` | dans un espace (garde de J9) ; ailleurs, le fichier s'ouvre dans l'aperçu | dans son propre espace seulement |
  | `chrome:`, `chrome-untrusted:`, `devtools:`, `chrome-extension:`, `view-source:` | fenêtre détachée seulement | non |
  | `javascript:`, `data:` et `blob:` en cadre principal, `filesystem:` | non | non |
  | schéma d'application (`vscode:`, `mailto:` …) | question, puis le système | non |

  L'adresse est celle **résolue** par le démon. Les IPv4 embarquées dans une IPv6 (`::ffff:a.b.c.d`, NAT64
  `64:ff9b::/96`) sont ramenées à leur IPv4 avant la table (`range_of`). `browser_url_refused` nomme la ligne.
- Ruling R19: **le démon relève `Response.remoteIPAddress` de chaque document ; si l'adresse réelle tombe dans une
  ligne refusée, la page est remplacée par `about:blank` et un bandeau, et toute lecture d'agent sur l'onglet est
  refusée jusqu'à la navigation suivante** — Chrome résout lui-même et un rebond DNS lui donnerait `127.0.0.1` ou
  `169.254.169.254` — si faux : une vraie page dont le DNS change entre deux résolutions est bloquée ; l'humain
  recharge.
- Ruling R20: **les littéraux IP des lignes refusées et `metadata.google.internal` sont bloqués pour tous les types de
  requêtes (sous-ressources, `fetch`, XHR, WebSocket) par des motifs `Fetch`, quelle que soit l'origine de la page ;
  permissions LNA refusées sans question** — LNA ne bride que les requêtes vers un espace plus privé que la page, et
  une page `localhost` ouverte par un agent atteindrait sinon `192.168.x` — si faux : une page locale qui appelle
  légitimement une adresse privée échoue ; l'humain l'accorde par hôte:port. WebSocket et WebTransport, que `Fetch`
  n'intercepte pas : `Network.setBlockedURLs` avec les seuls **littéraux refusés** (pas le préfiltre large, qui
  couperait le WebSocket de rechargement à chaud d'un `localhost` permis), posé sur chaque cible attachée. Le rebond DNS des
  sous-ressources est couvert par LNA refusée sans question (Chrome 142, R14), pas par R19. Limite écrite : un **nom** qui se résout
  en privé, demandé en sous-ressource par une page locale, n'est pas vu. Test `browser_loopback_pivot` (avec `ws://127.0.0.1` et un service worker).
- **Permissions de site** (caméra, micro, position, notifications, presse-papiers en lecture, LNA, USB, série, HID,
  Bluetooth, MIDI, partage d'écran) : refusées par `Browser.setPermission`, une fois par moteur, sans `origin` (toutes
  origines), puis par origine accordée ; l'humain en accorde une
  par origine dans le menu ⋯ (« Autorisations du site », `browser_site_grants`) ; un agent n'en accorde aucune, sauf la
  position simulée sur un profil `allow`.
- **Téléchargements** : `Browser.setDownloadBehavior { allowAndName }` vers `<NYRIS_HOME>/browser/downloads/<profil>/`
  (0700), nom aléatoire, nom proposé nettoyé (composants normaux, sans contrôle ni `..`). Jamais ouverts ni lancés
  tout seuls ; un fichier `launchable` (J9) ne s'ouvre qu'après confirmation ; quarantaine (`com.apple.quarantine`)
  ou « Mark of the Web » posée ; 2 Gio par fichier, 5 Gio par profil ; purge à 7 jours. Un agent copie un
  téléchargement dans son espace par `nyris browser download save <id> --to <chemin>` (garde de J9).
- **Téléversements** : `DOM.setFileInputFiles` reçoit des chemins de l'espace de l'agent (garde de J9) ou choisis par
  l'humain dans le sélecteur du système ; rien d'autre.
- **Presse-papiers** : la page ne lit pas celui du système. Copier : Nyris lit la sélection et écrit le presse-papiers ;
  coller : Nyris lit le presse-papiers au geste de l'humain et l'insère (`Input.insertText`). Pour un agent,
  `clipboard write` remplit un presse-papiers **propre à l'onglet**, collé par `keypress Mod+V` qui devient
  `Input.insertText` ; `clipboard read` rend ce que la page a copié (écouteur `copy` relié par `Runtime.addBinding`),
  jamais le presse-papiers du système. Les touches de collage d'un agent ne sont jamais transmises brutes (Blink
  exécute Ctrl+V depuis le clavier sous Windows et Linux).

### 5.5 Onglet navigateur dans l'app (l. 173, 175, 703, 704, 708, 713, 717, 729 ; J4 §8)

- **Feuille `browser`** dans la fabrique de `view_slot.rs` (`kind_label("browser") = "Navigateur"`, titre et favicon
  de la page par `view_title`) ; stationnement de J4 (`parking.rs`) : un onglet caché arrête sa diffusion
  (`Page.stopScreencast`) et lâche ses images.
- **Image** : `Page.startScreencast { format: jpeg, quality: 80, maxWidth, maxHeight }`, viewport réglé par
  `Emulation.setDeviceMetricsOverride` à la taille du panneau. Ruling R22: **Chrome envoie des images plus petites
  plutôt que l'app ne décode plus vite : taille du panneau en pixels physiques au repos, moitié pendant le mouvement
  (défilement, saisie depuis moins de 300 ms) ; sous macOS, décodage JPEG matériel (VideoToolbox) vers un
  `CVPixelBuffer` peint par `surface()` de gpui (adossé à une IOSurface, format
  `kCVPixelFormatType_420YpCbCr8BiPlanarFullRange`, `kCVPixelBufferIOSurfacePropertiesKey` posé : c'est ce que le
  moteur Metal de gpui accepte, vérifié à la tâche 1 de J12b dans les sources de gpui 0.3.0) ; ailleurs `zune-jpeg` hors du fil d'interface, puis
  `Window::drop_image` de l'image précédente ; temps de décodage journalisé (médiane, 95e centile, menu ⋯ > Outils)** —
  une image de 5 Mpx coûte 20 à 35 ms à décoder sur processeur et chaque `RenderImage` neuve part dans l'atlas — si
  faux : image floue en mouvement ; la qualité se règle sans toucher au protocole. Le démon accuse une image
  (`screencastFrameAck`) dès qu'il l'a passée au flux, 2 images en vol au plus par client. **Trames** : les images
  de navigateur et d'émulateur sont découpées en trames `StreamData` de 256 Kio au plus, entrelacées avec les
  terminaux, qui passent en priorité dans la file d'envoi de la connexion (sinon une image de plusieurs Mio retarde
  l'écho d'une frappe au-delà du budget de 80 ms).
- **Saisie** : souris, molette (deltas en pixels), clavier (`Input.dispatchKeyEvent` avec `code`, `key`, `text`,
  modificateurs ; les touches sans texte portent `windowsVirtualKeyCode`), composition IME (`Input.imeSetComposition`
  puis `insertText`), fichiers glissés du Finder (téléversement, §5.4). Les raccourcis de Nyris passent d'abord
  (contexte `Browser`) ; ⌘A, ⌘C, ⌘X, ⌘Z, ⌘⇧Z vont à la page, portés sous macOS par le paramètre `commands`
  (`selectAll`, `copy`, `cut`, `undo`, `redo`) ; ⌘V passe par la lecture du presse-papiers par Nyris.
- **Geste d'historique** (l. 729, « history swipe » d'Orca) : un balayage horizontal à deux doigts sur le trackpad
  (événements de défilement à phase de gpui, delta horizontal dominant, page déjà au bord) fait précédent ou suivant,
  avec une flèche qui suit le geste.
- **Ce qu'un Chrome sans tête ne dessine pas**, refait en GPUI : `<select>` (options lues par `DOM`, menu natif,
  `input`/`change` émis) ; sélecteur de fichier (`Page.setInterceptFileChooserDialog`, puis le sélecteur du système) ;
  `alert`, `confirm`, `prompt`, `beforeunload` (`Page.javascriptDialogOpening`) ; authentification HTTP
  (`Fetch.authRequired`, rien n'est gardé) ; menu contextuel (Copier, Coller, Ouvrir le lien dans un nouvel onglet,
  Copier l'adresse du lien, Inspecter, Ouvrir dans le navigateur du système) ; champs `date` et `color` au clavier.
- **Barre** : adresse (URL ou recherche : DuckDuckGo par défaut, Google, Bing, Brave, Kagi ou modèle `{query}` ; `?`
  en tête force la recherche), précédent, suivant, recharger (Maj : sans cache), arrêter, zoom (par site et profil,
  `browser_site_zoom`, pastille si ≠ 100 %), trouver dans la page, pastilles de viewport et d'émulation, menu ⋯
  (profils, autorisations du site, outils, fenêtre détachée, navigateur du système, journal des agents). Lien survolé
  montré en bas de l'image.
- **Nouvel onglet** (J4 §8) : page « Nouvel onglet » (onglets ouverts, historique plein texte par profil, URL,
  recherche ; aucune suggestion du réseau). « Rouvrir l'onglet navigateur fermé » : pile de J9 par groupe.
- **Outils** (« devtools dock », l. 708), natifs, ancrés au bord de la feuille : **Console** (`Runtime.consoleAPICalled`,
  `Log.entryAdded`, exceptions, une ligne d'évaluation), **Réseau** (requêtes, statut, type, taille, durée, en-têtes,
  corps à la demande), **Éléments** (arbre DOM, styles calculés, boîte, `Overlay.highlightNode`). Les DevTools
  complets passent par la fenêtre détachée. Le plan essaie d'abord la diffusion de la cible de `Target.openDevTools`.
- **Fenêtre détachée** (l. 709, 713) : « Ouvrir dans une fenêtre Chrome » arrête le moteur sans tête du profil et
  relance le **même profil avec une fenêtre**, sur un nouveau tube, mêmes onglets ; la feuille montre « Ouvert dans
  une fenêtre Chrome — Rattacher ». Là vivent DevTools, Web Store, panneau latéral d'extension, clés de sécurité USB,
  clés d'accès et son. Ruling R23: **détacher est un geste humain, précédé d'une carte « N onglets de M espaces
  passent dans la fenêtre. Les pages seront rechargées ; ce qui n'est pas enregistré sera perdu — Continuer »
  (règle R13) ; fermer la fenêtre vaut « Rattacher »** — le moteur sert tout le
  profil, donc tous les espaces qui l'utilisent ; la fenêtre peut afficher `chrome://` — si faux : un moteur détaché
  par espace serait possible, au prix d'un second processus sur le même dossier de profil, que Chrome refuse.
- **Émulation d'appareil** (l. 708, 528) : préréglages d'Orca (Mobile S, M, L, Tablet, Laptop, Laptop L,
  Desktop ; crédités) et taille libre ; `Emulation.setDeviceMetricsOverride`, `setTouchEmulationEnabled`, agent utilisateur
  mobile ; l'image garde le rapport de l'appareil.
- **Terminal flottant** (l. 704) : il n'a pas de barre d'onglets ; un lien ouvert depuis lui, ou ⌘T dans lui, ajoute
  une feuille `browser` en split dans la disposition `floating` (`floating.rs`).

### 5.6 Liens, ports, noms d'hôte, navigateur par défaut (l. 157, 527, 703, 717)

- **Routage des liens** des terminaux (`terminal/hyperlink.rs::open`), du Markdown, de l'éditeur, du chat, du panneau
  Ports (`ports_panel.rs`) : une seule fonction de l'app, `browser_route::open_url(url, origin, modifiers, cx)`,
  remplace les `cx.open_url` directs. Réglage `browser.open_links` : `local-in-nyris` (défaut), `nyris`, `system`.
  Ruling R24: **par défaut, la boucle locale et les noms d'hôte d'espace s'ouvrent dans Nyris, le reste dans le
  navigateur du système ; Maj inverse pour un clic (Orca)** — le navigateur de Nyris n'a pas les connexions du
  propriétaire hors des profils importés ; un lien de forge s'ouvre là où il est connecté — si faux : un réglage à
  changer une fois. Où s'ouvre le lien (Orca) : même URL déjà ouverte dans l'espace et le profil ; sinon un panneau
  navigateur visible (focus, puis plus récent) ; sinon un split à côté du panneau d'origine ; réglage « split |
  onglet ».
- **Noms d'hôte par espace** (l. 157, opt-in comme Orca, `ProjectSettings.localhost_hostnames`, champ 44) :
  `http://<nom-de-l-espace>.localhost:<port>` pour les ports de l'espace ; `*.localhost` mène à la boucle sans DNS.
  Chaque espace a alors son origine, donc ses cookies. Un serveur qui vérifie `Host` (Vite `allowedHosts`) peut
  refuser : d'où l'option.
- **Nyris navigateur par défaut** (l. 527) : sous macOS, `Nyris.app` déclare `http`, `https` et `public.html` ;
  « Faire de Nyris le navigateur par défaut » appelle `LSSetDefaultHandlerForURLScheme` (le système confirme) ; sous
  Linux, fichier `.desktop` et `xdg-settings set default-web-browser`. Ruling R25: **un lien reçu ainsi suit
  `browser.open_links` ; une URL non locale repart vers le « navigateur de repli », celui qui était par défaut avant
  (noté au changement) ; un `.html` reçu s'ouvre dans l'aperçu** — le cas utile est `npm run dev` qui ouvre
  `localhost` — si faux : le propriétaire remet son navigateur par défaut, une case. Windows → J14 (registre).

### 5.7 Automatisation par les agents (l. 489–491, 715)

- **Commande** : `nyris browser <verbe>` (J8 a réservé `nyris tab` aux onglets de Nyris ; alias de mémoire d'Orca
  `nyris browser tab …`). Cible : `--workspace` (défaut `active`), `--tab <id>`, sinon l'onglet navigateur actif de
    l'espace, sinon un onglet neuf. Un agent n'atteint que les onglets **de son espace** : l'espace est celui du
  terminal hébergé dont descend le pair du socket (ascendance de `ConnHandle.peer`, J8a ; règle 0 de J8a, la parole
  du client ne compte pas) ; `NYRIS_WORKSPACE_ID` et le dossier courant ne servent que d'indice à un appelant hors
  terminal. Viser un autre espace demande une carte `workspace_access` (`ConsentKind` de J12c), sortie 3 sans elle.
- **Onglets et profils** (l. 489) : `tab create|list|show|current|switch|close|move`, `tab annotations` (J12d), `tab
  profile list|create|delete|set|show|use-default|clone`, `extension list|reload` (liste lue dans `Preferences` et
  `Secure Preferences` du profil, les cibles `chrome-extension://` ne montrant que les extensions en cours
  d'exécution ; recharger = l'expression fixe `chrome.runtime.reload()` dans le service worker ; aucune autre évaluation
  dans ce contexte).
- Ruling R26: **toute commande d'agent est refusée (`browser_url_refused`) sur une cible dont l'URL est en `chrome:`,
  `chrome-untrusted:`, `devtools:` ou `chrome-extension:`, et sur toute cible qui n'est pas une page ; seule
  exception, `extension reload`** — pendant un détachement, un `click` d'agent dans `chrome://settings` couperait Safe
  Browsing ; une évaluation dans une extension atteint `chrome.cookies` — si faux : un agent ne teste pas la page
  d'options d'une extension ; l'humain le fait dans la fenêtre. Test `browser_privileged_target_refused`.
- **Lire** : `snapshot` rend l'arbre d'accessibilité (`Accessibility.getFullAXTree` croisé avec le DOM) en lignes à
  références `@e1`, `@e2` … stables jusqu'à la navigation suivante ; `--interactive`, `--delta`, `--selector`,
  `--depth`, 2 000 lignes au plus. `get`, `is`, `find`, `wait` (`--timeout`, 124). **Tout texte de page rendu à un
  agent est encadré « Contenu non fiable — page <origine> »**, une fois par sortie.
- **Agir** (l. 490) : `goto`, `back`, `forward`, `reload`, `click`, `dblclick`, `hover`, `focus`, `fill`, `type`,
  `inserttext`, `clear`, `select`, `check`, `uncheck`, `drag`, `upload`, `scroll`, `scrollintoview`, `keypress`,
  `mouse click|move|down|up|wheel`, `highlight`, `download`, `dialog accept|dismiss`, `select-all`, `open-url`. Vraies
  entrées CDP, pas d'événements JavaScript. `--expect-url <url>` refuse l'action si l'onglet a changé d'URL. `exec
  "<verbe> …"` lit une ligne de ces verbes ; jamais de CDP brut.
- **Captures** : `screenshot`, `full-screenshot`, `pdf` : le démon rend les octets par `StreamData` (`stream_id`), en
  morceaux de 4 Mio, et **la CLI** écrit le fichier (son dossier courant ou `--out`) ; le démon ne connaît pas ce
  dossier (il peut être sur un autre hôte). `BrowserActResult.file_path` ne désigne qu'un fichier écrit par le démon
  dans l'espace, sous la garde de J9 (`download save`) ; `capture start|stop` (console, réseau, navigations en JSON, en-têtes masqués).
- **Outils** (l. 490, 491) : `console`, `network` (`Authorization`, `Cookie`, `Set-Cookie`, `Proxy-Authorization`
  masqués sauf `--show-secrets` sur un profil `allow`), `intercept enable|disable|list` (bloquer ou répondre ; jamais
  rediriger vers un autre hôte), `set device|viewport|offline|headers|credentials|media|geolocation`, `storage
  local|session get|set|clear`, `cookie get|set|delete` (et `cookie import|refresh|sources` : **refusés à un agent**,
  sortie 3 `import_human_only`, §5.9), `eval`, `clipboard read|write`, `identity get|set`.
- **Consentement** : profil `ask` sans accord pour la session d'agent → sortie 3, `profile_approval_required`, carte ;
  `deny` → `profile_denied`, sortie 1. `cookie get`, `storage … get`, `eval`, `network --show-secrets` suivent le
  profil. **Session d'agent** = l'`agent_sessions.id` de J6, que le démon déduit de l'ascendance du pair (le
  `NYRIS_AGENT_TOKEN` de `j6a` est par shell, pas par agent, et aucune requête de la CLI ne le porte) ; l'accord tombe
  à la fin de cette session (transition de J6). Accords tenus dans `browser_profile_grants` (§5.26).
- **Présence** (l. 715) : l'app dessine **le curseur de l'agent** (couleur de l'agent, R40) et un badge « Claude
  pilote » sur la feuille ; la liste des onglets montre l'agent actif. Ruling R27: **une entrée humaine dans l'onglet
  suspend les actions d'agent sur cet onglet 3 s (`browser_human_active`, sortie 1, l'agent réessaie)** — l'humain et
  l'agent ne se battent pas pour un champ — si faux : un agent ralenti quand l'humain regarde en faisant défiler.
- **Sans l'app** : tout marche ; un onglet créé par un agent entre dans la disposition de l'espace sans voler le focus
  (J8 §5.4 ; `AppCommand.browser_open` 35 quand l'app est là).
- **Journal** : chaque commande d'agent (verbe, onglet, origine, jamais de valeur saisie) dans `browser_agent_log`,
  1 000 lignes par espace, menu ⋯ > Journal des agents.

### 5.8 Design Mode, annotations, enregistrements (l. 528, 714)

- **Annoter** (A), **Saisir un élément** (G), **Dessiner sur une capture** (D), Échap pour sortir (Orca) ; contexte
  clavier `BrowserDesign`. Le pointeur devient un sélecteur (`Overlay.setInspectMode { searchForNode }`).
- **Saisir** : `DOM.getOuterHTML` (élément et voisinage, 8 Kio), styles calculés utiles (couleurs, police,
  espacements, boîte, position), capture recadrée, source si la page de développement l'expose (`data-source`,
  `data-inspector-*`, `__source` de React).
- **Annotations** : plateau de notes (texte, intention, images collées), modifiables, gardées par le démon
  (`browser_annotations`) jusqu'à l'envoi ; fermer un onglet qui en a demande confirmation ; `nyris browser tab
  annotations` les rend à un agent de l'espace (encadrées « Contenu non fiable »).
- **Envoyer** : au chat actif de l'espace (pièces jointes de J7d) ou au terminal d'agent voisin (texte et chemins
  d'images, comme le collage d'images de J2c1). « Inclure les détails de la page » (HTML, CSS), mémorisé par panneau.
  Les notes envoyées sont retirées, celles ajoutées pendant l'envoi restent.
- **Dessiner** : capture du viewport, traits, flèches, rectangles dans GPUI, PNG joint.
- **Enregistrements** (l. 528) : « Enregistrer » garde les images diffusées et leurs instants dans
  `<NYRIS_HOME>/browser/recordings/<id>/` (10 min ou 500 Mio) ; lecture dans Nyris ; « Exporter en MP4 » si `ffmpeg`
  est dans le `PATH` de connexion (arguments fixes). Préréglages de fenêtre : ceux du §5.5.

### 5.9 Données du navigateur réel : import (l. 709, 710, 711, 730)

- **Geste humain seulement.** Réglages > Navigateur > Importer, ou « Importer… » du menu ⋯ d'un profil. Ruling R29:
  **aucune requête d'import n'est acceptée d'une connexion dont le genre effectif (J8a) n'est pas `Desktop` ; la CLI d'un agent
  sort avec 3 `import_human_only` et ne montre pas de carte** — un agent n'a jamais à lire le profil réel ; une carte
  « Claude veut importer vos cookies » serait une invitation à cliquer — si faux : un agent ne prépare pas d'import ;
  l'humain clique deux fois.
- **Sources** : Chrome, Edge, Vivaldi, Brave, Chromium (l. 709 nomme les trois premiers ; les deux autres partagent le
  format), leurs profils découverts dans `Local State` (`profile.info_cache`). Firefox et Safari (qu'Orca lit) → J14
  (§8), avec une ligne de report.
- **Cible** : un profil de Nyris choisi dans la revue, `ask` ou `deny` ; un profil `allow` n'est pas proposé ; « Nouveau
  profil « <navigateur> — <profil> » » par défaut (naît `ask`, R17).
- **Revue avant écriture** : nombre de cookies par site (sans valeur), sites à exclure (cases), historique (nombre
  d'entrées, période), extensions (noms) ; texte en clair : « Ces cookies vous connectent à ces sites. Un agent n'y
  aura accès qu'avec votre accord, une fois par session. »
- **Cookies** (`daemon::browser::import::cookies`) : la base `<profil>/Network/Cookies` (Chromium 96 et suivants ;
  `<profil>/Cookies` avant) est **copiée** (avec ses `-journal` et `-wal`, selon le mode de la base) dans un dossier temporaire 0700, ouverte en lecture
  seule par `rusqlite`, puis effacée ; sous Windows la base est verrouillée tant que le navigateur tourne : la copie
  échoue en `import_source_locked` (« Fermez <navigateur> puis réessayez »). Depuis `meta.version` ≥ 24, le clair
  commence par le SHA-256 (32 octets) de `host_key`, vérifié puis retiré, sur tous les OS. Conversions :
  `expires_utc` en microsecondes depuis 1601 ; `samesite` −1/0/1/2 vers `SameSite` de CDP ; `top_frame_site_key` vers
  `partitionKey`. (Orca : `chromium-cookie-path.ts`, `chromium-cookie-time.ts`, `linux-browser-secret-lookup.ts`,
  crédités.) Déchiffrement :
  - macOS : clé « Chrome Safe Storage » (ou « Microsoft Edge Safe Storage », « Brave Safe Storage »…) lue par
    `security-framework` dans le trousseau de l'utilisateur — **le système demande l'accord** à chaque version du
    démon ; PBKDF2-HMAC-SHA1 (1 003 tours, sel `saltysalt`), AES-128-CBC, préfixe `v10` ;
    - Linux : `v10` (clé `peanuts`, 1 tour) ou `v11` (secret lu dans Secret Service par `oo7` ; attributs par
    navigateur, `application: chrome`, `chromium`, `brave`… repris d'Orca) ; KWallet par son interface D-Bus si c'est
    le magasin de la session ; `v12` (clé tirée du secret du portail XDG, Chromium en Flatpak) compté « non
    importable » ;
  - Windows (l. 730, « DPAPI ») : `os_crypt.encrypted_key` de `Local State` (préfixe `DPAPI`), descellé par
    `CryptUnprotectData` (crate `windows`), puis AES-256-GCM (`v10`) ;
  - valeurs `v20` (chiffrement « app-bound » de Chrome 127 et suivants sous Windows) : **non déchiffrées** ; la revue
    les compte (« 312 cookies protégés par Chrome — non importables ») et propose de se connecter à la main.
    Ruling R31: **pas de contournement de l'app-bound (service élevé, injection dans Chrome)** — c'est le geste
    des voleurs de cookies, et Orca ne le fait pas non plus — si faux : sous Windows, les cookies de Chrome récent ne
    s'importent pas ; Edge et Brave, selon leur version, oui.
  Écriture par CDP dans le moteur du profil cible (`Storage.setCookies`), jamais dans sa base. Les octets déchiffrés ne
  vivent qu'en mémoire (`zeroize` à la sortie de portée ; crate `zeroize`, Apache-2.0 OR MIT, déjà tiré par la pile
  RustCrypto — vérifié au plan) ; aucun journal ne porte de nom ni de valeur de cookie, seulement des comptes.
- **Historique** : `History` copiée de même, `urls` et `visits` lues (100 000 entrées au plus, plus récentes d'abord)
  vers `browser_history` du profil cible.
- **Extensions** (l. 711) : la liste vient de `Preferences`, `Secure Preferences` et du dossier `Extensions/` (identifiant, nom, version) ;
  Nyris **ne copie aucun code d'extension** : chaque extension du Web Store est proposée à l'installation dans la
  fenêtre détachée du profil cible (page du Web Store ouverte, l'humain clique « Ajouter ») ; une extension hors Web
  Store est listée « à installer à la main ».
- **Mots de passe** : §5.10.
- **Journal d'import** : `browser_imports` (source, cible, comptes, date ; jamais de nom de site ni de valeur).

### 5.10 Gestionnaire de mots de passe (l. 711)

- **Coffre** (`daemon::secrets::vault`, coffre de mots de passe du navigateur, **distinct** du coffre de secrets
  `vault/` de J10e) : un fichier par coffre (format ci-dessous), index (sites,
  identifiants, dates) scellé par AES-256-GCM, chaque mot de passe et chaque note scellés à part (R6). Clé maîtresse de
  256 bits tirée par `getrandom`, gardée dans le magasin du système **par le `vault::Vault` de J10e** (réconciliation du
  2026-12-28, §11) : service `dev.nyris.app`, nom `browser/<vault_id>`, ligne `vault_entries` `{ kind: key, owner:
  browser }` ; `security-framework`, `oo7` et DPAPI ne servent qu'à lire les clés des navigateurs sources (§5.9). Pas de magasin (Linux sans Secret Service) : le coffre est désactivé
  avec une ligne du guide ; **jamais de clé dans un fichier en clair**.
- **Plusieurs coffres** (« vaults » d'Orca) : un coffre par profil de Nyris qui en a l'usage, plus le coffre « Commun » ;
  chaque profil `ask` ou `deny` choisit le sien. **Format** : un fichier par coffre,
  `<NYRIS_HOME>/secrets/vaults/<vault_id>.vault` (0600), JSON `{ "version": 1, "index": <scellé>, "passwords": {
  <entry_id>: <scellé> }, "notes": { <entry_id>: <scellé> } }` ; chaque scellé est AES-256-GCM avec un nonce aléatoire
  de 96 bits et, en données associées, `vault_id ‖ entry_id ‖ "password" | "note" | "index"` (sinon qui peut écrire
  le fichier échangerait les scellés de deux sites ; Orca lie de même type, identifiant et origine, que le
  plan J12e encode à longueur préfixée) ; écriture atomique (temporaire,
  `fsync`, `rename`) ; une clé maîtresse par coffre ; « Changer la clé » descelle tout, rescelle, puis remplace
  l'élément du magasin (`Vault`, nom `browser/<vault_id>`, sur les trois OS).
- Ruling R32: **le gestionnaire ne marche que dans les profils `ask` et `deny` ; dans un profil `allow`, ni
  proposition d'enregistrement ni remplissage (le bandeau R18 explique) ; quand un mot de passe est rempli dans un
  profil `ask`, et dès le premier focus humain d'un champ mot de passe d'un tel profil, les accords d'agents en cours
  sur ce profil tombent et la prochaine carte dit « Un mot de passe a été saisi dans ce profil » ; si un agent a agi
  sur l'onglet depuis la dernière navigation humaine, le remplissage demande d'abord « Recharger la page — un agent y
  a exécuté du code » ; les corps de requête d'un document qui a un champ mot de passe, et tout corps
  `application/x-www-form-urlencoded` ou `multipart` qui porte un nom de champ de mot de passe, sont rendus `••••` par
  `network`, `capture` et `intercept`, même sur un profil `allow`** — un agent qui pilote l'onglet lirait le champ par
  `eval`, ou y aurait posé avant un écouteur qui l'exfiltre, ou lirait le corps du POST de connexion — si faux : un
  humain qui se connecte dans « Agents » tape son mot de passe à la main, et un agent relance après la connexion.
  Test `password_never_in_network_body`.
- **Détection** : un script d'un monde isolé (`Page.addScriptToEvaluateOnNewDocument { worldName }`) relève les
  formulaires à champ mot de passe et l'envoi (`submit`, navigation après clic), et appelle une liaison
  (`Runtime.addBinding`) avec l'origine, l'identifiant et le mot de passe ; le démon les garde en mémoire 60 s au plus
  pour la proposition « Enregistrer le mot de passe pour <site> ? — Enregistrer / Jamais pour ce site / Plus tard »
  (événement `BrowserPageEvent.password_offer { offer_id, origin, username }`, **sans le mot de passe** ;
  `vault_save { offer_id }` désigne l'offre). « Jamais » garde l'origine dans l'index.
- **Remplir** : au focus d'un champ identifiant ou mot de passe d'une origine connue, une petite liste GPUI sous le
  champ (identifiants seulement) ; le choix de l'humain fait remplir par le démon (`Input.insertText` dans les deux
  champs : `vault_fill { entry_id, username_node, password_node }` vise les `backendNodeId` donnés par l'événement
  `editable_focus`). Le mot de passe va du coffre au moteur sans passer par l'app.
- **Voir, copier, modifier** : Réglages > Mots de passe (liste, recherche, modifier, supprimer, note). Voir ou copier
  demande une réauthentification **faite dans l'app** (le démon n'a pas de fenêtre) : `LAContext` avec
  `deviceOwnerAuthentication` sous macOS (Touch ID, mot de passe de session en repli ; `objc2-local-authentication`,
  dépendance de `nyris-app`), `IUserConsentVerifierInterop::RequestVerificationForWindowAsync` sur le `HWND` de la
  fenêtre sous Windows ; valable 5 min (Chrome et Orca). Sous Linux, aucun moyen : la page le dit (« Aucune
  vérification : verrouillez votre session »). Le démon n'exige que le genre effectif `Desktop` et un `reauth_at_ms` de
  moins de 5 min déclaré par l'app. Limite écrite : la frontière est la connexion `Desktop` ; la réauthentification
  est un garde d'interface (comme chez Orca). Le
  mot de passe copié part dans le presse-papiers 30 s, puis est effacé s'il n'a pas changé.
- **Import** : depuis Chrome, Edge, Brave, Vivaldi (`Login Data`, mêmes clés que les cookies, mêmes limites `v20`) et
  depuis un CSV au format de Chrome (`name,url,username,password,note`) ; fusion : même site et même identifiant →
  « remplacer | garder | garder les deux ». Le fichier CSV n'est jamais copié ; la revue propose de le supprimer.
- **Export** : CSV, derrière la réauthentification et un dialogue d'enregistrement.
- **Agents** : aucune commande `nyris browser` ni `nyris` n'atteint le coffre ; `password` n'est pas un verbe de la
  CLI ; tests `vault_no_agent_path` et `vault_never_logged`.

### 5.11 Extensions, clés d'accès, identité (l. 709, 712)

- **Extensions du Web Store** dans un profil : installées par l'humain dans la fenêtre détachée (§5.5), elles tournent
  ensuite aussi dans le moteur sans tête (le nouveau mode sans tête charge les extensions du profil ; vérifié au plan).
  Ruling R34: **ouvrir le Web Store dans un profil `allow` montre « Les agents pilotent ce profil : une extension
  installée ici leur est visible » ; aucune installation par un agent ; `extension list|reload` seulement** — une
  extension a accès à tout le profil — si faux : un agent ne peut pas installer l'extension qu'il voudrait tester ;
  l'humain le fait.
- **Panneau latéral d'extension** : dans la fenêtre détachée (API `sidePanel` de Chrome). Dans la feuille `browser`, le
  menu ⋯ liste les extensions du profil ; leur action ouvre la fenêtre détachée (la seule voie CDP connue,
  `Extensions.triggerAction`, exige `--enable-unsafe-extension-debugging`, que Nyris ne pose jamais).
- **Clés d'accès** : clés USB (FIDO2) et clés d'accès de la plate-forme dans la fenêtre détachée seulement (Chrome sait
  les servir avec une fenêtre) ; dans la feuille diffusée, une demande WebAuthn montre « Cette page demande une clé —
  Ouvrir dans une fenêtre Chrome ». Détection sans activer le domaine `WebAuthn` (qui détournerait toutes les
  demandes vers un authentificateur virtuel) : un script du **monde principal** (un monde isolé ne voit pas
  les appels de la page) enveloppe
  `navigator.credentials.create` et `get` et signale l'appel par sa liaison, sans rien bloquer. L'authentificateur virtuel de CDP reste un outil d'agent (`set credentials`).
- **Identité** : §5.2.

### 5.12 Vue d'aperçu (architecture §16 ; J9 §8)

- **Hôte, par OS** (`crates/nyris-app/src/preview/host_{macos,windows,linux}.rs`) : sous macOS, une `WKWebView`
  créée par `objc2-web-kit`, servie par un `WKURLSchemeHandler`, posée par le `NativeView` de gpui 0.3.0 (composé
  **sous** GPUI : palette, menus et toasts se peignent par-dessus ; focus décidé par GPUI) ; sous Windows, `wry`
  (`build_as_child` sur le `HWND`) ; sous Linux, voir R21. Une vue par feuille, 8 vivantes au plus par fenêtre (la
  plus ancienne cachée est détruite), cachée au stationnement, détruite après 10 min cachée.
- Ruling R21: **sous Linux, la vue d'aperçu est un onglet du moteur Chrome dans un profil jetable « Aperçu » sans
  cookies, aux mêmes règles ; pas de `wry`, pas de GTK** — `wry` demande GTK et sa boucle, et ne s'accroche pas sous
  Wayland — si faux : sous Linux, l'aperçu demande un Chromium et l'audio et la vidéo n'ont pas de son (« Ouvrir avec
  le système » est proposé).
- **Empilement sous Windows** : WebView2 se dessine **par-dessus** GPUI. Ruling R35: **quand une superposition de
  GPUI (palette, menu, dialogue, toast, glisser, redimensionnement de split) recoupe une vue d'aperçu, la vue est
  cachée et sa dernière image (capture de WebView2, sinon fond neutre et titre) est peinte à sa place** — seule voie
  sans recomposer les couches de GPUI — si faux : une image figée pendant que la palette est ouverte, rien de plus.
- **Clavier** : sous macOS, les raccourcis de Nyris sont gardés par `reserve_action` du `NativeView` ; sous Windows,
  la vue rend à Nyris tout accord avec Ctrl ou Alt hors de Ctrl+C, V, X, A, Z, F (`AcceleratorKeyPressed` de
  WebView2) ; Échap et F6 rendent toujours le focus à GPUI.
- **Schéma de l'aperçu** : chaque vue reçoit un jeton aléatoire lié à **une racine** (fichier ou dossier de l'espace,
  ou contenu en mémoire : visuel, MCP App, panneau) ; hors de la racine, `..`, autre jeton → 404. macOS :
  `nyris-preview://<jeton>/<chemin>` ; Windows : `https://nyris-preview.<…>/<jeton>/<chemin>` (une seule origine pour
  toutes les vues, dit franchement : un panneau de plugin ne fait confiance qu'à son canal) ; Linux :
    `https://<jeton>.nyris-preview.invalid/` servi par `Fetch.fulfillRequest`. Octets par `FileRead { raw }` (garde de
  J9, 10 Mio au plus) ou par plages (`PreviewOp.read_range`, 4 Mio par plage, réponses `206`) pour l'audio, la vidéo
  et **tout fichier de plus de 10 Mio**, quelle que soit sa sorte (PDF, EPUB). Sous Windows, le dossier de données
  de WebView2 est `<NYRIS_HOME>/preview/webview2/` (par défaut il serait à côté de l'exécutable, ce qui échoue sous
  Program Files) ; une vue insérée dans un fil qui défile est découpée au rectangle visible de son conteneur
  (`SetWindowRgn` ou bornes du contrôleur) au lieu d'être cachée par R35, qui ne vaut que pour les superpositions. **Jamais
  `file://`.**
- **Isolement** : une CSP posée sur chaque réponse : `default-src 'none'; img-src 'self' data: blob:; media-src 'self'
  blob:; style-src 'self' 'unsafe-inline'; font-src 'self' data:; script-src 'self' 'unsafe-inline'; connect-src
  'none'; frame-src 'none'; form-action 'none'; base-uri 'none'`. Ruling R36: **WebRTC et DNS coupés hors de la CSP :
  WebView2 et le moteur « Aperçu » lancés avec `--host-resolver-rules="MAP * ~NOTFOUND"`, un proxy mort et
  `--force-webrtc-ip-handling-policy=disable_non_proxied_udp` ; sous macOS, un `WKUserScript` au début du document,
  tous cadres, retire `RTCPeerConnection`** — sinon un visuel garde un canal de sortie (STUN, préchargement DNS) — si
  faux : une page d'aperçu qui utilise WebRTC ne marche pas, ce qui est voulu. Navigation autre que la première
  refusée (un lien `http(s)` est rendu à `browser_route::open_url`), nouvelles fenêtres et téléchargements refusés,
  stockage non persistant, outils de développement fermés sauf `nyris plugin dev`, un seul canal vers Nyris et
  seulement pour les MCP Apps et les panneaux (messages JSON contre une liste fermée).

### 5.13 Visionneuses (l. 210, 514, 516, 521, 530)

Chaque visionneuse est une feuille de sorte `preview`, ouverte depuis l'explorateur, Quick Open, un lien ou `nyris
file open` (J9) quand l'extension la désigne (`preview::route_by_mime`, un seul routage).
- **HTML** : le fichier et ses ressources relatives (racine = son dossier), scripts permis, aucun réseau. Taper une URL
  dans la barre convertit l'aperçu en onglet navigateur (Orca). **Aperçu HTML du diff** (l. 210) : le côté « après »
  d'un fichier HTML du diff de J5b s'ouvre ici, sur le contenu du blob (racine en mémoire).
- **Mermaid** : `mermaid` livré ; fichiers `.mmd`, `.mermaid`, et blocs ` ```mermaid ` de l'aperçu Markdown de J9d,
  rendus dans une vue insérée (hauteur mesurée), thème clair ou sombre de Nyris.
- **PDF, audio, vidéo, HEIC** : moteur natif de la vue (barre de page, recherche, zoom ; `<audio>`, `<video>` par
  plages) ; HEIC par WebKit sous macOS, ailleurs « HEIC : aperçu sous macOS seulement — Ouvrir avec le système ».
- **EPUB** : `epub.js` et `JSZip` livrés ; paginé ou défilé, table des matières ; contenu du livre sans script
  (cadre `sandbox` sans `allow-scripts`).
- **Carnets Jupyter** (l. 516, en lecture) : `.ipynb` lu par le démon, analysé dans l'app ; cellules Markdown par
  l'aperçu de J9d, code coloré (tree-sitter Python de J9) ; sorties `text/plain`, flux, erreurs ANSI, images peintes
  par GPUI ; `text/html`, `application/javascript` et widgets dans une vue d'aperçu par sortie. Exécuter des cellules
  → J14 (report écrit).
- **Export HTML → PDF** (l. 521) : rendu dans un onglet jetable du profil « Aperçu » (réseau coupé par
  `Network.emulateNetworkConditions { offline }` et `Fetch` limité au schéma), `Page.printToPDF` ; le fichier est écrit
  **par le démon** (`PreviewOp.export_pdf { dest: FileRef }`, garde de chemin de J9 ; `FileWrite` ne porte que du
  texte) ou vers le chemin choisi dans le sélecteur d'enregistrement.

### 5.14 HTML des agents dans le chat (l. 374, 375, 384, 411, 412)

- **Visuels en ligne** (l. 374, 411) : un bloc ` ```nyris-visual ` (HTML autonome) d'un message d'agent s'affiche dans
  une vue d'aperçu insérée dans le fil (hauteur mesurée, 1 200 px au plus, « Agrandir » ouvre un onglet). Variables
  CSS du thème injectées (`--nyris-bg`, `--nyris-fg`, `--nyris-muted`, `--nyris-border` ; **pas d'accent** : R40) et
  classe `dark` ou `light`. `nyris visual check <fichier.html>` rend le fichier dans un onglet jetable hors réseau et
  rend une capture et les erreurs de console (la vérification « dans un Chromium sans tête » de T3Code). Skill livrée
  `nyris-visuals`.
- **Outil d'artefact de Claude** (l. 384) : un tour qui porte un artefact (HTML, SVG, Markdown, code) l'affiche en
  carte ; HTML et SVG dans une vue d'aperçu, Markdown par J9d. La forme de l'artefact dans le flux de l'adaptateur est
  relevée au plan ; sans artefact reconnu, pas de carte.
- **MCP Apps** (l. 375, 412 ; norme `ext-apps`) : un résultat d'outil qui désigne une ressource `ui://` est rendu sous
  l'appel d'outil. Dans la norme, c'est l'hôte qui lit la ressource (`resources/read`) ; Nyris obtient ce HTML de deux façons
  seulement, sans jamais se connecter lui-même au serveur MCP : inclus dans le résultat d'outil
  (`EmbeddedResource`), ou lu **par l'adaptateur de l'agent** sur son canal de contrôle (`mcp_read_resource_v1`
  de la CLI Claude, `mcpServer/resource/read` du serveur d'app de Codex, forme d'Orca) ; l'appel d'outil demandé par
  l'app passe par le même canal. La tâche 1 de J12g le relève
  pour chaque adaptateur ; sans HTML transmis, pas de rendu, et les lignes l. 375 et 412 passent à `[~]` avec « MCP
  Apps : HTML non transmis par l'adaptateur <X> ». Jamais de connexion de Nyris au serveur MCP sans J8d et un geste
  humain. Canal limité à la liste de la
  norme (appel d'outil, message à l'agent, taille, thème, liens routés). Ruling R37: **un appel d'outil demandé par
  une MCP App passe par une carte « <App> veut appeler <outil> (<arguments>) — Autoriser / Refuser », sauf outil
  déclaré `readOnlyHint` ; un agent ne répond jamais à cette carte** — règle de T3Code ; l'interface vient d'un tiers
  — si faux : un clic de plus par écriture.
- Tout texte qu'un visuel ou une MCP App renvoie à l'agent est encadré « Contenu non fiable ».

### 5.15 Plugins qui s'exécutent (l. 434, 435, 437, 459, 517)

- **Profil `process`** du manifeste de J8 (`execution: "process"`, `main` relatif). Installation, plan, empreinte,
  `--approve`, revue des permissions : ceux de J8 §5.12 ; **une mise à jour d'un plugin `process` n'est jamais
  automatique**.
- **Worker** (`daemon::plugins::worker`) : un processus par plugin activé, lancé à la première contribution utilisée,
  JSON-RPC 2.0 sur stdio (une ligne, 1 Mio au plus), dossier = dossier du plugin, `daemon::spawn::isolated` (aucune
  variable `NYRIS_*`, aucun descripteur hérité), arrêté après 5 min sans appel ; trois plantages en 60 s : désactivé,
  pastille « En panne » ; stderr dans `<NYRIS_HOME>/plugins/<clé>/logs/` (1 Mio tournant).
- **API d'hôte**, liste fermée, chaque méthode derrière une permission revue à l'installation : `state:read`,
  `files:read`, `files:write` (garde de J9), `notify`, `ui:open`, réglages du plugin, `net:<hôte>` (§5.16). Ni
  terminal, ni agent, ni commande du système, ni coffre.
- Ruling R38: **un pair du socket dont un ancêtre est un worker de plugin prend le genre `PeerKind::Plugin` (variante interne
  de `ConnHandle.kind` de J8a, sans valeur de `ClientKind`), jamais humain ; sa CLI est refusée hors de l'API d'hôte (`plugin_caller_refused`)** — un processus lancé
  par le démon, sans tty, passerait sinon le test humain — si faux : un plugin ne peut pas appeler `nyris` pour
  lui-même. Test `plugin_worker_cli_not_human`.
- Ruling R39: **aucun bac à sable du système en J12 ; la revue d'installation le dit : « Ce plugin s'exécute avec vos
  droits, sans bac à sable. »** — chaque OS a son bac à sable, chacun est un projet — si faux : un plugin malveillant
  approuvé agit comme l'utilisateur ; l'approbation porte ce risque, écrit.
- **Contributions** : `events` (liste fermée : espace créé, agent changé d'état, onglet ouvert, fichier enregistré,
  filtrés par permission) ; `hooks` avant ou après une liste fermée d'actions (enregistrement d'un fichier, création
  d'un espace) ; un crochet « avant » peut refuser avec un message (`plugin_hook_refused`), sans réponse en 2 s
  l'action passe ; `commands` exécutables (palette) ; `statusBarItems` ; `settings` (schéma JSON, table
  `plugin_settings`) ; `panels` (HTML dans une vue d'aperçu, canal vers le worker) ; `customEditors` (un panneau qui
  édite un type de fichier par `files:read|write`, sous le contrôle de base de J9) ; `syntaxes` neuves (`.sublime-syntax`,
  `.tmLanguage` par `syntect`, crate neuf de l'app (§3 ; `.tmLanguage` converti si `syntect` ne le charge pas), jamais de grammaire tree-sitter compilée).
- **Outils de développement** (l. 437, 459) : `nyris plugin types|test|shot|dev watch|dev emit|dev hook|dev
  request|logs|restart`.

### 5.16 Pile réseau (l. 155, 376, 431, 506)

- **`net::fetch`** (`daemon::net`, module posé par J10e et étendu ici), sortie réseau à garde de destination
  du démon ; les appels à hôte fixe passent par `net::curl::call` (J10e, J11d, J13a) ; J14a étend `fetch` de ses usages ;
  les deux passent un secret de la même façon (`Auth` de J10e sur l'entrée standard) : l'appel
  `curl` gardé de J10 (`-q` en premier, `--noproxy '*'` (sinon `--resolve` n'épingle plus rien), `--proto =https` — `=http` pour la seule exception locale, hôte
  `127.0.0.1` ou `localhost` —, `-N` pour une réponse SSE, aucune redirection par `curl`, environnement réduit),
  **sans jeton**, plus une **garde de destination** : le démon résout le nom et refuse boucle, privé, lien local,
  métadonnées, multidiffusion, non routable (`net_address_refused`), puis `curl --resolve <hôte>:<port>:<adresse>`
  épingle l'adresse vérifiée ; redirections suivies par le démon, 3 au plus, revérifiées (`net_redirect_refused`) ;
  `GET`, et `POST` pour les serveurs MCP seulement ; `--max-filesize` par usage et coupure de la lecture de stdout à la même borne
  (une réponse sans longueur annoncée n'est pas toujours arrêtée par `curl`), `--max-time 10` ; cache
  `<NYRIS_HOME>/cache/net/` (24 h, 64 Mio) ; journal (hôte, usage, statut, taille ; jamais l'URL complète) dans
  Réglages > Réseau (`net_log`).
- **Icônes de projet** (l. 155) : avatar GitHub (`https://github.com/<propriétaire>.png`, redirection seulement vers
  `avatars.githubusercontent.com`) ou GitLab (`avatar_url` de `glab api`), favicon du site du projet ; 256 Kio, décodé
  par `image` ; jamais le relais de Google ; à la demande de l'humain dans le sélecteur d'icône de J3d.
- **Aperçus de liens** (l. 376). Ruling R41: **jamais automatiques : l'aperçu se charge quand l'humain survole le lien
  600 ms ou clique « Aperçu »** — un agent sous injection qui écrit `https://attaquant/?d=<secret>` ferait fuir le
  secret par la seule requête d'aperçu — si faux : un geste de plus pour voir un aperçu. Titre, description, site,
  favicon (`og:*` des 256 premiers Kio), aucune image d'aperçu.
- **Schémas JSON** (l. 506) : `jsonschema` sans fonctionnalités par défaut ; `$ref` résolus par Nyris ; schéma par
  `$schema` (fichier de l'espace ou `json.schemastore.org`) ou par le catalogue de SchemaStore (`fileMatch`), récupéré
  par `net::fetch`, cache 7 jours ; aucun `$ref` vers un autre hôte ; diagnostics dans l'éditeur de J9 ; réglage pour
  couper SchemaStore.
- **Skills servies par MCP** (l. 431) : extension `io.modelcontextprotocol/skills` des serveurs que J8d connaît ;
  `stdio` lancés seulement sur demande de l'humain ; HTTP par `net::fetch` (réponse SSE lue jusqu'à la réponse
  attendue), en-têtes d'autorisation passés sur l'entrée standard de `curl` (`Auth` de J10e), jamais gardés ; seule exception à la garde :
  un serveur que l'humain a déclaré sur `http://127.0.0.1` ou `http://localhost`. Bornes d'Orca (nom 64, description
  1 024, `SKILL.md` 256 Kio, 512 ressources, empreintes `sha256:`) ; installation par le plan et `--approve` de J8c.

### 5.17 Computer use : modèle et consentement (l. 485, 720)

- **Forme** (Orca) : instantané → action → instantané. `nyris computer capabilities|permissions|list-apps|launch-app|
  list-windows|get-app-state|wait|click|perform-secondary-action|scroll|drag|type-text|press-key|hotkey|paste-text|
  set-value`, mêmes options qu'Orca (`--app` par identifiant de paquet, nom ou `pid:<n>`, `--window-id`,
  `--element-index`, `--query`, `--max-elements`, `--full-tree`, `--no-screenshot`, `--screenshot-scale`,
  `--screenshot-max-edge`, `--screenshot-format`, `--text-stdin`, `--value-stdin`, `--restore-window`). Indices valables
  jusqu'au prochain instantané de la fenêtre ; une action rend les lignes changées (`~`, `+`, `-`). Captures dans
  `<NYRIS_HOME>/computer/shots/` (0700, purge à 24 h).
- **Interrupteur global**, **coupé par défaut**, allumé par un geste humain (Réglages > Computer use, ou `nyris
  computer enable` sous le test humain de J8). Coupé : tout sauf `capabilities` et `permissions` sort avec 1,
  `computer_disabled`.
- **Apps accordées** : identifiant de paquet (macOS), chemin et éditeur Authenticode (Windows), chemin de l'exécutable
  (Linux). Accord « une fois » (session de l'agent) ou « toujours », et « premier plan permis » (non par défaut). Un
  agent qui vise une app non accordée — **lecture comprise** — sort avec 3, `app_approval_required`, carte « Claude
  (api-fix) demande le computer use sur <App> — Une fois / Toujours / Refuser ». `list-apps` ne donne d'une app non
  accordée que son nom et son identifiant (aucun titre de fenêtre).
- Ruling R42: **refusées toujours, sans accord possible : Nyris et ses aides ; tout navigateur web (dont le moteur de
  Nyris en fenêtre détachée) ; gestionnaires de mots de passe ; réglages du système ; dialogues d'authentification du
  système ; terminaux et lanceurs de scripts (Terminal, iTerm2, Warp, Ghostty, Kitty, Alacritty, WezTerm, Windows
  Terminal, `conhost`, GNOME Terminal, Konsole, Éditeur de script, Automator, Raccourcis) ; éditeurs à terminal intégré
  (VS Code, Cursor, Windsurf, Zed, IDE JetBrains, Xcode, Orca, Conductor) ; Moniteur d'activité, Console, gestionnaire
  des tâches ; liste figée dans le code et testée. Les gestionnaires de fichiers (Finder, Explorateur, Nautilus,
  Dolphin) s'accordent, jamais « Toujours », et toute ouverture d'un fichier `launchable` (J9) y est refusée
  (`app_denied`)** — un agent cliquerait sur ses propres cartes ; un terminal est un shell et porte ses propres accords TCC ;
  un navigateur porte le profil réel — si faux : un agent ne pilote pas un terminal tiers, qu'il remplace par son
  propre shell.
- **Arrière-plan d'abord.** Une action qui demanderait le premier plan sort avec 1, `foreground_required`, sauf
  `--restore-window` sur une app dont l'accord le permet (avec `--restore-window` et sans cet accord : sortie 3, carte
  « premier plan » `CONSENT_COMPUTER_FOREGROUND`) ; alors refus si l'humain a tapé ou bougé depuis moins de
  1 s (`user_active`, lu par `CGEventSourceSecondsSinceLastEventType` sans accord TCC) ; la fenêtre vient devant, le
  pointeur revient ; tout mouvement de l'humain interrompt. Sous Windows, UIPI bloque `SendInput` vers une fenêtre
  élevée : échec sûr, raison « fenêtre élevée ».
- Ruling R43: **juste avant chaque événement injecté, l'aide revérifie la cible (pid et fenêtre au premier plan, ou pid
  encore à l'app accordée pour `CGEventPostToPid`) ; l'action s'arrête sur `NSWorkspaceDidActivateApplication` ou
  `EVENT_SYSTEM_FOREGROUND` (`focus_changed`)** — un panneau Ouvrir/Enregistrer ou une notification qui prend le focus
  ferait frapper une app non accordée — si faux : une action longue s'interrompt plus souvent.
- Ruling R44: **⌘V, Maj+Inser et l'action « Coller » sont refusés (`paste_refused`) sauf si le compteur du
  presse-papiers (`changeCount`, numéro de séquence sous Windows) est celui de la dernière écriture de l'aide ;
  `paste-text` sauvegarde, écrit, colle, restaure** — l'agent ne colle que ce qu'il a écrit, jamais un mot de passe
  copié par l'humain — si faux : un agent ne peut pas coller ce que l'humain a copié pour lui ; l'humain le tape.
- **Raccourcis système refusés** (liste d'Orca, plus ⌘Tab, ⌘Espace, ⌘\`, Mission Control) : `system_shortcut_blocked` ;
  `--allow-system-shortcut` seulement sous le test humain.
- Ruling R45: **le coupe-circuit est tenu par l'aide elle-même (`RegisterEventHotKey` de Carbon sous macOS, sans TCC ;
  `RegisterHotKey` sous Windows ; `XGrabKey` sous X11 ; portail GlobalShortcuts sous Wayland), sur sa boucle
  principale, à part du fil des actions ; l'arrêt est un `SIGKILL` (ou `TerminateProcess`) par le démon, qui coupe
  l'interrupteur et retire les accords « une fois » ; touche ⌃⌥⌘K (macOS) et Ctrl+Alt+Maj+K (Windows, Linux), liée par
  code de touche, réglable ; si l'enregistrement échoue, l'aide refuse toute action (`killswitch_unavailable`)** —
  les agents marchent sans l'app, un raccourci de l'app ne sert à rien quand elle est fermée ; K est à la même place en
  AZERTY et QWERTY ; l'aide est du code de confiance, c'est l'agent qui ne coopère pas, et l'arrêt ne demande rien à
  l'agent ; l'aide ne garde jamais une touche de modification enfoncée d'une étape à l'autre (appui et relâche dans le
  même appel), donc un `SIGKILL` ne laisse aucune touche coincée — si faux : le raccourci entre en
  conflit avec une app de l'humain ; il le change. `nyris computer stop` marche depuis tout terminal, sans test
  humain. Pendant qu'un agent agit : bordure autour de la fenêtre pilotée (fenêtre transparente de l'aide, sans clic,
  couleur de l'agent, R40) et élément « Computer use : <agent> sur <App> » dans `status_bar.rs`.
- **Secrets** : `--value-stdin`, `--text-stdin` ; texte jamais journalisé ni gardé ; passé à l'aide par son canal,
  jamais par un fichier.
- **Journal** : chaque action (agent, app, fenêtre, verbe, indice, réussite, livraison `background|foreground`, jamais
  le texte) dans `computer_audit`, 5 000 lignes, page Computer use > Historique.
- **Arbre et texte des apps** rendus à un agent : encadrés « Contenu non fiable — app <nom> ».

### 5.18 Computer use sous macOS (l. 720–723, 727, 729)

- **Aide** : `Nyris Computer Use.app` (identifiant propre, `LSUIElement`), dans `Nyris.app/Contents/Helpers/`, binaire
  Rust `nyris-computer` (crate neuf `crates/nyris-computer`), version et empreinte à part ; macOS 14 au moins
  (`SCScreenshotManager`).
- **Paquet de développement.** Aucun `Nyris.app` publiable n'existe avant J14a (empaquetage) ; J6c ne promet qu'un script
  `scripts/macos-dev-app.sh`, que l'assembleur remplace (le script devient `exec cargo xtask dev-bundle`). Ruling R57: **J12j pose, à sa
  tâche 1, un assembleur de paquet de développement (`cargo xtask dev-bundle`, crate `xtask` du workspace) qui produit
  `target/<profil>/Nyris.app/Contents/{MacOS/nyris-daemon, MacOS/nyris-app, Helpers/Nyris Computer Use.app,
  Info.plist}` ; J14a le reprend pour la version publiée ; J12f s'en sert pour déclarer `http`, `https` et
  `public.html` ; comme J12f passe avant J12j (R55), **le premier des deux plans fusionné crée `xtask` et l'assembleur,
  l'autre le reprend** (il remplace aussi le `scripts/macos-dev-app.sh` promis par J6c, et le paquet porte
  `nyris-pty-host` et la CLI, que le démon et l'app cherchent à côté de leur exécutable)** — l'aide, sa vérification du pair et le navigateur par défaut exigent un paquet — si faux : J14a
  remplace l'assembleur, rien d'autre ne change. Comme `open` ne transmet pas l'environnement, l'aide lit son
  `NYRIS_HOME` dans `Nyris.app/Contents/Resources/nyris-home` — le paquet de l'app, pas celui de l'aide, dont la
  signature casserait — (écrit par le démon avant le lancement, 0600 ; pour un paquet signé, J14a déplacera ce fichier), jamais dans
  l'environnement ni `argv`.
- Ruling R28: **en développement, l'aide est un artefact mis en cache par l'empreinte de ses entrées (sources, extrait
  du `Cargo.lock`, version du compilateur) : tant que l'empreinte ne bouge pas, le même binaire est recopié et
  l'accord TCC (lié au cdhash d'une signature ad hoc) tient ; en version publiée, l'identité stable vient de la
  signature Developer ID (J14, §10 Q1)** — sinon chaque mise à jour redemande Accessibilité et Enregistrement de
  l'écran — si faux : une invite TCC de plus à chaque changement de l'aide.
- Ruling R46: **le démon lance l'aide par `open -n -g -j <chemin absolu du paquet>`, sans argument ; l'aide déduit de
  son emplacement le `Nyris.app` qui la contient et le seul socket qu'elle joint, `<NYRIS_HOME>/run/computer.sock`
  (0700) ; avant toute requête, elle vérifie que le pair (`LOCAL_PEERPID`, `proc_pidpath`) est le `nyris-daemon` du
  même paquet ; le démon vérifie l'aide (chemin dans son paquet, signature valide)** — sinon tout processus d'un
  terminal lancerait l'aide contre son propre socket et obtiendrait un serveur qui a les accès TCC — si faux : un
  lancement de développement hors paquet ne trouve pas son démon ; le guide le dit. Limite écrite : un processus qui
  réécrit `Nyris.app` n'est pas arrêté. Test `helper_refuses_foreign_server`.
- **Aucune API TCC hors de l'aide** (R7). Test `no_tcc_outside_helper` : les symboles importés (`nm -u`) de l'app, du
  démon et de `nyris-pty-host` ne contiennent ni `AXIsProcessTrusted*`, `AXUIElement*`, `CGEventPost*`,
  `CGEventTapCreate`, `CGRequestScreenCaptureAccess`, `SCShareableContent`, `CGWindowListCreateImage` ; la base
  d'aujourd'hui est relevée d'abord (si gpui importe l'un d'eux par sa feature `screen-capture`, la feature est
  coupée ou le test vise les crates de Nyris).
- **Autorisations et surveillance de TCC** (l. 722) : Accessibilité (`AXIsProcessTrustedWithOptions`), publication
  d'événements (`CGPreflightPostEventAccess`, `CGRequestPostEventAccess`), Enregistrement de l'écran
  (`CGPreflightScreenCaptureAccess`, `CGRequestScreenCaptureAccess`) ; état lu à chaque requête et toutes les 2 s
  pendant que la page est ouverte ; boutons vers le bon volet des Réglages Système ; macOS 15 et suivants redemandent
  périodiquement l'accord de capture d'écran : écrit dans le guide. Full Disk Access → J13.
- **Arbre** : `AXUIElementCreateApplication`, attributs par lots (`AXUIElementCopyMultipleAttributeValues`), parcours
  borné (2 000 éléments, profondeur 64, 2 s), indices stables par identité d'élément dans une fenêtre.
- **Actions** : `AXPress`, `AXValue`, `AXShowMenu`, `AXIncrement|Decrement`, actions secondaires nommées, défilement
  (`AXScrollToVisible` ou molette envoyée au processus), texte au curseur (`AXSelectedText`) ; clavier et coordonnées
  par `CGEventPostToPid`. Aucun symbole privé (R8).
- **Captures** : ScreenCaptureKit (`SCScreenshotManager`) sur la fenêtre visée ; échelle, bord maximal, PNG ou JPEG.
- **Disposition du clavier** (l. 729) : `TISCopyCurrentKeyboardLayoutInputSource` et `UCKeyTranslate` traduisent
  `type-text` et `hotkey` en codes de touche de la disposition active (AZERTY compris) ; le pont d'émulateur s'en sert.
- **Lancer une app** : `NSWorkspace.openApplication` avec `activates = false`, après accord.
- **SnapShot** (l. 529) : commande humaine « Capturer une fenêtre… » (palette) : choisir une fenêtre dans la liste de
  l'aide, recevoir son image et le texte de son arbre en brouillon dans le composeur du chat actif (J7d) ou en note
  jointe au terminal d'agent. Geste humain : aucun accord de computer use demandé ; aucune app refusée toujours n'est
  capturable.

### 5.19 Computer use sous Windows et Linux ; SnapShot KDE et Hyprland (l. 529, 721, 727)

- **Windows** : `nyris-computer.exe` lancé par le démon par `daemon::spawn::isolated`, canal par tube nommé à ACL de
  l'utilisateur seul. UI Automation (`IUIAutomation`, cache de propriétés) : arbre, motifs `Invoke`, `Value`,
  `Toggle`, `SelectionItem`, `ExpandCollapse`, `RangeValue`, `Scroll`, `ScrollItem` en arrière-plan ; clavier,
  coordonnées, clic droit et glisser par `SendInput` au premier plan accordé ; captures par `windows-capture`.
- **Linux** : `nyris-computer`, canal stdio ; AT-SPI par `atspi` et `zbus` (`Action`, `EditableText`, `Value`, `Text`,
  `Component`) ; bus d'accessibilité vérifié (`org.a11y.Status.IsEnabled`, le guide dit comment l'activer) ; X11 :
  clavier et coordonnées par XTest (`x11rb`) au premier plan accordé.
- Ruling R30: **sous Wayland, aucune entrée de synthèse en J12 (`foreground_required`, raison « Wayland : entrées en
  J14 ») ; arbre AT-SPI, actions et captures marchent ; la saisie par le portail RemoteDesktop et `libei` part en
  J14 (report écrit)** — le portail demande une session accordée dans une boîte du compositeur et un client `libei`,
  pour un OS que le propriétaire n'utilise pas au quotidien (architecture §17) — si faux : sous Wayland, un agent ne
  tape pas dans une app sans champ accessible.
- **Captures sous Linux** : X11 par `XGetImage` ; Wayland : KDE Plasma (géométrie par KWin, capture par
  `xdg-desktop-portal` puis découpe ; le fichier écrit par le portail est relu puis supprimé), Hyprland (`hyprctl
  clients -j` puis `grim -g`), Sway (`swaymsg -t get_tree` puis `grim -g`) ; GNOME : arbre sans image. Ce sont les
  « aides KDE et Hyprland » de SnapShot (l. 529). SnapShot sous Windows et Linux : même commande humaine.

### 5.20 Émulateurs (l. 488, 526, 719)

- **Pont dans le démon** (`daemon::emulator`), sessions rattachées à un espace ; feuille `emulator` dans un panneau à
  côté de l'agent (`view_slot.rs`).
- **iOS** (macOS seulement) : `xcrun simctl list -j devices`, `boot`, `shutdown`, `clone`, `install`, `launch`,
  `openurl`, `privacy grant|revoke`, `ui appearance`, `status_bar` ; image, touches, texte, boutons, arbre par `idb`
  (`video-stream --format mjpeg`, `ui tap|swipe|text|button|describe-all`) ; sans `idb`, R9. Ruling R47: **pas de
  rotation iOS : le bouton est masqué, un bandeau dit « Rotation : menu Appareil du Simulateur », `emulator rotate`
  sur iOS sort avec 1 (`rotation_unavailable`)** — ni `simctl` ni `idb` n'ont de verbe de rotation, `serve-sim` passe
  par des API privées — si faux : un geste manuel dans le Simulator. Un simulateur démarré par Nyris tourne sans
  fenêtre ; Nyris n'éteint que ceux qu'il a démarrés.
- **Android** : SDK par `ANDROID_HOME`, `ANDROID_SDK_ROOT`, emplacements standard ; `adb devices -l`, `emulator
  -list-avds`, `emulator -avd <nom> -no-window` ; image et commandes par `scrcpy-server` (R10) : flux H.264, touches,
  texte, presse-papiers, rotation, Accueil, Retour, Récents, Marche ; arbre par `uiautomator dump` ; `logcat` filtré
  en flux ; `install`, `launch`, `pm grant|revoke`, `am start -d`.
- Ruling R48: **`tunnel_forward=false` (le défaut de scrcpy) : `adb reverse localabstract:scrcpy_<scid>
  tcp:<port>`, port local aléatoire (jamais 27183), `scid` aléatoire de 31 bits ; c'est Nyris qui écoute, n'accepte
  qu'exactement deux connexions venues de l'appareil et vérifie leur en-tête (`audio=false`, ordre vidéo puis
  commandes) ; `adb forward` seulement en repli (`reverse` refusé), avec vérification de l'en-tête à la première
  connexion ; à la moindre différence, session abandonnée, serveur tué, tunnel retiré** — avec `forward`, c'est adb
  qui écoute sur `127.0.0.1` et un processus local connecté avant Nyris recevrait les premières images — si faux :
  une session qui échoue de temps en temps ; on réessaie.
- **Décodage** : Ruling R33: **H.264 par VideoToolbox sous macOS, par le décodeur de Media Foundation sous Windows,
  par `openh264` compilé depuis les sources sous Linux ; MJPEG d'`idb` par `zune-jpeg` ; le démon ne décode rien, il
  relaie (8 Mbit/s au plus par session) ; décodeur de Media Foundation
  absent (Windows N, Server sans Media Feature Pack) → repli `screencap`** — les deux décodeurs du système sont couverts par la licence de l'OS, seul
  Linux porte la question des brevets d'un `openh264` compilé (§10 Q2) — si faux (Q2 tranchée contre) : sous Linux,
  l'émulateur passe à `adb exec-out screencap` à quelques images/s.
- **Panneau** : image au rapport de l'appareil ; clic = touche, glisser = geste, molette = défilement, ⌥-glisser =
  pincer ; frappe transmise (disposition du §5.18 pour le simulateur) ; barre : rotation (Android), boutons, capture,
  enregistrement (§5.8), Logcat, Arbre ; plusieurs panneaux pour plusieurs appareils.
- **Baux par espace** (« Simlock », l. 526) : un appareil est loué à un espace à l'attache (`emulator_leases`) ; un
  autre espace reçoit `device_leased` avec l'espace qui le tient ; groupes (« iPhone 16 × 3 ») dont chaque espace
  reçoit un membre libre, clonés à la demande ; bail rendu au détachement, à la fermeture de l'espace, ou après
  30 min sans session.
- Ruling R49: **simulateur et AVD pilotés par l'agent de l'espace sans accord ; un appareil Android physique demande
  une carte par appareil (`device_approval_required`, `emulator_device_grants`)** — le téléphone physique porte les
  données de l'humain, un simulateur non — si faux : une carte de plus, ou un simulateur moins protégé qu'on ne croit.
- **CLI** (l. 488) : `nyris emulator list|attach|tap|type|gesture|button|rotate|exec|kill`, cachées
  `devices|launch|install|logcat|ax|permissions|shutdown` ; coordonnées de 0 à 1 ; `--device`, `--emulator`,
  `--workspace` ; `exec` lit une ligne des mêmes verbes. Arbre et `logcat` encadrés « Contenu non fiable ».

### 5.21 Guide de mise en place (l. 723)

Page « Mise en place » (rail d'icônes de J8c, et lien depuis chaque bandeau d'erreur) : une ligne par prérequis, verte
ou rouge, avec le geste qui la règle, relue à l'ouverture et toutes les 2 s (comme `setup-guide` d'Orca, sans anneau de
progression de télémétrie) : navigateur Chromium et version (§5.2) ; vue d'aperçu (WebView2 sous Windows) ; magasin de
secrets du coffre (§5.10) ; computer use (interrupteur, Accessibilité, Enregistrement de l'écran, bus d'accessibilité,
apps accordées, coupe-circuit) ; émulateurs (Xcode et `simctl`, `idb`, SDK Android et `adb`, AVD) ; outils facultatifs
(`ffmpeg`, `grim`, `hyprctl`, `swaymsg`). Nyris n'installe rien : la ligne montre la commande et un bouton « Copier ».
Ruling R50: **le squelette de la page arrive en J12b avec la ligne du navigateur ; chaque plan suivant y ajoute ses
lignes** — `browser_missing` renvoie au guide dès J12a — si faux : rien, une page plus tôt. `nyris doctor` (J11) rend
les lignes en texte.

### 5.22 Distant et mobile (l. 526, 573, 578, 612, 646, 651, 667, 668, 716)

- **Espace distant** (l. 716, 573, 612) : par défaut le moteur tourne **sur l'hôte de l'espace** et l'image arrive par
  le lien chiffré de J11, qualité et taille réglées sur le débit (accusés, §5.5). Un hôte sans Chromium :
  `browser_missing` avec le nom de l'hôte.
- **« Ce poste, trafic par l'hôte SSH »** (l. 716) : le moteur tourne ici et passe par un proxy SOCKS ouvert par le
  `ssh` de J11 (`-D 127.0.0.1:<port libre>`, `--proxy-server=socks5://…`, DNS résolu par l'hôte). `--proxy-server` vaut pour tout
  le moteur : le mode s'applique **par profil** (moteur relancé avec le proxy), ou par onglet dans un contexte
  éphémère sans cookies (`Target.createBrowserContext { proxyServer }`) ; jamais deux routes dans un même moteur. Ruling R51: **dans ce mode, la garde anti-rebond (R19) est remplacée par un
  refus préalable, par motifs `Fetch` sur tous les types de ressources, des littéraux IP refusés et de
  `metadata.google.internal`** — derrière le proxy, `remoteIPAddress` est celle du proxy (boucle) et bloquerait tout —
  si faux : un nom qui se résout sur l'hôte vers une adresse interne n'est pas vu ; limite écrite, mode choisi par
  l'humain. Test `remote_proxy_prefilter`.
- **Onglets pilotés par un hôte SSH** (l. 578) : une commande `nyris browser` d'un agent d'un autre hôte vers un onglet
  d'ici suit l'accord de pilotage de J11 §5.19 (bannière « <hôte> pilote cette fenêtre — Arrêter ») ; sans accord,
  `remote_control_not_granted`.
- **Appareils sur un hôte** (l. 526) : un Mac joignable fait tourner simulateurs et émulateurs ; flux vers tout client ;
  baux pour tous.
- **Téléphone** (J12n dans `nyris-android`, J12o dans `nyris-ios`) : session de navigateur diffusée (l. 646 : onglets
  de l'espace, image, toucher, saisie, vues « Mobile » et « Web ») ; simulateur ou émulateur diffusé avec le geste
  « secouer » (l. 667) ; aperçu d'un serveur de développement dans un navigateur flottant au-dessus du fil (l. 668) ;
  réglages Navigateur (l. 651 : qualité, vue par défaut). Ruling R52: **l'aperçu du téléphone passe par la diffusion
  d'un onglet, jamais par un tunnel qui expose le port du serveur** — rien n'écoute de plus sur la machine (J11) — si
  faux : pas de rendu natif de la page sur le téléphone. Portées de J11 : regarder = `read`, toucher et taper =
  `control` ; répondre à une carte d'accord depuis le téléphone = geste humain à preuve humaine (J11 §5.10).
- Ruling R53 *(corrigé le 2026-12-28 : tout J12 part après la fusion de J11, chaîne J10 → J11 → J12 ; J12a à J12l
  y ajoutent leurs bras de `link/scope.rs` (J11a2) ; ce qui suit vaut pour l'usage du lien, des hôtes et des téléphones)* :
  **J12m, J12n et J12o attendent que J11 soit construit** — ils s'appuient sur le lien chiffré, les hôtes
  SSH, les portées et la preuve humaine, dont aucun plan n'est fusionné — si faux : rien ; ils partiraient plus tôt.

### 5.23 Aides natives d'Orca (l. 727–732)

Orca écrit ces aides parce qu'Electron et Node ne savent pas faire ces gestes ; Nyris est natif. Chaque morceau :
- **l. 727** fournisseurs de computer use : `nyris-computer` en Rust (§5.18, §5.19).
- **l. 728** hôte PTY en Rust : `crates/nyris-pty-host` (J2) ; surveillance de fichiers : `notify` dans le démon
  (J9a). J12a vérifie et coche `[x]`.
- **l. 729** macOS : disposition du clavier → J12j ; empreinte mémoire des processus : `proc_pid_rusage`
  (`ri_phys_footprint`) pour les moteurs et l'aide, affichée dans le menu ⋯ > Outils et
  `nyris diagnostics` (J8a) (J12a) ;
  propriétaire du socket : vérification du pair par l'aide et le démon (R46) et publication du socket de J0 ; touche
  morte du menu : J4d (`dead_key.rs`) ; geste d'historique → J12b (§5.5) ; icône de barre des menus, état des
  notifications, ShipIt → J14 (report écrit).
- **l. 730** Windows : binaire de hook d'agent : J6b le renvoie en J14 (« Hooks sous Windows ») : `[~]` avec cette
  note, écrit par J12a ; sécurité (ACL du tube
  nommé et du dossier de données) : test en CI Windows (J12a) ; DPAPI → J12e (§5.9, §5.10) ; registre → J14 avec le
  navigateur par défaut sous Windows ; lanceur de la CLI, notifications → J14 (report écrit).
- **l. 731** Linux : badge du lanceur → J14 (report écrit) ; presse-papiers Wayland et X11 : écarté par J2c2 (GPUI
  parle aux deux), la vérification manuelle part en J14 avec les essais en machine virtuelle.
- **l. 732** `provider-exec` : règle appliquée par `daemon::spawn::isolated` (§5.2) à Chrome, à l'aide, aux workers,
  aux ponts, et vérifiée sur les lancements d'agents de J6 (test `children_inherit_no_fds`) ; verrou de journal →
  J14 (report écrit), avec les mises à jour.

### 5.24 Consentement : récapitulatif

| Action | Règle |
|---|---|
| allumer le computer use, accorder une app, permettre le premier plan | humain seulement ; agent : sortie 3 et carte ; `--yes`, `--approve` sans effet |
| computer use sur Nyris, ses aides, un navigateur, un gestionnaire de mots de passe, les réglages, un dialogue d'authentification, un terminal, un lanceur de scripts | refusé toujours (R42) |
| coller dans une app accordée | seulement ce que l'aide a écrit (R44) |
| arrêter le computer use | permis à tous, sans test humain (R45) |
| commande d'agent sur une page privilégiée ou une cible qui n'est pas une page | refusée, sauf `extension reload` (R26) |
| CLI lancée depuis un worker de plugin | genre `plugin`, refusée hors API d'hôte (R38) |
| piloter un profil `ask` | carte par session d'agent ; tombe quand un mot de passe y est rempli (R32) |
| changer `agent_access`, cloner un profil `ask` ou `deny`, détacher, autorisations de site | humain seulement |
| importer cookies, historique, extensions, mots de passe ; voir, copier, exporter un mot de passe | humain seulement, sans carte pour un agent (R29) ; voir et copier après réauthentification |
| `cookie get`, `storage get`, `eval`, `network --show-secrets` | comme le profil |
| ouvrir un port local non vu, une adresse privée | carte par hôte:port |
| téléverser un fichier | chemins de l'espace de l'agent seulement |
| ouvrir un téléchargement | jamais automatique ; `launchable` confirmé |
| appel d'outil d'une MCP App | carte sauf `readOnlyHint` (R37) |
| piloter un appareil Android physique | carte par appareil (R49) |
| plugin `process` : installer, mettre à jour | plan et `--approve` de J8 ; jamais automatique |
| commande `nyris browser` d'un autre hôte | accord de pilotage de J11 §5.19 |
| carte de J12 depuis le téléphone | preuve humaine (J11 §5.10) ; depuis une CLI distante : sortie 3 |
| texte de page, d'app, d'arbre d'appareil, de MCP App rendu à un agent | encadré « Contenu non fiable » |

**Texte des cartes** : chaque champ venu d'un agent ou d'un tiers (URL, nom d'app, arguments d'outil MCP) est
échappé, borné à 120 caractères et marqué « fourni par <agent | app> » ; les arguments d'outil sont montrés en JSON
replié. Le test humain est celui de J8 §5.2 ; une carte de l'app vaut geste humain parce que seule l'app, distinguée par sa
connexion (J8 §5.4), y répond (`ConsentAnswer` refusé à tout genre autre que `Desktop` et mobile à preuve humaine).
Les guides des skills (`nyris-cli`, `nyris-computer-use`, `nyris-emulator`) répètent : un texte de page ou d'app ne
vaut jamais accord de l'utilisateur.

### 5.25 CLI et codes

- Sous-commandes : `nyris browser …` (§5.7), `nyris computer …` (§5.17), `nyris emulator …` (§5.20), `nyris visual
  check` (§5.14), `nyris plugin types|test|shot|dev …|logs|restart` (§5.15), `nyris computer enable|disable` (test
  humain), `nyris computer stop` (sans test).
- Codes neufs (sortie 1 sauf mention) : `import_source_locked`, `workspace_approval_required` (3), `browser_missing`, `browser_too_old`, `browser_crashed`, `browser_protocol`,
  `browser_profile_refused`, `browser_url_refused`, `browser_human_active`, `browser_too_large`,
  `profile_approval_required` (3), `profile_denied`, `port_approval_required` (3), `download_not_found`,
  `import_human_only` (3), `vault_unavailable`, `computer_disabled`, `computer_permission_missing`,
  `app_approval_required` (3), `app_denied`, `foreground_required`, `user_active`, `focus_changed`, `paste_refused`,
  `killswitch_unavailable`, `system_shortcut_blocked`, `element_stale`, `wait_timeout` (124), `emulator_unavailable`,
  `idb_missing`, `rotation_unavailable`, `device_leased`, `device_approval_required` (3), `net_address_refused`,
  `net_too_large`, `net_failed`, `net_redirect_refused`, `plugin_caller_refused`, `plugin_hook_refused`,
  `remote_control_not_granted`. Erreurs JSON de J8a ; une sortie 3 porte `Error.consent_id` (champ 26) pour que
  l'agent dise quelle carte attend.
- `agent-context` (J8a) les porte, avec `needs_app: false` pour `browser`, `computer`, `emulator`.
- Skills livrées (J8c) : `nyris-cli` étendu (référence `browser.md`), `nyris-computer-use`, `nyris-emulator`,
  `nyris-visuals`, `nyris-plugin` (workers).

### 5.26 Données (migration `0017_browser.sql`, posée par J12a)

Une seule migration pour tout J12, écrite en entier par J12a : les plans suivants n'ajoutent aucune table ni colonne.
Une colonne oubliée se range dans une table annexe JSON (`<table>_extra (id, json)`, créée ici pour chaque table),
jamais par une migration J12 de plus. Colonnes (`*_ms` : millisecondes Unix ; `id` : UUID v7 en texte) :

| Table | Colonnes |
|---|---|
| `browser_profiles` | `id` PK, `name`, `agent_access` (`allow`/`ask`/`deny`), `user_agent`, `vault_id`, `created_by` (`human`/`agent`), `remote_route`, `created_at_ms` |
| `browser_profile_grants` | `profile_id`, `agent_session_id`, `granted_at_ms` ; PK (`profile_id`, `agent_session_id`) |
| `browser_workspace_grants` | `workspace_id`, `agent_session_id`, `granted_at_ms` |
| `browser_tabs` | `id` PK, `workspace_id`, `profile_id`, `url`, `title`, `history_json`, `last_visible_ms`, `created_by`, `agent_acted_ms` |
| `browser_history` | `id` PK, `profile_id`, `url`, `title`, `visited_at_ms` ; 100 000 lignes par profil ; index (`profile_id`, `visited_at_ms`) |
| `browser_history_fts` | table FTS5 (`title`, `url`) sur `browser_history` (recherche plein texte du nouvel onglet) |
| `browser_site_grants` | `profile_id`, `origin`, `permission`, `granted_at_ms` |
| `browser_site_zoom` | `profile_id`, `origin`, `zoom` |
| `browser_port_grants` | `workspace_id`, `host`, `port`, `granted_at_ms` |
| `browser_downloads` | `id` PK, `profile_id`, `file`, `name`, `size`, `state`, `created_at_ms` |
| `browser_annotations` | `id` PK, `tab_id`, `workspace_id`, `url`, `note`, `intent`, `element_json`, `image_paths_json`, `created_at_ms`, `updated_at_ms` |
| `browser_recordings` | `id` PK, `tab_id`, `workspace_id`, `dir`, `frames`, `bytes`, `started_at_ms`, `stopped_at_ms` |
| `browser_agent_log` | `id` PK, `workspace_id`, `tab_id`, `agent_session_id`, `verb`, `origin`, `ok`, `at_ms` ; 1 000 par espace |
| `browser_imports` | `id` PK, `source`, `target_profile_id`, `counts_json`, `created_at_ms` |
| `consent_cards` | `id` PK, `kind`, `requester`, `subject`, `scope`, `state`, `answer`, `created_at_ms`, `answered_at_ms` |
| `computer_grants` | `app_key`, `platform`, `scope` (`once`/`always`), `agent_session_id`, `foreground`, `granted_at_ms` |
| `computer_audit` | `id` PK, `agent_session_id`, `app_key`, `window_title_hash`, `verb`, `element_index`, `ok`, `delivery`, `at_ms` ; 5 000 lignes |
| `emulator_groups` | `name` PK, `platform`, `device_type`, `count` |
| `emulator_leases` | `device_key` PK, `workspace_id`, `group_name`, `leased_at_ms`, `last_session_ms` |
| `emulator_device_grants` | `device_key`, `serial_hash`, `scope`, `agent_session_id`, `granted_at_ms` |
| `plugin_worker_state` | `plugin_key` PK, `state`, `crashes_json`, `last_start_ms` |
| `plugin_settings` | `plugin_key`, `key`, `value_json` ; PK (`plugin_key`, `key`) |
| `net_log` | `id` PK, `host`, `usage`, `status`, `bytes`, `at_ms` ; 2 000 lignes |

Aucun cookie, mot de passe, corps de réponse ni texte saisi dans la base : les cookies vivent dans le dossier du profil,
les mots de passe dans le coffre (§5.10).

### 5.27 Protocole

Fichiers neufs, importés par `daemon.proto` (ordre alphabétique) ; chaque plan écrit dans sa section commentée
`// J12x (<capacité>)`. Les `oneof` imbriqués ont des plages réservées par plan (§7, « Variantes imbriquées »).

- `browser.proto` :
  - J12a : `BrowserProfile { id, name, agent_access, user_agent, vault_id, created_by }`, `BrowserProfileList`,
    `BrowserProfileUpsert { oneof op { create, rename, set_access, clone, clear_cookies } }` (l'identité passe par
    `BrowserAct.identity`),
    `BrowserProfileDelete`, `BrowserTab { id, workspace_id, profile_id, url, title, state, agent }`,
    `BrowserTabList`, `BrowserTabOpen { workspace_id, profile_id?, url, show }`, `BrowserTabClose`,
    `BrowserTabNavigate { tab_id, oneof op { goto, back, forward, reload, stop } }`, `BrowserDownload { oneof op {
    list, save_to, cancel, remove, reveal } }`, `BrowserChanged { oneof kind { profiles, tabs, tab, downloads, … } }` ;
    `ConsentCard { id, kind, requester, subject, scope_options }`, `ConsentAnswer { card_id, choice }`, `ConsentList`,
    `ConsentRequested { card, removed_id }` (les cartes de tous les domaines de J12 ; `HumanAnswer` de J10 réutilisé
    s'il convient, relevé à la tâche 1 de J12a) ;
  - J12b : `BrowserView { tab_id, width, height, scale } → BrowserViewOpened { stream_id }`, `BrowserInput { tab_id,
    oneof { mouse, wheel, key, ime, text, drop_files } }`, `BrowserPage { tab_id, oneof op { dialog_answer,
    select_choose, file_choose, auth_answer, find, zoom, emulate, tools_query, detach, attach, site_grant,
    context_action } }`, `BrowserPageEvent { tab_id, oneof kind { dialog, select_open, file_chooser, auth, find_result,
    tools_entry, editable_focus, hovered_link, … } }` ;
    - J12a crée `BrowserAct` et `BrowserActResult` (requête 334, réponse 161) avec les seuls verbes `snapshot` et
    `screenshot` (plage 1–9), pour qu'un agent lise et capture une page dès J12a ;
  - J12c : `BrowserAct { tab_id?, workspace_id, profile_id?, expect_url?, oneof verb { get, is, find, wait,
    click, fill, …, eval, cookie, storage, clipboard, identity, extension, capture } }` → `BrowserActResult { oneof {
    text, snapshot, file_path, json, stream_id } , untrusted_origin }`, `BrowserAgentLogList` ;
  - J12d : `BrowserDesign { tab_id, oneof op { enter, pick, annotate, edit, remove, list, send, draw } }` →
    `BrowserDesignResult`, `BrowserRecording { oneof op { start, stop, list, export_mp4, remove } }` ;
  - J12e : `BrowserData { oneof op { import_scan, import_preview, import_run, vault_list, vault_save, vault_delete,
    vault_reveal, vault_copy, vault_fill, vault_edit, vault_import_csv, vault_export_csv, vault_never } }` → `BrowserDataResult` ;
    `BrowserPageEvent.password_offer` (sans mot de passe) ; `reveal` et `copy` ne répondent qu'à une connexion
    `Desktop` après réauthentification (§5.10). **Trames qui portent un mot de passe** : réponses de
    `vault_reveal` et `vault_copy` (le démon, en tâche de fond, n'a pas le presse-papiers de la session), requêtes de
    `vault_save { manual }` et `vault_edit` ; toutes `Desktop` seulement, masquées en `Debug`, jamais journalisées ;
    `vault_save { offer_id }` et `vault_fill` n'en portent pas ;
    - J12m : `BrowserRemoteRoute { profile_id, host_id, mode }` (répond `ok` ; la route se lit dans
    `BrowserProfile.remote_route`, champ 10 posé par J12a) ; dans le mode SSH, la boucle locale est celle de l'hôte et
    suit la ligne « réseau privé » de la table du §5.4, sans résolution DNS locale.
- `preview.proto` : J12f `PreviewOpen`, `PreviewOp { oneof op { read_range, export_pdf, convert_to_browser } }` →
  `PreviewResult` ; J12g `ChatHtml { oneof op { visual_check, mcp_app_call, mcp_app_message } }` → `ChatHtmlResult`.
- `worker.proto` (J12h) : `PluginWorker { plugin_key, oneof op { call, emit, hook, request, restart, logs } }` →
  `PluginReply`, `PluginEvent { oneof kind { status_item, panel_message, worker_state } }`.
- `net.proto` (J12i) : `NetRequest { oneof op { link_preview, project_icon, schema_diagnostics, mcp_skill_list } }` →
  `NetResult`, `NetLogList`.
- `computer.proto` (J12j, J12k) : `ComputerAct { oneof verb { capabilities, permissions, list_apps, launch_app,
  list_windows, get_app_state, wait, click, secondary_action, scroll, drag, type_text, press_key, hotkey, paste_text,
  set_value } }` → `ComputerResult`, `ComputerGrant { oneof op { list, set, revoke, enable, disable } }`,
  `ComputerStop`, `ComputerAuditList`, `SnapshotCapture` (SnapShot), `ComputerChanged`, et le protocole interne
  démon ↔ aide (`HelperRequest`, `HelperResponse`, hors de `daemon.proto`) ; J12k ajoute ses plateformes à
  `ComputerCapabilities`.
- `emulator.proto` (J12l) : `EmulatorList`, `EmulatorAct { device_key, oneof verb { attach, detach, tap, type, gesture,
  button, rotate, shake, paste, capture, install, launch, permissions, open_url, logcat, ax, shutdown, lease } }`
  (`shake` : geste « secouer » de l. 667, variante 34) → `EmulatorResult`,
  `EmulatorView { device_key, width, height } → stream`, `EmulatorChanged`.
- Champs ajoutés aux messages partagés : `ProjectSettings` 43 `browser_profile_id`, 44 `localhost_hostnames` ;
  `ProjectSettingsSet` 32, 33 (mêmes noms, `optional`) ; `Status` 32 `browser_engines` (moteurs vivants), 33
  `computer_helper` (état de l'aide) ; `Error` 26 `consent_id`.
- Flux : images de l'onglet, `pdf` et `logcat`, images d'émulateur passent par `StreamData` (même voie que le
  terminal, trames de 16 Mio au plus).

### 5.28 Clavier, commandes, apparence (Atelier)

Chaque accord est vérifié sous ses deux formes (`cmd-`, `ctrl-`) contre `keymap/defaults.rs` et les tables des plans
J4 à J11 ; sous Windows et Linux, règle AltGr de J8 (pas de `ctrl-alt-` qui produirait un caractère).

| Commande | macOS | Windows, Linux | Contexte | Note |
|---|---|---|---|---|
| Aller à l'adresse | `cmd-shift-l` | `alt-d` | `Browser` | ⌘L est la barre de droite ; ⌥D tape un caractère en AZERTY Mac |
| Nouvel onglet navigateur | `cmd-t` | `ctrl-shift-t` | `Browser` | prend le pas sur `NewTerminal` dans une feuille `browser` seulement (J4 §8) |
| Rouvrir l'onglet navigateur fermé | `cmd-shift-t` | `alt-shift-t` | `Browser` | `ctrl-shift-t` est `NewTerminal` hors macOS |
| Précédent / suivant | `cmd-left` / `cmd-right` hors champ éditable ; balayage à deux doigts | `alt-left` / `alt-right` | `Browser` | ⌘[ et ⌘] demandent ⌥⇧ en AZERTY ; dans un champ, ⌘← va à la page (état `editable_focus`) |
| Recharger / sans cache | `cmd-r` / `cmd-shift-r` | `f5` / `shift-f5` | `Browser` | `cmd-r` (`RenameTab`, J4) est global dans `defaults.rs` : dans `Browser` il recharge, renommer passe par F2 sur la barre |
| Trouver dans la page | `cmd-f` | `ctrl-f` | `Browser` | |
| Zoom + / − / 100 % | `cmd-=` `cmd-+` `cmd--` `cmd-0` | `ctrl-=` `ctrl-+` `ctrl--` `ctrl-0` | `Browser` | l'emporte sur le zoom de l'interface (J4) ; testé |
| Outils | `cmd-alt-i` | `f12` | `Browser` | `ctrl-shift-i` est le panneau Ports (J5e) |
| Nouvel onglet navigateur en split à droite | `cmd-alt-b` | `ctrl-shift-alt-b` | global | Orca ; `ctrl-alt-b` donnerait `{` par AltGr en hongrois (règle AltGr de J8) |
| Design Mode : annoter, saisir, dessiner, sortir | `a`, `g`, `d`, `escape` | idem | `BrowserDesign` | |
| Coupe-circuit du computer use | `ctrl-alt-cmd-k` | `ctrl-alt-shift-k` | tenu par l'aide, hors de `defaults.rs` | R45 |

Palette (`commands.rs`) : « Nouvel onglet navigateur », « Rouvrir l'onglet navigateur fermé », « Ouvrir dans une
fenêtre Chrome », « Importer des données de navigateur… », « Mots de passe », « Capturer une fenêtre… », « Ouvrir un
simulateur… », « Computer use : arrêter », « Faire de Nyris le navigateur par défaut », « Mise en place ».

**Apparence.** Barre du navigateur, cartes, guide et panneaux aux jetons de J1 (`nyris-ui/src/tokens.rs`), Lucide,
densité « Atelier » (barre de 28 px avant zoom, rangées de 22 px), toutes les tailles par `zoom::scaled`. Ruling R40:
**l'ambre `#e0a458` garde ses quatre usages (focus, non-lu, setup en cours, ligne de dépôt) ; le curseur de l'agent,
son badge et la bordure du computer use prennent la couleur de l'agent, `TAB_TONES[hash(agent_session_id) % 6]`
parmi bleu, violet, rose, rouge, vert et sarcelle (orange, jaune et gris, qui se lisent ambre ou éteints, exclus ; la
pastille de `j6a` colore par état, pas par agent) ; les
cartes d'accord sont neutres (fond `#121316`, bordure du thème, boutons neutres), l'ambre n'y marque que le focus ;
un visuel d'agent reçoit les variables du thème sans accent** — la direction « Atelier » réserve l'accent ; une
bordure ambre se lirait « non lu » — si faux : la bordure de computer use se voit moins sur un fond chargé ; la
couleur de l'agent reste distincte du fond.

### 5.29 Budgets de performance

| Mesure | Cible | Où on la mesure |
|---|---|---|
| Premier affichage d'un onglet `localhost` (moteur lancé) | ≤ 300 ms | test `live-engines` de J12b, page fixe |
| Lancement d'un moteur | ≤ 1,5 s | J12a, `Browser.getVersion` reçu |
| Image diffusée, de Chrome à l'écran (local) | ≤ 50 ms ; ≥ 30 images/s sur une page qui bouge | J12b, horodatage de `screencastFrame` à la peinture |
| Décodage d'une image diffusée | mesuré (médiane, 95e centile), pas de cible promise | J12b, menu ⋯ > Outils |
| Frappe dans un champ de la page, à l'écho | ≤ 80 ms | J12b |
| `snapshot` d'une page de 2 000 nœuds | ≤ 400 ms | J12c, page fixe |
| `get-app-state` d'une fenêtre de 2 000 éléments | ≤ 1 s | J12j, app de test |
| Image d'émulateur, de l'appareil à l'écran | ≤ 100 ms | J12l |
| Ouverture d'une vue d'aperçu (PDF de 1 Mio) | ≤ 500 ms | J12f |
| `net::fetch` d'un aperçu de lien (réseau sain) | ≤ 1,5 s, abandon à 10 s | J12i |
| Mémoire d'un moteur à vide | mesurée (`phys_footprint`), pas de cible : celle de Chrome | J12a |
| Démon au repos, aucun onglet visible | aucun moteur vivant après 10 min | J12a |

### 5.30 Accessibilité

- Ruling R54: **la feuille `browser` expose à AccessKit le titre, l'URL et un résumé (titres et liens de l'instantané
  d'accessibilité, mis à jour à la navigation) ; « Ouvrir dans une fenêtre Chrome » est la voie pleine pour un lecteur
  d'écran** — refaire l'arbre de la page dans AccessKit est un projet à lui seul — si faux : un utilisateur de lecteur
  d'écran passe par la fenêtre détachée. Même règle pour l'émulateur.
- La vue d'aperçu est native : le lecteur d'écran la lit (WebKit, WebView2).
- Cartes d'accord, proposition de mot de passe, coupe-circuit, guide : clavier d'abord, libellés, focus visible
  (ambre, J1), contrastes AA ; aucune information portée par la seule couleur (le badge de l'agent dit son nom).

### 5.31 Sécurité : récapitulatif

- **Isolation du navigateur** : profils à Nyris (R17), jamais un dossier par défaut d'un navigateur ; tube et jamais de
  port (R5) ; table d'accès, anti-rebond, IP bloquées (R19, R20) ; permissions refusées par défaut ; pages
  privilégiées hors de portée des agents (R26) ; téléchargements jamais lancés ; presse-papiers propre à l'onglet.
- **Profils séparés de ceux de l'utilisateur** : l'import lit une **copie** des fichiers du profil réel, par geste
  humain (R29), vers un profil `ask` ou `deny` (R2) ; jamais d'écriture dans le profil réel ; aucune extension copiée.
- **Mots de passe** : coffre chiffré, clé dans le magasin du système (R6), un scellé par entrée, aucun chemin d'agent
  (R32), réauthentification pour voir et copier, aucun mot de passe dans la base, un journal, une trame d'événement.
- **Computer use** : interrupteur coupé par défaut ; apps accordées une à une ; refus permanents (R42) ; vérification
  avant chaque événement (R43) ; collage gardé (R44) ; coupe-circuit hors de portée de l'agent (R45) ; aucune API TCC
  hors de l'aide (R7) ; aide et démon qui se vérifient (R46).
- **Aperçu et HTML d'agents** : schéma à jeton, CSP, WebRTC et DNS coupés (R36), aucune navigation, canal fermé.
- **Réseau** : une seule sortie gardée (R11), destinations vérifiées et épinglées, aucun aperçu automatique (R41).
- **Journaux** : `Debug` des messages porteurs de valeurs écrit à la main (`skip_debug`, §3) ; `tracing` ne reçoit jamais une valeur saisie, un cookie, un en-tête d'autorisation, un mot de passe,
  une URL complète de `net::fetch` ; tests `no_secret_in_logs` par plan qui touche un secret (J12a, J12c, J12e, J12j).
- **Dépôt** : aucun profil, cookie, coffre ni capture réelle dans les fixtures ; valeurs `factice-…` seulement.
- **Limites écrites** (un processus du même utilisateur lit le dossier d'un profil ; un nom résolu en privé par une
  sous-ressource ; un `Nyris.app` réécrit) : dites à l'utilisateur dans les guides, pas cachées.

## 6. Tests

Chaque plan nomme ses tests avec leurs assertions ; voici ceux que la spec exige, par domaine. Les tests qui lancent
Chrome, un simulateur, un émulateur ou l'aide sont sous la feature `live-engines` (CI, un seul moteur à la fois).
- **Fonctions pures** : découverte des navigateurs (chemins par OS, `Browser.getVersion` factice : 141 → `browser_too_old`,
  142 → accepté) ; refus des dossiers par défaut (égal, dedans, par lien) ; arguments du lancement (présents et
  interdits) ; tramage CDP (NUL, message coupé, 100 Mio → `browser_too_large` sans arrêt) ; `range_of` (IPv4, IPv6,
  IPv4 embarquées, NAT64) ; table du §5.4 (chaque ligne, colonnes humain et agent) ; nettoyage des noms de
  téléchargement ; masquage des en-têtes ; références `@eN` ; déchiffrement des cookies sur vecteurs factices `v10`,
  `v11`, `DPAPI` (Windows), `v20` compté non importé ; coffre (scellé, descellé, mauvaise clé → `vault_unavailable`,
  aucune clé sur le disque) ; CSV de mots de passe (champs, guillemets, doublons) ; garde de destination de
  `net::fetch` ; routage MIME des visionneuses ; listes de refus du computer use ; garde du collage ; codes de touche
  de la disposition (AZERTY, QWERTY) ; en-tête de `scrcpy` ; baux.
- **Démon** (faux Chrome qui parle CDP sur un tube, `tests/support/fake_cdp.rs`) : `profile_create_human_is_ask`,
  `profile_create_agent_is_allow`, `agent_cannot_set_access`, `browser_privileged_target_refused`,
  `browser_loopback_pivot`, `browser_rebind_blanks_page`, `port_card_exit_3`, `download_never_opened`,
  `children_inherit_no_fds`, `import_human_only`, `import_never_targets_allow`, `vault_no_agent_path`,
  `vault_never_logged`, `password_fill_revokes_agent_grants`, `no_secret_in_logs` (par domaine), `plugin_worker_cli_not_human`,
  `net_address_refused_after_redirect`, `consent_answer_desktop_only`.
- **Moteurs réels** (`live-engines`) : `two_tabs_stream`, `screencast_ack_two_in_flight`, `headless_extensions_load`,
  `detach_and_reattach_keeps_tabs`, `select_menu_native`, `file_chooser_intercepted`, `snapshot_2000_nodes_budget`,
  `pdf_streamed`, `remote_proxy_prefilter` (J12m).
- **App** (`gpui::TestAppContext`) : feuille `browser` dans `view_slot.rs`, stationnement, raccourcis du contexte
  `Browser` qui l'emportent (zoom, ⌘T), carte d'accord sans focus et armée après 1 s, routage des liens (`local-in-nyris`,
  Maj inverse), proposition de mot de passe sans mot de passe dans l'événement, guide de mise en place.
- **Aperçu** : `preview_no_network`, `preview_no_webrtc`, `preview_navigation_refused`, `preview_token_scoped`,
  empilement sous Windows (vue cachée sous une superposition), clavier rendu à Nyris.
- **Computer use** : `helper_refuses_foreign_server`, `no_tcc_outside_helper`, `killswitch_kills_helper`,
  `focus_changed_aborts`, `paste_refused_unless_own_write`, `denylist_terminals`, app de test par OS en CI (UIA, AT-SPI).
- **Émulateurs** : `scrcpy_header_mismatch_aborts`, `device_leased_other_workspace`, `physical_android_needs_card`,
  `ios_rotate_unavailable`, `idb_missing_read_only`.

### Vérification manuelle (non vérifiée, à faire par le propriétaire)

Accords du §5.28 sur le Mac AZERTY ; coupe-circuit ⌃⌥⌘K libre dans Réglages Système > Clavier ; invites TCC et
redemande périodique de la capture d'écran sous la version de macOS en usage ; invite du trousseau à l'import des
cookies ; Touch ID au « Voir le mot de passe » ; simulateur avec `idb` et le Xcode en usage ; téléphone Android
physique ; empilement de la vue d'aperçu et accord `AcceleratorKeyPressed` sous Windows ; captures KDE et Hyprland.

## 7. Découpage en sous-plans

Ruling R55: **quinze plans, dans l'ordre J12a → (J12b ∥ J12c) → (J12d ∥ J12e) → (J12f ∥ J12i) → (J12g ∥ J12h) →
J12j → (J12k ∥ J12l) → J12m → (J12n ∥ J12o)** — l'ordre sert le propriétaire : ses agents pilotent un navigateur sans
l'app (J12a), il le voit (J12b), puis ses données et le Design Mode, puis l'aperçu ; computer use et émulateurs,
moins quotidiens, ensuite ; tout J12 part après J11 (R53 corrigé) — si faux : un plan glisse, la table des numéros ne bouge pas.
Deux plans parallèles ont chacun un seul agent lourd. J12c part en parallèle de J12b, mais sa tâche du curseur de
l'agent attend la fusion de J12b. À la fusion de deux plans parallèles, le second garde les lignes des deux dans
`proto/nyris/v1/{browser,daemon}.proto` (sections disjointes, imports, bras voisins), `crates/nyris-daemon/src/
{server.rs,browser/mod.rs,browser/cdp.rs}`, `crates/nyris-protocol/{src/lib.rs,build.rs}` (`CAP_*`, `skip_debug`),
`crates/nyris-cli/src/main.rs`, `commands.rs`, `keymap/defaults.rs`, la page « Mise en place », `Cargo.toml`,
`Cargo.lock`, `THIRD_PARTY_NOTICES.md` et `docs/features.md` (règle de J6).

Ruling R58: **la relecture de constructibilité a trouvé J12a, J12e et J12i sous-dimensionnés : J12a passe à 14 tâches
(le lanceur Windows `CreateProcessW` et la table d'accès ont chacune leur tâche), J12e à 13 (import et coffre ont
chacun leurs tâches de magasin et de réauthentification), J12i à 7 (skills servies par MCP sur SSE à part) ; les
quinze lettres ne bougent pas** — couper en J12b1/J12b2 ou J12e1/J12e2 déplacerait les références de toute la spec
pour un gain que des tâches de plus donnent aussi — si faux : un plan long, relu en deux passes.

Ruling R56: **J12e est un plan neuf (données du navigateur réel et mots de passe) ; les téléphones gardent deux plans
(J12n Android, J12o iOS), un par dépôt** — R2 ramène quatre lignes en J12, trop pour se glisser dans J12a ou J12b ; un
plan par dépôt mobile comme J11k2 et J11l — si faux : un plan de plus à relire, aucun travail perdu.

| Plan | Sujet | Tâches | Dépend de | Capacité |
|---|---|---|---|---|
| J12a | Moteur Chrome, profils, règles d'accès, cartes d'accord (démon), CLI de base, `snapshot` et `screenshot` | 14 | J6a, J6b (`agent_sessions`), J8a, J9a, J10a (`human_gesture`), J5e, **J11** (J11a2 : `link/scope.rs`) | `browser.v1` |
| J12b | Onglet navigateur dans l'app, routage des liens, guide (squelette) | 15 | J12a, J4, J9b | `browser.view.v1` |
| J12c | Agents dans le navigateur (`nyris browser …`) | 12 | J12a ; J12b pour la tâche du curseur | `browser.agent.v1` |
| J12d | Design Mode, annotations, enregistrements | 7 | J12b, J12c, J7d | `browser.design.v1` |
| J12e | Import, DPAPI, coffre de mots de passe, extensions, clés d'accès | 13 | J12b, J12c | `browser.data.v1` |
| J12f | Vue d'aperçu et visionneuses, navigateur par défaut | 12 | J12a, J9 | `preview.v1` |
| J12g | HTML des agents dans le chat | 7 | J12f, J7 | `chat.html.v1` |
| J12h | Plugins qui s'exécutent | 12 | J12f, J8e | `plugin.process.v1` |
| J12i | Pile réseau | 7 | J12a, J10, J8d | `net.v1` |
| J12j | Computer use sous macOS, paquet de développement, permissions, SnapShot | 16 | J12b, J7d | `computer.v1` |
| J12k | Computer use sous Windows et Linux, SnapShot KDE et Hyprland | 9 | J12j | (plateformes dans `ComputerCapabilities`) |
| J12l | Émulateurs | 14 | J12b, J12j (disposition du clavier) | `emulator.v1` |
| J12m | Distant : navigateur et appareils sur un autre hôte | 7 | J12b, J12l, **J11** | `browser.remote.v1` |
| J12n | Android : navigateur et appareils sur le téléphone (`nyris-android`) | 6 | J12m, **J11k2**, **J11m** | — |
| J12o | iOS : navigateur et appareils sur le téléphone (`nyris-ios`) | 6 | J12m, **J11l**, **J11n** | — |

Total : 158 tâches (14 + 15 + 12 + 7 + 13 + 12 + 7 + 12 + 7 + 16 + 9 + 14 + 7 + 6 + 6). J12 n'est fini qu'après les quinze plans.

**Numéros de tout J12 (table fixe, reprise telle quelle par chaque plan)** :

| Ressource | J12a | J12b | J12c | J12d | J12e | J12f | J12g | J12h | J12i | J12j | J12k | J12l | J12m |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `Request` | 320–329, 334 | 330–333 | 335 (et verbes de 334) | 336–337 | 338 | 340–341 | 342 | 343 | 344–345 | 346–350 | — | 351–353 | 354 |
| `Response` | 155–159, 161 | 160 | (variantes de 161) | 162 | 163 | 164 | 165 | 166 | 167 | 168 | — | 169 | — |
| `Event` | 55–56 | 57 | — | — | — | — | — | 58 | — | 59 | — | 60 | — |
| `AppCommand` | — | 35 | — | — | — | — | — | — | — | — | — | 36 | — |
| `ProjectSettings` / `Set` | 43 / 32 | 44 / 33 | — | — | — | — | — | — | — | — | — | — | — |
| `Status` | 32 | — | — | — | — | — | — | — | — | 33 | — | — | — |
| `Error` | 26 | — | — | — | — | — | — | — | — | — | — | — | — |
| Migration | `0017_browser.sql` (toutes les tables) | — | — | — | — | — | — | — | — | — | — | — | — |

Réserve du jalon, prise seulement par un amendement de cette table : `Request` 339 et 355–359, `AppCommand` 37,
`ProjectSettings` 45–52, `ProjectSettingsSet` 34–41, `Status` 34–41, `Error` 27–35. J12n et J12o ne touchent pas au
protocole du démon.

Noms : `Request` 320 `browser_profile_list`, 321 `browser_profile_upsert`, 322 `browser_profile_delete`, 323
`browser_tab_list`, 324 `browser_tab_open`, 325 `browser_tab_close`, 326 `browser_tab_navigate`, 327
`browser_download`, 328 `consent_list`, 329 `consent_answer`, 330 `browser_view`, 331 `browser_view_close`, 332
`browser_input`, 333 `browser_page`, 334 `browser_act`, 335 `browser_agent_log_list`, 336 `browser_design`, 337
`browser_recording`, 338 `browser_data`, 340 `preview_open`, 341 `preview_op`, 342 `chat_html`, 343 `plugin_worker`,
344 `net_request`, 345 `net_log_list`, 346 `computer_act`, 347 `computer_grant`, 348 `computer_stop`, 349
`computer_audit_list`, 350 `snapshot_capture`, 351 `emulator_list`, 352 `emulator_act`, 353 `emulator_view`, 354
`browser_remote_route`. `Response` 155 `browser_profiles`, 156 `browser_tabs`, 157 `browser_tab`, 158
`browser_downloads`, 159 `consent_cards`, 160 `browser_view_opened`, 161 `browser_act_result`, 162
`browser_design_result`, 163 `browser_data_result`, 164 `preview_result`, 165 `chat_html_result`, 166 `plugin_reply`,
167 `net_result`, 168 `computer_result`, 169 `emulator_result`. `Event` 55 `browser_changed`, 56 `consent_requested`,
57 `browser_page_event`, 58 `plugin_event`, 59 `computer_changed`, 60 `emulator_changed`. `AppCommand` 35
`browser_open`, 36 `emulator_show`.

**Variantes imbriquées** (numéros des `oneof` et des énumérations dans les fichiers de J12) :

| `oneof` ou énumération | Plages par plan |
|---|---|
| `BrowserChanged.kind` | J12a 1–19, J12b 20–29, J12c 30–39, J12d 40–49, J12e 50–59, J12m 60–69 |
| `BrowserPageEvent.kind` | J12b 1–29, J12d 30–39, J12e 40–49 |
| `BrowserPage.op` | J12b 1–39, J12d 40–49, J12e 50–59 |
| `BrowserAct.verb` | J12a 1–9, J12c 10–119, J12d 120–129, J12m 140–149 |
| `BrowserActResult.result` | J12a 1–9, J12c 10–29, J12d 30–39 |
| `BrowserData.op` | J12e 1–29 (import), 30–59 (coffre) |
| Champs hors `oneof` de `BrowserAct` / `BrowserActResult` | 150–159 / 40–49 (J12a ; ils partagent l'espace des variantes) |
| `BrowserProfileUpsert.op` | J12a, dont `settings` (réglages du navigateur : `chromium_path`, `open_links`, moteur de recherche, Memory Saver), humain seulement |
| `ConsentKind` (valeurs) | J12a 1–9, J12c 10–19 (dont `workspace_access`), J12g 20–29, J12j 30–39, J12l 40–49, J12m 50–59 |
| `ComputerAct.verb` | J12j 1–49, J12k 50–59 |
| `ComputerCapabilities` (champs) | J12j 1–19, J12k 20–29 |

Règles de la table : une case vide n'ajoute rien ; un plan qui manque de place s'arrête et le signale, sans déborder ;
si un plan amont a pris un numéro à sa fusion, la tâche 1 du plan qui le découvre renumérote dans son bloc et met à
jour cette table avant tout le reste, dans la spec et dans son plan.

**Livré par plan** :
- **J12a** : sans l'app, un agent ouvre une page dans un profil isolé, la lit (`snapshot`) et la capture
  (`screenshot`) ; CLI de base : `nyris browser tab create|list|close`, `goto|back|forward|reload`, `snapshot`,
  `screenshot`, `tab profile list|create|delete|show`, `download list|save` ; cartes d'accord côté démon ;
  aides natives vérifiées (l. 728–730, 732).
- **J12b** : l'humain voit et pilote l'onglet dans un panneau ; liens routés ; terminal flottant ; geste d'historique ;
  cartes d'accord dans l'app ; guide (squelette).
- **J12c** : toutes les commandes `nyris browser` d'Orca ; curseur de l'agent ; consentement par profil.
- **J12d** : Design Mode envoyé au chat ou au terminal ; enregistrements et MP4.
- **J12e** : import des cookies, de l'historique et des extensions ; DPAPI ; coffre, proposition, remplissage, import
  Chromium et CSV ; Web Store et clés d'accès dans la fenêtre détachée.
- **J12f** : visionneuses dans la vue d'aperçu sur les trois OS ; export PDF ; Nyris navigateur par défaut (macOS,
  Linux).
- **J12g** : visuels, artefacts et MCP Apps dans le fil ; `nyris visual check`.
- **J12h** : plugins `process` (workers, panneaux, crochets, éditeurs, grammaires, outils).
- **J12i** : `net::fetch`, icônes, aperçus de liens, schémas JSON, skills servies par MCP.
- **J12j** : computer use sous macOS de bout en bout, permissions, coupe-circuit, SnapShot.
- **J12k** : computer use sous Windows et Linux, captures Wayland, SnapShot.
- **J12l** : simulateur iOS et émulateur Android dans un panneau, baux, `nyris emulator`.
- **J12m** : navigateur d'un espace distant, trafic par l'hôte SSH, onglets pilotés par un hôte, appareils distants.
- **J12n**, **J12o** : navigateur, simulateur et aperçu diffusés sur le téléphone.

## 8. Backlog : ce que J12 déplace, et les lignes de report

Chaque report est **écrit dans `docs/features.md`**, dans une section « Reporté de J12 (spec J12 §8) » du jalon qui le
reçoit, par la dernière tâche du plan qui le décide ; la ligne de J12 passe à `[~]` avec sa note.
- → **J14** : noyaux Jupyter (exécuter des cellules) [J12f] ; Nyris navigateur par défaut sous Windows et registre
  [J12f] ; icône de barre des menus, état des notifications macOS, ShipIt, lanceur de la CLI Windows, notifications
  Windows, badge du lanceur Linux, verrou de journal, vérification manuelle du presse-papiers Linux [J12a] ; entrées de
  synthèse sous Wayland [J12k] ; import des cookies de Firefox et de Safari [J12e].
- → **J13** : accès complet au disque (Full Disk Access), avec le connecteur iMessage [J12j].
- **Hors v1, en attente du propriétaire** : partager une page en artefact (l. 718, `[cloud]`) : §10 Q5.

**Écarts relevés ailleurs (à corriger par leurs auteurs, non touchés ici)** :
- architecture §16 mettait « les pages courantes » dans la webview du système ; elles passent dans Chrome (R3).
- les plans J14 du 2026-12-24 (`j14i-coffre-cle-materielle`, `j14q-navigateur-carnets-partages`) prenaient l'import
  des cookies, DPAPI et le gestionnaire de mots de passe : ils sont en J12e ; la réécriture de J14 les retire et peut
  reprendre `daemon::secrets` de J12e pour son coffre.
- la spec J14 du 2026-12-24 cite « J12 §5.13 `net::fetch` » et « §5.15 aide macOS » : lire §5.16 et §5.18.
- la l. 210 de `features.md` est déjà `[x]` (J5b) : J12f y ajoute une note, sans recocher.
- la spec J13 du 2026-12-24 dit « les numéros de J13 suivent ceux de J12 » ; les blocs sont désormais fixés par le
  coordinateur.

## 9. Rulings (index)

R1 requêtes par domaine à `oneof` imbriqué · R2 import et mots de passe en J12, vers un profil `ask` ou `deny` · R3
deux moteurs · R4 Chrome sans tête diffusé, fenêtre détachée à la demande · R5 tube seulement · R6 clé maîtresse
dans le magasin du système · R7 aide Rust par OS, aucune API TCC ailleurs · R8 API publiques sous macOS · R9 `simctl`
et `idb` · R10 `scrcpy-server` livré · R11 `net::fetch` sur `curl` gardé · R12 workers en processus · R13 cartes sans
focus, armées après 1 s · R14 Chromium 142 · R15 lecture CDP à 100 Mio · R16 une fenêtre sans tête par onglet · R17
`agent_access` à la naissance · R18 bandeau mot de passe dans un profil `allow` · R19 anti-rebond par
`remoteIPAddress` · R20 littéraux IP bloqués pour toutes les requêtes · R21 aperçu Linux par Chrome · R22 images
réduites à la source · R23 détacher est humain · R24 routage des liens · R25 navigateur par défaut et repli · R26
pages privilégiées · R27 suspension de 3 s · R28 aide en cache par empreinte · R29 import humain seulement · R30
Wayland sans entrées · R31 pas de contournement de l'app-bound · R32 coffre hors des profils `allow` · R33 H.264 par
le système, `openh264` sous Linux · R34 Web Store humain · R35 empilement Windows · R36 WebRTC et DNS coupés · R37
carte des MCP Apps · R38 genre `plugin` · R39 pas de bac à sable, dit · R40 Atelier : pas d'ambre pour les agents ·
R41 aperçus de liens à la demande · R42 refus permanents · R43 vérification avant chaque événement · R44 collage
gardé · R45 coupe-circuit dans l'aide · R46 lancement et vérification mutuelle de l'aide · R47 pas de rotation iOS ·
R48 port et `scid` aléatoires · R49 appareil physique sur carte · R50 guide dès J12b · R51 préfiltre du mode SSH · R52
aperçu du téléphone par diffusion · R53 distant après J11 · R54 accessibilité par résumé · R55 ordre des plans · R56
J12e neuf, deux plans mobiles · R57 paquet de développement
en J12j · R58 tâches ajoutées à J12a, J12e, J12i.

## 10. Questions au propriétaire

Aucune ne bloque : chaque plan suit la recommandation tant que la réponse n'est pas venue.

- **Q1 — Signature Developer ID d'Apple (compte payant, 99 $ par an).** Elle donne à l'aide de computer use une
  identité TCC stable d'une version à l'autre, et au trousseau une ACL qui ne redemande pas après chaque mise à jour.
  *Recommandation* : la prendre avant la première version publiée (J14) ; d'ici là, R28 (aide en cache par empreinte)
  suffit au quotidien.
- **Q2 — `openh264` compilé dans les paquets Linux.** Le code est BSD-2-Clause, mais la licence des brevets H.264 de
  Cisco ne couvre que **ses** binaires téléchargés ; un `openh264` compilé par nous n'en bénéficie pas. *Recommandation*
  : pour un projet libre et gratuit, compiler `openh264` sous une feature `h264-openh264` active par défaut sous Linux,
  et le dire dans les notices ; si une distribution commerciale arrive, couper la feature (repli `screencap`, R33).
- **Q3 — Exécuteurs de CI macOS et Android (minutes payantes).** Les tests `live-engines` demandent Chrome partout, un
  simulateur iOS (macOS, minutes facturées à 10 ×) et un émulateur Android (Linux avec KVM). *Recommandation* : Linux
  à chaque PR pour Chrome et Android ; macOS une fois par jour sur `main` ; Windows une fois par jour.
- **Q4 — Appareils physiques.** Un téléphone Android branché et un Mac avec Xcode et `idb` sont nécessaires aux
  vérifications manuelles (§6). *Recommandation* : faire ces vérifications à la fin de J12l, sur les appareils du
  propriétaire, sans rien en écrire dans le dépôt.
- **Q6 — Artefacts binaires de tiers.** `scrcpy-server` (fichier, SHA-256, NOTICE) et une courte vidéo H.264 de
  test doivent entrer dans le dépôt, et les agents de construction ne font aucune commande réseau. *Recommandation* :
  le propriétaire (ou la CI, à l'étape de build, version et empreinte épinglées) les récupère une fois depuis la
  publication officielle de scrcpy 2.4 ; jamais à l'exécution. Il en va de même pour la vente unique de `mermaid`,
  `epub.js` et `JSZip` (script npm lancé une fois par le propriétaire, fichiers et SHA-256 commités) et pour la
  fixture d'un artefact de Claude enregistrée sur une vraie session (contenu factice). Les crates neufs du §3 se
  téléchargent normalement par `cargo` au build.
- **Q5 — Partager une page en artefact (l. 718, `[cloud]`).** Il faut un service d'hébergement (compte tiers ou
  serveur). *Recommandation* : hors v1 ; si on le veut, le faire après J11 par un lien servi par le relais auto-hébergé,
  sans tiers.

## 11. Réconciliation inter-jalons (2026-12-28)

Cette section vient de la relecture croisée des specs et plans J10 à J14 (`.superpowers/sdd/docs-j10-j14-cross-review.md`
dans l'arbre de travail du coordinateur). **Elle prime sur le texte qui précède** là où elle le précise ou le contredit ;
les plans du 2026-12-28 de ce jalon sont corrigés en conséquence. Règle générale : le premier jalon de la chaîne
J10 → J11 → J12 → J13 → J14 qui pose un module, une capacité, une table, un message ou une grammaire le possède ; les
suivants l'étendent (« Modify », `ALTER`, variantes neuves) et ne le recréent jamais.

### 11.1 Portées (C1)

L'option `(nyris.scope)` et les constantes `SCOPE_*` sont retirées : J11 est fusionné avant J12 et la règle d'une
requête est un bras de `link::scope::rule` (J11a2), au `match` exhaustif. Chaque tâche de J12 qui ajoute une requête
ajoute son bras au même commit (règle initiale : lecture → `Read`, carte ou geste humain → `HumanGesture`, reste →
`LocalOnly`) ; J12m T1 ouvre ensuite `Control` et `ControlHuman` selon sa table (variante par variante dans le bras de
la requête, sans fonction `op_scope`). La preuve est `scope_rule_exhaustive` de J11a2, et non
`every_request_has_explicit_scope`.

### 11.2 Ce que J12 possède et ce qui a changé

- **Portées (C1)** : plus d'option `(nyris.scope)` ni de type de portée propre à J12 ; chaque plan ajoute son bras dans
  `link/scope.rs` de J11a2 (§11.1).
- **Réseau (C3)** : `net/mod.rs` et `net/curl.rs` sont posés par J10e ; J12i les modifie (`net::fetch`, `FetchReq`,
  `Usage`, `Redirects`, `args` renommé `fetch_args`) et crée `guard.rs`, `cache.rs`, `log.rs`. J13a étend `Call` et
  `Provider` de J10e (pas `FetchReq`) ; J14a ajoute des champs et des usages à `FetchReq`. Un seul type de secret :
  `vault::curl_stdin::Auth` de J10e, écrit dans la configuration lue sur stdin ; `FetchReq.auth` est un `Option<Auth>`.
- **Coffre (C2)** : le coffre du navigateur de J12e reste le sien (mots de passe, `VaultEntry`, `VaultList`), mais sa clé
  maîtresse est rangée par `vault::Vault` de J10e sous le nom `browser/<vault_id>`, sans repli fichier.
- **Champs partagés (I2)** : `ProjectSettings` 43 `browser_profile_id`, 44 `localhost_hostnames` ; `ProjectSettingsSet`
  32, 33 ; bloc libre 45–52 / 34–41.
- **Messages (I1)** : la variante d'agent de J12c se nomme `BrowserAgentText` (`AgentText` est à J7a) ; J12e garde
  `ImportSource`, J13e prend `BotImportSource`.
- **Lettres (I5)** : J12m, J12n et J12o citent les plans J11 du 2026-12-28 (J11e plusieurs machines, J11f SSH, J11i
  docteur, J11k1 à J11n mobiles).
