# J14 — Réglages, mises à jour et sortie : conception (piste cloud)

Date : 2026-12-28. Spec parente : `2026-12-17-nyris-architecture-design.md` (§2 « pas de v1 réduite », §5 copie stable
du démon et cohabitation avec Orca, §7 « aucun secret en clair », §12 distribution et signature « décision reportée à
J14 », §17 essais en machines virtuelles, §18 tri du backlog). J14 est le dernier jalon : **la v1.0 sort à sa fin**.

**Ce document remplace, pour la suite du travail, `2026-12-24-j14-reglages-maj-sortie-design.md` et les plans
`2026-12-24-j14*.md`.** Ces fichiers restent dans le dépôt comme source : leurs décisions de fond (signature, manifeste,
santé et retour arrière, coffre, nettoyage des rapports, désinstallation) sont reprises ici quand elles tiennent encore,
et chaque reprise le dit. Ce qui change :
- les **numéros** suivent la table du coordinateur (§3.1), plus « la suite de J13 » ;
- J14 **part après la fusion de J13** (réconciliation du 2026-12-28, §15) : la chaîne est J10 → J11 → J12 → J13 → J14.
  Ce dont J14 a besoin et que J10 à J13 posent déjà (sortie réseau gardée `net/` de J10e et J12i, coffre `vault/` de
  J10e et `SecretOp` de J13a, vérification du manifeste de J11f, WSL de J11g, lien `nyris://prompt` de J11e), J14
  l'étend sous les noms de ces jalons au lieu de le recréer (§4.7) ;
- le périmètre est **la section J14 de `docs/features.md`, tous les reports « → J14 » de ce fichier, et ceux des specs
  J1 à J9** ; les reports que J10 à J13 écriront vers J14 entrent par le sous-plan « dette et reports » (J14k, §5.17),
  avec une réserve de numéros.

Specs relues pour leurs reports vers J14 (sections citées au §11) : J1 §5.2, §5.3, §8 ; J2 §4, §8 ; J3 §5.6, §8 ; J4 §8 ;
J5 §4, §8 ; J6 §2, §5, §8 ; J7 §2, §5, §8 ; J8 §5.2, §5.12, §8 ; J9 §2, §4, §8, décisions 5 et 26. Plans relus pour la
forme et les numéros : J6a à J9d (tables « Numéros de tout J… »), en particulier `2026-12-24-j9a-socle-fichiers.md`
(colonne « Libre après J9 ») et `2026-12-24-j8a-socle-cli.md`.

**Code lu (`main`, `788e0d1`, J0 à J5 fusionnés ; J6 en cours, seule `j6a` poussée)** :
- `crates/nyris-app/src/settings.rs` (`Settings { theme, rest }`, `TerminalSettings`, `load`/`save` : « un fichier
  illisible n'est jamais écrasé et les clés inconnues survivent ») ; `settings_window/{mod.rs,appearance.rs,
  keybindings.rs}` (fenêtre ⌘, à deux sections, `Section::{Appearance, Keybindings}`, 1000 × 660) ; `keymap/` (fichier
  `keybindings.json`, surveillance, conflits) ; `menus.rs` (`AppSettings`, `show_toast`) ; `palette/fuzzy.rs` ;
  `status_bar.rs` ; `terminal/{clipboard.rs,import/}` (chemins collés, imports de thèmes de J2c2) ;
- `crates/nyris-ui/src/{zoom.rs,appearance.rs,tokens.rs,contrast.rs,fonts.rs}` (`zoom::scaled`, zoom 70–200 %, test de
  contraste) ;
- `crates/nyris-runtime/src/paths.rs` (`Paths { data_dir, runtime_dir, logs_dir, db_path }`, `NYRIS_HOME`,
  `settings_path`, `keybindings_path`, `themes_dir`, `terminal_themes_dir`) ;
- `crates/nyris-daemon/src/{db.rs,server.rs,logging.rs,main.rs}` (`MIGRATIONS`, `meta`, `daemon_settings` (`0009_git.sql`),
  `CAPABILITIES`, `ClientCaps::from_hello`, journal quotidien `daemon.log.AAAA-MM-JJ`) ;
  `projects/orca_import.rs` (import d'Orca de J3 : copie instantanée de `profile-state.db`) ; `forge/` (J5d, `gh` et
  `glab`) ;
- `crates/nyris-pty-host/src/{windows_conpty.rs,server.rs}` (ConPTY du système, *handover*) ;
- `proto/nyris/v1/{daemon,project,worktree,terminal,git,forge,upkeep,pty_host}.proto` ;
- `.github/workflows/ci.yml` (build et tests sur `macos-latest`, `ubuntu-24.04`, `windows-latest`, artefacts non
  signés `nyris-<OS>`, `permissions: contents: read`) : **aucun flux de publication n'existe**.

**Orca lu** (MIT, « Copyright (c) 2026 Lovecast Inc. », clone hors du dépôt au commit `aa011193`) : `src/main/updater/`
(`lifecycle/updater-scheduling.ts`, `automatic-install-blocking-work.ts`, `updater-install-admission.ts`,
`mac-install/`, `windows-bridge-onehop/`), `src/shared/updater/{automatic-update-mode,update-delay,release-channel,
updater-windows-signature-check}.ts` (modes `off|notify|auto`, `notify` par défaut ; délais 0, 1, 3, 7, 14, 30 jours,
90 au plus), `src/renderer/src/components/settings/` (pages et recherche), `src/main/{i18n,telemetry,crash-reporting,
hang-watchdog,cli,uninstall,startup,power,network,local-builds,macos-update-requirement,star-nag,macos-keychain,
linux-secret-service,external-editors}`, `Casks/`. **Aucun code GPL lu** : ni les crates `terminal`, `terminal_view`,
`settings`, `workspace`, `editor`, `language`, `project`, `git`, `git_ui`, `pane` de Zed, ni Kitty, ni Ghostty. T3Code
n'est pas cloné : ses lignes (l. 825–828) sont conçues d'après `docs/features.md`. Aucune donnée d'Orca, d'agent ni de
navigateur lue sur une machine ; les formats viennent du code d'Orca et les tests utilisent des fichiers d'exemple.

**Mode de décision.** Le propriétaire est absent et a délégué. Ses habitudes : Orca tous les jours, beaucoup d'agents
Claude et Codex en parallèle, un worktree par tâche, Mac AZERTY, pilotage depuis le téléphone, dépôt public sous MIT, pas
de compte Apple Developer à ce jour, « on ne sort pas l'app en v1 avec des features en moins ». Chaque décision est écrite
`Ruling: <décision> — <pourquoi> — <coût si faux>` et relevée au §12. Ce qui exige vraiment le propriétaire (comptes
payants, clés, environnements GitHub, feu vert de la rc.1) est au §13 avec une recommandation, **sans bloquer** aucun
plan. Le dépôt est public : aucun identifiant d'équipe, nom de certificat, adresse ni compte n'apparaît ici.

## 1. Intention

- **Installer Nyris comme une vraie app**, sur les trois OS, avec des paquets dont l'origine se vérifie.
- **Se mettre à jour sans peur** : chaque mise à jour est vérifiée avant d'être posée, la version précédente est gardée,
  et Nyris y revient seul si la nouvelle ne démarre pas. Les terminaux et les agents continuent pendant la mise à jour
  (architecture §2 : « des terminaux qui meurent à une mise à jour » est un échec).
- **Tout régler au même endroit** : une fenêtre Réglages avec recherche sur toutes les pages, et l'apparence que le
  propriétaire avait dans Orca.
- **Quitter Orca en un geste** : réglages, raccourcis, commandes rapides, thèmes, en plus des projets de J3 ; un aperçu,
  puis l'import ; Orca reste intact.
- **Ne rien envoyer** : aucune télémétrie ; des rapports de plantage locaux, nettoyés, que l'humain envoie lui-même.
- **Un coffre pour les secrets** : le trousseau du système, tenu par le démon, débloque ce que J3 à J9 avaient laissé
  faute de stockage sûr (variables de projet, clés d'agents, jetons de forges).
- **Finir la parité** : ce que J1 à J9 ont envoyé ici, puis ce que J10 à J13 y enverront, dans des plans indépendants
  de la chaîne de sortie.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs.** À la fin de J14 :
1. **Socle** : réglages écrits par le démon seul, registre des réglages, politique gérée, sortie réseau gardée,
   nettoyage des textes qui quittent la machine, migration `0019` (J14a).
2. **Chaîne de sortie** : paquets `.dmg`, `.exe` (NSIS), AppImage, `.deb`, `.rpm`, signés selon le chemin choisi par le
   propriétaire (§4.1), manifeste de publication signé, dépôts `apt` et `dnf` signés, tap Homebrew, schéma `nyris://`
   et associations de fichiers, flux de publication GitHub (J14b ; l. 785, 789 partie, 821).
3. **Mises à jour** : vérification, téléchargement, vérification, pose atomique, retour arrière automatique et à la main,
   canaux Stable, RC, Nightly, délai, avis de version minimale de l'OS, build locale validée, pastille et barre d'état,
   « paquet remplacé sur le disque », redémarrage du démon et du pty-host (J14c ; l. 786, 798, 802–804 ; J4 §8 ; J8 §8).
4. **Coffre** de secrets et ce qu'il débloque : variables et secrets de projet, variables par agent et par chat, cartes de
   secret, avis de migration, droits du dossier d'installation (J14d ; l. 815–817 ; J3 §8 ; J6 §8 ; J7 §8).
5. **Fenêtre Réglages** et recherche sur toutes les pages, apparence (accent, densité, police, icône, teinte, image de
   fond, thème par nom), thèmes OpenVSX, publication d'un thème (J14e ; l. 773, 774, 778, 793 ; J1 §5.2, §8).
6. **Migration depuis Orca et Conductor** (J14f ; l. 772 ; J3 §5.6, §8 ; J6 §8).
7. **Confidentialité et diagnostics** : aucune télémétrie, journaux, paquet de diagnostic local, plantages, mode sans
   échec, gels, avis par issue GitHub, page Autorisations, traces locales et export OTLP par fichier, budgets de charge
   utile (J14g ; l. 808–814, 827, 828).
8. **Cycle de vie** : `nyris` dans le `PATH`, instance unique, ouvrir depuis l'OS, liens `nyris://`, « Ouvrir dans »,
   désinstallation, accueil, astuces, « Nouveautés », « À propos », proxy et autorités, politique gérée, profils
   d'activité, veille (J14h ; l. 795–797, 799–801, 805–807, 812, 818–820, 825, 826).
9. **Langues** : français et anglais, puis les neuf autres langues d'Orca, paquets de langue, correcteur orthographique
   (J14i ; l. 788, 794 ; J7 §8 ; J8 §8 ; J9 §8).
10. **Windows, WSL et shells** : mode administrateur, ConPTY de repli, WSL, hooks et notifications sous Windows, chemins
    collés selon le vrai shell (J14j ; l. 779–781 ; J2 §8 ; J6 §5, §8).
11. **Dette et reports** : le registre de tous les reports « → J14 » et les petits reports qu'aucun autre plan ne porte
    (J14k, §5.17).
12. **Éditeur et git avancés** : serveurs de langage, Vim, minimap, Markdown riche, remplacer partout, rebase interactif,
    indexation par ligne (J14l ; J9 §8 et décisions 5, 26).
13. **Autres agents, comptes et voix** (J14m ; J6 §8 ; J7 §8 ; J8 §8).
14. **Forges** : Bitbucket, Azure DevOps, Gitea et Forgejo, plusieurs comptes par hôte, piles natives, graphe des
    pipelines (J14n ; J5 §8).
15. **Passe UX, passe accessibilité, essais en machines virtuelles, site et documentation, `1.0.0-rc.1` puis `1.0.0`**
    (J14o ; l. 787, 789).
16. Chaque ligne de la section J14 de `docs/features.md` et chaque report vers J14 **placé** (§11) : dans un plan, ou
    remplacé, ou sans objet, ou dans la courte liste « Reste après v1 » (cases `[cloud]` et accord d'un tiers), chaque
    fois avec sa raison.

**Non-objectifs** :
- un backend du projet (architecture §2) : ni télémétrie, ni service d'envoi de diagnostics, ni serveur de mises à jour
  autre que les publications GitHub et les Pages du dépôt ;
- un IDE complet : les serveurs de langage donnent diagnostics, survol, complétion et navigation, pas de débogueur ;
- un MSI en v1 (§4.3) ; un service Windows système (§5.16).

**Anti-objectifs** (une ligne franchie est un défaut bloquant à la revue) :
- une mise à jour posée sans que la signature du manifeste, la somme du paquet et, au chemin A, la signature du système
  aient été vérifiées **juste avant la pose** ; une version plus ancienne posée sans geste humain ; une mise à jour qui
  ferme un terminal sans accord ;
- une base migrée sans copie préalable ; une mise à jour que l'on ne peut pas défaire ;
- une clé privée de publication ou de signature dans le dépôt, un journal, un artefact de CI, un poste de développement
  (la clé de secours hors ligne du propriétaire exceptée) ;
- une requête réseau que l'utilisateur ne peut pas couper, hors la vérification des mises à jour (coupable, et décrite
  dans « Confidentialité ») ; un identifiant d'installation ; un envoi automatique de rapport ;
- un rapport, un paquet de diagnostic ou une issue préremplie qui contient un chemin personnel, un nom d'utilisateur, une
  valeur de variable d'environnement, la requête d'une URL ou un secret connu ou probable ;
- une requête du protocole qui rend la valeur d'un secret ; une valeur de secret en base, dans un réglage, un journal,
  `argv` ou l'environnement de `curl` ; un repli en fichier clair quand le trousseau manque ;
- une écriture dans le dossier de données d'Orca ou le retrait d'une entrée de configuration que Nyris n'a pas écrite
  (architecture §5) ;
- un lien `nyris://` qui déclenche une action sans clic de l'humain dans l'app ;
- une invite répétée pour une étoile GitHub, une visite guidée en surimpression, un « mur » de nouveautés bloquant ;
- un crate client ou serveur HTTP ; du code GPL lu ou repris ; un crate ou un paquet sous GPL, LGPL ou AGPL ;
- un texte d'interface hors catalogue de traduction après J14i ; une taille d'interface en pixels qui ne passe pas par
  `zoom::scaled` ; l'ambre `#e0a458` hors de ses quatre usages (focus, non-lu, setup en cours, ligne de dépôt).

## 3. Contraintes

### 3.1 Numéros (table du coordinateur)

| Ressource | Bloc de J14 |
|---|---|
| `Request` (oneof de `daemon.proto`) | 390–419 |
| `Response` (oneof) | 180–189 |
| `Event` (oneof) | 65–69 |
| `AppCommand` (`cli.proto`, J8a) | 40–41 |
| Migration | `0019_j14.sql`, une seule pour tout le jalon |
| Champ ajouté à un message partagé existant | premier numéro libre **après les plans J6 à J9**, plus 40, sur 10 numéros au plus (J10 +0–9, J11 +10–19, J12 +20–29, J13 +30–39, J14 +40–49) |
| Fichiers propres | `proto/nyris/v1/settings.proto`, `update.proto`, `vault.proto`, `extras.proto` |

Ruling: **« premier numéro libre après J6 à J9 » se lit sur `main` plus les plans, renumérotations comprises** — `main`
a déjà `ProjectSettings` 20 (`forge_remote`, J5d) et `ProjectSettingsSet` 9, que le plan J9b croyait libres : J9b
renumérotera ses champs à 21–22 et 10–11 par sa règle « Step 0 » ; le premier libre est donc 23 et 12, pas 22 et 11 —
prendre la colonne « Libre après J9 » telle quelle ferait tomber le bloc +0 de J10 sur les champs renumérotés de J9b
(22 et 11) ; la même base 23 et 12 vaut pour J10 à J13 — coût si faux : un numéro décalé d'un cran, rattrapé par le
Step 0 de J14a.

Départs retenus (vérifiés dans `proto/` de `main` et les tables des plans J6a à J9a) : `TerminalInfo` 28, `WorkspaceCreate`
23, `ProjectSettings` 23, `ProjectSettingsSet` 12, `ImportOrca` 4, `OrcaImportReport` 5, `GitStage` 6, `Check` 8,
`ForgeHost` 13. Bloc de J14 = départ + 40 à départ + 49. La table complète par sous-plan est au §10.2.

### 3.2 Protocole additif, capacités

- Quatre fichiers neufs, importés par `daemon.proto` : `settings.proto` (réglages, registre, politique, catalogue de
  thèmes, import de Conductor, diagnostics, cycle de vie, machine), `update.proto` (installation, mises à jour),
  `vault.proto` (coffre), `extras.proto` (parité : serveurs de langage, remplacer, rebase, agents, voix, forges, WSL).
  Chaque sous-plan écrit dans une section commentée `// J14x (<capacité>)` de son fichier.
- **Une requête de premier niveau par domaine, des sous-opérations dans un `oneof` du domaine** (`UpdateOp { oneof op
  { … } }`) — Ruling: **regrouper par domaine** — pourquoi : 30 requêtes et 10 réponses pour quinze sous-plans ; les
  numéros internes d'un message neuf sont libres, ceux du `oneof` de `daemon.proto` ne le sont pas — coût si faux : un
  `match` imbriqué de plus dans `server.rs`, aucun coût de fil.
- Capacités (une par sous-plan qui touche le démon) : `settings.v1` (J14a), `install.v1` (J14b), `update.v1` (J14c),
  `vault.v1` (constante de J10e, annoncée par J13a, étendue par J14d), `themes.catalog.v1` (J14e), `import.orca.v2` (J14f), `diag.v1` (J14g), `lifecycle.v1` (J14h),
  `terminal.shell_kind.v1` (J14j ; `wsl.v1` est de J11g), `profile.state.v1` (J14k), `lsp.v1` et `git.rebase.v1` (J14l),
  `agents.extra.v1` et `speech.v1` (J14m), `forges.extra.v1` (J14n). Sans elle côté démon, l'app masque la page ou le
  geste et la CLI refuse avec la phrase de J8a (« le démon ne sait pas encore faire ça ; mettez Nyris à jour »). Sans
  elle côté client (annoncée dans `Hello`), le démon ne lui pousse pas l'événement correspondant.
- Les portées de J8a (genre effectif `Desktop`, `Cli`, agent) s'appliquent : toute sous-opération qui pose, retire ou
  défait quelque chose sur la machine (installer, revenir en arrière, désinstaller, écrire un secret, importer, lancer
  une mise à jour d'agent) est un **geste humain** au sens de J8 §5.2 : depuis un agent, sortie 3, et `--yes` n'y suffit
  pas.

### 3.3 Réseau

- Le démon n'a aujourd'hui **aucune** sortie réseau propre (J5d passe par `gh` et `glab`). Ruling: **J14a pose
  `crates/nyris-daemon/src/net/` : `fetch` par le `curl` du système, lancé sans shell, `--max-redirs 0` et redirections
  suivies par Nyris, qui revérifie l'hôte à chaque saut (5 au plus), `--proto =https`, liste d'hôtes par usage** —
  pourquoi : aucun crate HTTP (anti-objectif), `curl` existe sur les trois OS pris en charge (Windows 10 1803+ livre
  `curl.exe`), et suivre soi-même les redirections est la seule façon de garder la liste d'hôtes vraie à chaque saut —
  coût si faux : un module réseau à remplacer derrière la même signature. *(Réconciliation du 2026-12-28.)* Le module
  `net/` existe au début de J14a : posé par J10e (`net::curl::call`), étendu par J12i (`net::fetch`, `FetchReq`,
  `Usage`, `guard.rs`). J14a l'étend (« Modify ») et n'ajoute que `hosts.rs`, `proxy.rs`, ses variantes de `Usage`, `Head`,
  `Dest::File { resume }`, la source de secret et les codes `net_*` manquants (§4.7, §15).
- Les secrets passés à `curl` (jeton d'une forge, identifiants du proxy) le sont **par son entrée standard** (`-K -`,
  fichier de configuration de `curl` lu sur stdin), jamais par `argv` ni par l'environnement (lisibles par `ps eww` et
  `/proc/<pid>/environ`).
- Proxy et autorités (§5.14) : appliqués par `net` à chaque appel (`--proxy`, `--noproxy`, `--cacert`) et transmis aux
  enfants qui sortent d'eux-mêmes (`HTTPS_PROXY`, `NO_PROXY`, `SSL_CERT_FILE`, `NODE_EXTRA_CA_CERTS`, `GIT_SSL_CAINFO`)
  sans identifiant (un proxy authentifié pour les enfants se règle dans le profil du shell : dit sur la page Réseau).

### 3.4 Crates et outils

Neufs, nommés ; licence et version vérifiées par la tâche qui les ajoute, aucune autre entrée :
- (coffre : aucun crate neuf ; `keyring-core` 1.1 et ses trois magasins posés par J10e, réconciliation du 2026-12-28) ;
- `zip` (MIT) — lecture des `.vsix` (J14e), écriture du paquet de diagnostic (J14g), export d'un profil (J14k) ;
- `spellbook` (MPL-2.0, non modifié) — correcteur sous Linux (J14i) ;
- `sherpa-onnx` en **version ≥ 2.0.0 seulement** (Apache-2.0 ; les 1.x liaient espeak-ng, GPL-3.0) et `cpal`
  (Apache-2.0) — dictée (J14m) ;
- `emojis` ou table emojibase (MIT) — menu `:shortcode:` (J14k), choix au plan.
Déjà au lock et repris : `ring` 0.17 (vérification ECDSA P-256), `zeroize` 1.9, `zbus` 5.19, `rust-i18n` 4.2 (tiré par
gpui-kit), `objc2-app-kit` et `objc2-foundation` 0.3, `objc2-core-foundation` 0.3 (les versions que tire gpui ; les 0.2 du lock ne viennent que d'accesskit), `windows` 0.62 (celle de gpui ; la 0.57 ne vient que de `sysinfo`), `system-configuration` 0.8, `httparse` 1.10, `lsp-types` 0.97, `ignore` 0.4, `notify` 9, `similar`
2.7, `regex` 1.13, `toml` 0.8, `flate2` 1.1, `base64` 0.22, `hex` 0.4, `time` 0.3.

Outils de la CI de publication, jamais dans l'app : macOS `codesign`, `ditto`, `hdiutil`, `xcrun notarytool`, `xcrun
stapler`, `spctl` ; Windows NSIS (zlib) et l'outil du service de signature ; Linux `appimagetool`, `dpkg-deb`,
`rpmbuild`, `rpmsign`, `apt-ftparchive`, `createrepo_c`, `gpg` ; partout `openssl` (signature P-256 du manifeste),
`cargo about` (notices). Toute action tierce des flux est épinglée par SHA.

### 3.5 Licences

Valeurs et règles d'Orca reprises et créditées dans `THIRD_PARTY_NOTICES.md` et dans l'en-tête de chaque fichier qui les
reprend : modes et délais de mise à jour, cadence de vérification, « une date inconnue échoue fermée », blocage de la
pose automatique par un travail en cours, paliers et tolérance de la recherche des réglages, correspondance des clés de
`GlobalSettings` et des actions de `keybindings.json`, plan de désinstallation, liste des pages. `conpty.dll` et
`OpenConsole.exe` viennent du dépôt Windows Terminal de Microsoft (MIT), notice incluse. Notes de licence de
`docs/features.md` tenues : `heic-to` non repris, listes SCOWL non livrées (correcteurs du système, §5.15).

### 3.6 Interface

Direction « Atelier » : graphite `#0e0f11`, barre de gauche `#121316`, **un seul accent ambre `#e0a458`, réservé au
focus, au non-lu, à un setup en cours et à la ligne de dépôt**. La pastille de mise à jour, les bandeaux, les avis de
plantage et les résultats de recherche des réglages ne sont **jamais** ambre : ils prennent les couleurs d'information,
d'avertissement ou d'erreur des jetons de J1, avec une icône et un texte. Dense, clavier d'abord, textes d'interface en
français (catalogue `fr` source après J14i), **toute taille en pixels par `nyris_ui::zoom::scaled`**. L'accent réglable
de J14e remplace la valeur de l'ambre **sans en élargir les usages**.

### 3.7 Machine du propriétaire et CI

Au plus deux agents lourds en même temps ; avant toute construction lourde : `uptime`, puis `nice -n 10 cargo … -j 3`.
Les paquets Windows et Linux se construisent en CI ; le Mac ne construit que `Nyris.app` pour l'essai à la main
(`scripts/macos-dev-app.sh` de J6c, étendu par J14b). Aucun agent d'implémentation ne lance `nyris-app` ni `Nyris.app` ;
tests de l'app sans tête (`gpui::TestAppContext`, `test_support::fake_daemon_with`).

## 4. Approches envisagées et choix

### 4.1 Signer ou non (architecture §12)

Les deux comptes coûtent de l'argent (programme Apple Developer, environ 99 USD par an ; signature Windows : service
payant, ou programme gratuit pour projets libres selon ses conditions du moment). Ce choix revient au propriétaire (§13,
Q1 et Q2). J14 décrit et construit les deux chemins :

| | Chemin A — comptes payés | Chemin B — aucun compte |
|---|---|---|
| macOS | Developer ID, *hardened runtime*, notarisation, agrafage | signature ad hoc (`codesign -s -`) avec *hardened runtime* ; pas de notarisation |
| Windows | Authenticode par une clé tenue dans le module matériel d'un service, appelé depuis la CI | aucun Authenticode (un certificat auto-signé n'apaise pas SmartScreen et demanderait d'installer une racine : refusé) |
| Linux | clé OpenPGP du projet (gratuite) : `.rpm`, dépôts `apt` et `dnf` | identique |
| Mises à jour | manifeste signé par la clé du projet **et** signature du système (équipe ou sujet compilés) | manifeste signé par la clé du projet, seule racine de confiance |
| Premier lancement | rien sous macOS ; SmartScreen tant que la réputation manque | étapes écrites (§5.3) ; **Smart App Control bloque sans contournement** |
| Autorisations macOS | TCC et trousseau gardés d'une version à l'autre | redemandés après chaque mise à jour (accord lié au cdhash) |

Ruling: **J14b construit les deux chemins ; les étapes Apple et Windows s'activent quand leurs secrets existent dans
l'environnement protégé de la CI, et le manifeste dit pour chaque paquet comment il est signé (`signing: developer-id |
adhoc | authenticode | none`, plus `gpg` pour Linux)** — pourquoi : le choix d'argent est au propriétaire et aucun plan
ne doit l'attendre ; une fois le chemin A en service, l'équipe Apple et le sujet Authenticode sont compilés dans les
binaires et un paquet moins signé est refusé (jamais de retour de A vers B) — coût si faux : au passage de B à A, une
seule redemande des autorisations macOS.

### 4.2 Mécanisme de mise à jour

| | Pour | Contre |
|---|---|---|
| Sparkle (macOS) et WinSparkle (Windows) | éprouvés | deux cadres natifs, un troisième chemin pour Linux, une seconde racine de confiance (EdDSA), aucune connaissance du démon ni du pty-host |
| Un crate de mise à jour générique | peu de code | client HTTP embarqué, même ignorance du démon |
| **Tenue par le démon, sur un manifeste signé et `net::fetch`** | une racine de confiance, une sortie réseau ; le démon survit à l'app, donc il pose le paquet quand l'app quitte (rôle de ShipIt d'Orca) ; il sait quels terminaux vivent | la pose par OS à écrire |

Ruling: **le démon tient les mises à jour ; la confiance vient du manifeste signé (P-256, `ring`) ; le téléchargement
passe par `net::fetch`** — pourquoi : le démon est le seul processus qui vit pendant que l'app se remplace, et il possède
l'état (architecture §5) — coût si faux : la pose par OS (≈ 1 000 lignes) à remplacer par un cadre natif.

### 4.3 Installateur Windows

Ruling: **NSIS par utilisateur (`%LOCALAPPDATA%\Programs\Nyris\`), pas de MSI en v1** — pourquoi : la ligne l. 785
accepte « .msi ou .exe » ; NSIS est sous licence zlib et c'est le chemin d'Orca ; une installation par utilisateur se met
à jour sans UAC ; WiX demande des conditions nouvelles pour son outil — coût si faux : un MSI à ajouter pour un
déploiement en entreprise (la politique gérée de §5.14 marche sans lui).

### 4.4 Qui possède les réglages

| | Pour | Contre |
|---|---|---|
| L'app écrit `settings.json` (état actuel, J1) | déjà là | la CLI, l'import d'Orca lancé en CLI, le téléphone et la politique gérée n'ont pas de chemin d'écriture ; deux écrivains (l'app, le démon pour `daemon_settings`) |
| Tout en base | un seul lieu | perd l'édition à la main et le rechargement à chaud de J1, que le propriétaire utilise |
| **Fichiers gardés, écrits par le démon seul** | un écrivain, la validation et la politique au même endroit ; l'édition à la main reste | une requête de plus pour chaque changement de l'app |

Ruling: **`settings.json` et `keybindings.json` restent des fichiers de `NYRIS_HOME`, mais à partir de J14a toute
écriture de Nyris passe par le démon (`SettingsPatch`), qui valide, applique la politique, écrit de façon atomique, garde
les clés inconnues et diffuse `SettingsChanged` ; l'app lit toujours le fichier au lancement à froid et par sa
surveillance** — pourquoi : architecture §5 (« le démon est le seul propriétaire de l'état ») et les besoins de la CLI,
de l'import et du mobile ; le lancement à froid reste sous 500 ms sans attendre le démon — coût si faux : revenir à
l'écriture par l'app, une tâche.

### 4.5 Où vivent les secrets

Ruling: **le trousseau du système, tenu par le démon par le `vault/` de J10e (`keyring-core`) ; aucune requête ne rend une valeur ; une valeur ne
sort du démon que vers l'environnement d'un enfant désigné ou l'entrée standard de `curl`** — pourquoi : le démon possède
l'état et lance les enfants qui en ont besoin ; un coffre dans l'app manquerait quand l'app est fermée ; des fichiers
chiffrés exigeraient une clé… dans un fichier (architecture §7) — coût si faux : sous Linux sans Secret Service, pas de
coffre (dit, jamais de repli en clair).

### 4.6 Quand sort la v1.0

| | Pour | Contre |
|---|---|---|
| Tout J14 d'un bloc, puis une publication | simple | la chaîne de sortie, la plus risquée, n'est éprouvée qu'à la fin |
| Sortir quand la chaîne est prête, le reste en 1.x | tôt | contraire à « pas de v1 réduite » |
| **Chaîne d'abord, Nightly et RC par le vrai programme de mise à jour pendant la parité, étiquette `v1.0.0` à la fin** | la chaîne est éprouvée par des dizaines de mises à jour réelles | le propriétaire vit sur RC pendant la parité |

Ruling: **J14a à J14i forment la chaîne de sortie et n'attendent aucun plan de parité ; dès J14c fusionné, chaque fusion
sur `main` produit une Nightly ; J14o publie `1.0.0-rc.1` quand la chaîne est complète (feu vert du propriétaire, §13 Q8)
et `1.0.0` quand tous les plans de J14 sont fusionnés** — pourquoi : « v1 complète » et « la sortie n'est jamais bloquée
par un extra » tenus ensemble ; un plan de parité en retard retarde l'étiquette, pas la chaîne — coût si faux : quelques
semaines de RC.

### 4.7 Dépendance à J10–J13

Ruling (réconciliation du 2026-12-28, remplace le Ruling d'origine) : **J14 part après la fusion de J13 et nomme les
modules de J10 à J13 qu'il étend : `net/` (J10e `net::curl::call`, J12i `net::fetch`), `vault/` et la table
`vault_entries` (J10e), `SecretOp` (J13a), `release::verify_manifest` (J11f), WSL (J11g), `nyris://prompt` (J11e),
`DoctorReport` (J11i), `link::scope::rule` (J11a2) ; un sous-plan de J14 ne crée jamais un module qu'un jalon précédent
possède : il passe en « Modify »** — pourquoi : les specs de J10 à J13 existent désormais ; un J14 « avant ou après »
recréait le coffre, `net/`, WSL et la vérification de publication en double (relecture croisée C2, C3, C4, I6) — coût si
faux : J14 attend J13 ; aucun plan de J14 ne peut prendre de l'avance sur la chaîne.

### 4.8 WSL

*(Réconciliation du 2026-12-28, §15 : remplace le tableau et le Ruling d'origine.)* Ruling: **WSL appartient à J11g
(spec J11 §5.24) : un démon géré dans chaque distribution, rejoint par un pont, qui relaie les hooks des agents de la
distribution et y lance agents, Codex et git ; J14j n'ajoute que ce que J11g ne couvre pas : le genre de shell
(`shell_kind`), le ConPTY livré (`Spawn.bundled_conpty`) et l'inscription de la commande `nyris` dans la distribution
(variante `register_cli` de `wsl_host_action`, l. 805)** — pourquoi : J11 passe avant J14 et a déjà choisi le démon
invité ; deux architectures (interopérabilité et démon invité) se contrediraient sur le chemin des hooks — coût si
faux : une distribution sans démon invité n'a pas de hooks ; c'est le cas que J11g traite (« Ajouter »).

## 5. Design détaillé

### 5.1 Vocabulaire

- **Publication** : une version (`MAJEUR.MINEUR.CORRECTIF[-rc.N|-nightly.AAAAMMJJ.N]`), ses paquets, son manifeste et sa
  signature, sur les publications GitHub du dépôt.
- **Canal** : `stable`, `rc` ou `nightly`, lu dans une publication glissante (étiquette `channel-<canal>` que la CI
  déplace) qui porte le manifeste de la dernière publication du canal.
- **Manifeste** : `nyris-release.json` et sa signature `nyris-release.json.sig` ; `SHA256SUMS` en est tiré pour les
  humains.
- **Racine d'installation** : `/Applications/Nyris.app`, `%LOCALAPPDATA%\Programs\Nyris`, le chemin de l'AppImage ou
  `/usr/lib/nyris`. **Copie stable** : `<NYRIS_HOME>/bin/<version>/` d'où tournent le démon et le pty-host, avec le lien
  `bin/current` et `bin/previous` (architecture §5, règle 6).
- **Pose** : remplacer la version installée par une version téléchargée et vérifiée. **Retour arrière** : reposer la
  version précédente gardée.
- **Coffre** : le trousseau du système tenu par le démon ; **référence** `vault:<nom>` : ce qu'un réglage enregistre à la
  place d'une valeur.
- **Geste humain** : J8 §5.2 (test humain local) ; depuis un agent : sortie 3.
- **Document de réglages** : `settings.json` ou `keybindings.json` ; **révision** : compteur du démon, +1 à chaque
  écriture, gardé dans `meta` (`settings.rev.<doc>`).

### 5.2 Socle (J14a)

**Réglages écrits par le démon.**
- `SettingsGet { doc }` → `SettingsDoc { doc, json, revision, errors[], locked_keys[] }` (`doc` : `SETTINGS` ou
  `KEYBINDINGS`) ; `errors` : erreurs de lecture du fichier, en français, nommant la clé (forme de
  `Settings::terminal`).
- `SettingsPatch { doc, ops[], expected_revision? }` : `ops` = `{ pointer, value_json | remove }` (pointeur JSON, RFC 6901,
  `/terminal/font_size`) ; appliquées sur le document **tel qu'il est sur le disque** (relu sous verrou), chaque clé
  validée par le registre (type, bornes, valeurs) ; une clé inconnue du registre est écrite telle quelle (une version
  plus récente peut la connaître) ; une clé verrouillée par la politique → `setting_locked`, rien d'écrit ;
  `expected_revision` différente → `conflict`. Écriture atomique : fichier temporaire à côté, `fsync`, `rename` ;
  fichier illisible sur le disque → `settings_unreadable` (jamais écrasé, règle de J1) ; mise en forme : indentation de 2,
  ordre des clés gardé (`serde_json` avec `preserve_order`, déjà tiré par gpui-kit, *à vérifier au plan*).
- `SettingsChanged { doc, revision, source }` (Event 65) : diffusé après chaque écriture du démon **et** quand sa
  surveillance voit une écriture à la main (`notify`, rebond 150 ms) ; `source` : `daemon`, `file`, `policy`.
- L'app : `settings.rs` garde `load` (lancement à froid, surveillance) mais `save` est remplacé par `patch(ops)` qui
  appelle le démon ; démon injoignable → le changement est refusé avec le toast « Démon injoignable : réglage non
  enregistré » (jamais d'écriture directe). La CLI : `nyris settings get [<clé>]`, `nyris settings set <clé> <json>`
  (libre pour un humain ; depuis un agent, seules les clés marquées `agent_writable` du registre, aucune dans J14),
  `nyris settings open [<page>] [--query <texte>]` (AppCommand 41).
- `daemon_settings` (table de `0009_git.sql`, réglages tenus par le démon : `forge.refresh`, nettoyage…) reste en base ; le registre
  dit pour chaque entrée sa **source** (`file` ou `daemon`) et `SettingsPatch` sur une clé `daemon:` écrit la table.

**Registre des réglages.** Une entrée : `{ id, page, section, title_key, description_key, keywords_key, source, key,
kind (bool | int | float | enum | string | color | path | list | object | action), default_json, min?, max?, values[],
platforms[], capability?, agent_writable }`. Le registre de l'app (`crates/nyris-app/src/settings_registry.rs`,
tableau statique, libellés par clés de catalogue) couvre les réglages lus par l'app ; celui du démon
(`crates/nyris-daemon/src/settings_registry.rs`) ceux qu'il tient ou valide ; `SettingsRegistryGet` → `SettingsRegistry
{ entries[] }` (les deux sont fusionnés par l'app). Test : chaque clé lue par `Settings::*` ou par le démon a une entrée
(`every_read_key_is_registered`, par recherche des accès dans le code, liste close tenue à la main si la recherche ne
suffit pas).

**Politique gérée** (l. 807, 825). Une politique de machine verrouille des clés et des comportements :
- macOS : préférences gérées du domaine `dev.nyris.app` (profil de configuration, lues par `CFPreferencesCopyAppValue`,
  `objc2-foundation`) puis `/Library/Application Support/Nyris/policy.json` ; Windows : `HKLM\Software\Policies\Nyris`
  (GPO, valeurs `REG_SZ` JSON ou `REG_DWORD`) puis `%ProgramData%\Nyris\policy.json` ; Linux : `/etc/nyris/policy.json`.
- Forme : `{ "version": 1, "settings": { "<clé>": <valeur> }, "lock": ["<clé>" | "<préfixe>.*"], "updates": { "mode",
  "channel", "allowed_channels" }, "agents": { "allowed": [...], "permission_modes": [...] }, "remote_access": false }`.
- Lue par le démon au démarrage et toutes les 5 min (et sur `SIGHUP` sous Unix) ; une clé de `settings` imposée
  remplace la valeur de l'utilisateur à la lecture (le fichier de l'utilisateur n'est pas réécrit) ; `PolicyGet` →
  `Policy { source, json_redacted, locked_keys[] }` ; l'app marque chaque entrée verrouillée « Géré par votre
  organisation » (désactivée, lue ainsi par le lecteur d'écran) ; `nyris policy show`.
- Un fichier de politique inscriptible par l'utilisateur n'est pas une politique : Ruling: **une politique n'est lue que
  si son fichier (ou sa clé de registre) n'est inscriptible ni par l'utilisateur ni par un groupe autre que
  l'administration** — pourquoi : sinon un agent la réécrit pour lever un verrou ou en poser — coût si faux : une
  politique ignorée sur une machine mal réglée (dit dans `nyris policy show`).
- Les règles de J8 (catalogues d'entreprise, J8 §5.12 → J14) entrent par `"catalogs": { "skills": [...], "mcp": [...],
  "lock": true }` : J14a lit et expose ; le plan qui possède le domaine (J14k) les applique.

**Sortie réseau gardée** (`crates/nyris-daemon/src/net/` de J10e et J12i, étendu ; neufs : `hosts.rs`, `proxy.rs`). Ce qui suit
décrit les **champs ajoutés** au `FetchReq` de J12i (il n'y a pas de type `FetchSpec`) ; `fetch(state, req)` rend
`v1::Error` comme en J12i :
- `fetch(state, FetchReq { usage, url, method: Get | Head | Post, body_file, headers[], auth: Option<Auth>, max_bytes,
  max_time, dest: Memory | File { path, resume }, … })` → `Result<Fetched { status, headers, body | path, final_url },
  v1::Error>` ; `auth` est l'`Auth` de J10e, écrit dans la configuration lue sur stdin (`-K -`), seule forme de secret
  vers `curl` dans Nyris ; J14d le remplit par `vault::resolve::auth(nom, forme)`.
- Usages fermés, chacun avec sa liste d'hôtes et ses plafonds : `update` (`github.com` chemin `/<propriétaire>/nyris/
  releases/download/…` et les hôtes de stockage vers lesquels GitHub redirige, liste arrêtée au plan à partir d'une
  vraie réponse), `openvsx` (`open-vsx.org` et son stockage), `forge` (hôte du distant déclaré par l'humain, J14n),
  `usage` (sources déclarées, J14m), `speech_models` (hôtes des publications des modèles, J14m), `speech_online`
  (point déclaré), `agent_registry` (`registry.npmjs.org`, `formulae.brew.sh`, J14m). Une destination hors liste →
  `net_host_refused` ; une adresse privée, de lien local ou de boucle → refusée sauf usage déclaré « boucle locale »
  par l'humain (sources de quotas, §5.19).
- `curl` lancé avec `--proto =https --max-redirs 0 --fail-with-body -sS --max-filesize <max_bytes> --max-time
  <max_time> -D -` ; les redirections 301, 302, 303, 307, 308 sont suivies par `net` après vérification de l'hôte (5
  sauts) ; `-C -` pour reprendre un téléchargement ; corps et en-têtes jamais journalisés.
- Absent de `curl` (rare) : `net_unavailable`, et la page Confidentialité le dit.
- Journal des appels : une ligne par appel (`usage`, hôte, statut, octets, durée), dans le journal du démon et la page
  Confidentialité (« 30 derniers appels »).

**Nettoyage** (`crates/nyris-runtime/src/scrub.rs`, fonction pure, `scrub(text, &ScrubContext) -> String`) : appliqué à
tout ce qui peut quitter la machine (rapport, paquet de diagnostic, issue préremplie, « Copier les informations »). Règles
reprises de la spec du 2026-12-24 §5.13, toutes testées par cas :
- dossier personnel → `~` ; nom d'utilisateur et nom complet → `<utilisateur>` ; nom de machine → `<machine>` ;
- chemins des projets connus → `<projet:N>` (N stable dans un rapport) ; autres chemins absolus hors du système et du
  paquet → `<chemin>` ; formes Windows (`C:\Users\x`, `\\`, noms courts `X~1`), UNC `\\wsl.localhost\<distro>\home\x`,
  `/mnt/c/Users/x`, `/Volumes/<nom>` ;
- requêtes, fragments et identifiants d'URL retirés ; noms de dépôts dans les URL distantes, branches et espaces →
  `<dépôt>`, `<branche>`, `<espace>` ;
- valeurs de variables d'environnement jamais incluses (noms seulement) ; valeurs du coffre connues du démon →
  `<secret>` ;
- motifs de secrets : `ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_`, `github_pat_`, `glpat-`, `sk-`, `sk_live_`, `xox[bpa]-`,
  `xapp-`, `AKIA`, `AIza`, `hf_`, `npm_`, clés PEM, JWT, jetons de bot `\d+:[A-Za-z0-9_-]{35}`, chaînes de 32 caractères
  et plus à forte entropie (≥ 4,0 bits par caractère) → `<secret>` ; un SHA git de 40 caractères hexadécimaux est exempté ;
- adresses e-mail → `<email>` ; adresses IPv4 et IPv6 → `<ip>` ; noms `*.ts.net` et alias SSH → `<hôte>`.
Ruling: **un seul nettoyeur, dans `nyris-runtime`, partagé par l'app, le démon et la CLI** — pourquoi : trois copies
divergeraient — coût si faux : aucun.

**Données** : `0019_j14.sql` porte **toutes** les tables de J14 (§5.23) ; J14a l'écrit et l'enregistre, chaque plan
suivant remplit ses tables sans migration.

### 5.3 Signature, identité et clés (J14b)

- **macOS (A)** : chaque exécutable (`nyris-app`, `nyris-daemon`, `nyris-pty-host`, `nyris`, aides natives des jalons
  précédents) est signé par l'identité Developer ID du projet, avec le *hardened runtime* (`--options runtime`) et un
  horodatage, de l'intérieur vers l'extérieur, puis le paquet. Droits au plus juste, arrêtés au plan sur les usages
  réels : `com.apple.security.device.audio-input` (dictée, J14m) ; aucun `disable-library-validation`, aucun `allow-jit`.
  `.app` et `.dmg` notarisés (`xcrun notarytool submit --wait`, clé d'API App Store Connect dans l'environnement
  protégé) et agrafés. La copie stable du démon garde sa signature : l'ACL du trousseau et les autorisations TCC suivent
  l'exigence désignée, pas le chemin.
- **Windows (A)** : chaque `.exe` du projet et l'installateur portent une signature Authenticode SHA-256 horodatée
  (RFC 3161) ; `conpty.dll` et `OpenConsole.exe` gardent celle de Microsoft ; aucune clé ne quitte le module du service.
- **Linux** : une clé OpenPGP du projet (sous-clé de signature dans l'environnement protégé, clé maîtresse hors ligne
  chez le propriétaire) signe les `.rpm` (`rpmsign`), `InRelease` du dépôt `apt` et `repomd.xml` du dépôt `dnf`
  (`repo_gpgcheck=1`) ; l'AppImage est couverte par sa somme dans le manifeste. Clé publique dans le dépôt
  (`packaging/linux/nyris-archive-keyring.asc`) et sur le site.
- **Chemin B** : macOS signé ad hoc avec *hardened runtime*, sans notarisation ; Windows sans Authenticode. **Premier
  lancement**, écrit sur la page de téléchargement, dans le `README` et la documentation :
  - macOS 14 : Ctrl-clic sur `Nyris.app` > « Ouvrir », puis « Ouvrir » ;
  - macOS 15 et plus : lancer une fois, fermer l'alerte, Réglages Système > Confidentialité et sécurité > « Ouvrir quand
    même », confirmer ; ou, après avoir vérifié la somme du `.dmg` contre `SHA256SUMS`, `xattr -dr com.apple.quarantine
    /Applications/Nyris.app` ;
  - Windows : SmartScreen > « Informations complémentaires » > « Exécuter quand même », après `Get-FileHash` ; **Smart
    App Control actif bloque l'installateur non signé sans contournement** (seule voie : le désactiver, ce qui est
    définitif) : la page le dit **avant** le téléchargement ;
  - Homebrew : depuis Homebrew 5, `--no-quarantine` n'existe plus ; les étapes macOS restent.
  Conséquences : les mises à jour, téléchargées par `curl`, ne portent ni quarantaine ni marque du web ; elles restent
  vérifiées par le manifeste (§5.5). La signature ad hoc change à chaque version : macOS **redemande les autorisations
  TCC et l'accès au trousseau** après chaque mise à jour ; la page Autorisations (§5.13) le dit et rouvre chaque réglage.
- **Clés de publication** — Ruling: **quatre clés ECDSA P-256 aux rôles séparés, publiques compilées dans `nyris`,
  `nyris-daemon` et `nyris-app` (`crates/nyris-runtime/src/release/keys.rs`)** — pourquoi : avec une seule clé, un flux
  compromis sur `main` signerait un manifeste Stable — coût si faux : une rotation (prévue) :
  - **Stable** : signe Stable et RC ; privée seulement dans l'environnement protégé à validation manuelle ;
  - **Nightly** : signe les Nightly, environnement automatique ; acceptée seulement pour `channel == nightly` ;
  - **Fraîcheur** : signe chaque semaine `freshness.json` (§5.5), environnement automatique ; la voler permet un gel,
    jamais une pose ;
  - **Secours** : hors ligne chez le propriétaire, ne signe que les rotations (`keys.json`, `seq` croissant, le client
    garde le plus haut `seq` vu et refuse un plus ancien ; chaque publication compile la liste des clés révoquées).
- **Séparation par usage** : la signature porte sur `nyris-release/v1\0<usage>\0` suivi des octets du fichier,
  `<usage>` ∈ `manifest`, `freshness`, `sums`, `rotation`.
- **Urgence** (forme d'Orca `updater-emergency-policy`) : `min_safe_version` et `security: true` dans le manifeste ;
  `security` passe outre le délai ; une version installée sous `min_safe_version` affiche le bandeau d'erreur « Mise à
  jour de sécurité requise » et, en mode `off`, une notification par jour.

### 5.4 Paquets par OS et publication (J14b ; l. 785, 789 partie, 797, 805, 819, 821 ; J1 §5.3 ; J2 §8)

- **macOS** : `Nyris.app` universel (arm64 et x86_64, `lipo`) ; `Info.plist` complet : icône `.icns` d'`assets/brand/`,
  `CFBundleIdentifier` `dev.nyris.app` (celui de J6c), `CFBundleURLTypes` pour `nyris`, `CFBundleDocumentTypes` pour les
  dossiers et les fichiers texte (rôle `Viewer`), `LSMinimumSystemVersion` (arrêtée au plan sur la cible de gpui),
  `NSMicrophoneUsageDescription`, `NSLocalNetworkUsageDescription`. `.dmg` avec le lien vers `/Applications` ; archive de
  mise à jour `Nyris-<version>-macos.zip` par `ditto -c -k --keepParent` (après agrafage au chemin A).
  `scripts/macos-dev-app.sh` (J6c) gagne `--universal` et `--sign adhoc|developer-id`.
- **Windows** : NSIS par utilisateur. Disposition : `app-<version>\` (binaires), `Nyris.exe` (lanceur stable minuscule
  qui lit `current` et lance la version), `bin\nyris.exe` (lanceur de la CLI, jamais un `.cmd`), `conpty\{conpty.dll,
  OpenConsole.exe}` (l. 780), `nyris-elevate.exe` (l. 779). L'installateur pose : `bin\` dans le `PATH` de l'utilisateur
  (`HKCU\Environment`, puis `WM_SETTINGCHANGE`), le schéma `nyris` et les associations (`HKCU\Software\Classes`),
  l'entrée de désinstallation (`HKCU\…\Uninstall\Nyris`), le raccourci du menu Démarrer avec son AppUserModelID
  `dev.nyris.app` (indispensable aux notifications, J14j). Silencieux par `/S` pour les mises à jour ; aucune élévation.
- **Linux** : AppImage (x86_64, aarch64), `.deb` et `.rpm` qui installent dans `/usr/lib/nyris/` avec `/usr/bin/nyris`
  et `/usr/bin/nyris-app` ; `.desktop` (icônes PNG 16 à 512, `MimeType=x-scheme-handler/nyris;inode/directory;
  text/plain;`) ; dépôts `apt` et `dnf` statiques publiés sur les Pages du dépôt par la CI, signés, Stable et RC seulement,
  deux dernières versions gardées ; côté client `Signed-By` (deb822), `gpgcheck=1`, `repo_gpgcheck=1`.
- **Homebrew** (l. 821) : un tap du projet avec les casks `nyris` et `nyris@rc` (`auto_updates true`, `binary` qui
  expose `nyris`, `depends_on macos:`), mis à jour par la CI ; forme du cask d'Orca, créditée. L'entrée dans
  `homebrew/cask` reste après la v1 (§11.4).
- **Archive serveur** : `nyris-server-<version>-linux-<arch>.tar.gz` (démon, pty-host, CLI), déjà prévue par J11 pour
  les hôtes distants ; J14b la publie et la décrit dans le manifeste (`kind: server-tar`) sans s'en servir.
- **Notices** : `THIRD_PARTY_NOTICES.md` produit par la CI depuis `cargo about` et les notices écrites à la main (Orca,
  T3Code, Windows Terminal) ; la publication échoue si un crate porte une licence hors liste (MIT, Apache-2.0, BSD-2/3,
  ISC, Zlib, 0BSD, Unicode-3.0, MPL-2.0 non modifiée).
- **Flux** (`.github/workflows/release.yml`, `nightly.yml`) :
  - `release.yml` : déclenché par une étiquette `v*` ; jobs `build` (matrice `macos-latest` universel,
    `windows-latest`, `ubuntu-24.04` x86_64 et `ubuntu-24.04-arm`), `sign` (environnement GitHub `release`, validation
    manuelle, seuls jobs qui voient les secrets), `manifest` (écrit et signe `nyris-release.json`, `SHA256SUMS`),
    `publish` (publication GitHub, déplace `channel-stable` ou `channel-rc`, tap, dépôts Linux) ; `permissions:
    contents: write` au seul job `publish` ;
  - `nightly.yml` : chaque nuit si `main` a changé, environnement `nightly` (automatique, clé Nightly, paquets ad hoc) ;
    déplace `channel-nightly` ;
  - `freshness.yml` : chaque semaine, signe `freshness.json` de chaque canal (environnement `freshness`) ;
  - `ci.yml` : inchangé, plus un job `package-check` (construit les paquets non signés sur les pull requests, vérifie
    leur forme, ne les publie pas).
  Les secrets ne sont jamais écrits sur le disque d'un job hors d'un fichier temporaire 0600 supprimé à la fin de
  l'étape ; `set -x` interdit dans les étapes de signature ; un test de flux (`release_workflow_never_echoes_secrets`,
  analyse YAML) vérifie qu'aucune étape ne fait `echo` d'une variable `secrets.*`.
- `InstallInfoGet` (Request 394) → `InstallInfo { version, channel, package_kind (dmg | nsis | appimage | deb | rpm | brew
  | dev | bare), install_root, signing, can_self_update, os, arch, min_os }` : lu par la page Mises à jour, « À propos » et
  `nyris doctor` ; `can_self_update` faux pour `.deb`, `.rpm` et `brew` (le gestionnaire de paquets pose) et pour `dev`
  et `bare` (binaire nu).

### 5.5 Manifeste et vérification (J14b écrit, J14c lit)

- `nyris-release.json` : `{ "schema": 1, "version", "channel", "published_at", "expires_at", "notes_url", "min_os": {
  "macos", "windows", "linux_glibc" }, "pty_protocol", "min_pty_protocol", "db_schema", "reads_newer_schema",
  "min_safe_version", "security", "artifacts": [{ "name", "platform", "arch", "kind", "size", "sha256", "signing" }] }` ;
  `expires_at` = `published_at` + 120 jours.
- **Vérification** (fonction pure `nyris_runtime::release::verify_manifest(bytes, sig, channel, &Trust, &Seen, now,
  allow_older) -> Result<Manifest, ReleaseError>` ; module créé par J11f à ce format pour le démon géré, étendu par J14b,
  réconciliation du 2026-12-28) : signature par la clé du canal, non révoquée ; `schema` connu ; `channel` égal au canal demandé ;
  `version` strictement plus grande que l'installée, sauf retour arrière humain ; `published_at` ≤ maintenant + 1 jour et
  ≥ le plus haut `published_at` déjà vu pour ce canal ; manifeste ≤ 64 Kio ; chaque `size` ≤ 400 Mio ; chaque `signing`
  ≥ celui de la version installée.
- **Fraîcheur** — Ruling: **`freshness.json` `{ channel, version, manifest_sha256, expires_at = +14 j }` signé chaque
  semaine par la clé de fraîcheur ; sans fraîcheur valide, pas de pose (« Aucune publication récente vérifiée »)** —
  pourquoi : un miroir ou un proxy d'entreprise pourrait servir 120 jours un vieux manifeste valide — coût si faux : un
  flux hebdomadaire en panne gèle les mises à jour (la page le dit, la pose manuelle d'un `.dmg` reste).
- **Après téléchargement** : taille, SHA-256, puis signature du système au chemin A — macOS `codesign --verify --deep
  --strict` et `spctl --assess --type execute` sur le `.app` extrait, identifiant d'équipe (`codesign -dv`) égal au
  compilé ; Windows `WinVerifyTrust` et sujet égal au compilé, délai 30 s et message distinct (« Vérification
  Authenticode bloquée : révocation injoignable ou outil de sécurité »). Au chemin B, `codesign --verify` d'une
  signature ad hoc ne prouve aucune origine et ne compte pas : seul le manifeste fait foi. Échec : le téléchargement est
  supprimé, erreur `update_signature`, `update_checksum`, `update_os_signature` ou `update_stale`.

### 5.6 Mises à jour : vérifier, télécharger, poser (J14c ; l. 786, 798, 802, 804 ; J4 §8)

- **Réglages** (page Mises à jour) : `update.mode` `off` | `notify` (**défaut**, Orca) | `auto` ; `update.delay_days` 0,
  1, 3, 7, 14, 30 (90 au plus, Orca) ; une publication dont la date est inconnue ou plus jeune que le délai n'est pas
  proposée (« échoue fermée », Orca) ; `update.channel` `stable` (défaut) | `rc` | `nightly`. Cadence d'Orca : 2 min
  après le démarrage du démon puis toutes les 24 h ; échec : nouvel essai à 1 h doublé jusqu'à 6 h. « Vérifier
  maintenant » dans les réglages, le menu de l'app, la palette et `nyris update check`.
- **Téléchargement** dans `<NYRIS_HOME>/update/<version>/` (0700), repris après coupure, vérifié (§5.5), préparé dans ce
  même dossier (macOS : `ditto -x -k`). Ruling: **revérifier juste avant la pose (somme, puis signature du système au
  chemin A), puis déplacer et faire le `rename`** — pourquoi : un paquet préparé des heures dans un dossier inscriptible
  pourrait être remplacé entre la vérification et la pose — coût si faux : quelques secondes par pose.
- **Pastille** (l. 798) : en bas de la barre de gauche et dans la barre d'état (élément « Mise à jour », J4 §8) : « Mise
  à jour 1.2.0 — 43 % », puis « Redémarrer pour mettre à jour » ; un clic ouvre les notes (Markdown de la publication)
  dans un onglet ; couleur d'information, jamais ambre. Notification « Mise à jour disponible » une fois par version
  (J6 §8, l. 337).
- **Pose sur macOS** (rôle de ShipIt) : `UpdateApply` → le démon répond, l'app ferme ses fenêtres (brouillons envoyés
  comme à ⌘Q) et quitte ; le démon attend la fin du processus de l'app (10 s), puis : (1) revérifie ; (2)
  `rename(/Applications/Nyris.app → <NYRIS_HOME>/update/previous/Nyris.app)` si même volume, sinon
  `/Applications/.Nyris-previous.app`, puis `rename(.Nyris-<version>.app → Nyris.app)` ; (3) copie démon et pty-host
  dans `bin/<version>/`, bascule atomique `bin/previous` puis `bin/current` (lien créé à côté puis `rename`) ; (4) écrit
  `update/pending.json` ; (5) relance l'app **par son chemin absolu** et se retire ; launchd (ou l'app) relance le démon
  depuis `bin/current`, qui reprend le pty-host par le *handover* de J2. `/Applications` non inscriptible → le mode
  devient `notify` et « Installer » ouvre le `.dmg`.
- **Pose sur Windows** : l'installateur silencieux (revérifié juste avant) écrit `app-<version>\` et bascule `current` ;
  aucune fenêtre ne doit se fermer ; « Redémarrer pour mettre à jour » relance tout de suite ; le démon suit le même
  chemin de copie stable (`%LOCALAPPDATA%\Nyris\bin\<version>\`).
- **Pose sur Linux** : AppImage : `rename` du fichier préparé sur l'AppImage (l'ancienne devient `<chemin>.previous`) ;
  `.deb`, `.rpm`, `brew` : la page montre la commande du gestionnaire (« sudo apt upgrade nyris »), Nyris ne demande
  jamais `sudo`.
- **Pty-host et redémarrages** (J8 §8, `restart`) — Ruling: **le manifeste porte `pty_protocol` ; s'il ne change pas, le
  pty-host n'est pas remplacé ; s'il change, le nouveau est posé dans `bin/<version>/` mais ne prend la main qu'au
  prochain moment sans terminal vivant, au redémarrage de la machine, ou sur le geste « Redémarrer les terminaux »** —
  pourquoi : changer de pty-host ferme tous les shells — coût si faux : un pty-host ancien qui tourne longtemps (le démon
  parle tous les protocoles depuis `min_pty_protocol`, la CI rejoue la reprise de chaque version admise). `DaemonRestart
  { pty_host }` (Request 396) : `nyris daemon restart` redémarre le démon seul (terminaux gardés) ; `--pty-host` (geste
  humain) dit combien de terminaux se fermeront et lesquels ont un agent relancé (J6 relance les agents sur leur session).
  Règle de retenue d'Orca (`updater-daemon-protocol-hold`) : aucune pose ni aucun retour vers un démon dont le protocole
  est plus bas que celui du pty-host qui tourne ; le geste dit « Redémarrer les terminaux d'abord ».
- **Mode `auto`** : la pose a lieu quand l'app quitte d'elle-même, ou après 10 min sans entrée clavier ni souris si
  aucun travail ne bloque (Orca `automatic-install-blocking-work` : brouillon de composer non vide, fichier modifié non
  enregistré, opération longue en cours, terminal au premier plan d'un programme autre que le shell dans l'espace actif).
- **Verrou** : le démon prend un verrou exclusif (`flock` ou `LockFileEx`) sur `<NYRIS_HOME>/daemon/db.lock` ; un second
  démon (version lancée trop tôt) attend le verrou au lieu d'écrire.
- **« Paquet remplacé sur le disque »** (l. 798) : l'app relit toutes les 60 s la version de son paquet (`Info.plist`,
  `current` sous Windows, `mtime` et version de l'AppImage, version du paquet `.deb`/`.rpm` par le fichier de version
  posé à côté des binaires) ; changée sous elle (`brew upgrade`, glisser à la main, `apt upgrade`) → bandeau « Nyris a été
  remplacé sur le disque (1.3.0) — Redémarrer ».
- **Version minimale de l'OS** (l. 804) : si `min_os` dépasse l'OS, rien n'est téléchargé ; avis unique par publication
  « Nyris 1.4 demande macOS 15 ; vous restez en 1.3 », avec le lien des notes.
- **Canaux** (l. 802) : Stable (défaut), RC (avant chaque mineure ; chaque plan fini pendant J14), Nightly (chaque nuit
  si `main` a changé) ; Nightly couvre le canal « perf » d'Orca et « Nightly » de T3Code. Passer de RC à Stable ne fait
  jamais redescendre : Nyris attend que Stable dépasse l'installée (Orca).
- **Build locale validée** (l. 803 ; Orca : clic avec Option) : ⌥-clic sur « Vérifier les mises à jour » ouvre un
  sélecteur de `Nyris.app` (sortie de `scripts/macos-dev-app.sh`) ; Nyris vérifie les versions de protocole du démon et du
  pty-host (incompatibles → refus), la signature (ad hoc acceptée après la confirmation « build non signée : le trousseau
  et les autorisations seront redemandés »), puis pose par le même chemin, retour arrière compris. Hors de la chaîne de
  confiance, jamais proposée par le programme de mise à jour ni depuis un lien ; `nyris update install --local <app>`
  sort avec 3 depuis un agent ; « À propos » marque « build locale ».
- **Pont Windows d'Orca** (l. 802, `windows-bridge-onehop`) : **sans objet** (§11.3).

### 5.7 Santé et retour arrière (J14c)

Reprise de la spec du 2026-12-24 §5.6, avec ses errata :
- **Copie avant migration** — Ruling: **`VACUUM INTO <NYRIS_HOME>/update/previous/nyris.db` par l'exécuteur de migrations
  lui-même, à chaque démarrage qui trouve une migration à appliquer, quel que soit le chemin de la mise à jour** —
  pourquoi : `apt`, `brew upgrade` ou un glisser à la main ne passent pas par le démon — coût si faux : une copie de la
  base par migration (une seule gardée). Ruling: **« schéma plus récent » se décide par ensemble de migrations
  appliquées, pas par le maximum** (une base qui contient une migration inconnue du binaire n'est pas ouverte, sauf
  `reads_newer_schema`) — pourquoi : des plans fusionnent dans le désordre — coût si faux : aucun.
- **`pending.json`** `{ from, to, posed_at, daemon_starts, app_launches, daemon_ok, app_ok }` ; saine quand `daemon_ok`
  et `app_ok`, et le fichier est alors supprimé.
- **Fenêtre de santé** — Ruling: **retour automatique possible seulement dans les 15 min après la pose ; la base n'est
  restaurée que si sa migration date de moins de 15 min** — pourquoi : `pending.json` est inscriptible par tout processus
  de l'utilisateur ; un agent ne doit pas pouvoir faire revenir une version ni écraser des heures de données — coût si
  faux : un retour tardif devient un geste humain.
- **Santé du démon** : au début de `main`, avant la base, le démon lit `pending.json`, incrémente `daemon_starts`
  (écriture atomique) ; à 3 avec `daemon_ok` faux dans la fenêtre, le démon précédent reprend la main ; `daemon_ok` est
  posé après la poignée de main avec le pty-host et les migrations.
- **Santé de l'app** — Ruling: **le démon compte les lancements de l'app** (sans poignée de main dans les 60 s après un
  lancement par le démon : échec ; deux échecs dans la fenêtre → retour) — pourquoi : une app qui meurt à `exec` ne
  tiendrait jamais son compteur — coût si faux : aucun.
- **Qui exécute le retour** — Ruling: **le démon précédent (macOS, Linux) ou le lanceur stable (Windows), jamais la
  version posée** — pourquoi : macOS n'a pas de lanceur stable et la version cassée ne doit pas juger d'elle-même — coût
  si faux : aucun. launchd, systemd ou la tâche planifiée relancent par `bin/previous` quand `bin/current` échoue trois
  fois ; le démon précédent rebascule `bin/current`, repose le paquet gardé, restaure la base si la fenêtre le permet,
  marque la version « écartée » (`update_skipped`) et relance l'app précédente par son chemin absolu.
- **Retour à la main** : « Revenir à la version précédente » (page Mises à jour), `nyris update rollback` (geste humain) ;
  base migrée et copie présente : le dialogue dit « Les changements faits depuis la mise à jour (il y a 2 h) seront
  perdus : projets ajoutés, réglages, historique » ; sans copie (supprimée 7 jours après la santé) : possible seulement
  si `reads_newer_schema`, sinon refusé avec la raison ; règle de retenue du pty-host appliquée.
- **Après une restauration de la base** : le coffre est réconcilié (entrées du trousseau sans ligne listées, à garder ou
  supprimer).
- **Nettoyage** : `bin/<version>/` qu'aucun processus n'exécute (pid enregistrés) est supprimé, sauf la précédente ;
  téléchargements de plus de 30 jours supprimés.

### 5.8 Coffre de secrets (J14d ; l. 815–817)

- **Stockage** *(réconciliation du 2026-12-28, §15)* : `vault/` de J10e (`keyring-core` 1.1 et ses trois magasins), service
  `dev.nyris.app`, compte `<espace de noms>/<nom>` ; macOS : trousseau de session (ACL de
  l'exigence désignée du démon : stable au chemin A, redemandée après chaque mise à jour au chemin B) ; Windows :
  Gestionnaire d'identifiants (DPAPI ; 2 560 octets au plus par valeur, au-delà refus avec la raison) ; Linux : Secret
  Service (GNOME Keyring, KWallet) par `zbus` (l. 816). Sans Secret Service (serveur sans session), `vault.v1` s'annonce
  avec l'état `unavailable`, `SecretSet` est refusé et chaque page qui voudrait un secret dit « Aucun trousseau sur cette
  machine : posez la variable dans le profil de votre shell » ; jamais de fichier en clair. « Electron safeStorage »
  (l. 815) : **sans objet**.
- **Table `vault_entries`** (posée par J10a dans `0015`, reprise sans changement ; noms seulement) : `name`, `kind`
  (`token`, `oauth`, `password`, `api_key`, `env`, `key`), `label`, `owner` (`project:<id>`, `agent:<id>`, `chat:<id>`, `forge:<id>`, `usage:<id>`, `speech`, `proxy`), `created_at`,
  `used_at`. Noms : `[a-z0-9][a-z0-9._/-]{0,127}` ; les noms écrits par Nyris lui-même (préfixes `nyris.`,
  `forge/`, `proxy/`, `speech/`, et ceux des jalons précédents : `tracker/`, `link/`, `relay/`, `notify/`, `browser/`, et les
  noms `<usage>.<uuid>` de J13a) ne se résolvent jamais par une référence `vault:` d'un réglage (réponse
  `vault_not_found`) : une source de quotas pointe vers une URL arbitraire.
- **Protocole** *(réconciliation du 2026-12-28 : pas de `VaultOp` ; Request 397 et Response 185 sont `reserved` ; J14d
  ajoute ses opérations au `SecretOp` 362 → `SecretReply` 171 de J13a, ci-dessous sous leurs anciens noms)* : `Set { name, value, kind, owner }` (app locale,
  geste humain ; refusé depuis la CLI et depuis tout autre genre ; la valeur est mise à zéro par `zeroize` après
  l'écriture, et le message n'implémente pas `Debug` avec la valeur), `Delete { name }`, `List {}` (noms, genres,
  propriétaires, dates, état du coffre), `Test { name }` (le propriétaire du secret fait un appel d'essai) ; **jamais de
  valeur en réponse**.
- **Ce que le coffre garantit** — Ruling: **« aucune requête du protocole ne rend une valeur », pas davantage** —
  pourquoi : le Gestionnaire d'identifiants de Windows et GNOME Keyring n'ont pas d'ACL par application ; un secret posé
  dans l'environnement d'un agent ou d'un terminal est lisible par ce processus, et ce qu'un terminal affiche part dans
  son flux — coût si faux : une promesse trop forte ; la page Secrets l'écrit en tête.
- **Usage** : à l'appel, le démon lit le secret et le donne au seul enfant qui en a besoin : à `curl` par son entrée
  standard ; à un agent, un script de setup ou un terminal par l'environnement, seulement si l'humain l'a choisi pour ce
  propriétaire ; lecture mise en cache 60 s au plus, effacée à la mise en veille.
- **Variables et secrets de projet** (J3 §8, clé `secrets` d'`orca.yaml`) : page Réglages > Projet > Variables :
  `NOM = valeur | vault:<nom>` ; `ProjectSettings` 63 `env` (`repeated EnvVar { name, value, vault_ref, apply_to
  (setup | terminals | agents) }`, la valeur littérale vide si `vault_ref`) ; `ProjectSettingsSet` 52 ; `secrets:`
  d'`orca.yaml` : liste de noms, valeurs au coffre (`vault:project/<id>/<nom>`), jamais dans `orca.yaml`. Ruling: **une
  valeur littérale est refusée pour un nom qui ressemble à un secret (`*_KEY`, `*_TOKEN`, `*_SECRET`, `*PASSWORD*`,
  `*_PAT`) : elle va au coffre** — pourquoi : les variables littérales sont en base — coût si faux : un faux positif
  pousse une valeur anodine au coffre.
- **Variables par agent et par chat** (J6 §8 l. 257, J7 §8 l. 382) : même liste au réglage de lancement de l'agent (J6a)
  et du chat (J7) ; clés DeepSeek et MiniMax (J6 §8 l. 284, 294) au coffre, posées dans l'environnement du seul agent
  qui les lit.
- **Cartes de secret** (J7 §8, l. 410) : `nyris secret request <NOM> --reason <texte>` (depuis un agent) ; une carte
  apparaît dans le chat ou, en terminal, une notification ; l'humain répond par une valeur saisie (au coffre) ou une
  référence 1Password (`op://…`, résolue par `op read` au lancement, jamais par Nyris) ; l'agent reçoit le **nom** de la
  variable posée dans son prochain processus, jamais la valeur dans la transcription.
- **Avis de migration** (l. 817, « Legacy encryption notice ») : au premier lancement de J14d, tout fichier de clé que
  les jalons précédents ont laissé en clair (liste fermée tenue par le plan, par exemple les clés en fichiers 0600 que
  J11 avait prévues « jusqu'au coffre de J14 », si elles existent sur `main`) est déplacé dans le coffre, l'ancien
  fichier écrasé puis supprimé, et un avis unique le dit avec la liste. **Droits du dossier d'installation** (l. 817) :
  sous Windows, au lancement, l'app vérifie que la racine d'installation et `NYRIS_HOME` n'accordent l'écriture qu'à
  l'utilisateur, à `SYSTEM` et aux administrateurs ; sinon bandeau « Droits trop larges sur … — Réparer » (ACL remise par
  `SetNamedSecurityInfoW`) ; sous Unix, `NYRIS_HOME/daemon` est déjà vérifié 0700 (règle 4 de l'architecture §5).
- **Page** Réglages > Secrets : noms, propriétaire, dernière utilisation, « Remplacer… », « Supprimer… », « Tester » ;
  jamais la valeur, pas même masquée. CLI : `nyris secret list|rm|test` (commande de J13a, étendue) ; `nyris secret set <nom>` ouvre la saisie masquée
  dans l'app (AppCommand 41 `settings_open`, page `secrets`, action `set:<nom>`), geste humain.

### 5.9 Fenêtre Réglages et recherche (J14e ; l. 793)

- **Une fenêtre**, celle de J1 (`settings_window/`, ⌘, la ramène), agrandie à 1100 × 720 (par `zoom::scaled`),
  navigation à gauche (liste des pages, groupée), champ de recherche en haut à gauche (⌘F dans la fenêtre), contenu à
  droite. `Section` devient `Page` (énumération fermée, §5.12) ; `open_settings(page, cx)` garde sa forme.
- **Registre** (§5.2) : chaque page déclare ses entrées ; la page est faite de **lignes générées** depuis le registre
  (interrupteur, liste déroulante, champ numérique borné, couleur, chemin, liste éditable) plus des **blocs faits main**
  quand une page a un éditeur propre (Raccourcis de J1, Secrets, Statuts). Chaque ligne : libellé, description en texte
  atténué, contrôle, bouton « Rétablir » quand la valeur diffère du défaut, mention « Géré par votre organisation »
  quand la clé est verrouillée. Changer un contrôle appelle `SettingsPatch` ; erreur → le contrôle revient et la ligne
  dit l'erreur.
- **Recherche** — valeurs d'Orca (`settings-search.ts`, `settings-search-fuzzy.ts`) reprises et créditées : requête
  normalisée (minuscules, diacritiques retirés), 2 Kio au plus, 8 mots au plus ; paliers : titre de page exact 900,
  préfixe 850, sous-chaîne 800 ; titre d'entrée 700 / 650 / 600 ; description et mots-clés 500 / 450 / 400 ; tous les
  mots présents dans les champs réunis 100 ; faute de frappe (Damerau-Levenshtein ≤ 1, mots de 4 lettres au moins)
  80 / 60 / 40. Fonction pure `settings_search(&[Entry], query) -> Vec<Hit>` dans `crates/nyris-app/src/settings_window/
  search.rs`. Résultats groupés par page, la navigation de gauche ne montre que les pages qui ont un résultat (avec leur
  nombre) ; ↑ ↓ parcourent, Entrée ouvre la page, fait défiler jusqu'à l'entrée et la surligne 1 s (fond d'information,
  jamais ambre) ; Échap vide la recherche, puis ferme la fenêtre. Mots-clés dans les deux langues (« proxy » trouve
  « Mandataire »).
- **Aussi dans ⌘K** : la palette de J1 cherche dans le même registre (« Réglages : Taille de police du terminal ») et
  ouvre la fenêtre sur l'entrée.
- **Liens** : `nyris://settings?page=<id>&q=<texte>` (§5.14) et `nyris settings open` mènent au même endroit.
- Une page dont la capacité manque au démon est masquée, et absente des résultats.

### 5.10 Apparence et thèmes (J14e ; l. 773, 774, 778 ; J1 §5.2, §8)

- **Thème par nom** (J1 §5.2) : un sélecteur pour le mode clair et un pour le sombre (thèmes livrés, des plugins de J8e et
  du dossier `themes/`) ; aperçu en direct ; clés `appearance.theme_light`, `appearance.theme_dark` (le `theme` de J1
  garde le choix Système / Clair / Sombre).
- **Accent** (`appearance.accent`) : une couleur qui remplace le jeton d'accent du thème actif et ses dérivés calculés par
  `nyris-ui` ; Ruling: **l'accent réglable remplace la valeur de l'ambre, jamais ses usages** — pourquoi : la direction
  Atelier réserve l'accent à quatre usages ; une couleur choisie ne doit pas en ouvrir d'autres — coût si faux : aucun.
  Le test de contraste de J1 (`contrast.rs`) refuse un accent sous 3:1 sur le fond de la barre de gauche et le dit
  (« trop pâle sur fond clair »).
- **Densité** (`appearance.density`) : `compacte` (0,85), `normale` (1, défaut), `aérée` (1,15) — un facteur sur
  l'échelle d'espacement et la hauteur des lignes de liste de `nyris-ui`, composé avec le zoom dans `zoom::scaled` (le
  terminal garde sa grille).
- **Police d'UI** (`appearance.ui_font_family`, `appearance.ui_font_size` 12 à 16) : liste des polices du système
  (`fonts.rs`) ; défaut celui de J1.
- **Icône d'app** (`appearance.app_icon`) : variantes dans `assets/brand/` (au moins `défaut`, `monochrome-sombre`,
  `monochrome-clair` ; Orca a Classic, Watercolor, Blue) ; macOS change l'icône du Dock à chaud
  (`NSApplication.setApplicationIconImage`, `objc2-app-kit`) ; Windows et Linux changent l'icône des fenêtres ; l'icône du
  paquet reste la défaut (Orca fait de même).
- **Barre de gauche** : apparence (`suit le thème`, `plus claire`, `plus sombre`) et teinte (couleur et opacité 0 à 40 %),
  clés d'Orca `leftSidebarAppearanceMode`, `leftSidebarTintColor`, `leftSidebarTintOpacity` → `appearance.sidebar_mode`,
  `appearance.sidebar_tint`, `appearance.sidebar_tint_opacity`.
- **Image de fond** (l. 774) : PNG, JPEG ou WebP, 8 Mio au plus, copiée dans `<NYRIS_HOME>/appearance/` ; peinte derrière
  les panneaux de la fenêtre principale, opacité 0 à 15 %, flou facultatif fait au chargement ; jamais derrière la grille
  du terminal ni l'éditeur ; le test de contraste s'applique au panneau, qui reste opaque au-dessus ; ignorée par les
  lecteurs d'écran ; retirée en mode sans échec (§5.13).
- **Publier un thème** (l. 774 ; J1 §8) : « Exporter en plugin… » écrit un plugin au profil `data` de J8e dans un dossier
  choisi ; « Proposer au catalogue » ouvre dans le navigateur la page de nouvelle pull request vers le catalogue officiel
  (J8 §5.12), avec le guide de la documentation. Rien n'est envoyé par Nyris.
- **Thèmes VS Code d'OpenVSX** (l. 778 ; J2 §8) : « Importer un thème VS Code… » : recherche (`ThemeCatalogOp.Search {
  query, page }`, usage `openvsx` de `net`, API de recherche en GET d'`open-vsx.org`, catégorie `Themes`), choix,
  téléchargement du `.vsix` (25 Mio au plus) dans un dossier temporaire 0700 du démon, lecture par `zip` des seules
  entrées `extension/package.json` et `contributes.themes[*].path` (chemin avec `..`, absolu ou lien refusé ; 2 000
  entrées et 50 Mio décompressés au plus ; taux de compression > 100 refusé), lecture du JSON avec commentaires
  (fonction pure `jsonc::strip` qui retire commentaires et virgules finales), conversion par la fonction pure
  `vscode_theme::convert(&Value) -> Result<NyrisTheme, ConvertError>` : `colors` → jetons de l'UI (table au plan) et
  `terminal.ansi*` → palette du terminal ; `tokenColors` (portées TextMate) → captures tree-sitter de J9 (table au plan,
  la portée la plus longue gagne). Écrit `themes/<nom assaini>.json` (ni `..` ni `/`) et, pour le terminal,
  `terminal-themes/<nom>.json`. Licence de l'extension montrée avant l'import ; opération longue (`OperationStarted`,
  `OperationDone`). Résultat : `ThemeCatalog` (Response 186).
- **Éditeur des statuts** (J3 §8, l. 149) : page Projets > Statuts : ajouter, renommer, couleur (jetons du thème, jamais
  l'ambre), icône (liste de J1), ordre au glisser et par Alt-↑/↓ ; écrit `workspace_statuses` dans `settings.json` par
  `SettingsPatch` ; un statut retiré qui sert encore est proposé « Remplacer par… ».
- **Commandes rapides** (J2c1, l. 97 partie) : page Terminal > Commandes rapides : éditeur de la liste de `settings.json`
  (`quick_commands`) — ajouter, renommer, commande, dossier, ordre.

### 5.11 Migration depuis Orca et Conductor (J14f ; l. 772 ; J3 §5.6, §8 ; J6 §8)

- **Un assistant** « Passer d'Orca à Nyris » (page Général, état vide de la barre de gauche si un profil Orca existe,
  `nyris import orca [--dry-run] [--only <domaines>]`) réunit l'import de J3 (projets, groupes, espaces, confiance, barre)
  et ceux de J14. Un aperçu par **domaine** (`projects`, `settings`, `keybindings`, `terminal_themes`, `quick_commands`,
  `notifications`, `agent_accounts`), des cases, puis l'import. Mêmes règles que J3 : copie instantanée de
  `profile-state.db` et de son `-wal` dans un dossier 0700 supprimé après l'import (elle contient des secrets d'Orca),
  jamais d'ouverture du fichier d'Orca, trois essais, rien écrit chez Orca, idempotent, « Nyris fait foi après le premier
  import » : un réglage déjà changé dans Nyris n'est jamais écrasé.
- **Protocole** : `ImportOrca` 44 `repeated string domains` (vide : `projects` seul, comportement de J3 pour un ancien
  client) ; `OrcaImportReport` 45 `repeated OrcaDomainReport domains` (`{ domain, new, known, skipped, not_carried[] }`,
  `not_carried` : **noms** des clés non reprises, jamais leurs valeurs). Capacité `import.orca.v2`.
- **Réglages** : domaine `settings` d'Orca (document `GlobalSettings`, table `profile_state_documents`) ; table de
  correspondance versionnée `crates/nyris-daemon/src/import/orca_settings_map.rs` (test golden) : thème, apparence et
  teinte de la barre, `appIcon`, `appFontFamily`, police, taille, hauteur de ligne et curseur du terminal, défilement,
  contraste minimum, marges, copie à la sélection, clic droit qui colle, shell par défaut et ses arguments, shell
  Windows, `terminalScrollbackRows`, OSC 52, éditeur (enregistrement automatique et délai, minimap, retour à la ligne),
  notifications, `automaticUpdateMode`, `updateDelayDays`, `httpProxyUrl` (adresse et exceptions, jamais
  d'identifiant). `telemetry` : ignoré. Écrit par **un seul** `SettingsPatch`. Provenance par clé dans
  `settings_provenance` (`doc`, `key`, `source = 'orca'`, `value_sha256`) : une clé dont la valeur actuelle n'a plus
  l'empreinte importée a « changé dans Nyris » et n'est jamais réécrite par un nouvel import.
- **Thèmes de terminal personnalisés** (`terminalCustomThemes`) : convertis en `terminal-themes/<nom assaini>.json`.
- **Raccourcis** : `~/.orca/keybindings.json` (`version: 1`, `keybindings`, `platforms.{darwin,linux,win32}`) ; la
  plateforme courante et la section commune seulement ; table `orca_keymap_map.rs` (actions d'Orca → commandes du
  registre de J1) ; conflits avec le `keybindings.json` de Nyris montrés avant l'écriture, résolus en faveur de Nyris
  sauf choix contraire ; écrit par `SettingsPatch { doc: KEYBINDINGS }`.
- **Commandes rapides** (`terminalQuickCommands`) : vers `quick_commands`, dédoublonnées par (nom, commande).
- **Notifications** : défauts de notifications d'Orca vers ceux de J6c, s'ils ne l'ont pas déjà été (J6a l'a prévu
  comme élément `agent_settings` : J14f réutilise son élément et ne le refait pas).
- **Comptes d'agents** : listés (« 2 comptes Claude dans Orca »), jamais copiés ; J6d les retrouve par leur dossier.
- **Hôtes SSH** (domaine `sshTargets` d'Orca) : hors de J14f — ils dépendent du registre d'hôtes de J11 ; J14k les
  rattache si J11 les a laissés (§5.17).
- **Fin de la cohabitation** : la dernière page dit ce qui reste d'Orca (hooks d'Orca dans les configurations d'agents,
  CLI `orca`, service `orcad`) et propose « Ouvrir le désinstallateur d'Orca » ; Nyris n'y touche jamais.
- **Conductor** (l. 772 ; J3 §8 ; J6 §8) : `ImportConductor { dry_run, root }` (Request 399) adopte les worktrees que
  Conductor a créés : pour chaque projet connu, `git worktree list` liste déjà ceux de son dépôt ; Nyris propose ceux qui
  vivent sous la racine de Conductor (réglage `import.conductor_root`, défaut `~/conductor/workspaces`, *à vérifier au
  plan* dans la documentation publique de Conductor) comme espaces visibles, avec leurs scripts lus dans
  `.conductor/settings.toml`, `settings.local.toml` ou `conductor.json` (forme de `setup-script-import-conductor.ts`
  d'Orca, déjà suivie par J3c). Aucune base de Conductor lue. La reprise des sessions d'agent de ces espaces est la
  reprise ordinaire de J6 (transcriptions par dossier). Réponse : `OrcaImportReport` (forme partagée, `profile_id =
  "conductor"`).

### 5.12 Pages de réglages

Ordre d'Orca, traduit ; chaque page existante d'un jalon précédent y entre telle quelle ; une page n'apparaît que si sa
capacité existe. `Page` : `General` (langue, accueil, import d'Orca et de Conductor, ouvrir au démarrage), `Appearance`
(§5.10), `Terminal` (police, curseur, shell par défaut et arguments, shell Windows, ConPTY, citer les chemins selon,
défilement, OSC 52 — reprend la section Terminal que J2b envoyait ici ; Commandes rapides), `Editor` (page de J9d,
Vim, minimap, serveurs de langage), `Chat` (J7), `Agents` (J6 : catalogue, variables, mises à jour des CLI, règles
d'état), `Accounts` (J6d, usages), `Git` (J5 ; Hébergeurs : `gh`, `glab`, comptes par hôte, forges de J14n), `Projects`
(statuts, sources de worktrees, visibilité par défaut, détecteurs de setup), `Project` (pages par projet de J3, dont
Variables de J14d), `Shortcuts` (J1), `Notifications` (J6c, sons), `Voice` (J14m), `Network` (proxy, autorités),
`Updates` (§5.6), `Secrets` (§5.8), `Privacy` (§5.13), `Permissions` (§5.13), `Diagnostics` (§5.13), `Windows`
(administrateur, WSL ; Windows seulement), `Mcp`, `Skills`, `Plugins` (J8), `Experimental`. Les pages des jalons J10 à
J13 (Tâches, Machines, Appareils, Navigateur, Automatisations, Bots…) s'ajoutent à l'énumération par leur plan ou par
J14k ; Ruling: **`Page` est une énumération fermée dans l'app, une page neuve est une variante de plus** — pourquoi : la
navigation au clavier et les tests listent les pages — coût si faux : aucun.

### 5.13 Confidentialité et diagnostics (J14g ; l. 808–814, 827, 828)

- **Télémétrie** (l. 808, `[cloud]`) — Ruling: **aucune télémétrie, ni anonyme ni sur accord** — pourquoi : architecture
  §18, pas de backend — coût si faux : aucun (rien à accepter). Page Confidentialité : ce qui sort de la machine et
  quand (vérification des mises à jour vers GitHub : adresse IP et version visibles par GitHub ; appels de `net` à la
  demande ; agents, `gh`, `glab`, `git` qui sortent d'eux-mêmes), avec les interrupteurs existants, l'état de
  `DO_NOT_TRACK` (respecté : il coupe aussi la vérification automatique des mises à jour, comme le consentement d'Orca le
  lit) et le journal des 30 derniers appels de `net`.
- **Journaux** (l. 809) : `<NYRIS_HOME>/logs/` ; rotation quotidienne existante plus un plafond (10 fichiers de 10 Mio par
  processus) ; app et pty-host écrivent aussi leur journal (`app.log.*`, `pty-host.log.*`) ; « Ouvrir le dossier des
  journaux » ; `nyris logs [--follow] [--process daemon|app|pty-host] [--since 1h]`. Ni valeur de secret ni corps de
  requête (règles existantes) ; les chemins y restent (machine locale).
- **Plantages** (l. 810) : un crochet de panique dans chaque binaire écrit `<NYRIS_HOME>/crashes/<horodatage>-<processus>
  .json` (version, OS, architecture, message, pile symbolisée, 50 dernières lignes de journal, 20 dernières commandes de
  l'app) ; au lancement suivant, le démon lit aussi les rapports natifs du système (macOS `~/Library/Logs/
  DiagnosticReports/` aux noms des binaires ; Windows : rapports WER du dossier de l'utilisateur ; Linux : rien) et
  indexe le tout dans `crash_reports`. Bandeau d'erreur « Nyris s'est arrêté (démon, 14:02) » → « Voir le rapport »
  (texte nettoyé par `scrub`, modifiable), « Copier », « Ouvrir une issue », « Ignorer ». Aucun envoi automatique, aucun
  Crashpad.
- **Récupération du rendu** (l. 810) — Ruling: **mode sans échec plutôt que repli GPU** — pourquoi : GPUI n'a ni rendu
  logiciel de secours ni processus de rendu séparé ; ce qui casse au démarrage est un thème, un plugin, une disposition
  restaurée ou le pilote — coût si faux : un pilote cassé reste cassé (le rapport nomme le GPU). L'app écrit un marqueur
  avant sa première image et l'efface après ; deux lancements de suite morts avant elle → le troisième démarre « sans
  échec » (thème par défaut, plugins désactivés, fenêtres non restaurées, image de fond retirée) avec un bandeau qui dit
  pourquoi et « Redémarrer normalement ».
- **Gels** (l. 811) : un fil de garde dans l'app vérifie toutes les 500 ms que la boucle principale de GPUI a tourné ;
  au-delà de 2 s, il note le début, la dernière commande en cours et les 1 000 dernières lignes du journal de l'app dans
  un marqueur ; un gel de plus de 10 s dont l'app a été tuée laisse le marqueur, et le lancement suivant propose le
  rapport (« gel précédent, 34 s, pendant : ouvrir le graphe git »). Le démon fait de même pour sa boucle `tokio` (tâche
  témoin). Ruling: **pas d'échantillonnage de la pile du fil gelé** — pourquoi : la ligne demande la garde et les
  rapports, que la durée et l'action en cours donnent ; un échantillonneur par OS est un gros travail — coût si faux : des
  rapports de gel moins précis.
- **Paquet de diagnostic** (l. 809 ; envoi `[cloud]` remplacé) : « Créer un paquet de diagnostic… » écrit
  `nyris-diagnostic-<date>.zip` à l'endroit choisi : versions, OS, capacités, `nyris doctor`, réglages (références
  `vault:` gardées comme noms), politique, journaux des 24 dernières heures, rapports de plantage et de gel, traces — tout
  passé par `scrub`, avec un aperçu par fichier avant l'écriture. Rien n'est envoyé.
- **Avis** (l. 813) : « Envoyer un avis… » (bas de la barre de gauche, menu Aide) ouvre un formulaire : texte, case
  « Joindre l'environnement » (version, OS, architecture, langue, nettoyés), captures de fenêtres de Nyris choisies
  (aperçu, recadrage) ; « Ouvrir sur GitHub » ouvre la page de nouvelle issue du dépôt dans le navigateur avec le titre et
  le corps en paramètres (6 000 caractères au plus) et copie les images dans le presse-papiers pour les coller. Aucun
  service.
- **Étoile** (l. 812) — Ruling: **pas d'invite ; une ligne dans « À propos » et en bas des « Nouveautés » de la première
  mise à jour : « Nyris vous sert ? Une étoile sur GitHub aide le projet »** — pourquoi : l'invite après des « moments de
  valeur » est insistante — coût si faux : moins d'étoiles.
- **Autorisations** (l. 814) : page qui montre l'état des autorisations macOS de Nyris (Accessibilité, Enregistrement de
  l'écran, Accès complet au disque, Automatisation, Microphone, Réseau local) avec « Ouvrir les réglages du système » ;
  un **test de réseau local** (connexion TCP à une adresse et un port saisis, 3 s) ; l'**attribution TCC des
  terminaux** (un outil lancé dans un terminal de Nyris demande l'accès au nom de Nyris, processus responsable :
  explication et état) ; au chemin B, la phrase « macOS redemande ces accès après chaque mise à jour : retirez l'ancienne
  entrée (−) puis rajoutez Nyris » ; sous Windows et Linux, ce qui s'applique (pare-feu, groupes `input` et `video`).
- **Traces** (l. 827) : le démon écrit ses intervalles `tracing` (requêtes, opérations longues, git, appels de `net`) dans
  `<NYRIS_HOME>/traces/` (JSONL, 7 jours, 200 Mio au plus) ; `nyris trace list|show <id>|export --otlp-json <fichier>` ;
  page Diagnostics : lenteurs récentes, requêtes au-delà de leur budget. Ruling: **export OTLP par fichier (OTLP/JSON),
  sans envoi réseau** — pourquoi : « OTLP export to your own collector » est tenu par un fichier qu'un collecteur lit
  (récepteur `otlpjsonfile`), sans ouvrir de sortie réseau vers une adresse arbitraire — coût si faux : un envoi HTTP à
  ajouter par l'usage `otlp` de `net`.
- **Budgets de charge utile** (l. 828) : un test de la CI rejoue les scénarios du protocole et compare la taille encodée
  de chaque message type à `proto/budgets.toml` (instantané de terminal 80×24, liste de 500 espaces, événement d'état
  d'agent, `SettingsDoc` de 64 Kio…) ; un dépassement de plus de 10 % échoue avec le message et la valeur.
- **Protocole** : `DiagOp` (Request 400 → `DiagResult`, Response 187) : `CrashList`, `CrashGet { id }` (texte nettoyé),
  `CrashDismiss { id }`, `TraceList { since }`, `TraceGet { id }`, `BundlePreview {}`, `BundleWrite { path }` (opération
  longue) ; `DiagChanged` (Event 67) quand un rapport arrive.

### 5.14 Cycle de vie (J14h ; l. 795–797, 799–801, 805–807, 818–820, 825, 826 ; J4 §8 ; J8 §5.2)

- **`nyris` dans le `PATH`** (l. 805 ; J8 §5.2) : macOS : « Installer la commande `nyris` » (page Général, accueil,
  palette) crée le lien `/usr/local/bin/nyris` → `/Applications/Nyris.app/Contents/MacOS/nyris` (chemin stable : la pose
  remplace le paquet, pas le lien) ; dossier non inscriptible → l'invite d'administrateur du système (`osascript … with
  administrator privileges`, chemin d'Orca), jamais `sudo` par Nyris. Windows : posé par l'installateur. Linux : `.deb`
  et `.rpm` le posent ; l'AppImage propose `~/.local/bin/nyris`. WSL : J14j. `NYRIS_CLI` (J8a) reste posé pour les
  terminaux. `nyris doctor` dit si le `nyris` du `PATH` est celui de l'app installée.
- **Instance unique par profil** (l. 818) : l'app prend un verrou dans `<NYRIS_HOME>/app.lock` (un profil = un
  `NYRIS_HOME`) ; un second lancement transmet ses arguments (chemins, URL `nyris://`) à l'app ouverte par l'AppCommand
  40 `open_target` du démon et sort ; démon injoignable → l'app ouverte est jointe par un second socket local de l'app
  (`<NYRIS_HOME>/daemon/app.sock`, mêmes règles de dossier 0700). « CLI-launch redirect » (l. 819) : `nyris open
  <chemin|URL>` passe par le même relais ; l'app vient au premier plan.
- **Ouvrir depuis l'OS** (l. 797) : dossier déposé sur l'icône du Dock, « Ouvrir avec Nyris », argument : devient un
  projet (ajout de J3, confirmé si ce n'est pas un dépôt git) ou s'ouvre dans l'espace qui le contient ; un fichier
  s'ouvre dans l'éditeur de J9 dans l'espace qui le contient, sinon en fichier libre. macOS par `application:openURLs:`
  (`objc2-app-kit`), Windows et Linux par `argv`.
- **Liens `nyris://`** (l. 819) : grammaire fermée, fonction pure `deep_link::parse(&str) -> Result<DeepLink,
  LinkError>` dans `nyris-runtime` : `nyris://open?project=…&workspace=…&file=…&line=…`, `nyris://settings?page=…&q=…`,
  `nyris://prompt?…` (brouillon prérempli, jamais envoyé ; *grammaire et limites de J11e, `prompt_link::parse`, réutilisées
  telles quelles : `DeepLink::Prompt(PromptLink)` ; réconciliation du 2026-12-28*). Les formes de J11 et J13 (`pair`,
  `connect`, `bot`) s'ajoutent par leur jalon ou par J14k. Ruling: **un lien ne fait que naviguer ou préremplir ; toute
  action reste un clic de l'humain dans l'app** — pourquoi : un lien vient d'une page web ou d'un message, texte non
  fiable — coût si faux : aucun. Paramètre inconnu ignoré ; chemin hors des projets connus refusé (« Ce lien vise un
  dossier inconnu ») ; 8 Kio au plus.
- **« Ouvrir dans »** (l. 796) : la liste des éditeurs et apps de J9 devient réglable : cocher les apps proposées
  (détectées par identifiant de paquet sous macOS, registre sous Windows, `.desktop` sous Linux : VS Code, Cursor, Zed,
  JetBrains, Xcode, Sublime, Finder ou Explorateur, Terminal, iTerm, Ghostty, Warp…), ordre, app par défaut du bouton ;
  ajout d'une app par son chemin. Liste d'Orca (`external-editors`) reprise et créditée.
- **Désinstallation** (l. 806) : « Désinstaller Nyris… » (menu de l'app ; `nyris uninstall [--plan] [--yes]`, geste
  humain) montre un plan puis l'applique, étape par étape, une étape en échec rapportée sans arrêter les autres (forme
  d'Orca) : hooks et entrées marqués « Nyris » dans les configurations d'agents (J6b), jamais une entrée non marquée ni
  celles d'Orca ; skills et serveurs MCP posés par les transactions de J8 ; lien `nyris` du `PATH` ; service utilisateur
  (launchd, systemd, tâche planifiée) ; entrées du coffre de Nyris ; schéma `nyris` et associations ; processus (app,
  démon, pty-host : terminaux fermés, dit dans le plan) ; **données** gardées par défaut, « Supprimer aussi mes
  données » (case non cochée, `NYRIS_HOME` entier, confirmé en tapant le nom du dossier) ; enfin macOS met `Nyris.app` à
  la corbeille, Windows lance le désinstallateur NSIS, Linux dit la commande du gestionnaire de paquets ou supprime
  l'AppImage. Les éléments des jalons J10 à J13 (hôtes distants, écoutes) s'ajoutent au plan par J14k.
- **Accueil** (l. 795) — Ruling: **une liste « Pour commencer » au premier lancement, en bas de la barre de gauche, pas de
  visite en surimpression** — pourquoi : l'architecture §19 bis ouvre l'app sur le dernier état ; les visites guidées
  sont du bruit pour un utilisateur clavier — coût si faux : une découverte plus lente. Éléments, chacun faisable ou
  ignorable : importer depuis Orca (si présent), ajouter un projet, agents détectés (J6a), autoriser les notifications,
  installer `nyris` dans le `PATH`, choisir le thème, mode de mise à jour. **Astuces contextuelles** : une ligne dans les
  états vides et sous les champs concernés (« ⌘J saute à n'importe quel espace »), jamais une bulle ; « Ne plus montrer
  les astuces » dans Général. **Nouveautés** (« feature wall ») : après une mise à jour, les notes de la publication
  s'ouvrent une fois dans un onglet non focalisé ; réglage « Ne plus ouvrir ».
- **« À propos »** (J4 §8) : versions de l'app, du démon, du pty-host, de la CLI, du protocole ; canal, date, signature ;
  « Copier les informations » (nettoyées) ; licence MIT, notices, lien du dépôt ; ligne de l'étoile.
- **Proxy et autorités** (l. 799) : page Réseau : `network.proxy` = `système` (défaut : macOS `SCDynamicStoreCopyProxies`,
  Windows `WinHttpGetIEProxyConfigForCurrentUser`, Linux variables `HTTPS_PROXY` et `NO_PROXY` de l'environnement de
  connexion), `aucun`, `manuel` (adresse, exceptions), `PAC` (URL du fichier PAC) ; Ruling: **PAC évalué par l'OS, jamais
  par Nyris** — pourquoi : évaluer un PAC exige un moteur JavaScript (anti-objectif) ; macOS
  (`CFNetworkCopyProxiesForAutoConfigurationScript`) et Windows (`WinHttpGetProxyForUrl`) le font, sous Linux un PAC est
  refusé avec la raison (« utilisez un proxy manuel ») — coût si faux : un PAC Linux non suivi. Identifiants du proxy :
  au coffre (`proxy/<hôte>`), passés à `curl` par stdin ; **autorités** ajoutées : fichiers PEM choisis, copiés dans
  `<NYRIS_HOME>/network/ca/`, réunis en un paquet passé par `--cacert` en plus des autorités du système, et donnés aux
  enfants (§3.3) ; « Tester » fait un `HEAD` de l'usage `update`.
- **Miroir de Node et Node géré** (l. 800) : **remplacé** (§11.3) ; **Bun** (l. 801) : **sans objet**.
- **Politique gérée** (l. 807, 825) : lue par J14a (§5.2) ; J14h l'applique aux mises à jour (mode, canaux), aux agents
  (`agents.allowed`, `permission_modes` : un agent hors liste n'est pas lancé, un mode de permission hors liste est
  remplacé par le plus strict admis) et documente les clés.
- **Profils d'activité de fond** (l. 826) : `power.profile` `performances` | `équilibré` (défaut) | `économie` ; sur
  batterie ou en mode économie d'énergie (macOS `NSProcessInfo.isLowPowerModeEnabled` et `IOPSCopyPowerSourcesInfo`,
  Windows `GetSystemPowerStatus`, Linux `/sys/class/power_supply`), Équilibré double les intervalles de scrutation du
  démon (statut git, forges, usages) et Économie les quadruple ; une tâche planifiée n'est jamais sautée, seulement les
  scrutations ; `power.state` dans `MachineState`.
- **Veille** (l. 820 ; J6 §5) : macOS garde `caffeinate` de J6c (assertion de veille) ; Linux : `systemd-inhibit
  --what=idle:sleep --mode=block` tenu par le démon tant qu'un agent travaille, plus, si l'utilisateur coche « Même
  capot fermé », `handle-lid-switch` (désactivé par défaut, dit dans l'élément « Éveillé ») ; Windows :
  `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)` depuis un fil dédié du démon. Mêmes délais que J6c.
- **Protocole** : `LifecycleOp` (Request 401 → `MachineState`, Response 188) : `CliPathStatus`, `CliPathInstall` (geste
  humain), `UninstallPlan`, `UninstallApply` (geste humain), `OpenInApps`, `OpenInSet`, `PowerStatus` ; AppCommand 40
  `OpenTarget { paths[], url }`.

### 5.15 Langues et correcteur (J14i ; l. 788, 794 ; J7 §8 ; J8 §8 ; J9 §8)

- **Catalogues** : `rust-i18n` (au lock par gpui-kit) ; fichiers `locales/<code>.yml` par crate d'interface (`nyris-app`,
  `nyris-ui`, `nyris-cli`) ; clés stables (`settings.updates.mode.notify`) ; le **français est la langue source**
  (l'interface l'est depuis J1). Langue : réglage `general.language` (`système` par défaut : celle du système si elle est
  servie, sinon l'anglais). Pluriels par les règles CLDR du catalogue ; dates et nombres au format de la langue.
- **Extraction** : J14i passe sur toutes les chaînes d'interface de l'app et les messages humains de la CLI (langue par
  `LANG` / `LC_MESSAGES`, puis le réglage) ; les erreurs du démon portent un **code** et des arguments, traduits par le
  client (J8 décision 4 garde le code stable). Ruling: **le démon ne traduit pas ; il rend des codes** — pourquoi : un
  démon sert des clients de langues différentes (téléphone, CLI) — coût si faux : aucun.
- **Contrôles** : chaque clé de `fr.yml` existe dans `en.yml` et inversement (`catalogs_have_same_keys`) ; aucune chaîne
  littérale d'interface hors catalogue (`no_literal_ui_strings` : analyse par `syn` des appels de `nyris-ui` et de
  gpui-kit qui prennent un libellé, liste close des fonctions arrêtée au plan) ; un **pseudo-langage** (`+40 %` de
  longueur, accents) passe la suite d'interface pour trouver les coupures.
- **Les neuf autres langues d'Orca** (l. 794 : zh-Hans, zh-Hant, ko, ja, es, pt-BR, ru, tr, de) — Ruling: **dans la v1,
  traduites depuis le français et l'anglais par un agent, relues par une seconde passe d'agent qui compare sens et
  longueur, marquées « traduction relue par machine » dans Général, corrections bienvenues (`CONTRIBUTING.md`)** —
  pourquoi : « aucune fonction en moins » l'emporte sur l'architecture §18 (« les 11 langues ne bloquent pas la sortie »)
  ; une langue présente et perfectible sert mieux qu'une absente — coût si faux : des tournures maladroites, corrigeables
  par paquet de langue sans publication.
- **Paquets de langue** (J8 §8, `languagePacks`) : contribution des plugins au profil `data` de J8e : un dossier
  `locales/<code>.yml` ; une langue absente du cœur devient choisissable ; une clé manquante retombe sur l'anglais ;
  une clé inconnue est ignorée et listée dans le journal.
- **Correcteur** (J7 §8 l. 368, J9 §8 l. 520) : le trait `SpellChecker` de gpui-kit (gpui-base) reçoit trois mises en
  œuvre — macOS `NSSpellChecker` (`objc2-app-kit`), Windows `ISpellCheckerFactory` (crate `windows`), Linux `spellbook`
  avec les dictionnaires Hunspell déjà installés (`/usr/share/hunspell`, `/usr/share/myspell`) ; aucun dictionnaire
  livré. Langues : celles du système, plus un choix par champ ; actif dans le composer, les messages de commit et
  l'éditeur Markdown ; jamais dans le terminal ni dans le code (commentaires et chaînes : réglage désactivé par défaut,
  J14l). Désactivable.

### 5.16 Windows, WSL et shells (J14j ; l. 779–781 ; J2 §8 ; J6 §5, §8)

- **Chemins collés selon le vrai shell** (l. 781 ; J2 §8) : `TerminalInfo` 68 `shell_kind` (`posix`, `fish`, `pwsh`,
  `cmd`, `nushell`, `unknown`), déduit par le démon du programme lancé (nom de l'exécutable, `wsl.exe` → `posix`) puis,
  quand J6a le connaît, du processus au premier plan ; capacité `terminal.shell_kind.v1`. L'app cite un chemin glissé ou
  collé selon ce genre (fonction pure `quote::for_shell(path, kind)` dans `nyris-runtime/src/quote.rs`, qui existe déjà
  pour l'OS) : `pwsh` → `'…'` avec `'` doublé ; `cmd` → `"…"` et refus de `%`, `!`, `^`, `"` (règle de J2c1) ; `fish` →
  `'…'` avec `\'` et `\\` ; `nushell` → `` `…` `` (refus d'un `` ` ``). Réglage `terminal.paste_quoting` `shell`
  (défaut) | `os`.
- **Mode administrateur** (l. 779 ; J2 §8) — Ruling: **une fenêtre élevée séparée, lancée par le démon en intégrité
  moyenne et jamais pilotée par lui** — pourquoi : un tube que le démon en intégrité moyenne pourrait écrire laisserait
  tout processus de l'utilisateur taper dans un shell administrateur (contournement d'UAC par construction) — coût si
  faux : pas d'onglet administrateur dans la fenêtre principale (Windows Terminal refuse aussi de mêler les deux).
  « Nouveau terminal administrateur » (menu, palette ; jamais depuis la CLI d'un agent) lance par `ShellExecuteExW` avec
  `runas` (invite UAC) `nyris-elevate.exe`, petit binaire signé avec le reste, qui ouvre **sa propre fenêtre** avec un
  ConPTY et le shell choisi : aucun tube vers le démon, aucun agent, aucun relais vers le téléphone ; bandeau
  d'erreur « Administrateur » permanent en haut. La spec l'écrit : **le mode administrateur n'est pas une frontière de
  sécurité** contre un code qui tourne déjà sous l'utilisateur (les fichiers élevés vivent sous `%LOCALAPPDATA%`) ; au
  chemin B, la fenêtre dit en plus que le lanceur n'est pas signé. La ligne demande « un second pty-host élevé » : la
  fenêtre de `nyris-elevate.exe` **est** ce second hôte élevé, réduit à un terminal (§11.1).
- **ConPTY de repli** (l. 780) : réglage `terminal.conpty` `système` (défaut) | `livré` ; « livré » fait charger au
  pty-host `conpty\conpty.dll` (qui lance `OpenConsole.exe`) par `LoadLibraryExW` avec `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR`
  au lieu des fonctions de `kernel32` ; proposé d'office sous Windows 10 avant 22H2 (`RtlGetVersion`). Le pty-host lit
  le réglage au lancement d'un terminal (champ de `TerminalCreate` côté pty-host, `pty_host.proto`, message neuf de
  J14j dans sa section) ; la DLL absente → repli sur le système et avis dans le terminal.
- **Hooks d'agents sous Windows** (J6b : « Hooks sous Windows : J14 ») : les commandes de hook sont écrites dans les
  formes que Claude et Codex acceptent sous Windows (chemin de `bin\nyris.exe` cité pour `cmd`) ; le refus
  `UNSUPPORTED` de J6b est retiré et les tests de J6b passent en CI Windows.
- **Notifications Windows** (J6c) : toasts WinRT (`ToastNotificationManager`, crate `windows`) liés à l'AppUserModelID
  posé par l'installateur ; clic → argument d'activation qui ouvre l'espace (AppCommand 40) ; badge de la barre des
  tâches (agents qui ont besoin de vous) par `ITaskbarList3::SetOverlayIcon`. Hors installateur (binaire nu), avis
  unique « Notifications Windows : installez Nyris », comme le toast de J6c sous macOS.
- **WSL** (§4.8 ; J6 §8 l. 256, 270) *(réconciliation du 2026-12-28 : liste, démarrage, arrêt, agents, Codex, git et
  hooks dans une distribution sont servis par J11g, spec J11 §5.24 ; pas de `WslOp`, Request 402 `reserved`, pas de
  `MachineState.wsl`)* : J14j ajoute `wsl_host_action { register_cli }` (geste humain). Dans une distribution :
  - **CLI** (l. 805 « WSL CLI registration ») : `register_cli` écrit `~/.local/bin/nyris`, un lien vers la commande
    `nyris` du démon invité posé par J11g (`~/.nyris/bin/nyris`), et l'ajoute au `PATH` par `~/.profile` (ligne marquée
    « Nyris », retirée par la désinstallation) ; distribution sans démon invité → refus « Ajoutez d'abord cette
    distribution (Machines > WSL) » ;
  - **agents** *(servis par le démon invité de J11g ; ce qui suit est remplacé)* : la détection de J6a tourne aussi dans chaque distribution en marche (`wsl.exe -d <distro> --exec sh -lc
    'command -v claude codex …'`) ; le catalogue montre « Claude (Ubuntu) » ; le lancement passe par le shell WSL de
    J2c2 ; les hooks posés dans `~/.claude/settings.json` **de la distribution** appellent `nyris hook` (le script
    ci-dessus), qui atteint le démon Windows par `nyris.exe` ;
  - **Codex sous WSL** (J6 §8 l. 270, « enveloppe de Codex » ; *servi par le démon invité de J11g*) : `CODEX_HOME` de la distribution (chemin Linux), le verrou
    de J6d pris côté Windows par le chemin `\\wsl.localhost\<distro>\…` ;
  - les projets ajoutés par `\\wsl.localhost\<distro>\…` gardent ce chemin ; git y tourne par `wsl.exe -d <distro> --cd
    <chemin linux> git …` quand le dépôt est dans la distribution (bien plus rapide que git Windows sur le partage 9P) ;
    Ruling: **git d'un dépôt WSL exécuté dans la distribution** — pourquoi : git Windows sur `\\wsl.localhost` est lent et
    se trompe sur les droits — coût si faux : un chemin d'exécution de plus à maintenir dans `scm/exec.rs`.
  - Les parties de WSL qui relèvent des hôtes distants (démon dans la distribution, relais vers le téléphone) restent à
    J11 ; J14k les rattache si J11 les a laissées.

### 5.17 Dette et reports (J14k)

J14k fait deux choses :

**A. Le registre des reports.** `docs/superpowers/j14-reports.md` liste **chaque** report « → J14 » : origine (fichier,
ligne), texte, plan de J14 qui le porte, tâche, état. Il est construit en tâche 1 par recherche (`grep -n "J14"` dans
`docs/features.md`, `docs/superpowers/specs/*.md`, `docs/superpowers/plans/*.md`, hors fichiers de J14) et comparé au
§11 de cette spec ; un report trouvé et non placé fait échouer la tâche jusqu'à ce qu'il le soit. **Reports de J10 à
J13** : leurs specs, écrites en parallèle, enverront ici leurs reports ; J14k les ajoute au registre et les place : dans
un plan existant de J14 s'ils en relèvent (une tâche de plus à ce plan, par amendement), sinon dans J14k lui-même, avec
la réserve de numéros 411–419 et les sous-opérations des domaines existants. Ruling: **une réserve de 9 requêtes pour
les reports à venir, aucune réponse ni événement réservés (les réponses de domaine ont des `oneof` extensibles)** —
pourquoi : on ne sait pas combien de reports viendront ; les `oneof` internes suffisent pour les résultats — coût si
faux : une réserve trop courte, signalée par l'amendement qui la dépasse (il s'arrête, règle des tables).
*(Réconciliation du 2026-12-28.)* Les reports connus sont une vingtaine (J10 §11 : l. 133, 220, 228, 240, 478, 554,
555 ; J12 §8 : Jupyter, navigateur par défaut sous Windows, verrou de journal, cookies Firefox et Safari ; J13 §8 : aide
iMessage signée, repli scellé du coffre Linux, événements GitHub, QR de Lark) : 9 requêtes ne suffisent que parce que la
plupart deviennent des variantes des `oneof` de leur domaine ; J14k3 T8 range chacun et ouvre `j14k4` s'il faut plus.

**B. Les petits reports de J1 à J9 qu'aucun autre plan ne porte** :
- **Organisation de la barre** (J3 §8, l. 148) : sources de worktrees personnalisées (`projects.worktree_sources`,
  dossiers où chercher des worktrees externes) et défaut global de visibilité des externes (`projects.external_default`
  `visible` | `masqué`) ; page Projets.
- **Détecteurs de setup** (J3 §8) : invites d'import des scripts de Superset, Codex, cmux, Cursor, Capy, Copilot et
  devcontainer, forme de `setup-script-imports` d'Orca (déjà suivie pour Conductor par J3c) ; un détecteur par fichier
  dans `crates/nyris-daemon/src/projects/detectors/`.
- **Emoji** (J3 §8) : menu `:shortcode:` dans les champs de nom (table emojibase, MIT) ; un emoji dans un nom d'espace
  devient des mots dans la branche (`🐛 fix` → `bug-fix`), table de mots dans `naming.rs`.
- **Préréglages sparse** (J5 §8, l. 136, 141) : `ProjectSettings` 64 `sparse_presets` (`repeated SparsePreset { name,
  dirs[] }`), `ProjectSettingsSet` 53 ; `WorkspaceCreate` 63 `sparse_preset` ; à la création, `git sparse-checkout set
  --cone -- <dirs>` après `worktree add --no-checkout` puis `checkout` ; choix des dossiers par l'arbre du dépôt
  (`git ls-tree -d`, profondeur 3) dans « Nouvel espace ».
- **Balayage à deux doigts** (J4 §8, l. 187) : macOS, moniteur local d'événements `NSEventTypeSwipe` et phases de
  défilement (`objc2-app-kit`) si gpui ne les donne toujours pas, branché sur l'historique des espaces de J4d.
- **Règles d'état locales** (J6 §8 l. 260) : `<NYRIS_HOME>/agent-state-rules.json` surcharge les règles intégrées de
  J6a (même schéma ; une règle locale ne peut qu'ajouter des motifs ou restreindre ; erreurs montrées page Agents).
- **Synchronisation du thème de Claude Code** (J6 §8 l. 267 ; Orca `claudeCodeThemeSync`) : désactivée par défaut ;
  active, Nyris écrit `light`/`dark` dans la configuration de Claude au changement de thème, entrée marquée « Nyris »,
  valeur d'origine gardée et rendue à la désactivation.
- **Sons** (J6 §5, §8 l. 337) : son par catégorie (agent fini, besoin de vous, vérification échouée) joué par l'API du
  système (`NSSound`, `PlaySoundW`, `canberra-gtk-play` s'il existe) pendant que la notification reste muette ; sons
  livrés et sons de l'utilisateur (WAV, AIFF, 2 s au plus).
- **Badge du lanceur Linux** (J6 §5, l. 340) : `com.canonical.Unity.LauncherEntry` par `zbus`.
- **Icône de barre des menus et réduction** (J6 §8, l. 341) : macOS `NSStatusItem`, Windows `Shell_NotifyIconW`, Linux
  StatusNotifierItem par `zbus` ; nombre d'agents qui ont besoin de vous, menu (espaces en attente, « Ouvrir Nyris »,
  « Tout mettre en sourdine ») ; « Réduire dans la barre des menus ».
- **Avis de performance** (J6 §8, l. 347) : bandeaux « 12 onglets inactifs gardent 2,1 Gio — Libérer » (stationnement
  de J4), « Disque presque plein (3 Gio) — Voir l'espace des worktrees » (J5e).
- **Gestionnaire de ressources** (J6 §8, l. 348) : la page Ressources de J4d gagne processeur et mémoire par espace,
  terminal et agent (arbre des processus du pty-host), tri, « Arrêter » (geste humain, confirmé), et les gestes de
  §5.6 (redémarrer le démon, les terminaux).
- **Animal** (J6 §8, l. 346) : petit personnage animé dans un coin, qui réagit à l'état des agents (repos, travail,
  besoin de vous, fini) ; feuilles de sprites livrées ou importées (PNG, 512 Kio au plus) ; désactivé par défaut ;
  respecte « réduire les animations » ; ignoré par les lecteurs d'écran.
- **`.editorconfig`** (J9 §8) : `charset` (encodage d'écriture de J9a) et `trim_trailing_whitespace` à l'enregistrement.
- **Sélection multiple dans l'explorateur** (J9 décision 26) : ⇧-clic, ⌘-clic (Ctrl-clic hors macOS), actions de groupe
  (supprimer, déplacer, glisser vers un agent).
- **Copie de conversation et historique partagé de Codex** (J6 §8 l. 320, J7 §8 l. 269) : « Continuer avec <compte> »
  copie la transcription dans le dossier du compte cible (format de Codex inchangé) puis reprend ; bascule automatique
  (l. 321) désactivée par défaut.
- **État d'un profil** (J8 §8, `profile state`) : `ProfileStateOp` (Request 403 → `MachineState.profile`) : `Export {
  path }` écrit une archive (`zip` : réglages, raccourcis, thèmes, commandes rapides, statuts, liste des projets ; ni
  secrets ni journaux), `Import { path, dry_run }` la relit en aperçu puis l'applique (geste humain),
  `Snapshots {}` liste les copies de base (`VACUUM INTO` quotidien gardé 7 jours, plus celles des mises à jour),
  `Rollback { snapshot }` (geste humain) ; `nyris profile state export|import|snapshots|rollback`.
- **Catalogues d'entreprise** (J8 §5.12) : la politique gérée (§5.2) fixe les catalogues de skills et de MCP admis ;
  J14k les applique dans les vues de J8c et J8d (« Imposé par votre organisation »).
- **Index de recherche des sessions** (J7 §5) : le banc de J7f est rejoué ; Ruling: **pas d'index tant que la recherche
  reste sous 3 s sur 1 Gio de transcriptions** — pourquoi : J7 l'a voulu ainsi — coût si faux : une recherche lente,
  rattrapée par une ligne ouverte.

### 5.18 Éditeur et git avancés (J14l ; J9 §8, décisions 5 et 26 ; J5 §8)

- **Serveurs de langage** (J9 décision 5) : client LSP dans le démon (les serveurs sont des enfants durables du démon),
  JSON-RPC à en-têtes `Content-Length` sur stdio, types de `lsp-types` 0.97 ; un serveur par (espace, langage), démarré à
  l'ouverture du premier fichier du langage, arrêté 10 min après le dernier, redémarré 3 fois par 5 min au plus puis
  « Serveur de langage arrêté — Relancer ». Serveurs **détectés** dans le `PATH` de l'environnement de connexion (J2),
  jamais téléchargés : `rust-analyzer`, `typescript-language-server`, `pyright-langserver`, `gopls`, `clangd`,
  `sourcekit-lsp`, `lua-language-server`, `yaml-language-server`, `vscode-json-language-server` ; réglage
  `editor.lsp.<langage>.command` pour un autre ; dans un dépôt non approuvé (J5), aucun serveur (un serveur exécute du
  code du dépôt). `LspOp` (Request 405 → `ExtrasResult.lsp`) : `Hover`, `Complete`, `Definition`, `References`,
  `Rename` (aperçu puis application par l'éditeur), `Format` ; `LspDiagnostics` (Event 68) poussé par fichier ouvert.
  L'éditeur : soulignés (couleurs d'erreur et d'avertissement des jetons, jamais l'ambre), survol, liste de complétion,
  F12, ⇧F12, F2, panneau Problèmes par espace.
- **Mode Vim** (J9 §8) : modal (normal, insertion, visuel caractère et ligne ; mouvements ; opérateurs `d c y > <` ;
  objets de texte courants ; registres sans nom et `"+` ; `.` ; recherche `/ ? n N` ; `:w :q :s` limités) ; désactivé
  par défaut ; ⌘ garde les raccourcis de l'app ; hors macOS, `Ctrl-W/V/R/D/U/O` vont à Vim sauf une liste réservée de
  l'app. Le comportement vient de Vim lui-même (aucun code repris).
- **Minimap** (J9 §8) : désactivée par défaut (Orca) ; blocs de couleur des lignes (pas de texte), zone visible
  déplaçable.
- **Markdown riche** (J9 §8 et décision 26) : mode « Riche » à côté d'Aperçu et Source, sur le `TextView` de gpui-kit :
  édition sur place des titres, listes, citations, encadrés, tableaux à la souris (ligne et colonne), menu `/`, liens
  `[[` vers les fichiers de l'espace, front matter en panneau ; le Markdown écrit reste celui de la source (aller-retour
  testé sur des goldens) ; notes de revue de J9 gardées.
- **Remplacer dans tous les fichiers** (J9 §8) : `TextReplace { search_id, replacement, files[], expected_bases[] }`
  (Request 406) : dans la recherche de J9c, « Remplacer » avec aperçu par fichier et cases, puis « Tout remplacer » en
  opération longue annulable ; un fichier changé sur le disque entre l'aperçu et l'écriture (base différente) est sauté
  et listé ; écritures par la `WriteGate` de J3 et la garde de J9a.
- **Rebase interactif** (J5, J9 §8) : `RebaseOp` (Request 407) : `Plan { workspace_id, onto }` → liste des commits ;
  `Run { workspace_id, onto, todo[] }` : éditeur de liste (choisir, reformuler, fusionner, écraser, supprimer,
  réordonner au glisser) qui écrit `git-rebase-todo` puis lance `git rebase -i` avec un `GIT_SEQUENCE_EDITOR` qui copie
  ce fichier (le binaire `nyris`, sous-commande cachée, jamais un script shell) ; arrêts sur conflit repris par la vue de
  conflits de J5 ; capacité `git.rebase.v1`.
- **Indexation par ligne** (J9 §8) : `GitStage` 46 `LineSelection lines` (`{ path, old_lines[], new_lines[] }`) : dans le
  diff de J5b, sélection de lignes → « Indexer les lignes » / « Retirer » par un patch partiel construit par le démon et
  appliqué par `git apply --cached --unidiff-zero` ; refusé sur un fichier binaire ou en conflit.

### 5.19 Autres agents, comptes et voix (J14m ; J6 §2, §8 ; J7 §8 ; J8 §8)

- **Principe** : le catalogue de J6a lance déjà tous les agents (OSC 7501, titre, processus). J14m ajoute, agent par
  agent, ce qu'Orca a dans ses intégrations, dans l'ordre de l'usage public (Gemini, OpenCode, omp, Cursor, Copilot, Grok,
  Droid, Kiro, Amp, puis les autres), en **lots d'environ sept agents** : hooks d'état (forme de J6b : entrées marquées
  « Nyris », retrait propre), transcriptions et reprise (`--resume` de chaque CLI), modèles et effort, racines de skills
  et racines MCP (J8 décision 9 : les racines des 40 autres agents d'Orca), ACP et ses dialectes (Orca `acp-dialects/`,
  J7e), extension d'omp (J6b), Pi RPC (`omp --mode rpc`) par le pair JSON-lines de J7a, bascule ⌘⇧J des agents ACP (J7f).
  Chaque agent passe par sa fixture de sortie, comme J6 et J7 ; un agent sans compte disponible est livré sur fixture
  publique et marqué « non vérifié en réel » dans `docs/features.md`.
- **Sessions des autres agents** (J6e) : panneau Sessions, recherche plein texte, passage d'une session à un autre agent
  pour chaque agent ajouté.
- **Usages et comptes** (J6 §8 l. 310, 313–318, 322) : chaque usage `[undocumented]` d'Orca (Cursor, Grok, Antigravity,
  Copilot, ZCode, OpenCode Go) est fait (architecture §18), avec « Usage indisponible » quand le point d'accès casse ;
  jetons lus là où la CLI de l'agent les range, avec l'accord affiché une fois ; appels par `net` (usage `usage`).
  Comptes Antigravity comme ceux de J6d. **Usage OAuth de Claude** (l. 311) : le démon lit l'élément de trousseau de
  Claude Code (accord du système ; gardé au chemin A, redemandé après chaque mise à jour au chemin B) et appelle le point
  d'usage OAuth ; repli sur le `statusLine` de J6d.
- **Statistiques** (l. 326, 327, 329, 330) : OpenCode et Muse dans la vue `stats` de J6d ; carte d'usage à partager
  (image PNG rendue par GPUI hors écran : période, coût, jetons, agents ; aucun chemin), copiée ou enregistrée ; sessions
  par jour et PR ouvertes ou fusionnées depuis un espace.
- **Sources de quotas de T3Code** (l. 352, 353, 355) : une source HTTP déclarée par l'humain (URL, chemin JSON des
  champs, jeton par `vault:`), table `usage_sources` ; Ruling: **une source sur la boucle locale (CLIProxyAPI) est admise
  seulement si l'humain la déclare telle, par exception nommée de `net`** — pourquoi : CLIProxyAPI tourne sur
  `127.0.0.1` ; la garde reste entière pour le reste — coût si faux : aucun. Quotas mis en commun : somme des comptes
  d'un même fournisseur dans l'élément Limites.
- **Mises à jour des CLI d'agents** (J6 §8 l. 261) : la page Agents montre la version installée et la dernière (lue par
  la commande de l'agent quand elle existe, sinon le registre npm ou Homebrew par `net`, usage `agent_registry`) ;
  « Mettre à jour » lance la commande de mise à jour de l'agent **dans un terminal visible** (geste humain) ; réglage
  « Me prévenir » (défaut) ou « Ne pas vérifier » (Orca `checkAgentCliUpdates`).
- **Magasins étrangers** (J7 §8 l. 394) : import en lecture seule des sessions d'autres outils, par copie instantanée de
  leur base SQLite (jamais d'ouverture directe), sources fermées listées au plan (celles d'Orca `foreign-sqlite-readers`).
- **Dictée** (J6 §8 l. 343–345 ; J8 §8 `speech`) — Ruling: **la dictée sur l'appareil tourne dans l'app, pas dans le
  démon** — pourquoi : l'accès au micro est accordé à l'app (TCC, identité du paquet) ; le texte n'a pas à traverser le
  démon — coût si faux : un client mobile ne peut pas dicter vers l'ordinateur. *(Réconciliation du 2026-12-28 : ce cas est
  couvert ; J11d pose `speech_transcribe` 281 et le point d'accroche `SpeechEngine`, et J14m4 (tâche 8b) y inscrit un
  moteur `sherpa-onnx` côté démon qui lit les modèles déjà téléchargés : `speech_transcribe` cesse de rendre
  `speech_unavailable` dès qu'un modèle est choisi.)* `sherpa-onnx` ≥ 2.0.0,
  familles de modèles d'Orca (Parakeet, Nemotron, Zipformer, SenseVoice, Whisper), téléchargées à la demande par le démon
  (`SpeechOp.ModelInstall`, usage `speech_models` de `net`, sommes épinglées dans un catalogue compilé) dans
  `<NYRIS_HOME>/speech/` ; micro par `cpal`, choix du micro, détection de voix (VAD Silero du même runtime), modes
  maintenir, bascule, automatique ; pastille de dictée dans le composer, l'éditeur et le terminal (texte inséré, jamais
  envoyé seul). **Transcription en ligne** et nettoyage du texte dicté par une IA, facultatifs et désactivés par
  défaut : point compatible OpenAI déclaré, clé au coffre (`speech/openai`), `POST` par `net` (usage `speech_online`) ;
  l'audio ne part que si l'humain l'a choisi. `SpeechOp` (Request 409) : `Models`, `ModelInstall`, `ModelRemove`,
  `TranscribeOnline { audio_path }`.
- **Lecture à voix haute** (J7 §8 l. 409) : synthèse du système (macOS `AVSpeechSynthesizer`, Windows `SpeechSynthesizer`
  de WinRT, Linux `spd-say`) ; surlignage mot à mot là où le système donne les limites de mots (macOS, Windows).
- `AgentsExtraOp` (Request 408 → `ExtrasResult.agents`) : `CliVersions`, `CliUpdate { agent }` (geste humain),
  `UsageSourceSet`, `UsageSourceRemove`, `UsageProbe`, `ForeignImport { source, dry_run }` ; `ExtrasChanged` (Event 69)
  quand une version neuve d'une CLI d'agent est vue.

### 5.20 Forges (J14n ; J5 §8 ; l. 220, 229–232, 241)

- **Forges branchables** (l. 241) : l'énumération interne de J5d devient un trait `Forge` (`crates/nyris-daemon/src/
  forge/provider.rs` : lister, détail, créer PR, vérifications, commentaires, éléments) ; GitHub et GitLab gardent `gh`
  et `glab` ; trois mises en œuvre neuves par `net` (usage `forge`, hôte du distant) et un jeton au coffre : **Bitbucket**
  Cloud (adresse e-mail et jeton d'API, ou jeton d'accès) et Data Center (l. 230), **Azure DevOps** (jeton personnel ;
  recherche du dépôt, création de PR ; l. 231), **Gitea et Forgejo** (même API ; création de PR et lecture ; l. 232).
  Détection par l'URL du distant ; « Connecter » demande le jeton (page d'aide de chaque forge ; portée minimale dite) ;
  `ForgeAccountOp` (Request 410 → `ExtrasResult.forge_accounts`) : `List`, `Add { provider, host, account, secret }`
  (le secret va au coffre dans la même opération, geste humain, app locale), `Remove`, `Test`, `Choose { project_id,
  account_id }` ; table `forge_accounts`.
- **Plusieurs comptes par hôte** (J5d) : `ForgeHost` 53 `repeated ForgeAccount accounts` ; choix du compte `gh` par dépôt
  (`gh auth token --user <compte>` lu par `gh` lui-même ; Nyris passe `GH_TOKEN` dans l'environnement du seul `gh`
  lancé) ; page Git > Hébergeurs.
- **Piles natives de GitHub** (J5 §8, l. 220 partie) : quand l'API des piles répond, la page de PR montre la pile et la
  file de fusion ; sinon la base empilée par la lignée de J3 reste.
- **Graphe des pipelines GitLab** (l. 229) : `Check` 48 `repeated string needs`, 49 `string job_key` ; jobs en colonnes
  par étape, `needs` en arêtes, dessinés par le composant de graphe de J5c.
- **Export de l'attribution** (J6e : « métadonnées du diff, Orca ») : « Exporter l'attribution » écrit les lignes écrites
  par agent d'un commit en notes git (`refs/notes/nyris-ai`), au format d'Orca, jamais poussées seules.

### 5.21 Passe UX, accessibilité, essais, site, publication (J14o ; l. 787, 789)

- **Passe UX** : chaque écran est parcouru avec deux grilles (états vides, chargement, erreur, confirmations, cohérence
  des dispositions, textes ; densité et clavier d'abord) ; `docs/ux-pass.md` liste écran, constat, correction, plan. Les
  corrections sont des retouches ; une fonction manquante découverte devient une ligne placée de `docs/features.md`.
- **Passe accessibilité ensuite** : navigation complète au clavier (Tab, flèches, Échap partout ; aucune action à la
  souris seule), rôles et libellés AccessKit sur chaque composant, contraste WCAG AA (test de J1 étendu à toutes les
  combinaisons de thème, d'accent, de densité et d'image de fond), cibles d'au moins 24 × 24 px (par `zoom::scaled`),
  réduction des animations du système respectée, essais avec VoiceOver (macOS), Narrateur et NVDA (Windows), Orca
  (GNOME).
- **Essais en machines virtuelles** (architecture §17) : macOS 14 et 15 sur compte neuf (`.dmg` au chemin A sans
  avertissement ; étapes du chemin B suivies à la lettre ; `nyris` dans le `PATH` ; mise à jour N → N+1 puis retour) ;
  Windows 11 (installation sans droits d'administrateur, SmartScreen, mise à jour, ConPTY livré, notifications, WSL) ;
  Ubuntu LTS et Fedora (`apt` et `dnf` depuis les dépôts signés, AppImage, Wayland et X11, presse-papiers dans les deux
  sens). Chaque essai écrit sa fiche dans `docs/release/vm-trials.md` ; **non vérifié** tant que le propriétaire ne l'a
  pas fait à la main (§9, vérification manuelle).
- **Dépôt public** (l. 789 : il l'est déjà, sous MIT) : `LICENSE`, `THIRD_PARTY_NOTICES.md`, `SECURITY.md` (signaler une
  faille ; empreintes des clés de publication, de secours et OpenPGP ; vérifier un téléchargement à la main),
  `CONTRIBUTING.md` (traductions comprises), modèles d'issue (dont celui de « Envoyer un avis »).
- **Site** : pages statiques générées depuis `docs/site/` (Markdown ; générateur sous MIT arrêté au plan) et publiées
  sur les Pages du dépôt par la CI ; aucune mesure d'audience, aucune ressource tierce. Contenu : accueil,
  téléchargements (lus dans le manifeste du canal Stable, sommes affichées, étapes du premier lancement selon le chemin),
  documentation, notes de publication, confidentialité.
- **Documentation** en français et en anglais : prise en main, migration depuis Orca, chaque page de l'app, raccourcis
  (générés depuis le registre de J1), CLI (générée depuis `clap`), protocole et capacités, configuration gérée, sécurité
  et modèle de menace, publier un thème, plugins, recettes.
- **`1.0.0-rc.1`** : quand J14a à J14i sont fusionnés et que le propriétaire a donné son feu vert (§13 Q8), la CI publie
  `v1.0.0-rc.1` sur RC (validation manuelle de l'environnement `release`). **`1.0.0`** : quand tous les plans de J14 sont
  fusionnés et que `docs/features.md` a chaque case de J14 cochée ou annotée « Reste après v1 » avec le renvoi au §11.4.

### 5.22 CLI

Formes de J8 (objets nus en `--json`, codes 0, 1, 2, 3, 124 ; « geste humain » = 3 depuis un agent) :
- `nyris settings get [<clé>]`, `nyris settings set <clé> <json>`, `nyris settings open [<page>] [--query <t>]`,
  `nyris policy show` (J14a) ;
- `nyris update status|check` (libres) ; `nyris update install [--local <app>]`, `nyris update rollback`, `nyris update
  channel <stable|rc|nightly>` (humain) ; `nyris daemon restart [--pty-host]` (`--pty-host` humain) (J14c) ;
- `nyris secret list|rm|test`, `nyris secret set <nom>` (commande de J13a étendue ; ouvre la saisie dans l'app), `nyris secret request <NOM> --reason
  <t>` (agents) (J14d) ;
- `nyris import orca [--dry-run] [--only <domaines>]`, `nyris import conductor [--dry-run] [--root <dossier>]` (humain
  hors `--dry-run`) (J14f) ;
- `nyris logs`, `nyris trace list|show|export`, `nyris diagnostics bundle <fichier>` (aperçu dans l'app, humain),
  `nyris doctor` complété : signature, `PATH`, coffre, mises à jour, politique (J14g) ;
- `nyris open <chemin|URL>`, `nyris uninstall [--plan] [--yes]` (humain), `nyris cli install` (humain) (J14h) ;
- `nyris wsl register <distro>` (J14j, ajouté à la commande `nyris wsl` de J11g) ; `nyris profile state export|import|snapshots|rollback` (J14k) ;
- `nyris agent cli-updates [--apply <agent>]`, `nyris speech models|install|remove` (J14m) ; `nyris forge accounts
  list|add|rm|test` (`add` ouvre la saisie du jeton dans l'app) (J14n).
Chaque sous-commande a son guide `crates/nyris-cli/guides/nyris-cli/<groupe>.md` (forme de J8b) et ses textes traduits
(J14i).

### 5.23 Données — migration `0019_j14.sql`

Une seule migration, écrite par J14a, avec toutes les tables de J14 (aucun secret, aucune valeur de secret) :

```sql
-- J14a : provenance des réglages importés (J14f la remplit).
CREATE TABLE settings_provenance (
  doc TEXT NOT NULL,                 -- 'settings' | 'keybindings'
  key TEXT NOT NULL,                 -- pointeur JSON
  source TEXT NOT NULL,              -- 'orca' | 'conductor' | 'profile'
  value_sha256 TEXT NOT NULL,
  imported_at INTEGER NOT NULL,
  PRIMARY KEY (doc, key));
-- J14c : mises à jour.
CREATE TABLE update_channels (
  channel TEXT PRIMARY KEY,          -- 'stable' | 'rc' | 'nightly'
  highest_published_at INTEGER NOT NULL DEFAULT 0,
  last_manifest_sha256 TEXT NOT NULL DEFAULT '',
  last_check_at INTEGER NOT NULL DEFAULT 0,
  last_error TEXT NOT NULL DEFAULT '');
CREATE TABLE update_skipped (version TEXT PRIMARY KEY, reason TEXT NOT NULL, at INTEGER NOT NULL);
CREATE TABLE update_downloads (
  version TEXT PRIMARY KEY, channel TEXT NOT NULL, artifact TEXT NOT NULL, path TEXT NOT NULL,
  size INTEGER NOT NULL, sha256 TEXT NOT NULL,
  state TEXT NOT NULL,               -- 'downloading' | 'verified' | 'prepared' | 'failed'
  bytes_done INTEGER NOT NULL DEFAULT 0, updated_at INTEGER NOT NULL);
-- J14d : coffre (noms seulement) : table de J10a (0015), rien à créer ni à modifier.
-- J14g : index des rapports (le texte reste en fichier).
CREATE TABLE crash_reports (
  id TEXT PRIMARY KEY, process TEXT NOT NULL,
  kind TEXT NOT NULL,                -- 'panic' | 'native' | 'hang' | 'safe_mode'
  version TEXT NOT NULL, at INTEGER NOT NULL, path TEXT NOT NULL,
  seen INTEGER NOT NULL DEFAULT 0, dismissed INTEGER NOT NULL DEFAULT 0);
-- J14m : sources de quotas déclarées.
CREATE TABLE usage_sources (
  id TEXT PRIMARY KEY, provider TEXT NOT NULL, url TEXT NOT NULL, fields_json TEXT NOT NULL,
  vault_ref TEXT NOT NULL DEFAULT '', loopback INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL);
-- J14n : comptes des forges et choix par projet.
CREATE TABLE forge_accounts (
  id TEXT PRIMARY KEY, provider TEXT NOT NULL, host TEXT NOT NULL, account TEXT NOT NULL,
  vault_ref TEXT NOT NULL DEFAULT '', created_at INTEGER NOT NULL, UNIQUE (provider, host, account));
CREATE TABLE forge_project_account (
  project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
  account_id TEXT NOT NULL REFERENCES forge_accounts(id) ON DELETE CASCADE);
```

Hors base : `update/pending.json` (lu avant l'ouverture de la base), `crashes/`, `traces/`, `appearance/`,
`network/ca/`, `speech/`, `agent-state-rules.json`. Les réglages sont dans `settings.json` (clés §5.6, §5.10, §5.14,
§5.16, §5.17) ; les variables de projet dans la table de réglages de projet de J3 (sérialisées comme ses autres champs).
Ruling: **toutes les tables de J14 dans `0019`, même celles des plans de parité** — pourquoi : consigne du coordinateur
(une migration par jalon) ; une table vide ne coûte rien — coût si faux : une table à retoucher par un plan, ce qui
exige une migration `0020` hors bloc (interdit) : le plan s'arrête et le signale.

### 5.24 Protocole

| Numéro | Nom (`daemon.proto`) | Message (fichier) | Plan |
|---|---|---|---|
| Request 390 | `settings_get` | `SettingsGet { SettingsDocKind doc = 1; }` (`settings.proto`) | J14a |
| Request 391 | `settings_patch` | `SettingsPatch { doc = 1; repeated PatchOp ops = 2; optional uint64 expected_revision = 3; }` | J14a |
| Request 392 | `settings_registry_get` | `SettingsRegistryGet {}` | J14a |
| Request 393 | `policy_get` | `PolicyGet {}` | J14a |
| Request 394 | `install_info_get` | `InstallInfoGet {}` (`update.proto`) | J14b |
| Request 395 | `update_op` | `UpdateOp { oneof op { Status, Check, Download, Apply, Rollback, SetChannel, MarkOk, InstallLocal } }` | J14c |
| Request 396 | `daemon_restart` | `DaemonRestart { bool pty_host = 1; }` | J14c |
| Request 397 | `reserved` (réconciliation du 2026-12-28) | les opérations de J14d sont des variantes de `SecretOp` 362 (J13a) | — |
| Request 398 | `theme_catalog_op` | `ThemeCatalogOp { oneof op { Search, Import, ExportPlugin } }` | J14e |
| Request 399 | `import_conductor` | `ImportConductor { bool dry_run = 1; string root = 2; }` | J14f |
| Request 400 | `diag_op` | `DiagOp { oneof op { CrashList, CrashGet, CrashDismiss, TraceList, TraceGet, BundlePreview, BundleWrite } }` | J14g |
| Request 401 | `lifecycle_op` | `LifecycleOp { oneof op { CliPathStatus, CliPathInstall, UninstallPlan, UninstallApply, OpenInApps, OpenInSet, PowerStatus } }` | J14h |
| Request 402 | `reserved` (réconciliation du 2026-12-28) | WSL est servi par J11g ; `register_cli` est une variante de `wsl_host_action` 301 | — |
| Request 403 | `profile_state_op` | `ProfileStateOp { oneof op { Export, Import, Snapshots, Rollback } }` | J14k |
| Request 404 | réserve J14k | — | J14k |
| Request 405 | `lsp_op` | `LspOp { oneof op { Open, Close, Hover, Complete, Definition, References, Rename, Format } }` | J14l |
| Request 406 | `text_replace` | `TextReplace { … }` | J14l |
| Request 407 | `rebase_op` | `RebaseOp { oneof op { Plan, Run, Abort, Continue } }` | J14l |
| Request 408 | `agents_extra_op` | `AgentsExtraOp { oneof op { … } }` | J14m |
| Request 409 | `speech_op` | `SpeechOp { oneof op { Models, ModelInstall, ModelRemove, TranscribeOnline } }` | J14m |
| Request 410 | `forge_account_op` | `ForgeAccountOp { oneof op { List, Add, Remove, Test, Choose } }` | J14n |
| Request 411–419 | réserve | reports de J10 à J13 (§5.17) | J14k |
| Response 180 | `settings_doc` | `SettingsDoc` | J14a |
| Response 181 | `settings_registry` | `SettingsRegistry` | J14a |
| Response 182 | `policy` | `Policy` | J14a |
| Response 183 | `install_info` | `InstallInfo` | J14b |
| Response 184 | `update_state` | `UpdateState` | J14c |
| Response 185 | `reserved` (réconciliation du 2026-12-28) | état du coffre : variante de `SecretReply` 171 (J13a) | — |
| Response 186 | `theme_catalog` | `ThemeCatalog` | J14e |
| Response 187 | `diag_result` | `DiagResult { oneof … }` | J14g |
| Response 188 | `machine_state` | `MachineState { oneof { cli_path, uninstall_plan, open_in, power, profile } }` (10–19 libres : WSL est à J11g) | J14h, J14k |
| Response 189 | `extras_result` | `ExtrasResult { oneof { lsp, replace, rebase, agents, speech, forge_accounts } }` | J14l, J14m, J14n |
| Event 65 | `settings_changed` | `SettingsChanged { doc, revision, source }` | J14a |
| Event 66 | `update_changed` | `UpdateChanged { UpdateState state = 1; }` | J14c |
| Event 67 | `diag_changed` | `DiagChanged { string crash_id = 1; string kind = 2; }` | J14g |
| Event 68 | `lsp_diagnostics` | `LspDiagnostics { FileRef ref = 1; repeated Diagnostic items = 2; uint64 version = 3; }` | J14l |
| Event 69 | `extras_changed` | `ExtrasChanged { oneof { agent_cli_update, forge_account } }` (31–39 libres : WSL est à J11g) | J14m, J14n |
| AppCommand 40 | `open_target` | `OpenTarget { repeated string paths = 1; string url = 2; }` (`cli.proto`) | J14h |
| AppCommand 41 | `settings_open` | `SettingsOpen { string page = 1; string query = 2; string action = 3; }` | J14e |

`ImportConductor` répond par `OrcaImportReport` (15) ; `DaemonRestart`, `ProfileStateOp.Import` et `Rollback` par `ok`
ou `OperationStarted` (16) ; `TextReplace` et `RebaseOp.Run` par `OperationStarted` puis `OperationDone`. Champs ajoutés
aux messages partagés : §10.2. Tout ajout passe par les portées de J8a (`server.rs`, `match` exhaustif existant).

## 6. Budgets de performance

- Lancement à froid de l'app : toujours < 500 ms (architecture §2) ; lecture de `settings.json`, du marqueur de lancement
  et de `pending.json` : < 5 ms ensemble ; aucune requête au démon sur le chemin de la première image.
- `SettingsPatch` d'une clé : < 10 ms côté démon (relire, valider, écrire, `fsync`) ; `SettingsChanged` reçu par l'app
  < 30 ms après l'écriture.
- Recherche des réglages : < 4 ms par frappe pour 1 500 entrées (banc `settings_search_bench`, machine de référence).
- Vérification des mises à jour : 1 requête par 24 h (plus les nouveaux essais) ; manifeste ≤ 64 Kio en 10 s ; paquet ≤
  sa taille du manifeste et 400 Mio, en 30 min au plus ; vérification de la somme d'un paquet de 200 Mio < 2 s.
- Pose : app fermée → nouvelle app peinte en moins de 10 s sur la machine de référence ; reprise du pty-host sans
  perte (test de J2).
- Coffre : une lecture par appel qui en a besoin, cache de 60 s au plus dans le démon.
- Fil de garde des gels : un réveil toutes les 500 ms, aucune allocation en régime normal ; coût mesuré < 0,1 % d'un
  cœur.
- `scrub` : < 50 ms pour 1 Mio de texte.
- Serveurs de langage : survol et complétion affichés < 150 ms après la réponse du serveur ; diagnostics appliqués par
  fichier en < 5 ms pour 1 000 entrées.
- Budgets de charge utile du protocole (§5.13) : `proto/budgets.toml`, dépassement > 10 % = échec de CI.

## 7. Accessibilité

- Fenêtre Réglages : champ de recherche nommé (« Rechercher dans les réglages »), résultats annoncés avec leur nombre et
  leur position, chaque contrôle avec son libellé et sa description lus, « Géré par votre organisation » lu ; la
  navigation de gauche est une liste ; Tab parcourt les lignes dans l'ordre visuel.
- Pastille de mise à jour : annoncée une fois (« Mise à jour 1.2.0 prête »), atteignable au clavier, jamais seule porteuse
  du sens par la couleur (icône et texte).
- Assistant d'import, plan de désinstallation, aperçu du paquet de diagnostic : tableaux navigables, cases nommées.
- Bandeaux (plantage, sans échec, paquet remplacé, administrateur) : rôle d'alerte, lus à l'apparition, boutons au
  clavier.
- Mode Vim et Markdown riche : modes annoncés ; animal et image de fond ignorés par les lecteurs d'écran.
- Langues : la langue de l'interface est donnée à AccessKit (lecteur d'écran dans la bonne voix).
- Toute la passe du §5.21.

## 8. Sécurité

Modèle de menace : (1) un attaquant réseau ou un miroir qui sert une publication ; (2) un flux de CI compromis sur
`main` ; (3) un agent ou un code qui tourne sous l'utilisateur ; (4) un lien ou un message reçu ; (5) un contributeur
malveillant d'une pull request. Réponses :
- **Mises à jour signées et vérifiées** (1, 2) : manifeste signé par une clé de rôle (§5.3) ; Stable et RC seulement
  depuis l'environnement protégé à validation manuelle ; fraîcheur hebdomadaire ; somme et signature du système
  revérifiées juste avant la pose ; aucune redescente de signature ; pas de retour sans geste humain hors de la fenêtre
  de 15 min.
- **Clés hors dépôt** (2, 5) : clés privées seulement dans les secrets des environnements GitHub (`release`, `nightly`,
  `freshness`), exposées aux seules étapes de signature ; clé de secours et clé maîtresse OpenPGP hors ligne ; les pull
  requests n'ont aucun secret (`pull_request`, jamais `pull_request_target`) ; actions épinglées par SHA ; test de flux
  « aucun `echo` d'un secret ».
- **Jamais de secret dans les journaux ni le dépôt** : `scrub` sur tout ce qui sort ; valeurs du coffre jamais en base,
  réglage, journal, `argv` ni environnement de `curl` ; `Debug` des messages qui portent une valeur écrit `<secret>` ;
  test `no_secret_in_logs` (un secret posé, toutes les sorties de journal de la suite relues : absent).
- **Agent local** (3) : gestes humains pour tout ce qui pose ou défait (§3.2) ; la politique gérée n'est lue que d'un
  fichier non inscriptible par l'utilisateur ; `pending.json` ne peut provoquer qu'un retour vers la version gardée dans
  la fenêtre de 15 min ; le mode administrateur n'est pas une frontière (dit).
- **Liens** (4) : grammaire fermée, navigation seulement.
- **Réseau** : `https` seul, liste d'hôtes par usage revérifiée à chaque redirection ; adresses privées refusées sauf
  exception déclarée par l'humain.
- **Archives** (`.vsix`, profil importé) : chemins assainis, plafonds de taille, d'entrées et de taux de compression.
- **Sérieux des réponses** : `SECURITY.md` dit où signaler une faille et comment vérifier un téléchargement à la main.

## 9. Tests

Chaque plan nomme ses tests avec leurs assertions. Tests transverses que la spec impose :
- `release_verify_*` (`nyris-runtime`) : manifeste valide accepté ; mauvaise clé, clé révoquée, canal différent, version
  plus basse, `published_at` plus ancien que le vu, expiré, sans fraîcheur, `signing` plus faible → refus avec le bon
  code ; `keys_rotation_seq_never_goes_back`.
- `update_apply_*` (démon, faux paquets dans un `NYRIS_HOME` temporaire) : pose macOS simulée par `rename` dans un dossier
  temporaire ; échec trois fois → `bin/previous` reprend ; retour hors fenêtre refusé ; règle de retenue du pty-host.
- `migration_copy_before_upgrade` : une base à `0018` ouverte → copie `VACUUM INTO` faite avant `0019`.
- `settings_patch_*` : clé inconnue gardée ; clé verrouillée refusée ; conflit de révision ; fichier illisible jamais
  écrasé ; écriture à la main diffusée.
- `scrub_*` : un cas par règle du §5.2.
- `vault_never_returns_value` : aucune réponse de `SecretOp` n'a de champ valeur (test sur le descripteur protobuf) ;
  `no_secret_in_logs`.
- `deep_link_parse_*`, `settings_search_*` (paliers d'Orca), `orca_settings_map_golden`, `vscode_theme_convert_golden`,
  `vsix_rejects_traversal`, `catalogs_have_same_keys`, `no_literal_ui_strings`, `quote_for_shell_*`,
  `budgets_within_limits`, `release_workflow_never_echoes_secrets`.
- **Vérification manuelle, non vérifiée, à faire par le propriétaire** : premier lancement au chemin choisi sur macOS 14
  et 15 ; mise à jour N → N+1 et retour réels ; Windows 11 neuf ; `apt` et `dnf` ; VoiceOver ; NVDA.

## 10. Découpage en sous-plans

### 10.1 Plans, ordre, dépendances

| Plan | Sujet | Dépend de | Chaîne / parité |
|---|---|---|---|
| **J14a** | Socle : contrats, migration `0019`, réglages tenus par le démon, registre, politique, `net` (étendu), `scrub` | J0–J13 fusionnés | chaîne |
| **J14b** | Empaquetage, signature, publication (flux, paquets, manifeste, dépôts, tap, `InstallInfo`) | J14a | chaîne |
| **J14c** | Mises à jour, santé, retour arrière, redémarrages | J14a, J14b | chaîne |
| **J14d** | Coffre et ce qu'il débloque | J14a | chaîne |
| **J14e** | Fenêtre Réglages, apparence, thèmes, statuts, commandes rapides | J14a | chaîne |
| **J14f** | Migration depuis Orca et Conductor | J14a, J14e (pages) | chaîne |
| **J14g** | Confidentialité et diagnostics | J14a | chaîne |
| **J14h** | Cycle de vie | J14a, J14b | chaîne |
| **J14i** | Langues et correcteur | J14e, J14g, J14h (chaînes stables) | chaîne |
| **J14j** | Windows, WSL et shells | J14a, J14b | parité |
| **J14k** | Dette et reports | J14a, J14e | parité |
| **J14l** | Éditeur et git avancés | J14a | parité |
| **J14m** | Autres agents, comptes, voix | J14a, J14d | parité |
| **J14n** | Forges | J14a, J14d | parité |
| **J14o** | Passe UX, accessibilité, essais, site, rc.1 et 1.0 | rc.1 : J14a–J14i ; 1.0 : tous | fin |

Ordre : **J14a → (J14b ∥ J14d ∥ J14e ∥ J14g) → (J14c ∥ J14f ∥ J14h) → J14i → J14o (rc.1)** pour la chaîne ;
**J14j, J14k, J14l, J14m, J14n** partent dès que leurs dépendances sont fusionnées, en parallèle de la chaîne, au plus
deux agents lourds en même temps (§3.7) ; **J14o (1.0)** en dernier. J14i passe après les plans de la chaîne parce qu'il
extrait leurs chaînes ; chaque plan de parité fusionné après J14i écrit ses textes directement au catalogue (règle du
§3.6, contrôlée par `no_literal_ui_strings`).

### 10.2 Table des numéros par sous-plan

Départs (§3.1) : `TerminalInfo` 28, `WorkspaceCreate` 23, `ProjectSettings` 23, `ProjectSettingsSet` 12, `ImportOrca` 4,
`OrcaImportReport` 5, `GitStage` 6, `Check` 8, `ForgeHost` 13 ; bloc J14 = départ + 40 à + 49.

| Ressource | a | b | c | d | e | f | g | h | i | j | k | l | m | n | o |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `Request` | 390–393 | 394 | 395–396 | — (397 `reserved`) | 398 | 399 | 400 | 401 | — | — (402 `reserved`) | 403–404, 411–419 | 405–407 | 408–409 | 410 | — |
| `Response` | 180–182 | 183 | 184 | — (185 `reserved`) | 186 | — (15) | 187 | 188 | — | — | 188 (variante `profile`) | 189 (`lsp`, `replace`, `rebase`) | 189 (`agents`, `speech`) | 189 (`forge_accounts`) | — |
| `Event` | 65 | — | 66 | — (65) | — (65) | — | 67 | — | — | — | — | 68 | 69 (`agent_cli_update`) | 69 (`forge_account`) | — |
| `AppCommand` | — | — | — | — (41) | 41 | — | — | 40 | — | — | — | — | — | — | — |
| `TerminalInfo` | — | — | — | — | — | — | — | — | — | 68 `shell_kind` | — | — | — | — | — |
| `WorkspaceCreate` | — | — | — | — | — | — | — | — | — | — | 63 `sparse_preset` | — | — | — | — |
| `ProjectSettings` / `…Set` | — | — | — | 63 / 52 `env` | — | — | — | — | — | — | 64 / 53 `sparse_presets` | — | — | — | — |
| `ImportOrca` / `OrcaImportReport` | — | — | — | — | — | 44 / 45 `domains` | — | — | — | — | — | — | — | — | — |
| `GitStage` | — | — | — | — | — | — | — | — | — | — | — | 46 `lines` | — | — | — |
| `Check` / `ForgeHost` | — | — | — | — | — | — | — | — | — | — | — | — | — | 48–49 / 53 | — |
| Fichier proto (section) | `settings.proto` (`// J14a`), `update.proto`, `vault.proto`, `extras.proto` créés vides de messages hors J14a | `update.proto` | `update.proto` | `vault.proto` | `settings.proto` | `settings.proto` | `settings.proto` | `settings.proto` | — | `extras.proto`, `pty_host.proto` (message neuf) | `settings.proto` | `extras.proto` | `extras.proto` | `extras.proto` | — |
| Migration | `0019_j14.sql` (toutes les tables) | aucune | aucune | aucune | aucune | aucune | aucune | aucune | aucune | aucune | aucune | aucune | aucune | aucune | aucune |
| Capacité | `settings.v1` | `install.v1` | `update.v1` | — (`vault.v1` de J10e) | `themes.catalog.v1` | `import.orca.v2` | `diag.v1` | `lifecycle.v1` | — | `terminal.shell_kind.v1` | `profile.state.v1` | `lsp.v1`, `git.rebase.v1` | `agents.extra.v1`, `speech.v1` | `forges.extra.v1` | — |

Règles (celles des tables de J7a à J9a) : une case vide n'ajoute rien ; un plan qui manque de place dans son bloc
s'arrête et le signale, il ne déborde jamais ; dans un fichier partagé, chaque plan écrit dans sa section commentée ; les
variantes des `oneof` de `MachineState`, `ExtrasResult` et `ExtrasChanged` sont numérotées par plan dans le message
(J14h 1–9, 10–19 libres depuis que WSL est rendu à J11g, J14k 20–29 ; J14l 1–9, J14m 10–19, J14n 20–29) ; si un plan amont a pris l'un de ces numéros à
sa fusion, la tâche 1 du plan qui le découvre renumérote dans le bloc de J14 et met à jour cette table **avant tout le
reste**.

## 11. Placement ligne par ligne

### 11.1 Section J14 de `docs/features.md` (l. 768–828)

| Ligne | Plan | Note |
|---|---|---|
| 772 import des raccourcis et réglages d'Orca, Conductor | J14f | §5.11 |
| 773 accent, densité, police d'UI, icônes, teinte | J14e | §5.10 |
| 774 publier un thème ; image de fond | J14e | §5.10 |
| 778 thèmes OpenVSX | J14e | §5.10 |
| 779 mode administrateur Windows | J14j | « second pty-host élevé » = la fenêtre de `nyris-elevate.exe` (§5.16) |
| 780 ConPTY de repli | J14b (livré), J14j (choix) | §5.4, §5.16 |
| 781 chemins collés selon le vrai shell | J14j | §5.16 |
| 785 installeurs signés | J14b | `.exe` (NSIS), pas de `.msi` (§4.3) ; signature selon §4.1 |
| 786 mises à jour automatiques | J14c | §5.6 |
| 787 passe UX puis accessibilité | J14o | §5.21 |
| 788 traductions | J14i | §5.15 |
| 789 site, documentation, dépôt public | J14o | déjà public |
| 793 fenêtre Réglages avec recherche | J14e | §5.9, §5.12 |
| 794 onze langues d'Orca | J14i | §5.15 (neuf relues par machine) |
| 795 accueil, visites, astuces, nouveautés | J14h | visites remplacées par la liste et les astuces (§5.14) |
| 796 « Ouvrir dans » | J14h | |
| 797 ouvrir depuis l'OS | J14b (déclarations), J14h (routage) | |
| 798 pastille de mise à jour, paquet remplacé | J14c | |
| 799 proxy, PAC, système, identifiants, autorités | J14h (+ `net` de J14a) | PAC par l'OS (§5.14) |
| 800 miroir de Node, Node géré | — | **remplacé** (§11.3) |
| 801 Bun | — | **sans objet** (§11.3) |
| 802 programme de mise à jour (modes, délai, canaux, ShipIt, pont Windows) | J14c | pont Windows **sans objet** |
| 803 build locale validée | J14c | |
| 804 avis de version minimale de macOS | J14c | |
| 805 `nyris` dans le `PATH` (Windows, WSL) | J14h, J14b (Windows), J14j (WSL) | |
| 806 désinstallation | J14h | |
| 807 configuration gérée (MDM) | J14a (lecture), J14h (application) | |
| 808 télémétrie `[cloud]` | — | **sans objet** : aucune (§5.13) |
| 809 paquet de diagnostic et journaux | J14g | envoi `[cloud]` **remplacé** par un paquet local |
| 810 plantages, repli GPU, récupération | J14g | repli GPU **remplacé** par le mode sans échec |
| 811 garde des gels | J14g | |
| 812 étoile GitHub | J14g | une ligne, aucune invite |
| 813 avis depuis la barre | J14g | |
| 814 page Autorisations | J14g | |
| 815 stockage sûr | J14d | « Electron safeStorage » **sans objet** |
| 816 Secret Service | J14d | |
| 817 avis de chiffrement ancien, droits du dossier | J14d | |
| 818 instance unique par profil | J14h | |
| 819 liens `nyris://`, redirection de la CLI | J14b (schéma), J14h | formes de J11 et J13 par leur jalon ou J14k |
| 820 veille (capot Linux, macOS) | J14h | |
| 821 casks Homebrew | J14b | entrée dans `homebrew/cask` : reste après v1 (§11.4) |
| 825 politique gérée | J14a, J14h | |
| 826 profils d'activité de fond | J14h | |
| 827 traces, page Diagnostics, OTLP | J14g | OTLP par fichier |
| 828 budgets de charge utile | J14g | |

### 11.2 Reports des jalons précédents

| Origine | Report | Plan |
|---|---|---|
| `features.md` l. 69 ; J1 §8 | import des raccourcis et réglages d'Orca | J14f |
| l. 71 ; J1 §8 | accent, densité, police, icônes, teinte | J14e |
| l. 76 ; J1 §8, J2 §8 | OpenVSX, publier un thème, image de fond | J14e |
| l. 85 ; J2 §8 | thèmes VS Code d'OpenVSX | J14e |
| l. 97 ; J2 §8, J2c2 | fenêtre de réglages du terminal, mode administrateur | J14e (page Terminal), J14j |
| l. 98 ; J2 §8 | ConPTY de repli | J14b, J14j |
| l. 103 ; J2 §8 | citer selon le vrai shell | J14j |
| l. 148 ; J3 §8 | sources de worktrees, défauts de visibilité | J14k |
| l. 149 ; J3d | éditeur des statuts | J14e |
| l. 184 ; J4 §8 | mises à jour dans la barre d'état | J14c |
| l. 187 ; J4 §8 | balayage à deux doigts | J14k |
| l. 229 ; J5 §8 | graphe des pipelines GitLab | J14n |
| l. 136, 141, 230–232, 241 ; J5 §8 | sparse ; Bitbucket, Azure DevOps, Gitea, Forgejo ; forges branchables ; piles natives | J14k (sparse), J14n |
| J1 §5.2, §5.3 | thème choisi par nom ; icône d'app dans les paquets | J14e ; J14b |
| J2 §4 | *handover* du pty-host aux mises à jour | J14c |
| J3 §5.6, §8 | « Importer depuis Conductor » ; détecteurs de setup ; `:shortcode:` et emoji en mots ; variables et secrets de projet ; `secrets` d'`orca.yaml` | J14f ; J14k ; J14k ; J14d ; J14d |
| J4 §8 | « À propos » | J14h |
| J5 §4 | démon non signé qui redemande le trousseau ; `keyring` | J14b (signature), J14d |
| J5d | plusieurs comptes par hôte, page des hébergeurs | J14n, J14e |
| J6 §2, §8 l. 271–302 | intégrations des 44 autres agents, extension d'omp | J14m |
| J6 §8 l. 256, 270 | WSL, enveloppe de Codex | J14j |
| J6 §8 l. 257, 284, 294 | variables d'environnement des agents, clés DeepSeek et MiniMax | J14d |
| J6 §8 l. 260 | `agent-state-rules.json` | J14k |
| J6 §8 l. 261 | mises à jour des CLI d'agents | J14m |
| J6 §8 l. 267 | synchronisation du thème de Claude | J14k |
| J6 §8 l. 304 ; J6 §5 | machine éveillée sous Linux et Windows | J14h |
| J6 §8 l. 310, 311, 313–318, 321, 322, 326, 327, 329, 330 | usages et comptes des autres, OAuth de Claude, statistiques, carte, flux | J14m |
| J6 §8 l. 320 ; J7 §8 l. 269 | historique partagé et copie de conversation | J14k |
| J6 §8 l. 337 | mise à jour disponible ; sons | J14c ; J14k |
| J6 §5, §8 l. 340, 341 | badge Linux ; icône de barre des menus | J14k |
| J6 §5 | notifications Windows ; paquet de l'app | J14j ; J14b |
| J6 §8 l. 343–345, 346, 347, 348 | dictée ; animal ; avis de performance ; ressources | J14m ; J14k ; J14k ; J14k |
| J6 §8 l. 352, 353, 355 | CLIProxyAPI, sources de quotas, quotas en commun | J14m |
| J6 §8 (reports entrants J3) | reprise des sessions Conductor | J14f (reprise ordinaire) |
| J6b | hooks sous Windows | J14j |
| J6e | export de l'attribution ; sessions des autres agents | J14n ; J14m |
| J7 §2, §8 l. 271–302, 298, 367 | ACP et dialectes des autres, Pi RPC | J14m |
| J7 §8 l. 368 ; J9 §8 l. 520 | correcteur orthographique | J14i |
| J7 §8 l. 382 ; J6 décision 18 | variables par chat | J14d |
| J7 §8 l. 394 | magasins étrangers | J14m |
| J7 §8 l. 409 | lecture à voix haute | J14m |
| J7 §8 l. 410 | cartes de secret | J14d |
| J7 §5 | index de recherche (décision sur mesure) | J14k |
| J7f | bascule ⌘⇧J des agents ACP | J14m |
| J8 §5.2 | « Installer `nyris` dans le PATH » | J14h |
| J8 §5.12, §8 l. 436 | catalogues d'entreprise | J14a (politique), J14k (application) |
| J8 §8 l. 434 | paquets de langue | J14i |
| J8 §8 l. 483 | `restart` | J14c |
| J8 §8 l. 492 | `profile state` | J14k |
| J8 §8 l. 494 | `speech` | J14m |
| J8 décision 9 | racines des 40 autres agents | J14m |
| J9 §8, décision 5 | serveurs de langage | J14l |
| J9 §8 l. 506 | Vim, minimap | J14l |
| J9 §8 l. 508 | WYSIWYG, menu `/`, tableaux, `[[` | J14l |
| J9 §8 | remplacer partout ; rebase interactif ; indexation par ligne | J14l |
| J9 §8, décision 26 | sélection multiple de l'explorateur ; `charset` et `trim_trailing_whitespace` | J14k |
| J10 à J13 | ce que leurs specs (2026-12-28) enverront ici | J14k (registre, §5.17) |

### 11.3 Remplacé ou sans objet

- **l. 800** miroir de Node et Node géré pour les hôtes distants : **remplacé** — les hôtes distants reçoivent un démon
  natif (archive serveur de J14b, J11) ; aucun Node à installer pour Nyris lui-même. Le Node que les adaptateurs ACP de
  J7 utilisent est celui de l'utilisateur (architecture §19).
- **l. 801** runtime Bun : **sans objet** — Nyris est natif.
- **l. 802** pont Windows d'Orca : **sans objet** — il fait migrer des installations d'Orca d'un éditeur signataire à un
  autre ; Nyris n'a pas d'installation antérieure.
- **l. 808** télémétrie : **sans objet** (aucune ; la page Confidentialité tient la place).
- **l. 809** envoi du paquet de diagnostic : **remplacé** par un paquet local que l'humain joint où il veut.
- **l. 810** repli GPU : **remplacé** par le mode sans échec.
- **l. 815** « Electron safeStorage » : **sans objet**.
- **l. 795** visites guidées en surimpression : **remplacées** par la liste « Pour commencer » et les astuces en ligne.
- **l. 812** invite d'étoile : **remplacée** par une ligne sans invite.

### 11.4 Reste après v1

Chaque ligne garde sa case ouverte dans `docs/features.md`, annotée « Reste après v1 (J14 §11.4) » avec sa raison :
- **Entrée dans `homebrew/cask`** (l. 821, partie) — accord d'un tiers : critères de notoriété du dépôt officiel ; et au
  chemin B, les casks qui échouent à Gatekeeper y sont refusés. Le tap du projet porte `nyris` et `nyris@rc`.
- Toute case `[cloud]` que J10 à J13 enverraient ici sans équivalent local, ajoutée par J14k avec sa raison.
- **Forges de T3Code sans API publique documentée** (l. 241 : GitCafe, Cursor Origin, TanStack Source) — accord d'un
  tiers : aucune API publique à appeler ; le trait `Forge` de J14n les accueillera quand elle existera (relevé par J14n).

## 12. Rulings

Chaque décision de la spec, dans l'ordre :
1. Ruling: ce document remplace la spec et les plans J14 du 2026-12-24 pour la suite — numéros du coordinateur et
   indépendance de J10–J13 — coût si faux : aucun, les anciens restent comme source (en-tête).
2. Ruling: « premier libre après J6 à J9 » se lit sur `main` plus les plans renumérotés (§3.1).
3. Ruling: une requête de premier niveau par domaine, sous-opérations en `oneof` (§3.2).
4. Ruling: `net` par le `curl` du système, redirections suivies par Nyris (§3.3).
5. Ruling: les deux chemins de signature construits, activés par la présence des secrets (§4.1).
6. Ruling: le démon tient les mises à jour sur un manifeste signé (§4.2).
7. Ruling: NSIS par utilisateur, pas de MSI en v1 (§4.3).
8. Ruling: réglages gardés en fichiers, écrits par le démon seul (§4.4).
9. Ruling: coffre par le trousseau, tenu par le démon, aucune valeur en réponse (§4.5, §5.8).
10. Ruling: chaîne de sortie d'abord, Nightly et RC pendant la parité, `1.0.0` à la fin (§4.6).
11. Ruling: J14 part après J13 et étend, sous leurs noms, les modules que J10 à J13 possèdent (§4.7, corrigé le 2026-12-28).
12. Ruling: WSL par le démon invité de J11g ; J14j n'ajoute que `shell_kind`, le ConPTY livré et `register_cli` (§4.8, corrigé le 2026-12-28).
13. Ruling: une politique n'est lue que d'un fichier non inscriptible par l'utilisateur (§5.2).
14. Ruling: un seul nettoyeur `scrub` dans `nyris-runtime` (§5.2).
15. Ruling: quatre clés P-256 aux rôles séparés (§5.3).
16. Ruling: fraîcheur hebdomadaire obligatoire avant toute pose (§5.5).
17. Ruling: revérifier juste avant la pose (§5.6).
18. Ruling: pty-host remplacé seulement sans terminal vivant ou sur geste (§5.6).
19. Ruling: copie de la base par l'exécuteur de migrations ; « plus récent » par ensemble (§5.7).
20. Ruling: fenêtre de santé de 15 min (§5.7).
21. Ruling: le démon compte les lancements de l'app (§5.7).
22. Ruling: le retour est exécuté par la version précédente ou le lanceur stable (§5.7).
23. Ruling: le coffre ne promet que « aucune valeur par le protocole » (§5.8).
24. Ruling: valeur littérale refusée pour un nom de secret (§5.8).
25. Ruling: l'accent réglable remplace la valeur de l'ambre, jamais ses usages (§5.10).
26. Ruling: `Page` énumération fermée (§5.12).
27. Ruling: aucune télémétrie (§5.13).
28. Ruling: mode sans échec plutôt que repli GPU (§5.13).
29. Ruling: pas d'échantillonnage de pile des gels (§5.13).
30. Ruling: pas d'invite d'étoile (§5.13).
31. Ruling: export OTLP par fichier (§5.13).
32. Ruling: un lien ne fait que naviguer ou préremplir (§5.14).
33. Ruling: liste « Pour commencer » plutôt que visites (§5.14).
34. Ruling: PAC évalué par l'OS (§5.14).
35. Ruling: le démon rend des codes, le client traduit (§5.15).
36. Ruling: les neuf autres langues dans la v1, relues par machine (§5.15).
37. Ruling: fenêtre administrateur séparée, non pilotée (§5.16).
38. Ruling: git d'un dépôt WSL exécuté dans la distribution (§5.16).
39. Ruling: réserve de 9 requêtes pour les reports de J10–J13 (§5.17).
40. Ruling: pas d'index de recherche des sessions sous 3 s pour 1 Gio (§5.17).
41. Ruling: dictée dans l'app (§5.19).
42. Ruling: source de quotas sur la boucle locale admise seulement déclarée (§5.19).
43. Ruling: toutes les tables de J14 dans `0019` (§5.23).

## 13. Questions au propriétaire

Aucune ne bloque un plan : chaque plan construit ce qui ne dépend pas de la réponse et laisse l'étape concernée
inactive tant que le secret ou l'accord n'existe pas.

| # | Question | Recommandation | Ce qui attend la réponse |
|---|---|---|---|
| Q1 | Payer le programme Apple Developer (≈ 99 USD/an) ? Si oui : identité Developer ID et clé d'API App Store Connect (émetteur, identifiant de clé, `.p8`) dans l'environnement GitHub `release` | **Oui avant la `1.0.0`** : sans notarisation, Gatekeeper exige des étapes manuelles et TCC redemande micro, accessibilité et trousseau à chaque mise à jour, ce qu'un utilisateur d'agents en parallèle vivra mal | étapes `codesign` Developer ID, `notarytool`, `stapler` de J14b ; contrôle d'équipe de J14c |
| Q2 | Signature Windows : programme gratuit pour projets libres (SignPath Foundation, conditions à vérifier) ou certificat OV en nuage chez une autorité ? | **Demander d'abord le programme gratuit** ; à défaut, un OV en nuage ; jamais un EV pour la réputation (plus d'avantage depuis 2024) | étape Authenticode de J14b ; contrôle du sujet de J14c |
| Q3 | Certificat Mac en CI : où vit l'identité (`.p12` chiffré dans un secret, ou service de signature) ? | `.p12` chiffré dans un secret de l'environnement `release`, importé dans un trousseau temporaire du job, supprimé à la fin | J14b |
| Q4 | Clés de publication et OpenPGP : générer les quatre clés P-256 (Stable, Nightly, Fraîcheur, Secours) et la clé OpenPGP (maîtresse hors ligne, sous-clé de signature) | Le propriétaire les génère hors ligne avec le script `scripts/release/gen-keys.sh` (J14b, qui n'écrit jamais dans le dépôt) ; publiques commitées ; privées Stable, Nightly, Fraîcheur et sous-clé dans les secrets ; Secours et maîtresse sur un support hors ligne | J14b (les tests utilisent des clés de test générées à la volée) |
| Q5 | Environnements GitHub : créer `release` (validation manuelle par le propriétaire), `nightly` et `freshness` (automatiques, restreints à `main`), et activer les Pages | Oui, avec « Required reviewers » sur `release` et la règle de branche `main` seulement | flux de J14b |
| Q6 | Tap Homebrew : créer le dépôt `homebrew-nyris` et un jeton à portée limitée à ce dépôt pour la CI | Oui, jeton « fine-grained » limité au tap, dans l'environnement `release` | étape « tap » de J14b |
| Q7 | Nom de domaine du site (Pages du dépôt par défaut) ? | Les Pages du dépôt d'abord ; un domaine plus tard ne change que des liens | J14o |
| Q8 | Feu vert de la `1.0.0-rc.1` | Le donner quand J14a à J14i sont fusionnés et que l'essai macOS à la main (installation, mise à jour, retour) est passé | J14o |
| Q9 | Accepter le chemin B (écart à la règle « mises à jour signées par l'OS ») tant que Q1 et Q2 ne sont pas tranchées ? | Oui pour les Nightly et les RC (la clé du projet vérifie tout) ; non pour la `1.0.0` si Q1 est « oui » | J14c accepte `adhoc` tant que rien de plus fort n'a été installé |

## 14. Relecture de constructibilité : réponses (font foi sur le texte qui précède)

Un sous-agent neuf a lu cette spec comme un constructeur, contre `main` (`788e0d1`), `j6a`, `Cargo.lock`, les plans J6a à
J9d et les sources Apache-2.0 de gpui 0.3.0, gpui-base 1.0.0 et rust-i18n 4.2.4 (verdict : « constructible après
corrections »). Ses quarante points sont repris ci-dessous (R1 à R40) ; **là où une réponse contredit une section
précédente, la réponse fait foi** et les plans sont écrits contre elle.

**R1. Copie stable et service utilisateur (point le plus grave).** Rien n'existe sur `main` : `client::daemon_binary()` et
`pty_host::default_binary()` lancent le binaire voisin de l'exécutable courant ; J8a reconnaît l'app par « `nyris-app` à
côté du démon » et J6a pose `hook_binary()` = « `nyris` à côté du démon ». Décisions :
- J14c porte la **copie stable** : `Paths::bin_dir()` (R2) ; copiés : démon, pty-host, `nyris` ; l'app, à chaque
  lancement, compare `bin/current` à sa propre version et, si `bin/current` est plus ancien ou absent, copie ses
  binaires puis bascule (même code que la pose) — c'est ce qui rattrape `apt upgrade`, `brew upgrade` et un glisser à la
  main ; `daemon_binary()` et `pty_host::default_binary()` lancent `bin/current/…` quand il existe, sinon le voisin
  (binaire nu, développement).
- **Identité de l'app** (J8a) : Ruling: **le démon reconnaît comme app toute connexion dont l'exécutable est dans la liste
  des racines d'installation admises, écrite par la pose et par l'app au lancement dans `bin/apps.json` (chemins
  absolus canoniques), en plus de la règle « à côté du démon » de J8a** — pourquoi : un démon de `bin/current` n'est plus
  à côté de l'app — coût si faux : une connexion d'app vue comme CLI (gestes humains refusés), visible tout de suite.
  `hook_binary()` vise `bin/current/nyris`.
- Ruling: **le service utilisateur (agent launchd, unité systemd `--user`, tâche planifiée à l'ouverture de session) est
  dans J14h, désactivable, désactivé par défaut tant que la `1.0.0` n'est pas publiée, activé par défaut ensuite**
  (architecture §5) — pourquoi : sans lui la pose sur macOS dépend de l'app pour relancer le démon — coût si faux : un
  démon qui ne tourne pas app fermée.
- launchd n'a pas d'« au troisième échec » : le service lance toujours `nyris-daemon --boot` de `bin/boot/` (un petit
  binaire copié une fois, jamais remplacé par une pose ordinaire), qui lit une **sentinelle** `bin/boot.json` (nombre de
  démarrages ratés de `current`) et lance `bin/current` ou, au troisième échec dans la fenêtre de 15 min, `bin/previous`
  (forme du correctif de l'ancien J14b). Sans service, l'app joue le même rôle en lançant `--boot`. La phrase du §5.7
  « launchd, systemd ou la tâche planifiée relancent par `bin/previous` » se lit ainsi.

**R2. Emplacement.** `NYRIS_HOME` vient de `ProjectDirs::data_dir()` (Windows : profil itinérant). Ruling: **`bin/` vit
dans `ProjectDirs::data_local_dir()` (Windows `%LOCALAPPDATA%\nyris\Nyris\bin`, macOS et Linux : même dossier que
`NYRIS_HOME` hors `NYRIS_HOME` explicite), partagé par tous les profils** ; `Paths::bin_dir()` ; avec `NYRIS_HOME`
explicite (tests, profils de J14k), `bin/` est `$NYRIS_HOME/bin`. Partout où la spec écrit `<NYRIS_HOME>/bin`, lire
`bin_dir()`.

**R3. Numéros face aux anciens plans J10–J13.** Les plans J10 à J13 du 2026-12-24 sont, comme ceux de J14, remplacés par
la piste du coordinateur (leurs nouvelles specs du 2026-12-28 prennent d'autres blocs) ; leurs numéros (J12a `Request`
370–513…) ne font plus foi. La table du coordinateur n'étant pas dans le dépôt, J14a recopie la part de J14 (§10.2) et
son Step 0 vérifie sur `main` qu'aucun numéro n'est pris.

**R4. Base de J10 à J13.** Voir le Ruling corrigé au §3.1 : 23 et 12 pour tous.

**R5. Date des migrations et schéma plus récent.** `0019` ajoute `ALTER TABLE schema_migrations ADD COLUMN applied_at
INTEGER` (nul pour les anciennes) ; `db::open` la remplit. Chaque binaire compile `READS_NEWER: &[i64]`, les migrations
plus récentes qu'il sait tolérer (vide par défaut) ; c'est la seule source de « `reads_newer_schema` » à l'ouverture (le
champ du manifeste n'en est que le reflet pour le dialogue du retour).

**R6. Garde contre le rejeu hors de la base.** Ruling: **plus haut `seq` de `keys.json`, plus haut `published_at` par
canal, versions écartées et niveau de signature installé vivent dans `bin_dir()/../update/trust.json` (écriture
atomique), jamais en base** — pourquoi : une restauration de la base ferait redescendre la garde — coût si faux : aucun.
`update_channels` et `update_skipped` ne gardent que l'affichage.

**R7. Protocole de la pose entre app et démon.** `UpdateOp` gagne `AppIdle { int64 idle_since_ms; repeated string
blocking }` (l'app l'envoie chaque minute ; `blocking` : `composer_draft`, `dirty_editor`, …) ; la pose demandée met
`UpdateState.phase = apply_requested` ; l'app répond `ApplyAck { bool accept; string reason }` (refus : `update_blocked`)
puis ferme ses fenêtres et quitte. `MarkOk` est retiré : le démon tient seul les compteurs (poignée de main de l'app =
succès).

**R8. Formes de `SettingsPatch`.** (1) `nyris_runtime::json_patch::diff(before, after)` garde la forme fermeture de
`menus::save_settings` ; (2) `KEYBINDINGS` (tableau racine) n'accepte qu'une opération `ReplaceDocument { json }` avec
`expected_revision` ; (3) **une seule syntaxe de clé : le nom pointé** (`terminal.font_size`) dans le registre, la
politique, la CLI et `locked_keys`, traduit en pointeur par le démon ; (4) `RegistryEntry.store` (`FILE` | `DAEMON`)
remplace tout préfixe `daemon:` ; (5) la révision monte aussi sur une écriture à la main vue par la surveillance.
L'écriture reste asynchrone : l'app applique la valeur en mémoire tout de suite et la retire si le démon refuse (toast).

**R9. Registre partagé.** Entrées, types et bornes dans `nyris_runtime::settings_registry` (le démon valide tout) ; l'app
n'y ajoute que les clés de catalogue des libellés.

**R10. Code à déplacer.** `preserve_order` est activé par `nyris-app/Cargo.toml` : `nyris-daemon` et `nyris-runtime`
déclarent `serde_json = { features = ["preserve_order"] }`. `write_atomic` et `load` (BOM toléré, liens suivis, droits
repris) passent de `nyris-app/src/settings.rs` à `nyris_runtime::settings_file`, tests compris.

**R11. Pas d'import circulaire.** Règle : un type porté par un champ ajouté à un message existant est défini **dans le
fichier de ce message**, section `// J14x` : `EnvVar` et `EnvVars` dans `worktree.proto`, `OrcaDomainReport` dans
`project.proto`, `LineSelection` dans `git.proto`, `ForgeAccount` dans `forge.proto`, `SparsePreset(s)` dans
`worktree.proto`. Les fichiers neufs importent les anciens, jamais l'inverse.

**R12. Champs de `ProjectSettingsSet`.** `optional EnvVars env = 52`, `optional SparsePresets sparse_presets = 53`
(absent = inchangé, vide = effacer).

**R13. ConPTY livré.** `pty_host.proto` : `Spawn` 48 `bool bundled_conpty` (premier libre après J6–J9 : 8 ; bloc +40 de
J14j) ; un pty-host qui ne le connaît pas l'ignore : le choix ne prend effet qu'avec un pty-host de J14j ou plus récent,
et la page Terminal le dit (« au prochain redémarrage des terminaux »).

**R14. Squelette de la fenêtre dans J14a.** L'AppCommand 41 `settings_open`, l'énumération `Page`, la navigation,
`open_settings(page)` et `register_block` passent à **J14a** ; J14e garde la recherche, les lignes générées, l'apparence,
les thèmes, les statuts et les commandes rapides. Les plans qui ont une page (J14c, J14d, J14g, J14h) ne dépendent alors
que de J14a.

**R15. Point de départ.** *(Corrigé par la réconciliation du 2026-12-28, §15.)* J14a démarre après la fusion de J13 ;
`0019` suit `0015` à `0018` posées par J10 à J13. La phrase du §4.7 « J14 s'exécute après elles » est la règle.

**R16. `nyris open`, « Ouvrir dans ».** J14h **étend** `nyris open` de J8a (argument positionnel facultatif) ; les
fichiers passent par l'AppCommand 23 `open_file` de J9 ; `OpenTarget` (40) ne sert qu'aux URL `nyris://` et aux
dossiers. « Ouvrir dans » étend `external_editor_list` / `external_editor_open` de J9a (`LifecycleOp` perd `OpenInApps`
et `OpenInSet` ; la liste réglable est un réglage `open_in.apps`).

**R17. Cartes de secret.** `SecretOp` (J13a ; `VaultOp` avant la réconciliation du 2026-12-28) gagne `Request { var_name, reason, owner }` et `Answer { request_id, value |
op_ref | refused }` ; la carte arrive par la carte de chat de J7 ou la notification de J6c ; `nyris secret request`
attend 10 min au plus (`--wait`), sort 0 avec le nom posé, 1 refusé, 124 délai (plan J14d).

**R18. LSP.** `LspOp` gagne `Change { file, version, edits[] }` (synchronisation incrémentale ; l'app numérote les
versions, le démon refuse une version qui recule) ; `Open` et `Close` décrits dans le plan. Rebase : `GIT_EDITOR` est
aussi `nyris` (sous-commande cachée) pour « reformuler » et « fusionner les messages ».

**R19. Versions de crates.** `windows` 0.62, `objc2-app-kit` / `objc2-foundation` 0.3, `objc2-core-foundation` 0.3
(`CFPreferencesCopyAppValue`) (corrigé au §3.4).

**R20. Crates admis en plus.** Les crates `objc2-*` 0.3 de la même famille (MIT ; dont `objc2-avf-audio` pour
`AVSpeechSynthesizer`) ; appels C écrits à la main pour IOKit (`IOPSCopyPowerSourcesInfo`) et CFNetwork ; `cpal` tire
`alsa-sys` : `libasound2-dev` en CI et `libasound2` en dépendance du `.deb` (`alsa-lib` pour le `.rpm`). Pluriels :
rust-i18n 4.2.4 n'en a pas ; Ruling: **clés `_one` / `_few` / `_many` / `_other` choisies par une fonction maison
`plural_category(lang, n)` écrite d'après les règles CLDR des onze langues (table dans le code, testée)** — pourquoi :
onze langues, règles stables, pas de crate de plus — coût si faux : une forme fautive dans une langue, corrigée par sa
table. Dates : format par langue tenu dans le catalogue.

**R21. « Aucun crate HTTP ».** Se lit : **aucune dépendance directe** à un client HTTP et **aucun appel réseau hors
`net`** (test `no_http_client_calls` qui cherche `reqwest::`, `ureq::`, `hyper::` dans `crates/`). `reqwest` est au lock
par gpui-kit, sans usage par Nyris. `sherpa-onnx-sys` télécharge au build : Ruling: **build hors ligne par
`SHERPA_ONNX_LIB_DIR` vers une archive épinglée par SHA-256 en CI** (CRT statique sous Windows, deux architectures pour
`lipo`) — pourquoi : un build qui télécharge sans somme est une entrée de chaîne d'approvisionnement — coût si faux : une
étape de CI de plus.

**R22. `keyring`.** *(Corrigé par la réconciliation du 2026-12-28.)* Pas de `keyring` : `keyring-core` 1.1 et les trois
magasins de J10e ; test `keyring_features_locked` qui lit `Cargo.lock` : `keyring` absent, `keyring-core` seul,
`zbus-secret-service-keyring-store` avec `crypto-rust`, aucun magasin `keyutils` ni `db-keystore`.

**R23. `curl`.** Chemin absolu fixe (`/usr/bin/curl` ; macOS `/usr/bin/curl` ; Windows `%SystemRoot%\System32\curl.exe`),
jamais par le `PATH` ; `curl --version` au démarrage, **minimum `net::curl::MIN_VERSION` de J10e, 7.76** (plancher unique du projet, fixé ici par `--fail-with-body`), sinon `net_unavailable`
dit (« curl trop ancien : mettez Windows à jour ») ; résolution par Nyris et `--resolve hôte:port:ip` à chaque saut
(contre le rebond DNS) ; derrière un proxy, le refus des adresses privées s'applique à l'hôte demandé seulement ; les
usages `forge` et `usage` admettent une **exception « réseau privé » déclarée par l'humain** par hôte (forges
auto-hébergées).

**R24. Versions des Nightly.** Une Nightly porte `<prochaine mineure>.0-nightly.AAAAMMJJ.N` (exemple : sur `1.2.x`,
`1.3.0-nightly.20270104.1`) ; la comparaison se fait **dans un canal** ; changer de canal (Nightly → RC ou Stable) attend
que le canal visé dépasse l'installée en semver, ou se fait par geste humain avec retour à la version du canal. La CI
réécrit `version` du `Cargo.toml` du workspace par `sed` avant le build et vérifie l'égalité avec l'étiquette.

**R25. Format cryptographique.** `ECDSA_P256_SHA256_ASN1` (DER, sortie d'`openssl dgst -sha256 -sign`) ; clés publiques
en point non compressé de 65 octets, écrites en hexadécimal dans `nyris_runtime::release::keys` ; `Trust` passé en
paramètre (les tests construisent le leur) ; ordre de `signing` **par OS** : macOS `developer-id > adhoc > none`, Windows
`authenticode > none`, Linux `gpg > none` (l'AppImage n'a que sa somme : `none`, couverte par le manifeste).

**R26. TCC et App Management.** J14c commence par un **essai jetable** sur macOS 14 et 15 : le démon ad hoc peut-il
renommer `/Applications/Nyris.app` (protection « App Management » depuis macOS 13) ? Refus → mode `notify` et ouverture
du `.dmg` au chemin B, et le dire. Le démon et le pty-host embarquent un `Info.plist` (section `__TEXT,__info_plist`,
`CFBundleIdentifier` `dev.nyris.daemon` et `dev.nyris.pty-host`, descriptions d'usage) : un outil lancé dans un terminal
demande l'accès au nom de Nyris, et la page Autorisations l'explique.

**R27. Capacités et verrous.** Une capacité ne porte pas d'état : l'état du coffre passe par `VaultState.store_state`
(`available` | `unavailable` | `locked`). Grammaire de `lock` : nom pointé exact, ou préfixe terminé par `.*` (test
`lock_grammar`).

**R28. Densité et police.** Police appliquée = `ui_font_size × zoom` (même base `rem` que le zoom) ; la densité est un
facteur appliqué aux seules hauteurs de ligne et marges passées par `zoom::scaled` (liste des composants au plan) ; les
espacements en `rem` de gpui-kit n'en dépendent pas.

**R29. Icônes et zone de notification.** Icône de fenêtre : X11 par `WindowOptions.icon`, Windows par `WM_SETICON` sur le
`HWND`, macOS par le Dock ; **Wayland : sans objet** (le compositeur prend l'icône du `.desktop`), ajouté au §11.3. La
barre des menus est du code natif par OS : sous-plan propre (J14k2).

**R30. Ouvrir depuis l'OS.** Par `App::on_open_urls` et `on_reopen` de gpui 0.3 (URL `nyris://`, fichiers et dossiers
déposés), jamais un second délégué `NSApplication` ; `objc2-app-kit` seulement pour l'icône du Dock.

**R31. Journaux, piles, captures.** Plafond de taille par un `MakeWriter` maison (tracing-appender ne borne que le
nombre) ; `app.log` et `pty-host.log` existent déjà (phrase corrigée : J14g n'ajoute que le plafond) ; piles : les
symboles de débogage (dSYM, PDB, `.debug`) sont publiés à côté des paquets, le rapport garde des adresses et le
module, et `nyris diagnostics symbolize` les résout localement si les symboles sont présents ; **pas de capture d'écran
par Nyris** (elle déclencherait « Enregistrement de l'écran ») : l'avis joint des images choisies par l'humain.

**R32. Un seul nettoyeur.** J14a déplace `crates/nyris-daemon/src/projects/redact.rs` (URL, jetons, en-têtes ; utilisé
par `clone`, `scm/exec`, `forge/exec`, `forge/checks`) dans `nyris_runtime::scrub`, règles réunies, tests repris, ancien
module supprimé.

**R33. Sous-plans trop gros : découpés.** J14k → **J14k1** (organisation, projets, éditeur : sources de worktrees,
visibilité, détecteurs, emoji, sparse, `.editorconfig`, sélection multiple), **J14k2** (présence : barre des menus,
sons, badge Linux, animal, avis de performance, ressources, balayage à deux doigts, thème de Claude, règles d'état),
**J14k3** (registre des reports et reports de J10–J13, état de profil, catalogues d'entreprise, historique de Codex,
index de recherche) ; J14l → **J14l1** (serveurs de langage), **J14l2** (Vim, minimap, Markdown riche), **J14l3**
(remplacer partout, rebase interactif, indexation par ligne) ; J14m → **J14m1** (socle : usages, comptes, quotas, mises
à jour des CLI, statistiques, magasins étrangers), **J14m2** (agents, lots 1 à 3), **J14m3** (agents, lots 4 à 6),
**J14m4** (voix : dictée, transcription en ligne, lecture à voix haute). Répartition des numéros au §14.1.

**R34. « Nyris fait foi » au premier import.** Une clé **déjà présente** dans `settings.json` n'est jamais écrasée, au
premier import comme aux suivants (l'aperçu la montre « gardée ») ; la provenance est écrite après le fichier ; un écart
(fichier écrit, provenance absente) se rattrape au démarrage suivant par comparaison des empreintes.

**R35. Budget de `SettingsPatch`.** < 10 ms hors `fsync` ; macOS (`F_FULLFSYNC`) < 50 ms au total.

**R36. Cadence des Nightly.** Une Nightly par nuit si `main` a changé (le §4.6 « chaque fusion » se lit ainsi).

**R37. Flux.** `release.yml` construit par `-p` explicites (`nyris-app`, `nyris-daemon`, `nyris-pty-host`, `nyris-cli`,
`nyris-launcher`) et un test vérifie qu'aucun binaire de `nyris-fake-forge` n'entre dans un paquet ; J14b épingle aussi
les actions de `ci.yml` par SHA.

**R38. Faits corrigés.** *(Corrigé par la réconciliation du 2026-12-28.)* `nyris doctor` existe depuis J11i (`Doctor` 307,
`DoctorReport` 147) : **J14g y ajoute ses lignes** (`install`, `path_cli`, `vault`, `update`, `policy`, `bin_current`) ; branches : seule `j6a` poussée ; `daemon_settings` vient de `0009_git.sql` ;
`quote::for_shell` n'existe pas : J14j l'ajoute à côté de `quote_word(word, windows)` ; pour `pwsh`, les apostrophes
typographiques U+2018 à U+201B sont doublées comme `'`.

**R39. Pages d'Orca (l. 793).** Placement : Floating Workspace → page `Terminal` (espace flottant de J4) ; Integrations →
`Git` (hébergeurs) et pages des jalons J10/J13 ; Artifacts, Mobile, Remote Servers, VMs → pages des jalons J11 à J13
(J14k3 les ajoute si elles manquent) ; Repository → `Project` ; SSH → page des machines de J11 (J14k3 sinon) ; WSL →
`Windows` ; Developer permissions → `Permissions`.

**R40. Réponses aux questions du constructeur.** Q1 service utilisateur : dans J14h (R1). Q2 démon injoignable : la
valeur s'applique en mémoire pour la session, rien n'est écrit, toast (R8). Q3 J14a avant J10–J13 : non, après J13 (R15 corrigé le 2026-12-28). Q4 sept
agents par lot ; **un agent sans fixture publique est livré avec une fixture écrite d'après sa documentation et marqué
« non vérifié en réel »**, pas mis en « Reste après v1 » (règle « aucune fonction en moins »). Q5 : le retour **à la
main** est permis tant que la copie de la base existe (7 jours) ; seul le retour **automatique** est borné à 15 min.

### 14.1 Découpage et numéros après R14 et R33

Plans (22) : J14a, J14b, J14c, J14d, J14e, J14f, J14g, J14h, J14i, J14j, J14k1, J14k2, J14k3, J14l1, J14l2, J14l3,
J14m1, J14m2, J14m3, J14m4, J14n, J14o. Dépendances : comme au §10.1, avec J14c, J14d, J14g, J14h qui ne dépendent plus
que de J14a (R14) ; J14k1 et J14k2 dépendent de J14a ; J14k3 de J14a et part dès que J10–J13 ont écrit leurs reports ;
J14l2 et J14l3 de J14a ; J14m2, J14m3 de J14m1 ; J14m4 de J14a et J14d.

| Ressource | Changement par rapport au §10.2 |
|---|---|
| `AppCommand` 41 | J14a (R14) |
| `Request` 403 | J14k3 (`profile_state_op`) ; 404 : J14k1 (réserve) ; 411–419 : J14k3 (reports de J10–J13) |
| `Response` 188 variante `profile` | J14k3 |
| `Request` 405, `Event` 68, `ExtrasResult` 1–3 | J14l1 |
| `Request` 406, 407, `GitStage` 46, `ExtrasResult` 4–9 | J14l3 |
| `Request` 408, `ExtrasResult` 10–14, `ExtrasChanged` 10–14 | J14m1 (J14m2, J14m3 ajoutent des variantes à `AgentsExtraOp`, numérotées dans le message : m2 20–39, m3 40–59) |
| `Request` 409, `ExtrasResult` 15–19 | J14m4 |
| `Spawn` 48 (`pty_host.proto`) | J14j (R13) |
| `ExtrasChanged` 31–39 | libres (ancienne bande de J14j, WSL rendu à J11g le 2026-12-28) ; 30 = `reserved_none` |
| `0019` | gagne `schema_migrations.applied_at` (R5) |
| `ProjectSettingsSet` 52, 53 | `optional EnvVars`, `optional SparsePresets` (R12) |

### 14.2 Rulings ajoutés

44. Ruling: identité de l'app par la liste `bin/apps.json` (R1). 45. Ruling: service utilisateur dans J14h, activé par
défaut après la `1.0.0` (R1). 46. Ruling: `bin/` dans `data_local_dir`, partagé (R2). 47. Ruling: garde contre le
rejeu dans `trust.json` (R6). 48. Ruling: pluriels par une table CLDR maison (R20). 49. Ruling: sherpa-onnx construit
hors ligne (R21). Les autres réponses corrigent des faits ou précisent une forme, sans décision nouvelle.

## 15. Réconciliation inter-jalons (2026-12-28)

Cette section vient de la relecture croisée des specs et plans J10 à J14 (`.superpowers/sdd/docs-j10-j14-cross-review.md`
dans l'arbre de travail du coordinateur). **Elle prime sur le texte qui précède** là où elle le précise ou le contredit ;
les plans du 2026-12-28 de ce jalon sont corrigés en conséquence. Règle générale : le premier jalon de la chaîne
J10 → J11 → J12 → J13 → J14 qui pose un module, une capacité, une table, un message ou une grammaire le possède ; les
suivants l'étendent (« Modify », `ALTER`, variantes neuves) et ne le recréent jamais.

### 15.1 Portées (C1)

J14 ajoute le bras de chaque requête qu'il crée dans `link::scope::rule` (J11a2), dans la tâche qui la crée. Pairs :
`Denied`. Une opération absente de la table est `LocalOnly`.

| Requête | `Read` | `Control` | `ControlHuman` | `LocalOnly` |
|---|---|---|---|---|
| 390 `settings_get`, 392 `settings_registry_get`, 393 `policy_get`, 394 `install_info_get` | (toute) | — | — | — |
| 391 `settings_patch`, 396 `daemon_restart`, 399 `import_conductor`, 403 `profile_state_op` | — | — | — | (toute) |
| 395 `update_op` | `status` | `check` | — | `download`, `apply`, `rollback`, `set_channel`, `mark_ok`, `install_local` |
| 362 `SecretOp` (variantes de J14d) | — | `test`, `request` | — | `answer` |
| 398 `theme_catalog_op` | `search` | — | — | `import`, `export_plugin` |
| 400 `diag_op` | — | — | — | (toute : diagnostics locaux, comme `diagnostics_get` de J8a) |
| 401 `lifecycle_op` | `cli_path_status`, `open_in_apps`, `power_status` | — | — | `cli_path_install`, `uninstall_plan`, `uninstall_apply`, `open_in_set` |
| `wsl_host_action { register_cli }` (J11g, variante de J14j) | — | — | — | (toute) |
| 405 `lsp_op` | `open`, `close`, `hover`, `complete`, `definition`, `references` | `rename`, `format` | — | — |
| 406 `text_replace` | — | (toute) | — | — |
| 407 `rebase_op` | `plan` | `run`, `abort`, `continue` | — | — |
| 408 `agents_extra_op` | lectures et listes | lancements et réglages d'un agent | — | installations, comptes et jetons (J14m1 classe chaque variante, J14m2 et J14m3 les leurs) |
| 409 `speech_op` | `models` | — | `transcribe_online` | `model_install`, `model_remove` |
| 410 `forge_account_op` | `list` | `test`, `choose` | — | `add`, `remove` |
| 411–419 (reports) | classées par l'amendement qui les prend | | | |

### 15.2 Ce que J14 étend au lieu de créer, et ce qui a changé

- **Chaîne (§4.7)** : J14 part après la fusion de J13 ; la question « avant ou après » est close (R15 corrigé).
- **Coffre (C2)** : J14d étend le `vault/` de J10e et `SecretOp` de J13a (variantes `test`, `request`, `answer` ;
  `SecretSet.name`, `kind` ; `SecretReply.state`). `VaultOp` n'existe plus : `Request` 397 et `Response` 185 sont
  `reserved`. Pas de `CREATE TABLE vault_entries` dans `0019`.
- **Réseau (C3)** : J14a ajoute `net/hosts.rs` et `net/proxy.rs` et modifie `net/mod.rs` et `net/curl.rs` ; il étend
  `FetchReq` de J12i (pas de `FetchSpec`) ; les erreurs restent `v1::Error`.
- **WSL (C4)** : J11g possède WSL ; J14j garde `shell_kind`, `Spawn.bundled_conpty`, `terminal.shell_kind.v1` et
  `register_cli` (variante 7 de `WslHostAction`). `Request` 402 est `reserved` ; les bandes `MachineState` 10–19 et
  `ExtrasChanged` 31–39 sont libres.
- **Manifeste (I6)** : `nyris_runtime::release` est créé par J11f au format du §5.5 ; J14b le modifie et l'étend.
- **Liens (I7)** : `nyris://prompt` suit la grammaire de J11e (`prompt_link::parse`) ; `DeepLink::Prompt(PromptLink)`.
- **Docteur (I1)** : `nyris doctor` est à J11i ; J14g ajoute des `DoctorLine` ; `DiagOp` 8 et `DiagResult` 6 sont
  `reserved`. `UsageWindow` est celui de J6d (J14m1 lui ajoute `unit = 5`).
- **Dictée (I4)** : J14m4, tâche 8b, inscrit son moteur dans `SpeechEngine` de J11d.
- **Champs partagés (I2)** : `ProjectSettings` 63 `env`, 64 `sparse_presets`, `ProjectSettingsSet` 52, 53 : dans le bloc
  63–72 / 52–61, inchangés.
- **Ancienne spec (I8)** : la spec et les vingt-six plans J14 du 2026-12-24 portent l'encart « Remplacé ».
