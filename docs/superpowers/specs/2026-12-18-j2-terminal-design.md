# J2 — Terminal : conception

Date : 2026-12-18. Spec parente : `2026-12-17-nyris-architecture-design.md` (§5–8, §19 bis, §21).
Relevés : `docs/design/j2-terminal-recon.md` (code J0, `alacritty_terminal` 0.26, GPUI, journal d'Orca, habitudes),
`docs/design/j2-spike-alacritty.md` (prototype instantané / restauration, mesures).

**Mode de décision.** Le propriétaire a demandé que les jalons se fassent en autonomie, en tranchant depuis ses
habitudes (Orca, T3Code). Les choix ci-dessous sont des décisions de Claude, marquées « décision » et relevées au §9.

## 1. Intention

- **Le terminal est le cœur de l'outil** : le propriétaire vit dans des terminaux où tournent Claude Code, omp, git.
  Il doit être aussi bon que celui d'Orca, au clavier AZERTY, sans latence perceptible.
- **Rien ne meurt** (anti-objectif de l'architecture, §19 bis) : fermer, mettre à jour ou relancer l'app ne coupe
  aucun terminal ; relancer le démon non plus ; après un redémarrage de la machine, chaque terminal revient avec son
  historique et un shell neuf dans le même dossier.
- **Un seul modèle pour tous les écrans** : l'app desktop aujourd'hui, les apps mobiles (J11) demain affichent le même
  terminal ; le démon est la source de vérité.

## 2. Objectifs, non-objectifs, anti-objectifs

**Objectifs.** À la fin de J2 :
1. la commande « Nouveau terminal » (palette, raccourci, CLI `nyris term new [dossier]`) ouvre un shell de connexion
   dans un dossier ; on tape, on voit, on redimensionne, couleurs et largeurs (é, 日本, emoji) justes ;
2. vim, less, htop, tmux, Claude Code en TUI s'affichent et répondent correctement (écran alternatif, souris,
   collage entre crochets, couleurs 256 et truecolor) ;
3. quitter puis rouvrir l'app retrouve chaque terminal tel quel, sortie comprise ; l'app s'ouvre sur la dernière
   disposition sans écran d'accueil ;
4. arrêter et relancer le démon (mise à jour) ne coupe aucun shell : le pty-host garde les PTY, le nouveau démon
   les reprend (handover) et retrouve l'écran exact ;
5. après un redémarrage de la machine, chaque terminal réapparaît avec son historique, un séparateur « session
   précédente », et un shell neuf dans le même dossier ;
6. splits horizontaux et verticaux, focus clavier entre panneaux, panneau inactif atténué ;
7. défilement, sélection souris et clavier, copier / coller (dont collage entre crochets), recherche, liens
   cliquables, OSC 52, réinitialisation ;
8. thèmes de terminal clair et sombre qui suivent le thème de l'app, réglages de police, curseur, historique ;
9. Windows (ConPTY, PowerShell / cmd / WSL) et Linux couverts par la CI ;
10. tout le reste de la liste J2 de `docs/features.md`, ou déplacé avec sa raison (§8).

**Non-objectifs** : onglets (J4 ; J2 a une seule disposition de panneaux dans la zone principale), projets et
dossiers de la barre de gauche (J3), relance automatique des agents (J6), relay et mobile (J11), navigateur intégré
où ouvrir les liens (J12 ; en J2 les liens s'ouvrent dans le navigateur système).

**Anti-objectifs** :
- un terminal qui meurt parce que l'app, le démon ou une mise à jour s'est arrêté ;
- un caractère tapé deux fois ou perdu (touches mortes AZERTY, IME) ;
- un écran restauré faux (couleurs, curseur, écran alternatif) ;
- une latence de frappe perceptible (cible : écho affiché en moins de 16 ms en local) ;
- du code repris des crates `terminal` / `terminal_view` de Zed (GPL-3.0) ;
- un terminal qui gèle l'interface quand une commande inonde la sortie (`yes`, `cat` d'un gros fichier).

## 3. Contraintes

- `alacritty_terminal = "0.26.0"` (Apache-2.0) et sa dépendance `vte` ; code PTY repris d'Orca (MIT,
  `native/orca-terminal-host`) ; tout est mentionné dans `THIRD_PARTY_NOTICES.md` avec copyright.
- **Correctif vendu d'`alacritty_terminal`** (décision, prouvé par le spike) : copie locale sous
  `third_party/alacritty_terminal/` branchée par `[patch.crates-io]`, qui ajoute des accesseurs publics en lecture
  et écriture (environ 9 lignes) pour `inactive_grid`, `tabs`, `scroll_region`, `active_charset`, `title_stack` et
  les piles du protocole clavier kitty, et des correctifs minimes documentés ligne à ligne dans `PATCHES.md` (bornes
  des titres, `Row::grow`), plus `vte` vendu (`third_party/vte/`) pour l'état sûr du parseur. Licence Apache-2.0 conservée, fichier `PATCHES.md` qui liste
  chaque ligne changée. Sans ce correctif, une restauration après relance du démon perd tabulations, région de
  défilement, charset et piles de titre.
- Trames ≤ 16 MiB (protocole J0) : instantanés découpés en morceaux.
- Machine du propriétaire : macOS Apple Silicon, AZERTY ; CI sur macOS, Linux, Windows.
- Règles d'exploitation de l'architecture §5 (sockets, jamais tuer par nom, jamais `unlink` d'un nom non créé).

## 4. Approches considérées

| | Émulateur | Pour | Contre |
|---|---|---|---|
| **A. Démon seul émulateur, app = rendu mince** (décision) | un `Term` par terminal, dans le démon | une seule vérité ; l'app et le mobile affichent la même chose ; les requêtes du terminal (DA, DSR, OSC 10/11) ont toujours une réponse, app fermée comprise ; pas de double mémoire | il faut un protocole d'images (diffs de lignes) ; chaque frappe fait un aller-retour local |
| B. Démon + un `Term` dans chaque client, rejouant les octets | deux émulateurs | rendu local sans protocole d'images | double mémoire (~24 Mo par terminal), état caché à transférer (correctif obligatoire côté client), le mobile ne peut pas faire tourner alacritty, risque de double réponse aux requêtes |
| C. `libghostty-vt` | Zig | instantané natif | jeune, ajoute Zig à la CI des 3 OS ; repli si A échoue |

A est retenue : c'est le modèle qu'imposent les clients mobiles, et le spike montre qu'un aller-retour local
coûte peu (instantané 6–10 ms, restauration 6–22 ms sous charge).

## 5. Conception

### 5.1 Processus et cycle de vie

- **`nyris-pty-host` détaché** (décision : dans J2, pas en J14). Il devient un processus autonome qui publie son
  propre socket (mêmes règles que le démon : dossier 0700, jeton, `link` exclusif puis `rename`) et ne meurt pas avec
  le démon. Il détient PTY, ConPTY, `waitpid`, et garde les octets de chaque PTY **jusqu'à l'accusé de réception du
  démon** (voir §5.7). Il se retire seul quand il n'a plus de PTY et plus de démon depuis 60 s.
  *Raison* : le propriétaire travaille dans Nyris dès J4 ; sans cela, chaque reconstruction du démon tuerait tous les
  shells.
- **Handover** : un démon qui démarre cherche le socket du pty-host et s'y attache. Un seul démon attaché à la fois :
  le verrou de vie de J0 interdit déjà deux démons, donc le précédent s'est arrêté (mise à jour, `nyris daemon stop`)
  ou est mort (crash, `kill -9`) ; le pty-host accepte le nouveau dès que l'ancienne connexion est fermée. Le démon
  liste les PTY vivants et reprend chaque terminal depuis son dernier point
  de reprise + journal (§5.4), puis lit la suite des octets.
- **Le démon** possède un `Term` par terminal, sur un thread dédié par terminal (le parseur ne bloque jamais
  l'exécuteur tokio). C'est lui qui répond aux requêtes du terminal ; un `Term` en restauration ne répond pas.
- **Contre-pression** : au-delà d'un seuil d'octets non traités, le démon cesse de lire le PTY (le shell attend) ;
  aucun octet n'est perdu. Les images vers un client lent sont fusionnées, jamais mises en file sans fin.

### 5.2 Protocole

- **Démultiplexage d'abord** : la plomberie J0 (`Connection::call`, `closed()`, `serve()`, `PtyHost::alive()`)
  suppose le requête / réponse strict et casse sur une trame de flux. Lecteur et écrivain séparés, table des
  requêtes en vol, table des flux par identifiant ; les tests J0 restent verts.
- **Messages** (noms indicatifs, laissés au constructeur) : `TerminalCreate { cwd, shell?, env?, cols, rows }`,
  `TerminalList`, `TerminalAttach { id, cols, rows }` → `Snapshot` (en morceaux) puis flux `Frame`, `TerminalInput`
  (octets), `TerminalResize`, `TerminalScrollback { id, range }`, `TerminalSearch`, `TerminalKill`,
  événements `TerminalExited`, `TitleChanged`, `CwdChanged`, `Bell`.
- **Instantané** : format à nous, binaire (protobuf), lignes encodées en suites de styles (le spike mesure ~625 Ko
  pour 120×40 et 5000 lignes), avec curseur, modes, région, tabulations, titre. Self-suffisant pour un client qui
  n'a pas d'émulateur.
- **Images (`Frame`)** : par client, au plus une toutes les 8 ms : lignes visibles modifiées (suites de styles),
  nombre de lignes poussées dans l'historique, curseur, modes. Le démon garde par client l'empreinte des lignes
  envoyées ; `damage()` d'alacritty n'est pas utilisé pour cela (état unique par `Term`).
- **Historique** : le client demande des plages à la demande quand on remonte, et les met en cache.

### 5.3 Shell et environnement

- Shell de connexion de l'utilisateur (`$SHELL -l`, PowerShell par défaut sous Windows, avec choix cmd / WSL) ;
  `TERM=xterm-256color`, `COLORTERM=truecolor`, `TERM_PROGRAM=Nyris`.
- **Environnement** : le démon résout une fois l'environnement de connexion de l'utilisateur (shell interactif de
  connexion, avec délai maximal) au lieu d'hériter du premier client (dette J0 corrigée) ; une app lancée depuis le
  Finder a donc le même `PATH` qu'un terminal.
- Dossier courant suivi par OSC 7 (intercepté par le démon, `vte` ne le gère pas) et, à défaut, par inspection du
  processus (code `process_inspect` d'Orca).

### 5.4 Persistance

- **Journal** par terminal : octets bruts en ajout seul, trames préfixées et numérotées (modèle OCKL d'Orca, mais en
  octets et non en chaînes), queue déchirée tolérée, trou de séquence = on rejoue le préfixe contigu du journal (jamais d'octet en double), puis l'hôte renvoie le
  reste non accusé.
- **Point de reprise** : instantané binaire écrit par `rename` atomique toutes les 5 MiB de journal ou 60 s
  d'activité ; le journal repart de zéro après chaque point de reprise. Plafond disque par terminal.
- **Redémarrage de la machine** : au démarrage, pour chaque terminal connu dont le PTY n'existe plus : restaurer
  point de reprise + journal, ajouter un séparateur « Session précédente — <date> », relancer un shell dans le même
  dossier. La disposition (splits, focus) est enregistrée en SQLite par le démon.
- La colonne `argv` est retirée en J2a ; J6 l'ajoutera par une migration additive pour relancer les agents.
- **Relance des agents** (Claude, omp, codex sur leur session) : J6 ; J2 garde la place (le terminal sait quelle
  commande l'a lancé).

### 5.5 Vue terminal (GPUI)

- **Élément sur mesure** : une `ShapedLine` par ligne (`shape_line` avec `force_width` = largeur de cellule), fonds
  et soulignés en `paint_quad`, cache par ligne invalidé par les images. Cible : 120 images/s en défilement.
- **Clavier** : `on_key_down` encode en séquences xterm (flèches, F1–F12, Ctrl, Alt, modes application) et arrête
  la propagation ; le texte passe par `EntityInputHandler` (touches mortes AZERTY, IME, composition affichée) pour
  qu'aucun caractère ne parte deux fois. Option-comme-Alt réglable (défaut : non, habitude macOS ; réglage
  « gauche / droite / les deux » si GPUI le permet, sinon les deux).
- **Raccourcis** : contexte de keymap `Terminal`. Les raccourcis de l'app avec ⌘ (macOS) gagnent (décision,
  habitude Orca « l'app d'abord ») ; sous Linux et Windows, Ctrl+Maj+lettre pour l'app, Ctrl+lettre va au terminal.
  Tout est modifiable dans `keybindings.json` (J1).
- **Souris** : sélection (glisser, double-clic mot, triple-clic ligne, Maj-clic étend, Alt-glisser bloc),
  défilement fluide, rapport souris aux applications qui le demandent (Maj contourne), clic sur lien avec ⌘.
- **Rendu par défaut (habitudes Orca)** : SF Mono 14 graisse 500 si présente (macOS), sinon JetBrains Mono embarquée
  (ajout des fichiers Bold, Italic, BoldItalic) ; interligne 1,0 ; curseur bloc clignotant ; 5000 lignes
  d'historique ; thème sombre **One Dark**, clair **Tango**, qui suivent le thème de l'app. Palette ANSI 16 + 256 +
  truecolor ; contraste minimal réglable, gras en couleurs vives réglable.
- **Disposition** : la zone principale porte un arbre de splits ; « Nouveau terminal », « Scinder à droite »,
  « Scinder en bas », « Fermer le panneau », focus entre panneaux (raccourcis et F6 J1), panneau inactif atténué.
  Fermer un panneau dont le shell exécute un programme demande confirmation.
- **Accessibilité** : la vue expose le texte visible et la ligne du curseur via AccessKit (rôle terminal / zone de
  texte) ; tout est faisable au clavier.

### 5.6 Commandes (registre J1)

Nouveau terminal, Scinder à droite / en bas, Fermer le panneau, Panneau suivant / précédent, Copier, Coller,
Tout sélectionner, Rechercher, Effacer l'écran et l'historique, Réinitialiser le terminal, Augmenter / diminuer /
rétablir la taille de police, Copier le contexte du terminal (sortie de la dernière commande ou sélection).

### 5.7 Réponses au contrôle du constructeur (décisions)

1. **Aucun octet perdu, crash compris.** Le démon accuse réception d'un décalage d'octets par PTY dès qu'ils sont
   écrits dans le journal (`write`, `fsync` groupé toutes les secondes) ; le pty-host garde tout ce qui n'est pas
   accusé. Si ce tampon dépasse 8 MiB par PTY (démon absent pendant un `cargo build` bavard), le pty-host **cesse de
   lire** le PTY : le shell attend, rien n'est écrasé. Après un `kill -9` du démon, le nouveau démon restaure point de
   reprise + journal puis relit les octets non accusés : l'écran est exact. Seul un crash de la machine peut perdre
   au plus la dernière seconde de journal. Le test « démon tué » fait partie de J2a.
2. **Évolution du pty-host.** Son protocole est **additif et figé** : une base stable (créer, écrire, redimensionner,
   lire avec accusé, lister, signaler une sortie) plus des capacités annoncées à la poignée de main. Le nom de son
   socket ne porte que la version **majeure** ; un démon plus récent parle à un pty-host plus ancien en n'utilisant
   que ses capacités annoncées. Le binaire du pty-host n'est remplacé que lorsqu'il n'a plus de PTY (ou au
   redémarrage). Test : démon N+1 contre pty-host N.
3. **Windows dès J2a** : ConPTY de base (créer, E/S, redimensionner, sortie) dans J2a, la CI devant rester verte sur
   les 3 OS ; ConPTY de repli, job objects, mode administrateur, choix PowerShell / cmd / WSL en J2c.
4. **Taille avec plusieurs clients** : le client « pilote » est le dernier qui a tapé ou pris le focus sur ce
   terminal ; lui seul redimensionne. Les autres affichent la grille telle quelle (rognée ou avec marges). Le CLI ne
   redimensionne jamais. Les réponses OSC 10/11 et `CSI 14t` utilisent la palette et la taille de cellule du dernier
   pilote (One Dark et 8×17 px par défaut tant qu'aucun client ne s'est attaché).
5. **Intégration au shell** (dans J2a, désactivable dans les réglages) : comme Orca, un enveloppeur non intrusif
   (`ZDOTDIR` pour zsh, `--rcfile` pour bash, dossier de conf pour fish, profil pour PowerShell) charge d'abord la
   configuration de l'utilisateur, puis ajoute les repères OSC 133 (début et fin de commande, code de sortie) et
   OSC 7 (dossier). Le démon les intercepte. Sans intégration, repli sur l'inspection du processus et pas de
   « dernière commande ». La détection « shell prêt » s'appuie sur le premier repère OSC 133.
6. **Disposition** : le démon possède la disposition (arbre de splits) de l'espace unique de J2 (J4 ajoutera les
   onglets), en SQLite (migration `0002`). `nyris term new` ajoute un panneau à droite du panneau actif ;
   `--background` crée un terminal hors disposition (visible par `nyris term list`, pour les agents). Quand le shell
   sort avec le code 0, le panneau se ferme ; sinon il reste avec « [processus terminé (code N)] — Entrée pour
   relancer ». Après un redémarrage, sont restaurés les terminaux dont le processus vivait, dans la disposition ou
   non ; les terminaux déjà sortis ne le sont pas.
7. **Conflit avec J1 sous Linux et Windows** : les défauts J1 `ctrl-k`, `ctrl-b`, `ctrl-w`, `ctrl-q` passent en
   `ctrl-shift-*` (macOS inchangé, ⌘) ; le test `defaults_cover_spec_table` et la table de la spec J1 §5.5 sont mis à
   jour dans J2b.

## 6. Tests

- **Corpus de restauration** : flux enregistrés (shell, vim, less, htop, tmux, Claude Code TUI, extraits `vttest`)
  rejoués, instantané pris à plusieurs points, restauré, comparé cellule par cellule, historique compris.
- **Protocole** : démultiplexage (requêtes et flux entrelacés), contre-pression, morceaux d'instantané, golden files.
- **Persistance** : queue de journal déchirée, trou de séquence, point de reprise interrompu, relance du démon avec
  PTY vivants (handover), redémarrage simulé (PTY absents).
- **Clavier** : table d'encodage xterm ; touches mortes et IME via `EntityInputHandler` ; Option-comme-Alt.
- **Charge** : `yes` pendant 10 s sans gel de l'interface ni perte d'octets.
- **3 OS** en CI ; le reste à la main sur le Mac du propriétaire.

### Vérification manuelle de J2b : non vérifiée, à faire par le propriétaire

Sur le Mac du propriétaire, clavier AZERTY, `NYRIS_HOME` temporaire, une seule app, arrêtée par son PID. Noter ce
qui ne répond pas.

- **Clavier et IME** : touches mortes `^e` → ê, `¨i` → ï, `^` puis espace → ^, envoyées une fois, pré-édition
  soulignée au curseur ; `é è à ç ù` tapés directement arrivent une fois ; une touche maintenue se répète dans vim,
  sans menu d'accents ; IME japonais (Kotoeri) : pré-édition et fenêtre des candidats au curseur, Entrée valide une
  fois ; Option-comme-Alt coupé : Option-e / Option-n composent, Option-←/→ avancent d'un mot dans zsh ; activé :
  Option-b / Option-f / Option-. dans zsh ; ⌘-←/→ début et fin de ligne ; Tab et Maj-Tab vont au shell sans
  déplacer le focus, Maj-F10 aussi ; Ctrl-C interrompt `sleep 10`, Ctrl-A / Ctrl-E / Ctrl-R dans zsh ;
  Maj-PgUp / Maj-PgDn font défiler l'historique ; Maj-Entrée dans Claude Code insère un saut de ligne sans
  envoyer le message.
- **Raccourcis en AZERTY** : ⌘T, ⌘D, ⌘⇧D, ⌘W, ⌘⌥↑/↓, ⌘C, ⌘V, ⌘A, ⌘=, ⌘+, ⌘-, ⌘0 ; ⌘0 est physiquement ⌘⇧à
  et ⌘+ est ⌘⇧= : avec `use_key_equivalents = false`, `cmd-0` et `cmd-+` peuvent ne jamais correspondre ; ⌘W
  ferme le panneau et non la fenêtre, et le menu macOS « Fichier › Fermer la fenêtre » ne l'intercepte pas ; ⌘K
  ouvre la palette sans octet envoyé ; ⌘B marche depuis un terminal ; F6 change de région.
- **Souris, sélection, défilement** : sens du défilement au trackpad et sensation de 1,15 ligne par cran avec
  l'inertie, défilement fluide ; double-clic mot et triple-clic ligne sur un vrai `click_count` ; Option-glisser
  en bloc (macOS peut intercepter Option-clic) ; Maj+molette rendue horizontale par macOS ; souris dans htop
  (1000/1006), vim `mouse=a` (1002), less / man sur l'écran alterné (flèches) ; pointeur I-beam ou flèche selon
  que le programme reçoit la souris ; clic sur un panneau sans focus : il le prend ; couleur de sélection sur
  One Dark et Tango.
- **Programmes** : vim, less, htop, tmux, Claude Code ; `yes` pendant 10 s sans gel de l'interface.
- **Rendu et polices** : couleurs 256 et truecolor ; é, 日本 et emoji alignés sur la grille ; « SF Mono »
  trouvée ou non (repli JetBrains Mono) ; ⌘= / ⌘- changent vraiment la taille des glyphes, cellule remesurée sur
  la vraie police.
- **Presse-papiers** : ⌘C / ⌘V avec d'autres apps (TextEdit, Claude Code) ; un collage de plusieurs lignes dans
  Claude Code arrive en un seul collage entre crochets, pas en plusieurs messages ; « Copier le contexte du
  terminal » sous zsh avec l'intégration copie la sortie de la dernière commande.
- **Panneaux, persistance, démon** : ⌘D dans un panneau qui affiche une sortie large (Claude Code, `ls -l`) :
  le panneau de gauche se remet en forme à sa nouvelle largeur, rien de coupé à droite ; glisser un séparateur (apparence, taille gardée à la réouverture, ajustée
  quand la fenêtre change de taille) ; opacité 0,9 des panneaux inactifs et 0,5 pendant une coupure, lisible et
  sans clignotement ; titre de la fenêtre qui suit le panneau actif (titre OSC, vim) ; quitter puis rouvrir :
  mêmes panneaux, même panneau actif, mêmes sorties ; `nyris daemon stop` puis « Réessayer » : panneaux
  rattachés ; `nyris term new` app ouverte : le panneau apparaît ; `exit`, Entrée sur le bandeau puis `ls` +
  Entrée aussitôt : `ls` tourne dans le nouveau shell ; relance refusée (pty-host tué pendant la relance) :
  bandeau « relance impossible ».
- **Accessibilité** : VoiceOver lit « Terminal — <titre> », le texte visible et « Ligne du curseur : … » ; le
  bouton « Relancer » du bandeau de sortie est atteignable et s'active.
- **Linux et Windows** (CI seulement, à la main si une machine est disponible) : Ctrl-K / Ctrl-W / Ctrl-B vont au
  shell et Ctrl-Maj-K / W / B à l'app ; `ctrl-shift-c`, `ctrl-shift-v`, `shift-insert` sur les vrais claviers,
  livraison WM_CHAR sous Windows sans doublon ; AltGr+à → `@` sous Windows.

## 7. Découpage en plans (décision)

- **J2a — Socle** : démultiplexage du protocole ; pty-host détaché (spawn, E/S, resize, sortie, handover) ;
  sessions du démon (`Term`, thread dédié, requêtes, contre-pression) ; correctif vendu ; instantanés, images,
  historique à la demande ; journal, points de reprise, restauration à froid ; environnement de connexion ;
  verbes CLI `nyris term new | list | send | kill`. Acceptation : critères 3, 4 et 5 du §2 vérifiés par tests.
- **J2b — Vue** : élément terminal, clavier et IME, souris, sélection, copier / coller, défilement, thèmes et
  polices, splits, commandes, ouverture sur la dernière disposition.
- **J2c — Fonctions** : recherche, liens, OSC 52, copier à la sélection, collage clic droit / clic milieu, images
  inline (sixel / iTerm / kitty), protocole clavier kitty, JIS ¥, confirmation de fermeture, plafond de terminaux,
  nettoyage des descendants, Windows (choix du shell, ConPTY de repli, job objects, mode administrateur), plafonds
  Linux, presse-papiers Wayland / X11, stationnement des terminaux cachés, terminal flottant et fenêtre de terminal
  autonome, imports Ghostty / Kitty / Warp / OpenVSX avec aperçu, suivi de la palette externe.
  Reportés de J2b (décisions du plan J2b) : liens OSC 8, titres de panneau renommables, focus qui suit la souris,
  sonnerie visuelle (`TerminalBell` ignoré en J2b), défilement automatique pendant une sélection glissée,
  sélection au clavier (en J2b, « Tout sélectionner » seulement) ; reportés de J2a : PID réutilisé sous Windows,
  sauts de ligne CRLF de ConPTY.
  Conflit connu, accepté : sous Linux et Windows, `alt-shift-d` (scinder vers le bas) masque Meta-Maj-D de
  readline.

Chaque plan est relu tâche par tâche puis en entier, comme J1 ; J2 n'est fini qu'après J2c.

## 8. Backlog : ce que J2 déplace

- Quick Commands « synchronisées vers le mobile » : la liste locale, globale, en J2c1 (`settings.json`, sans
  fenêtre d'édition jusqu'à J14) ; la synchronisation en **J11**. « Par projet » s'appuie sur J3 : par projet en
  **J3**. Le type « invite d'agent » d'Orca → **J6** (agents).
- Historique du shell par worktree → **J5** (worktrees).
- Ouvrir un lien dans le navigateur de Nyris → **J12** ; en J2, navigateur système. Liens : URL seulement en J2 ;
  chemins de fichiers cliquables → **J9** (éditeur).
- Ligatures : plus tard, après J2c, si demandé (J2b peint un glyphe calé par cellule).
- Images inline (sixel / iTerm / kitty) → **backlog après J2** : ni `alacritty_terminal` 0.26 ni `vte` n'ont de
  modèle graphique ; il faudrait analyser DCS / APC, placer les images dans la grille et les transporter ; rien
  de l'usage du propriétaire n'en émet. Les images collées et les fichiers déposés deviennent des chemins (J2c1).
- JIS ¥ → backslash → **backlog après J2** : GPUI 0.3 ne donne pas la touche physique (`IntlYen`), qu'Orca exige
  pour ne pas réécrire un ¥ voulu ; défaut d'Orca désactivé, clavier du propriétaire AZERTY.
- Pavé numérique sous le protocole clavier kitty : non distingué (GPUI 0.3 ne le signale pas) ; à reprendre si
  GPUI l'expose.
- Aide presse-papiers Wayland / X11 d'Orca : **écartée**. Elle contourne un bogue d'Electron (#54645,
  `native/wayland-clipboard/README.md`) ; GPUI parle à Wayland et X11 directement. Vérifié à la main sous Linux
  en J2c2.
- Dialogue « quitter et arrêter toutes les sessions » d'Orca : **écarté**. Quitter ou fermer la fenêtre ne
  demande rien : les terminaux de Nyris survivent à l'app par conception ; `nyris daemon stop` reste là.
- Sonnerie : visuelle seulement en J2c1 ; les notifications système viennent avec l'attention des agents (**J6**).

## 9. Décisions prises par Claude (à relire)

1. Approche A : le démon est le seul émulateur, l'app un rendu mince (comme le mobile plus tard).
2. Correctif vendu de 9 lignes d'`alacritty_terminal` pour lire et restaurer l'état privé.
3. pty-host détaché avec handover dès J2 (et non J14), pour que reconstruire le démon ne tue aucun shell.
4. Le démon répond aux requêtes du terminal, app ouverte ou non.
5. Raccourcis : l'app d'abord pour ⌘ (macOS) et Ctrl+Maj (Linux, Windows), le reste au terminal.
6. Rendu par défaut : SF Mono 14 / 500 sinon JetBrains Mono, curseur bloc clignotant, 5000 lignes, One Dark / Tango.
7. Option-comme-Alt désactivé par défaut.
8. Environnement de connexion résolu par le démon (dette J0).
9. Redémarrage machine : historique restauré + séparateur + shell neuf dans le même dossier.
10. Découpage J2a / J2b / J2c et reports du §8.
11. Les sept réponses du §5.7 : octets gardés jusqu'à l'accusé, protocole du pty-host additif, ConPTY de base dès
    J2a, client pilote, intégration au shell façon Orca, disposition détenue par le démon, raccourcis Linux /
    Windows en Ctrl+Maj.
