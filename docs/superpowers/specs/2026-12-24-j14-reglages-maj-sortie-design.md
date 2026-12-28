# J14 — Réglages, mises à jour et sortie : conception

> **Remplacée** le 2026-12-28 par `2026-12-28-j14-reglages-maj-sortie-design.md` et ses plans
> `2026-12-28-j14*.md` (numéros fixés par le coordinateur, réconciliation inter-jalons du 2026-12-28). Cette
> spec et ses plans du 2026-12-24 ne se construisent plus ; ils restent comme trace.

Date : 2026-12-24. Spec parente : `2026-12-17-nyris-architecture-design.md` (§2 « pas de v1 réduite », §3 licence MIT et
« pas de compte Apple Developer », §5 copie stable du démon, cohabitation avec Orca, §7 aucun secret en clair, §12
distribution et signature, « décision reportée à J14 », §17 essais en machines virtuelles avant la sortie, §18 tri du
backlog : `[cloud]`, `[undocumented]`, langues). J14 est le dernier jalon : **la v1.0 sort à sa fin**. Specs voisines,
pour ce que J14 reprend et pour leurs reports vers J14 :
- `2026-12-18-j1-design.md` §5.2 (thèmes JSON, choix par nom « en J14 »), §5.3 (icône d'app dans les paquets), §8
  (import d'Orca, accent, densité, police d'UI, variantes d'icône, teinte, publier un thème, image de fond) ;
- `2026-12-18-j2-terminal-design.md` §4 (pty-host détaché, *handover*) et §8 (mode administrateur Windows, ConPTY de
  repli, thèmes OpenVSX, chemins collés selon le vrai shell) ;
- `2026-12-21-j3-projets-sidebar-design.md` §5.6 (import d'Orca par copie instantanée, dry-run, « Nyris fait foi après
  le premier import »), §8 (fenêtre de réglages, `secrets`, détecteurs de setup, sources de worktrees, éditeur de
  statuts, `:shortcode:`, variables et secrets de projet, « Importer depuis Conductor ») ;
- `2026-12-24-j4-onglets-splits-fenetres-design.md` §8 (mises à jour dans la barre d'état, « À propos », balayage à deux
  doigts) ;
- `2026-12-24-j5-git-design.md` §4 (« le démon non signé redemande le trousseau », `keyring`), §8 (Bitbucket, Azure
  DevOps, Gitea, Forgejo, piles natives, graphe des pipelines, préréglages sparse) ;
- `2026-12-24-j6-agents-design.md` §5 (sons, notifications Windows, badge Linux, éveil, paquet de J6c) et §8 (WSL,
  variables, règles locales, mises à jour des CLI d'agents, 44 autres agents, usages `[undocumented]`, comptes, dictée,
  animal, avis de performance, gestionnaire de ressources) ;
- `2026-12-24-j7-chat-design.md` §5 et §8 (ACP des autres agents, Pi RPC, copie de conversation, correcteur, variables
  par chat, magasins étrangers, lecture à voix haute, cartes de secret, index de recherche) ;
- `2026-12-24-j8-skills-mcp-cli-design.md` §5.2 (codes de sortie, test humain, `NYRIS_CLI`, « Installer `nyris` dans le
  PATH » → J14), §5.12 (catalogues d'entreprise), §8 (paquets de langue, `restart`, `profile state`, `speech`, racines
  des autres agents) ;
- `2026-12-24-j9-editeur-fichiers-design.md` §8 et décision 26 (LSP, WYSIWYG, Vim, minimap, remplacer partout, rebase
  interactif, indexation par ligne, correcteur et langues, sélection multiple, `.editorconfig`) ;
- `2026-12-24-j10-orchestration-design.md` : modèle de cette spec ; §5.15 (appel `curl` gardé), §8 (multi-dépôts,
  dossiers de tâches, `worktree.include`, feuille de route, OAuth Linear, mot de passe Jira, pièces jointes,
  `prepare-codex` sous WSL) ;
- `2026-12-24-j11-relay-distant-mobile-design.md` : modèle de cette spec ; §5.2 (clés en fichiers 0600 « jusqu'au coffre
  de J14 »), §5.10 (preuve humaine à distance), §5.14 (service, Windows → J14), §5.20 (**manifeste `SHA256SUMS` signé
  par une clé de publication P-256 compilée**, bascule atomique `current`, version précédente gardée), §5.25 (apps
  mobiles, distribution), §8 (WSL entier, profils, liens invités, client web, partages, MCP OAuth, poursuivre un fil
  ailleurs, APNs, widgets, iPad, dictée, outils de boutique) ;
- `2026-12-24-j12-navigateur-emulateur-computer-use-design.md` §5.13 (**`net::fetch`**, seule sortie réseau du démon,
  garde de destination), §5.15 (aide macOS à identité TCC propre), §8 (import de cookies, mots de passe, DPAPI, noyaux
  Jupyter, navigateur par défaut sous Windows, barre des menus, ShipIt, lanceur de la CLI, badge Linux, verrou de
  journal, brevets d'`openh264`) ;
- `2026-12-24-j13-bots-automatisations-design.md` §2 et §8 (Google et sa CLI, Composio et `bot tools`, Feishu / Lark,
  artefacts publics et partage de bots, entrée publique des webhooks, membres distants d'un groupe, modèles de bots
  « avec la documentation de J14 ») ; analyseur `httparse` et détecteur de secrets des messages sortants.

Plans relus pour leurs reports (lignes « J14 » de leurs tableaux) : `j2b` (section Terminal des réglages), `j2c1`
(commandes rapides sans fenêtre d'édition), `j2c2` (shell par défaut, ConPTY, administrateur, OpenVSX), `j3d` (éditeur
des statuts), `j4d` (geste à deux doigts), `j5d` (plusieurs comptes par hôte, réglages des hébergeurs, pipelines, piles),
`j6b` (hooks sous Windows, extension d'omp), `j6c` (sons, notifications Windows, badge Linux, éveil, page des
notifications), `j6d` (usages et comptes des autres), `j6e` (export de l'attribution, sessions des autres agents, l.
391–393), `j7a`, `j7c`, `j7d`, `j7e` (dialectes, `resource_link` de Gemini, serveur privé d'OpenCode, MCP et
transcriptions d'omp), `j7f` (bascule ⌘⇧J des agents ACP, index de recherche), `j8a` (`PATH`, `restart`), `j8c`
(racines des 40 autres agents).

**Numéros du protocole et de migration** : ils **suivent ceux de J13** et sont arrêtés par chaque plan de J14 à son
contrat. Cette spec ne donne que des noms.

> **Erratum (pré-vol J14, E5)** : J14v prend la queue libre : `Request` 832–833, champ 640 (`NotifyRegister.apns`),
> migration `0028_live_activities.sql`, capacité `notify.apns.v1`. Libre après J14 : `Request` 834, `Response` 400,
> `Event` 157, `AppCommand` 42, `ProjectSettings` / `…Set` 40 / 29, migration `0029`, champs 641. La table de J14a
> fait foi.


Code lu :
- Orca, commit `aa011193` (MIT, « Copyright (c) 2026 Lovecast Inc. ») :
  - mises à jour : `src/main/updater/` (liste), `lifecycle/{updater-scheduling,automatic-install-blocking-work,
    updater-state}.ts` (24 h entre deux vérifications, nouvel essai à 1 h doublé jusqu'à 6 h), `releases/
    updater-release-delay.ts` (une date inconnue « échoue fermée »), `mac-install/macos-shipit-scheduling.ts`,
    `src/shared/updater/{automatic-update-mode,update-delay,release-channel,updater-windows-signature-check}.ts`
    (modes `off|notify|auto`, `notify` par défaut ; délais 0, 1, 3, 7, 14, 30 jours, 90 au plus ; canaux `stable`, `rc`,
    `hourly`, `adhoc`) ;
  - réglages : `src/renderer/src/components/settings/` (liste des 51 entrées), `search/{settings-search,
    settings-search-fuzzy,setting-labels}.ts` (paliers de score, Damerau-Levenshtein ≤ 1 à partir de 4 lettres, requête
    de 2 Kio au plus, diacritiques retirés) ;
  - données : `src/main/persistence/profile-save-domains.ts`, `profile-state/database/
    profile-state-database-schema.ts` (tables `profile_state_documents`, `profile_state_document_parts`, domaine
    `settings`), `src/shared/settings/global-settings-types.ts` (clés `theme`, `leftSidebarAppearanceMode`,
    `leftSidebarTintColor`, `appIcon`, `appFontFamily`, `terminal*`, `httpProxyUrl`, `nodeDistMirrorUrl`, `telemetry`…),
    `src/main/keybindings/{keybinding-file,keybinding-file-parser}.ts` (`~/.orca/keybindings.json`, `version: 1`,
    `keybindings`, `platforms.{darwin,linux,win32}`) ;
  - `src/shared/workspace-setup/setup-script-import-conductor.ts` (`.conductor/settings.toml`, `settings.local.toml`,
    `conductor.json`) ;
  - vie de l'app : `src/main/telemetry/consent.ts` (`DO_NOT_TRACK`), listes de `src/main/{crash-reporting,
    hang-watchdog,observability,uninstall,startup,power,network,cli,local-builds,star-nag,speech,node-runtime}`,
    `cli/installation/cli-install-constants.ts` (`/usr/local/bin/orca`), `uninstall/orca-uninstall-cleanup.ts`,
    `macos-update-requirement/macos-upgrade-support.ts`, `Casks/orca.rb` (`auto_updates true`, `binary` de la CLI).
- T3Code n'est pas dans `.refs` : ses lignes (l. 825–828) sont conçues d'après le texte de `docs/features.md` seul.

Aucun code GPL lu (Zed, Kitty, Ghostty). Aucune donnée d'Orca, d'agent ni de navigateur lue sur la machine : ni le
dossier de données d'Orca, ni `~/.orca`, ni `~/.claude`, ni `~/.codex`, ni aucun identifiant ; aucune commande réseau.
Les formats d'Orca viennent de son code ; les tests de J14 utilisent des fichiers d'exemple.

**Mode de décision.** Le propriétaire est absent et a délégué toutes les décisions de J14 (« tu peux répondre à tes
questions toi-même en regardant mes habitudes, en tranchant entre Orca, T3Code, etc. »). Habitudes : Orca tous les
jours, beaucoup d'agents Claude et Codex en parallèle, un worktree par tâche ; Mac AZERTY sous macOS 27 ; il pilote ses
agents depuis son téléphone ; compte Google Play payant ; pas encore de compte Apple Developer ; dépôt public sous MIT.
Il veut une v1 complète (« on ne va pas sortir l'app en v1 avec des features en moins », architecture §2). Les règles de
sécurité de la sortie lui sont imposées par le coordinateur : mises à jour signées et vérifiées avant pose, avec retour
arrière ; notarisation et *hardened runtime* sous macOS ; Authenticode sous Windows ; paquets Linux signés ; aucune
télémétrie sans accord explicite ; rapports de plantage nettoyés des secrets et des chemins. Chaque choix est écrit
« Décision : … — pourquoi » et relevé au §9 avec son coût en cas d'erreur. Deux règles du coordinateur encadrent la
spec : **aucune fonction retirée de la v1** (seules les cases `[cloud]` que `docs/features.md` permet de remplacer ou
d'abandonner, et ce qui dépend de l'accord d'un tiers, restent après) ; **les comptes payants (Apple, signature
Windows) et le certificat auto-signé du chemin B sont des décisions du propriétaire en attente** : J14 décrit les
chemins (§4, §5.2). La vérification du constructeur (`.superpowers/sdd/j14-spec-builder-check.md`) a été reprise en
entier : ses seize réponses sont écrites ici en décisions (§9, 30 à 45) et ses erreurs de fait corrigées section par
section. Le dépôt est public : aucun identifiant
d'équipe, nom de certificat, adresse ni compte n'apparaît ici.

## 1. Intention

- **Installer Nyris comme une vraie app.** Des paquets Linux que `apt` et `dnf` vérifient dans tous les cas ; sous macOS
  et Windows, selon la décision du propriétaire sur les comptes payants (§4) : un `.dmg` notarisé et un installateur
  Authenticode (chemin A), ou des paquets signés ad hoc avec des étapes de premier lancement écrites (chemin B). Dans
  les deux chemins, chaque mise à jour est vérifiée par la clé du projet.
- **Se mettre à jour sans peur.** Nyris vérifie chaque mise à jour avant de la poser, garde la version précédente et y
  revient seul si la nouvelle ne démarre pas. Les terminaux et les agents continuent pendant la mise à jour
  (architecture §2 : « des terminaux qui meurent à une mise à jour » est un échec).
- **Tout régler au même endroit.** Une fenêtre Réglages avec recherche sur toutes les pages, en français et en
  anglais, et l'apparence que le propriétaire avait dans Orca.
- **Quitter Orca en un geste.** Ses projets (J3), ses réglages, ses raccourcis, ses commandes rapides, ses hôtes SSH :
  un aperçu, puis l'import. Orca reste intact.
- **Ne rien envoyer.** Aucune télémétrie ; des rapports de plantage locaux, nettoyés, que l'humain envoie lui-même s'il
  le veut.
- **Un coffre pour les secrets.** Le trousseau du système, tenu par le démon, débloque ce que les jalons précédents
  avaient laissé faute de stockage sûr : OAuth de Linear et de Google, clés d'API, relais MCP à secrets. Il protège les
  secrets au repos et contre le protocole ; il ne les protège pas d'un code qui tourne sous le même utilisateur sous
  Linux et Windows (§5.8), et la page Secrets le dit.
- **Finir la parité.** Ce que J1 à J13 ont envoyé ici se fait dans des plans indépendants, après la chaîne de sortie.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs.** À la fin de J14 :
1. la **chaîne de sortie** : paquets pour les trois OS (`.dmg`, `.exe`, AppImage, `.deb`, `.rpm`), signés selon le
   chemin retenu par le propriétaire (§4 : notarisation et Authenticode au chemin A, signature ad hoc au chemin B ;
   Linux signé dans les deux), manifeste de publication signé, dépôts `apt` et `dnf`, tap Homebrew, icônes, schéma `nyris://` et
   associations de fichiers déclarés (l. 785, 821 ; J1 §5.3 ; J12 l. 527, 730) ;
2. les **mises à jour** : vérification, téléchargement, vérification, pose atomique, retour arrière automatique et à la
   main, canaux Stable, RC et Nightly, délai, avis de version minimale de l'OS, build locale validée, pastille et
   barre d'état, mise à jour d'une app de bureau distante (l. 483, 585, 614, 650, 786, 798, 802–804 ; J4 ; J12 l. 729,
   732) ;
3. la **fenêtre Réglages** unique avec recherche sur toutes les pages, l'apparence (accent, densité, police, icône,
   teinte, image de fond, thème par nom), les thèmes OpenVSX, la publication d'un thème (l. 773, 774, 778, 793) ;
4. la **migration depuis Orca et Conductor** (l. 772 ; J3 §8, J6 §8) ;
5. la **confidentialité et les diagnostics** : aucune télémétrie, journaux, paquet de diagnostic local, plantages,
   gels, avis par issue GitHub, traces locales, budgets de charge utile (l. 808–814, 827, 828) ;
6. le **cycle de vie** : `nyris` dans le `PATH`, liens `nyris://`, instance unique, ouvrir depuis l'OS, « Ouvrir dans »,
   désinstallation, accueil, « À propos », « Nouveautés » (l. 795–797, 805, 806, 812, 818, 819) ;
7. les **langues** : français et anglais (J14g), puis les neuf autres langues d'Orca (J14y), les paquets de langue, le
   correcteur orthographique (l. 434, 520, 788, 794 ; J7 l. 368) ;
8. la **passe UX puis accessibilité** sur toute l'app et les essais en machines virtuelles (l. 787 ; architecture §17 ;
   J12 l. 731) ;
9. le **coffre de secrets** et la clé de machine matérielle (l. 815–817 ; J5 §4, J11 §5.2) ;
10. la **parité restante**, en plans indépendants : Windows et WSL, autres agents, agents et comptes avec le coffre,
    éditeur et terminal, git et forges, projets multi-dépôts, machines et administration, navigateur et partages, bots
    et connecteurs, voix, barre des menus et énergie, apps mobiles, serveurs de langage (LSP), langues
    supplémentaires, surface HTTP auto-hébergée (client web appairé, coque web mobile, point MCP avec OAuth) (§7, §8) ;
11. le **site**, la documentation et la **publication de la v1.0** (l. 789) ;
12. chaque ligne de la section J14 de `docs/features.md` et chaque report vers J14 placé explicitement (§8) : dans un
    plan de J14, remplacé ou sans objet avec sa raison, ou dans la courte liste « Reste après v1 » (cases `[cloud]` et
    accord d'un tiers) avec sa raison.

**Non-objectifs** :
- Un backend hébergé par le projet (architecture §2) : ni télémétrie, ni service d'envoi de diagnostics, ni passerelle
  APNs/FCM du projet, ni hébergement de partages, ni client web hébergé par le projet. Tout ce qui sert un navigateur
  ou un agent extérieur est **auto-hébergé** par le démon de l'utilisateur (§5.36), comme le relais de J11.
- Un IDE complet (architecture §2) : les serveurs de langage (§5.34) donnent diagnostics, survol, complétion et
  navigation dans l'éditeur de J9, pas un débogueur, ni un gestionnaire de projets de build.
- Rien d'autre n'est abandonné : la liste « Reste après v1 » (§8.4) est fermée et chacune de ses lignes a sa raison.

**Anti-objectifs** :
- une mise à jour posée sans que sa signature, sa somme et la signature du système aient été vérifiées ; une version
  plus ancienne posée sans geste humain ; une mise à jour qui tue un terminal sans accord ;
- une mise à jour que l'on ne peut pas défaire ; une base de données migrée sans copie préalable ;
- une clé de signature dans le dépôt, un journal ou un poste de développement ; une clé privée de publication hors des
  secrets de la CI (la clé de secours, hors ligne, exceptée) ;
- une requête réseau que l'utilisateur n'a pas pu couper (sauf la vérification des mises à jour, coupable dans les
  réglages et décrite dans « Confidentialité ») ; un identifiant d'installation ; un envoi automatique de rapport ;
- un rapport, un paquet de diagnostic ou une issue préremplie qui contient un chemin personnel, un nom d'utilisateur,
  une valeur de variable d'environnement, une requête d'URL ou un secret connu ou probable ;
- une requête du protocole qui rend la valeur d'un secret ; une valeur écrite en base, dans un réglage, un journal ou
  `argv` ; une valeur passée à `curl` par son environnement ; un repli en fichier clair quand le trousseau manque. (Un
  secret que l'humain a choisi de poser dans l'environnement d'un agent ou d'un terminal est lisible par ce processus et
  par ce qu'il affiche : c'est dit sur la page Secrets, pas promis autrement, §5.8.)
- un geste de J14 qui écrit ou retire une entrée de configuration d'Orca (architecture §5, cohabitation) ; une
  écriture dans le dossier de données d'Orca ;
- un lien `nyris://` qui déclenche une action sans geste humain ;
- une invite répétée pour une étoile GitHub, une visite guidée en surimpression, un « mur » de nouveautés bloquant ;
- un crate HTTP client ou serveur (le serveur de §5.36 analyse par `httparse`, déjà au lock, sur l'écoute de J11) ; du
  JavaScript exécuté par Nyris lui-même (le client web tourne dans le navigateur de l'utilisateur) ; du code GPL lu ou
  repris ; un crate ou un paquet npm GPL, LGPL ou AGPL ;
- une page web servie en clair sur un réseau local (le client web n'est servi que sur la boucle locale, l'interface
  Tailscale ou en HTTPS) ; un jeton OAuth accordé sans geste humain dans l'app.

## 3. Contraintes

- **Numéros du protocole et de migration.** Ils **suivent ceux de J13** ; chaque plan de J14 qui touche le protocole ou
  la base arrête les siens à son contrat (deux plans parallèles prennent des numéros disjoints, règle de J6). Cette spec
  ne donne que des noms.
- **Protocole additif**, trois fichiers neufs importés par `daemon.proto` : `proto/nyris/v1/update.proto` (versions,
  canaux, téléchargements, pose, santé, retour arrière), `proto/nyris/v1/vault.proto` (noms et états des secrets, jamais
  de valeur en réponse), `proto/nyris/v1/diagnostics.proto` (plantages, gels, traces, paquet de diagnostic). Le reste
  ajoute des blocs aux fichiers des jalons précédents. Une capacité par plan qui touche le démon : `update.v1` (J14b),
  `settings.registry.v1` (J14c), `import.orca.v2` (J14d), `diagnostics.v1` (J14e), `lifecycle.v1` (J14f), `vault.v1`
  (J14i), `wsl.v1` (J14j), `agents.extra.v1` (J14k), `forges.extra.v1` (J14n), `projects.multi.v1` (J14o),
  `profiles.v1` et `policy.v1` (J14p), `browser.import.v1` et `shares.v1` (J14q), `connectors.extra.v1` (J14r),
  `voice.v1` (J14s), `power.v1` (J14t), `lsp.v1` (J14x), `web.v1` et `mcp.http.v1` (J14z). Sans elles, l'app masque les pages et la CLI refuse avec la phrase de J8a.
- **Réseau.** Toute sortie du démon passe par `net::fetch` de J12 (GET, garde de destination, redirections revérifiées)
  ou par l'appel `curl` gardé de J10 quand il faut un jeton ou un `POST`. J14 ajoute à `net::fetch` un **mode
  téléchargement** (fichier écrit sur disque, `--max-filesize` et `--max-time` par usage, reprise par `-C -`) et une
  **liste d'hôtes par usage** (§5.4). Aucun crate HTTP.
- **Crates neufs, nommés** (licences et versions à vérifier au plan, aucune autre entrée) :
  - `keyring` (« MIT OR Apache-2.0 », nommé par J5 §4) — coffre ; sous Linux par Secret Service en pur Rust (`zbus`,
    MIT), *à vérifier au plan* ;
  - `zip` (MIT, lecture seule, inflate par `flate2` déjà au lock) — paquets `.vsix` d'OpenVSX (J2 §8 : aucun lecteur
    d'archive au lock) ;

> **Erratum (pré-vol J14, E2)** : `zip` n'est pas en lecture seule : J14e écrit le paquet de diagnostic et J14p
> l'export d'un profil avec le même crate (deflate par `flate2`), sans crate de plus. Le premier plan qui en a besoin
> l'ajoute ; ni J14e ni J14p n'attend J14c.

  - `spellbook` (MPL-2.0, non modifié, règle de J11 §3) — correcteur sous Linux seulement ;
  - `sherpa-onnx` par sa liaison C (Apache-2.0, runtime ONNX sous MIT) — dictée sur l'appareil (J14s), *à vérifier au
    plan* ; `cpal` (Apache-2.0) — micro ;

> **Erratum (pré-vol J14, E3)** : `sherpa-onnx` en version ≥ v2.0.0 seulement : les bibliothèques 1.x, construites
> avec la synthèse vocale, lient espeak-ng (GPL-3.0), retiré par la PR #4055 (2026-10-20) avant la v2.0.0. Licence
> vérifiée : Apache-2.0 ; `zeromq` 0.7.0 et `reis` 0.7.1 : MIT.

  - `zeromq` (pur Rust, MIT) — noyaux Jupyter (J14q), *à vérifier au plan* ; repli : les fichiers de connexion du
    `jupyter` de l'utilisateur ;
  - `reis` (`libei` en pur Rust, MIT, *à vérifier au plan*) — entrées du computer use sous Wayland (J14q) ;
  - `lsp-types` (MIT) — types du protocole des serveurs de langage (J14x) ;
  - `wasm-bindgen` (MIT/Apache-2.0) — le client du lien de J11 (`snow`, `prost`) compilé en WebAssembly pour le client
    web (J14z).
- **Client web** (J14z) : dossier `web/` du dépôt, TypeScript, construit par `esbuild` (MIT) en CI et embarqué dans le
  démon ; paquets npm admis : `preact` (MIT), `@xterm/xterm` (MIT), `@bufbuild/protobuf` (Apache-2.0) ; tout autre
  paquet passe par la même liste de licences que les crates ; `package-lock.json` épinglé, `npm ci --ignore-scripts`.
  Déjà au lock et repris : `zeroize` (effacement des secrets en mémoire), `zbus` (D-Bus), `ring` (signatures P-256,
  J11), `rust-i18n` (tiré par gpui-kit), `objc2-app-kit` (J6c), `windows` (API Win32), `httparse` (J13).
- **Outils du système et de la CI.** macOS : `codesign`, `spctl`, `ditto`, `hdiutil`, `xcrun notarytool`, `xcrun
  stapler`. Windows : NSIS (licence zlib) pour l'installateur, `signtool` ou l'outil du service de signature. Linux :
  `appimagetool`, `dpkg-deb`, `rpmbuild`/`rpmsign`, `apt-ftparchive`, `createrepo_c`, `gpg`. Aucun n'entre dans
  l'app ; ils tournent dans la CI de publication.
- **Licences.** Valeurs et règles d'Orca créditées dans `THIRD_PARTY_NOTICES.md` : modes et délais de mise à jour,
  cadence de vérification, « une date inconnue échoue fermée », paliers et tolérance de la recherche des réglages,
  correspondance des clés de `GlobalSettings` et des actions de `keybindings.json`, plan de désinstallation, liste des
  panneaux. `conpty.dll` et `OpenConsole.exe` viennent du dépôt Windows Terminal de Microsoft (MIT), notice incluse.
  Les notes de licence de l'annexe de `docs/features.md` sont tenues : `heic-to` (LGPL) n'est pas repris, ripgrep n'est
  pas livré (J9), les listes SCOWL ne sont pas livrées (correcteurs du système, §5.12).
- **Sortie de la CLI** : règles de J8 décision 4 (objets nus, codes 0, 1, 2, 3, 124). Tout geste de J14 qui pose,
  retire ou défait quelque chose sur la machine (installer une mise à jour, revenir en arrière, désinstaller, écrire un
  secret, importer) est un **geste humain** : un agent sort avec 3, `--yes` n'y suffit pas (J8 §5.2, décision 5 bis).
- **Machine du propriétaire.** Au plus deux agents lourds pendant la construction ; les paquets Windows et Linux se
  construisent en CI ; le Mac ne construit que le `.app` pour l'essai à la main (`nice -n 10`, `-j 3`).

## 4. Approches considérées

**Signer ou non** (architecture §12 a reporté la question à J14) — **Décision du propriétaire en attente.** Les deux
comptes coûtent de l'argent (programme Apple Developer : 99 USD par an ; signature Windows : service payant ou programme
gratuit pour projets libres, selon ses conditions du moment) ; J14 ne les tranche pas et décrit les deux chemins :

| | Chemin A — le propriétaire paie | Chemin B — aucun compte |
|---|---|---|
| macOS | identité Developer ID, *hardened runtime*, notarisation et agrafage | signature ad hoc (`codesign -s -`) avec *hardened runtime* ; pas de notarisation |
| Windows | Authenticode par une clé tenue dans le module matériel d'un service, appelé depuis la CI | pas d'Authenticode (un certificat auto-signé n'apaise pas SmartScreen et demanderait d'installer une racine : refusé) |
| Linux | clé OpenPGP du projet (gratuite) : `.rpm`, dépôts `apt` et `dnf` | identique |
| Mises à jour | manifeste signé par la clé du projet **et** signature du système (équipe épinglée) | manifeste signé par la clé du projet ; `codesign --verify` de la signature ad hoc |
| Premier lancement | macOS : rien ; Windows : SmartScreen avertit tant que la réputation du certificat n'est pas acquise (un certificat EV ne la donne plus d'emblée depuis 2024) | étapes écrites au §5.2 (Gatekeeper, SmartScreen) ; **Smart App Control bloque l'installateur sans contournement** |
| Autorisations macOS | TCC et trousseau gardés après une mise à jour | redemandés après chaque mise à jour (J12 §5.15 : accord ad hoc lié au cdhash) |
| Secure Enclave, TestFlight | clé de l'enclave non permanente (§5.8) ; TestFlight | clé de l'enclave non permanente (§5.8, aucun droit de trousseau requis) ; iOS par SideStore seul |
| Règle de sécurité du coordinateur | tenue | notarisation et Authenticode absents : **écart à la règle**, accepté seulement par le propriétaire |

Décision : **J14a sert les deux chemins ; les étapes de signature d'Apple et de Windows s'activent quand leurs secrets
existent dans l'environnement protégé de la CI, et le manifeste dit pour chaque paquet comment il est signé
(`signing: developer-id | selfsigned | adhoc | authenticode | none`)** — pourquoi : le choix d'argent revient au propriétaire ; aucun
plan n'attend sa réponse. Une fois le chemin A en service, l'équipe Apple et le sujet Authenticode sont compilés dans
les binaires et un paquet moins signé est refusé par le programme de mise à jour (jamais de retour de A vers B). Passer
de B à A coûte une seule redemande des autorisations macOS. Pour Windows au chemin A, deux voies ouvertes à un
particulier en France, à comparer sur leurs conditions du moment au début de J14a : le programme de signature gratuit
pour les projets libres de SignPath Foundation (*conditions à vérifier*), ou un certificat OV avec stockage en nuage chez
une autorité. Le service de signature en nuage de Microsoft (Artifact Signing, ex-Trusted Signing) n'admet aujourd'hui
les particuliers qu'aux États-Unis et au Canada (source secondaire) : il n'est pas une voie. Critères : clé jamais
exportable, appel depuis GitHub Actions, coût annuel, nom d'éditeur affiché.

**Certificat auto-signé du projet pour le chemin B sous macOS — Décision du propriétaire en attente**, à côté des
comptes payants. Signer avec un certificat auto-signé du projet (clé privée dans l'environnement protégé seulement,
`signing: selfsigned`) au lieu d'ad hoc rend l'exigence désignée stable d'une version à l'autre (identifiant et
empreinte du certificat feuille) :
- *gain* : les autorisations TCC (Accessibilité, Enregistrement de l'écran, Accès complet au disque, Microphone) et les
  ACL du trousseau survivent aux mises à jour (*à vérifier au début de J14a*) ; rien à installer chez l'utilisateur ;
- *risque* : celui qui vole ce certificat hérite de ces autorisations sur toutes les installations, alors que la remise
  à zéro du chemin ad hoc limite aujourd'hui les dégâts par accident ; il ne vit donc jamais à portée des Nightly ;
- *reste* : Gatekeeper à franchir une fois ; validation des bibliothèques livrées (`sherpa-onnx`, ONNX) sans identifiant
  d'équipe *à vérifier*.
J14a prépare les trois signatures (`developer-id`, `selfsigned`, `adhoc`) ; celle qui sert dépend des réponses du
propriétaire.

**Mécanisme de mise à jour** :

| | Pour | Contre |
|---|---|---|
| Sparkle (macOS) et WinSparkle (Windows) | éprouvés | deux cadres natifs à embarquer, un troisième chemin pour Linux ; leur clé EdDSA serait une seconde racine de confiance ; ils ne savent rien du démon ni du pty-host |
| Un crate de mise à jour générique | peu de code | client HTTP embarqué ; même ignorance du démon |
| **Mise à jour tenue par le démon, sur le manifeste signé de J11 et `net::fetch` de J12** (décision) | des clés de publication de J11 aux rôles séparés (Stable, Nightly, fraîcheur, secours) ; une seule sortie réseau ; le démon survit à l'app, donc il pose le paquet quand l'app quitte (rôle de ShipIt) ; il sait si des terminaux vivent | du code à écrire pour la pose par OS |

Décision : **le démon tient les mises à jour ; la confiance vient du manifeste signé de J11 ; le téléchargement de
`net::fetch`** — pourquoi : J11 a déjà la clé, la vérification par `ring` et la bascule `current` avec version
précédente pour les démons gérés ; reprendre le même chemin pour l'app de bureau évite une seconde racine de confiance
et un client HTTP ; le démon est le seul processus qui vit pendant que l'app se remplace.

**Où vivent les secrets** :

| | Pour | Contre |
|---|---|---|
| Fichiers chiffrés à côté de la base | portable | une clé de chiffrement à garder… dans un fichier ; contraire à l'architecture §7 |
| Coffre dans l'app | l'humain est là | l'app est fermée quand un bot, un rafraîchissement OAuth ou un relais MCP en a besoin |
| **Trousseau du système, tenu par le démon, écrit par l'app seule, aucune requête ne rend une valeur** (décision) | Keychain, Gestionnaire d'identifiants, Secret Service ; ACL macOS liée à la signature (stable au chemin A ou au certificat auto-signé), aucune ACL par application sous Windows et GNOME Keyring (§5.8) | sous Linux sans Secret Service (serveur sans session), pas de coffre |

Décision : **le démon tient le coffre par `keyring` ; aucune requête ne rend une valeur** — pourquoi : le démon possède
l'état et lance les enfants qui en ont besoin (architecture §4) ; une valeur ne sort du démon que vers l'environnement
d'un enfant désigné ou vers l'appel `curl` gardé, jamais vers un client, comme les jetons de J10.

**Quand sort la v1.0** :

| | Pour | Contre |
|---|---|---|
| Tout J14 d'un bloc, puis une première publication | simple | la chaîne de sortie, la partie la plus risquée, n'est éprouvée qu'à la fin |
| Publier quand la chaîne de sortie est prête, le reste en 1.x | sortie tôt | contraire à « pas de v1 réduite » (architecture §2) |
| **Chaîne de sortie d'abord ; publications RC et Nightly par le vrai programme de mise à jour pendant que les plans de parité se fusionnent ; étiquette 1.0 à la fin** (décision) | la chaîne est éprouvée par des dizaines de mises à jour réelles avant la 1.0 ; aucun plan de parité ne la bloque ; la v1 sort complète | le propriétaire vit sur RC pendant les plans de parité |

Décision : **les plans J14a à J14h forment la chaîne de sortie et n'attendent aucun plan de parité ; dès J14b, chaque
fusion sur la branche principale produit une Nightly, et chaque plan fini une RC ; l'étiquette `v1.0.0` (J14w) attend
tous les plans de J14** — pourquoi : règle du propriétaire (v1 complète) et consigne du coordinateur (la sortie n'est
jamais bloquée par un extra) tenues ensemble ; un plan de parité en retard retarde l'étiquette, pas la chaîne. *Coût* :
§9.

**Surface web pour navigateur** (J11 décision 23 l'avait réunie en J14 : liens invités, partages, artefacts, client
web, point MCP OAuth) :

| | Pour | Contre |
|---|---|---|
| Un serveur HTTP dans le démon et un client web | parité de T3Code | un client JavaScript entier à écrire (anti-objectif de J7 et J12 pour l'app), un serveur HTTP (anti-objectif de J13), une surface publique ; les apps natives de J11 couvrent l'usage du propriétaire |
| **Partages par gist secret de `gh` ; client web appairé et point MCP avec OAuth auto-hébergés par le démon (J14z) ; liens invités et client web hébergé (`[cloud]`) après la v1** (décision) | aucun serveur, aucune écoute ; un lien non répertorié comme chez Orca ; `gh` déjà là (transport A de J5) | le contenu est chez GitHub ; un fichier HTML ne s'y affiche pas rendu |

Décision : **`skills share`, `artifacts`, le partage d'une page et le partage d'un bot publient un gist secret par `gh
gist create`, après aperçu et geste humain ; Nyris sert MCP par stdio (`nyris mcp serve`, J14p) et, auto-hébergés
par le démon, un client web appairé, sa coque mobile et un point MCP avec OAuth (J14z) ; seuls le client web hébergé
par un tiers et les liens invités (cases `[cloud]`) restent après la v1** — pourquoi : le partage par lien non répertorié est ce que font Orca
(`share.onorca.dev`) et la ligne ; un gist le donne sans rien héberger ni écouter. Le client web et MCP OAuth sont des
cases sans `[cloud]` : la v1 les porte (aucune fonction en moins), servis par le démon de l'utilisateur comme J11 sert
le lien, jamais par le projet.

## 5. Conception

### 5.1 Vocabulaire

- **Publication** : une version de Nyris (`MAJEUR.MINEUR.CORRECTIF[-rc.N|-nightly.AAAAMMJJ]`), ses paquets, son
  manifeste et sa signature, sur les publications GitHub du dépôt.
- **Canal** : `stable`, `rc` ou `nightly`. Un canal se lit dans une **publication glissante** (étiquette `channel-<nom>`
  que la CI déplace), qui porte le manifeste de la dernière publication du canal.
- **Manifeste** : `nyris-release.json`, signé (`nyris-release.json.sig`) ; `SHA256SUMS` (J11) en est tiré et signé de
  même.
- **Racine d'installation** : où vivent les binaires (`/Applications/Nyris.app`, `%LOCALAPPDATA%\Programs\Nyris`,
  l'AppImage ou `/usr/lib/nyris`) ; **copie stable** : `<NYRIS_HOME>/bin/<version>/` d'où tournent le démon et le
  pty-host, avec le lien `bin/current` (architecture §5, règle 6).
- **Pose** : remplacer la version installée par une version téléchargée et vérifiée ; **retour arrière** : reposer la
  version précédente gardée.
- **Coffre** : le trousseau du système tenu par le démon ; **référence** `vault:<nom>` : ce qu'un réglage, une source
  ou un serveur MCP enregistre à la place d'une valeur.
- **Geste humain** : règle de J8 §5.2 (test humain local) et de J11 §5.10 (`HumanProof` à distance).

### 5.2 Signature et identité (J14a ; architecture §12)

Ce qui suit décrit le **chemin A** pour macOS et Windows ; le **chemin B** est au bout de la section. Linux, la clé de
publication et le manifeste sont communs aux deux.

- **macOS (A).** Chaque exécutable est signé par l'identité « Developer ID Application » du projet, avec le *hardened
  runtime* (`--options runtime`) et un horodatage : `nyris-app`, `nyris-daemon`, `nyris-pty-host`, `nyris`, l'aide de
  computer use et `Nyris Messages.app` de J12 et J13, l'aide de mise à jour (§5.5). Ordre : de l'intérieur vers
  l'extérieur, puis le paquet. Droits (*entitlements*) au plus juste, arrêtés au plan sur les usages réels :
  `com.apple.security.device.audio-input` (dictée, J14s), `com.apple.security.automation.apple-events` si J12 s'en
  sert ; aucun `disable-library-validation`, aucun `allow-jit`. Le `.app` et le `.dmg` sont notarisés (`xcrun
  notarytool submit --wait`, clé d'API App Store Connect dans les secrets de la CI) puis agrafés (`xcrun stapler
  staple`). La copie stable du démon (`<NYRIS_HOME>/bin/<version>/`) garde sa signature (elle est dans le binaire) :
  l'ACL du trousseau et les autorisations TCC suivent l'exigence désignée (identifiant et équipe), pas le chemin.
- **Windows (A).** Chaque `.exe` du projet (app, démon, pty-host, CLI, lanceur stable, lanceur élevé) et l'installateur
  portent une signature Authenticode SHA-256 horodatée (RFC 3161) ; `conpty.dll` et `OpenConsole.exe` gardent la
  signature de Microsoft. Le service de signature est appelé depuis la CI
  (§4) ; aucune clé ne quitte son module.
- **Linux.** Une clé OpenPGP du projet (sous-clé de signature dans les secrets de la CI, clé maîtresse hors ligne chez
  le propriétaire) signe les `.rpm` (`rpmsign`), le fichier `InRelease` du dépôt `apt` et le `repomd.xml` du dépôt `dnf`
  (`repo_gpgcheck=1`) ; l'AppImage porte sa signature intégrée (`appimagetool --sign`) et, surtout, sa somme dans le
  manifeste signé. Un `.deb` téléchargé seul (publications GitHub) est couvert par le manifeste et `SHA256SUMS` signés
  (`dpkg` ne vérifie pas de signature de paquet) ; la voie signée de bout en bout est le dépôt `apt`, que la page de
  téléchargement donne en premier. La clé publique est dans le dépôt (`packaging/linux/nyris-archive-keyring.asc`) et
  sur le site.
- **Chemin B (aucun compte payant).** macOS : chaque exécutable est signé ad hoc avec le *hardened runtime*
  (`codesign -s - --options runtime`, même ordre, mêmes droits), sans notarisation ; Windows : aucun Authenticode.
  **Premier lancement**, écrit sur la page de téléchargement, dans le `README` et dans la documentation :
  - macOS 14 et plus ancien : dans le Finder, Ctrl-clic (ou clic droit) sur `Nyris.app` > « Ouvrir », puis « Ouvrir »
    dans le dialogue ;
  - macOS 15 et plus récent (le clic droit ne suffit plus) : lancer Nyris une fois, fermer l'alerte, puis Réglages
    Système > Confidentialité et sécurité > « Ouvrir quand même » en face de Nyris, et confirmer par le mot de passe ;
  - ou, dans un terminal, après avoir vérifié la somme du `.dmg` contre `SHA256SUMS` : `xattr -dr com.apple.quarantine
    /Applications/Nyris.app` ;
  - Windows : à l'alerte SmartScreen « Windows a protégé votre ordinateur », cliquer « Informations complémentaires »
    (« More info ») puis « Exécuter quand même » ; vérifier d'abord la somme de l'installateur (`Get-FileHash`). **Si
    Smart App Control est actif** (fréquent sur un Windows 11 installé neuf), il bloque l'installateur non signé **sans
    aucun contournement** : la seule voie est de désactiver Smart App Control (Sécurité Windows > Contrôle des
    applications et du navigateur), ce qui est définitif ; la page le dit avant le téléchargement ;
  - Homebrew : depuis Homebrew 5, `--no-quarantine` n'existe plus ; une app installée par le tap est en quarantaine, les
    étapes macOS ci-dessus restent ;
  - Linux : rien de différent.
  **Conséquences** : les mises à jour, téléchargées par le démon avec `curl`, ne portent ni l'attribut de quarantaine ni
  la marque du web, donc Gatekeeper et SmartScreen ne se remontrent pas ; elles restent **vérifiées par le manifeste et
  la clé du projet** (§5.4), seule racine de confiance de ce chemin. En revanche, la signature ad hoc change à chaque
  version : macOS **redemande les autorisations TCC** — Accessibilité, Enregistrement de l'écran, Automatisation (J12
  §5.15, l'accord ad hoc est lié au cdhash), **Accès complet au disque de l'aide de J13** (le bot iMessage s'arrête sans
  bruit après chaque mise à jour, en mode `auto` sans humain devant l'écran : J14b le signale dans « Besoin de vous »),
  **Microphone** (dictée, J14s) — **et l'accès au trousseau** après chaque mise à jour. TCC garde l'ancienne entrée
  cochée : l'humain doit la retirer (−) puis la rajouter ; la page Autorisations (§5.13) le dit et rouvre chaque
  réglage. La clé de machine passe par l'enclave non permanente comme au chemin A (§5.8) ; pas de TestFlight (iOS par
  SideStore) ; pas de push APNs (§5.28) ; la protection « Gestion des apps » de macOS repose sur l'identifiant
  d'équipe : que le `rename` de `/Applications/Nyris.app` par le démon passe en ad hoc est *à vérifier au début de
  J14a* (au chemin A, `NSUpdateSecurityPolicy` ou la même équipe sur le démon copié). Le chemin B s'écarte de la règle
  de sécurité du coordinateur (notarisation, Authenticode) : seul le propriétaire peut l'accepter.
- **Clés de publication** (J11 décision 35, P-256, publiques compilées dans `nyris`, `nyris-daemon` et `nyris-app`).
  Décision : **quatre clés aux rôles séparés** — pourquoi : avec une seule clé, un flux compromis sur `main` signerait un
  manifeste `channel: stable` et la validation manuelle ne protégerait rien (question 1 de la vérification) :
  - **clé Stable** : signe les manifestes Stable et RC ; privée **seulement** dans l'environnement protégé à validation
    manuelle ;
  - **clé Nightly** : signe les Nightly, dans l'environnement automatique ; le client ne l'accepte que pour
    `channel == nightly` ;
  - **clé de fraîcheur** (rôle *timestamp* de TUF, §5.4) : signe chaque semaine un petit fichier de fraîcheur, dans
    l'environnement automatique ; la voler permet un gel, jamais une pose ;
  - **clé de secours** : hors ligne chez le propriétaire, ne signe que les rotations.
  Les **identités de signature du système** (Developer ID, clé d'API de notarisation, accès Authenticode, certificat
  auto-signé) ne vivent que dans l'environnement protégé ; les Nightly sont signées **ad hoc** (plancher `signing`
  refusé par Stable et RC). Toutes les actions tierces des flux sont épinglées par SHA.
- **Rotation et révocation.** Décision : **`keys.json` signé par la clé de secours, à une URL fixe de la publication
  glissante (`channel-keys`), lu à chaque vérification ; champ `seq` croissant, le client garde le plus haut `seq` vu et
  refuse un `keys.json` plus ancien ; chaque publication suivante compile la liste des clés révoquées** — pourquoi :
  sans `seq` une ancienne rotation se rejoue ; sans liste compilée, supprimer `<NYRIS_HOME>/update/keys.json` (ou
  réinstaller) ferait revenir une clé volée. Une rotation signée par une clé de publication seule est refusée.
- **Urgence.** Décision : **forme d'Orca (`updater-emergency-policy`) dans le manifeste signé : `min_safe_version` et
  `security: true`** — pourquoi : un correctif de sécurité ne doit pas attendre `update.delay_days`. `security: true`
  passe outre le délai ; une version installée sous `min_safe_version` affiche un bandeau rouge « Mise à jour de
  sécurité requise » et, en mode `off`, une notification une fois par jour.
- **Séparation par usage** : la signature porte sur `nyris-release/v1\0<usage>\0` suivi des octets du fichier, où
  `<usage>` vaut `manifest`, `freshness`, `sums` ou `rotation` ; même règle que les preuves de J11 §5.2. Décision :
  **J11i passe au manifeste signé ; `SHA256SUMS` reste pour les humains** — pourquoi : sans version dans `SHA256SUMS`,
  un vieux fichier valide ferait poser un ancien démon géré (amendement de J11i porté par J14a, §8.5).

> **Erratum (pré-vol J14, E4)** : un cinquième usage, `mobile-version`, signe `mobile/<plateforme>.json` (version des
> apps Android et iOS). Il n'est signé que par l'environnement protégé du dépôt principal (flux `mobile-version.yml`,
> posé par J14u T1) et publié sur les Pages du projet ; aucune clé Stable dans un dépôt d'app.


### 5.3 Paquets par OS (J14a ; l. 785, 797, 805, 819, 821 ; J1 §5.3 ; J12 l. 527, 730 ; J2 §8)

- **macOS** : `Nyris.app` universel (arm64 et x86_64) ; `Info.plist` complet (icône `.icns` d'`assets/brand/`,
  `CFBundleURLTypes` pour `nyris`, `CFBundleDocumentTypes` pour les dossiers et les fichiers texte avec le rôle
  `Viewer`, `LSMinimumSystemVersion` arrêtée au plan, `NSMicrophoneUsageDescription`, `NSLocalNetworkUsageDescription`,
  `NSAppleEventsUsageDescription` si J12 s'en sert). Identifiant `dev.nyris.app` (déjà celui de J6c). `.dmg` avec le
  lien vers `/Applications`. Pour les mises à jour, une archive `Nyris-<version>-macos.zip` faite par `ditto -c -k
  --keepParent` (garde liens et attributs étendus).
- **Windows** : installateur NSIS **par utilisateur** (`%LOCALAPPDATA%\Programs\Nyris\`, sans élévation) — Décision :
  **NSIS par utilisateur, pas de MSI en v1** — pourquoi : la ligne accepte « .msi ou .exe » ; NSIS est sous licence
  zlib et c'est le chemin d'Orca ; une installation par utilisateur se met à jour sans UAC ; WiX demande des conditions
  de licence nouvelles pour son outil. Disposition : `app-<version>\` (binaires), `Nyris.exe` (lanceur stable minuscule
  qui lit `current` et lance la version), `bin\nyris.exe` ajouté au `PATH` de l'utilisateur (petit lanceur `.exe`,
  jamais un `.cmd` : les hooks d'agents lui passent des arguments, et l'échappement de `cmd` est la classe de failles
  « BatBadBut ») ; `NYRIS_CLI` vise ce lanceur stable, jamais `app-<version>\` que le nettoyage supprime
  (`HKCU\Environment`, puis `WM_SETTINGCHANGE`). L'installateur pose : le schéma `nyris` et les associations
  (`HKCU\Software\Classes`), l'entrée de désinstallation (`HKCU\...\Uninstall\Nyris`), l'inscription « navigateur »
  facultative de J12 (`RegisteredApplications`, capacités `http`/`https`/`.html` ; l'utilisateur choisit dans les
  paramètres de Windows, J12 l. 527), le raccourci du menu Démarrer avec son AppUserModelID (indispensable aux
  notifications Windows, J14j). Silencieux par `/S` pour les mises à jour. Fichiers livrés : `conpty.dll` et
  `OpenConsole.exe` (l. 780) dans `app-<version>\conpty\` ; le lanceur élevé `nyris-elevate.exe` (l. 779, §5.17).
- **Linux** : AppImage (x86_64, aarch64), `.deb` et `.rpm` qui installent dans `/usr/lib/nyris/` avec `/usr/bin/nyris`
  et `/usr/bin/nyris-app` ; fichier `.desktop` (icônes PNG 16 à 512, `MimeType=x-scheme-handler/nyris;inode/directory;
  text/plain;`) ; dépôts `apt` et `dnf` statiques publiés sur GitHub Pages par la CI, signés (§5.2), avec Stable et RC
  seulement (pas de Nightly) et les deux dernières versions (retour arrière par `apt` ou `dnf` possible, taille de
  Pages tenue) ; configuration côté client `Signed-By` (deb822), `gpgcheck=1` et `repo_gpgcheck=1`, clé RSA-4096 pour
  les vieux `rpm`. Les plafonds
  systemd et le service utilisateur restent ceux de J0 et J11.
- **Homebrew** (l. 821) : un tap du projet (`<org>/homebrew-nyris`) avec les casks `nyris` et `nyris@rc`
  (`auto_updates true`, `binary` qui expose `nyris`, `depends_on macos:`), mis à jour par la CI à chaque publication ;
  forme du cask d'Orca, créditée. L'entrée dans `homebrew/cask` attend ses critères de notoriété (« Reste après v1 »).
- **`openh264`** (J12 §5) — Décision : **aucun `openh264` compilé dans les paquets ; sous Linux, Nyris télécharge à la
  première diffusion, après accord de l'utilisateur, le binaire publié par Cisco, vérifié par une somme épinglée par
  version dans le code** — pourquoi : la licence de brevets de Cisco couvre son binaire téléchargé, pas une compilation
  par un tiers ; macOS et Windows gardent les décodeurs du système (J12). Le téléchargement passe par `net::fetch` avec
  l'hôte de Cisco dans sa liste (§5.4).
- **Notices** : `THIRD_PARTY_NOTICES.md` est produit par la CI à partir de `cargo about` (ou de la liste de `cargo
  metadata`) et des notices écrites à la main (Orca, T3Code, Windows Terminal) ; la publication échoue si un crate porte
  une licence hors liste (MIT, Apache-2.0, BSD, ISC, Zlib, 0BSD, Unicode, MPL-2.0 non modifiée).
- **CI de publication** : un flux GitHub Actions déclenché par une étiquette `v*` (ou la cadence Nightly) construit
  sur `macos-latest`, `windows-latest`, `ubuntu-latest` (et arm64), signe (et notarise au chemin A), écrit le
  manifeste, le signe,
  publie, déplace `channel-<canal>`, met à jour le tap et les dépôts Linux. Les secrets (clé de publication, identité
  Apple, clé d'API de notarisation, accès au service Windows, sous-clé OpenPGP) ne sont exposés qu'aux étapes de
  signature d'un environnement GitHub protégé (validation manuelle pour `stable`). Les pull requests construisent les
  paquets sans les signer.

### 5.4 Manifeste de publication (J14a, J14b)

- `nyris-release.json` : `{ schema: 1, version, channel, published_at, expires_at, notes_url, min_os: { macos, windows,
  linux_glibc }, artifacts: [{ name, platform, arch, kind (dmg|zip|exe|appimage|deb|rpm|server-tar), size, sha256 }] }`.
  `SHA256SUMS` en est tiré (forme de J11). `expires_at` = `published_at` + 120 jours.
- **Vérification** (fonction pure, `nyris-runtime`) : signature par la clé du canal (Stable et RC : clé Stable ;
  Nightly : clé Nightly), non révoquée (§5.2) ; `schema` connu ; `channel` égal au canal demandé ; `version`
  strictement plus grande que la version installée, sauf retour arrière demandé par l'humain ; `published_at` ≤
  maintenant + 1 jour et **≥ le plus haut `published_at` déjà vu pour ce canal** (gardé par le client) ; `size` ≤
  400 Mio ; `signing` de chaque paquet ≥ celui de la version installée (A ne redescend jamais vers B).
- **Fraîcheur.** Décision : **un fichier `freshness.json` `{ channel, version, sha256 du manifeste, expires_at = +14 j }`
  signé chaque semaine par la clé de fraîcheur ; un manifeste sans fraîcheur valide n'est pas posé (avis « Aucune
  publication récente vérifiée »)** — pourquoi : un miroir ou une autorité ajoutée (proxy d'entreprise, §5.23)
  pourrait servir 120 jours un vieux manifeste valide ; re-signer le manifeste chaque semaine par la clé Stable
  exigerait une validation manuelle hebdomadaire ou mettrait cette clé dans l'automatisation. `expires_at` du manifeste
  reste 120 jours ; un manifeste expiré n'est pas posé non plus (`update_stale`, même avis).
- **Hôtes par usage** (ajout à `net::fetch`) : l'usage `update` n'accepte que `github.com` (chemin
  `/<org>/nyris/releases/download/…`) et les hôtes de stockage vers lesquels GitHub redirige (liste au plan, *à
  vérifier*) ; toute autre destination → `net_host_refused`. `--max-filesize` = `size` du manifeste ; `--max-time` 30
  min pour un paquet, 10 s pour le manifeste.
- **Après téléchargement** : taille, puis SHA-256, puis **signature du système** au chemin A — macOS : `codesign
  --verify --deep --strict` et `spctl --assess --type execute` sur le `.app` extrait, identifiant d'équipe lu par
  `codesign -dv` égal à celui compilé ; Windows : `WinVerifyTrust` et sujet du certificat égal à celui compilé, avec un
  délai de 30 s et un message distinct (« Vérification Authenticode bloquée : révocation injoignable ou outil de
  sécurité ») — elle peut caler sur la révocation ou un EDR (Orca le traite à part). Linux : rien de plus que le
  manifeste. Au chemin B, `codesign --verify` d'une signature ad hoc **ne prouve aucune origine** (n'importe qui en
  refait une) et ne compte pas comme contrôle : seul le manifeste fait foi ; au certificat auto-signé, l'empreinte du
  certificat feuille est comparée à celle compilée. Un échec supprime le téléchargement et le signale
  (`update_signature`, `update_checksum`, `update_os_signature`, `update_stale`) ; une signature fausse du manifeste
  arrête tout jusqu'à la prochaine vérification.

### 5.5 Mises à jour : vérifier, télécharger, poser (J14b ; l. 786, 798, 802 ; J4 §8 ; J12 l. 729)

- **Réglage** (Réglages > Mises à jour, `update.mode`) : `off` (rien ne sort), `notify` (**défaut** : vérifier,
  télécharger, proposer), `auto` (poser au prochain moment sûr). Délai (`update.delay_days`) : 0, 1, 3, 7, 14, 30
  (Orca) ; une publication dont la date est inconnue ou plus jeune que le délai n'est pas proposée. Cadence d'Orca :
  une vérification 2 min après le lancement du démon puis toutes les 24 h, nouvel essai à 1 h doublé jusqu'à 6 h.
  « Vérifier maintenant » dans les réglages, le menu de l'app et `nyris update check`.
- **Téléchargement** dans `<NYRIS_HOME>/update/<version>/` (0700), reprise après coupure, vérifié (§5.4), puis
  **préparé dans ce même dossier** : macOS extrait par `ditto -x -k` (le `.app` est agrafé **avant** d'être mis dans le
  `.zip` par la CI) ; si `/Applications` n'est pas inscriptible par l'utilisateur, le mode devient `notify` et
  « Installer » ouvre le `.dmg`. Décision : **revérifier juste avant la pose** (somme de l'archive, puis signature du
  système au chemin A), **puis** déplacer dans `/Applications/.Nyris-<version>.app` et faire le `rename`** — pourquoi :
  un `.app` préparé des heures dans un dossier inscriptible pourrait être remplacé entre la vérification et la pose.
  Windows revérifie l'installateur juste avant de le lancer ; Linux AppImage écrit
  `<chemin>.nyris-<version>` à côté de l'AppImage ; `.deb` et `.rpm` : rien à préparer, la mise à jour passe par le
  gestionnaire de paquets (« Mettre à jour avec apt » montre la commande, Nyris ne demande jamais `sudo`).
- **Pastille** (l. 798) : dans la barre de gauche et la barre d'état (J4 §8), « Mise à jour 1.2.0 » avec la progression,
  puis « Redémarrer pour mettre à jour » ; un clic ouvre les notes (Markdown de la publication, rendu par le `TextView`
  de J9). Notification « mise à jour disponible » (J6 l. 337), une fois par version.
- **Pose sur macOS** (rôle de ShipIt) : l'app demande `UpdateApply` ; le démon répond, l'app ferme ses fenêtres et
  quitte (terminaux et agents vivent dans le pty-host) ; le démon attend la fin du processus de l'app (10 s), puis :
  1. revérifie le paquet préparé (§5.5, « Téléchargement ») ; la copie de la base, elle, est faite par l'exécuteur
     de migrations de la nouvelle version à son premier démarrage (§5.6) ;
  2. `rename(/Applications/Nyris.app → <NYRIS_HOME>/update/previous/Nyris.app)` si le volume est le même, sinon
     `/Applications/.Nyris-previous.app`, puis `rename(.Nyris-<version>.app → Nyris.app)` ;
  3. copie des binaires du démon et du pty-host dans `<NYRIS_HOME>/bin/<version>/`, bascule atomique de `bin/current`
     (lien créé à côté puis `rename`, comme J11) ;
  4. écrit `update/pending.json` (`{ from, to, posed_at, daemon_starts: 0, app_launches: 0, daemon_ok: false, app_ok: false }`) ;
  5. relance l'app **par son chemin absolu** (`/Applications/Nyris.app/Contents/MacOS/nyris-app` ; `open -a` peut
     ouvrir une autre copie, J12 l'a écarté) et se retire proprement ; launchd ou l'app relance le démon depuis
     `bin/current`, qui reprend le pty-host par le *handover* de J2.
- **Pose sur Windows** : l'installateur silencieux écrit `app-<version>\` et bascule `current` du lanceur ; aucune
  fenêtre n'a besoin de se fermer (la nouvelle version sert au prochain lancement) ; le démon se met à jour comme
  ci-dessus (copie stable dans `%LOCALAPPDATA%\Nyris\bin\<version>\`, architecture §5). « Redémarrer pour mettre à
  jour » relance l'app tout de suite.
- **Pose sur Linux (AppImage)** : `rename` du fichier préparé sur l'AppImage (l'ancienne devient `<chemin>.previous`),
  puis même suite pour le démon.
- **Pty-host** (l. 483). Il ne change presque jamais (architecture §5). Le manifeste porte la version de son protocole.
  Décision : **si elle ne change pas, le pty-host n'est pas remplacé ; si elle change, le nouveau pty-host est posé dans
  `bin/<version>/` mais ne prend la main qu'au prochain moment sans terminal vivant, au prochain redémarrage de la
  machine, ou sur le geste « Redémarrer les terminaux » (Réglages > Mises à jour, `nyris daemon restart --pty-host`)** —
  pourquoi : changer de pty-host ferme tous les shells ; J6 relance alors les agents sur leur session (reprise), mais un
  shell sans agent perd son état. Le geste dit combien de terminaux se fermeront et lesquels ont un agent relancé.
  `nyris daemon restart` sans option redémarre le démon seul (terminaux gardés), ce que faisait `terminal-daemon
  restart` d'Orca pour son hôte de terminaux. Décision : **règle de retenue d'Orca (`updater-daemon-protocol-hold`) :
  aucune pose ni aucun retour (automatique ou à la main) vers un démon dont le protocole est plus bas que celui du
  pty-host qui tourne ; le geste dit alors « Redémarrer les terminaux d'abord »** — pourquoi : un pty-host N peut avoir
  pris la main, puis le démon revenir en N−1 qui ne le parle pas : terminaux morts ou démon qui boucle. La compatibilité
  s'exprime en **versions de protocole**, pas de publication : le démon parle toutes les versions depuis le plus vieux
  pty-host encore admis (`min_pty_protocol` du manifeste), ce qui couvre un pty-host resté plusieurs versions derrière ;
  la CI rejoue la reprise de chaque version admise.
- **Mode `auto`** : la pose a lieu quand l'app quitte d'elle-même, ou après 10 min sans entrée clavier ni souris si
  aucune fenêtre n'a de saisie en cours (brouillon de composer non vide, fichier modifié non enregistré : Orca
  `automatic-install-blocking-work`) ; jamais pendant un appel `UpdateApply` d'un autre appareil en attente de preuve.
- **Verrou de journal** (l. 732) : le démon prend un verrou exclusif (`flock` ou `LockFileEx`) sur `nyris.db` et sur les
  journaux de terminaux qu'il écrit ; un second démon (nouvelle version lancée trop tôt, copie de développement) attend
  le verrou au lieu d'écrire ; c'est la preuve de mort exigée par la règle 2 de l'architecture §5.
- **« Installed bundle replaced »** (l. 798) : l'app relit toutes les 60 s la version de son propre paquet
  (`Info.plist`, version du `current` Windows, `mtime` de l'AppImage) ; si elle a changé sous elle (glisser à la main,
  `brew upgrade`), bandeau « Nyris a été remplacé sur le disque (1.3.0) — Redémarrer ».
- **Gestes** : « Installer », « Redémarrer pour mettre à jour », « Revenir à la version précédente » sont des gestes
  humains (`nyris update install|rollback` : 3 depuis un agent) ; `nyris update status|check` est libre.
- **À distance** (l. 585, 614, 650) : un appareil appairé lit l'état de mise à jour de chaque machine (`update.v1` sur
  le lien) ; « Mettre à jour » une app de bureau distante envoie `UpdateApply` avec `HumanProof` (J11 §5.10) ; le démon
  distant pose comme en local et le dit à son app. Un démon géré sur un hôte SSH garde le chemin de J11i.

### 5.6 Santé et retour arrière (J14b)

> **Erratum (pré-vol J14, E7)** : « schéma plus récent » se décide par ensemble : une base qui contient une migration
> inconnue du binaire (`applied − MIGRATIONS` non vide) n'est pas ouverte, sauf binaire compilé pour lire un schéma
> plus récent. Les plans fusionnent leurs migrations dans le désordre (0022 avant 0019, 0025 avant 0024, 0028 avant
> 0027) : deux versions peuvent avoir le même maximum et des ensembles différents. `db_schema` du manifeste est
> informatif.

- **Copie avant migration.** Décision : **la copie `VACUUM INTO <NYRIS_HOME>/update/previous/nyris.db` est faite par
  l'exécuteur de migrations lui-même, à chaque démarrage qui trouve un schéma plus ancien, quel que soit le chemin de la
  mise à jour** — pourquoi : `apt`, `dnf`, `brew upgrade` ou un `.app` glissé à la main ne passent pas par le démon, et
  l'anti-objectif « base migrée sans copie » doit tenir pour eux aussi. Une seule copie gardée.
- **États** (un seul jeu de noms) : `pending.json` porte `posed_at`, `daemon_starts`, `app_launches`, `daemon_ok` et
  `app_ok` ; la version est **saine** quand `daemon_ok` et `app_ok` sont vrais, et `pending.json` est alors **supprimé**.
- **Fenêtre de santé.** Décision : **le retour automatique n'est possible que dans les 15 minutes après la pose, et ne
  restaure la base que si la migration date de moins de 15 minutes ; passé ce délai, la décision revient à l'humain**
  — pourquoi : `pending.json` est inscriptible par tout processus de l'utilisateur ; un agent qui réécrit les compteurs
  ou tue le démon trois fois ne doit pas pouvoir faire revenir une version ni écraser des heures de données.
- **Santé du démon** : au tout début de `main`, avant d'ouvrir la base, le démon lit `update/pending.json`, incrémente
  `daemon_starts` (écriture atomique) ; s'il atteint 3 avec `daemon_ok` faux dans la fenêtre, le **démon précédent**
  reprend la main (voir « Qui exécute le retour ») ; il passe `daemon_ok` après sa poignée de main avec le pty-host et
  ses migrations.
- **Santé de l'app.** Décision : **le démon compte lui-même les lancements de l'app** — pourquoi : une app qui meurt à
  `exec` (signature invalide, bibliothèque manquante, `min_os`) n'incrémenterait jamais un compteur qu'elle tient. Après
  chaque lancement par le démon, sans poignée de main dans les 60 s, c'est un échec compté ; deux échecs dans la
  fenêtre → retour du paquet.
- **Qui exécute le retour.** Décision : **le code du retour vit dans le démon précédent (macOS, Linux) ou dans le
  lanceur stable (Windows), jamais dans la version posée** — pourquoi : appeler `nyris update rollback --automatic`
  ferait tourner le `nyris` de la version cassée, et macOS n'a pas de lanceur stable. Le démon précédent reste dans
  `bin/<précédente>/` ; launchd, systemd ou la tâche planifiée le relancent par `bin/previous` quand `bin/current`
  échoue trois fois ; il lit `pending.json`, rebascule `bin/current`, repose le paquet gardé, restaure la base si la
  règle de fenêtre le permet, marque la version « écartée » et relance l'app précédente par son chemin absolu.
- **Ce qu'un agent peut faire, dit franchement** : provoquer, dans la fenêtre, un retour vers la version précédente
  gardée ; rien de plus ancien, rien après 15 minutes.
- **Après une restauration de la base** : le coffre est réconcilié (entrées du trousseau sans ligne listées, à garder
  ou supprimer), et l'avis du retour nomme les appareils appairés et les jetons OAuth MCP perdus depuis la pose.
- **Retour à la main** : « Revenir à la version précédente » (Réglages > Mises à jour), `nyris update rollback` :
  pose la version gardée ; si la base avait été migrée et que sa copie existe, le dialogue dit « Les changements faits
  depuis la mise à jour (il y a 2 h) seront perdus : projets ajoutés, réglages, historique » ; « Revenir sans restaurer
  la base » n'est proposé que si la version précédente accepte un schéma plus récent (`reads_newer_schema` du
  manifeste) ; **sans copie** (supprimée 7 jours après la santé), le retour n'est possible que si `reads_newer_schema`
  est vrai, sinon refusé avec la raison. Seul retour à une version plus ancienne permis, et toujours soumis à la règle
  de retenue du pty-host (§5.5).
- **Nettoyage** : `bin/<version>/` d'une version que plus aucun processus n'exécute (pid enregistrés du démon et du
  pty-host) est supprimé, sauf la précédente ; les téléchargements de plus de 30 jours aussi.
- **Version écartée** : n'est plus proposée ; la suivante l'est.

### 5.7 Canaux, systèmes, builds locales (J14b ; l. 614, 802–804)

- **Canaux** : Stable (défaut), RC (avant chaque version mineure, et chaque plan fini pendant J14), Nightly (chaque nuit
  depuis la branche principale si elle a changé ; manifeste signé par la clé Nightly, paquets signés ad hoc, §5.2) — Nightly couvre le canal « Nightly » de
  T3Code et le canal « perf » d'Orca. Passer de RC à Stable ne fait jamais redescendre : Nyris attend que Stable
  dépasse la version installée (Orca). Les démons gérés de J11 suivent le canal de la machine qui les installe.
- **Version minimale de l'OS** (l. 804) : si la publication demande un OS plus récent (`min_os`), elle n'est pas
  téléchargée ; avis « Nyris 1.4 demande macOS 15 ; vous restez en 1.3 » avec le lien des notes ; plus d'avis jusqu'à
  la publication suivante.
- **Build locale validée** (l. 803 ; Orca : clic avec Option) : ⌥-clic sur « Vérifier les mises à jour » ouvre un
  sélecteur de `Nyris.app` (une sortie de `scripts/macos-dev-app.sh`) ; Nyris vérifie la version de protocole du démon
  et du pty-host (incompatible → refus), la signature (ad hoc acceptée seulement après la confirmation « build non
  signée : le trousseau et les autorisations seront redemandés »), puis la pose par le même chemin, retour arrière
  compris. macOS seulement (la ligne est `[platform]`). C'est une **installation locale par geste humain**, hors de la
  chaîne de confiance des mises à jour (pas de manifeste) : jamais proposée par le programme de mise à jour, jamais
  depuis un lien distant, `nyris update install --local` sort avec 3 depuis un agent ; « À propos » marque la version
  « build locale » et le programme de mise à jour revient à la prochaine publication signée.
- **Pont Windows d'Orca** (`windows-bridge-onehop`) : sans objet — il migre les installations d'Orca d'un éditeur de
  certificat à un autre ; Nyris n'a pas d'installation antérieure (§8).

### 5.8 Coffre de secrets (J14i ; l. 815–817 ; J11 §5.2)

> **Erratum (pré-vol J14, E6)** : les entrées que Nyris écrit lui-même (`owner = "nyris"`, préfixes `nyris.`,
> `forge/`, `proxy/`, `navigateur/`, `connecteur/`, `voix/`, `notify/`) ne sont jamais résolues par une référence
> `vault:<nom>` (réponse `vault_not_found`, comme un nom absent) : une source de tickets ou de quotas pointe vers une
> URL arbitraire. Une requête autre que `VaultSet` qui porte une valeur (705 branche `value`, 714, 736, 750) suit la
> garde de `VaultSet` (app locale, geste humain local) et n'apparaît jamais dans un `Debug`.

- **Stockage** : `keyring`, service `dev.nyris.app`, compte `<nom>` ; macOS : trousseau de session, ACL de l'exigence
  désignée du démon (Developer ID au chemin A ; au chemin B, cdhash ad hoc : accès redemandé après chaque mise à
  jour, §5.2) ; Windows : Gestionnaire d'identifiants (protégé par DPAPI) ; Linux : Secret Service
  (GNOME Keyring, KWallet) par D-Bus (l. 816). `keyring` 4.x en mode `v1` (trousseau fichier sous macOS,
  Gestionnaire d'identifiants, Secret Service par `zbus`) ; jamais le magasin `protected`, qui exige un profil
  d'approvisionnement ; une valeur du Gestionnaire d'identifiants est limitée à 2 560 octets : au-delà, refus avec la
  raison. Sans Secret Service (serveur sans session graphique, démon géré lancé par SSH qui ne débloque pas le trousseau
  de session : *à vérifier au plan*), `vault.v1` s'annonce `unavailable` et `VaultSet` y est refusé : chaque page qui voudrait un secret dit « Aucun trousseau sur cette machine : posez la
  variable dans le profil de votre shell » (la voie de J8 et J10 reste) ; jamais de fichier en clair. « Electron
  safeStorage » d'Orca : sans objet (l. 815).
- **Table `vault_entries`** (noms seulement) : `name`, `kind` (`token`, `oauth`, `password`, `api_key`, `key`),
  `owner` (source, serveur MCP, connecteur, projet, agent), `created_at_ms`, `last_used_at_ms`, `rotate_after_ms`. La
  valeur n'est que dans le trousseau.
- **Protocole** : `VaultSet { name, value, kind, owner }` (app locale seulement, geste humain ; refusé sur un lien et
  depuis la CLI d'un agent), `VaultDelete`, `VaultList` (noms et états), `VaultTest { name }` (le propriétaire du secret
  fait un appel d'essai). La valeur arrive dans un message que le démon met à zéro (`zeroize`, au lock) après
  l'écriture.
- **Ce que le coffre garantit.** Décision : **la promesse est « aucune requête du protocole ne rend une valeur », pas
  davantage** — pourquoi : le Gestionnaire d'identifiants de Windows et GNOME Keyring n'ont pas d'ACL par application
  (tout processus de l'utilisateur lit `dev.nyris.app/<nom>` par `CredRead` ou `secret-tool lookup`) ; un secret posé
  dans l'environnement d'un agent ou d'un terminal est lisible par ce processus, et un `echo $X` dans un terminal part
  dans le flux vers le téléphone et le client web. Le coffre protège au repos et contre le protocole, pas contre un code
  du même utilisateur sous Linux et Windows (KWallet demande un accord par application : *à vérifier*), ni contre ce
  qu'un enfant choisit d'afficher. La page Secrets l'écrit en tête.
- **Un coffre par machine.** Décision : **une valeur ne traverse jamais le lien de J11 ; chaque machine a son coffre et
  `mcp exec` s'exécute sur la machine qui tient le secret** — pourquoi : le lien sert des appareils de portées
  différentes ; un secret qui voyage multiplie ses lieux de fuite.
- **Usage** : une référence `vault:<nom>` remplace une variable d'environnement partout où J8, J10, J11 et J13 en
  prenaient une (`token_env`, `${NOM}` des serveurs MCP, sources de tickets, connecteurs). À l'appel, le démon lit le
  secret et le donne **au seul enfant** qui en a besoin : à `curl` gardé **par son entrée standard** (`--variable
  NOM@-` ou `-K -`), jamais par son environnement — Décision, pourquoi : l'environnement d'un processus se lit par `ps
  eww` ou `/proc/<pid>/environ` (J10 §5.2) ; au serveur MCP lancé par `mcp exec` et à l'agent lancé avec une variable
  déclarée, par leur environnement (dit sur la page Secrets) ; il est retiré des autres enfants (règle « contrôle Q4 »
  de J10).
- **Clé de machine matérielle** (J11 §5.2, décisions 7 et 9). Décision : **sous macOS, une clé du Secure Enclave non
  permanente dont l'app garde le blob, dans les deux chemins ; jamais le droit `keychain-access-groups` sur le démon
  nu** — pourquoi : ce droit et le trousseau à protection des données exigent un profil d'approvisionnement, qu'un
  binaire copié dans `<NYRIS_HOME>/bin/<version>/` ne peut pas porter (AMFI le tuerait au lancement) ; la clé non
  permanente ne demande aucun droit de trousseau. *À vérifier au début de J14i* : la création depuis un binaire sans
  profil et la voie depuis Rust (CryptoKit est en Swift ; `SecKey` n'a peut-être pas d'équivalent de
  `dataRepresentation`) ; repli : fichier 0600. Sous Windows, fournisseur de clés de la plateforme (TPM) par CNG en
  ECDSA P-256 (J11 : « P-256 partout ») ; Windows Hello seulement si son algorithme est P-256 (`KeyCredentialManager`
  crée peut-être des clés RSA-2048 : *à vérifier au début de J14i*), sinon CNG sans Hello. Sous Linux, **repli
  logiciel** : fichier 0600 inchangé, comme J11 (TPM sous Linux coupé, §8.5). Les délégations de J11 §5.11 sont alors
  signées par cette clé. **Ce que le matériel garantit** : la clé est **non copiable hors de la machine** ; un blob
  sans politique d'autorisation reste **utilisable par tout processus de l'utilisateur sur la même machine** — il
  protège contre l'exfiltration, pas contre un code local. La clé X25519 du lien (Noise) reste une clé logicielle,
  chiffrée au repos par une clé du coffre.
- **Avis de migration** (l. 817, « Legacy encryption notice ») : au premier lancement de J14i, les clés en fichiers de
  J11 sont déplacées dans le coffre ou l'enclave, l'ancien fichier écrasé puis supprimé, et un avis unique le dit avec
  la liste. « Install-dir ACL fixes » : sous Windows, Nyris vérifie au lancement que son dossier d'installation et
  `NYRIS_HOME` n'accordent l'écriture qu'à l'utilisateur, au système et aux administrateurs (test de J12a étendu), et
  propose « Réparer les droits » sinon.
- **Page** Réglages > Secrets : liste des noms, propriétaire, dernière utilisation, « Remplacer… », « Supprimer… »,
  « Tester » ; jamais la valeur, pas même masquée. `nyris vault list|rm|test` (la CLI n'écrit pas de secret : `nyris
  vault set` ouvre la saisie masquée dans l'app, geste humain).

### 5.9 Fenêtre Réglages et recherche (J14c ; l. 793 ; J2b, J2c1, J2c2, J3, J5d, J6c)

- **Une fenêtre**, celle de J1 (⌘,), navigation à gauche, recherche en haut. Pages, dans l'ordre d'Orca traduit pour
  Nyris (chaque page existante d'un jalon précédent y entre telle quelle) : Général, Apparence, Chat, Git (et
  hébergeurs, J5d : `gh`/`glab`, plusieurs comptes par hôte), Terminal (police, curseur, shell par défaut, shell
  Windows : J2b, J2c2), Commandes rapides (éditeur de la liste du démon, J2c1 et J11 §5.17), Agents, MCP, Comptes,
  Navigateur, Artefacts, Intégrations, Notifications (J6c), Voix, SSH, Machines (serveurs distants), Raccourcis, Projet
  (pages par projet de J3), Espace flottant, Plugins, Skills, Automatisations et bots (J13), Réseau (J12, proxy §5.23),
  Mises à jour, Secrets, Confidentialité, Autorisations (développeur, §5.13), Appareils (mobile), Environnements (VM,
  J11l), WSL (Windows), Expérimental. Une page dont la capacité manque au démon est masquée (et absente des résultats).
- **Registre** : chaque page déclare ses entrées `{ id, page, title, description, keywords, target }` dans un tableau
  statique traduit (`settings_registry.rs`) ; le démon déclare les siennes par `SettingsRegistry` (capacité
  `settings.registry.v1`) pour les réglages qu'il tient ; un test vérifie que chaque clé lue dans `settings.json` ou
  dans les réglages du démon a une entrée.
- **Recherche** : valeurs et règles d'Orca reprises et créditées — requête normalisée (minuscules, diacritiques retirés),
  2 Kio au plus ; paliers : titre de page exact 900, préfixe 850, sous-chaîne 800 ; titre d'entrée 700/650/600 ;
  description et mots-clés en dessous ; tous les mots répartis dans les champs 100 ; faute de frappe (Damerau-Levenshtein
  ≤ 1, mots de 4 lettres au moins, même écriture) 80 / 60 / 40 ; 8 mots au plus. Résultats groupés par page ; Entrée
  ouvre la page, fait défiler jusqu'à l'entrée et la surligne 1 s. Les mots-clés sont dans les deux langues (chercher
  « proxy » trouve « Mandataire » en français).
- **Aussi dans ⌘K** : la palette de J1 cherche dans le même registre (« Réglages : Taille de police du terminal »).
- **Réglages écrits par l'app seule** (J10 §5.6) : la fenêtre écrit `settings.json` (affichage) ou appelle
  `SettingsUpdate` du démon ; un fichier modifié à la main est relu à chaud (J1) et ses erreurs s'affichent en haut de
  la page concernée.
- **Chemins collés selon le shell** (l. 781 ; J2 §8) : `TerminalInfo` gagne `shell_kind` (`posix`, `fish`, `pwsh`,
  `cmd`, `nushell`), déduit par le démon de l'exécutable lancé puis du processus au premier plan (J6a) ; l'app cite un
  chemin glissé ou collé selon ce genre, plus selon l'OS. Réglage « Citer selon : shell du terminal (défaut) | OS ».

### 5.10 Apparence et thèmes (J14c ; l. 773, 774, 778 ; J1 §5.2, §8)

- **Thème par nom** (J1 §5.2) : sélecteur des thèmes livrés, des plugins (J8e) et du dossier `themes/`, un pour le clair,
  un pour le sombre ; aperçu en direct.
- **Accent** : une couleur qui remplace le jeton `accent` du thème actif (et ses dérivés calculés par `nyris-ui`) ; le
  test de contraste de J1 refuse un accent sous 3:1 sur le fond et le dit (« trop pâle sur fond clair »).
- **Densité** : compacte, normale (défaut), aérée — un facteur sur l'échelle d'espacement et la hauteur des lignes de
  liste de `nyris-ui` (0,85 / 1 / 1,15), sans toucher la grille du terminal.
- **Police d'UI** : famille (liste des polices du système) et taille (12 à 16) ; défaut celui de J1.
- **Icône d'app** : variantes dessinées dans `assets/brand/` (au moins : défaut, monochrome sombre, monochrome clair) ;
  macOS change l'icône du Dock à chaud (`NSApplication.applicationIconImage`, `objc2-app-kit`) ; Windows et Linux
  changent l'icône des fenêtres ; l'icône du paquet reste la défaut (Orca fait de même).
- **Barre de gauche** : apparence (suit le thème, plus claire, plus sombre) et teinte (couleur et opacité 0 à 40 %),
  clés d'Orca `leftSidebarAppearanceMode`, `leftSidebarTintColor`, `leftSidebarTintOpacity`.
- **Image de fond** (l. 774) : une image (PNG, JPEG, WebP, 8 Mio au plus, copiée dans `<NYRIS_HOME>/appearance/`)
  peinte derrière les panneaux de la fenêtre principale, opacité 0 à 15 %, flou facultatif au chargement ; jamais
  derrière la grille du terminal ni l'éditeur (lisibilité) ; le test de contraste s'applique au panneau, qui reste
  opaque au-dessus de l'image.
- **Publier un thème** (l. 774 ; J1 §8) : « Exporter en plugin » écrit un plugin au profil `data` (J8e) dans un dossier
  choisi ; « Proposer au catalogue » ouvre la page de nouvelle pull request vers `plugins/` du dépôt Nyris (catalogue
  officiel, J8 §5.12) dans le navigateur, avec le guide `docs/site/…/publier-un-theme.md`. Rien n'est envoyé par Nyris.
- **Thèmes VS Code d'OpenVSX** (l. 778 ; J2 §8) : « Importer un thème VS Code… » cherche sur `open-vsx.org` (API de
  recherche en GET, usage `openvsx` de `net::fetch`, hôtes `open-vsx.org` et son stockage), télécharge le `.vsix`
  (25 Mio au plus), le lit par `zip` (entrées `extension/package.json` et `contributes.themes[*].path` seulement ; un
  chemin avec `..` ou absolu est refusé ; 2 000 entrées et 50 Mio décompressés au plus), lit le JSON avec commentaires
  (fonction pure qui retire commentaires et virgules finales, puis `serde_json`), convertit `colors` (palette de l'UI
  et `terminal.ansi*`) et `tokenColors` (portées TextMate vers les captures tree-sitter de J9, table au plan) en un
  thème Nyris écrit dans `themes/`. Licence de l'extension montrée avant l'import.

### 5.11 Migration depuis Orca et Conductor (J14d ; l. 772 ; J3 §5.6, §8 ; J6 §8)

- **Un assistant** « Passer d'Orca à Nyris » (Général, état vide de la barre si un profil Orca existe, `nyris import
  orca [--dry-run]`) réunit tous les imports : ceux qui existent (projets, groupes, espaces, confiance, état de la barre
  de J3 ; défauts de notifications de J6c ; éléments liés de J10e ; bots et automatisations de J13) et ceux de J14. Un
  aperçu par domaine, des cases à cocher, puis l'import. Mêmes règles que J3 : copie instantanée de `profile-state.db` et
  de son `-wal` (jamais d'ouverture du fichier d'Orca), trois essais, rien écrit chez Orca, idempotent, « Nyris fait foi
  après le premier import » (un réglage déjà changé dans Nyris n'est jamais écrasé).
- **Réglages** : domaine `settings` (document `GlobalSettings`) ; table de correspondance versionnée
  (`orca_settings_map.rs`, test golden) : thème, apparence et teinte de la barre, `appIcon`, `appFontFamily`, police et
  tailles du terminal, curseur, défilement, opacités, contraste minimum, marges, copie à la sélection, clic droit qui
  colle, shell par défaut et ses arguments, shell Windows, `terminalScrollbackRows`, OSC 52, éditeur (enregistrement
  automatique, délai, minimap, retour à la ligne, blame en ligne), Markdown, préfixe de branche, renommage depuis le
  travail, notifications, mode de mise à jour et délai (`automaticUpdateMode`, `updateDelayDays`), proxy (adresse et
  exceptions ; jamais d'identifiant), ouverture des liens, navigateur. Clés inconnues ou sans équivalent : listées dans
  l'aperçu (« non repris : … »), jamais silencieuses. `telemetry` : ignoré (Nyris n'en a pas).
- **Thèmes de terminal personnalisés** (`terminalCustomThemes`) : convertis en thèmes Nyris dans `themes/`.
- **Raccourcis** : `~/.orca/keybindings.json` (`version: 1`, `keybindings`, `platforms.{darwin,linux,win32}`) ; seule la
  plateforme courante et la section commune sont lues ; chaque action d'Orca a son équivalent dans la table
  `orca_keymap_map.rs` (commandes du registre de J1) ; les conflits avec `keybindings.json` de Nyris sont montrés avant
  l'écriture et résolus en faveur de Nyris sauf choix contraire.
- **Commandes rapides** (`terminalQuickCommands`) : vers la liste du démon (J11 §5.17), dédoublonnées.
- **Hôtes SSH** (domaine `sshTargets`) : vers le registre d'hôtes de J11i (alias, utilisateur, port, rebond ; jamais
  de phrase de passe), à côté de l'import de `~/.ssh/config` par `ssh -G`.
- **Comptes d'agents** : listés (« 2 comptes Claude dans Orca »), jamais copiés : leurs identifiants restent où les CLI
  les ont mis ; J6d les retrouve par leur dossier.
- **Durcissement** (réponses de la vérification) : noms de thèmes assainis (ni `..` ni `/`) ; alias SSH commençant
  par `-` refusés et `ssh --` partout ; la copie instantanée de `profile-state.db` va dans un dossier 0700 supprimé
  après l'import (elle contient les secrets d'Orca) ; clés inconnues montrées par **nom** seulement ; une transaction par
  domaine, `settings.json` écrit une seule fois ; provenance par clé (`imported_from_orca` avec l'empreinte de la
  valeur) pour savoir ce qui a « changé dans Nyris ».
- **Fin de la cohabitation** : la dernière page de l'assistant dit ce qui reste d'Orca (hooks d'Orca dans les
  configurations d'agents, CLI `orca`, service `orcad`) et propose « Ouvrir le désinstallateur d'Orca » ; Nyris n'y
  touche jamais (architecture §5).
- **Conductor** (l. 772 ; J3 §8, J6 §8) : « Importer depuis Conductor » adopte les worktrees que Conductor a créés : pour
  chaque projet connu, `git worktree list` liste déjà ceux de son dépôt ; Nyris propose ceux qui vivent sous le dossier
  de Conductor (réglage, défaut `~/conductor/workspaces`, *à vérifier au plan*) comme espaces importés visibles, avec
  leurs scripts lus dans `.conductor/settings.toml` (J3c). Aucune base de Conductor n'est lue. Les sessions d'agent de
  ces espaces sont retrouvées par le scan de J6d (transcriptions de Claude et de Codex par dossier) : la reprise des
  sessions Conductor (J6 §8) est donc la reprise ordinaire.

### 5.12 Langues, paquets de langue, correcteur (J14g ; l. 434, 520, 788, 794 ; J7 l. 368)

- **Catalogues** : `rust-i18n` (déjà au lock par gpui-kit), fichiers `locales/fr.yml` et `locales/en.yml` par crate
  d'interface ; clés stables (`settings.updates.mode.notify`) ; le français est la langue source (l'interface l'est
  depuis J1). Langue : celle du système si elle est servie, sinon l'anglais ; réglage « Langue de l'interface ».
  Pluriels et nombres par les règles CLDR du catalogue ; dates par le format de la langue.
- **Extraction** : J14g passe sur toutes les chaînes d'interface de l'app (et les messages humains de la CLI, en
  français et en anglais selon `LANG`) ; les messages d'erreur du démon portent un code et des arguments, traduits par
  le client (J8 décision 4 garde le code stable).
- **Test** : chaque clé de `fr.yml` existe dans `en.yml` et inversement ; aucune chaîne littérale d'interface hors
  catalogue (lint par `syn` sur les appels de `nyris-ui` qui prennent un libellé, *à arrêter au plan*) ; largeur : un
  pseudo-langage (`+40 %`) passe la suite d'interface pour trouver les coupures.
- **Paquets de langue** (l. 434 ; J8 §8) : contribution `languagePacks` des plugins au profil `data` : un dossier
  `locales/<code>.yml` ; une langue absente du cœur devient choisissable ; une clé manquante retombe sur l'anglais. Les
  neuf autres langues d'Orca sont livrées par J14y (§5.35) ; un paquet de langue en ajoute d'autres.
- **Correcteur** (l. 520, J7 l. 368, J9 §8) : le trait `SpellChecker` de gpui-base reçoit trois mises en œuvre —
  macOS `NSSpellChecker` (`objc2-app-kit`), Windows `ISpellCheckerFactory` (API de vérification d'orthographe de
  Windows 8+), Linux `spellbook` avec les dictionnaires Hunspell déjà installés (`/usr/share/hunspell`) ; aucun
  dictionnaire livré (SCOWL d'Orca non repris). Langues suivies : celles du système, plus un choix par champ (composer,
  éditeur Markdown, message de commit). Désactivable ; jamais dans le terminal ni dans le code (seulement les
  commentaires et chaînes si J14m l'active pour le code, désactivé par défaut).

### 5.13 Confidentialité, journaux, plantages, gels, avis (J14e ; l. 808–814, 827, 828)

- **Télémétrie** (l. 808, `[cloud]`) — Décision : **aucune télémétrie, ni anonyme ni sur accord ; rien à accepter** —
  pourquoi : architecture §18 (PostHog abandonné, pas de backend) ; la règle « aucune télémétrie sans accord » est
  tenue au plus strict. Page Réglages > Confidentialité : ce qui sort de la machine et quand (vérification des mises à
  jour vers GitHub : adresse IP et version visibles par GitHub ; `net::fetch` à la demande ; agents, `gh`, `glab`, `git`
  qui sortent d'eux-mêmes), avec les interrupteurs existants et le journal des appels de J12.
- **Journaux** (l. 809) : `<NYRIS_HOME>/logs/` (J0), rotation (10 fichiers de 10 Mio par processus), « Ouvrir le dossier
  des journaux », `nyris logs [--follow] [--process daemon|app|pty-host]`. Les journaux ne contiennent jamais de valeur
  de secret ni de corps de requête (règles existantes) ; les chemins y restent (machine locale).
- **Nettoyage** (fonction pure `scrub`, `nyris-runtime`, test par cas) : appliqué à tout ce qui peut quitter la machine
  (rapport de plantage, paquet de diagnostic, issue préremplie) :
  - dossier personnel → `~` ; nom d'utilisateur (et nom complet du compte) → `<utilisateur>` ; nom de la machine →
    `<machine>` ;
  - chemins des projets connus → `<projet:N>` (N stable dans le rapport), autres chemins absolus hors du système et du
    paquet → `<chemin>` ;
  - requêtes et fragments d'URL retirés (`https://hôte/chemin?…` → `https://hôte/chemin`), identifiants d'URL
    (`user:pass@`) retirés ;
  - valeurs de variables d'environnement jamais incluses (noms seulement) ;
  - motifs de secrets : le détecteur des messages sortants de J13 (préfixes connus : `ghp_`, `github_pat_`, `glpat-`,
    `sk-`, `xox[bp]-`, `AKIA`, clés PEM, JWT, chaînes à forte entropie de 32 caractères et plus) → `<secret>` ;
    valeurs du coffre connues du démon → `<secret>` ;
  - adresses e-mail → `<email>` ; adresses IP (IPv4, IPv6, 100.64/10, publiques) → `<ip>` ; noms `*.ts.net` et alias
    SSH → `<hôte>` ;
  - chemins Windows (`C:\Users\x`, formes échappées `\\`, noms courts `X~1`), UNC `\\wsl.localhost\<distro>\home\x`,
    `/mnt/c/Users/x`, `/Volumes/<nom>` ;
  - noms de dépôts dans les URL distantes, noms de branches et d'espaces → `<dépôt>`, `<branche>`, `<espace>` ;
  - préfixes ajoutés : `gho_`, `ghu_`, `ghs_`, `ghr_`, `sk_live_`, `AIza`, `hf_`, `npm_`, `xapp-`, jetons de bot
    Telegram (`\d+:[A-Za-z0-9_-]{35}`) ; les SHA git de 40 caractères hexadécimaux sont exemptés de l'entropie ;
  - URL à capacité : sujets ntfy, routes `/h/`, liens de gists secrets → `<lien>` ;
  - rapports `.ips` : seulement l'exception et les cadres, jamais `crashReporterKey` ni les UUID de machine (ce serait
    un identifiant d'installation) ;
  - captures jointes à un avis : avertissement « vérifiez le contenu de l'image » (aucun nettoyage d'image).
- **Plantages** (l. 810) : un crochet de panique Rust dans chaque binaire écrit `<NYRIS_HOME>/crashes/<horodatage>-
  <processus>.json` (version, OS, architecture, message, pile symbolisée, 50 dernières lignes de journal, dernières
  actions de l'app) ; les plantages natifs sont lus au lancement suivant dans les rapports du système (macOS :
  `~/Library/Logs/DiagnosticReports/` aux noms des binaires de Nyris ; Windows : rapports WER du dossier de
  l'utilisateur ; Linux : rien, `RLIMIT_CORE` 0 de J10). Au lancement suivant : bandeau « Nyris s'est arrêté
  (démon, 14:02) » → « Voir le rapport » (texte nettoyé, modifiable), « Copier », « Ouvrir une issue », « Ignorer ».
  Aucun envoi automatique, aucun Crashpad.
- **Récupération du rendu** (l. 810) — Décision : **mode sans échec plutôt que repli GPU** — pourquoi : GPUI n'a pas de
  rendu logiciel de secours ni de processus de rendu séparé à relancer ; ce qui casse au démarrage est un thème, un
  plugin, une disposition restaurée ou le pilote. L'app écrit un marqueur avant sa première image ; deux lancements de
  suite morts avant elle → le troisième démarre « sans échec » (thème par défaut, plugins désactivés, fenêtres non
  restaurées, image de fond retirée) avec un bandeau qui dit pourquoi et « Redémarrer normalement ». Le diagnostic du
  pilote (nom du GPU, API) entre dans le rapport.
- **Gels** (l. 811) : un fil de garde dans l'app vérifie toutes les 500 ms que la boucle principale de GPUI a tourné ;
  au-delà de 2 s, il note le début du gel, la dernière action en cours (nom de commande ou de requête) et les
  1 000 dernières entrées du journal de l'app ; s'il dure plus de 10 s et que l'app est tuée, le marqueur reste et le
  lancement suivant propose le rapport (« gel précédent, 34 s, pendant : ouvrir le graphe git »). Le démon fait de même
  pour ses fils d'exécution bloquants. Décision : **pas d'échantillonnage de la pile du fil gelé** — pourquoi : l. 811
  demande la garde et les rapports des gels précédents, que le marqueur, la durée et l'action en cours donnent ; la
  coupe est demandée par la vérification (question 15).
- **Paquet de diagnostic** (l. 809, envoi `[cloud]` remplacé) : « Créer un paquet de diagnostic… » écrit une archive
  `nyris-diagnostic-<date>.zip` choisie par l'humain : versions, OS, capacités, `nyris doctor`, réglages (sans secrets ;
  les références `vault:` restent des noms), journaux des 24 dernières heures, rapports de plantage et de gel, traces —
  tout passé par `scrub`, avec un aperçu avant l'écriture. Rien n'est envoyé ; l'humain l'attache où il veut.
- **Avis** (l. 813) : « Envoyer un avis… » (barre de gauche, menu Aide) ouvre un formulaire : texte, case
  « Joindre l'environnement » (version, OS, architecture, langue ; nettoyés), captures d'écran de fenêtres de Nyris
  choisies (aperçu, retouche par recadrage) ; « Ouvrir sur GitHub » ouvre la page de nouvelle issue du dépôt dans le
  navigateur du système avec le titre et le corps en paramètres (6 000 caractères au plus) et copie les images dans le
  presse-papiers pour les coller sur GitHub. Aucun service.
- **Étoile** (l. 812) — Décision : **pas d'invite ; une seule ligne, dans « À propos » et en bas des « Nouveautés » de
  la première mise à jour : « Nyris vous sert ? Une étoile sur GitHub aide le projet »** — pourquoi : l'invite répétée
  après des « moments de valeur » est un procédé insistant ; la ligne la remplace sans rien demander.
- **Autorisations (développeur)** (l. 814) : page qui montre l'état des autorisations macOS de Nyris (Accessibilité et
  Enregistrement de l'écran pour J12, Accès complet au disque de l'aide de J13, Automatisation, Microphone, Réseau
  local) avec « Ouvrir les réglages du système » ; un **test de réseau local** (connexion TCP à une adresse saisie, pour
  le cas TN3179 de J11) ; l'**attribution TCC des terminaux** : une explication et l'état (un outil lancé dans un
  terminal de Nyris demande l'accès au nom de Nyris, processus responsable) ; sous Windows et Linux, la page montre ce
  qui s'applique (pare-feu, groupes `input` et `video`).
- **Traces** (l. 827) : le démon écrit ses intervalles `tracing` (requêtes, opérations longues, git, appels réseau) dans
  `<NYRIS_HOME>/traces/` (JSONL, 7 jours, 200 Mio au plus) ; `nyris trace list|show <id>|export --otlp-json <fichier>`
  (format OTLP en JSON, qu'un collecteur lit par fichier) ; page Diagnostics : lenteurs récentes, requêtes au-delà de leur
  budget, identifiants de trace cliquables (ceux que J11 montre sur le téléphone). Décision : **l'export OTLP se fait
  par fichier, sans envoi réseau** — pourquoi : l. 827 dit « OTLP export » ; un collecteur lit le fichier (coupe de la
  question 15).
- **Budgets de charge utile** (l. 828) : un test de la CI rejoue les scénarios golden du protocole (architecture §6) et
  vérifie la taille de chaque message type contre une table de budgets (`proto/budgets.toml` : instantané de terminal
  80×24, liste de 500 espaces, événement d'état d'agent, page de la page Tâches…) ; un dépassement de plus de 10 % fait
  échouer la CI avec le message et la valeur.

### 5.14 Cycle de vie de l'app (J14f ; l. 795–797, 805, 806, 818, 819 ; J4 §8 ; J8 §5.2 ; J11 l. 609)

- **`nyris` dans le `PATH`** (l. 805 ; J8 §5.2) : macOS : « Installer la commande `nyris` » crée le lien
  `/usr/local/bin/nyris` → `/Applications/Nyris.app/Contents/MacOS/nyris` (chemin stable : la pose remplace le paquet,
  pas le lien) ; si le dossier n'est pas inscriptible, l'invite d'administrateur du système (`osascript … with
  administrator privileges`, chemin d'Orca), jamais Nyris avec `sudo`. Windows : posé par l'installateur (§5.3). Linux :
  `.deb` et `.rpm` le posent ; l'AppImage propose `~/.local/bin/nyris` (lien vers un petit lanceur qui suit l'AppImage
  déplacée). WSL : J14j. `NYRIS_CLI` (J8a) reste posé pour les terminaux. `nyris doctor` dit si `nyris` du `PATH` est
  celui de l'app installée.
- **Instance unique par profil** (l. 818) : l'app prend un verrou dans `NYRIS_HOME` (un profil = un `NYRIS_HOME`, J14p
  pour les profils nommés) ; un second lancement transmet ses arguments (fichiers, dossiers, URL `nyris://`) à l'app
  ouverte par le relais `AppCommand` du démon (J8a) et sort ; « CLI-launch redirect » (l. 819) : `nyris open <chemin>`
  et `nyris <URL>` passent par le même relais, l'app vient au premier plan.
- **Ouvrir depuis l'OS** (l. 797) : un dossier déposé sur l'icône du Dock, « Ouvrir avec Nyris » ou passé en argument
  devient un projet (ajout de J3, confirmé si ce n'est pas un dépôt git) ou s'ouvre dans l'espace qui le contient ; un
  fichier s'ouvre dans l'éditeur de J9 dans l'espace qui le contient, sinon dans une fenêtre « Fichiers hors projet ».
  Associations déclarées par J14a ; macOS par `application:openURLs:` (`objc2-app-kit`), Windows et Linux par
  `argv`.
- **Liens `nyris://`** (l. 819 ; J11 l. 609) : grammaire fermée, analysée par une fonction pure :
  `nyris://open?project=…&workspace=…&file=…&line=…`, `nyris://prompt?…` (J11 : brouillon prérempli, jamais envoyé),
  `nyris://pair?…` (J11 : offre d'appairage, confirmation sur l'hôte), `nyris://connect?connector=…` (J13 : ouvre la
  page de connexion du connecteur), `nyris://bot?handle=…`, `nyris://settings?page=…&q=…`. Décision : **un lien ne
  fait que naviguer ou préremplir ; toute action reste un clic de l'humain dans l'app** — pourquoi : un lien vient d'une
  page web ou d'un message (texte non fiable). Paramètre inconnu ignoré, chemin hors des projets connus refusé
  (« Ce lien vise un dossier inconnu »), 8 Kio au plus.
- **« Ouvrir dans »** (l. 796) : la liste des éditeurs et apps de J9 (éditeur externe) devient réglable : cocher les
  apps proposées (détectées par leurs identifiants de paquet sous macOS, registre sous Windows, `.desktop` sous Linux :
  VS Code, Cursor, Zed, JetBrains, Xcode, Sublime, Finder ou Explorateur, Terminal, iTerm, Ghostty, Warp…), ordre, app
  par défaut du bouton ; ajout d'une app par son chemin. Commandes d'Orca reprises (`external-editors`, créditées).
- **Désinstallation** (l. 806) : « Désinstaller Nyris… » (menu de l'app, `nyris uninstall [--plan] [--yes]`, geste
  humain) montre un plan puis l'applique :
  - hooks et entrées marqués « Nyris » dans les configurations d'agents (J6b), jamais une entrée non marquée ni celles
    d'Orca ;
  - skills et serveurs MCP posés par les transactions de J8c et J8d (journal des transactions) ;
  - lien `nyris` du `PATH`, service utilisateur (launchd, systemd, tâche planifiée), écoute et service de J11b ;
  - démons gérés sur les hôtes SSH (« Oublier et désinstaller » de J11i, hôte par hôte ; un hôte injoignable est listé,
    pas bloquant) ;
  - entrées du coffre de Nyris ; schéma `nyris` et associations (Windows : par le désinstallateur) ;
  - **données** : gardées par défaut ; « Supprimer aussi mes données » (case non cochée, `NYRIS_HOME` entier, confirmé
    par le nom du dossier) ;
  - processus : arrête l'app, le démon et le pty-host (terminaux fermés, dit dans le plan) ;
  - enfin : macOS met `Nyris.app` à la corbeille ; Windows lance le désinstallateur NSIS ; Linux dit la commande du
    gestionnaire de paquets ou supprime l'AppImage.
  Une étape qui échoue est rapportée avec son détail ; les autres continuent (forme d'Orca).
- **Accueil** (l. 795) — Décision : **une liste « Pour commencer » au premier lancement, dans la barre de gauche, pas
  de visite en surimpression** — pourquoi : l'architecture §19 bis ouvre l'app sur le dernier état, sans écran
  d'accueil ; les visites guidées sont du bruit. Éléments, chacun faisable ou ignorable, la liste disparaît quand tout
  est fait ou fermé : importer depuis Orca (si présent), ajouter un projet, agents détectés (J6a), autoriser les
  notifications, installer `nyris` dans le `PATH`, choisir le thème, mode de mise à jour, appairer un téléphone. **Astuces
  contextuelles** : une ligne dans les états vides et sous les champs concernés (« ⌘J saute à n'importe quel espace »),
  jamais une bulle. **Nouveautés** (« feature wall ») : après une mise à jour, une page « Nouveautés de 1.3 » (notes de
  publication) s'ouvre en onglet non focalisé une fois, avec le réglage « Ne plus ouvrir ».
- **« À propos »** (J4 §8) : versions de l'app, du démon, du pty-host, de la CLI, du protocole ; canal ; date de la
  publication ; « Copier les informations » (nettoyées) ; licence MIT, notices, lien du dépôt ; ligne de l'étoile (§5.13).

### 5.15 Passe UX, passe accessibilité, essais en machines virtuelles (J14h ; l. 787 ; architecture §17 ; J12 l. 731)

- **Passe UX** : chaque écran de l'app est parcouru avec les grilles des skills `ai-anti-slop` et `ui-ux-improver`
  (états vides, chargement, erreur, confirmations, cohérence des dispositions, textes) ; un tableau `docs/ux-pass.md`
  liste écran, constat, correction, plan. Les corrections sont des retouches, pas des fonctions neuves ; une fonction
  manquante découverte devient une ligne de `docs/features.md` placée.
- **Passe accessibilité ensuite** : navigation complète au clavier (Tab, flèches, Échap partout ; aucune action
  souris seule), rôles et libellés AccessKit sur chaque composant, contraste WCAG AA (test de J1 étendu à toutes les
  combinaisons de thème, d'accent et de densité), tailles minimales de cible, réduction des animations (réglage du
  système respecté), essais avec VoiceOver (macOS), Narrateur et NVDA (Windows), Orca (le lecteur d'écran de GNOME).
- **Essais en machines virtuelles** (architecture §17) : macOS (compte neuf : `.dmg` ouvert sans avertissement au chemin
  A, étapes de premier lancement du chemin B suivies à la lettre sur macOS 14 et 15,
  `nyris` dans le `PATH`, mise à jour N → N+1 puis retour), Windows 11 (installation sans droits d'administrateur,
  SmartScreen, mise à jour, ConPTY, notifications), Ubuntu LTS et Fedora (`apt` et `dnf` depuis les dépôts signés,
  AppImage, Wayland et X11, presse-papiers dans les deux sens — vérification que J12 avait laissée, J12 l. 731).
- **Index de recherche des sessions** (J7 §5, J7f) : le banc de J7f est rejoué sur la machine de référence ; Décision :
  **pas d'index tant que la recherche reste sous 3 s sur 1 Gio de transcriptions** — pourquoi : J7 l'a voulu ainsi ;
  un index sans contenu ne se décide que sur une mesure. Au-delà, J14h ouvre une ligne pour J14l.
- **Fin de la chaîne de sortie** : J14h finit par la publication `1.0.0-rc.1` sur le canal RC.

### 5.16 Site, documentation, publication (J14w ; l. 789 ; J13 §8)

- **Dépôt public** : il l'est déjà (sous MIT) ; J14w vérifie `LICENSE`, `THIRD_PARTY_NOTICES.md`, `SECURITY.md`
  (comment signaler une faille ; empreintes de la clé de publication, de la clé de secours et de la clé OpenPGP ; comment
  vérifier un téléchargement à la main), `CONTRIBUTING.md` (traductions comprises), modèles d'issue (dont celui que
  remplit « Envoyer un avis »).
- **Site** : pages statiques générées depuis `docs/site/` (Markdown, générateur statique sous licence MIT à arrêter au
  plan) et publiées sur GitHub Pages par la CI ; aucune mesure d'audience, aucune ressource tierce (polices servies par
  le site). Contenu : accueil, téléchargements (lus dans le manifeste du canal Stable, sommes affichées), documentation,
  notes de publication, confidentialité.
- **Documentation**, en français et en anglais : prise en main, migration depuis Orca, chaque page de l'app, raccourcis
  (générés depuis le registre de J1), CLI (générée depuis `clap`), protocole et capacités, configuration gérée (§5.23),
  sécurité et modèle de menace (J8, J10, J11, J13 résumés), recettes de bots (les « 24 modèles » d'Orca non repris par
  J13 deviennent des pages de recettes), publier un thème, plugins.
- **Publication de la v1.0** : quand tous les plans de J14 sont fusionnés (§7), la CI publie `v1.0.0` sur Stable
  (validation manuelle de l'environnement protégé) ; `docs/features.md` : toutes les cases de J14 cochées ou annotées
  « Reste après v1 » avec le renvoi au §8.

### 5.17 Windows et WSL (J14j ; l. 779, 780, 805 ; J6 l. 256, 270 ; J9 l. 513 ; J10 l. 478 ; J11 l. 568, 579, 581–584, 598 ; J12 l. 730)

- **Hooks d'agents sous Windows** (J6b : « Hooks sous Windows : J14 ») : `nyris hook` (J6) existe sous Windows ; J14j
  écrit les commandes de hook dans les formes que Claude et Codex acceptent sous Windows (chemin de `nyris.exe` cité
  pour `cmd`), retire le refus `UNSUPPORTED` et passe les tests de J6b en CI Windows.
- **Notifications Windows** (J6c, J12 l. 730) : notifications toast par WinRT (`ToastNotificationManager`, crate
  `windows`), liées à l'AppUserModelID posé par l'installateur ; clic → ouvre l'espace (argument d'activation) ; badge
  de la barre des tâches (nombre d'agents qui ont besoin de vous) par `ITaskbarList3` superposition.
- **Lanceur de la CLI** (J12 l. 730) : `bin\nyris.exe` de l'installateur (§5.3) ; un hook appelé depuis un shell sans `PATH` à
  jour passe par `NYRIS_CLI`.
- **Service sous Windows** (J11 §5.14) : `nyris serve service install|status|uninstall` crée une tâche planifiée « à
  l'ouverture de session » qui lance le démon en partage (même tâche que J0, avec l'option) ; pas de service Windows
  système (il tournerait hors de la session de l'utilisateur, sans son profil ni son coffre).
- **Hôte SSH sous Windows** (J11i) : le démon géré se pose dans `%LOCALAPPDATA%\Nyris\server\<version>\` par `ssh` et
  PowerShell (`Expand-Archive`), vérifié contre le manifeste ; pont par `nyris.exe bridge` ; OpenSSH pour Windows.
- **Mode administrateur** (l. 779 ; J2 §8). Décision : **une fenêtre élevée séparée, que le démon en intégrité moyenne
  lance sans jamais la piloter** — pourquoi : un tube réservé à l'intégrité élevée ne peut pas recevoir le démon en
  intégrité moyenne, et un tube ouvert à l'intégrité moyenne laisserait tout processus de l'utilisateur qui pilote le
  démon taper dans un shell administrateur (contournement d'UAC par construction) ; Windows Terminal refuse de mêler
  onglets élevés et non élevés pour cette raison (*à vérifier*). « Nouveau terminal administrateur » (menu, palette ;
  jamais depuis la CLI d'un agent : geste humain, J8) lance par `ShellExecuteExW` avec `runas` (invite UAC)
  `nyris-elevate.exe`, qui ouvre **sa propre fenêtre** avec un ConPTY et le shell choisi : aucun tube que le démon
  écrit, aucun agent, aucun relais vers le téléphone ni le client web, bandeau rouge « Administrateur ». Les fichiers
  élevés sont lancés depuis `%LOCALAPPDATA%`, inscriptible par l'utilisateur : un code de l'utilisateur pourrait les
  remplacer avant le clic UAC. La spec l'écrit donc : **le mode administrateur n'est pas une frontière de sécurité**
  contre un code qui tourne déjà sous l'utilisateur ; au chemin B, la fenêtre dit en plus que le lanceur n'est pas
  signé (l. 779 demande un lanceur signé).
- **ConPTY de repli** (l. 780 ; J2c2) : réglage « ConPTY : système (défaut) | livré » ; « livré » charge `conpty.dll`
  du dossier `conpty\` (qui lance `OpenConsole.exe`) au lieu de `kernel32` ; proposé d'office sous Windows 10 avant
  22H2 (`RtlGetVersion`), où le ConPTY du système manque des corrections (sauts de ligne, souris).
- **WSL** (J11 décision 22 : WSL entier en J14) — Décision : **une distribution WSL est un hôte comme un hôte SSH : un
  démon géré dans la distribution, rejoint par un pont `wsl.exe -d <distro> -- ~/.nyris/server/current/nyris bridge`**
  — pourquoi : J11 §5.20 a déjà l'installation vérifiée, la bascule `current`, le pont par stdin et la délégation ; le
  transport `wsl.exe` remplace `ssh` sans autre changement. Détails :
  - détection des distributions (`wsl.exe -l -v`, sortie UTF-16), état (arrêtée, en marche), version 2 exigée ;
    distributions dans le sélecteur d'hôte (l. 568), dans la barre de gauche avec l'état « WSL arrêté » (l. 598) et
    « Démarrer » ;
  - démon géré : « Envoyer depuis cette machine » (archive Linux de la même publication, prise dans les paquets de
    l'installateur Windows qui la porte) puis vérifiée par le manifeste ;
  - hôtes WSL relayés vers le téléphone (l. 579) : ce sont des hôtes du démon Windows, servis par le lien de J11 ;
  - migration des projets `\\wsl.localhost\<distro>\…` (l. 582) : un projet ajouté par ce chemin depuis Windows est
    proposé « Ouvrir dans WSL » (même dépôt, hôte WSL) ; l'import d'Orca reprend ses projets WSL ainsi ;
  - aides invitées (l. 583) : dans la distribution, `nyris` du démon géré est mis dans le `PATH` par
    `~/.local/bin/nyris` (lien), `NYRIS_CLI` posé ; la CLI s'enregistre (l. 805 « WSL CLI registration ») ; les hooks
    des agents de la distribution parlent au démon de la distribution ;
  - dossiers Windows ouverts depuis WSL (l. 584) : un chemin `/mnt/c/…` ouvert depuis un terminal WSL est proposé
    comme projet Windows (hôte local) ;
  - agents dans WSL (J6 l. 256) : la détection de J6a tourne dans le démon de la distribution ; Codex sous WSL et la
    CLI Windows seule (J6 l. 270, enveloppe de Codex) : `CODEX_HOME` de la distribution, verrou de J6d ; `agent hooks
    prepare-codex` sous WSL (J10 l. 478) passe par le démon de la distribution ;
  - recherche de texte (J9 l. 513) : dans le démon de la distribution (pas de ripgrep à router).

### 5.18 Autres agents (J14k ; J6 l. 271–302, 310, 313–318, 322, 326, 327, 329, 330, 352, 353, 355 ; J6e l. 391–393 ; J7 l. 271–302, 298, 367 ; J8 racines)

- **Principe** : le catalogue de J6a lance déjà tous les agents (OSC 7501, titre, processus). J14k ajoute, agent par
  agent, ce qu'Orca a dans ses intégrations, dans l'ordre de l'usage public (Gemini, OpenCode, omp, Cursor, Copilot,
  Grok, Droid, Kiro, Amp, puis les autres) et en six lots d'environ sept agents : hooks d'état (forme de J6b : entrées
  marquées « Nyris », retrait propre), transcriptions et reprise (`--resume` de chaque CLI), modèles et effort,
  racines de skills (J8 décision 9 : les racines des 40 autres agents d'Orca) et racines MCP (J8d, même liste), ACP et ses dialectes (Orca
  `acp-dialects/`, J7e : écarts propres à chaque agent ; mention `@chemin` en `resource_link` pour Gemini ; serveur
  privé et greffon d'état d'OpenCode ; serveurs MCP et transcriptions d'omp), l'extension d'omp (J6b), Pi RPC
  (`omp --mode rpc`, l. 298, 367) par le pair JSON-lines de J7a, la bascule ⌘⇧J des agents ACP (J7f, après
  vérification de leur reprise en terminal). Chaque agent passe par sa fixture de sortie, comme J6 et J7.
- **Sessions des autres agents** (l. 391–393) : panneau Sessions, recherche plein texte (même scan que J7f) et passage
  d'une session à un autre agent pour chaque agent ajouté.
- **Vérification réelle** : un agent sans compte disponible (Cursor, Copilot, Grok…) est livré sur fixture publique et
  marqué « non vérifié en réel » dans `docs/features.md` et sa page.
- **Usages et comptes** (l. 310, 313–318, 322) : chaque usage `[undocumented]` d'Orca (Cursor, Grok, Antigravity,
  Copilot, ZCode, OpenCode Go) est fait (architecture §18), avec « Usage indisponible » quand le point d'accès casse ;
  les jetons lus là où la CLI de l'agent les range (trousseau ou fichier de l'agent), avec l'accord affiché une fois ;
  appels par l'appel `curl` gardé. Comptes Antigravity (l. 322) comme ceux de J6d.
- **Statistiques** (l. 326, 327) : OpenCode et Muse dans la vue `stats` de J6d. **Carte d'usage à partager** (l. 329) :
  une image PNG générée par GPUI hors écran (période, coût, jetons, agents ; aucun chemin), copiée ou enregistrée.
  **Flux de statistiques de sessions et de PR** (l. 330) : la vue `stats` gagne sessions par jour et PR ouvertes ou
  fusionnées depuis un espace (J5), localement.
- **Sources de quotas de T3Code** (l. 352, 353, 355) : une source HTTP déclarée par l'humain (URL, chemin JSON des
  champs, jeton par `vault:`) est lue par `curl` gardé ; Décision : **une source sur la boucle locale (CLIProxyAPI)
  est admise seulement si l'humain l'a déclarée telle, par exception nommée à la garde de destination de J12** —
  pourquoi : CLIProxyAPI tourne sur `127.0.0.1` ; la garde reste entière pour tout le reste. Quotas mis en commun
  (l. 355) : somme des comptes d'un même fournisseur dans l'élément Limites.

### 5.19 Agents, chat et comptes avec le coffre (J14l ; J6 l. 257, 260, 261, 267, 284, 294, 311, 320, 321 ; J7 l. 269, 382, 394, 409, 410)

- **Variables par agent et par chat** (l. 257, 382) : réglage de lancement par agent (J6a) et par chat (J7) : liste
  `NOM = valeur | vault:<nom>` ; les valeurs littérales sont refusées pour un nom qui ressemble à un secret (`*_KEY`,
  `*_TOKEN`, `*_SECRET`, `*PASSWORD*`) : elles vont au coffre.
- **Clés DeepSeek et MiniMax** (l. 284, 294) : au coffre, posées dans l'environnement du seul agent qui les lit.
- **Cartes de secret** (l. 410) : un agent demande un secret par `nyris secret request <nom> --reason …` ; une carte
  apparaît dans le chat ; l'humain répond par une référence 1Password (`op://…`, résolue par `op read` au lancement,
  jamais par Nyris) ou par une valeur saisie qui va au coffre ; l'agent reçoit le nom de la variable posée dans son
  prochain processus, jamais la valeur dans la transcription.
- **Usage OAuth de Claude** (l. 311 ; J6 décision 11) : le démon lit l'élément de trousseau de Claude Code (accord du
  système ; « Toujours autoriser » gardé par l'identité stable au chemin A ou au certificat auto-signé, redemandé après
  chaque mise à jour au chemin ad hoc) et appelle
  le point d'usage OAuth par `curl` gardé ; repli sur le `statusLine` de J6d.
- **Historique partagé entre comptes de Codex et copie de conversation** (l. 320, 269 ; J6 décision 17) : « Continuer
  avec <compte> » copie la transcription de la session dans le dossier du compte cible (format de Codex inchangé) puis
  reprend ; **bascule automatique** (l. 321) : réglage désactivé par défaut, « à 100 % d'une fenêtre, relancer la
  session sur le compte suivant » (ordre des comptes de J6d).
- **Mises à jour des CLI d'agents** (l. 261) : la page Agents montre la version installée et la dernière (lue par la
  commande de l'agent : `claude update --check` si elle existe, sinon le registre npm ou Homebrew par `net::fetch`) ;
  « Mettre à jour » lance la commande de mise à jour de l'agent dans un terminal visible (geste humain) ; réglage « Me
  prévenir » (défaut) ou « Ne pas vérifier ». Aussi depuis le téléphone (l. 650) avec `HumanProof`.
- **Règles d'état locales** (l. 260) : `<NYRIS_HOME>/agent-state-rules.json` surcharge les règles intégrées de J6a
  (même schéma ; erreurs montrées ; une règle locale ne peut que restreindre ou ajouter des motifs).
- **Synchronisation du thème de Claude Code** (l. 267) : réglage d'Orca (`claudeCodeThemeSync`) : Nyris écrit le thème
  `light`/`dark` de Claude dans sa configuration au changement de thème, entrée marquée, valeur d'origine gardée et
  rendue à la désactivation.
- **Magasins étrangers** (l. 394) : import en lecture seule des sessions d'autres outils (copie instantanée de leur
  base SQLite comme pour Orca, jamais d'ouverture directe), par source déclarée au plan.
- **Lecture à voix haute** (l. 409) : J14s.

### 5.20 Éditeur et terminal (J14m ; l. 506, 508 ; J9 §8 et décision 26)

- **Mode Vim** (l. 506) : un mode modal dans l'éditeur de J9 (normal, insertion, visuel ligne et caractère ; mouvements,
  opérateurs `d c y`, objets de texte courants, registres sans nom et `"+`, `.`, recherche `/ ? n N`, `:w :q :s`
  limités) ; désactivé par défaut ; ⌘ garde les raccourcis de l'app ; sous Windows et Linux, `Ctrl-W/V/R/D/U/O` vont à
  Vim sauf une liste réservée de l'app. Valeurs de `monaco-vim` d'Orca non reprises
  (code), le comportement vient de Vim lui-même.
- **Minimap** (l. 506) : désactivée par défaut (Orca) ; rendu par blocs de couleur des lignes (pas de texte), zone
  visible déplaçable.
- **Markdown riche** (l. 508 ; J9 §5.11) : mode « Riche » à côté d'Aperçu et Source, sur le `TextView` de gpui-base :
  édition sur place des titres, listes, citations, encadrés, tableaux à la souris (ajout de ligne et de colonne),
  menu `/`, liens `[[` vers les fichiers de l'espace, front matter en panneau ; le Markdown écrit reste celui de la
  source (aller-retour testé sur des goldens) ; notes de revue de J9 gardées.
- **Remplacer dans tous les fichiers** : dans la recherche de J9c, « Remplacer » avec aperçu par fichier, cases,
  « Tout remplacer » en une opération longue annulable ; un fichier modifié sur le disque entre l'aperçu et l'écriture
  est sauté et listé.
- **Sélection multiple dans l'explorateur** : ⇧-clic et ⌘-clic, actions de groupe (supprimer, déplacer, glisser vers un
  agent).
- **`.editorconfig`** : `charset` (écrit l'encodage de J9a) et `trim_trailing_whitespace` à l'enregistrement.
- **Correcteur** dans le Markdown et les messages de commit (moteur de J14g).
- **Rebase interactif et indexation par ligne** : J14n.

### 5.21 Git, forges et tickets (J14n ; l. 220, 228, 229, 230–232, 241, 554, 555 ; J5d ; J6e)

- **Forges branchables** (l. 241) : l'énumération interne de J5d devient un trait `Forge` (lister, détail, créer PR et
  issue, vérifications, commentaires) ; trois mises en œuvre neuves par l'appel `curl` gardé et un jeton au coffre :
  **Bitbucket** Cloud et Data Center (l. 230), **Azure DevOps** (l. 231), **Gitea et Forgejo** (l. 232, même API).
  Détection par l'URL du distant ; « Connecter » demande un jeton personnel (page d'aide de chaque forge ; portée
  minimale dite).
- **Plusieurs comptes par hôte** (J5d) : sélection du compte `gh` par dépôt (`gh auth token --user` lu à la volée par
  `gh` lui-même ; Nyris passe `GH_TOKEN` dans l'environnement du seul `gh` lancé) ; page Réglages > Git > Hébergeurs.
- **Piles natives de GitHub** (l. 220 ; J5d) : quand l'API des piles répond, la page de PR montre la pile et la file de
  fusion ; sinon la base empilée par la lignée de J3 reste.
- **Graphe des pipelines GitLab** (l. 229) : jobs en colonnes par étape avec leurs `needs` en arêtes, dessinés par le
  composant de graphe de J5c.
- **Feuille de route de Projects v2** (l. 228) : vue calendrier des éléments par champs de date (début, fin, ou
  itération), zoom mois et trimestre, glisser pour changer les dates (mutation GraphQL par `gh api`).
- **OAuth de Linear** (l. 554 ; J10 §8) : connexion par OAuth 2 avec PKCE et redirection vers la boucle locale (RFC
  8252 : écoute à usage unique sur `127.0.0.1:<port libre>`, `httparse`, 5 min ; §8.5) ; jeton et jeton de rafraîchissement
  au coffre ; rafraîchi par le démon. Décision : **une application OAuth publique du projet (identifiant compilé, aucun
  secret client) si Linear accepte un client public avec PKCE, sinon l'application de l'utilisateur** — *à vérifier au
  plan*. La clé d'API de J10e reste possible.
- **Jira** (l. 555) : authentification par nom et mot de passe des vieux Server sans jeton (au coffre, Basic par
  `--variable`) ; **envoi de pièces jointes** (`POST …/attachments` multipart par `curl -F` avec le fichier choisi par
  l'humain, `X-Atlassian-Token: no-check`).
- **Rebase interactif** (J5, J9 §8) : éditeur de liste (choisir, reformuler, fusionner, écraser, supprimer,
  réordonner au glisser) qui écrit le fichier `git-rebase-todo` puis lance `git rebase -i` avec un `GIT_SEQUENCE_EDITOR`
  qui le copie ; arrêts sur conflit repris par la vue de conflits de J5. **Indexation par ligne** : dans le diff de J5b,
  sélection de lignes → « Indexer les lignes » / « Retirer » par un patch partiel appliqué par `git apply --cached`.
- **Export de l'attribution** (J6e : « métadonnées du diff, Orca ») : « Exporter l'attribution » écrit les lignes
  écrites par agent d'un commit en notes git (`refs/notes/nyris-ai`), au format d'Orca, jamais poussées seules.

### 5.22 Projets multi-dépôts et finitions des projets (J14o ; l. 132, 133, 136, 141, 220, 240 ; J3 §8)

- **Groupes de projets et import d'un dossier** (l. 132) : « Ajouter un dossier qui contient plusieurs dépôts » scanne
  (parcours `ignore` de J3d, `.gitignore` respecté, profondeur 4) et crée un groupe avec ses dépôts imbriqués.
- **Projet multi-dépôts** (l. 240) : un projet déclare des membres (dépôts ou sous-modules) et une disposition de
  worktrees (`<racine de tâche>/<membre>`) ; **dossier de tâche** (l. 133) : créer une tâche crée un worktree par
  membre sur la même branche, sous un dossier commun ; espaces dossier non git (l. 133) : un dossier simple sans git.
  Suppression par inode (J3 §8), bases par membre. Commits et PR croisés (l. 240) : « Committer partout » et « Ouvrir
  les PR » font une opération par membre et lient les PR entre elles dans leur description. **Revues multi-dépôts** (l.
  220) : la page de revue liste les PR du dossier de tâche ensemble.
- **`worktree.include`** (`orca.yaml`, J3) : liste de fichiers non suivis copiés dans chaque worktree neuf (`.env.local`
  par exemple), copie locale, jamais de lien.
- **Préréglages sparse** (l. 136, 141) : choix de dossiers à la création (`git sparse-checkout set --cone`), préréglages
  par dépôt.
- **Détecteurs de setup** (J3 §8) : invites d'import des scripts de Superset, Codex, cmux, Cursor, Capy, Copilot et
  devcontainer (forme de `setup-script-imports` d'Orca, déjà suivie pour Conductor en J3c).
- **Sources de worktrees et visibilité** (J3 §8) : dossiers supplémentaires où chercher des worktrees externes ; défauts
  globaux de visibilité (montrer ou cacher les externes).
- **Éditeur des statuts** (J3d) : ajouter, renommer, couleur, icône, ordre ; remplace l'édition de `settings.json`.
- **Emoji** (J3 §8) : menu `:shortcode:` dans les champs de nom (table emojibase, MIT) ; un emoji dans un nom d'espace
  devient des mots dans la branche (`🐛 fix` → `bug-fix`).
- **Variables et secrets de projet** (J3 §8 ; clé `secrets` d'`orca.yaml`) : page de réglages du projet ; `secrets:` liste
  des noms, valeurs au coffre (`vault:projet/<id>/<nom>`), posées dans l'environnement des scripts de setup et des
  terminaux de l'espace si l'humain l'a choisi (avec l'avertissement : ce que le terminal affiche part dans son flux,
  vers le téléphone et le client web, §5.8) ; jamais dans `orca.yaml`.

### 5.23 Machines, profils, administration, réseau (J14p ; l. 436, 492, 573, 599, 606, 799, 807, 825 ; J11 l. 458)

- **Profils** (l. 599, 573) : un profil est un `NYRIS_HOME` nommé sous `<dossier de données>/profiles/<nom>` ; sélecteur
  au lancement (`nyris-app --profile`, menu « Changer de profil »), un démon par profil (socket par profil, déjà
  versionné par la règle 4 de l'architecture §5), instance unique par profil (§5.14). Profil servi (l. 573) : `nyris
  serve --profile <nom>`.
- **État d'un profil : export et retour** (l. 599, 492) : `nyris profile state export <fichier>` écrit une archive
  (réglages, raccourcis, thèmes, commandes rapides, liste des projets, statuts ; ni secrets ni journaux) ; `import` la
  relit en aperçu ; `rollback --to <instantané>` repose un des instantanés de la base (`VACUUM INTO` quotidien gardé 7
  jours, plus ceux des mises à jour) — geste humain.
- **Configuration gérée** (l. 807, 825) : politique de la machine lue par le démon, la CLI et l'app, qui l'emporte sur
  les réglages : macOS `/Library/Managed Preferences/dev.nyris.app.plist` (profils de configuration, MDM), Windows
  `HKLM\Software\Policies\Nyris` (GPO), Linux `/etc/nyris/policy.json`. Clés : mode, canal et délai de mise à jour
  (`update.mode` forcé, versions épinglées), niveaux de permission admis (interdire l'accès complet), agents et
  fournisseurs admis, accès distant (partage, appairage, relais, webhooks coupés), catalogues de plugins imposés et
  catalogues interdits (**catalogues d'entreprise**, l. 436), proxy. Un réglage verrouillé s'affiche grisé avec « Géré
  par votre organisation ». Schéma publié dans la documentation (§5.16).
- **Proxy et réseau** (l. 799) : page Réseau (J12) : proxy manuel (HTTP, HTTPS, exceptions), proxy du système
  (macOS : `SCDynamicStoreCopyProxies` ; Windows : `WinHttpGetIEProxyConfigForCurrentUser`), fichier PAC évalué **par
  le système** (macOS `CFNetworkCopyProxiesForAutoConfigurationScript`, Windows `WinHttpGetProxyForUrl`) — aucun
  JavaScript dans Nyris ; sous Linux, le PAC déclaré par GNOME ou KDE est évalué par la commande `proxy` de
  libproxy (paquet `libproxy-tools`), lancée comme processus séparé (aucune liaison, donc aucune bibliothèque LGPL dans
  Nyris), réponse gardée 5 min par hôte ; sans cette commande, la page dit quoi installer ; identifiants du proxy au coffre, passés à `curl` par
  `--variable` ; autorité de certification ajoutée : un fichier PEM choisi, fusionné avec le magasin du système dans
  `<NYRIS_HOME>/cache/ca-bundle.pem` passé par `--cacert` (*à vérifier au plan* selon le moteur TLS de `curl` de chaque
  OS). Le proxy s'applique à `net::fetch`, à l'appel gardé et, sur option, à l'environnement des terminaux et des
  agents (`HTTPS_PROXY`, `NO_PROXY`, forme d'Orca `configured-proxy-child-env`).
- **Relais MCP à secrets** (J11 l. 458 : `mcp connect|env|exec`) : `nyris mcp exec <serveur>` lance un serveur MCP
  enregistré avec ses variables résolues depuis le coffre, sur la machine qui tient le coffre ; `mcp connect` relie un
  agent d'une autre machine à ce serveur par le tunnel de J11 (stdio transporté) ; `mcp env` montre les noms (jamais les
  valeurs). L'agent ne voit jamais la clé (base de Composio, J14r).
- **Nyris comme serveur MCP** (l. 610, partie locale) : `nyris mcp serve` est un serveur MCP par stdio (JSON-RPC, le
  pair JSON-lines de J7a) que Claude Code ou Codex ajoutent (`claude mcp add nyris -- nyris mcp serve`) ; ses outils
  reprennent les commandes de J8 (lister les espaces et les fils, lancer un agent, envoyer, lire, attendre les
  événements) avec les mêmes règles : l'appelant est un agent, aucun geste humain ne passe (3), portée de la délégation
  de J11 sur une machine appairée. Le point HTTP avec OAuth pour des agents hébergés (ChatGPT) : §8.4, §8.5.
- **Poursuivre un fil ailleurs** (l. 606) : « Continuer sur <machine> » arrête la session (fin de tour), copie la
  transcription de l'agent vers le dossier équivalent sur l'autre machine (copie de J11i, chemin du projet traduit par
  l'emplacement de J3 sur cet hôte), puis la reprend là-bas ; Claude et Codex d'abord, les autres avec J14k.

### 5.24 Navigateur, carnets, partages, computer use sous Wayland (J14q ; l. 428, 454, 455, 491, 516, 697, 709–712, 718, 720, 727, 760)

- **Import depuis le navigateur réel** (l. 709, 710, 712, 491 ; J12 §4) : geste humain, profil choisi (Chrome, Edge,
  Vivaldi, Brave), vers un profil Nyris **fermé aux agents par défaut** (`agent_access` de J12) ; cookies déchiffrés par
  la clé du navigateur (macOS : élément « Safe Storage » du trousseau, accord du système ; Windows : DPAPI et clé
  `app_bound` quand elle est lisible, sinon refus dit ; Linux : Secret Service), copie instantanée des bases (jamais
  ouvertes en place) ; historique et liste d'extensions (réinstallées depuis le Web Store, jamais copiées) ; `nyris
  browser cookie import|refresh|sources` (humain seul).
- **Gestionnaire de mots de passe** (l. 711) : coffre de mots de passe par profil de navigateur (au trousseau, un
  élément par site) ; invite d'enregistrement à la soumission d'un formulaire dans une fenêtre que l'humain pilote ;
  remplissage au clic de l'humain seulement ; import CSV et depuis Chromium ; jamais lisible par un agent ni par CDP
  quand un agent pilote l'onglet (J12).
- **Noyaux Jupyter** (l. 516) : exécution des cellules par le protocole Jupyter (ZeroMQ, crate `zeromq` en pur Rust,
  licence à vérifier, ou le `jupyter kernel` de l'utilisateur relié par ses fichiers de connexion) ; noyaux découverts
  par `jupyter kernelspec list --json` ; environnements Python de l'utilisateur (venv, conda), jamais installés par
  Nyris ; sorties dans la vue de J12e.
- **Partages par gist secret** (l. 428, 454, 455, 697, 718, 760 ; décision du §4) : `nyris skills share <nom>`,
  `nyris artifacts share <id>`, « Partager la page » du navigateur (instantané HTML ou PDF de J12e) et le partage d'un
  bot (J14r) publient un **gist secret** par `gh gist create` : aperçu du contenu, passage par le détecteur de secrets
  de J13 (un secret probable bloque), geste humain ; le lien est copié ; « Retirer le partage » supprime le gist ; liste
  des partages dans Réglages > Artefacts. `skills install <URL de gist>` installe une skill partagée (transaction de
  J8c, `--approve`).
- **Entrées du computer use sous Wayland** (l. 720, 727 ; J12 décision 34) : clic, saisie, défilement, glisser et
  raccourcis par le portail XDG RemoteDesktop (`org.freedesktop.portal.RemoteDesktop`, D-Bus par `zbus`) et `libei`
  (crate `reis`, licence à vérifier au plan) ; la session du portail demande l'accord de l'utilisateur une fois, le
  jeton de restauration (`restore_token`) est gardé au coffre (J14i) ; sans portail (compositeur qui ne l'a pas), la
  raison reste « Wayland : saisie non prise en charge par ce compositeur ». Mêmes règles que J12 (fenêtre visée,
  validations, pas de vol du focus quand le portail le permet).

### 5.25 Bots et connecteurs (J14r ; l. 465, 467, 469–472, 740, 746, 751, 755, 759, 760 ; J5 l. 233)

- **Google** (l. 755, 469–472 ; J5 l. 233) — Décision : **le client OAuth est celui de l'utilisateur** (`bot
  google-setup` le guide : projet Google Cloud, API à activer, écran de consentement « interne » ou en test,
  identifiant d'app de bureau) — pourquoi : un client partagé par tous les utilisateurs de Nyris demanderait la
  vérification de Google pour Gmail (portées restreintes) et ferait de Nyris un service ; Orca fait de même avec son
  assistant. OAuth avec PKCE et boucle locale (§5.21), jeton de rafraîchissement au coffre, rafraîchi par le démon.
  Gmail, Agenda, Drive, Docs, Sheets, Contacts en lecture et en écriture selon les portées accordées, `nyris
  google|gmail|calendar|drive|docs|sheets|contacts …` (formes d'Orca), déclencheurs sur courriel et événements dans les
  automatisations de J13 (scrutation par l'API d'historique, pas de push qui demanderait une écoute publique).
- **Composio et outils de bot** (l. 746, 465, 467) : clé Composio au coffre ; ses outils servis à l'agent du bot par
  le relais MCP à secrets (`mcp exec`, J14p) : l'agent voit des outils, jamais la clé ; `bot tools add|connect|rm`,
  `bot composio …`.
- **Feishu / Lark** (l. 751) : connecteur par la connexion longue (WebSocket sortant, même exception nommée que Slack
  en J13), identifiants d'app au coffre ; mêmes règles que les autres connecteurs (qui peut demander, détecteur de
  secrets, texte non fiable).
- **Entrée publique des webhooks** (l. 759) : `nyris-relay` gagne une entrée HTTPS facultative `POST /h/<route>` ; le
  relais transmet la requête au démon par le tunnel de l'hôte (J11b) ; la signature du webhook est vérifiée par le
  démon comme en J13c. Décision : **le relais voit le corps des webhooks qu'il reçoit, et la page le dit** — pourquoi :
  TLS se termine au relais ; c'est un relais que l'on héberge soi-même, et ces corps viennent d'un tiers (GitHub, un
  déploiement), pas des terminaux ni des clés. Désactivée par défaut, par route.
- **Partage d'un bot et artefacts publics** (l. 760) : gist secret (§5.24) avec le dossier du bot sans sa mémoire
  privée ni ses secrets ; import par `bot import <URL>` (J13e).
- **Membres distants d'un groupe** (l. 740) : un bot d'une machine appairée devient membre d'une salle par la fédération
  de J11j (tunnel `peer`) ; les posts voyagent par le tunnel ; profondeur de relais et plafond de J13 comptés sur
  l'ensemble ; une machine non appairée ne poste jamais. Sur le téléphone, connexion des outils et partage d'un bot
  (J11 l. 644) : J14u, J14v.

### 5.26 Voix (J14s ; J6 l. 343–345 ; J7 l. 409 ; J8 l. 494)

> **Erratum (pré-vol J14, E1)** : les lignes de `docs/features.md` sont l. 343 (dictée sur l'appareil, modes), l. 344
> (transcription en ligne **et nettoyage du texte dicté par une IA**) et l. 345 (pastille). Le nettoyage fait partie
> de J14 (J14s T5) : même point compatible OpenAI et même clé, facultatif, désactivé par défaut, le texte n'allant
> nulle part ailleurs.

- **Dictée sur l'appareil** (l. 343) : `sherpa-onnx` (Apache-2.0) avec les familles de modèles d'Orca (Parakeet,
  Nemotron, Zipformer, SenseVoice, Whisper), téléchargées à la demande depuis leurs publications (usage `speech` de
  `net::fetch`, sommes épinglées dans un catalogue signé avec la publication) dans `<NYRIS_HOME>/speech/` ; micro par
  `cpal`, choix du micro, détection de voix (VAD Silero du même runtime), modes maintenir, bascule, automatique
  (l. 344) ; pastille de dictée dans le composer, l'éditeur et le terminal (texte inséré, jamais envoyé seul).
- **Transcription en ligne** (l. 345 ; l. 494) : facultative, par une clé OpenAI au coffre (`nyris speech openai-key
  set|clear|status` : `set` ouvre la saisie dans l'app) ou un point compatible déclaré, `POST` par l'appel `curl` gardé ;
  l'audio ne part que si l'humain l'a choisie.
- **Lecture à voix haute** (J7 l. 409) : synthèse du système (macOS `AVSpeechSynthesizer`, Windows `SpeechSynthesizer`
  de WinRT, Linux `spd-say` de speech-dispatcher) ; surlignage mot à mot là où le système donne les limites de mots
  (macOS, Windows) ; les formules sont lues par leur texte LaTeX simplifié.
- **Réglages Voix** : modèles installés et leur taille, micro, raccourci, langue, transcription en ligne.

### 5.27 Barre des menus, attention, énergie (J14t ; l. 820, 826 ; J4 §8 ; J6 l. 304, 337, 340, 341, 346–348 ; J12 l. 729, 731)

- **Icône de barre des menus** (l. 341, 729) : macOS `NSStatusItem` (`objc2-app-kit`) avec le nombre d'agents qui ont
  besoin de vous et un menu (espaces en attente, « Ouvrir Nyris », « Tout mettre en sourdine ») ; « Réduire dans la
  barre des menus » ; Windows : zone de notification (`Shell_NotifyIconW`) ; Linux : StatusNotifierItem par D-Bus.
- **État des notifications** (l. 729) : la page Notifications montre si le système les autorise
  (`UNUserNotificationCenter.getNotificationSettings`) et ouvre ses réglages.
- **Sons** (l. 337 ; J6c) : son par catégorie (agent fini, besoin de vous, vérification échouée) joué par l'API du
  système (`NSSound`, `PlaySoundW`, `canberra-gtk-play` s'il existe) pendant que la notification reste muette ; sons
  livrés et sons de l'utilisateur (WAV, AIFF, 2 s au plus).
- **Badge du lanceur Linux** (l. 340, 731) : `com.canonical.Unity.LauncherEntry` par D-Bus (GNOME avec extension, KDE).
- **Balayage à deux doigts** (J4 §8, l. 729) : macOS par les phases de défilement de `NSEvent` (moniteur local par
  `objc2-app-kit`) si gpui ne les donne toujours pas ; historique des espaces de J4d.
- **Machine éveillée sous Linux et Windows** (l. 304, 820) : Linux `systemd-inhibit --what=idle:sleep` tenu par le
  démon ; Windows `SetThreadExecutionState(ES_SYSTEM_REQUIRED)` ; **fermeture du capot sous Linux** (l. 820) : option
  `handle-lid-switch` ajoutée au même inhibiteur, désactivée par défaut, dite dans l'élément « Éveillé » ; macOS garde
  `caffeinate` de J6c (assertion de veille, l. 820).
- **Profils d'activité de fond** (l. 826) : Performances, Équilibré (défaut), Économie ; sur batterie ou en mode
  économie d'énergie (macOS `NSProcessInfo.isLowPowerModeEnabled`, `IOPSCopyPowerSourcesInfo` ; Windows
  `GetSystemPowerStatus` ; Linux `/sys/class/power_supply`), Équilibré double les intervalles de scrutation du démon
  (statut git, forges, usages, sources des automatisations) et Économie les quadruple et suspend les Nightly ; une
  automatisation planifiée n'est jamais sautée, seulement les scrutations.
- **Avis de performance** (l. 347) : bandeaux « 12 onglets inactifs gardent 2,1 Gio — Libérer » (stationnement de J4),
  « Disque presque plein (3 Gio) — Voir l'espace des worktrees » (J5e), « Chats d'espaces supprimés — Nettoyer ».
- **Gestionnaire de ressources** (l. 348) : la page Ressources de J4d gagne processeur et mémoire par espace, terminal et
  agent (arbre des processus du pty-host), tri, « Arrêter » (geste humain, confirmé), et les commandes du démon
  (redémarrer le démon, redémarrer les terminaux, §5.5).
- **Animal** (l. 346) : un petit personnage animé dans un coin de la fenêtre qui réagit à l'état des agents (repos,
  travail, besoin de vous, fini), feuilles de sprites livrées ou importées (PNG, 512 Kio au plus) ; désactivé par
  défaut ; respecte « réduire les animations ».

### 5.28 Apps mobiles (J14u Android, J14v iOS ; l. 647–666, 679, 681 ; J11 §5.25)

- **Les deux** : dictée (l. 647) sur l'appareil ou par l'ordinateur (l'audio part vers le démon appairé, J14s) avec la
  pastille flottante ; audio bidirectionnel (l. 648 : parler à un agent et entendre sa réponse lue, par la dictée et la
  lecture à voix haute) ; lecture à voix haute avec surlignage (l. 664) ; widgets d'activité des agents et d'usage (l.
  663 : Glance sous Android, WidgetKit sous iOS, données rafraîchies par la file hors ligne de J11c) ; feuille de
  partage (l. 665 : un partage entrant devient un nouveau fil avec pièces jointes, brouillon jamais envoyé seul) ;
  raccourcis d'écran d'accueil (l. 666) ; « nouvelle version disponible » (l. 653 : Android lit le manifeste du canal et
  propose le Play Store ou l'APK ; iOS lit la source AltStore ou TestFlight) ; réglages Voix (l. 651) ; mises à jour de
  l'app de bureau et des CLI d'agents depuis le téléphone (l. 650, §5.5, §5.19) ; connexion des outils et partage d'un
  bot (J11 l. 644, §5.25).
- **Android** (J14u) : Live Updates d'Android 16 pour les agents en cours (l. 662, notifications de progression, mises à
  jour par UnifiedPush) ; détection de la présence du Play Store (l. 657) et déménagement de fiche (l. 653) ; outils de
  publication (l. 658 : fastlane `supply`, clé de signature de l'upload dans les secrets de la CI) ; la piste Play Store
  s'active quand le compte développeur existe (décision du propriétaire, comme les comptes de §4), sa production après
  la revue de Google (§8.4) ; l'APK des publications GitHub reste la voie de base.
- **iOS** (J14v) : disposition iPad (l. 654 : barre latérale ; l. 679 : vue partagée adaptative, palette au clavier
  matériel et raccourcis) ; transcription sur l'appareil par `SpeechTranscriber` (l. 681, iOS 26+, repli vers l'hôte) ;
  outils de publication (l. 658 : fastlane ; source AltStore Classic / SideStore dans les deux chemins ; TestFlight au
  chemin A seulement). Décision : **la fiche App Store attend après la v1** — pourquoi : elle dépend de la revue
  d'Apple, un accord de tiers. **Live Activities** d'iOS (l. 662) : démarrées et mises à jour par l'app elle-même tant
  qu'elle reçoit des données (premier plan, rafraîchissement en arrière-plan, file hors ligne de J11c) ; **mises à jour
  par push quand l'app dort, envoyées directement par le démon de l'utilisateur** : jeton de push de l'activité
  transmis au démon par le lien, `POST` HTTP/2 vers le service APNs d'Apple par l'appel `curl` gardé (`--http2`, hôte
  APNs dans la liste de l'usage `apns`), jeton d'authentification ES256 signé par `ring` avec une clé APNs (`.p8`) au
  coffre. Décision : **APNs direct depuis le démon, sans passerelle** — pourquoi : la passerelle d'Orca est `[cloud]` ;
  le démon est déjà l'envoyeur de ntfy. Condition : la clé doit appartenir à l'équipe qui a signé l'app installée, donc
  au chemin A (le propriétaire, pour ses appareils) ou à un utilisateur qui signe sa propre build avec son propre compte
  payant (une build SideStore signée par un Apple ID gratuit n'a pas le droit de push : *à vérifier*) ; sans clé, les
  Live Activities se mettent à jour à chaque réveil de l'app et les notifications passent par ntfy (J11c). Les
  notifications de fin (l. 649) profitent du même chemin quand la clé existe. **APNs n'existe qu'en HTTP/2** : au
  démarrage, le démon vérifie `curl -V` (fonction `HTTP2`) sur les trois OS. Le `curl.exe` livré par Windows (Schannel),
  que J10 prend en premier, n'a pas HTTP/2 : **sous Windows, l'envoi APNs passe par une machine macOS ou Linux appairée
  (J11) qui tient la clé**, sinon il est désactivé avec la raison dite et ntfy prend le relais.

### 5.29 CLI

Formes de J8 (objets nus, codes 0, 1, 2, 3, 124 ; « geste humain » = 3 depuis un agent ou une CLI distante) :
- `nyris update status|check` ; `nyris update install|rollback` (humain ; aucun `--to` : seul retour, la version
  gardée, §5.6) ; `nyris update channel
  <stable|rc|nightly>` (humain) ;
- `nyris daemon restart [--pty-host]` (l. 483 ; `--pty-host` humain, dit les terminaux qui se ferment) ;
- `nyris import orca [--dry-run] [--only settings,keybindings,…]`, `nyris import conductor [--dry-run]` (humain hors
  `--dry-run`) ;
- `nyris vault list|rm|test`, `nyris vault set <nom>` (ouvre la saisie dans l'app) ; `nyris secret request` (agents) ;
- `nyris logs`, `nyris trace list|show|export`, `nyris diagnostics bundle <fichier>` (aperçu dans l'app),
  `nyris doctor` (J11k) complété : signature, `PATH`, coffre, mises à jour ;
- `nyris uninstall [--plan] [--yes]` (humain) ; `nyris open <chemin|URL>` ;
- `nyris profile list|state export|import|rollback` (l. 492) ; `nyris policy show` ;
- `nyris speech openai-key set|clear|status` (l. 494) ;
- `nyris mcp connect|env|exec` (J11 l. 458), `nyris mcp serve` (l. 610), `nyris skills share`, `nyris artifacts share|list|unshare`, `nyris browser
  cookie import|refresh|sources`, `nyris google|gmail|calendar|drive|docs|sheets|contacts …`, `nyris bot tools …`,
  `nyris bot composio …`, `nyris bot google-setup` ;
- `nyris wsl list|install|start` (J14j).

### 5.30 Données

Une migration par plan qui en a besoin, numérotée à la suite de J13 à son contrat :
- J14b : `update_state` (version installée, précédente, canal, mode, délai, versions écartées, dernière vérification,
  téléchargement en cours) — `pending.json` reste un fichier, lu avant l'ouverture de la base ;
- J14e : `crash_reports` (index local : processus, date, vu, ignoré ; le texte reste en fichier) ;
- J14i : `vault_entries` (noms seulement, §5.8) ; colonnes `key_hw` et `key_ref` de `devices` et des hôtes (référence
  vers l'enclave ou le TPM) ;
- J14j : hôtes de genre `wsl` (lignes, pas de colonnes, règle de J3) ;
- J14n : `forge_accounts` (forge, hôte, référence `vault:`) ;
- J14o : `project_members`, `task_folders` ;
- J14q : `shares` (genre, objet, identifiant du gist, date) ; `browser_passwords_index` (site, identifiant, référence
  `vault:` ; aucun mot de passe en base) ;
- les autres plans ajoutent des clés de réglage, pas de tables.

### 5.31 Protocole

- `update.proto` : `UpdateStatus`, `UpdateCheck`, `UpdateDownload`, `UpdateApply` (avec `HumanProof` à distance),
  `UpdateRollback`, `UpdateMarkOk` (démon et app), événement `UpdateProgress` ; `SettingsRegistry` (J14c) dans `daemon.proto`.
- `vault.proto` : `VaultSet`, `VaultDelete`, `VaultList`, `VaultTest` ; jamais de valeur en réponse ; table des portées
  de J11 §5.9 : `VaultSet` réservé au genre `desktop` local.
- `diagnostics.proto` : `CrashList`, `CrashGet` (texte nettoyé), `CrashDismiss`, `TraceList`, `TraceGet`,
  `DiagnosticBundle` (opération longue de J5a).
- Blocs ajoutés : `ImportOrca` (domaines J14), `ImportConductor`, `TerminalInfo.shell_kind`, `ProfileState*`,
  `PolicyGet`, requêtes de WSL, de forges, de partages, de connecteurs, de voix et d'énergie dans les fichiers de leurs
  jalons. Capacités du §3. Tout ajout passe par le `match` exhaustif des portées de J11 §5.9 (test existant).

### 5.32 Budgets

- Vérification des mises à jour : 1 requête par 24 h (plus les nouveaux essais) ; manifeste ≤ 64 Kio, 10 s ; paquet ≤ la
  taille du manifeste et 400 Mio, 30 min.
- Pose : app fermée → nouvelle app peinte en moins de 10 s sur la machine de référence ; démon : reprise du pty-host
  sans perte (test de J2).
- Lancement à froid de l'app : toujours < 500 ms (architecture §2) ; la lecture de `pending.json`, du marqueur de
  lancement et des rapports de plantage ne dépasse pas 5 ms.
- Recherche des réglages : < 4 ms par frappe pour 1 500 entrées.
- Fil de garde des gels : un réveil toutes les 500 ms, aucune allocation en régime normal.
- Coffre : une lecture par appel qui en a besoin, mise en cache 60 s dans le démon au plus, effacée à la mise en veille.

### 5.33 Accessibilité

- Fenêtre Réglages : champ de recherche nommé, résultats en liste avec position annoncée, chaque contrôle avec son
  libellé et sa description lus ; « Géré par votre organisation » lu.
- Pastille de mise à jour : annoncée une fois (« Mise à jour 1.2.0 prête »), atteignable au clavier.
- Assistant d'import et plan de désinstallation : tableaux navigables, cases à cocher avec leur nom.
- Mode Vim et Markdown riche : modes annoncés ; Animal et image de fond ignorés par les lecteurs d'écran.
- Toute la passe du §5.15.

### 5.34 Serveurs de langage (J14x ; J9 §4 et décision 5)

- **Client LSP dans le démon** (les serveurs sont des enfants durables, règle de `provider-exec` de J12) : JSON-RPC à
  en-têtes `Content-Length` sur stdio, types de `lsp-types`, un serveur par (espace, langage), démarré à l'ouverture du
  premier fichier du langage, arrêté 10 min après le dernier, redémarré au plus 3 fois par 5 min puis « Serveur de
  langage arrêté — Relancer ». Sur un hôte distant (J11), le serveur tourne dans le démon de l'hôte.
- **Confiance du dépôt.** Décision : **un serveur ne démarre que pour un dépôt approuvé par la confiance de J7 §5.15,
  aussi sur un hôte distant ; avant, une bannière « Activer les serveurs de langage pour ce dépôt »** — pourquoi :
  plusieurs serveurs exécutent du code du dépôt (`rust-analyzer` lance `build.rs` et les macros procédurales,
  `typescript-language-server` charge `node_modules/typescript` et les greffons du `tsconfig`, `jdtls` importe Gradle ou
  Maven, `gopls` peut télécharger une chaîne d'outils) : sans garde, cloner suffirait à exécuter (Workspace Trust de VS
  Code).
- **Serveurs** : ceux que l'utilisateur a installés. Décision : **seules les commandes du `settings.json` utilisateur
  (ou du catalogue compilé) sont admises, avec un chemin résolu hors de la racine du dépôt** — pourquoi : le `PATH` de
  connexion peut contenir un `bin/` de projet (direnv, `node_modules/.bin`) et une entrée de réglage de projet est une
  commande. Lignes de lancement du catalogue : `rust-analyzer`, `typescript-language-server --stdio`,
  `basedpyright-langserver --stdio` ou `pyright-langserver --stdio`, `gopls`, `clangd`, `sourcekit-lsp`, `jdtls -data
  <dossier par espace>`, `lua-language-server`, `yaml-language-server --stdio`, `vscode-json-language-server --stdio`,
  `vscode-css-language-server --stdio`, `marksman server` ; plus une entrée par langage dans `settings.json` utilisateur
  (commande, arguments, options d'initialisation). Rien n'est livré, donc aucune licence à tenir. Nyris n'installe aucun
  serveur ; un serveur absent donne « Installer rust-analyzer » qui ouvre un terminal avec la commande documentée
  (geste humain).
- **Synchronisation** : le tampon de l'éditeur de J9 envoie ses changements incrémentaux (`didChange`), `didSave`,
  `didClose` ; les fichiers changés par un agent sur le disque passent par `workspace/didChangeWatchedFiles` (veilleur
  de J9).
- **Fonctions** : diagnostics (soulignés, gouttière, panneau Problèmes par espace, comptés dans la barre d'état) ; survol
  et aide de signature ; complétion (liste sous le curseur, documentation à côté, extraits) ; aller à la définition, à
  l'implémentation, références (liste de J9c) ; renommer (aperçu des modifications par fichier, comme « Remplacer
  partout ») ; formater (document et sélection ; au choix à l'enregistrement) ; actions de code (ampoule, ⌘.) ; symboles
  du document et de l'espace dans ⌘K. Aucun débogueur (non-objectif). Raccourcis : actions de code par `⌘.`
  sous macOS (qui demande Maj sur un Mac AZERTY, *à vérifier dans la correspondance de gpui*) avec `⌥↩` en second ;
  sous Linux, pas `Ctrl+.` (sélecteur d'emoji d'IBus, *à vérifier*) ; sous Windows, aucun `Ctrl+Alt+…` (AltGr en
  AZERTY).
- **Budgets** : réponse de complétion affichée si elle arrive en moins de 300 ms après la frappe, sinon à l'arrivée sans
  bloquer la saisie ; un serveur qui dépasse 4 Gio de mémoire résidente est signalé (gestionnaire de ressources de J14t).
- **Agents** : `nyris lsp diagnostics <fichier>` et `nyris lsp definition <fichier>:<ligne>:<col>` donnent aux agents
  les mêmes réponses (lecture seule).

### 5.35 Langues supplémentaires (J14y ; l. 794)

> **Erratum (pré-vol J14, E9)** : les apps Android et iOS reçoivent aussi les neuf langues (J14y T1 et T3), comme
> l'app mobile d'Orca (`mobile/locales/`, onze langues) ; ni la raison (c) ni la raison (d) du §8 ne permet de les
> reporter.

- **Neuf langues** d'Orca après le français et l'anglais : chinois simplifié et traditionnel, coréen, japonais,
  espagnol, portugais du Brésil, russe, turc, allemand, dans les catalogues de J14g.
- **Traduction** : chaque catalogue est produit depuis le français et l'anglais avec un glossaire du projet (termes
  fixes : espace, worktree, agent, pty-host…), puis relu ; un fichier `locales/<code>.review.md` liste les chaînes non
  relues par une personne de la langue, et la page Langue le dit (« traduction à relire, contributions bienvenues »).
  Les règles CLDR de pluriel (russe à trois formes, langues asiatiques à une forme) viennent du catalogue.
- **Rendu** : polices de repli CJK du système (PingFang, Microsoft YaHei/JhengHei, Yu Gothic, Malgun Gothic, Noto CJK)
  vérifiées dans le système de texte de gpui ; saisie par méthode d'entrée déjà couverte (J2, J9) ; coupure des lignes
  sans espaces (CJK) vérifiée sur les écrans de J14h.
- **Recherche** : la normalisation de la recherche des réglages (§5.9) et des palettes gère le turc (`İ`, `ı`) et les
  largeurs pleines ; un mot-clé reste trouvable dans la langue de l'interface et en anglais.
- **Tests** : catalogues complets dans les onze langues (CI) ; capture d'écran par langue des écrans principaux, revue à
  la main contre les coupures.

### 5.36 Surface HTTP auto-hébergée : client web appairé, coque web mobile, MCP avec OAuth (J14z ; l. 610, 613, 655, 656)

- **Serveur.** Décision : **une socket du mode web, désactivée par défaut, qui ne sert que sur `localhost` et derrière
  `tailscale serve` (HTTPS terminé sur la machine de l'utilisateur)** — pourquoi : seuls `localhost` et HTTPS avec un
  nom sont des contextes sécurisés ; sur `http://100.x` (interface Tailscale nue) WebCrypto `subtle`, WebAuthn (qui
  refuse aussi une IP comme identifiant de site), le service worker et Notification manquent. Réglages > Appareils >
  « Interface web ». Elle analyse les requêtes par `httparse` (J13), sert les fichiers du client embarqués dans le
  démon (liste fermée, sommes vérifiées au démarrage), avec `Content-Security-Policy: default-src 'self'; script-src
  'self' 'wasm-unsafe-eval'` (le WebAssembly ne compile pas sans ; les `<style>` injectés par `@xterm/xterm` sont *à
  vérifier*) et `X-Frame-Options: DENY`.
- **`Host` et `Origin`.** Décision : **liste fermée de `Host` (`localhost:<port>`, `127.0.0.1:<port>`, le nom
  `tailscale serve` de la machine) en plus du contrôle d'`Origin`** — pourquoi : une page rebindée vers `127.0.0.1`
  (DNS rebinding) envoie `Origin == Host` ; la spec MCP impose la validation (MUST). La mise à niveau WebSocket n'est
  acceptée que si `Origin` est sa propre origine.
- **Le relais ne sert jamais le client web.** Décision : **`nyris-relay` ne transmet que `/mcp` et les points OAuth,
  jamais de JavaScript** — pourquoi : le relais termine TLS ; s'il servait le client, un relais compromis le
  remplacerait et le Noise de bout en bout ne protégerait plus rien (la liste de sommes du service worker viendrait du
  même relais).
- **Écart à J11 décision 39** (aucune écoute sur la boucle locale) : la socket du mode web écoute sur la boucle locale
  (et `tailscale serve` y livre ses requêtes) ; toute autre écoute de J11 garde la règle. Derrière `tailscale serve`,
  tous les pairs semblent venir de la boucle locale : le brûlage de l'appairage se compte **par appareil et par
  fenêtre**, plus par adresse. Listé au §8.5.
- **Client web** : TypeScript et Preact (§3), le client du lien de J11 compilé en WebAssembly (`snow` pour Noise,
  `prost` pour le protocole) : le navigateur parle le même protocole chiffré de bout en bout que les téléphones, à
  l'intérieur du WebSocket. **Appairage** par le code ou le lien de J11f ; le navigateur crée une clé d'appareil P-256
  **non exportable** par WebCrypto, gardée dans IndexedDB ; le genre d'appareil `web` a les portées du téléphone (table
  de J11 §5.9). **Preuve humaine** : WebAuthn avec vérification de l'utilisateur (Touch ID, Windows Hello, clé) quand le
  navigateur l'a, sinon le geste est refusé depuis le web (fait depuis l'app ou le téléphone).
- **Écrans** : ceux des apps mobiles de J11 (espaces, fils, chat, terminal par `@xterm/xterm` sur le flux de J11, diff
  et revue, « Besoin de vous », validations, automatisations), jetons de thème de `nyris-ui` exportés en variables CSS,
  catalogues de J14g et J14y, accessibilité par les rôles ARIA ; notifications par l'API Notification tant que l'onglet
  est ouvert (Web Push passerait par le service de push du navigateur, un tiers : non).
- **`nyris web serve`** (l. 613, partie locale) : démarre le mode web et affiche l'adresse et le code d'appairage.
- **Coque web mobile** (l. 655) : le même client, installable comme application web (manifeste, service worker qui ne
  garde que les fichiers dont la somme figure dans le manifeste servi par le démon : un fichier changé ailleurs est
  refusé) ; les apps natives gardent « Ouvrir l'interface web » pour un appareil sans l'app.
- **Point MCP avec OAuth** (l. 610) : `/mcp` en transport HTTP « streamable » de MCP, outils de `nyris mcp serve`
  (§5.23). Serveur d'autorisation OAuth 2.1 intégré : métadonnées (`/.well-known/oauth-authorization-server` et de la
  ressource protégée), code d'autorisation avec PKCE (S256 seul), jeton d'accès de 1 h et jeton de rafraîchissement
  liés à un client, gardés **hachés** en base, portée de la délégation de J11 §5.11, révocables dans Réglages >
  Appareils. Décision : **enregistrement des clients par Client ID Metadata Documents (CIMD) d'abord, enregistrement
  dynamique en repli** — pourquoi : la spec MCP 2026-07-28 déprécie le DCR au profit des CIMD ; le démon va chercher le
  document du client **par `net::fetch`** (garde de destination de J12, contre la SSRF). Décision : **consentement
  seulement pendant une fenêtre que l'humain ouvre dans l'app (« Connecter un agent », 10 min), qui affiche l'hôte de
  redirection et un code à recopier ; hors de cette fenêtre, `/authorize` répond « aucune connexion en attente »** —
  pourquoi : sinon un inconnu qui joint `/authorize` par le relais ferait apparaître « ChatGPT demande… » dans l'app,
  avec un `client_name` et une redirection de son choix (hameçonnage du consentement).
  Exposition à un agent hébergé : par l'entrée HTTPS de `nyris-relay` (J14r) ou `tailscale funnel`, choisie et activée
  par l'humain ; un agent local (Claude Code, Codex) peut aussi passer par la boucle locale.
- **Relecture adverse** (skill `security-audit`) avant fusion, comme J11a : surface publique, OAuth, WebAssembly.
- **Coque web mobile et `tailscale serve`** : un téléphone ouvre le client web par le nom `tailscale serve` de la
  machine (contexte sécurisé) ; sans Tailscale, l'interface web n'est joignable que sur la machine elle-même.

## 6. Tests

- **Fonctions pures** (`nyris-runtime`, démon, app) :
  - manifeste : signature juste ; fausse ; clé inconnue ; clé révoquée ; rotation signée par la clé de secours
    acceptée, par une clé de publication refusée ; mauvais usage (`sums` présenté comme `manifest`) ; canal différent ; version
    égale ou plus basse ; `published_at` dans le futur ; expiré → pas de pose, `update_stale` ; taille au-delà du plafond ;
  - choix de version : délai (date inconnue → refusée), passage RC → Stable sans descente, `min_os`, version écartée ;
  - machine d'états de santé : 3 démarrages du démon sans `daemon_ok` → retour arrière et base restaurée ; 2 lancements
    de l'app sans poignée de main en 60 s, comptés par le démon → retour ; sans `pending.json`, sous les seuils ou après
    15 min → rien ;
  - évaluation du PAC sous Linux : sortie de `proxy` analysée (`direct://`, `http://hôte:port`), commande absente ;
  - `scrub` : dossier personnel, nom d'utilisateur, machine, chemins de projets, requêtes d'URL, identifiants d'URL,
    chaque préfixe de jeton, PEM, JWT, chaîne à forte entropie, e-mail, IP privée, valeur connue du coffre ; texte
    sans rien à retirer inchangé ;
  - recherche des réglages : cas d'Orca portés (exact, préfixe, sous-chaîne, faute de frappe, diacritiques, plusieurs
    mots, 2 Kio), mot-clé anglais sur interface française ;
  - catalogues : clés de `fr.yml` = clés de `en.yml` ; pseudo-langage ;
  - correspondances d'Orca : goldens de `GlobalSettings` (clés connues, inconnues listées, `telemetry` ignoré),
    `keybindings.json` (commun et plateforme, action inconnue, conflit) ;
  - liens `nyris://` : chaque forme, paramètre inconnu, chemin hors projets, 8 Kio, aucune action ;
  - plan de désinstallation : entrées marquées seulement, entrée d'Orca jamais, hôte injoignable listé ;
  - politique gérée : priorité sur les réglages, clé inconnue ignorée avec avis ;
  - JSON avec commentaires, conversion d'un thème VS Code (golden), `.vsix` avec `..` refusé ;
  - citation de chemin par `shell_kind` ; `wsl.exe -l -v` en UTF-16 ; URL de lien `nyris://` d'invite (J11) inchangée.
- **Intégration démon** (`HOME`, `NYRIS_HOME` temporaires, faux `curl` qui sert des fichiers d'exemple et enregistre
  `argv` et l'environnement, faux `codesign`/`spctl`, faux trousseau par le constructeur factice de `keyring`) :
  - `update_end_to_end` : manifeste d'exemple signé par une clé de test compilée sous `cfg(test)`, téléchargement,
    vérifications, pose dans un faux `/Applications`, bascule `bin/current`, démon relancé depuis la nouvelle copie qui
    reprend le pty-host avec ses terminaux ;
  - `update_bad_signature`, `update_bad_checksum`, `update_os_signature` : rien de posé, téléchargement supprimé ;
  - `update_host_refused` : redirection vers un hôte hors liste → refus ;
  - `update_crash_loop_rollback` : nouveau démon qui panique au démarrage → au 3e, retour et base restaurée ;
  - `update_auto_rollback_guarded` : compteurs sous les seuils → rien ; compteurs forcés après 15 min → rien ; app qui
    meurt à `exec` deux fois → retour (comptée par le démon) ; le retour est exécuté par le démon précédent, jamais par
    le `nyris` posé ; version saine → `pending.json` supprimé ;
  - `update_keys` : manifeste `stable` signé par la clé Nightly → refus ; `keys.json` de `seq` plus bas → refus ; clé
    révoquée compilée → refus même sans `keys.json` ; `freshness.json` expiré → pas de pose ; `published_at` plus vieux
    que le plus haut vu → refus ; `security: true` passe le délai ;
  - `update_protocol_hold` : pty-host au protocole N vivant, retour vers un démon au protocole N−1 → refusé avec
    « Redémarrer les terminaux d'abord » ;
  - `migration_snapshot` : démarrage sur un schéma plus ancien sans passer par le démon → copie faite avant la migration ;
  - `vault_curl_stdin` : faux `curl` : le secret arrive sur stdin, absent de l'environnement et d'`argv` ;
  - `lsp_trust` : dépôt non approuvé → aucun serveur lancé ; commande pointant dans le dépôt → refus ;
  - `web_host_allowlist` : `Host` hors liste → 421 ; CIMD vers une adresse privée → refusé par `net::fetch` ;
    `/authorize` hors fenêtre de connexion → aucune demande dans l'app ;
  - `update_pty_host_deferred` : version de protocole du pty-host changée → posé, pas pris tant qu'un terminal vit ; le
    démon N reprend le pty-host N−1 et ses terminaux ;
  - `mcp_serve` : `initialize`, `tools/list`, appel d'un outil qui lance un agent ; outil de geste humain → refus ;
  - `update_signing_floor` : installé en `developer-id`, publication en `adhoc` → refus ; `adhoc` → `developer-id`
    accepté ;
  - `lsp_roundtrip` : faux serveur de langage (fixture) : ouverture, changement, diagnostics, complétion, définition ;
    serveur qui meurt 4 fois → arrêté et signalé ;
  - `web_serve` : mode web coupé par défaut ; `Origin` étrangère → refus ; fichier embarqué à la somme fausse → le démon
    refuse de servir ; écoute en clair sur une adresse de réseau local → refus ;
  - `mcp_oauth` : enregistrement, PKCE (plain refusé), consentement sans geste humain → aucun jeton, jeton haché en base,
    révocation, portée hors délégation → refus ;
  - `apns_direct` : faux `curl`, jeton ES256 bien formé, aucune clé → repli ntfy ; `curl` sans HTTP/2 → désactivé avec
    la raison ;
  - `scrub` étendu : chaque forme ajoutée au §5.13 (chemins Windows et UNC, IPv6, `*.ts.net`, nouveaux préfixes, jeton
    Telegram, URL à capacité, champs `.ips`), SHA git gardé ;
  - magasin de test : `keyring_core` `sample` (fonction activée en développement seulement) ;
  - `update_agent_refused` : `nyris update install` depuis un terminal marqué → 3 ;
  - `update_remote_proof` : `UpdateApply` sur un lien sans `HumanProof` → refusé ;
  - `journal_lock` : second démon sur le même `NYRIS_HOME` attend le verrou ;
  - `vault_never_returns` : aucune réponse du protocole ne contient la valeur (recherche des octets) ; `VaultSet` sur
    un lien → refus ; secret posé dans l'environnement du seul enfant désigné ;
  - `orca_import_settings` : copie instantanée d'un `profile-state.db` d'exemple, aperçu, import, relance sans
    changement, réglage déjà changé dans Nyris gardé ;
  - `conductor_adopt` : worktrees sous le dossier de Conductor adoptés ;
  - `crash_report_scrubbed` : panique provoquée avec un chemin personnel et un faux jeton dans le message → rapport
    nettoyé ;
  - `diagnostic_bundle_scrubbed` ;
  - `payload_budgets` : goldens du protocole sous leurs budgets ;
  - `uninstall_plan` : hooks d'exemple de Nyris et d'Orca → seuls ceux de Nyris retirés ;
  - `deep_link_routes` : liens vers l'app par `AppCommand`, aucune requête de mutation ;
  - `wsl_bridge` (CI Windows) : faux `wsl.exe` qui lance le pont ;
  - `share_gist` : faux `gh` ; secret probable dans une skill → refus avant `gh`.
- **CLI** (`assert_cmd`) : chaque commande du §5.29 en texte et en JSON ; gestes humains → 3 depuis un terminal
  marqué ; `update check` hors ligne → 1 avec le code ; `import orca --dry-run` sans profil → message.
- **App** (fenêtres headless de gpui-kit) : Réglages (recherche, saut, surlignage, page masquée sans capacité, réglage
  verrouillé) ; apparence (accent refusé sous 3:1, densité, image de fond derrière les panneaux seulement) ; pastille
  et dialogue de retour ; assistant d'import ; liste « Pour commencer » ; mode sans échec après deux marqueurs ; bandeau
  de plantage ; « Envoyer un avis » (URL produite, nettoyée) ; mode Vim ; Markdown riche (aller-retour) ; navigation
  clavier de chaque page neuve.
- **CI** : construction des paquets sur chaque pull request sans signature ; `codesign --verify` ad hoc ;
  `THIRD_PARTY_NOTICES.md` à jour ; licences admises ; budgets de charge utile ; catalogues complets.

### Vérification manuelle : non vérifiée, à faire par le propriétaire

Mac AZERTY, comptes et clés de test, machines virtuelles du §5.15.
- Télécharger le `.dmg` Stable sur un compte macOS neuf : ouverture sans avertissement (chemin A) ou étapes de premier
  lancement de §5.2 (chemin B) ; `nyris` dans le `PATH`.
- Avec dix terminaux et trois agents vivants, passer de RC N à RC N+1 : rien ne se ferme ; « À propos » montre la
  nouvelle version ; « Revenir à la version précédente » ; puis une RC volontairement cassée (démon qui panique) :
  retour seul.
- Après une mise à jour, l'accès au trousseau et l'autorisation d'Accessibilité ne sont pas redemandés (chemin A) ; au
  chemin B, la page Autorisations les liste et les rouvre.
- Assistant « Passer d'Orca à Nyris » sur son vrai profil : aperçu, import, rien changé chez Orca.
- Réglages : chercher « police », « proxy », « mise à jour » ; changer l'accent, la densité, l'icône.
- Provoquer une panique (commande cachée de test) : bandeau, rapport sans chemin ni nom ; « Ouvrir une issue ».
- Connecter Linear par OAuth et Google avec son propre client : jetons au trousseau seulement.
- Windows 11 et Ubuntu en machine virtuelle : installation, mise à jour, terminal administrateur (Windows).
- VoiceOver sur les Réglages, l'assistant et la pastille.

## 7. Découpage en plans (décision)

**26 plans, 252 tâches.** Trois voies, dans cet ordre de priorité :

1. **Chaîne de sortie** (porte de la v1, 80 tâches) : **J14a → J14b → (J14c ∥ J14e) → (J14d ∥ J14f) → J14g → J14h**.
   Elle ne dépend d'aucun plan de parité. Dès que J14b est fusionné, chaque fusion sur la branche principale produit
   une Nightly et chaque plan fini une RC, posées par le vrai programme de mise à jour : la chaîne s'éprouve sur des
   dizaines de mises à jour réelles avant la 1.0. J14h se termine par `1.0.0-rc.1`.
2. **Coffre** (9 tâches) : **J14i**, après J14a (il lui faut l'identité signée) ; il peut tourner à côté de la chaîne
   de sortie au second agent, sans jamais la retarder.
3. **Parité** (156 tâches), après J14h, deux plans à la fois au plus : **(J14j ∥ J14k) → (J14l ∥ J14m) → (J14n ∥ J14o)
   → (J14p ∥ J14t) → (J14q ∥ J14s) → (J14r ∥ J14u) → (J14v ∥ J14x) → J14y → J14z**. Dépendances : J14l, J14n, J14o,
   J14p, J14q exigent J14i ; J14r exige J14p (relais MCP à secrets) et J13 ; J14m exige J14g (correcteur) ; J14u et
   J14v exigent J14b et J14s ; J14x exige J14m ; J14y exige J14g ; J14z exige J14p (`mcp serve`), J14r (entrée HTTPS du
   relais) et **J14y** (catalogues), d'où `J14y → J14z`.
   Chaque plan de parité finit par la grille UX et accessibilité de J14h sur ses propres écrans, et part en RC.
4. **Fermeture** : **J14w** (7 tâches), après tous les autres ; il publie `v1.0.0`.

Décision : **la v1.0 attend tous les plans de J14 ; aucun plan de parité ne bloque la chaîne de sortie, et un plan de
parité en retard ne retarde que l'étiquette** — pourquoi : architecture §2 (pas de v1 réduite) et consigne du
coordinateur (la sortie n'est jamais bloquée par un extra), tenues ensemble. Les numéros de protocole et de migration
suivent J13. Chaque plan se livre seul, coche ses lignes de `docs/features.md`, crédite Orca et se relit tâche par
tâche puis en entier ; J14a, J14b et J14i passent en plus une relecture adverse (skill `security-audit`) avant fusion,
comme J11a. Au plus deux agents lourds sur la machine ; les paquets Windows et Linux et les apps mobiles se construisent
en CI. **À la fusion de deux plans parallèles** : blocs disjoints dans les `.proto`, sous-commandes dans
`crates/nyris-cli/src/main.rs`, entrées du registre des réglages et de `commands.rs` : le second fusionné garde les
lignes des deux (règle de J6).

- **J14a — Empaquetage, signature, publication** (13 tâches ; **chemins A et B**, décision du propriétaire en attente :
  chaque étape de signature d'Apple ou de Windows s'active quand ses secrets existent, sinon la CI signe ad hoc et le
  manifeste le dit) :
  1. contrat : format du manifeste (champs `signing`, `min_safe_version`, `security`, `min_pty_protocol`), fichier de
     fraîcheur, `keys.json` à `seq`, usages de signature, quatre clés compilées (Stable, Nightly, fraîcheur, secours ;
     clés de test sous `cfg(test)`), liste des clés révoquées, équipe et sujet compilés seulement au chemin A — seule ;
  2. `net::fetch` : mode téléchargement, reprise, liste d'hôtes par usage ;
  3. paquet macOS complet à partir de `scripts/macos-dev-app.sh` (universel, `Info.plist`, icônes, schéma, documents,
     droits) ;
  4. signature *hardened runtime* (Developer ID si ses secrets existent, sinon ad hoc), notarisation et agrafage au
     chemin A seulement, `.dmg`, archive de mise à jour (CI macOS) ;
  5. installateur NSIS par utilisateur : disposition `app-<version>`, lanceur stable, `PATH`, registre, schéma,
     associations, inscription navigateur (J12 l. 527), AppUserModelID, `conpty\`, `nyris-elevate.exe` ;
  6. Authenticode par le service retenu, étape qui ne tourne que si ses secrets existent (comparaison des voies au
     début du plan, §4) ; page « Premier lancement » du chemin B (macOS, Windows) ;
  7. AppImage, `.deb`, `.rpm`, `.desktop`, icônes Linux ;
  8. clé OpenPGP, dépôts `apt` et `dnf` signés sur GitHub Pages ;
  9. flux de publication : étiquettes, Nightly (clé Nightly, ad hoc), canaux glissants, environnement protégé (clé
     Stable et identités du système seulement là), fraîcheur hebdomadaire, actions épinglées par SHA, manifeste et
     `SHA256SUMS` signés ; amendement de J11i (le manifeste fait foi) ;
  10. tap Homebrew (`nyris`, `nyris@rc`) ;
  11. notices et licences vérifiées par la CI ; `openh264` de Cisco téléchargé sous Linux ;
  12. bout en bout du chemin B réel (publication de test sur un dépôt bac à sable) ;
  13. chemin A à blanc : `codesign` avec une identité de test, `signtool` avec un certificat de test, manifeste et
      plancher `signing` ; `notarytool`, `stapler` et Authenticode réel restent en attente de la décision du
      propriétaire ; `features.md`.

  **Voies** : 1–2 d'abord ; puis macOS (3–4) ∥ Windows (5–6) ∥ Linux (7–8) dans le même agent ; 9–12.
- **J14b — Mises à jour et retour arrière** (13 tâches) :
  1. contrat `update.proto`, capacité `update.v1`, migration (`update_state`) ;
  2. vérification du manifeste et choix de version (clé par canal, `seq` et révocations, fraîcheur, plus haut
     `published_at`, délai, `security`, `min_safe_version`, `min_os`, écartées) — fonctions pures ;
  3. planification, téléchargement, vérifications de taille, de somme et du système ;
  4. pose sous macOS (préparation à côté, attente de l'app, `rename`, copie stable, `bin/current`, relance) ;
  5. pose sous Windows, AppImage ; `.deb` et `.rpm` en avis ;
  6. santé : fenêtre de 15 min, lancements comptés par le démon, retour exécuté par le démon précédent ou le lanceur
     stable, restauration et réconciliation du coffre ;
  7. copie avant migration dans l'exécuteur de migrations (tous chemins de mise à jour) ; règle de retenue du
     pty-host ;
  8. retour à la main, versions écartées, nettoyage des versions ;
  9. pty-host différé, `nyris daemon restart [--pty-host]` ;
  10. verrou de journal ;
  11. app : pastille, barre d'état, notification, bandeau de sécurité, notes, page Mises à jour, « paquet remplacé sur
      le disque » ;
  12. canaux Stable, RC, Nightly ; build locale par ⌥-clic ; mise à jour à distance avec `HumanProof` ; CLI `update` ;
  13. bout en bout, `features.md`.

  **Voies** : 1–2 ; démon (3–9) puis app (10) ; 11 ; 12.
- **J14c — Fenêtre Réglages, recherche, apparence** (11 tâches) :
  1. registre des réglages (app et `SettingsRegistry` du démon), test de couverture des clés ;
  2. fenêtre : navigation, pages existantes réunies, masquage par capacité, réglages verrouillés (forme prête pour J14p) ;
  3. recherche (règles d'Orca), résultats, saut et surlignage ; registre dans ⌘K ;
  4. pages qui n'avaient qu'un fichier : Terminal (police, shell), Commandes rapides, Notifications, Hébergeurs ;
  5. thème par nom, accent, densité, police d'UI ;
  6. icône d'app, barre de gauche, image de fond ;
  7. publier un thème (plugin, pull request vers `plugins/`) ;
  8. thèmes VS Code d'OpenVSX (`zip`, JSONC, conversion) ;
  9. `shell_kind` et citation des chemins ;
  10. accessibilité de la fenêtre ;
  11. bout en bout, `features.md`.
- **J14d — Migration depuis Orca et Conductor** (8 tâches) — **après J14c** :
  1. contrat (`ImportOrca` élargi, `ImportConductor`), capacité `import.orca.v2` ;
  2. correspondance de `GlobalSettings` (golden) ;
  3. `keybindings.json` d'Orca ;
  4. thèmes de terminal, commandes rapides, hôtes SSH, comptes listés ;
  5. assistant « Passer d'Orca à Nyris » (aperçu par domaine, imports de J3 à J13 réunis, fin de cohabitation) ;
  6. Conductor (worktrees adoptés, scripts) ;
  7. CLI `import orca|conductor` ;
  8. bout en bout, `features.md`.
- **J14e — Confidentialité, journaux, plantages, gels, avis** (9 tâches) :
  1. contrat `diagnostics.proto`, capacité, migration (`crash_reports`) ;
  2. `scrub` (liste étendue du §5.13) et ses tests ;
  3. crochet de panique, rapports du système (champs `.ips` choisis), bandeau ;
  4. mode sans échec ;
  5. gels de l'app et du démon (marqueur, durée, action en cours) ;
  6. journaux, paquet de diagnostic ;
  7. « Envoyer un avis », pages Confidentialité et Autorisations ;
  8. traces locales, export OTLP en fichier, page Diagnostics ; budgets de charge utile en CI ;
  9. bout en bout, `features.md`.
- **J14f — Cycle de vie de l'app** (10 tâches) — **après J14b** :
  1. contrat, capacité `lifecycle.v1` ;
  2. `nyris` dans le `PATH` (macOS, Linux), `doctor` ;
  3. instance unique, relais des arguments, `nyris open` ;
  4. ouvrir depuis l'OS (Dock, « Ouvrir avec », arguments) ;
  5. liens `nyris://` (analyse pure, routage) ;
  6. « Ouvrir dans » ;
  7. désinstallation (plan, exécution, CLI) ;
  8. « Pour commencer », astuces, « Nouveautés » ;
  9. « À propos », ligne de l'étoile ;
  10. bout en bout, `features.md`.
- **J14g — Langues et correcteur** (7 tâches) — **après J14c à J14f** (leurs écrans sont là) :
  1. catalogues, choix de langue, lint des chaînes littérales ;
  2. extraction : barre, onglets, terminal, git, agents, chat ;
  3. extraction : éditeur, navigateur, bots, réglages, CLI, codes d'erreur ;
  4. anglais relu, pseudo-langage passé sur la suite d'interface ;
  5. paquets de langue des plugins ;
  6. correcteur (trois OS), composer ;
  7. bout en bout, `features.md`.
- **J14h — Passe UX, passe accessibilité, essais** (9 tâches) :
  1. grille et tableau `docs/ux-pass.md` ;
  2. passe UX : barre de gauche, onglets, terminal, palette, réglages ;
  3. passe UX : git, agents, chat, tâches, orchestration ;
  4. passe UX : éditeur, navigateur, bots, automatisations, appareils ;
  5. accessibilité : clavier et rôles partout ;
  6. accessibilité : contraste (toutes les combinaisons), lecteurs d'écran des trois OS ;
  7. essais en machines virtuelles (macOS neuf, Windows 11, Ubuntu, Fedora ; presse-papiers Linux) ;
  8. banc de la recherche des sessions (J7f) ;
  9. `1.0.0-rc.1`, `features.md`.
- **J14i — Coffre de secrets et clé matérielle** (9 tâches) — **après J14a** :
  1. contrat `vault.proto`, capacité `vault.v1`, migration ;
  2. coffre par `keyring` (trois OS), état `unavailable` ;
  3. références `vault:` dans les sources de J8, J10, J11, J13 ; environnement du seul enfant ;
  4. page Secrets, CLI `vault` ;
  5. Secure Enclave non permanent (macOS, deux chemins ; vérification d'entrée : binaire sans profil, voie depuis Rust) ;
  6. CNG P-256 et Windows Hello (algorithme vérifié d'abord) ;
  7. migration des clés en fichiers, avis, délégations signées par la clé matérielle ;
  8. ACL du dossier d'installation sous Windows ; `curl` par stdin ; page Secrets et sa phrase de garantie ;
  9. bout en bout, relecture adverse, `features.md`.
- **J14j — Windows et WSL** (12 tâches) : contrat `wsl.v1` ; hooks sous Windows ; notifications toast et badge de la
  barre des tâches ; service par tâche planifiée ; hôte SSH Windows ; fenêtre administrateur séparée
  (`nyris-elevate.exe`) ; ConPTY livré ;
  détection WSL, sélecteur, état ; démon géré et pont `wsl.exe` ; projets `\\wsl.localhost`, `/mnt/c`, aides invitées
  et CLI ; agents sous WSL (détection, Codex, `prepare-codex`, recherche) ; bout en bout.
- **J14k — Autres agents** (12 tâches) : contrat `agents.extra.v1` ; six lots d'intégrations (hooks, transcriptions,
  reprise, modèles, racines de skills, ACP et dialectes, environ sept agents par lot ; sans compte disponible : fixture
  publique et « non vérifié en réel ») ; omp (extension), Pi RPC, ⌘⇧J
  des agents ACP ; sessions des autres agents (l. 391–393) ; usages et comptes `[undocumented]` ; statistiques, carte
  d'usage, flux, sources de quotas ; bout en bout.
- **J14l — Agents, chat et comptes avec le coffre** (10 tâches) : contrat ; variables par agent et par chat ; clés
  DeepSeek et MiniMax ; cartes de secret ; usage OAuth de Claude ; historique partagé, copie de conversation et bascule
  automatique ; mises à jour des CLI d'agents ; règles d'état locales et thème de Claude ; magasins étrangers ; bout en
  bout.
- **J14m — Éditeur et terminal** (8 tâches) : mode Vim (mouvements, opérateurs, visuel, registres, `:` limités) ;
  minimap ; Markdown riche
  (édition) ; Markdown riche (tableaux, `/`, `[[`) ; remplacer partout ; sélection multiple et `.editorconfig` ;
  correcteur dans l'éditeur ; bout en bout.
- **J14n — Git, forges et tickets** (10 tâches) : contrat `forges.extra.v1`, trait `Forge`, migration ; Bitbucket ;
  Azure DevOps ; Gitea et Forgejo ; plusieurs comptes `gh` et page Hébergeurs ; piles natives et graphe des pipelines ;
  feuille de route de Projects v2 ; OAuth de Linear, mot de passe et pièces jointes de Jira ; rebase interactif,
  indexation par ligne, export de l'attribution ; bout en bout.
- **J14o — Projets multi-dépôts et finitions** (9 tâches) : contrat `projects.multi.v1`, migration ; groupes et scan ;
  projet multi-dépôts et dossiers de tâches ; commits, PR et revues croisés ; `worktree.include` et sparse ; détecteurs
  de setup ; sources, visibilité, éditeur des statuts, emoji ; variables et secrets de projet ; bout en bout.
- **J14p — Machines, profils, administration, réseau** (12 tâches) : contrats `profiles.v1` et `policy.v1` ; profils
  nommés et profil servi ; état d'un profil (export, import, retour) ; politique gérée sur trois OS et verrous ;
  catalogues d'entreprise ; proxy manuel, du système et PAC (trois OS) ; identifiants du proxy et autorité ajoutée ;
  `mcp exec|env` ; `mcp connect` par tunnel ; `mcp serve` ; poursuivre un fil ailleurs ; bout en bout.
- **J14q — Navigateur, carnets, partages, computer use sous Wayland** (10 tâches) : contrats `browser.import.v1` et
  `shares.v1`, migration ; cookies (macOS, Linux) ; DPAPI et Windows ; historique, extensions, CLI `cookie` ;
  gestionnaire de mots de passe ; noyaux Jupyter ; partages par gist (skills, artefacts, page) ; page Artefacts et
  installation depuis un gist ; entrées sous Wayland (portail RemoteDesktop, `libei`) ; bout en bout.
- **J14r — Bots et connecteurs** (9 tâches) : contrat `connectors.extra.v1` ; `google-setup` et OAuth de Google ;
  Gmail, Agenda, Contacts ; Drive, Docs, Sheets et CLI ; déclencheurs Google ; Composio et `bot tools` ; Feishu / Lark ;
  entrée publique des webhooks, membres distants, partage d'un bot ; bout en bout.
- **J14s — Voix** (8 tâches) : contrat `voice.v1` ; runtime et catalogue signé de modèles ; micro, VAD, modes ;
  pastille de dictée ; transcription en ligne et clé ; lecture à voix haute ; réglages Voix et dictée par l'hôte pour
  les téléphones ; bout en bout.
- **J14t — Barre des menus, attention, énergie** (8 tâches) : contrat `power.v1` ; icône de barre des menus (trois OS)
  et état des notifications ; sons ; badge Linux et balayage à deux doigts ; éveil sous Linux et Windows, capot ; profils
  d'activité de fond ; avis de performance et gestionnaire de ressources ; animal et bout en bout.
- **J14u — Android** (`nyris-android`, 8 tâches) : étiquette du dépôt principal ; dictée, audio bidirectionnel, lecture ;
  widgets ; partage entrant et raccourcis ; Live Updates ; mises à jour à distance, outils de bot, réglages Voix ;
  nouvelle version, Play Store, fastlane ; bout en bout.
- **J14v — iOS** (`nyris-ios`, 10 tâches) : étiquette ; iPad (barre latérale, vue partagée) ; palette au clavier
  matériel ; dictée, `SpeechTranscriber`, audio, lecture ; widgets ; partage entrant et actions rapides ; Live
  Activities et APNs direct depuis le démon ; mises à jour à distance, outils de bot, réglages ; nouvelle version,
  fastlane, TestFlight (chemin A), source AltStore ; bout en bout.
- **J14x — Serveurs de langage** (9 tâches) : contrat `lsp.v1` ; client JSON-RPC, cycle de vie des serveurs (local et
  hôte distant) et garde de confiance de J7 §5.15 ; catalogue et détection, entrées de `settings.json` ; synchronisation du tampon ; diagnostics et panneau
  Problèmes ; survol et aide de signature ; complétion ; définition, références, renommer, formater, actions de code,
  symboles dans ⌘K ; CLI `lsp` et bout en bout.
- **J14y — Langues supplémentaires** (3 tâches, catalogues générés en lot) : glossaire, procédé et neuf catalogues
  générés, fichiers `review.md` ; rendu (polices de repli CJK, coupure sans espaces) et recherche (turc `İ`/`ı`,
  largeurs pleines) ; captures par langue, catalogues complets en CI, `features.md`.
- **J14z — Surface HTTP auto-hébergée** (18 tâches) — **après J14y** :
  1. contrats `web.v1` et `mcp.http.v1` ;
  2. socket du mode web (`httparse`, fichiers embarqués, CSP avec `wasm-unsafe-eval`) ;
  3. liste fermée de `Host`, contrôle d'`Origin`, `localhost` et `tailscale serve` seulement ;
  4. écart J11 décision 39 : brûlage de l'appairage par appareil et par fenêtre ;
  5. client du lien en WebAssembly (`snow`, `prost`) ;
  6. coquille du client web (Preact, thème, langues) ;
  7. appairage, clé WebCrypto non exportable, WebAuthn ;
  8. espaces et fils ;
  9. chat et terminal (`@xterm/xterm`) ;
  10. diff, revue, validations, « Besoin de vous » ;
  11. `nyris web serve` ; coque web mobile (application web, service worker à sommes) ;
  12. point MCP HTTP (outils de `mcp serve`) ;
  13. serveur d'autorisation OAuth 2.1, PKCE, jetons hachés, révocation ;
  14. CIMD par `net::fetch`, DCR en repli ;
  15. fenêtre « Connecter un agent » et consentement à code ;
  16. exposition de `/mcp` par le relais (jamais le client) ou `tailscale funnel` ;
  17. relecture adverse et accessibilité ;
  18. bout en bout, `features.md`.
- **J14w — Site, documentation, v1.0** (7 tâches) : `SECURITY.md`, `CONTRIBUTING.md`, modèles d'issue, empreintes ;
  site statique et GitHub Pages ; documentation française ; documentation anglaise ; pages générées (CLI, raccourcis),
  configuration gérée, sécurité, recettes de bots, thèmes ; relecture de `docs/features.md` et notes de la 1.0 ;
  publication `v1.0.0`.

J14 n'est fini qu'après les 26 plans ; la v1.0 sort avec J14w.

## 8. Placement ligne par ligne

Chaque case de la section J14 de `docs/features.md` et chaque report vers J14 des specs J1 à J13 (et de leurs plans) a
ici sa destination. Règle du propriétaire : **aucune fonction en moins en v1**. « Reste après v1 » n'admet que deux
raisons, nommées sur chaque ligne : (c) une case `[cloud]`, que `docs/features.md` et l'architecture §18 disent « à
remplacer par un équivalent local ou auto-hébergeable, ou à abandonner » ; (d) une étape qui exige l'accord d'un tiers
(revue d'une boutique, critères d'un dépôt officiel). Rien n'est retiré en silence.

### 8.1 Section J14 de `docs/features.md`

**Reporté de J1**
- l. 772 import des raccourcis et réglages d'Orca, migration depuis Conductor → **J14d**.
- l. 773 accent, densité, police d'UI, variantes d'icône, teinte de la barre de gauche → **J14c** (§5.10).
- l. 774 publier un thème, image de fond → **J14c** (§5.10).

**Reporté de J2**
- l. 778 thèmes VS Code d'OpenVSX → **J14c** (§5.10).
- l. 779 mode administrateur Windows → **J14j** (§5.17) ; lanceur élevé signé et livré par **J14a**.
- l. 780 ConPTY de repli livré → **J14a** (fichiers), **J14j** (réglage et chargement).
- l. 781 chemins collés selon le vrai shell → **J14c** (§5.9).

**Nouveau**
- l. 785 installateurs signés → **J14a**.
- l. 786 mises à jour automatiques → **J14b**.
- l. 787 passe UX puis accessibilité → **J14h** (et la grille de J14h à la fin de chaque plan de parité).
- l. 788 traductions français et anglais → **J14g**.
- l. 789 site, documentation, dépôt public MIT → **J14w**.

**Orca : réglages, UX, cycle de vie**
- l. 793 fenêtre Réglages avec recherche sur toutes les pages → **J14c** (§5.9) ; pages ajoutées par leurs plans.
- l. 794 langues de l'interface : français et anglais → **J14g** ; les neuf autres → **J14y** (§5.35).
- l. 795 accueil, astuces, nouveautés → **J14f** (§5.14 : liste « Pour commencer », astuces en ligne, page Nouveautés ;
  visites en surimpression non reprises, anti-objectif).
- l. 796 menu « Ouvrir dans » → **J14f**.
- l. 797 ouvrir des fichiers depuis l'OS → **J14f** ; associations déclarées par **J14a**.
- l. 798 pastille de mise à jour, « paquet remplacé sur le disque » → **J14b**.
- l. 799 proxy HTTP, PAC, proxy du système, identifiants, autorité ajoutée → **J14p** (PAC sous Linux par la commande
  `proxy` de libproxy).
- l. 800 miroir de Node et Node géré pour les hôtes distants → **remplacé** (§8.3).
- l. 801 runtime Bun → **sans objet** (§8.3).
- l. 802 programme de mise à jour (Off/Check/Install, délai, canaux RC et perf, ShipIt, pont Windows) → **J14b** ;
  « perf » devient Nightly ; pont Windows **sans objet** (§5.7, §8.3).
- l. 803 build locale validée (⌥-clic) → **J14b**.
- l. 804 version minimale de macOS → **J14b** (et pour les trois OS).
- l. 805 `nyris` dans le `PATH` → **J14f** (macOS, Linux), **J14a** (Windows), **J14j** (WSL).
- l. 806 désinstallation → **J14f**.
- l. 807 configuration gérée → **J14p**.
- l. 808 télémétrie avec accord → **sans objet** : aucune télémétrie (§5.13, §8.3) ; la page Confidentialité (J14e) le dit.
- l. 809 journaux et paquet de diagnostic → **J14e** ; envoi vers un service → **remplacé** (§8.3).
- l. 810 rapports de plantage, récupération du rendu → **J14e** ; repli GPU → **remplacé** par le mode sans échec (§5.13).
- l. 811 garde des gels et rapports des gels précédents → **J14e** (marqueur, durée, action en cours ; pas
  d'échantillonnage de pile, coupé sans perdre la ligne).
- l. 812 étoile GitHub → **J14f** (une ligne, pas d'invite ; §5.13).
- l. 813 « Envoyer un avis » → **J14e** (issue GitHub préremplie).
- l. 814 page des autorisations (développeur) → **J14e**.
- l. 815 stockage sûr des secrets → **J14i** ; « Electron safeStorage » **sans objet** (§8.3).
- l. 816 client Secret Service sous Linux → **J14i** (par `keyring`).
- l. 817 avis de chiffrement hérité, droits du dossier d'installation → **J14i** (§5.8).
- l. 818 instance unique par profil → **J14f** (profils nommés : J14p).
- l. 819 liens `nyris://`, redirection d'un lancement de la CLI → **J14f** ; schéma déclaré par **J14a**.
- l. 820 éveil sous Linux (capot) et macOS → **J14t** (macOS : J6c, assertion reprise).
- l. 821 casks Homebrew (`orca`, `orca@rc` → `nyris`, `nyris@rc`) → **J14a**, dans le tap du projet ; l'entrée du
  dépôt officiel `homebrew/cask` dépend de ses critères de notoriété (§8.4, raison d).

**T3Code : exploitation et admin**
- l. 825 politique gérée → **J14p**.
- l. 826 profils d'activité de fond → **J14t**.
- l. 827 traces locales, page Diagnostics, export OTLP → **J14e** (export OTLP par fichier).
- l. 828 budgets de charge utile → **J14e** (test de la CI).

**Annexes** (sans case) : notes d'architecture de T3Code, lues pour J14p et J14e ; notes de licence tenues (§3) ; liste
des modules d'infrastructure : rien à cocher.

### 8.2 Reports des jalons précédents

- **Architecture** : §12 « payer ou non le compte Apple et un certificat Windows avant la sortie publique » → **J14a**
  (**décision du propriétaire en attente**, §4 : J14a sert les chemins A et B) ; §17 essais en machines virtuelles → **J14h** ; §18 langues → **J14g** et §8.4.
- **J1** : thème choisi par nom (§5.2) → **J14c** ; icône d'app dans les paquets (§5.3) → **J14a** ; l. 772–774 (§8.1).
- **J2** : l. 778–781 (§8.1) ; section Terminal des réglages (J2b), éditeur des commandes rapides (J2c1), shell par
  défaut (J2c2) → **J14c**.
- **J3** : fenêtre de réglages → **J14c** ; réglages et raccourcis d'Orca, « Importer depuis Conductor » → **J14d** ;
  `secrets` d'`orca.yaml`, variables et secrets de projet, `worktree.include` → **J14o** ; détecteurs de setup (Superset,
  Codex, cmux, Cursor, Capy, Copilot, devcontainer), sources de worktrees et visibilité, éditeur des statuts,
  `:shortcode:` et emoji vers mots → **J14o**.
- **J4** : mises à jour dans la barre d'état → **J14b** ; « À propos » avec les versions → **J14f** ; l. 187 geste à deux
  doigts (J4d) → **J14t**.
- **J5** : l. 136 et l. 141 préréglages sparse → **J14o** ; l. 220 piles natives de GitHub → **J14n** ; l. 229 graphe
  des pipelines → **J14n** ; l. 230, 231, 232 Bitbucket, Azure DevOps, Gitea et Forgejo → **J14n** ; l. 241 forges
  branchables → **J14n** ; plusieurs comptes par hôte → **J14n** ; réglages des hébergeurs → **J14c** (page) et **J14n**
  (comptes) ; « démon non signé qui redemande le trousseau » → **J14a** (identité stable au chemin A ; au chemin B
  la redemande reste et la page Autorisations la dit).
- **J6** : l. 256 WSL → **J14j** ; l. 257 variables par agent → **J14l** ; l. 260 surcharge locale des règles → **J14l** ;
  l. 261 mises à jour des CLI d'agents → **J14l** ; l. 267 synchronisation du thème de Claude → **J14l** ; l. 270
  enveloppe de Codex sous WSL et Windows → **J14j** ; l. 271–302 hooks, transcriptions, reprise et modèles des 44 autres
  agents → **J14k**, extension d'omp → **J14k**, l. 284 DeepSeek et l. 294 MiniMax → **J14l** ; l. 304 éveil sous Linux
  et Windows → **J14t** ; l. 310 interrogation des autres fournisseurs → **J14k** ; l. 311 usage OAuth de Claude →
  **J14l** ; l. 313–318 usages `[undocumented]` → **J14k** ; l. 320 historique partagé entre comptes de Codex → **J14l** ;
  l. 321 comptes gérés d'autres fournisseurs → **J14k**, bascule automatique → **J14l** ; l. 322 comptes Antigravity →
  **J14k** ; l. 326 OpenCode, l. 327 Muse, l. 329 carte d'usage, l. 330 flux de statistiques → **J14k** ; l. 337
  « mise à jour disponible » → **J14b**, sons → **J14t** ; l. 340 badge du lanceur Linux → **J14t** ; l. 341 barre des
  menus → **J14t** ; l. 343–345 dictée → **J14s** ; l. 346 animal, l. 347 avis de performance, l. 348 gestionnaire de
  ressources → **J14t** ; l. 352, 353, 355 sources de quotas → **J14k** ; page de réglages des notifications (J6c) →
  **J14c** ; hooks sous Windows et notifications Windows →
  **J14j** ; reprise des sessions Conductor → **J14d** ; export de l'attribution → **J14n** ; sessions des autres agents
  (J6e, l. 391–393) → **J14k**.
- **J7** : l. 269 copie de conversation → **J14l** ; l. 271–302 ACP et dialectes des autres agents (dont
  `resource_link` de Gemini, serveur privé d'OpenCode, MCP et transcriptions d'omp) → **J14k** ; l. 298 et l. 367 Pi
  RPC → **J14k** ; l. 368 correcteur → **J14g** ; l. 382 variables par chat → **J14l** ; l. 394 magasins étrangers →
  **J14l** ; l. 409 lecture à voix haute → **J14s** ; l. 410 cartes de secret → **J14l** ; index de recherche des
  sessions (J7f, l. 392) → **J14h** (décision sur mesure) ; bascule ⌘⇧J des agents ACP → **J14k**.
- **J8** : « Installer `nyris` dans le PATH » → **J14f** ; l. 434 contribution `languagePacks` → **J14g** ; l. 436
  catalogues d'entreprise → **J14p** ; l. 483 `terminal-daemon restart` → **J14b** (`nyris daemon restart`) ; l. 492
  `profile state` → **J14p** ; l. 494 `speech` → **J14s** ; racines de skills (J8c) et de serveurs MCP (J8d) des 40 autres agents → **J14k** ;
  convertisseur des thèmes OpenVSX → **J14c**.
- **J9** : l. 506 mode Vim et minimap → **J14m** ; l. 508 Markdown riche → **J14m** ; l. 513 routage WSL de la
  recherche → **J14j** ; l. 520 paquets de langue et correcteur → **J14g** (éditeur : **J14m**) ; remplacer dans tous
  les fichiers, sélection multiple de l'explorateur, `charset` et `trim_trailing_whitespace` → **J14m** ; rebase
  interactif et indexation par ligne → **J14n** ; LSP → **J14x** (§5.34).
- **J10** : l. 132, l. 133, l. 240 projets multi-dépôts et dossiers de tâches, l. 220 revues de dossiers de tâches,
  `worktree.include` → **J14o** ; l. 228 feuille de route de Projects v2 → **J14n** ; l. 478 `prepare-codex` sous WSL →
  **J14j** ; l. 554 OAuth de Linear et rafraîchissement → **J14n** ; l. 555 mot de passe de Jira Server, envoi de pièces
  jointes → **J14n**.
- **J11** : clés en fichiers → coffre et clé matérielle (Secure Enclave non permanent, CNG ou Windows Hello) →
  **J14i** ; TPM sous Linux → **coupé**, repli logiciel (fichier 0600, comme J11 ; ce n'est pas une ligne de
  `docs/features.md`, écart §8.5) ; service sous
  Windows, hôte SSH Windows → **J14j** ; l. 458 `mcp connect|env|exec` → **J14p** ; l. 428 et l. 454 `skills share`,
  l. 455 `artifacts`, l. 697 artefacts de `share.onorca.dev` → **J14q** (gists secrets) ; l. 568, l. 579, l. 581, l. 582,
  l. 583, l. 584, l. 598 hôtes WSL → **J14j** ; l. 573 profil servi et l. 599 profils, export et retour → **J14p** ;
  l. 585 et l. 614 mise à jour d'une app de bureau distante, canaux Stable et Nightly → **J14b** ; l. 606 poursuivre un
  fil sur une autre machine → **J14p** ; l. 608 liens invités et l. 613 client web hébergé (`[cloud]`) → **Reste après
  v1** (§8.4, raison c), la partie locale de l. 613 (`nyris web serve`) → **J14z** ; l. 610 agents extérieurs par MCP
  → **J14p** (`nyris mcp serve`, stdio) et **J14z** (point HTTP avec OAuth, auto-hébergé) ; l. 655 coque web mobile et
  l. 656 client web appairé, porte HTTP pour un client web (décision 39) → **J14z** ; l. 609 schéma sous Linux et
  Windows → **J14a** (déclaration) et **J14f** (routage) ; l. 644 connexion des outils et partage d'un bot sur le téléphone → **J14u**, **J14v** ; l. 647 dictée, l. 648 audio
  bidirectionnel → **J14s** (bureau) puis **J14u**, **J14v** ; l. 649 et l. 694 passerelle APNs et FCM (`[cloud]`) →
  **remplacées** par ntfy, UnifiedPush et l'envoi APNs direct du démon (J14v) ; l. 650 mises à jour depuis le téléphone → **J14b** (app de bureau), **J14l**
  (CLI d'agents), **J14u**, **J14v** (écrans) ; l. 651 réglages Voix → **J14u**, **J14v** ; l. 653 nouvelle version et
  déménagement de fiche → **J14u**, **J14v** ; l. 654 et l. 679 iPad, palette au clavier → **J14v** ; l. 657 présence du
  Play Store → **J14u** ; l. 658 outils de boutique → **J14u**, **J14v** ; l. 662 Live Updates → **J14u**, Live
  Activities → **J14v** (mise à jour locale) et §8.4 (par push) ; l. 663 widgets, l. 664 lecture à voix haute, l. 665
  feuille de partage, l. 666 raccourcis → **J14u**, **J14v** ; l. 681 transcription sur l'appareil → **J14v** (et
  J14u pour Android) ; publication en boutique → **J14u** (Play Store), App Store → §8.4.

> **Erratum (pré-vol J14, E8)** : Live Activities, mise à jour locale **et** par push (APNs envoyé par le démon de
> l'utilisateur), sont toutes deux dans J14v ; rien des Live Activities ne reste au §8.4 (voir §8.4, l. « MCP OAuth
> (J14z), Live Activities par push (J14v) … sont dans la v1 »).

- **J12** : l. 491 commandes `cookie` → **J14q** ; l. 516 noyaux Jupyter → **J14q** ; l. 527 navigateur par défaut sous
  Windows → **J14a** (inscription) ; l. 709 import de cookies, l. 710 historique et extensions, l. 711 gestionnaire de
  mots de passe, l. 712 DPAPI → **J14q** ; l. 718 partage d'une page → **J14q** ; l. 720 et l. 727 entrées du computer
  use sous Wayland → **J14q** ; l. 729 barre des menus, état des notifications, geste d'historique → **J14t**, ShipIt →
  **J14b** ; l. 730 lanceur de la CLI, registre → **J14a**, notifications Windows → **J14j**, DPAPI → **J14q** ; l. 731
  badge du lanceur Linux → **J14t**, vérification du presse-papiers Linux → **J14h** ; l. 732 verrou de journal →
  **J14b** ; `openh264` (brevets, Windows compris) → **J14a** ; identité TCC stable de l'aide macOS (Developer ID) →
  **J14a** ; « le reste » des aides natives d'Orca (décision 23) : couvert par les lignes l. 729–732 ci-dessus.
- **J13** (message du coordinateur, chaque point placé) : l. 746 Composio et `bot tools` (l. 465), l. 467 `bot
  composio` et `bot google-setup` → **J14r** ; l. 751 Feishu / Lark → **J14r** ; l. 755 Google et sa CLI (l. 469–472),
  l. 233 rafraîchissement OAuth (Google) → **J14r** (Linear : **J14n**) ; l. 760 artefacts publics et partage d'un bot →
  **J14q** (gists) et **J14r** (bot) ; l. 759 entrée publique des webhooks par `nyris-relay` → **J14r** ; l. 740
  membres distants d'un groupe → **J14r** ; l. 644 (côté téléphone) → **J14u**, **J14v** ; modèles de bots « avec la
  documentation de J14 » → **J14w**.

### 8.3 Remplacé ou sans objet

- **l. 800** miroir de Node et Node géré : **remplacé** — J7 a écarté le Node géré ; les hôtes distants reçoivent un
  démon natif (J11 « Envoyer depuis cette machine ») ; aucun Node à installer.
- **l. 801** runtime Bun : **sans objet** — Nyris est natif.
- **l. 802** pont Windows d'Orca : **sans objet** — il fait migrer des installations d'Orca entre éditeurs signataires ;
  Nyris n'a pas d'installation antérieure.
- **l. 808** télémétrie : **sans objet** — aucune (anti-objectif, §5.13) ; la page Confidentialité tient la place.
- **l. 809** envoi du paquet de diagnostic : **remplacé** — paquet local, joint par l'humain où il veut.
- **l. 810** repli GPU : **remplacé** par le mode sans échec (pas de rendu logiciel dans GPUI).
- **l. 815** « Electron safeStorage » : **sans objet** — pas d'Electron ; le trousseau du système le remplace.
- **l. 649, l. 694** passerelle APNs et FCM (`[cloud]`) : **remplacée** par ntfy et UnifiedPush (J11c) et par
  l'envoi APNs direct du démon quand une clé de l'équipe qui a signé l'app existe (J14v, §5.28).

### 8.4 Reste après v1

Chaque ligne garde sa case ouverte dans `docs/features.md`, annotée « Reste après v1 (J14 §8.4) » avec sa raison.
- **Client web hébergé par un tiers** (l. 613, partie `[cloud]` : un client servi depuis un site public qui se connecte
  à n'importe quel serveur) — raison (c) ; le client web servi par le démon de l'utilisateur est fait (J14z).
- **Liens invités** dans un navigateur, sans compte (l. 608, `[cloud]`) — raison (c) : ouvrir un fil à une personne non
  appairée est une surface publique que la case `[cloud]` permet d'abandonner ; les partages par gist (J14q) donnent
  un instantané.
- **Fiche App Store** (J11 « publication en boutique », iOS) — raison (d) : revue d'Apple ; SideStore (et TestFlight
  au chemin A) couvrent la distribution.
- **Publication en production sur le Play Store** (l. 653, l. 657, l. 658, partie) — raison (d) : revue de Google ; le
  compte développeur Google Play (payant une fois) est aussi une décision du propriétaire ; l'APK des publications
  GitHub, le contrôle de présence du Play Store et l'outillage fastlane sont faits (J11d, J14u).
- **Entrée dans le dépôt officiel `homebrew/cask`** (l. 821, partie) — raison (d), deux fois : ses critères de
  notoriété ; et, depuis Homebrew 5, les casks qui échouent à Gatekeeper sont désactivés après le 1er septembre 2026,
  ce qui ferme l'entrée au chemin B quelle que soit la notoriété. Le tap du projet porte `nyris` et `nyris@rc` (au
  chemin B, l'app installée par le tap reste en quarantaine : étapes du §5.2).

### 8.5 Écarts aux specs précédentes

- **Architecture §3** (« pas de compte Apple Developer ») et **§12** : **décision du propriétaire en attente** ; J14a
  sert le chemin A (comptes payés) et le chemin B (aucun compte), §4.
- **Architecture §18** (« les 11 langues d'Orca ne bloquent pas la sortie ») : remplacé par la règle « aucune fonction
  en moins en v1 » ; les neuf langues sont dans J14y.
- **J9 décision 5** (« LSP en J14 ») : tenue, J14x.
- **J11 décision 23** (« liens invités, client web, partages, MCP OAuth en J14 ») : partages par gists secrets (J14q) ;
  client web appairé, coque web mobile et MCP OAuth auto-hébergés (J14z) ; liens invités en « Reste » (`[cloud]`).
- **J11 décision 39** (« aucune surface lisible par un navigateur », « aucune écoute sur la boucle locale ») : la socket
  du mode web de J14z écoute sur la boucle locale (et reçoit `tailscale serve`), désactivée par défaut, limitée à sa
  propre origine et à une liste fermée de `Host` ; le brûlage de l'appairage se compte par appareil et par fenêtre,
  plus par adresse. La règle reste pour toute autre écoute, sauf l'exception suivante. **Décision (contrôleur)** : l'OAuth
  de Linear (J14n) ouvre une écoute à usage unique sur la boucle locale (RFC 8252) : `127.0.0.1` seulement, port
  aléatoire ; un seul rappel, qui doit correspondre au `state` et au vérificateur PKCE ; fermeture après ce rappel ou
  au bout de 5 minutes ; ouverte seulement par un geste humain dans l'app ; la clé d'API reste le repli.
- **J11 §5.2, décisions 7 et 9** : clé de machine — Secure Enclave non permanent dans les deux chemins (pas par
  `keychain-access-groups`) ; TPM sous Linux coupé (repli 0600) ; la garantie est « non copiable hors de la machine »,
  pas « inutilisable par un programme local ».
- **J11i** (`SHA256SUMS` signé fait foi) : le manifeste signé fait foi, `SHA256SUMS` reste pour les humains.
- **J11** « clé perdue → nouvelle clé dans une version du client » : complété par la clé de secours hors ligne et le
  manifeste de rotation (§5.2) ; J11i vérifie `SHA256SUMS` sous l'usage `sums` (amendement porté par J14a).
- **J11 APNs** (« → J14 ») : envoi APNs direct par le démon, sans passerelle, quand une clé de l'équipe signataire
  existe (J14v) ; sinon ntfy.
- **J13 §5.8** (entrée publique des webhooks) : faite (J14r) avec la mention que le relais voit les corps.
- **Architecture §18** (« partage d'artefacts : abandonné ») : J11, J12 et J13 l'avaient gardé pour J14 ; fait par
  gists secrets, sans service.
- **J12 décision 34** (Wayland) : saisie faite par le portail (J14q).

## 9. Décisions

1. **Décision du propriétaire en attente** : comptes payants (Apple, signature Windows) et certificat auto-signé du
   chemin B sous macOS (§4 : les autorisations survivent aux mises à jour, mais qui vole le certificat en hérite). J14 décide seulement que
   **J14a sert les deux chemins** — A : Developer ID, notarisation, Authenticode sur clé matérielle ; B : signature ad
   hoc, premier lancement écrit, mises à jour vérifiées par la clé du projet — **et que Linux est signé par une clé
   OpenPGP du projet dans les deux** (§4, §5.2) — pourquoi : le choix d'argent n'est pas celui de J14. *Coût* : deux
   chemins à tenir dans la CI ; au chemin B : Smart App Control bloque l'installateur sans contournement, autorisations
   macOS redemandées à chaque mise à jour (dont l'Accès complet au disque : le bot iMessage s'arrête après chaque
   mise à jour) sauf certificat auto-signé, cask en quarantaine, ni TestFlight ni APNs, et la règle de notarisation
   n'est pas tenue ; au chemin A, SmartScreen avertit tant que la réputation n'est pas acquise.
2. Décision : **les clés de publication P-256 de J11 aux rôles séparés (Stable, Nightly, fraîcheur, secours ; décision
   30), un manifeste signé (`nyris-release.json`), l'anti-retour, l'expiration, la fraîcheur et la vérification de la
   signature du système** (§5.2, §5.4) — pourquoi : J11 l'a déjà pour les démons gérés ; deux signatures indépendantes
   (projet et OS). *Coût* : trois secrets dans la CI ; une rotation demande la clé de secours.
3. Décision : **programme de mise à jour dans le démon, téléchargements par `net::fetch`, versions dans des dossiers et
   bascule atomique ; le démon change par reprise du pty-host, le pty-host seulement sans terminal vivant ou sur
   geste** (§5.5) — pourquoi : aucun crate HTTP, aucun service ; un shell ne meurt jamais à cause d'une mise à jour.
   *Coût* : un pty-host ancien peut tourner longtemps ; trois chemins de pose (macOS, Windows, AppImage).
4. Décision : **retour arrière automatique par la santé (3 démarrages du démon, 2 lancements de l'app) et copie de la
   base avant migration** (§5.6) — pourquoi : règle « avec retour arrière » ; une migration ratée ne perd rien. *Coût* :
   une copie de la base par mise à jour qui migre ; un retour efface ce qui a changé depuis.
5. Décision : **mode par défaut « prévenir », délai réglable, canaux Stable, RC, Nightly** (§5.5, §5.7) — pourquoi :
   valeurs d'Orca ; RC et Nightly éprouvent la vraie chaîne avant la 1.0. *Coût* : une mise à jour attend un clic.
6. Décision : **aucune télémétrie, même sur accord ; rapports de plantage locaux, nettoyés par `scrub`, envoyés par
   l'humain dans une issue GitHub** (§5.13) — pourquoi : architecture §18, règle de sécurité tenue au plus strict.
   *Coût* : aucun chiffre d'usage ; les plantages ne remontent que si l'utilisateur le veut.
7. Décision : **mode sans échec au lieu du repli GPU** (§5.13) — pourquoi : GPUI n'a pas de rendu logiciel. *Coût* :
   un pilote GPU défaillant n'a pas de contournement dans Nyris.
8. Décision : **coffre dans le démon par `keyring` ; écrit par l'app seule ; aucune requête ne rend une valeur ;
   secrets à `curl` par stdin ; un coffre par machine ; aucun repli en clair ; clé de machine non copiable (Secure
   Enclave non permanent, CNG)** (§5.8) — pourquoi : architecture §7 ; ferme les trous de J11 §5.11. *Coût* : sans Secret Service
   (serveur Linux), pas de coffre : variables du shell comme avant.
9. Décision : **la chaîne de sortie d'abord (J14a à J14h), puis le coffre, la parité, la fermeture ; la v1.0 attend tous
   les plans** (§7) — pourquoi : architecture §2 (pas de v1 réduite) et la sortie jamais bloquée par un extra. *Coût* :
   la 1.0 arrive après 26 plans (252 tâches) ; les RC servent d'ici là.
10. Décision : **partages par gist secret ; client web appairé, coque web mobile et MCP avec OAuth servis par le démon
    de l'utilisateur, désactivés par défaut, jamais en clair sur un réseau local** (§4, §5.24, §5.36) — pourquoi :
    aucune fonction en moins, aucun service du projet. *Coût* : un client web entier à tenir (TypeScript,
    WebAssembly) ; une surface publique quand l'humain l'expose ; un gist secret est lisible par qui a le lien.
11. Décision : **installateur NSIS par utilisateur, pas de MSI en v1** (§5.3) — pourquoi : pas d'UAC pour se mettre à
    jour ; licence zlib ; chemin d'Orca. *Coût* : un déploiement d'entreprise par GPO préférerait un MSI.
12. Décision : **`openh264` téléchargé depuis Cisco après accord, jamais compilé dans les paquets** (§5.3) — pourquoi :
    la licence de brevets couvre le binaire de Cisco. *Coût* : un téléchargement de plus à la première diffusion sous
    Linux.
13. Décision : **migration d'Orca en un assistant, par copie instantanée, idempotente, sans rien écrire chez Orca ;
    Conductor par ses worktrees, jamais par sa base** (§5.11) — pourquoi : règles de J3. *Coût* : les réglages d'Orca
    sans équivalent restent listés, pas repris.
14. Décision : **onze langues en v1 par `rust-i18n` (français et anglais dans la chaîne de sortie, les neuf autres en
    J14y, relues quand une personne de la langue contribue) ; correcteurs du système** (§5.12, §5.35) — pourquoi :
    aucune fonction en moins ; aucune liste SCOWL livrée. *Coût* : des traductions non relues au départ, marquées
    comme telles.
15. Décision : **liens `nyris://` qui ne font que naviguer ou préremplir** (§5.14) — pourquoi : un lien est du texte non
    fiable. *Coût* : un clic de plus après chaque lien.
16. Décision : **liste « Pour commencer » et ligne de l'étoile, ni visite en surimpression ni invite** (§5.13, §5.14) —
    pourquoi : anti-objectifs. *Coût* : moins de guidage.
17. Décision : **désinstallation par plan, entrées marquées « Nyris » seulement, données gardées par défaut** (§5.14) —
    pourquoi : cohabitation avec Orca, aucune perte. *Coût* : `NYRIS_HOME` reste si l'humain ne coche pas.
18. Décision : **WSL comme un hôte SSH, par un pont `wsl.exe`** (§5.17) — pourquoi : tout le chemin de J11 resservi.
    *Coût* : un démon par distribution.
19. Décision : **pty-host élevé séparé pour le mode administrateur, aucun agent dedans** (§5.17) — pourquoi : un agent
    ne reçoit jamais de droits d'administrateur. *Coût* : un second pty-host par session élevée.
20. Décision : **source de quotas sur la boucle locale seulement si l'humain l'a déclarée** (§5.18) — pourquoi :
    CLIProxyAPI vit sur `127.0.0.1` ; la garde de J12 reste entière ailleurs. *Coût* : une exception nommée.
21. Décision : **client OAuth de Google fourni par l'utilisateur ; Linear par un client public PKCE s'il est accepté**
    (§5.21, §5.25) — pourquoi : aucun service, aucune vérification de Google pour le projet. *Coût* : dix minutes de
    console Google pour l'utilisateur.
22. Décision : **entrée publique des webhooks par `nyris-relay`, désactivée par défaut, le relais voit les corps** (§5.25)
    — pourquoi : TLS s'arrête au relais que l'on héberge soi-même. *Coût* : un relais compromis lit ces corps.
23. Décision : **politique gérée lue sur les trois OS, prioritaire sur les réglages** (§5.23) — pourquoi : l. 807 et
    l. 825. *Coût* : un réglage verrouillé de plus à afficher partout.
24. Décision : **PAC évalué hors de Nyris : par le système sous macOS et Windows, par la commande `proxy` de libproxy
    lancée comme processus sous Linux** (§5.23) — pourquoi : aucun JavaScript ni bibliothèque LGPL dans Nyris. *Coût* :
    sous Linux, un paquet `libproxy-tools` à installer pour le PAC.
25. Décision : **SideStore dans les deux chemins, TestFlight au chemin A, fiche App Store après la v1** (§5.28) —
    pourquoi : la fiche dépend de la revue d'Apple. *Coût* : pas d'installation en un clic depuis l'App Store.
26. Décision : **pas d'index de recherche des sessions tant que le banc reste sous 3 s** (§5.15) — pourquoi : règle de
    J7 sur mesure. *Coût* : un banc à rejouer.
27. Décision : **« Reste après v1 » réduit aux cases `[cloud]` (client web hébergé par un tiers, liens invités) et
    aux accords de tiers (fiches App Store et Play Store publiques, dépôt officiel `homebrew/cask`)** (§8.4) —
    pourquoi : règle du propriétaire, aucune fonction en moins ; LSP (J14x), neuf langues (J14y), client web appairé et
    MCP OAuth (J14z), Live Activities par push (J14v), PAC sous Linux sont dans la v1 ; pile des gels, envoi OTLP et
    TPM sous Linux sont coupés sans perdre de ligne de `docs/features.md`. *Coût* : trois plans de plus (30 tâches)
    avant l'étiquette.
28. Décision : **APNs envoyé directement par le démon avec la clé de l'équipe qui a signé l'app installée ; sous
    Windows, par une machine macOS ou Linux appairée** (§5.28) — pourquoi : pas de passerelle (`[cloud]`) ; le `curl.exe`
    de Windows n'a pas HTTP/2. *Coût* : sans compte payant, ou sous Windows sans machine appairée, pas de push APNs :
    ntfy et mises à jour au réveil de l'app.
29. Décision : **serveurs de langage installés par l'utilisateur, jamais par Nyris, lancés par le démon** (§5.34) —
    pourquoi : aucun téléchargement de binaire tiers non vérifié ; le démon possède les enfants. *Coût* : un serveur à
    installer soi-même par langage.

Réponses de la vérification du constructeur (`.superpowers/sdd/j14-spec-builder-check.md`), adoptées :

30. Décision : **clés séparées : Stable (Stable et RC, environnement protégé seulement), Nightly (n'est acceptée que
    pour `channel == nightly`), fraîcheur, secours ; identités de signature du système dans l'environnement protégé
    seulement ; Nightly signées ad hoc ; actions épinglées par SHA** (§5.2, question 1) — pourquoi : sinon la validation
    manuelle de Stable est décorative. *Coût* : deux secrets de plus.
31. Décision : **rotation par `keys.json` à URL fixe, `seq` croissant gardé, révocations compilées ; urgence par
    `min_safe_version` et `security: true`** (§5.2, question 2) — pourquoi : ce qu'Orca a ; sans `seq`, rejouable ; sans
    liste compilée, une suppression de fichier ressuscite une clé volée. *Coût* : un fichier de plus lu à chaque
    vérification.
32. Décision : **règle de retenue du protocole entre démon et pty-host ; compatibilité en versions de protocole
    (`min_pty_protocol`)** (§5.5, question 3) — pourquoi : un retour ne doit jamais tuer les terminaux. *Coût* : un
    retour peut demander « Redémarrer les terminaux d'abord ».
33. Décision : **fenêtre de santé de 15 min ; lancements de l'app comptés par le démon ; copie avant migration dans
    l'exécuteur de migrations ; retour exécuté par le démon précédent ou le lanceur stable, jamais par le `nyris` de la
    version cassée** (§5.6, question 4) — pourquoi : couvre `apt`, `dnf`, `brew` et une app qui meurt à `exec` ; borne ce
    qu'un agent peut provoquer. *Coût* : un défaut apparu après 15 min se règle à la main.
34. Décision : **la promesse du coffre est « aucune requête ne rend une valeur » ; secrets à `curl` par stdin ; un
    coffre par machine ; `VaultSet` refusé sans session graphique** (§5.8, question 5) — pourquoi : Windows et GNOME
    Keyring n'ont pas d'ACL par application ; promettre plus serait faux. *Coût* : la page Secrets avoue la limite.
35. Décision : **Secure Enclave par clé non permanente dans les deux chemins ; jamais `keychain-access-groups` sur le
    démon nu ; Windows Hello seulement en P-256 ; TPM sous Linux coupé, repli 0600** (§5.8, question 6) — pourquoi :
    AMFI tuerait le démon copié ; `tss-esapi` lierait une bibliothèque absente des Linux nus ; aucune ligne de
    `docs/features.md` n'exige le TPM sous Linux. *Coût* : sous Linux, la clé de machine reste un fichier.
36. Décision : **serveurs de langage seulement pour un dépôt approuvé (J7 §5.15), commandes du `settings.json`
    utilisateur seulement, hors de la racine du dépôt** (§5.34, question 7) — pourquoi : cloner ne doit pas suffire à
    exécuter. *Coût* : un clic d'approbation par dépôt.
37. Décision : **client web servi seulement sur `localhost` et `tailscale serve` ; liste fermée de `Host` ; CSP avec
    `wasm-unsafe-eval` ; le relais ne sert jamais de JavaScript ; écart à J11 décision 39 nommé ; CIMD puis DCR ;
    consentement seulement dans une fenêtre ouverte par l'humain** (§5.36, question 8) — pourquoi : faits de navigateur
    et texte normatif MCP. *Coût* : sans Tailscale, l'interface web ne sert que la machine elle-même.
38. Décision : **mode administrateur Windows par une fenêtre élevée séparée, lancée et jamais pilotée par le démon ;
    lanceur `nyris.exe` au lieu de `.cmd` ; `NYRIS_CLI` vers le lanceur stable ; vérification Authenticode à 30 s ;
    pages de premier lancement qui disent Smart App Control et la réputation SmartScreen** (§5.3, §5.17, question 9) —
    pourquoi : un tube ouvert au démon en intégrité moyenne serait un contournement d'UAC. *Coût* : le terminal
    administrateur n'est pas dans les onglets de Nyris ni sur le téléphone.
39. Décision : **certificat auto-signé du chemin B sous macOS : décision du propriétaire en attente, J14a prêt pour les
    trois signatures** (§4, question 10) — pourquoi : le compromis (autorisations gardées contre certificat à garder)
    lui revient. *Coût* : sans réponse, l'ad hoc s'applique.
40. Décision : **préparation dans `<NYRIS_HOME>/update/<version>/` (0700), revérification juste avant la pose,
    agrafage avant le `.zip`, installateur Windows revérifié avant lancement** (§5.5, question 11) — pourquoi : le
    contrôle couvre ce qui est posé. *Coût* : une seconde lecture de l'archive.
41. Décision : **fichier de fraîcheur hebdomadaire (14 jours) signé par la clé de fraîcheur ; plus haut `published_at`
    gardé par canal ; pas de `--to` ; le manifeste fait foi pour J11i** (§5.4, question 12) — pourquoi : bornes de type
    TUF, sans TUF. *Coût* : une publication automatique par semaine.
42. Décision : **dépôts Linux avec Stable et RC seulement, deux dernières versions, `Signed-By`, `gpgcheck`,
    `repo_gpgcheck`, RSA-4096 ; §8.4 dit les deux raisons de `homebrew/cask`** (§5.3, §8.4, question 13) — pourquoi :
    règles publiées de Homebrew 5 et de Pages. *Coût* : pas de Nightly par `apt` ni `dnf`.
43. Décision : **APNs direct désactivé sous Windows (ou envoyé par une machine appairée) ; `curl -V` contrôlé au
    démarrage** (§5.28, question 14) — pourquoi : le `curl.exe` de Windows n'a pas HTTP/2. *Coût* : un relais par une
    autre machine.
44. Décision : **J14a scinde « B réel » et « A à blanc » ; J14k marque « non vérifié en réel » les agents sans compte ;
    coupes sans perdre de ligne : pile des gels, envoi OTLP, TPM sous Linux, une tâche Vim, J14y à 3 tâches ; J14z
    porté à 18 tâches** (§7, question 15) — pourquoi : 252 tâches tenables, J14z était le plan le plus sous-dimensionné.
    *Coût* : des agents livrés sur fixture seule.
45. Décision : **réponses de moindre gravité toutes reprises** (question 16) : `scrub` étendu (§5.13), migration d'Orca
    durcie (§5.11), raccourcis (`⌥↩` en second pour `⌘.`, pas `Ctrl+.` sous Linux, pas `Ctrl+Alt` sous Windows, réserve
    Vim, §5.20, §5.34), relance par chemin absolu (§5.5), 2 560 octets sous Windows et magasin `sample` de
    `keyring_core` pour les tests (§5.8, §6) — pourquoi : chacune est un fait ou une ligne de code. *Coût* : aucun
    notable.
