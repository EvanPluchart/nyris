# J2c : reports de J2b (relectures et registre)

Ce fichier recense les points que les relectures de J2b ont renvoyés à J2c (relectures tâche par tâche et relecture finale de la branche 9eceab7..a16c0b9). Ils s'ajoutent au périmètre J2c du §7 de `2026-12-18-j2-terminal-design.md`. Le plan J2c doit les intégrer à une tâche ou les écarter avec une raison écrite.

## Démon et relance
- Sur « le shell n'a pas démarré », Entrée attend à nouveau 8 s pendant que le démon ne retente qu'au prochain `List` du pty-host. Il faut une relance explicite côté démon.
- À la reconnexion, les panneaux déjà connus dont le pid vaut 0 et qui ne sont pas sortis ne sont pas attendus (`workspace.rs`, `unstarted` exclut `known`). Appeler aussi `wait_started` pour eux.
- Une coupure de connexion pendant l'attente de 8 s affiche à tort « relance impossible » jusqu'à la reconnexion.
- La relance est aujourd'hui manuelle (bouton Réessayer, modèle J1). Passer à une reconnexion automatique avec un délai qui s'allonge.
- `output_unsaved` est remis à faux avant l'écriture : un UPDATE qui échoue n'est pas retenté.
- Lecture de l'historique pour les grosses sorties : lire du plus récent au plus ancien et s'arrêter à MAX_OUTPUT.
- La restauration avec une limite d'historique plus basse n'est pas testée.
- Un shell sans intégration (`/bin/sh`, intégration désactivée) sort avec le code 1 sur un `exit` nu : le bandeau reste affiché. Le dire dans la doc, ou remettre le statut à zéro.

## Disposition et clients multiples
- La CLI `term new` fait lire-modifier-écrire sur la disposition et peut écraser une écriture concurrente de l'app. Il faut un compare-and-set ou une version sur `LayoutSet`.
- La fermeture d'un terminal sorti avec le code 0 peut tuer le shell qu'un autre client vient de relancer.
- Fermeture et chargement se croisent : `reconcile` peut remettre un panneau en cours de fermeture. Ça se corrige seul via Forgotten.

## File d'entrée
- `Failed` jette les octets en attente sur de futures erreurs de validation. Aujourd'hui seules les erreurs « terminal disparu » y arrivent.
- Une erreur de Clear ou Reset autre que `busy` jette les octets en attente jusqu'à la relance suivante.

## Rendu, souris et sélection
- Un `unpack_color` de type inconnu donne `Named(65535)` : vérifier que `resolve` borne l'index.
- Une page d'historique en échec attend le prochain instantané avant d'être redemandée.
- Les soulignements double, pointillé et tireté sont peints en simple.
- Il n'y a pas de face italique de graisse 500.
- Les réglages hors bornes sont ramenés aux bornes sans prévenir l'utilisateur.
- Pas de sélection à la demi-cellule. Un glisser sur une seule cellule ne sélectionne rien.
- Le clic qui active la fenêtre (`first_mouse`) est transmis au programme.
- Quand la vue est remontée dans l'historique, les rapports souris utilisent les lignes de la vue.
- Une rafale de sortie plus haute que l'écran efface la sélection. On pourrait suivre le décalage avec `lines_pushed`.
- Un mouvement de souris qui passe sur un autre panneau envoie le code 35 à ce panneau.
- La forme du pointeur ne change qu'au repaint suivant.
- Si l'historique est réinitialisé pendant la copie de « Tout sélectionner » (quelques ms), rien n'est copié.
- Quand VoiceOver est actif, le texte est reconstruit à chaque image : le mettre en cache par `row_rev`.

## Tests et outillage
- `held_key_repeats` vérifie une constante.
- Tests instables sous charge : `ensure_starts_daemon_after_attempt_on_stopping_one`, `simulated_reboot_restores_with_separator`.
- AZERTY : si ⌘0 (⌘⇧à) ou ⌘+ ne répondent pas pendant la vérification du propriétaire, ajouter des liaisons équivalentes.
