# Nyris : backlog des fonctions, par ordre de priorité

Nyris sort complet : parité avec Orca, plus les bonnes idées de T3Code. Les jalons se font dans l'ordre ; on coche au fil du développement.

- **Sources** : [stablyai/orca](https://github.com/stablyai/orca) @ `73b63734` et [pingdotgg/t3code](https://github.com/pingdotgg/t3code) @ `e553b5b8`, tous deux MIT. Inventaire du 2026-12-15 : 469 lignes Orca, 81 lignes T3Code.
- **Format** : `- [ ] fonction — orca:<chemin> | t3:<chemin> [tags]`. Le chemin pointe vers le code de référence à lire avant d'implémenter.
- **Tags** :
  - `[cloud]` : demande un backend hébergé que Nyris n'a pas. À remplacer (LAN, Tailscale, ntfy) ou à abandonner.
  - `[undocumented]` : endpoint privé d'un tiers, qui peut casser sans prévenir.
  - `[license]` : composant non MIT. Vérifier avant de copier.
  - `[platform]` : propre à un OS.
  - `[maybe-in-orca]` : idée T3Code peut-être déjà couverte par Orca. À dédoublonner.
- **Mobile** : les sections mobiles vont dans les dépôts `nyris-android` et `nyris-ios` quand ils existeront.

## Ordre des jalons

- **J0** — Socle : un exécutable qui marche, démon et protocole prêts pour le relay
- **J1** — Design system, logo, thèmes clair et sombre, raccourcis
- **J2** — Terminal
- **J3** — Projets et sidebar
- **J4** — Onglets, splits et fenêtres
- **J5** — Git, git graph et hébergeurs
- **J6** — Agents (Claude, Codex…) et limites d'usage
- **J7** — Mode chat
- **J8** — Skills, MCP, plugins et CLI `nyris`
- **J9** — Éditeur et fichiers
- **J10** — Orchestration et tâches
- **J11** — Relay, machines distantes et apps mobiles
- **J12** — Navigateur intégré, émulateur, computer use
- **J13** — Bots et automatisations
- **J14** — Réglages, mises à jour et sortie

## J0 — Socle : un exécutable qui marche, démon et protocole prêts pour le relay

Le protocole et l'authentification sont pensés pour le mobile dès maintenant : brancher le relay plus tard ne doit rien casser.

### Nouveau (hors Orca et T3Code)

- [x] Workspace Cargo : `nyris-app` (GPUI), `nyris-daemon`, `nyris-cli`, `nyris-protocol`
- [ ] L'app GPUI s'ouvre sur macOS, Linux et Windows et se connecte au démon, qu'elle lance s'il ne tourne pas
- [x] Protocole versionné (`nyris-protocol`) : requêtes, événements, flux binaires (terminal), négociation de version
- [ ] Transport abstrait : socket local (Unix / named pipe) d'abord, WebSocket chiffré ensuite pour le relay, même protocole au-dessus
- [ ] Authentification dès le départ : jeton local, appareils appairés avec une clé par appareil, révocables (même si seul le desktop s'en sert au début)
- [x] Schéma du protocole exportable pour générer les clients Kotlin et Swift
- [x] Aucun état durable dans l'UI : tout vit dans le démon (SQLite) ; l'app GPUI est un client comme le mobile
- [x] CI GitHub Actions : build et tests sur les 3 OS, binaires téléchargeables
- [ ] Logs et rapports de crash locaux (démon et app)

## J1 — Design system, logo, thèmes clair et sombre, raccourcis

Posé avant les écrans pour ne pas repeindre l'app deux fois.

### Nouveau (hors Orca et T3Code)

- [x] État de connexion en direct dans la fenêtre (passer en « démon arrêté » sur ShuttingDown/EOF, bouton Réessayer) — revue finale J0
- [x] Direction artistique : références, ambiance, maquettes des écrans principaux avant de les coder
- [x] Logo Nyris : marque, icône d'app pour les 3 OS, versions monochromes, favicon
- [x] Design tokens : couleurs, typo, espacements, rayons, ombres, durées d'animation
- [x] Thème sombre et thème clair soignés, suivi du thème système, contrastes WCAG AA
- [x] Composants sur `gpui-kit` (Apache-2.0, 75+ composants, dock layout) habillés avec nos tokens ; composants maison seulement là où il manque quelque chose
- [x] Jeu d'icônes cohérent, licence compatible MIT
- [x] Moteur de raccourcis : actions nommées, keymap par défaut par OS, `keybindings.json` avec contextes (`when`), rechargement à chaud
- [x] Éditeur de raccourcis dans les réglages : recherche, détection des conflits, capture d'une touche
- [x] Palette de commandes : toutes les actions, avec leur raccourci
- [x] Ergonomie : tout faisable au clavier, focus visible, états vide / chargement / erreur prévus pour chaque écran — posé en J1 (F6, focus visible, états vide/erreur de la coquille) ; à tenir écran par écran

### Orca : réglages liés

- [~] Importer les raccourcis et réglages d'Orca — déplacé en J14 (spec J1 §8)

- [~] Theme, accent, density, UI font, app icon (Classic/Watercolor/Blue), left sidebar tint — orca:src/renderer/src/components/settings — en J1 : thème Système/Clair/Sombre et thèmes utilisateur ; le reste déplacé en J14 (spec J1 §8)
- [x] Fully remappable keybindings (keybinding file) — orca:src/main/keybindings

### T3Code : personnalisation et accessibilité

- [~] Theme engine: custom palettes, custom CSS, background image, VS Code themes imported from OpenVSX, "ask an agent to make a theme", publish a theme — t3:apps/web/src/openVsxThemes.ts — en J1 : thèmes utilisateur JSON rechargés à chaud ; OpenVSX → J2 puis J14 (spec J2 §8), thème par agent → J8, publication et image de fond → J14 (spec J1 §8)
- [~] Custom frontends: point the desktop app at a worktree's dev UI or your own fork build and hot-reload agent UI edits live — t3:docs/user/custom-frontends.md — sans objet pour une app native (spec J1 §8)
- [x] Full keyboard workspace navigation (F6 cycles regions, sidebar and settings by keyboard) — t3:docs/user/keyboard-focus.md
- [x] `keybindings.json` with VS Code-style `when` conditions — t3:apps/server/src/keybindings.ts [maybe-in-orca]

## J2 — Terminal

### Reporté de J1 (spec J1 §8)

- [~] Thèmes VS Code importés d'OpenVSX (palette du terminal et coloration) — déplacé en J14 (réglages et thèmes) : il faut un client réseau, un lecteur d'archives `.vsix` et la conversion des thèmes VS Code (JSON avec commentaires) ; en J2c2, imports Ghostty / Kitty / Warp et fichiers de thème (spec J2 §8)

**Condition de reprise** : fermer, mettre à jour ou relancer l'app ne coupe aucun terminal ; en rouvrant, chaque terminal est là, sortie comprise.

### Orca : terminaux

- [~] xterm-class terminal with GPU acceleration, ligatures, fonts, weight, line height, padding, cursor style/blink — orca:src/renderer/src/components/terminal-pane — J2b, sans ligatures (un glyphe calé par cellule ; ligatures → backlog après J2, spec J2 §8) ; lecteur d'écran : texte visible et ligne du curseur
- [~] Ligatures — orca:src/renderer/src/components/terminal-pane — déplacé en backlog après J2, si demandé : J2b peint un glyphe calé par cellule (spec J2 §8)
- [x] Persistent terminal daemon: sessions survive app quit/update, live daemon handover — orca:src/main/daemon
- [x] Native Rust PTY host (`orca-terminal-host`) owning PTYs across daemon upgrades — orca:native/orca-terminal-host
- [x] PTY process retirement / descendant cleanup, running terminal limit per computer — orca:src/main/pty — J2c2 : plafond de terminaux d'Orca (moitié de la limite de PTY du système, 4096 au plus, 256 si elle est illisible), `terminal.max_terminals` pour le changer, jamais appliqué à la restauration ni à la relance ; fermeture d'un terminal : SIGHUP, 2 s, puis SIGKILL aux descendants de même identité (pid et départ) des groupes du shell et du premier plan, une tâche `nohup` d'arrière-plan survit ; sous Windows, un job par terminal : à la sortie du shell comme à la fermeture du terminal, il est relâché et ce que le shell a lancé hors de sa console (`start notepad`, `code .`) survit, comme `nohup` ; seule la mort du pty-host, shell vivant, tue tout le job
- [x] Shell-ready detection and environment injection for local PTYs — orca:src/main/providers — `/bin/sh` sans intégration : `exit` nu sort avec le dernier statut, le bandeau le montre et Entrée relance
- [~] Default shell + args; Windows PowerShell/cmd/WSL shell choice; Windows administrator mode — orca:src/main/windows [platform] — J2c2, dans `settings.json` (fenêtre de réglages en J14) : `terminal.shell` et `terminal.shell_args` (sans `shell_args`, un shell réglé reçoit `-l` sous Unix, shell de connexion comme le défaut ; avec `shell_args`, bash et PowerShell restent sans intégration, leur argv tel quel ; zsh et fish la gardent, par l'environnement seulement), `terminal.windows_shell` (PowerShell par défaut, version 7 si présente ; `cmd` ; `wsl` avec `terminal.wsl_distro`) ; shell introuvable, ou script `.cmd` / `.bat` qu'un pty-host plus ancien ne lance pas : shell par défaut et un avis dans le terminal ; réglage invalide (`terminal.windows_shell` inconnu, `terminal.shell_args` ou `terminal.max_terminals` du mauvais type) : ignoré, nommé dans un avis du terminal ; scripts `.cmd` / `.bat` lancés par `cmd.exe /d /s /v:off /c`, `"` et `%` refusés plutôt que mal cités ; mode administrateur → J14 : il faut un lanceur élevé signé et un second pty-host élevé, donc l'empaquetage (spec J2 §8)
- [~] ConPTY fallback, Windows job objects, process tree — orca:src/main/windows [platform] — J2c2 : un job object par terminal (sortie du job permise sauf pour les shells msys / cygwin), fermer le terminal relâche le job puis ferme le shell et sa console : les programmes console (`npm run dev`) reçoivent `CTRL_CLOSE_EVENT` et s'arrêtent, comme dans Windows Terminal, ceux lancés hors de la console (`start notepad`, `code .`) survivent ; relance après un redémarrage sans écran effacé (curseur hérité de ConPTY) ; lignes longues : ConPTY les replie sans `\r\n`, elles restent une seule ligne logique sans heuristique ; le recollage des `\r\n` après une ligne pleine, essayé, est retiré : la CI Windows a montré qu'il fusionnait de vraies lignes (spec J2 §8) ; ConPTY de repli (`conpty.dll` embarquée) → J14 : pas d'installateur avant J14 pour livrer `conpty.dll` et `OpenConsole.exe`, le ConPTY du système marche sur les Windows pris en charge (spec J2 §8)
- [x] Split panes (horizontal/vertical), pane titles, active/inactive pane opacity, focus follows mouse — orca:src/renderer/src/components/terminal-pane — J2b : splits, opacité, titre de la fenêtre qui suit le panneau actif ; J2c1 : titres de panneau renommables (Entrée ou clic ailleurs enregistre, Échap annule ; gardés dans la disposition, partagés avec la CLI, en-tête à partir de deux panneaux), focus qui suit la souris (désactivé par défaut), sonnerie visuelle
- [x] Scrollback, search in terminal, copy terminal context, reset terminal — orca:src/renderer/src/components/terminal-pane — J2b : défilement, copier le contexte, effacer, réinitialiser ; J2c1 : recherche dans le démon (1000 correspondances au plus, puis « 1000+ »), sélection au clavier par mode marque (⌘⇧M / Ctrl+Maj+M)
- [~] Link detection with link-action popover, click/middle-click behaviour, open in Orca browser or system — orca:src/renderer/src/components/link-actions — J2c1 : URL `http`, `https`, `file` (OSC 8 d'abord), ouvertes par le navigateur système, liens `file:` montrés dans le Finder / l'Explorateur ; ⌘/Ctrl-clic ouvre, clic simple montre les actions, clic milieu ouvre ; ouvrir dans le navigateur de Nyris → J12, chemins de fichiers cliquables → J9 ; un lien OSC 8 encore ouvert au moment d'un instantané n'y est pas gardé (les caractères écrits après une restauration, avant la fin du lien, sont sans lien) → backlog après J2 : il faut un champ de plus dans l'instantané (spec J2 §8)
- [x] OSC 52 clipboard writes for TUIs (also over SSH), copy-on-select, right-click paste, primary-selection middle-click paste — orca:src/renderer/src/components/terminal-pane — J2c1 : OSC 52 en écriture seulement (96 Kio de texte au plus), accepté seulement si le panneau a le focus dans la fenêtre active, avec un toast ; copier à la sélection désactivé par défaut ; clic droit : collage sous Windows, menu du terminal ailleurs ; clic milieu : collage primaire sous Linux
- [~] Inline images (sixel/iTerm/kitty), dropped/pasted images become file paths — orca:src/renderer/src/components/terminal-pane — J2c1 : fichiers déposés, fichiers copiés dans le Finder / l'Explorateur et images collées deviennent des chemins (image écrite dans un dossier privé neuf `nyris-paste-XXXX/` du dossier temporaire ; Nyris ne purge jamais ces dossiers, le système nettoie son dossier temporaire) ; chemin nu s'il ne contient que `A-Za-z0-9_./@:-` (plus `\` sous Windows), sinon `'…'` (Unix) ou `"…"` (Windows) ; chemin qu'aucune citation ne protège ignoré avec un toast (caractère de contrôle partout ; `\` sous Unix ; `$`, `` ` ``, `%`, `!`, `^`, `"` et guillemets typographiques sous Windows) ; la citation suit l'OS du client ; suivre le vrai shell du terminal (pwsh sous Unix) → J14 ; images inline → backlog après J2 (spec J2 §8)
- [~] Kitty keyboard protocol, macOS Option-as-Alt, JIS Yen→backslash, native key bindings — orca:src/renderer/src/components/terminal-pane — J2b : Option-comme-Alt (un booléen, GPUI ne distingue pas gauche et droite), raccourcis natifs ; J2c1 : protocole clavier kitty (modes gardés par le démon), sans distinguer le pavé numérique (limite de GPUI 0.3) ; JIS ¥ → backlog après J2 (spec J2 §8)
- [x] Terminal themes, separate light theme, minimum contrast ratio, bold-in-bright — orca:src/renderer/src/components/terminal-pane — J2b : One Dark et Tango qui suivent le thème de l'app ; J2c2 : thèmes nommés (`terminal.theme_dark`, `terminal.theme_light`), deux intégrés plus des fichiers JSON de `terminal-themes/` rechargés à chaud
- [x] Import Ghostty config/themes — orca:src/main/ghostty — J2c2 : commande « Importer la configuration d'un terminal… », réglages du terminal et palette seulement, ce qui n'a pas d'équivalent est listé « ignoré » ; inclusions limitées au dossier de la configuration ; 16 couleurs de base seulement ; une paire `theme = light:A,dark:B` est refusée avec une note (un import porte un seul thème)
- [x] Import Kitty config/themes — orca:src/main/kitty — J2c2 : même commande et mêmes règles
- [x] Import Warp YAML themes (auto-discover folder) — orca:src/main/warp-themes — J2c2 : dossier de thèmes découvert (sous Windows, les deux emplacements sont regardés : celui d'Orca et `%LOCALAPPDATA%\Warp\themes`), lecteur YAML minimal sans ancres, lecture bornée
- [x] Terminal config import preview (choose file, preview settings changes) — orca:src/main/terminal-config-import — J2c2 : source découverte ou fichier choisi, aperçu obligatoire des seules valeurs qui changent, une case par ligne ; le thème importé est écrit dans `terminal-themes/` sous un nom libre, ou un thème identique déjà là est repris
- [x] External palette watcher (follow OS/terminal palette changes) — orca:src/main/theme — J2c2 : palette « Externe », choisie par son nom dans `terminal.theme_dark` ou `terminal.theme_light` plutôt qu'appliquée d'office ; lue dans `$XDG_CONFIG_HOME/nyris/theme.toml`, sinon dans le thème courant d'Omarchy, relue 150 ms après le dernier changement ; un fichier invalide garde la dernière bonne palette
- [~] Quick Commands: saved terminal commands and agent-prompt presets, global or per project, synced to mobile — orca:src/renderer/src/components/terminal-quick-commands — J2c1 : liste globale dans `settings.json`, relue à chaque ouverture du menu (palette et clic droit) ; liste vide : l'entrée « Aucune commande rapide — modifier les réglages » ouvre `settings.json` ; type « invite d'agent » fait en J6b (voir « Quick Commands de type « invite d'agent » »), synchronisation vers le mobile → J11 (spec J2 §8) ; par projet fait en J3c (voir « Quick Commands par projet »)
- [~] Floating terminal / Floating Workspace (global terminal, browser, markdown tabs not tied to a repo) — orca:src/renderer/src/components/floating-terminal — J2c2 : terminal flottant superposé à la fenêtre principale (comme Orca), ⌘⌥A / Ctrl+Alt+A ou la palette, ses panneaux dans la disposition `floating`, position non gardée d'un lancement à l'autre ; sous Windows, avec une disposition de clavier où AltGr+A tape un caractère (« ą » en polonais), Ctrl+Alt+A ne fait rien tant qu'un terminal a le focus : passer par la palette ou changer le raccourci ; onglets navigateur et Markdown du « Floating Workspace » → J12 et J9 (spec J2 §8)
- [x] Shell history scoped per worktree — orca:src/renderer/src/components/terminal-pane — déplacé en J5 (spec J2 §8) ; J5a : un historique par espace (`HISTFILE` de zsh et bash, session de fish), `terminal.history_scope` (`workspace` par défaut, ou `global`) ; un terminal hors projet garde l'historique global
- [x] Hidden-terminal parking (save memory from inactive tabs), hidden output replay — orca:src/renderer/src/components/terminal-pane — J2c2 : le terminal flottant caché lâche ses vues (rien n'est peint ni gardé côté app), son écran revient de l'instantané du démon ; J4a : stationnement des onglets cachés (voir J4, « Stationnement des terminaux des onglets cachés »)
- [~] Standalone terminal window — orca:src/renderer/src/components/standalone-terminal — déplacé en J10 : chez Orca, `standalone-terminal` est un terminal miroir pour les cartes du tableau de bord (`open-standalone-terminal.ts`), pas une fenêtre ; la vue de terminal est déjà autonome ; une vraie fenêtre système de terminal, si elle est demandée, viendra avec les fenêtres (J4) (spec J2 §8) ; J4c : une fenêtre d'onglets la donne (un onglet de terminal dans sa propre fenêtre système)
- [~] Terminal process caps on Linux servers (process ceiling, memory/swap max) — orca:src/main/server [platform] — déplacé en J11 : Orca les range sous `src/main/server`, pour les machines distantes qui font tourner beaucoup d'agents ; le poste de bureau n'en a pas besoin (spec J2 §8)
- [~] Close-terminal-with-running-process confirmation; quit and stop all sessions dialog — orca:src/renderer/src/components/terminal-pane — J2c1 : confirmation avant de fermer un panneau occupé (groupe au premier plan ≠ shell ou dernier repère OSC 133 C ; sonde de 4 s, inconnu → on demande), activée par défaut, « Ne plus demander » ; dialogue « quitter et arrêter toutes les sessions » écarté : les terminaux survivent à l'app par conception, `nyris daemon stop` reste (spec J2 §8)
- [~] Wayland/X11 clipboard helper — orca:native/wayland-clipboard [platform] — écarté : l'aide d'Orca contourne un bogue d'Electron, GPUI parle à Wayland et X11 directement ; à vérifier à la main sous Linux, non vérifié en J2c2 faute de machine (spec J2 §8)

## J3 — Projets et sidebar

### Reporté de J2 (spec J2 §8)

- [x] Quick Commands par projet — J3c : une entrée de `quick_commands` peut porter `"project": "<id>"` ; le menu d'un panneau montre les globales, puis celles du projet de son espace, puis les `commands` de `nyris.yaml`/`orca.yaml` une fois approuvées (confiance de sorte `commands`) ; non approuvées, une entrée « Commandes de <fichier> non approuvées — revoir » ouvre l'invite ; le terminal flottant n'a que les globales

### Orca : projets, dépôts et worktrees

- [x] Importer les projets et worktrees déjà déclarés dans Orca

- [x] Add a repo/project by path (git repo or plain folder) and show it in the left sidebar — orca:src/main/workspaces — ajout par chemin et barre de gauche faits en J3b, clonage en J3c
- [x] Clone a repository from URL / create a new git repo from "Add project" — orca:src/main/workspaces — création d'un dépôt faite en J3b ; clonage en J3c (opération annulable avec progression, identifiants de l'URL masqués partout, dossier de repli `<nom>-2`, projet déjà déclaré reconnu)
- [x] Multi-repo projects (project groups) and nested-repo import from a folder scan, with gitignore-aware discovery — orca:src/main/project-groups — J3d : groupes imbriqués, « Ajouter un dossier… » (parcours sur trois niveaux, `.gitignore` lu, projets séparés ou groupe adossé au dossier), « Réanalyser le dossier » ; un projet sur plusieurs dépôts → J5 (ligne T3Code « Multi-repo projects »)
- [~] Folder workspaces (non-git) and task folders with coordinated worktrees across member repos — orca:src/main/project-groups — espaces dossier (racine d'un groupe adossé à un dossier, projet dossier) faits en J3d ; dossiers de tâches (worktrees coordonnés sur plusieurs dépôts) → J5
- [~] Per-host project setups (import existing folder / clone / provisioned) so one project lives on several machines — orca:src/main/workspaces — modèle fait en J3a (emplacements `host_id`, `setup_state`, `setup_method`) ; mise en place sur une autre machine → J11 (spec J3 §8)
- [x] Create a git worktree per task in the background, with start-from picker (branch / PR / issue / base ref) — orca:src/main/workspaces — J3c : ⌘N, création en opération annulable (ligne en attente, puis carte), depuis une base ou une branche existante (locale ou distante) ; J5d : départ d'une PR, d'une MR ou d'une issue GitHub/GitLab (tête récupérée et vérifiée, branche `pr-<n>` sans amont pour un fork)
- [~] Create dialog: project, "Run on" host, agent, prompt, model/effort, linked GitHub/GitLab/Linear/Jira item, sparse preset — orca:src/renderer/src/components/new-workspace — J3c : projet, nom, base, branche, setup, parent, note ; hôte → J11, J6b : section repliable « Agent » (fermée par défaut ; case « Lancer un agent », agent, invite, modèle, effort ; démon sans agents : absente), J5d : PR, MR ou issue GitHub/GitLab liée (Délier dans les détails), Linear et Jira → J10, préréglage sparse → plus tard (ligne « Sparse-checkout »)
- [~] Smart create modes: Smart / GitHub / Linear / GitLab / Branch / Name — orca:src/renderer/src/components/worktree-creation — modes « Branche » et « Nom » faits en J3c (onglets du dialogue) ; J5d : modes « Smart » (toutes les sources), GitHub et GitLab (`#412`, `!45`, URL, texte ; nom et branche tirés du titre) ; Linear → J10
- [~] Auto-generated workspace names (marine creatures or custom prefix) and emoji workspace names — orca:src/renderer/src/components/workspace-emoji — J3c : créatures marines par paliers ou préfixe choisi, nom retiré après suppression ; emoji dans le nom affiché par le sélecteur du système (F2, J3b), sans sélecteur propre
- [~] Branch prefix settings and auto-rename branch / workspace title from the agent's first work — orca:src/main/agent-hooks — préfixe de branche (utilisateur git, personnalisé ou aucun) fait en J3c ; renommage par l'agent → J6
- [x] Default base ref per repo, refresh local base ref on create, search refs — orca:src/main/git — J3c : base détectée ou choisie dans « Réglages du projet », branche locale avancée à la création si elle suit sans diverger, recherche des références dans le dialogue
- [ ] Sparse-checkout presets (pick directories) for huge monorepos — orca:src/renderer/src/components/sparse
- [x] Shared directories / `.worktreeinclude` copy of gitignored files (APFS clone-copy or symlink) into new worktrees — orca:src/main/workspace-hooks — J3c : dossiers partagés liés (jonction en repli sous Windows), seulement s'ils sont ignorés par git ; `.worktreeinclude` copié sans jamais écraser, borné à 2 Gio et 50 000 entrées ; liens retirés avant toute suppression
- [~] `orca.yaml` per-repo config: setup/archive scripts, setupAgentStartupPolicy, issueCommand, defaultTabs, sharedDirectories, environmentRecipes — orca:src/main/workspace-hooks — J3c : `nyris.yaml` ou `orca.yaml` lus (scripts, `sharedDirectories`, `commands`) ; `defaultTabs` lus et comptés dans l'empreinte de confiance ; J4b : `defaultTabs` ouverts à la création (titre, couleur ramenée aux 9 tons, commande lancée une fois approuvée, 10 au plus) ; `setupAgentStartupPolicy` lu et gardé, montré ; J6b (démon) : appliqué, `wait-for-setup` retient l'agent et les commandes des `defaultTabs` jusqu'à la réussite du setup (repli `agents.setupStartup` de `settings.json`) ; J5d : `issueCommand` (surchargé par `.orca/issue-command`, confiance à part sur l'empreinte exacte, `{{issue}}` et `{{artifact_url}}` validés et cités, écrit à l'invite d'un onglet ; J6b (démon) : un agent demandé avec l'élément la remplace, l'URL validée en invite ; J6b (dialogue) : choix « Lancer un agent » (défaut si l'agent par défaut est installé et activé, invite préremplie de l'URL) ou « Commande du dépôt ») ; `environmentRecipes` ignoré
- [x] Setup script runner on worktree create (with trust prompt, wait-for-setup or start-immediately) and archive script on removal — orca:src/main/workspace-hooks — J3c : setup dans un terminal « Setup » de l'espace, après approbation de son empreinte (confiances d'Orca importées), « Relancer le setup » ; archive dans un terminal « Archive » avant la suppression, arrêtée au bout de 120 s ; « attendre le setup avant l'agent » : J6b côté démon (`wait-for-setup`, bandeau « Setup en échec : agent non lancé », « Lancer quand même ») ; agent choisi dans le dialogue « Nouvel espace » (J6b)
- [x] Setup-script prompts in sidebar + script editor rows for repo hooks — orca:src/renderer/src/components/script-editor — J3c : invite de setup détecté (gestionnaire de paquets, Conductor) dans la barre ; scripts locaux et politiques dans « Réglages du projet »
- [x] Parent/child worktree lineage ("N children" chip, nested workspaces) — orca:src/main/workspaces — parent choisi à la création en J3c ; J3d : enfants sous leur parent (même section, instances égales), « N enfants » repliable, ← vers le parent, « Définir le parent… », « Retirer du parent » ; inférence de la lignée → J10
- [~] Sidebar worktree cards with agent status dots, PR/issue badges, unread state, pinned worktrees, compact/V2 card styles — orca:src/renderer/src/components/sidebar — cartes v2 et compactes, vivacité, non-lu et épinglés faits en J3b ; pastilles d'agent → J6, J5d : pastille de la PR (`#412`, `!45`, état, vérifications, grisée si périmée)
- [x] Sidebar organization: groups, drag-reorder, sort order, hide/unhide projects, external (non-Orca) worktree visibility — orca:src/renderer/src/components/sidebar — tri et masquage des projets en J3b ; J3d : groupes, glisser-déposer et Alt-↑/↓ (passage au tri manuel), worktrees externes (« N worktrees masqués », « Garder masqué »), filtres ; sources de worktrees personnalisées et défauts globaux de visibilité → J14
- [~] Workspace status (custom card status) and worktree comments/checkpoints published by agents — orca:src/renderer/src/components/sidebar — statuts réglables (`settings.json`), sélecteur « Statut… », regroupement par statut et notes faits en J3d ; éditeur des statuts → J14 ; notes publiées par les agents → J8
- [ ] Workspace Board (Kanban of workspaces) — orca:src/renderer/src/components/sidebar — **écarté** (spec J3 §8) : Orca le retire, le regroupement par statut le remplace ; s'il revient, ce sera un onglet (J4)
- [x] Sleeping / hibernated workspace filter — orca:src/renderer/src/components/sidebar — J3d : « Mettre en veille… » (terminaux fermés), filtre « Masquer les espaces en veille » ; agent qui garde l'espace éveillé → J6
- [x] Delete workspace (with confirmation, preserved branches, archive hook) — orca:src/renderer/src/components/sidebar — J3c : ⌘⇧⌫ (fn-⌫ / ⌫ dans la barre, toujours confirmés), état relu (fichiers sales, « Forcer »), terminaux fermés, script d'archive approuvé, branche fusionnée supprimée, sinon gardée avec un toast, commits détachés sauvés dans une branche ; J6b : sessions d'agents de l'espace closes (`workspace_deleted`), gardées dans l'historique
- [~] Automatic workspace cleanup rules (preview / run / report) — orca:src/renderer/src/components/workspace-cleanup — J5e : « Aperçu du nettoyage » et règles (fusionné, inchangé, inactif : veille ou suppression), passage horaire qui ne fait que proposer et mettre en veille, suppression toujours confirmée (preuves relues, jamais `--force`), issue par espace, refus gardé tant que les preuves ne changent pas, branches fusionnées gardées proposées (⌘Z les rend) ; J5d : un espace dont la PR ou la MR est ouverte (résumé en cache, périmé compris, ou ligne du cache de son lien ou de sa branche avant le premier tour de la cadence) est gardé, sa PR nommée dans l'aperçu, l'hébergeur relu en lecture de fond à chaque aperçu demandé ; règle « PR fusionnée » : une PR fusionnée dont la tête est le HEAD de l'espace le rend « fusionné », même sans preuve locale ; CLI → J8
- [x] Workspace disk usage view ("See where workspace storage goes") — orca:src/renderer/src/components/workspace-space — J5e : onglet « Espace disque » (taille, récupérable, dernière activité, tri), mesure quotidienne en basse priorité et « Mesurer », « Supprimer (n)… » par le dialogue de J3c ; J5d : colonne « PR » (numéro et état de la PR ou de la MR en cache)
- [~] Repository icons: emoji, uploaded image, website favicon, GitHub avatar, autodetect + badge color — orca:src/main/repository-icons — J3d : lettres, emoji, icône du jeu, image (PNG, WebP, normalisée), détection locale et 8 couleurs ; favicon distant et avatar GitHub → J5 ; détection côté démon (hôtes distants) → J11
- [~] Listening-port detection per workspace and open forwarded URLs in browser — orca:src/main/ports — J5e : ports à l'écoute rattachés à leur espace (`lsof`, `/proc`, `netstat`), panneau Ports (⌘⇧I), « Ouvrir dans le navigateur », « Copier l'URL », « Arrêter le processus… » confirmé ; transfert de port → J11 ; `nyris ports` → J8
- [ ] Per-worktree localhost hostnames to tell dev servers apart in browser tabs (opt-in) — orca:src/main/ports
- [ ] Project environment variables and secrets from OS keychain, AWS Secrets Manager or 1Password — orca:src/main/credentials
- [ ] Migrate from Conductor (detect worktrees, move scripts, resume sessions) — orca:docs/site/content/docs/migrate-from-conductor.mdx
- [ ] Folder trust: start agents without per-agent trust prompts (or "let each agent ask" per repo) — orca:src/renderer/src/components/agent-workspace-trust
- [~] Workspace references: attach review/issue URLs to a workspace, find workspaces by URL or issue key — orca:src/cli/references — J5d : PR, MR ou issue liée à l'espace (adresse validée : hôte et dépôt du projet), montrée dans les détails, déliable ; recherche par URL ou clé → J8

## J4 — Onglets, splits et fenêtres

**Condition de reprise** : après un redémarrage de la machine ou du démon, projets, onglets, splits, onglet actif et historique des terminaux sont restaurés.

### Reporté de J2 (spec J2 §8)

- [x] Stationnement des terminaux des onglets cachés (mémoire libérée, sortie rejouée au retour) — J4a : un onglet caché lâche ses vues après 30 s, les 4 onglets cachés les plus récents restent chauds 5 min ; au retour, l'écran revient de l'instantané du démon, et un terminal sorti en erreur entre-temps montre son bandeau

### Orca : onglets, panneaux, navigation, fenêtres

- [~] Tab bar per worktree (terminal, chat, editor, diff, browser, PR, plugin tabs), pinned tabs, tab hover card, auto-generated tab titles — orca:src/renderer/src/components/tab-bar — J4a : onglets de terminaux, épinglés, carte au survol, titres automatiques (J6b : titre de session de l'agent du panneau actif avant le titre du programme, un titre choisi par l'utilisateur gagne toujours ; style « relancé » et menu « Copier l'identifiant de session » d'un onglet d'agent ; bandeaux de reprise au-dessus du terminal) ; J5b : onglets de diff (« Δ app.rs », « Δ Modifications (12 fichiers) ») et de conflit ; J5c : onglet « Graphe » (graphe des commits d'un espace) ; J5d : onglet de PR ou de MR (page de revue) ; les autres sortes d'onglets → J4b, J6–J12
- [ ] Tab groups across worktrees and pinned boundaries — orca:src/renderer/src/components/tab-group
- [~] Split anything: drag tabs into splits with agents, terminals, browsers, diffs — orca:src/renderer/src/components/pane-resize — J4b : glisser un onglet ou un panneau sur un bord (split), un panneau vers la barre (onglet), séparateurs au clavier, zoom et égalisation ; les vues typées sont lues, montrées en emplacement, transportées et fermées ; agents, navigateurs, diffs → J5–J12
- [x] Multiple windows; move/tear a tab into another window — orca:src/main/window — J4c : « Nouvelle fenêtre » (⌘⇧N sous macOS, menu et palette partout), un espace par fenêtre complète (jamais montré par deux) ; un onglet part dans une fenêtre d'onglets par son menu, par « Déplacer l'onglet vers une nouvelle fenêtre » ou lâché hors de la fenêtre (arrachement), y revient par « Revenir à la fenêtre principale » ; aucun terminal lancé ni tué
- [x] Workspace "space" window (pop a workspace into its own window) — orca:src/renderer/space.html — J4c : « Déplacer l'espace vers une nouvelle fenêtre » (menu « Fenêtre », palette des commandes), « Ouvrir dans une nouvelle fenêtre » au menu de la carte et « Ouvrir dans une nouvelle fenêtre… » dans la palette ⌘J ; le `space.html` d'Orca est la vue de l'espace disque
- [x] Session restore on relaunch: worktrees, splits, scrollback, focused tab — orca:src/main/persistence — J4a : onglets, splits, onglet et panneau actifs, historique des terminaux, après un arrêt du démon comme après un redémarrage de la machine ; J4c : toutes les fenêtres (complètes et d'onglets, `ui.windows`), leur taille, leur état (plein écran compris), leur écran et leur position, la fenêtre au premier plan ; écran débranché : écran principal, fenêtre centrée ; sous Wayland, taille et état seulement
- [ ] Quick Open (Cmd-P) files — orca:src/renderer/src/components/editor
- [~] Worktree Jump Palette (Cmd-J) across all repos and hosts, filters, quick actions, create-worktree row — orca:src/renderer/src/components/cmd-j — J4d : espaces, projets, groupes, onglets, création, actions locales ; hôtes → J11, J5d : indices `#412` / `!45` de l'instantané, « Créer un espace depuis #n », actions rapides (Revue, navigateur, relance), « needs you » → J6, fichiers → J9
- [ ] New-tab omnibox (tabs, history, URLs, search engine) — orca:src/renderer/src/components/browser-pane
- [ ] App rail (left icon rail) with customize, overflow, auto-hide — orca:src/renderer/src/components/app-rail
- [~] Right sidebar: file explorer, source control, checks, hosted review, ports, AI vault (session history), plugin panels — orca:src/renderer/src/components/right-sidebar — J5a : barre de droite par fenêtre complète (⌘L, région F6, largeur gardée dans `ui.windows`) et panneau Modifications ; J5d : panneau Revue (vérifications, journaux, fils non résolus, relance, envoi des échecs), bande réordonnable et masquable, J5e : panneau Ports (⌘⇧I), explorateur de fichiers → J9, historique des sessions → J7, panneaux de plugins → J8
- [~] Status bar: accounts/usage roster, git blame, caffeinate, host connections, resources, workspace storage, updates, plugins — orca:src/renderer/src/components/status-bar — J4d : cadre à éléments et Ressources ; comptes et usage → J6, git blame → J9, caffeinate → J6, connexions d'hôtes → J11, J5e : élément « Espace disque », mises à jour → J14, plugins → J8 ; J5a : élément « Branche » (branche, ↑ ↓ de l'amont, ouvre Modifications) ; J5d : élément « Hébergeur » (masqué quand tout va bien, dialogue « Hébergeurs » : comptes, budget d'API, « Se connecter à … »)
- [x] Ctrl-Tab recent-tab order, next/prev tab across all types / same type — orca:src/main/keybindings — J4a : onglet suivant / précédent (⌘⇧] ⌘⇧[ sous macOS, Ctrl-PgSuiv / PgPréc partout) ; J4b : Ctrl-Tab (surcouche des onglets récents, `tabs.ctrl_tab_order`) et onglet de même sorte (⌘⌥] ⌘⌥[ sous macOS)
- [~] Application menu (macOS dead-key handling, reload/devtools items, GPU acceleration about panel) — orca:src/main/menu — J4d : Fichier / Affichage / Fenêtre ; J4c : « Nouvelle fenêtre » dans Fichier ; dans Fenêtre, déplacer l'espace ou l'onglet vers une nouvelle fenêtre, « Revenir à la fenêtre principale » et la liste des fenêtres (titre, coche sur l'active) ; touche morte : garde sur `NSMenu` posée sans condition de version (la sonde plante sans elle sous macOS 27.0.1), ^ puis e dans l'app à vérifier à la main ; Recharger / DevTools et panneau GPU écartés
- [~] macOS two-finger history swipe — orca:native/macos-history-swipe [platform] — J4d : historique des espaces sur `MouseButton::Navigate` ; geste à deux doigts → J14
- [~] Per-window title status (needs-you indicator in window title) — orca:src/main/window — J4c : titre « <espace> — <onglet> » (fenêtre complète) ou « <onglet> — <espace> » (fenêtre d'onglets), précédé de `● ` quand un onglet de la fenêtre est non lu, ou, pour une fenêtre complète, quand un espace vivant qu'aucune fenêtre complète ne montre l'est ; « travaille » et attention des agents → J6
- [x] Secondary/companion window zoom, UI zoom — orca:src/main/window — J4d : zoom de l'interface ; zoom propre à une fenêtre compagne écarté

## J5 — Git, git graph et hébergeurs

### Reporté de J2 (spec J2 §8)

- [x] Historique du shell par worktree — J5a : par espace, voir J2

### Nouveau (hors Orca et T3Code)

- [~] Git graph façon GitKraken (inspiration visuelle seulement, GitKraken est propriétaire) : branches en couleurs, toutes les branches, remotes et tags, défilement fluide sur 100k+ commits — J5c : onglet « Graphe » (⌘⇧H sous macOS, menu Affichage et palette partout), couloirs en 8 tons, portée par défaut (branches locales, amonts suivis, bases et HEAD des espaces), distants et tags cochables, lu par pages autour de ce qui est visible (squelette, jamais d'écran vide) ; le nœud du HEAD de l'espace porte un anneau neutre (pas d'ambre) ; historique tronqué au budget mémoire du démon ou commits illisibles sautés dits par une ligne visible (« Historique tronqué », « N commits illisibles ignorés ») ; bancs sur un dépôt synthétique de 150 000 commits : première page 194 ms, flux complet 1,2 s, page de 300 lignes 0,6 ms (médiane, p95 1,4 ms), image de 60 lignes 2,5 ms, mémoire du démon 27 Mio pour un graphe (cible 64 Mio ; segments rejoués par page, jamais gardés), registre des graphes plafonné à chaque ouverture (8 graphes, 256 Mio) ; mesuré, pas vu : le défilement sans saccade reste à vérifier à la main sur un vrai dépôt de 100k+ commits
- [x] Graph : détail d'un commit (fichiers, diff), recherche, filtres par branche et par auteur — J5c : volet du détail (auteur, committer, parents, message, fichiers, signature : « Signature non vérifiée » dans un emplacement non approuvé, « Signé, clé non approuvée » pour une clé valide sans confiance), recherche de texte, de sha et dans le code (`-S`), filtres par branche, par auteur (liste plate), premier parent et ordre par date ; J5b + J5c : un clic sur un fichier du détail, ou Entrée dans sa liste (arrêt de Tab, ↑/↓ d'un fichier à l'autre), ouvre son diff dans le commit (contre le premier parent, ancien nom d'un renommage compris) en onglet
- [x] Graph : actions au clic droit (checkout, branche, tag, cherry-pick, revert, reset, rebase) et glisser-déposer pour merge / rebase — J5c : menu d'un commit et de chaque étiquette (clic droit ou Maj-F10), plan montré puis confirmé quand il le faut ; une branche glissée sur une ligne : menu « Fusionner » / « Rebaser » avec aperçu de conflits (aperçu d'une fusion), rien ne part sans choix ; masqués : « Comparer avec la copie de travail » et « Pousser » une branche extraite nulle part
- [x] Graph : stashes, worktrees et PR affichés sur le graphe — J5c : stashes au-dessus de leur base, badge de chaque espace sur son HEAD ; J5b + J5c : « Voir le diff » d'un stash (diff combiné contre sa base, en onglet) ; J5d : pastille « #412 » (« !45 ») sur la branche de tête d'une PR ouverte, lue dans le cache du démon, « Ouvrir la PR #412 »
- [x] Résolution de conflits à 3 volets — J5b : volets Actuel et Entrant (lecture seule, libellés par rôle) au-dessus du Résultat éditable ; boutons Actuel, Entrant, Les deux et Base (Base seulement avec un conflit diff3) sur le bloc courant, annulables par ⌘Z ; F7 / Maj-F7 de bloc en bloc ; ⌘S (Ctrl-S ailleurs) enregistre, « Marquer résolu » indexe et refuse un marqueur restant (« Marquer quand même ») ; un enregistrement n'est pas journalisé (pas d'« Annuler » de Nyris ; `git checkout --conflict` rend les marqueurs) ; fichier changé sur le disque depuis sa lecture : refus et « Recharger » ; gros fichier : le résultat seul ; lien symbolique ou caractères cachés autres que les espaces insécables : lecture seule, avec « Ouvrir dans l'éditeur du système »
- [x] Annuler la dernière opération git (via le reflog) — J5a : opérations faites depuis Nyris, journal du démon recoupé par le reflog ; avec une interface en J5a : commit, modification, abandon, tirer, stash, « Créer une branche ici » ; journalisées et annulables côté démon, interface en J5c : extraction, tags, réinitialisation, fusion, rebase, cherry-pick, revert ; toast « Annuler » de 8 s après un commit, une modification ou un abandon, ⌘Z dans Modifications, menu « Git » et palette ; plan montré puis confirmé ; jamais un push ni une opération du terminal ; J5c : ⌘Z dans le graphe (espace de la dernière action lancée de là) et toast « Annuler » après une action du graphe que le démon a journalisée

### Orca : git, source control et revue

- [x] Source control panel: stage/unstage, commit, amend, push (force-with-lease), pull, branch state, upstream compare, tree/list view — orca:src/main/source-control — J5a : Modifications (Conflits, Indexés, Modifiés, Non suivis ; arbre ou liste), indexer, retirer, abandonner (Espace, Suppr, menu de la ligne), valider et modifier le dernier commit (⌘↩), pousser (forcer : `--force-with-lease --force-if-includes`), tirer, récupérer, publier, synchroniser, branche et amont (↑ ↓) dans l'en-tête ; J5b : diff d'un fichier sur Entrée, indexer, retirer ou abandonner un bloc depuis le diff
- [ ] AI commit message / PR title+body / branch name generation via your agent, per-repo AI action recipes — orca:src/main/text-generation
- [x] Diff viewer: combined diff, side-by-side, image compare, HTML preview, whitespace, collapse unchanged, word wrap, file tree, encodings — orca:src/renderer/src/components/editor — J5b : onglet de diff d'un fichier ou de tout l'espace (sources : modifications, index, espace contre HEAD, branche contre sa base ; commit et plage prêts pour J5c), unifié ou côte à côte, retour à la ligne (⌥Z), « Ignorer les espaces » (`-w`, sans action de bloc), lignes inchangées repliées, « Afficher tout le fichier », mots changés, coloration de 13 langages ; indexer, retirer et abandonner un bloc (abandon annulable) ; diff combiné avec liste des fichiers en arbre, chargé à la demande (6 fichiers à l'ouverture, 3 lectures à la fois, un fichier de plus de 10 000 lignes changées sur un clic), relu en direct sauf dans un clone partiel, F7 / Maj-F7 de bloc en bloc, ⌘F dans les fichiers chargés seulement ; images png, jpg, gif, webp, bmp et ico en « Avant » / « Après » (40 Mpx au plus, première image d'une animation) ; un SVG est montré en diff de texte, jamais rendu ; plafonds : patch de 8 Mio, 120 000 lignes d'un côté ou 6 M caractères, blob de 10 Mio, au-delà « Ouvrir dans l'éditeur du système » et « Copier la commande git diff » (quand chaque mot se cite sans risque dans le shell de l'OS) ; caractères cachés (bidi, contrôle, blancs exotiques) montrés échappés, avec un bandeau ; encodages : UTF-8, sinon windows-1252 supposé (bandeau), UTF-16 et UTF-32 montrés comme binaires ; aperçu HTML → J12, détection fine d'encodage et choix manuel → J9
- [x] Annotate AI diff: inline line/multi-line review notes, send batch to agent, reply/resolve — orca:src/renderer/src/components/diff-comments — J5b : note sur une ligne, une sélection de lignes ou le fichier (⌘⇧A, « + » de la gouttière), en carte sous la ligne ; modifier, résoudre, supprimer ; gardées par le démon (redémarrage compris) et oubliées avec leur espace ; « Tout envoyer », « Copier », « Tout résoudre » ; réponses d'agent → J8
- [x] Review notes delivery to agents — orca:src/renderer/src/components/notes — J5b : « Tout envoyer » colle les notes ouvertes (format des notes d'Orca, chemins et corps échappés) en collage encadré dans un terminal de l'espace, sans Entrée ; un programme sans collage encadré (mode 2004) ou aucun terminal : texte copié et avis ; plus de 1 Mio : rien n'est envoyé, l'avis offre « Copier » ; une note n'est « envoyée » qu'après l'accusé du démon ; cible « agent » (catalogue, suivi de livraison) → J6
- [ ] AI vs human line attribution in diffs — orca:docs/site/content/docs/review/attribution.mdx
- [x] Git Graph view — orca:src/renderer/src/components/editor — J5c : voir « Git graph façon GitKraken » plus haut
- [x] Merge conflict review/resolution — orca:src/renderer/src/components/editor — J5b : vue de conflit à 3 volets (voir plus haut), ouverte depuis Modifications ou depuis le diff d'un fichier en conflit (« Ouvrir la vue de conflit », diff d'un fichier et diff combiné) ; « Envoyer au terminal » ; conflits ajout/suppression : garder un côté ou « Le supprimer » ; invites d'agent pour résoudre → J6
- [ ] Inline git blame (editor + status bar) — orca:src/renderer/src/components/editor
- [x] Detached HEAD badge, base ref picker — orca:src/renderer/src/components/source-control — J5a : badge « Détachée à <sha> » avec « Créer une branche ici », « Base : <réf> ▾ » dans l'en-tête de Modifications
- [x] Commit signing (incl. SSH signing), git username per host — orca:src/main/git — J5a : commits signés selon la configuration git (GPG ou SSH), échec de signature dit en clair (`signing_failed`) ; identité absente dite (`git_identity_missing`) ; nom d'utilisateur git pour le préfixe des branches depuis J3c
- [x] Git command runner with worktree mutation state, partial-clone/object quarantine — orca:src/main/git — J5a : exécuteur (git ≥ 2.38, files d'admission, réseau jamais tué, secrets masqués, configuration neutralisée tant que l'emplacement n'est pas approuvé), état de mutation (opération en cours lue dans le dossier git, verrou par espace), les lectures d'arrière-plan d'un clone partiel ne téléchargent rien (git 2.44 et plus, ou ses versions corrigées) ; un diff ouvert par l'utilisateur peut récupérer un objet ; J5c : quarantaine des objets pour l'aperçu de fusion (`merge-tree` écrit dans un dossier jetable, le dépôt lu en alternatif)
- [ ] Stacked PRs and task-folder multi-repo reviews, PR templates, linked issues — orca:src/main/source-control
- [x] Hosted review (PR/MR) page in a tab: conversation, files, checks, comments, reviewers, edit, mentions, auto-merge — orca:src/renderer/src/components/pull-request-page — J5d : page de PR (GitHub) et de MR (GitLab) en onglet : conversation, fichiers, vérifications, commentaires de ligne, relecteurs, modification du titre et de la description, mentions `@`, approbation, fusion et fusion auto liées à la tête vue ; corps sur stdin, Markdown sûr
- [~] Checks panel: CI status, send failing check / review comment back to agent — orca:src/renderer/src/components/right-sidebar — J5d : panneau Revue (état, vérifications groupées, journaux, relance liée à la tête), échecs envoyés au terminal de l'espace dans un cadre non fiable (aperçu d'abord) ; à un agent → J6
- [x] Open changed files / diffs as tabs (`orca file open-changed`) — orca:src/cli/files — J5b : « Ouvrir les modifications en onglets » (palette, menu Git sous macOS), un onglet de diff par fichier, confirmation au-delà de 20 ; un onglet déjà ouvert sur le même fichier est réactivé ; commande `nyris file open-changed` → J8

### Orca : hébergeurs git

- [x] GitHub via `gh` CLI: PRs, checks, comments, issues, Actions, merges, API budget view — orca:src/main/github — J5d : PR (lecture, création, actions), vérifications et journaux Actions, commentaires, issues (espace depuis une issue), fusions, budget d'API par hôte (barre d'état, dialogue « Hébergeurs ») ; jamais de jeton sur l'argv
- [ ] GitHub Projects (v2) views: table, board, roadmap, field edits, issue types — orca:src/renderer/src/components/github-project
- [~] GitLab via `glab`: MRs, issues, pipelines/jobs graph, project lookup — orca:src/main/gitlab — J5d : MR (lecture, création, actions), issues, jobs des pipelines groupés par étape, projet en sous-groupes ; pipelines en graphe → J14
- [ ] Bitbucket Cloud (email+API token or access token): PRs — orca:src/main/bitbucket
- [ ] Azure DevOps: repo lookup, PR creation — orca:src/main/azure-devops
- [ ] Gitea/Forgejo: PR creation and scanning — orca:src/main/gitea
- [ ] OAuth token refresh for git hosts — orca:src/main/host-oauth
- [ ] GitHub/GitLab item dialogs (open issue/PR details from Tasks) — orca:src/renderer/src/components/github-item-dialog

### T3Code : source control et revue

- [ ] PR review guides: an agent-written walkthrough of a PR's changes in reading order — t3:apps/server/src/review/ReviewService.ts
- [ ] PR watching: the thread watches its linked PR and reacts to CI and bot review findings — t3:docs/user/source-control.md [maybe-in-orca]
- [ ] Multi-repo projects: one project over several repos/submodules with a custom worktree layout and cross-repo commit/PR — t3:docs/user/multi-repo-projects.md [maybe-in-orca]
- [~] Pluggable forge packages (Forgejo, Bitbucket, Azure DevOps, GitCafe, Cursor Origin, TanStack Source) behind one source-control interface — t3:packages/source-control-core [maybe-in-orca] — J5d : deux fournisseurs (GitHub, GitLab) derrière une énumération du démon ; les autres forges → plus tard
- [ ] PR sharing across environments and saved PR views per device — t3:apps/web/src/components/SavedViewsMenu.tsx [maybe-in-orca]

## J6 — Agents (Claude, Codex…) et limites d'usage

### Reporté de J2 (spec J2 §8)

- [x] Quick Commands de type « invite d'agent » — J6b : entrée `quick_commands` avec `"agent"` et `"prompt"` à la place de `"command"` (Orca `action: 'agent-prompt'`) : un onglet d'agent avec cette invite dans l'espace du panneau, permission « Défaut » ; libellé 80 caractères, invite 4 000 et mêmes règles que le dialogue « Nouvel agent… » ; `command` et `prompt` ensemble : entrée ignorée avec un avertissement ; démon sans agents : entrée masquée
- [ ] Notifications système de la sonnerie du terminal, avec l'attention des agents

**Condition de reprise** : après un redémarrage, chaque agent est relancé automatiquement sur sa session (`claude --resume <id>`, `codex resume <id>`, oh-my-pi…), comme Orca ; l'identifiant est capté par les hooks pendant que l'agent tourne. L'interface distingue un agent relancé d'un agent qui n'a jamais été interrompu. J6b : fait pour Claude et Codex (identifiant capté par les hooks ou choisi au lancement) et pour omp lancé par Nyris (`--session-id`) : au premier OSC 133 A du shell neuf d'un terminal restauré, `cd` puis la commande de reprise (modèle, effort, « Modifications acceptées » rejoués ; accès complet jamais), garde-fou des 10 s (bandeau « Reprise échouée », « Réessayer »), onglet au style « relancé » ; une session close par l'utilisateur (`/exit`, fermeture du terminal, retour à l'invite du shell) n'est jamais relancée ; omp tapé à la main → J14.

### Orca : fournisseurs d’agents et lancement

- [x] Agent catalog of 47 CLI agents with detect/launch commands, prompt injection mode — orca:src/shared/agent-launch/catalog/tui-agent-config.ts — J6a : catalogue de 47 agents dans `nyris-runtime` (détection, lancement, reprise, processus attendu, mode d'invite)
- [~] Installed-agent detection (local, WSL, remote), enable/disable agents, default agent — orca:src/main/preflight — J6a, sans WSL ni variables d'environnement : détection locale (`AgentDetect`, chemin de connexion), `agents.default` et `agents.disabled` ; Réglages > Agents (J6b) : liste du catalogue (installés d'abord), « Activé », « Par défaut », « Redétecter » (palette « Agents : redétecter »), `agents.setupStartup` ; distant → J11
- [~] Per-agent launch overrides: binary path, command, args, env — orca:src/main/agent-launch — J6a, sans WSL ni variables d'environnement : `agents.<id>.command` et `agents.<id>.args` ; lancement → J6b ; Réglages > Agents (J6b) : champs « Commande » et « Arguments » (mots séparés par des espaces, vide : clé retirée)
- [x] Launch agent into a workspace/pane with prompt, model, effort; launch modes and refusal surfaces — orca:src/main/agent-launch — J6b : ⌘⌥T (macOS seulement ; palette « Nouvel onglet d'agent » ailleurs) ouvre un onglet avec l'agent par défaut dans l'espace actif ; menu ▾ du « + » : un élément par agent installé et activé, puis « Nouvel agent… » ; dialogue « Nouvel agent… » : agent, invite multiligne (⌘↩ lance), modèle et effort (champs libres, masqués sans drapeau au catalogue), permission « Défaut », « Modifications acceptées » ou « Accès complet » (avertissement ; Claude et Codex seulement), dernier choix retenu par agent (`agents.<id>.lastPermission`) ; le démon construit la commande et l'écrit dans un shell ; refus en toast « Agent non lancé » ; agent dans « Nouvel espace » et depuis une PR ou une issue (voir « Create dialog ») ; liste des modèles d'Orca → plus tard (le catalogue de J6a n'en a pas), compte → J6d
- [x] Agent status hooks (working / waiting / done) installed into each agent CLI, toggle on/off — orca:src/main/agent-hooks — J6a : réception (`nyris hook`, jeton par terminal, ordre, dossier d'attente) ; J6b : pose et bascule pour Claude (événements selon la version, `statusLine` enchaîné) et Codex (`hooks.json` en fin de tableau, approbation par son serveur d'app, approbations tierces déplacées, fonction `codex` du shell avec `--no-daemon`), écriture sûre (lien résolu, mode gardé, sauvegarde `.nyris-bak`, entrées tierces intactes), vérifiée au démarrage du démon et à chaque détection ; autres agents et Windows → J14 ; Réglages > Agents (J6b, palette « Agents : intégrations ») : interrupteur « Intégration » de Claude et Codex, états « Hooks », « Ligne d'état », « Fonction du shell » en texte
- [~] Agent state detection rules (bundled rules file updated by download, local agent-state-rules.json override with live reload) — orca:src/shared/agent-status — J6a : règles intégrées (hooks, OSC 7501, titre, processus au premier plan) ; fichier de règles téléchargé → abandonné
- [ ] Agent CLI update checks and auto-update for agent CLIs — orca:src/main/agent-cli-update
- [ ] Managed agent CLI registry (Orca-installed agent CLIs) — orca:src/main/managed-agent-cli
- [ ] Agent hibernation: pause idle done agents, auto-resume session on return — orca:src/main/memory
- [x] Workspace-level agent detection and background revalidation — orca:src/main/preflight — J6a : détection relancée après 5 min, à la connexion d'une app et sur demande
- [ ] Provider process supervision (spawn, stdio drain, orphan guard, timeouts) — orca:src/main/provider-process
- [ ] Provider relay through daemon (agents keep running when app closes; relayed JSON-RPC) — orca:src/main/provider-relay
- [ ] Claude Code: auto ~/.claude setup, hooks, stream-json, Agent SDK loader, subagents/teams, goal journaling, theme sync — orca:src/main/claude — état J6a : au catalogue, réception des hooks (commande figée, sans pose), état par hooks, OSC 7501, titre et processus ; hooks J6b : pose selon la version, `statusLine` enchaîné, sessions (`--session-id`, titre de session), reprise
- [ ] Claude Code Agent Teams in native Orca splits (`orca claude-teams`) — orca:src/main/claude
- [ ] Codex: app-server per terminal, fork history, managed runtime, hooks, conversation copy — orca:src/main/codex — état J6a : au catalogue, réception des hooks (commande figée, sans pose), état par hooks, OSC 7501, titre et processus ; hooks J6b : `hooks.json`, approbation par le serveur d'app, fonction `codex` (`--no-daemon`), confiance des projets `pre-trust`, sessions, reprise (`codex resume`)
- [ ] Codex CLI wrapper (WSL codex, Windows-only CLI, home lock) — orca:src/main/codex-cli
- [ ] Gemini CLI (hooks, ACP launch) — orca:src/main/gemini — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Antigravity `agy` CLI (hooks, ACP host, transcripts, API key store, Google sign-in) — orca:src/main/antigravity — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] GitHub Copilot CLI (managed runtime, hooks, transcript import, ACP) — orca:src/main/copilot — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Cursor CLI (hooks, ACP, model selection) — orca:src/main/cursor — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Grok CLI (hooks, managed runtime, transcripts) — orca:src/main/grok — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] OpenCode (private server, session binder, status plugin, transcripts) — orca:src/main/opencode — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] OpenCode v2 TUI status plugin — orca:src/main/opencode2 — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Amp (status plugin) — orca:src/main/amp — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Auggie (ACP) — orca:src/main/auggie — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Cline (ACP) — orca:src/main/cline — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] CodeBuddy (hooks, ACP) — orca:src/main/codebuddy — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Command Code (hooks) — orca:src/main/command-code — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] DeepSeek Harness `dsh` (hooks, ACP, transcripts, model config) — orca:src/main/dsh — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] DeepSeek API key store / credential commands — orca:src/main/deepseek — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Devin CLI (hooks, ACP account binding) — orca:src/main/devin — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Factory Droid (hooks, ACP, transcript import, compaction) — orca:src/main/droid — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Goose (ACP) — orca:src/main/goose — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Hermes Agent (gateway plugin, config yaml, ACP, transcripts) — orca:src/main/hermes — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Jcode (hooks) — orca:src/main/jcode — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Kilo Code (ACP) — orca:src/main/kilo — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Kimi CLI (hooks, managed runtime, transcripts) — orca:src/main/kimi — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Kiro (hooks, model listing, ACP) — orca:src/main/kiro — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] MiMo Code (hooks, ACP) — orca:src/main/mimo — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] MiniMax CLI (API key, cookie store) — orca:src/main/minimax [undocumented] — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Muse Code (Meta) (hooks) — orca:src/main/muse — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] oh-my-pi `omp` (managed runtime, MCP servers, transcripts) — orca:src/main/omp — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants ; J6b : `--session-id`, reprise (omp lancé par Nyris) ; extension → J14
- [ ] OpenClaude (hooks) — orca:src/main/openclaude — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Pi (RPC runtime, managed extensions: titlebar, prefill) — orca:src/main/pi — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Qoder (workspace trust, hooks) — orca:src/main/qoder — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Qoder CN (ACP) — orca:src/main/qoder-cn — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] Qwen Code (hooks, model listing, ACP) — orca:src/main/qwen-code — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [ ] ZCode / GLM Coding Plan (hooks, plan credentials) — orca:src/main/zcode — état J6a : au catalogue, état par processus au premier plan et OSC 7501 ; hooks, ACP et transcriptions → J6b et suivants
- [~] Catalog-only agents (launch + status by process): aider, ante, autohand, codebuff, continue, crush, freebuff, minimax-code, mistral-vibe, openclaw, prime-agent, reasonix, rovo, trae — orca:src/shared/agent-launch/catalog/tui-agent-config.ts — J6a : au catalogue, état par processus au premier plan et OSC 7501 ; lancement → J6b
- [ ] Agent awake service: keep computer awake while agents run (Caffeinate) — orca:src/main/power
- [ ] Agent avatar image generation for bots (agent-run) — orca:src/main/avatar-generation

### Orca : comptes, limites d’usage, stats

- [ ] Status-bar usage roster: live rate limits, reset timers, credits per provider/account, % used or remaining, compact/detailed — orca:src/renderer/src/components/status-bar
- [ ] Rate-limit polling service for all providers with retry-after and inactive accounts — orca:src/main/rate-limits
- [ ] Claude usage via OAuth usage endpoint (api.anthropic.com/api/oauth/usage) — orca:src/main/rate-limits [undocumented]
- [ ] Codex usage via chatgpt.com/backend-api (wham) and rate-limit reset credits ("Use reset") — orca:src/main/rate-limits [undocumented]
- [ ] Cursor plan usage (cursor.com/api/usage, dashboard) — orca:src/main/cursor-accounts [undocumented]
- [ ] Grok account status/usage (auth.x.ai) — orca:src/main/grok-accounts [undocumented]
- [ ] Antigravity/Gemini quota (cloudcode-pa.googleapis.com v1internal) — orca:src/main/antigravity [undocumented]
- [ ] Copilot quota (api.individual.githubcopilot.com) — orca:src/main/copilot [undocumented]
- [ ] ZCode/GLM plan usage (api.z.ai / open.bigmodel.cn) — orca:src/main/zcode [undocumented]
- [ ] OpenCode Go limits via pasted `__Host-console_session` cookie — orca:src/main/opencode-usage [undocumented]
- [ ] Claude multi-account: isolated config dirs, sign-in (browser / pasted code), hot-swap, system default — orca:src/main/claude-accounts
- [ ] Codex multi-account: isolated CODEX_HOME runtime homes, hot-swap, shared history across accounts — orca:src/main/codex-accounts
- [ ] Managed data accounts (OpenCode, Devin, GLM …) and automatic account switching when a limit is hit — orca:src/main/managed-data-accounts
- [ ] Antigravity saved accounts (save current / select) — orca:src/main/antigravity
- [ ] Provider accounts settings page (search, active badge, order, pause accounts) — orca:src/renderer/src/components/provider-accounts
- [ ] Stats page: token usage and estimated cost from local transcripts (Claude) with daily charts, recent sessions — orca:src/main/claude-usage
- [ ] Codex usage stats (rollout parsing, model pricing) — orca:src/main/codex-usage
- [ ] OpenCode usage stats (sqlite) — orca:src/main/opencode-usage
- [ ] Muse usage stats — orca:src/main/muse-usage
- [ ] Usage store/scan worker, cache, host usage analytics — orca:src/main/usage
- [ ] Share usage card (image) — orca:src/renderer/src/components/stats
- [ ] Agent session stats feed and PR refresh stats — orca:src/main/stats
- [ ] Prompt cache TTL timer — orca:src/renderer/src/components/status-bar
- [ ] Orca account sign-in (login.onorca.dev) used for relay, artifacts, connectors — orca:src/main/orca-profiles [cloud]
- [ ] Unexpected sign-out notice — orca:src/renderer/src/components/unexpected-signout

### Orca : notifications, attention, voix

- [ ] Desktop notifications: agent finished/needs input, PR check failures, update available; custom sounds per category — orca:src/main/notifications
- [ ] Notification focus/away detection (macOS/Windows focus state, presence) — orca:src/main/notifications [platform]
- [ ] Per-workspace mute, per-machine filters, persistent bell, mark unread — orca:src/renderer/src/components/notifications
- [ ] Dock unread badge / Linux launcher badge — orca:src/main/dock [platform]
- [ ] System tray / macOS menu-bar item with attention icon, minimize to tray — orca:src/main/tray [platform]
- [~] Attention indicators (needs-you) across UI — orca:src/renderer/src/components/attention — J6a : pastille d'état sur les onglets (travaille, attend votre permission / réponse / une connexion, a fini, au repos, tour en échec), libellé lu et info-bulle ; cartes, titre de fenêtre, section Agents et ⌘J → J6c
- [ ] Voice dictation: on-device models (Parakeet, Nemotron, Zipformer, SenseVoice, Whisper), mic choice, VAD, hold/toggle/auto — orca:src/main/speech
- [ ] Cloud dictation via OpenAI / OpenAI-compatible transcription; AI cleanup of dictated text — orca:src/main/speech
- [ ] Dictation pill UI into any pane — orca:src/renderer/src/components/dictation
- [ ] Animated pet overlay reacting to agent state (custom sprite import) — orca:src/renderer/src/components/pet
- [ ] Performance notices (save memory from inactive tabs, disk almost full, free chats of deleted workspaces) — orca:src/main/perf-notices
- [ ] Resource Manager: CPU/memory per worktree/terminal/agent, daemon controls — orca:src/main/memory

### T3Code : usage et limites

- [ ] CLIProxyAPI hub as a usage/quota source — t3:apps/server/src/usage/cliproxyApi.ts [undocumented]
- [ ] User-hosted HTTP quota sources (any JSON endpoint) — t3:apps/server/src/usage/UsageLimitSources.ts
- [ ] Custom model prices and filtering in cost tracking — t3:apps/server/src/usage/usagePricing.ts [maybe-in-orca]
- [ ] Pooled subscription quotas across accounts — t3:docs/user/usage.md [undocumented] [maybe-in-orca]
- [ ] Host CPU/memory pressure shown in clients — t3:native/resource-monitor [maybe-in-orca]

## J7 — Mode chat

### Orca : chat (ACP, agents structurés)

- [ ] Node.js géré : utiliser celui de l'utilisateur, sinon en télécharger un pour les adaptateurs ACP

- [ ] Chat UI for supported agents (structured transcript, composer) as alternative to raw CLI; per-agent Chat vs Terminal default — orca:src/renderer/src/components/native-chat
- [ ] Switch a conversation between Chat UI and terminal without losing context (Cmd-Shift-J) — orca:src/main/native-chat
- [ ] Agent Client Protocol (ACP) client: turns, steering, compaction, prompt content, file-mention links, idle waiters — orca:src/main/acp [license]
- [ ] JSON-lines RPC peer for structured agents (Claude stream-json, Codex app-server, Pi RPC) — orca:src/main/jsonl-rpc
- [ ] Composer: @-mention files/folders/chats, slash commands/skills, image/file attachments, drafts, spellcheck — orca:src/renderer/src/components/native-chat
- [ ] Queue follow-ups while the agent works (queue batch) and scroll-to-latest on send — orca:src/renderer/src/components/native-chat
- [ ] Model / effort / session options pill (fast mode etc.) — orca:src/renderer/src/components/native-chat
- [ ] Permission modes (Manual / Auto / Yolo) and in-chat permission/approval requests, agent questions cards — orca:src/renderer/src/components/native-chat
- [ ] Fork a response; Plan mode — orca:src/renderer/src/components/native-chat
- [ ] Subagent / child work views (Claude Task subagents, Codex nested tasks) — orca:src/main/claude
- [ ] Inline visuals: agent renders charts, diagrams, mockups inside replies — orca:resources/native-chat-visuals
- [ ] MCP Apps rendering inside chat — orca:src/renderer/src/components/native-chat
- [ ] Link previews in chat (with SSRF guard) — orca:src/main/link-preview
- [ ] Turn diff summary, opened-PR cards, file change chips — orca:src/renderer/src/components/native-chat
- [ ] Chat appearance: font family, sizes, line height, width, contrast, match terminal — orca:src/renderer/src/components/settings
- [ ] Idle chat stop after N minutes, idle compaction, resume working chats after restart — orca:src/renderer/src/components/native-chat-recovery
- [ ] Auto-continue a usage-limited chat after its limit resets — orca:src/renderer/src/components/native-chat
- [ ] Chat naming via an agent (configurable naming agent) — orca:src/main/text-generation
- [ ] Inherit shell environment / custom env vars for chats — orca:src/main/native-chat
- [ ] Transcript reading/streaming (zstd tail, watch, cache) and chat-file cleanup — orca:src/main/native-chat
- [ ] Claude artifact tool inside chat — orca:src/main/claude
- [ ] Rename chat tab — orca:src/cli/agents
- [ ] Agent session continuation / restart chip after crash or account switch — orca:src/renderer/src/components/agent-session-continuation
- [ ] Agent command failure surfaces (actionable errors) — orca:src/renderer/src/components/agent-command-failure

### Orca : historique, recherche, handoff

- [ ] Agent session history panel (AI vault): browse past Claude/Codex/Gemini/Antigravity/Cursor/… sessions per worktree, resume — orca:src/main/ai-vault
- [ ] Full-text session search index across agents (`orca search`), index status — orca:src/main/ai-vault-search
- [ ] Hand a session to another agent (handoff prompt + snapshot) — orca:src/main/ai-vault
- [ ] Transcript import from foreign stores (Cursor profile, OpenCode sqlite, browser history) via sandboxed sqlite reader — orca:src/main/foreign-sqlite-readers
- [ ] Agents feed / Activity page: threaded feed of completions, blocking states, worktree events — orca:src/renderer/src/components/activity
- [ ] Agent Dashboard (Kanban Needs You / Working / Done / Idle, pop-out window) — orca:src/renderer/src/components/dashboard

### T3Code : agents et threads

- [ ] Same prompt to several models at once: Shift-click models to get one thread and worktree per model — t3:docs/user/thread-sidebar.md
- [ ] Switch provider/model mid-thread with portable context handoff (budgeted history transfer, automatic fresh session when context is full, no manual /compact) — t3:docs/user/portable-handoffs.md [maybe-in-orca]
- [ ] Cross-provider delegation: an agent calls `delegate_task` to spawn an interactive child thread on another provider, model, worktree or machine; `@opus` in a prompt picks the delegate model — t3:apps/server/src/mcp/delegatedTaskModes.ts [maybe-in-orca]
- [ ] Thread settlement: "Settled" state, auto-settle after 7 days idle or when the linked PR merges/closes, per-thread opt-out, drag-to-settle a range, `runOnSettle` cleanup scripts — t3:docs/user/thread-sidebar.md
- [ ] Background start: Cmd+Enter submits and immediately opens the next draft; "send and go to next thread" — t3:apps/web/src/settleAndAdvance.ts
- [ ] Suggested next prompt: predicted follow-up shown in the empty composer, accepted with Tab — t3:docs/user/composer.md
- [ ] Prompt stash: Cmd+S stashes and restores drafts with attachments (up to 100) — t3:apps/web/src/promptStashStore.ts
- [ ] Quote an assistant passage into the composer / "Ask in side chat" from a selection — t3:docs/user/composer.md [maybe-in-orca]
- [ ] `@thread` and `#PR` references in the composer that inject context chips — t3:apps/web/src/components/ThreadContextChip.tsx [maybe-in-orca]
- [ ] Read replies aloud: local TTS with word-level follow highlighting and math-to-speech — t3:apps/server/src/speech/LocalSpeechSynthesis.ts
- [ ] In-thread secret request cards: the agent asks for a secret and the user answers with a 1Password reference, so the value never enters the transcript — t3:docs/user/secrets.md
- [ ] Visual replies: sandboxed, theme-aware HTML renders (charts, diagrams, mockups) inline, checked by the agent in headless Chromium first — t3:apps/server/src/htmlRender/HtmlRender.ts [maybe-in-orca]
- [ ] MCP Apps (ext-apps standard): interactive UIs under tool calls, with a confirm step before write tools run — t3:apps/server/src/mcpApps/McpAppRequests.ts [maybe-in-orca]
- [ ] Zen mode: hide tool-call work logs and show only messages — t3:docs/user/activity-log.md
- [ ] Screen-reader announcements when background threads finish, plus a status-aware window title — t3:apps/web/src/components/BackgroundThreadAnnouncer.tsx
- [ ] Capability-driven UI: each provider declares fork/rollback/steer/plan support, and controls hide instead of failing at runtime — t3:docs/internals/03_providers.md [maybe-in-orca]

## J8 — Skills, MCP, plugins et CLI `nyris`

### Reporté de J1 (spec J1 §8)

- [ ] « Demander à un agent de faire un thème »

### Orca : skills, MCP, plugins

- [ ] Skills page: discover, install, delete, update skills; freshness badges; examples — orca:src/renderer/src/components/skills
- [ ] Skill installation transactions (bundle install, multi-agent destinations) and runtime upload to remote hosts — orca:src/main/skills
- [ ] Bundled Orca skills (orca-cli, orchestration, computer-use, emulator, linear, jira, per-workspace-env, plugin-authoring) — orca:skills
- [ ] Share skills behind an unlisted link (`orca skills share`) — orca:src/cli/skills [cloud]
- [ ] Share private skills between hosts — orca:src/main/skills
- [ ] MCP servers: one list per host, add once, sign in once (OAuth), choose agents/workspaces, health checks, paste config — orca:src/main/mcp-servers
- [ ] MCP-served skills (SSE skill listing) — orca:src/main/mcp-skills
- [ ] Repo `.mcp.json` servers + per-repo on/off — orca:src/main/mcp-servers
- [ ] Plugin system: catalog browser, install from catalog/Git/folder, permissions review, enable/disable, auto-update, rollback — orca:src/main/plugins
- [ ] Plugin contributions: panels (TSX declarative UI), commands, events, hooks, language packs, keybindings, VM recipes, themes, fonts, syntax, custom editors — orca:docs/reference/plugin-manifest.md
- [ ] Plugin isolated frames and host API — orca:docs/reference/plugin-isolated-frames.md
- [ ] Custom/private plugin catalogs, enterprise-managed catalogs — orca:docs/site/content/docs/plugins/catalogs.mdx
- [ ] Plugin dev tooling: create, types, validate, inspect, test, check, shot, dev watch/load/reload/emit/hook/request — orca:src/cli/plugins
- [ ] Bundled launch plugins (VS Code default themes, GitHub theme) — orca:resources/plugins/launch/bundled-plugins.json
- [ ] App, terminal and icon themes from plugins — orca:docs/reference/plugin-themes.md

### Orca : CLI

Source of truth: `src/cli/specs` (461 command paths). `(hidden)` = present in specs but not listed in `orca --help` of installed 1.4.309.

- [ ] `orca open | status` — launch Orca and wait for runtime; readiness — orca:src/cli/runtime
- [ ] `orca serve` (+ `serve reset-identity`, `serve restore resume`, `serve service install|status|uninstall` (hidden)) — headless runtime server — orca:src/cli/server
- [ ] `orca pair | pair mobile | pair devices | pair revoke` (hidden) — pairing links/QR, device list, revoke — orca:src/cli/specs/pair.ts
- [ ] `orca auth login|logout|status` (hidden) — Orca account sign-in — orca:src/cli/specs/auth.ts [cloud]
- [ ] `orca diagnostics memory` — memory snapshot of Orca + terminals — orca:src/cli/diagnostics
- [ ] `orca agent-context` — machine-readable command schema — orca:src/cli/discovery
- [ ] `orca reference list|add|remove|find` — workspace-linked reviews/issues — orca:src/cli/references
- [ ] `orca search` — full-text agent session search (scope, agent, path, since, cursor, index-status) — orca:src/cli/session-search
- [ ] `orca account add|list|select|rm` — managed Claude/Codex accounts — orca:src/cli/accounts
- [ ] `orca skills installed|share|list|get|install|update` — orca:src/cli/skills
- [ ] `orca artifacts share|update|unshare|list|delete` — orca:src/cli/artifacts [cloud]
- [ ] `orca host list|name|rm` — targetable machines — orca:src/cli/hosts
- [ ] `orca environment add|list|show|rm` (+ `status|stop|cancel-stop|recover|rollback|update|forget` (hidden)) — saved remote runtimes — orca:src/cli/specs/environment.ts
- [ ] `orca mcp list` (+ `connect|env|exec` (hidden)) — orca:src/cli/mcp
- [ ] `orca plugin create|types|validate|inspect|release-entry|test|check|list|logs|install|update|uninstall|catalog add/list/rm|enable|disable|system on/off|restart|open|shot|dev watch/load/reload/inspect/emit/hook/request/unload` — orca:src/cli/plugins
- [ ] `orca vm recipe doctor | vm env doctor` — per-workspace environment recipes — orca:src/cli/specs/vm.ts
- [ ] `orca automations list|show|create|edit|remove|run|runs|cancel-run` (+ `trigger-options|watch-pr` (hidden)) — orca:src/cli/automations
- [ ] `orca webhooks list|show|calls|check` (hidden) — orca:src/cli/webhooks [cloud]
- [ ] `orca bot create|list|set|reply|connectors|suggest|asks|chats|chats open|new-chat` (mostly hidden) — orca:src/cli/bots
- [ ] `orca bot item add|list|show|set|comment|done|cancel|link|reassign` (hidden) — orca:src/cli/specs/bot-items.ts
- [ ] `orca bot memory forget | work list|forget | tools|tools add|connect|rm | look-around set` (hidden) — orca:src/cli/specs/bot.ts
- [ ] `orca bot import sources|read|plan|done` (hidden) — orca:src/cli/specs/bot.ts
- [ ] `orca bot composio setup|events` and `bot google-setup start|show|step|set|answer|need-user|done|fail` (hidden) — orca:src/cli/specs/bot-composio.ts
- [ ] `orca slack find|check|read|post|attach|react|pin|canvas|list|scheduled|edit|delete` — act as bot in Slack — orca:src/cli/slack [cloud]
- [ ] `orca google status|client import|client export|connect|disconnect|default|bot` — orca:src/cli/google
- [ ] `orca gmail search|read|draft|send|archive|label|mark-read` — orca:src/cli/specs/google-read.ts
- [ ] `orca calendar list|get|create|update|delete|respond|suggest-time` — orca:src/cli/specs/google-write.ts
- [ ] `orca drive search|list|read|upload|mkdir|move|share`, `orca docs read|create|append|replace|comment`, `orca sheets create|read|write|append|upsert`, `orca contacts find` — orca:src/cli/specs/google-files.ts
- [ ] `orca project list|setups|setup-existing-folder|setup-clone|setup-create|setup-update|setup-delete` — orca:src/cli/projects
- [ ] `orca repo list|add|show|set|hide|unhide|set-base-ref|search-refs` — orca:src/cli/specs/repo.ts
- [ ] `orca worktree list|show|activate|current|create|set|rm|ps` — orca:src/cli/workspaces
- [ ] `orca ports` — listening ports per workspace — orca:src/cli/workspace-ports
- [ ] `orca workspace cleanup preview|run|report` — orca:src/cli/specs/workspace-cleanup.ts
- [ ] `orca agent launch|installed|models|list|show|read|send|wait` and `agent hooks on|off|status|prepare-codex` — orca:src/cli/agents
- [ ] `orca claude-teams` — Claude Agent Teams with native splits — orca:src/cli/agents
- [ ] `orca chat rename` — orca:src/cli/agents
- [ ] `orca file open|diff|open-changed` — orca:src/cli/files
- [~] `orca terminal list|show|read|send|wait|create|rename|set-pane-title|split|switch|focus|close` — orca:src/cli/terminals — en J2a : `nyris term new|list|send|read|kill` ; J4a : `nyris term new --split right|down` (à côté du panneau actif) et `--title` (titre du nouvel onglet) ; le reste en J8
- [ ] `orca terminal-daemon status|restart` (hidden) — orca:src/cli/specs/terminal-daemon.ts
- [ ] `orca orchestration run-create|run-use|run-current|run-list|run-show|send|check|ask|reply|inbox|task-create|task-list|task-update|dispatch|dispatch-show|brief|worker-*|gate-*|reset` (+ `approve|deny|request-show|worker-retain` (hidden)) — orca:src/cli/orchestration
- [ ] `orca computer capabilities|permissions|list-apps|launch-app|list-windows|get-app-state|wait|click|perform-secondary-action|scroll|drag|type-text|press-key|hotkey|paste-text|set-value` — orca:src/cli/computer
- [ ] `orca linear …` (connect, issue, search, list, list-issues, save-issue, create, team/project/view, status/assignee/priority/estimate/due-date/label set/clear, comment add/edit/delete, relation, attach) — orca:src/cli/linear
- [ ] `orca jira …` (connection, issue, list, search JQL, create, project list/types/fields, comment, status, assignee, priority, label) — orca:src/cli/jira
- [ ] `orca emulator list|attach|tap|type|gesture|button|rotate|exec|kill` (+ `devices|launch|install|logcat|ax|permissions|shutdown` (hidden)) — orca:src/cli/emulator
- [ ] `orca tab create|list|show|current|switch|close|annotations|move(hidden)` and `tab profile list|create|delete|set|show|use-default|clone`, `extension list|reload` — orca:src/cli/browser
- [ ] Browser page commands: snapshot, goto, click, fill, type, select, hover, mouse click/move/down/up/wheel, keypress, scroll, back/forward/reload, screenshot, eval, wait, check/uncheck, focus, clear, drag, upload, dblclick, scrollintoview, get, is, inserttext, find, set device/offline/headers/credentials/media, clipboard read/write, dialog accept/dismiss, storage local/session get/set/clear, download, highlight, exec — orca:src/cli/specs/browser-basic.ts
- [ ] Hidden browser commands: cookie get/set/delete/import/refresh/sources, capture start/stop, intercept enable/disable/list, console, network, pdf, viewport, geolocation, full-screenshot, select-all, open-url, browser identity get/set — orca:src/cli/specs/browser-advanced.ts
- [ ] `orca profile state exports|rollback` (hidden) — orca:src/cli/profiles
- [ ] `orca window list|focus` (hidden) — orca:src/cli/windows
- [ ] `orca speech openai-key set|clear|status` (hidden) — orca:src/cli/speech
- [ ] Global options: `--json`, `--environment`, `--pairing-code`, selectors (`id:`, `name:`, `branch:`, `issue:`, `path:`, `active`) — orca:src/cli/arguments

## J9 — Éditeur et fichiers

### Reporté de J2 (spec J2 §8)

- [ ] Chemins de fichiers cliquables dans le terminal
- [ ] Onglets Markdown du terminal flottant

### Orca : éditeur, fichiers, visionneuses

- [ ] Monaco code editor: autosave, conflict detection, format on save, final newline, EOL, vim mode, minimap, word wrap, JSON schemas — orca:src/renderer/src/components/editor
- [ ] Format editor text (formatter per project) — orca:src/main/editor
- [ ] Rich Markdown editor (Notion-style WYSIWYG, slash menu, callouts, tables, wiki links, front matter, TOC, review annotations) — orca:src/renderer/src/components/editor
- [ ] Preview tabs (single-click reuse) — orca:src/renderer/src/components/editor
- [ ] File explorer: git status colors, external drag-drop upload, reveal in Finder, folder search, show gitignored, follow symlinks — orca:src/renderer/src/components/right-sidebar
- [ ] Drag files/images into an agent prompt — orca:src/renderer/src/components/file-actions
- [ ] Native file watcher sidecar (FSEvents/inotify/ReadDirectoryChangesW) — orca:native/orca-sidecar
- [ ] Bundled ripgrep text search (incl. WSL routing) — orca:src/main/ripgrep [license]
- [ ] Viewers: HTML, Mermaid, PDF, images (incl. HEIC), audio, video — orca:src/main/media [license]
- [ ] Editable CSV/TSV table viewer — orca:src/renderer/src/components/editor
- [ ] Jupyter notebooks with Python kernels and env detection — orca:src/main/notebook
- [ ] Plugin custom editors and language/syntax packs — orca:src/renderer/src/components/editor
- [ ] Open in external editor (VS Code, Cursor, Zed, JetBrains…), incl. Remote-SSH open — orca:src/main/external-editors
- [ ] `orca file open|diff` from CLI — orca:src/cli/files
- [ ] Language pack support and spellcheck (scowl dictionaries) — orca:src/renderer/src/components/languages [license]
- [ ] HTML→PDF export — orca:src/main/lib
- [ ] Copy path / host copy (copy files between hosts) — orca:src/shared/host-copy

### T3Code : outils de workspace

- [ ] Device hosts over SSH and Simlock device pools; streaming simulators/emulators to any client — t3:apps/server/src/device/SshDeviceHost.ts [maybe-in-orca]
- [ ] Set the app as the default browser so links and HTML files open in its preview — t3:docs/user/default-browser.md [platform]
- [ ] Preview browser recordings and viewport presets — t3:docs/user/browser.md [maybe-in-orca]
- [ ] SnapShot: capture any desktop window plus its accessibility text into a draft (KDE and Hyprland helpers) — t3:native/kde-snap-shot [platform] [maybe-in-orca]
- [ ] File viewer for EPUB, audio, video and HTML — t3:apps/web/src/epubPreviewMain.tsx [maybe-in-orca]

## J10 — Orchestration et tâches

### Reporté de J2 (spec J2 §8)

- [ ] Terminal autonome : terminal miroir pour les cartes du tableau de bord (`standalone-terminal` d'Orca)

### Orca : orchestration, agent à agent

- [ ] Orchestration Runs: coordinator agent creates tasks, dispatches to supervised workers in own worktrees — orca:src/shared/orchestration
- [ ] Supervised workers: start (local or on a paired server), show, read, stop, abandon, release, keep-open, retry-of, per-worker model/effort — orca:src/cli/orchestration
- [ ] Mailbox messaging: send / ask / reply / check / inbox, wakes the target agent — orca:src/cli/orchestration
- [ ] Decision gates blocking tasks (create / resolve / list), coordinator approvals (approve/deny) — orca:src/cli/orchestration
- [ ] Federated workers on other Orca servers — orca:src/cli/orchestration
- [ ] Orchestration panel UI (experimental) — orca:src/renderer/src/components/orchestration
- [ ] `orca worktree ps` compact orchestration summary — orca:src/cli/workspaces
- [ ] Agent-to-agent send/read/wait by Orca session ID (`orca agent send|read|wait`) — orca:src/cli/agents
- [ ] Runtime agent senders / principals (who sent a message to an agent) — orca:src/main/runtime
- [ ] `orca agent-context` machine-readable command schema for agents — orca:src/cli/discovery

### Orca : tickets et page Tâches

- [ ] Tasks page: GitHub, GitLab, Linear, Jira items in one list, filters, pagination, start a workspace from an item — orca:src/renderer/src/components/task-page
- [ ] Linear: multi-workspace API key login, issues, projects, teams, custom views, create/update, comments, relations, board/list — orca:src/main/linear
- [ ] Jira Cloud + Server/Data Center: issues, JQL search, transitions, comments, ADF↔Markdown, favourite filters, media — orca:src/main/jira
- [ ] Linked issues per workspace (reference chips) — orca:src/renderer/src/components/task-page
- [ ] Integrations settings (task trackers, source control) — orca:src/renderer/src/components/integrations

## J11 — Relay, machines distantes et apps mobiles

### Reporté de J2 (spec J2 §8)

- [ ] Quick Commands synchronisées vers le mobile
- [ ] Plafonds des terminaux sur les serveurs Linux : nombre de processus, mémoire et swap

### Orca : hôtes (SSH, WSL, serveurs distants, VMs)

- [ ] Host model: every project/terminal/agent runs on a chosen host (local, SSH, WSL, Remote Orca Server, Cloud VM); host picker — orca:src/renderer/src/components/host-picker
- [ ] SSH targets: import from OpenSSH config, host-key verification, passphrases, MFA, Kerberos/GSSAPI, FIDO2 keys, jump hosts, connection reuse — orca:src/main/ssh
- [ ] SSH auth prompts UI and host recovery / reconnect-on-launch — orca:src/renderer/src/components/ssh-authentication
- [ ] Bulk SSH host management (test / remove / restore removed hosts) — orca:src/renderer/src/components/ssh-host-form
- [ ] Managed Orca server (orcad) auto-installed on each SSH host: update, roll back, recover, stop, forget — orca:src/main/managed-server
- [ ] Headless runtime daemon `orcad` (Node server variant of Orca, browser providers, served profile) — orca:src/main/orcad
- [ ] SSH remote file download (files and folders), file transfer budget — orca:src/main/ssh
- [ ] SSH port forwarding — orca:src/main/ssh
- [ ] Plain SSH terminal (open a raw SSH shell to a host) — orca:src/renderer/src/components/plain-ssh-terminal
- [ ] Remote predictive local echo for remote terminals — orca:src/renderer/src/components/terminal-pane
- [ ] Per-host "allow this host's orca CLI to control Orca", incl. SSH host controlling Orca browser tabs (stop/disallow banner) — orca:src/main/ssh
- [ ] Relayed WSL hosts (open a WSL host that lives on another paired computer) — orca:src/main/wsl [platform]
- [ ] Project windows: a project can live in its own window ("created in other window" routing) — orca:src/main/window
- [ ] WSL hosts: run git/files/terminals inside a WSL distro; distro discovery, connect on launch, mirrored networking — orca:src/main/wsl [platform]
- [ ] Move `\\wsl.localhost` projects onto a WSL host (migration wizard) — orca:src/renderer/src/components/wsl-move [platform]
- [ ] WSL guest helpers: agent-hook relay, browser network relay — orca:src/wsl-guest [platform]
- [ ] Windows drive folders opened from WSL (UNC handling, runtime ask) — orca:src/renderer/src/components/wsl-drive-project [platform]
- [ ] Remote Orca Servers: pair via access link / pairing code, server list, status, update — orca:src/renderer/src/components/settings
- [ ] "Share this computer": advertise desktop as a server with revocable access links — orca:src/main/server
- [ ] `orca serve` headless server (bind, pairing address, LAN/Tailscale allow-list, public opt-in, supervise, service install) — orca:src/main/server
- [ ] Tailscale address detection/diagnostics for pairing — orca:src/main/network
- [ ] Desktop-control grant for paired clients (`--grant-desktop-control`) — orca:src/main/remote-policies
- [ ] Cloud VM / per-workspace environments from repo recipes (create / suspend / resume / destroy; Vercel Sandbox, Fly, Modal, Docker, SSH) — orca:src/main/ephemeral-vm
- [ ] Environment provider drivers (shell recipe driver) and recipe doctor — orca:src/main/environment-providers
- [ ] Environment doctor: check a host/VM has git, repo tools and setup needed to run agents (VM build failure card) — orca:src/main/environment-doctor
- [ ] Bundled Multipass recipes plugin — orca:resources/plugins/launch/stablyai.orca-multipass-recipes
- [ ] Remote layout snapshot (restore remote host tab layout) — orca:src/main/remote-layout-snapshot
- [ ] Remote host repo catalog snapshot (list projects on a host offline) — orca:src/main/host-repo-catalog-snapshot
- [ ] Machine name for this computer (shown to phones/clients) — orca:src/renderer/src/components/machine-identity
- [ ] Execution-host routing for providers (SSH host not served errors, dispatch) — orca:src/main/providers
- [ ] Host lifecycle / admission UI in sidebar (offline host, stopped WSL) — orca:src/renderer/src/components/wsl-host-stopped [platform]
- [ ] Orca profiles (separate data roots), profile state export / rollback — orca:src/main/orca-profiles

### T3Code : multi-machines

- [ ] Several machines in one window: projects and threads from all connected environments in one sidebar, with per-machine accent themes — t3:apps/server/src/environmentTheme.ts
- [ ] Multi-route failover: one machine reachable over LAN, Tailscale and tunnel, with the client picking whichever route works — t3:docs/internals/09_connection-runtime.md [maybe-in-orca]
- [ ] Load-balance new threads across machines — t3:docs/user/remote-access.md
- [ ] Linked environments: read another machine's threads, continue a thread on another machine, delegate to it — t3:apps/server/src/peer/RemoteDelegation.ts
- [ ] Managed tunnel relay with new-device approval and adding a machine without signing in on it — t3:apps/server/src/cloud/CloudLink.ts [cloud]
- [ ] Guest links: share one live thread in a browser with no account; guest messages wait for host approval; 24h expiry — t3:apps/server/src/guest/GuestShareService.ts [cloud]
- [ ] Prompt links: URL opens a prefilled draft (prompt, repo, provider, model, PR) and never auto-sends — t3:docs/user/prompt-links.md
- [ ] Outside agents over MCP: the server exposes an OAuth MCP endpoint so Claude Code, Codex or ChatGPT can list, launch and message threads and watch events — t3:apps/server/src/mcp/McpHttpServer.ts [maybe-in-orca]
- [ ] `t3 thread` host scripting from shell scripts — t3:docs/user/outside-agents.md [maybe-in-orca]
- [ ] Remote browser: headless Chromium runs on the server and streams to any client, phone included — t3:apps/server/src/preview/ServerBrowserStream.ts
- [ ] Hosted web client that connects to any self-hosted server, plus the `t3` CLI serving the web UI locally — t3:apps/web [cloud] [maybe-in-orca]
- [ ] Client/server version-skew detection; update connected servers from the client; Stable/Nightly tracks; threads continue after a restart — t3:apps/web/src/versionSkew.ts [maybe-in-orca]
- [ ] Linux OOM protection for the background service, plus `t3 doctor` — t3:apps/server/src/cloud/userManagerOom.ts [platform]

### Orca : app mobile (→ nyris-android, nyris-ios)

Remote control of a desktop/server Orca; the desktop owns every agent. Routes in `mobile/app`, logic in `mobile/src`. `mobile/locales` only holds iOS permission strings (camera, local network, mic, photos); UI strings come from elsewhere.

- [ ] Pairing over LAN/Tailscale/direct address: scan QR / paste code / deep link, confirm screen, no Orca sign-in needed — orca:mobile/app/pair-scan.tsx
- [ ] Pairing through Orca Relay (works over cellular; host must be signed in to Orca) — orca:mobile/app/pair.tsx [cloud]
- [ ] Phone drives terminal size (PTY fits phone, mobile-driver overlay, "remote viewport held" chip, restore desktop size after delay) — orca:src/renderer/src/components/terminal-pane
- [ ] Multiple paired hosts in one list; edit host name/address without re-pairing; connect/remove; host OS + machine name — orca:mobile/app/h/[hostId]/edit.tsx
- [ ] Desktop-side mobile WebSocket RPC server (port 6768) + device tokens, revoke phones — orca:src/main/runtime
- [ ] Relay transport (outbound WSS to relay cells, E2E X25519 host key) — orca:mobile/src/transport [cloud]
- [ ] Agents tab: agents across all hosts, status, mark read, clear — orca:mobile/src/agents
- [ ] Workspace list across hosts incl. project groups; host home screen — orca:mobile/app/h/[hostId]/index.tsx
- [ ] Session view: terminal stream with scrollback hydration, select/copy, accessory key row (Tab, Shift-Tab, Ctrl/Alt/Shift latches), Smart rail, Live typing — orca:mobile/src/terminal
- [ ] Session view in Chat UI (per-device default, per-tab override), composer with @-files, slash commands, photo attach, model/options pill — orca:mobile/src/session
- [ ] Offline send queue, drafts persistence, recent messages after relaunch — orca:mobile/src/drafts
- [ ] Session sidebar: tabs grouped needs-you/working/idle, bulk close, new tab — orca:mobile/src/session
- [ ] Files: browse full tree, search, preview (incl. audio/video), edit & save text, create/rename/delete — orca:mobile/app/h/[hostId]/files/[worktreeId].tsx
- [ ] Source control on phone: changed files, stage/unstage, commit, branch commits — orca:mobile/app/h/[hostId]/source-control/[worktreeId].tsx
- [ ] Review / diff screen and PR checks screen — orca:mobile/app/h/[hostId]/review/[worktreeId].tsx
- [ ] Create workspace from phone (Smart/GitHub/Linear/GitLab/Branch/Name, host picker, add project: open folder/clone/create) — orca:mobile/app/h/[hostId]/new-workspace.tsx
- [ ] Tasks screen (GitHub/Linear/GitLab/Jira items, GitHub Projects clone-to) — orca:mobile/app/h/[hostId]/tasks.tsx
- [ ] Start an agent on a workspace; hand over a workspace to an agent with a goal — orca:mobile/src/worktree
- [ ] Agent session history + resume / handoff sheet — orca:mobile/app/h/[hostId]/agent-history/[worktreeId].tsx
- [ ] Quick Commands launcher (terminal command / agent prompt), synced both ways — orca:mobile/src/session
- [ ] Accounts screen: switch active agent account, usage windows, reset countdowns, Codex "Use reset" credits — orca:mobile/app/h/[hostId]/accounts.tsx
- [ ] Automations screen — orca:mobile/app/h/[hostId]/automations.tsx
- [ ] MCP servers screen — orca:mobile/app/h/[hostId]/mcp.tsx
- [ ] Bots on mobile: Home, Needs-you approvals, items, tools sign-in, soul/memory/skills, who-can-ask, share/import — orca:mobile/src/bots
- [ ] Group chats and shared sessions views — orca:mobile/app/h/[hostId]/group/[groupId].tsx
- [ ] Browser session on phone (Web or Mobile view, streamed) — orca:mobile/src/browser
- [ ] Dictation on device (Android, iOS 26+) or via computer; floating dictation pill — orca:mobile/src/dictation
- [ ] Two-way audio native package — orca:mobile/packages/expo-two-way-audio
- [ ] Push notifications when agent finishes (APNs/FCM via push gateway), live dismissal sync — orca:mobile/src/notifications [cloud]
- [ ] Remote host updates from phone (update Orca and agent CLIs on a computer, SSH-managed servers) — orca:mobile/src/host-update-notice
- [ ] Settings: appearance, language, browser, Chat UI, terminal, terminal font, terminal keys, voice, notifications, about, connection log, troubleshoot — orca:mobile/app/settings.tsx
- [ ] Onboarding screens — orca:mobile/app/mobile-onboarding.tsx
- [ ] In-app "new mobile build available" check / app-move to new store listing — orca:mobile/src/app-update
- [ ] iPad sidebar layout — orca:mobile/src/layout
- [ ] Desktop-delivered mobile web UI ("mobile web shell", hash-checked bundles pushed by desktop) — orca:mobile/modules/orca-mobile-web-shell
- [ ] Paired web client (same app as web build, served by desktop/server) — orca:mobile/web-entry
- [ ] Native modules: gzip-utf8 codec, notification dismissal, Play Store presence, reserved regions, window-controls inset — orca:mobile/modules
- [ ] Store release tooling (fastlane, Android APK on GitHub releases) — orca:mobile/fastlane

### T3Code : app mobile

- [ ] iOS Live Activities and Android Live Updates for running agents — t3:apps/mobile/src/features/agent-awareness/agentLiveActivity.ios.ts [platform]
- [ ] Home-screen widgets: agent activity and subscription usage (iOS and Android) — t3:apps/mobile/src/widgets
- [ ] Read aloud with follow highlighting — t3:apps/mobile/src/features/read-aloud
- [ ] Share sheet into the app: an incoming share becomes a new thread with attachments — t3:apps/mobile/src/features/sharing
- [ ] Home-screen quick-action shortcuts — t3:apps/mobile/src/features/shortcuts
- [ ] Live simulator/emulator stream on the phone, with a shake gesture — t3:apps/mobile/src/features/devices
- [ ] Dev-server preview through a tunnel, with a floating browser over the thread — t3:apps/mobile/src/features/browser/TunnelWebView.tsx [maybe-in-orca]
- [ ] Native diff review with line selection and review comments — t3:apps/mobile/src/features/review [maybe-in-orca]
- [ ] PR management: edit, discussion, approve/merge, agent rows, completion suggestions — t3:apps/mobile/src/features/pull-requests [maybe-in-orca]
- [ ] Issues: edit, assignees, labels, saved views, comments — t3:apps/mobile/src/features/issues [maybe-in-orca]
- [ ] Workflow run timeline and step approvals — t3:apps/mobile/src/features/workflows
- [ ] Scheduled-task editor — t3:apps/mobile/src/features/settings/scheduled-task-editor.tsx [maybe-in-orca]
- [ ] Usage charts (daily cost, pooled limits) and usage-limit warnings in the composer — t3:apps/mobile/src/features/usage [maybe-in-orca]
- [ ] Offline message queue plus offline settle/snooze that sync on reconnect — t3:docs/user/composer.md
- [ ] Swipe actions on the thread list (settle/snooze/archive) with undo — t3:apps/mobile/src/features/home/thread-swipe-actions.tsx [maybe-in-orca]
- [ ] Host pressure pill (load on the host machine) — t3:apps/mobile/src/features/home/HostPressurePill.tsx
- [ ] Approve child/subagent requests from the parent thread — t3:apps/mobile/src/features/threads/ChildThreadApprovals.tsx
- [ ] iPad adaptive split layout plus a hardware-keyboard command palette and shortcuts — t3:apps/mobile/src/features/layout/AdaptiveWorkspaceLayout.tsx [maybe-in-orca]
- [ ] Camera capture in the composer — t3:apps/mobile/src/features/threads/ComposerCamera.tsx [maybe-in-orca]
- [ ] On-device transcription (Apple SpeechTranscriber) with fallback to the host or the cloud — t3:apps/mobile/src/features/voice-input [maybe-in-orca]
- [ ] Multi-environment list, linked environments, connection diagnosis with trace IDs — t3:apps/mobile/src/features/connection [maybe-in-orca]
- [ ] Approve new devices from the phone — t3:apps/mobile/src/features/connection/connectDeviceApproval.ts [cloud]
- [ ] Start a triage from the phone — t3:apps/mobile/src/features/triage
- [ ] Prompt links and deep links open drafts — t3:apps/mobile/src/features/prompt-links
- [ ] File tree with EPUB/audio/video/CSV/markdown previews — t3:apps/mobile/src/features/files [maybe-in-orca]
- [ ] Fully native UI client (Nitro UI on UIKit/AndroidX) sharing the client runtime, as a reference for Nyris native apps — t3:apps/mobile-nitro/README.md

### Orca : backends hébergés (à remplacer : LAN, Tailscale, ntfy)

- [ ] Orca Relay (director + cells) splicing phone↔desktop WebSockets — orca:cloud/apps/relay [cloud]
- [ ] Relay edge (Cloudflare Worker) and relay ingress — orca:cloud/apps/relay-edge [cloud]
- [ ] Relay fence broker (lease, Terraform target supersede) — orca:cloud/apps/relay-fence-broker [cloud]
- [ ] Mobile push gateway (APNs + FCM, per-host quotas, Postgres) — orca:cloud/apps/push [cloud]
- [ ] Connector wake worker (wakes desktops for Slack/Linear/GitHub events) — orca:cloud/apps/connector-wake [cloud]
- [ ] Wire contracts: relay, push, connector; postgres schema; cloud-database — orca:cloud/packages [cloud]
- [ ] NOT in repo (private): connector service, login.onorca.dev accounts, share.onorca.dev artifacts, console.orca.dev, push deployment — orca:cloud/README.md [cloud]

## J12 — Navigateur intégré, émulateur, computer use

### Reporté de J2 (spec J2 §8)

- [ ] Ouvrir un lien du terminal dans le navigateur de Nyris
- [ ] Onglets navigateur du terminal flottant

### Orca : navigateur, Design Mode, émulateur, computer use

- [ ] Per-worktree Chromium browser: tabs, history, devtools dock, zoom, downloads, viewport/device emulation — orca:src/main/browser
- [ ] Browser profiles (isolated cookies), import cookies from Chrome/Edge/Vivaldi, browser identity, USB passkeys — orca:src/main/browser
- [ ] Import browser data (history, extensions) — orca:src/main/browser
- [ ] Built-in password manager (save prompts, vaults, Chromium/CSV import) — orca:src/main/browser-passwords
- [ ] Windows DPAPI decrypt for Chromium cookie import — orca:src/main/windows-dpapi [platform]
- [ ] Chrome Web Store extensions in browser profiles, extension side panel — orca:src/renderer/src/components/browser-pane
- [ ] Design Mode: click/annotate elements, send DOM + CSS + screenshot + notes to agent chat — orca:src/renderer/src/components/browser-pane
- [ ] Agent browser automation (`orca tab|snapshot|click|fill|eval|screenshot|…`, agent cursor overlay) — orca:src/cli/browser
- [ ] Remote workspace browsing: render on device or stream from server; browse through SSH host — orca:src/renderer/src/components/browser-pane
- [ ] Link routing to Orca browser vs system browser (Shift inverts) — orca:src/main/browser
- [ ] Share browser page as artifact — orca:src/main/artifacts [cloud]
- [ ] iOS Simulator / Android emulator pane beside the agent (scrcpy/serve-sim video, taps, typing, rotation, logcat) — orca:src/main/emulator [platform]
- [ ] Computer use: accessibility-tree snapshots, click/type/scroll/drag/hotkey on native apps without stealing focus — orca:src/main/computer
- [ ] Computer-use native providers (macOS Swift, Windows, Linux AT-SPI) — orca:native/computer-use-macos [platform]
- [ ] macOS permissions (Accessibility, Screen Recording, Full Disk Access) prompts and TCC watch — orca:src/main/macos-permissions [platform]
- [ ] Setup guide for computer use / browser milestones — orca:src/renderer/src/components/setup-guide

### Orca : helpers natifs

- [ ] Computer-use providers: macOS (Swift), Windows (PowerShell runtime), Linux (Python AT-SPI) — orca:native/computer-use-macos [platform]
- [ ] Rust PTY host and Rust file-watcher sidecar — orca:native/orca-terminal-host
- [~] macOS: menu-bar app, notification status, keyboard layout, process footprint, socket owner, history swipe, dead-key menu fix, ShipIt scheduling — orca:native/menu-bar-macos [platform] — J4d : dead-key menu fix (`crates/nyris-app/src/dead_key.rs`)
- [ ] Windows: agent hook binary, CLI launcher, notifications, registry, security (DPAPI/ACL) — orca:native/windows-cli-launcher [platform]
- [ ] Linux: launcher badge, Wayland/X11 clipboard — orca:native/linux-launcher-badge [platform]
- [ ] Journal file lock, provider-exec (C exec shim) — orca:native/provider-exec

## J13 — Bots et automatisations

### Orca : bots, connecteurs, automatisations, webhooks

- [ ] Bots: persistent agent "teammates" with soul (SOUL.md), memory (MEMORY.md), skills/abilities, launch settings, avatar — orca:src/main/bots
- [ ] Bot items (tasks list), reassign, comments, done/cancel, link work — orca:src/main/bots
- [ ] Bot group chats (bots working together) — orca:src/main/bots
- [ ] Bot "look around" suggestions (scheduled read-only scan of Slack/Linear/GitHub/projects) — orca:src/main/bots
- [ ] Bot memory upkeep (nightly tidy with undo) — orca:src/main/bots
- [ ] Bot "Needs you" queue: tool approvals and access requests — orca:src/renderer/src/components/bots
- [ ] Who-can-ask access control, bot security model — orca:src/main/bots
- [ ] Import a bot from another app (persona, memory, abilities, schedules) — orca:src/cli/bots
- [ ] Bot tools via Composio (connect third-party apps) — orca:src/main/composio
- [ ] Telegram connector (one-tap setup, pairing codes, group privacy) — orca:src/main/telegram
- [ ] Slack connector (bot as own Slack app; read/post/react/pin/canvas/list/scheduled) — orca:src/main/connector-cloud [cloud]
- [ ] GitHub connector (mention bot on issues/PRs, Orca GitHub App installations) — orca:src/main/connector-cloud [cloud]
- [ ] Linear connector (mention `@Orca handle` or label) — orca:src/main/connector-cloud [cloud]
- [ ] Feishu/Lark connector (beta, WebSocket) — orca:src/main/lark
- [ ] iMessage connector (self-chat via chat.db) — orca:src/main/imessage [platform]
- [ ] External conversations engine (reply threading, Slack mirror, prompt turns) — orca:src/main/external-conversations
- [ ] Connector avatars (protocol + cache) — orca:src/main/connector-avatars
- [ ] Google connector: Gmail, Calendar, Drive, Docs, Sheets, Contacts from your computer; triggers on mail/events — orca:src/main/google
- [ ] Automations: schedule prompts (cron / RRULE), choose host/repo/workspace, prechecks, missed-run grace, session reuse, run now, run history, cancel — orca:src/main/automations
- [ ] Automation triggers on GitHub events (PR opened, check failed, watch PR) — orca:src/shared/automation-github-triggers.ts
- [ ] Automations page UI (editor, runs, details, external events) — orca:src/renderer/src/components/automations
- [ ] Webhooks: bot/automation URL called by any tool, call ledger, checks — orca:src/main/webhooks [cloud]
- [ ] Artifacts: publish HTML/Markdown files as public links, list/update/delete — orca:src/main/artifacts [cloud]

### T3Code : automatisations

- [ ] Durable TypeScript workflows: multi-stage scripts (agent steps, code steps, schedules, webhooks, issue/PR triggers, human approvals) with checkpointed steps that resume after restart, concurrency limits, hot reload from `~/.t3/workflows`, and a skill for agents to write them — t3:apps/server/src/workflows/WorkflowEngine.ts [maybe-in-orca]
- [ ] Triage: an agent investigates a bug in the app itself and drafts an issue (in the app or from the CLI) — t3:apps/server/src/triage/TriageService.ts [maybe-in-orca]
- [ ] Every user capability is a service method reachable by MCP tools and scheduled tasks (agents can drive the whole app) — t3:AGENTS.md [maybe-in-orca]

## J14 — Réglages, mises à jour et sortie

### Reporté de J1 (spec J1 §8)

- [ ] Import des raccourcis et réglages d'Orca (avec la migration depuis Conductor)
- [ ] Accent, densité, police d'UI, variantes d'icône d'app, teinte de la barre de gauche
- [ ] Publier un thème ; image de fond

### Reporté de J2 (spec J2 §8)

- [ ] Thèmes VS Code importés d'OpenVSX (palette du terminal et coloration)
- [ ] Mode administrateur Windows : lanceur élevé signé et second pty-host élevé
- [ ] ConPTY de repli : `conpty.dll` et `OpenConsole.exe` livrés avec l'installateur
- [ ] Chemins collés cités selon le vrai shell du terminal (pwsh sous Unix), pas selon l'OS

### Nouveau (hors Orca et T3Code)

- [ ] Installeurs signés : .dmg (macOS), .msi ou .exe (Windows), AppImage / .deb / .rpm (Linux)
- [ ] Mises à jour automatiques
- [ ] Passe UX complète sur toute l'app, puis passe accessibilité
- [ ] Traductions (français et anglais au minimum)
- [ ] Site, documentation, dépôt passé en public (MIT)

### Orca : réglages, UX, cycle de vie

- [ ] Settings window with search over all panes (General, Appearance, Chat, Git, Terminal, Quick Commands, Agents, MCP, Accounts, Browser, Artifacts, Integrations, Notifications, Voice, SSH, Remote Servers, Shortcuts, Repository, Floating Workspace, Plugins, Experimental, Privacy, Mobile, VMs, WSL) — orca:src/renderer/src/components/settings
- [ ] UI languages: en, zh-Hans, zh-Hant, ko, ja, es, fr, pt-BR, ru, tr, de — orca:src/main/i18n
- [ ] Onboarding flow, contextual tours, feature tips, feature wall — orca:src/renderer/src/components/onboarding
- [ ] Open-in menu (choose apps for "Open in") — orca:src/main/external-editors
- [ ] Open files from the OS (file associations / drop on dock) into Orca — orca:src/main/startup
- [ ] Sidebar update pill (download progress, restart to update) and "installed bundle replaced" warning — orca:src/renderer/src/components/sidebar
- [ ] HTTP proxy settings, PAC, system proxy, proxy credentials, custom CA — orca:src/main/network
- [ ] Node dist mirror and managed Node runtime for remote hosts — orca:src/main/node-runtime
- [ ] Bun AOT runtime (experimental faster runtime) — orca:src/main/runtime
- [ ] In-app updater (Off/Check/Install, update delay, RC/perf channels, macOS ShipIt, Windows bridge) — orca:src/main/updater
- [ ] Use a validated local macOS build (Option-click) — orca:src/main/local-builds [platform]
- [ ] macOS minimum-version update requirement notice — orca:src/main/macos-update-requirement [platform]
- [ ] Register `orca` CLI on PATH (incl. Windows PATH, WSL CLI registration) — orca:src/main/cli
- [ ] Uninstall Orca cleanup (hooks, SSH hosts, background processes) — orca:src/main/uninstall
- [ ] Managed configuration (MDM policies for desktop, orcad, CLI) — orca:docs/site/content/docs/managed-configuration.mdx
- [ ] Product telemetry (PostHog) with consent / opt-out — orca:src/main/telemetry [cloud]
- [ ] Diagnostic bundle upload and logs directory — orca:src/main/observability [cloud]
- [ ] Crash reporting, GPU-fallback restart prompt, renderer recovery — orca:src/main/crash-reporting
- [ ] Hang watchdog and previous-hang reports — orca:src/main/hang-watchdog
- [ ] GitHub star nag (ask for a star after value moments) — orca:src/main/star-nag
- [ ] Send feedback from sidebar (with screenshots/images, environment prefill) — orca:src/renderer/src/components/sidebar
- [ ] Developer permissions pane (macOS TCC status, local network connection test, terminal TCC attribution) — orca:src/renderer/src/components/settings [platform]
- [ ] Secure secret storage: macOS keychain, Linux Secret Service (D-Bus), Electron safeStorage — orca:src/main/macos-keychain [platform]
- [ ] Linux Secret Service client — orca:src/main/linux-secret-service [platform]
- [ ] Legacy encryption notice / install-dir ACL fixes — orca:src/renderer/src/components/settings
- [ ] Window ownership (single instance per profile) — orca:src/renderer/src/components/window-ownership
- [ ] `orca://` deep links (pairing, connector links, bot deep links, open routing) and CLI-launch redirect into running app — orca:src/main/startup
- [ ] Linux lid-close sleep assertion / macOS sleep assertion — orca:src/main/power [platform]
- [ ] Homebrew casks (orca, orca@rc) — orca:Casks/orca.rb [platform]

### T3Code : exploitation et admin

- [ ] Managed policy: machine-wide JSON, macOS profiles or Windows GPO to lock permission modes, providers, updates and remote access — t3:apps/server/src/policy/ManagedPolicy.ts [platform]
- [ ] Background activity profiles (power and battery aware) — t3:apps/server/src/background/BackgroundPolicy.ts [maybe-in-orca]
- [ ] `t3 trace` local trace inspection, a Diagnostics UI, and OTLP export to your own collector — t3:docs/user/diagnostics.md
- [ ] Wire budgets and perf-regression checks on WebSocket payloads (process idea) — t3:docs/internals/16_performance-regressions.md

## Annexes

### Notes d’architecture T3Code

1. Process split: `apps/server` (Node + Effect) owns provider processes, PTYs, git, checkpoints and all durable state. Web (React/Vite), desktop (Electron = web UI + bundled server) and mobile are pure clients. The desktop renderer goes through the same RPC boundary as a remote client.
2. UI<->server protocol: authenticated WebSocket RPC (`@effect/rpc`, `apps/server/src/ws.ts`) with Effect Schema contracts in `packages/contracts`. Subscriptions push minimal projections. HTTP serves `/api`, `/oauth`, `/mcp` and `/.well-known`. Methods are guarded per scope (socket auth != method auth).
3. Shared client logic lives in `packages/client-runtime` (connection, reconnect, multi-environment, domain state), reused unchanged by web, RN mobile and the Nitro trial client.
4. Agents: Claude via `@anthropic-ai/claude-agent-sdk`; Codex via the codex app-server JSON-RPC (`packages/effect-codex-app-server`); OpenCode via its server; Cursor, Kiro, Pi, fx, Muse and the rest via ACP (`packages/effect-acp`, `provider-acp`, ACP Registry). All of them sit behind `ProviderAdapter`, which declares capability flags (fork, rollback, steer, subagents, plan) so the UI degrades without checking provider names.
5. Persistence: SQLite (`~/.t3/userdata/statev2.sqlite`), event-sourced. The Orchestrator decides events with no I/O; EventSink commits events, projections, receipts and an outbox in one transaction; EffectWorker runs side effects afterwards. The replay window is bounded. Turn checkpoints are stored as hidden git refs.
6. Remote: LAN/Tailscale pairing links, T3 Connect managed tunnel+relay (`apps/server/src/cloud`, DPoP keys, device approval), server-to-server peer links (`apps/server/src/peer`), and an MCP gateway that exposes the server to outside agents.
7. Mobile: Expo/React Native app with native Swift/Kotlin modules (terminal, review diff, voice, widgets, Live Activities, WebSocket) and an expo-sqlite cache. `apps/mobile-nitro` is a trial port to Nitro UI (UIKit/AndroidX hosts, no RN) on the same client-runtime, which is close to Nyris's "native apps + shared core" plan.

### Notes de licence Orca

- `[license]` ACP protocol bindings generated from Apache-2.0 schema — orca:src/main/acp/generated/acp-protocol.generated.ts
- `[license]` heic-to (LGPL-3.0, GPL-3.0 text bundled) for HEIC previews — orca:resources/licenses/heic-to
- `[license]` ripgrep binary bundles PCRE2 (BSD-3 + exception), jemalloc, musl, LLVM libunwind notices — orca:resources/licenses/ripgrep
- `[license]` SCOWL word lists (custom permissive) for spellcheck — orca:resources/licenses/scowl
- MIT: everything else, including gitlab-emoji-names, emojibase-data, shadcn, bundled VS Code/Primer themes, expo-two-way-audio.

### Modules Orca sans fonction visible (infra)

- __mocks__ — test mocks (worktree-create-preparation)
- archive — ustar tar header writer (used by skill/runtime uploads)
- backend — backend runtime host, service composition, IPC ports (process split of main)
- backend-desktop — backend supervisor child process for the desktop
- configuration-import — import source validation helper
- core-desktop — desktop core composition, quit fence, shutdown checkpoints
- diagnostics — event-loop delay / main-thread churn / GPU activity probes
- filesystem — atomic writes, ACLs, tree clone/removal, path watches
- host — Electron host ports (HTTP client, secrets, favicon fetch, renderer windows)
- index.ts — main process entry
- ipc — IPC handler registration for all renderer features
- schema-validation — zod schema compilation
- sqlite — sqlite wrappers, row caches
- system — system boot time
- system-default-open-path.ts — Linux shell.openPath completion workaround
- system-default-open-path.test.ts — test for the above
- utility-worker-host — Electron utility-process worker host
- windows-arm64.ts — Windows ARM64 detection
- worker-thread-child-process — child processes spawned from worker threads
- worker-threads — worker thread transport/queues

Other `src/` trees (infra-only):
- src/preload — Electron preload bridges for renderer, browser guest, plugin frames, browser extensions, doc preview, history swipe
- src/packages/process-host — subprocess exec, cancellation, termination package
- src/types — shared TypeScript declarations
- src/wsl-guest — listed in area 2 (WSL agent-hook and browser network relays)
- src/cli — listed in area 19
- src/shared — cross-process contracts; referenced per feature above

src/main modules: 176 listed / 176 total
