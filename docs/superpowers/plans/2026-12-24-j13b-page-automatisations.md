# J13b — Page Automatisations : plan d'implémentation

> **Remplacé** le 2026-12-28 par les plans `2026-12-28-j13*.md` et la spec
> `2026-12-28-j13-bots-automatisations-design.md` (lettres des plans redistribuées : voir la spec). Ne se construit plus.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Découpage :** deuxième plan de J13 (J13a → (**J13b** ∥ J13c) → J13d → …), 8 tâches. Part de `j3-projets` **après la
fusion de J13a**. **App seule** (`crates/nyris-app`) : aucun changement du démon, du protocole ni de la CLI ; les
numéros réservés à J13b (`Request` 534–535, champs 330–339 ; table de J13a) restent libres sauf manque découvert, qui
s'ajoute alors dans ce bloc par la tâche qui le découvre. **La tâche 5** lit les messages de J13c (`WebhookList`,
`WebhookCalls`, `TriggerEvent`, `automations.triggers.v1`) : elle attend la fusion de **J13c tâche 1** (contrat) ; si
J13c n'est pas fusionné quand J13b y arrive, elle s'écrit contre le faux démon de l'app avec ces messages et se
fusionne après J13c tâche 1. Un seul agent lourd ; J13c tourne à côté.
**Amendement (pré-vol J13, C18)** : J13b fusionne **après** J13c (sa tâche 5 a besoin des types de J13c T1 pour
compiler) ; si J13c n'est pas fusionné, J13b attend avant sa fusion, jamais l'inverse.

**Goal :** l'humain voit, écrit, accorde et suit ses automatisations dans une page de l'app, et répond aux cartes de
leurs exécutions sans quitter Nyris.

**Architecture :** module neuf `crates/nyris-app/src/automations/` (`mod.rs` vue typée et ouverture, `list.rs`,
`editor.rs`, `grant_modal.rs`, `detail.rs`, `run_page.rs`, `events.rs`, `needs_you.rs`) ; touche `rail.rs` (J8c),
`activity/{mod.rs,feed.rs}` et `run_view/cards.rs` (J10c), `confirm_modal.rs` (J8a), `palette/` et `commands.rs`,
`keymap/defaults.rs` (J1), `notify.rs` (J6c). Les données viennent du démon par les méthodes du client posées par J13a
tâche 1 ; l'app garde un modèle en mémoire, rafraîchi par `AutomationsChanged`, `AutomationRunsChanged`,
`NeedsYouChanged` (et `TriggerEvent` de J13c). Tout calcul de règle (planning, refus de l'accès complet) passe par
`nyris_runtime::{schedule, automations}` : l'app ne réécrit aucune règle du démon.

**Tech Stack :** Rust 1.100.1, gpui (version du lock, comme J1 à J12), `nyris-ui` (jetons `NyrisTokens`), `nyris-runtime`
(`schedule`, `automations`), `jiff` 0.2 (déjà au lock ; via `nyris-runtime`). La différence arrive du démon en texte unifié : l'app la colore
seulement. **Aucun crate neuf.**

**Spec :** `docs/superpowers/specs/2026-12-24-j13-bots-automatisations-design.md` (révisée par `e39c22a`) : §5.2 « Ce
que la modale montre » ; §5.3 (accès complet grisé) ; §5.4 (aperçu) ; §5.5 (états) ; §5.9 en entier ; §5.12 (cartes
des exécutions) ; §5.34, §5.35, §5.36 (page de 1 000 automatisations), §5.37 ; §6 « App » ; §7 « J13b » ; §8 l. 758.
Plan socle : `2026-12-24-j13a-socle-automatisations.md` (table des numéros, Global Constraints, `GrantReview`,
`NeedsYouCard`, `schedule::{upcoming, describe}`, `automations::full_access_refusal`). Plans amont :
`2026-12-24-j8c-skills-rail.md` (`RailItem`, `visible_items`, vue typée de la feuille `view`, forme de
`open_skills_page`), `2026-12-24-j10c-activite-execution.md` (`activity/feed.rs`, `run_view/cards.rs`, `accepts`),
`2026-12-24-j8a-socle-cli.md` (`confirm_modal.rs`, 500 ms, « Annuler » par défaut), `2026-12-24-j7d-composeur.md`
(composer), `2026-12-24-j7a-socle-chat.md` (`open_chat`), `2026-12-24-j4d-navigation-statut.md` (palette ⌘J), `2026-12-24-j6c-attention.md`
(`notify.rs`).

**Sources (MIT) :** Orca (Lovecast Inc., `aa011193`, clone `/Users/e-pluchart/projects/perso/.refs/orca`) :
`src/renderer/src/components/automations/` (liste, détail, exécutions, J et K), `src/shared/automations/
automation-run-row-copy.ts` (libellés des événements, traduits). Rien d'autre lu ; aucun code GPL.

**Écart avec la spec §7 :** aucun dans l'ordre (huit tâches, une pour une). Précisions :
- **Retour à la liste** : ⌘[ (Alt+← hors macOS), jamais Échap (spec §5.34 révisée) : Échap garde son sens dans le chat
  ouvert de la page d'exécution.
- **« Relancer »** une exécution qui n'a pas démarré = `AutomationRunNow` (J13a) ; il n'y a pas de requête de
  relance dédiée.
- **Cartes « Besoin de vous »** : J13b les dessine depuis `NeedsYouCard` (J13a T12) ; les cartes de bot (accès,
  caractère, réglage, proposition) sont dessinées par J13d T14 avec les mêmes composants.

## Global Constraints

Toutes celles de J13a (section « Global Constraints », reprises ici par renvoi, elles valent mot pour mot), plus :
- « Atelier : graphite `#0e0f11`, accent ambre `#e0a458` réservé au focus, à la pastille « Besoin de vous », aux cartes
  d'accord et à « Accès complet ». États d'exécution par icône et mot, jamais la seule couleur. » Couleurs par
  `NyrisTokens` (J1) seulement ; thèmes clair et sombre.
- « aucun raccourci global par défaut » ; dans les pages : ⌘F (Ctrl+F) filtre ; ↑ ↓ depuis la recherche ; Entrée
  ouvre ; ← → change d'onglet dans un détail ; J et K entre exécutions ; ⌘[ (Alt+←) revient à la liste ; « J, K, ← et
  → vivent dans le contexte `AutomationsList`, jamais dans un champ de saisie ». Chaque liaison passe le contrôle de
  conflits de J1 et la table de J10 §5.23 ; aucune liaison `ctrl-alt-0` (AltGr+0 = `@` sous Windows AZERTY).
- Modale d'accord : « Annuler » par défaut, « Autoriser cette version » au clic ou ⌘↩ (Ctrl+Entrée), **rien dans les
  500 premières ms** (`accepts` de J8a).
- Le résumé et la différence de la modale viennent **du démon** (`GrantReview`) : l'app ne compose aucun texte
  d'accord elle-même et ne calcule aucune empreinte ; elle renvoie l'empreinte reçue.
- Une carte de permission ou de question se dessine depuis `NeedsYouCard` (demande **enregistrée** par le démon),
  jamais depuis le texte de l'agent ; aucune carte de chat sans humain n'a « Oui, et ne plus demander ».
- Budget : page de 1 000 automatisations et 100 000 exécutions ≤ 100 ms à l'ouverture (liste virtualisée ; exécutions
  lues par page de 100, `AutomationRunsList { limit, before_ms }`).
- Tests app : `TestAppContext`, fenêtres headless de gpui-kit, faux démon de l'app (J2) ; aucun implémenteur ne lance
  `nyris-app` ni `Nyris.app` ; `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3` ; clippy du workspace.

## Review Focus

1. **Un accord sur une autre version que celle montrée** : la définition change entre l'ouverture de la modale et le
   clic (agent qui écrit `./check.sh`) ; l'app renvoie l'empreinte **reçue avec le résumé**, le démon répond
   `grant_stale`, la modale se recharge avec la nouvelle différence et un bandeau « La définition a changé : relisez ».
   → tâche 3 (`grant_modal_sends_shown_digest`, `grant_stale_reloads`).
2. **Un clic trop tôt ou Entrée** dans la modale : rien d'accordé avant 500 ms ; Entrée active « Annuler » ; seul ⌘↩
   ou un clic réel accorde. → tâche 3 (`grant_modal_500ms_cancel_default`).
3. **J ou K tapés dans le composer** du chat ouvert sur la page d'exécution, ou Échap : le texte reçoit la lettre,
   Échap interrompt le tour (J7), la page ne bouge pas ; ⌘[ revient. → tâche 4 (`jk_not_in_text_field`,
   `escape_stays_with_chat`), tâche 7 (`keymap_no_conflict`).
4. **« Accès complet » choisi quand il est interdit** (déclencheur d'entrée de tiers, bot, agent sans mode
   d'approbation qui compte complet) : option grisée avec sa raison, jamais envoyée ; un agent sans mode d'approbation
   affiche « Accès complet » comme niveau réel. → tâche 2 (`full_access_greyed_with_reason`,
   `no_approval_mode_shows_full`).
5. **Le texte d'un tiers rendu comme de l'interface** : entrée d'exécution, corps de webhook, titre d'événement avec
   des séquences de contrôle, du Markdown, des caractères bidirectionnels : montré dans l'encadré « Contenu non
   fiable », caractères de format visibles (`⟦U+202E⟧`), jamais interprété en lien ou en bouton. → tâche 4
   (`run_input_boxed`), tâche 5 (`webhook_body_inert`).

---

### Task 1 : rail « Automatisations », vue `automations`, liste, recherche, filtres, tri

**Files :** Create `crates/nyris-app/src/automations/{mod.rs,list.rs}` ; Modify `crates/nyris-app/src/{rail.rs,
app_command.rs,lib.rs}` ; Test : `#[cfg(test)]` de `list.rs`, `mod.rs`, `rail.rs`.

**Interfaces :**
- Consumes : `RailItem`, `visible_items`, `RailPrefs` (J8c T8) ; fabrique `render_view_slot` (J4b, J5b) ; client
  `automation_list`, `needs_you_list` (J13a T1) ; `schedule::describe` (J13a T3) ; événements `AutomationsChanged`,
  `NeedsYouChanged`.
- Produces :
  - `rail.rs` : `RailItem::Automations` (`"automations"`, « Automatisations », icône Lucide `calendar-clock`, capacité
    `automations.v1`) ; pastille ambre = nombre d'accords en attente ; libellé a11y « Automatisations, 2 accords en
    attente ».
  - `automations/mod.rs` : `pub(crate) fn open_automations_page(workspace_id: &str, activate: bool, window, cx)` (vue
    typée `automations` de la feuille `view`, forme d'`open_skills_page`) ; `PageOpen { page: "automations" }` ;
    `pub(crate) struct AutomationsModel { items: Vec<v1::Automation>, pending: Vec<String>, by_host: … }` rafraîchi par
    les événements ; plusieurs hôtes fusionnés (J11 §5.15 : `host` affiché).
  - `list.rs` :
    - `pub(crate) struct Filters { host: Option<String>, state: Option<StateFilter>, last: Option<String>, agent:
      Option<String>, bot: Option<String> }` ; `pub(crate) enum StateFilter { Granted, Pending, Paused }` ;
      `pub(crate) enum Sort { Name, LastRun }` ;
    - `pub(crate) fn rows(items: &[v1::Automation], query: &str, f: &Filters, sort: Sort) -> Vec<Row>` (pur ; recherche
      sur nom, projet, consigne, sans casse ni accents ; accords en attente **toujours en tête**, puis le tri) ;
    - ligne : nom, hôte, agent, déclencheurs en mots (`describe`), prochaine exécution (relative), dernière exécution
      (icône + mot de l'état + instant relatif), accord (« accordée », « en attente de votre accord », « en pause ») ;
      libellé a11y « Résumé du matin, chaque jour ouvré à 9 h, dernière exécution réussie il y a 2 h, accordée » ;
    - liste virtualisée (`uniform_list`), `aria_active_descendant` ; ↑ ↓ depuis la recherche, Entrée ouvre le détail ;
      ⌘F / Ctrl+F met le focus dans la recherche ;
    - état vide : « Aucune automatisation. « Nouvelle automatisation… » en crée une ; un agent peut aussi en écrire une,
      elle attendra votre accord. »
- [ ] **Step 1 : tests rouges** : `rows_pending_first` ; `rows_search_and_filters` (nom, projet, consigne ; filtres
  combinés) ; `sort_by_last_run` ; `row_accessible_label` ; `rail_badge_counts_pending` ; `page_hidden_without_cap`
  (faux démon sans `automations.v1` → entrée absente du rail) ; `list_budget_1000` (1 000 automatisations → premier rendu
  ≤ 100 ms, mesure dans le test).
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 rows_ sort_by_last row_accessible
  rail_badge_counts page_hidden list_budget` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS ; clippy du workspace.
- [ ] **Step 5 :** commit « app : page Automatisations, liste et rail ».

### Task 2 : éditeur — aperçu des occurrences, niveau grisé avec sa raison, « Créer sur »

**Files :** Create `crates/nyris-app/src/automations/editor.rs` ; Modify `crates/nyris-app/src/automations/{mod.rs,
list.rs}` ; Test : `#[cfg(test)]` de `editor.rs`.

**Interfaces :**
- Consumes : composer de J7d (sans pièces jointes, `Composer::plain`) ; sélecteurs d'hôte, de projet et d'espace
  (J11 §5.15, J3) ; catalogue des agents (J6a, `has_approval_mode` de J13a T4) ; `schedule::{from_proto, upcoming,
  check_gap, describe}` ; `automations::{effective_level, full_access_refusal}` ; client `automation_create`,
  `automation_update`.
- Produces :
  - `pub(crate) struct Draft` (miroir d'`AutomationSpec`) ; `pub(crate) fn to_spec(d: &Draft) -> v1::AutomationSpec` et
    `from_spec` (purs) ;
  - champs : nom ; consigne (composer) ; agent, modèle, effort ; niveau (Défaut, Modifications acceptées, Accès
    complet ; « Accès complet » grisé avec la phrase de `full_access_refusal` quand elle existe ; agent sans mode
    d'approbation → niveau affiché « Accès complet (cet agent n'a pas de mode d'approbation) ») ; « Créer sur » (hôte)
    puis projet (avec « un espace par exécution » et branche de base) ou espace ; planning (préréglages, cron, RRULE)
    avec **aperçu des cinq prochaines occurrences** dans le fuseau choisi (`upcoming`) et l'erreur de `from_proto` /
    `check_gap` sous le champ (« Trop fréquent : 10 minutes au moins entre deux exécutions ») ; attente (`once`, avec
    échéance) ; prévérification (commande, délai) ; reprise de session ; « Avancé » replié : arguments en plus
    (Claude seulement), grâce, plafonds propres (bornés par `AutomationLimitsGet`) ;
  - section « Déclencheurs d'événements » : visible seulement avec `automations.triggers.v1` ; J13c y branche ses
    champs (Reports) ;
  - « Enregistrer » : `automation_create` ou `automation_update`, puis **enchaîne la modale d'accord** (tâche 3) sur
    l'identifiant rendu ; une erreur du démon (`schedule_invalid`, `extra_args_refused`, `full_access_untrusted_trigger`,
    `hidden_characters`, `agent_unsupported_role`) s'affiche sous le champ fautif, en français ;
  - commandes « Nouvelle automatisation… » et « Modifier » (détail).
- [ ] **Step 1 : tests rouges** : `draft_roundtrip` ; `preview_five_occurrences` (jours ouvrés 9:00 Europe/Paris un
  vendredi → lundi… vendredi) ; `preview_dst` (passage à l'heure d'été affiché 3:00) ; `too_frequent_inline` ;
  `full_access_greyed_with_reason` (bot ou déclencheur d'entrée de tiers → grisé, phrase exacte) ;
  `no_approval_mode_shows_full` ; `save_chains_grant_modal` (faux démon : création → modale ouverte sur l'id) ;
  `server_error_under_field`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 draft_roundtrip preview_
  too_frequent full_access_greyed no_approval_mode save_chains server_error` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « app : éditeur d'automatisation, aperçu des occurrences ».

### Task 3 : modale d'accord avec différence ; accords en attente en tête

**Files :** Create `crates/nyris-app/src/automations/grant_modal.rs` ; Modify `crates/nyris-app/src/{confirm_modal.rs,
automations/list.rs}` ; Test : `#[cfg(test)]` de `grant_modal.rs`, `confirm_modal.rs`.

**Interfaces :**
- Consumes : `confirm_modal.rs` et `accepts` (J8a T9 : 500 ms, « Annuler » par défaut) ; `ConfirmHuman.grant`
  (`GrantReview`, J13a T1/T5/T9) ; client `automation_grant_review`, `automation_grant`.
- Produces :
  - `pub(crate) fn open_grant_modal(id: &str, window, cx)` : lit `automation_grant_review(id)` ; montre, dans cet ordre,
    `summary` (texte du démon, une ligne par élément ; « Accès complet » et la prévérification en ambre), `warnings`,
    `spec_diff` (vide → « Première version »), puis une section par `GrantFileDiff` (« Voir la différence » : diff
    unifié coloré ajout/retrait par jetons, police du terminal ; binaire ou trop gros → « 12 Kio → 14 Kio ») ; auteur
    (« écrite par Codex · chat 12 ») en tête ;
  - boutons « Annuler » (défaut, Entrée, Échap) et « Autoriser cette version » (clic réel après 500 ms ou ⌘↩) →
    `automation_grant(id, review.digest)` — **l'empreinte reçue**, jamais recalculée ; `grant_stale` → la modale relit
    `GrantReview` et affiche le bandeau « La définition a changé : relisez » ;
  - `confirm_modal.rs` : une `ConfirmHuman` qui porte `grant` (accord demandé depuis la CLI d'un terminal humain ou par
    `confirm_pending`) se rend avec `grant_modal` au lieu du seul résumé ;
  - liste : bloc « Accords en attente » en tête avec, par ligne, « Voir la différence » (ouvre la modale) ; région
    vivante a11y (consigne et différence lisibles au clavier, Tab entre sections).
- [ ] **Step 1 : tests rouges** : `grant_modal_shows_review` (ordre des sections, ambre sur « Accès complet ») ;
  `grant_modal_500ms_cancel_default` (clic à 300 ms → rien ; Entrée → annulé ; ⌘↩ à 600 ms → accordé) ;
  `grant_modal_sends_shown_digest` ; `grant_stale_reloads` ; `file_diff_binary_sizes` ;
  `confirm_human_with_grant_uses_modal`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 grant_modal grant_stale file_diff_binary
  confirm_human_with_grant` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « app : modale d'accord avec différence par fichier ».

### Task 4 : détail — aperçu, exécutions, page d'exécution, J et K

**Files :** Create `crates/nyris-app/src/automations/{detail.rs,run_page.rs}` ; Modify `crates/nyris-app/src/
automations/mod.rs`, `crates/nyris-app/src/keymap/defaults.rs` ; Test : `#[cfg(test)]` de `detail.rs`, `run_page.rs`.

**Interfaces :**
- Consumes : client `automation_get`, `automation_runs_list`, `automation_run_now`, `automation_run_cancel`,
  `automation_pause`, `automation_remove` ; `open_chat` et le panneau de chat (J7a) ; `AutomationRunsChanged`.
- Produces :
  - `detail.rs` : onglets « Aperçu » (définition lisible, accord, prochaine exécution, plafonds, « Exécuter
    maintenant », « Mettre en pause » / « Reprendre », « Modifier », « Supprimer… » destructive de J8) et
    « Exécutions » (liste par pages de 100, ↑ ↓, Entrée) ; ← → change d'onglet ;
  - `run_page.rs` : `pub(crate) fn untrusted_box(source: &str, text: &str) -> impl IntoElement` (encadré « Contenu non
    fiable — <source> », texte inerte : aucun lien, aucun Markdown, contrôles C0/C1 remplacés, caractères de format
    `⟦U+XXXX⟧` ; repris par la tâche 5 et J13d) ; déclencheur ; entrée de tiers (`input_summary`, puis corps dans
    `untrusted_box`, caractères de format
    montrés `⟦U+XXXX⟧`) ; prévérification (sortie gardée, code) ; état (icône + mot, `waiting_on` en clair : « attend
    votre réponse : permission ») ; usage (jetons, coût, ou « coût non rapporté par Codex ») ; **chat ouvert dans le
    panneau** (historique de J7) ; « Annuler l'exécution » (vivante) ; « Relancer » (exécution qui n'a pas démarré :
    sauts `skipped_*`) → `automation_run_now` ;
  - clavier, contexte `AutomationsList` (jamais actif quand le focus est dans un champ de saisie ou le composer) : J et
    K exécution précédente / suivante, ← → onglets, ⌘[ (Alt+← hors macOS) retour à la liste ; Échap n'est pas lié par
    la page.
- [ ] **Step 1 : tests rouges** : `detail_tabs_arrows` ; `runs_paged_100` ; `run_page_j_k` ; `jk_not_in_text_field`
  (focus dans le composer : J tapé va au texte) ; `escape_stays_with_chat` (Échap → `ChatInterrupt` du faux démon, page
  inchangée) ; `back_is_cmd_bracket` ; `run_input_boxed` ; `relaunch_only_not_started` ; `codex_cost_absent_text`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 detail_tabs runs_paged run_page_j_k
  jk_not_in escape_stays back_is_cmd run_input_boxed relaunch_only codex_cost` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « app : détail d'une automatisation et page d'exécution ».

### Task 5 : événements externes et registre des webhooks (masqués sans `automations.triggers.v1`)

**Files :** Create `crates/nyris-app/src/automations/events.rs` ; Modify `crates/nyris-app/src/automations/{detail.rs,
editor.rs}` ; Test : `#[cfg(test)]` de `events.rs`.

**Interfaces :**
- Consumes (**J13c tâche 1**, fusionnée avant) : `TriggerOptions`, `TriggerEventList`, `WebhookList`, `WebhookCalls`,
  `WebhookCreate` (`WebhookCreated { url }`, montrée une fois), `WebhookRotate`, `WebhookRemove`, `WebhookCheck`,
  événement `TriggerEvent` ; capacité `automations.triggers.v1`.
- Produces :
  - onglet « Événements » du détail d'une automatisation à déclencheurs : derniers événements reçus (résumé du démon,
    source, instant) et leur sort en mot (« lancé », « regroupé », « filtré », « plafond », « doublon », « fait par
    vous ») ; clic → page de l'exécution lancée ;
  - pour un webhook : registre des appels (7 jours) — instant, taille, type, identifiant de livraison, agent HTTP,
    statut en mot, exécution ; corps d'un appel accepté dans `untrusted_box` (tâche 4) ; **jamais l'URL avec sa clé** hors de la
    fenêtre « Copier l'URL » qui suit la création ou la rotation (une seule fois, puis oubliée par l'app) ;
    « Tourner la clé… », « Supprimer le webhook… » (destructive), « Vérifier » (`WebhookCheck`) ;
  - éditeur : section « Déclencheurs d'événements » (sources GitHub et Linear, filtres `in=`, `subject=`, `from=`,
    `except=`, `contains=`, `label=`, `run=`) remplie par `TriggerOptions` ; erreurs de filtre du démon en clair ;
  - sans `automations.triggers.v1` : onglet, section et registre absents (pas grisés).
- [ ] **Step 1 : tests rouges** : `events_outcomes_words` ; `webhook_url_shown_once` ; `webhook_calls_no_key` ;
  `webhook_body_inert` (corps avec Markdown, lien, U+202E → texte inerte, `⟦U+202E⟧`) ; `triggers_hidden_without_cap` ;
  `trigger_filters_from_options`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 events_outcomes webhook_url webhook_calls
  webhook_body triggers_hidden trigger_filters` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « app : événements externes et registre des webhooks ».

### Task 6 : « Besoin de vous » pour les exécutions — filtre du fil d'activité, cartes d'accord, de permission, de question

**Files :** Create `crates/nyris-app/src/automations/needs_you.rs` ; Modify `crates/nyris-app/src/{activity/{mod.rs,
feed.rs},run_view/cards.rs,notify.rs,rail.rs}` ; Test : `#[cfg(test)]` de `needs_you.rs`, `feed.rs`, `notify.rs`.

**Interfaces :**
- Consumes : `NeedsYouList`, `NeedsYouAnswer`, `OutboundHoldAnswer`, `NeedsYouChanged` (J13a T12) ; `accepts` (J8a) ;
  cartes de J10c (`run_view/cards.rs`, bouton par défaut « Refuser ») ; dialogue de confiance de J7a T6.
- Produces :
  - `needs_you.rs` : `pub(crate) fn card_view(card: &v1::NeedsYouCard, …) -> impl IntoElement` par `kind` :
    - `grant` : « Accord » — nom, auteur, « Voir la différence » → modale (tâche 3) ;
    - `permission` : « Permission » — outil et commande **en entier** depuis `title`/`detail` de la carte (demande
      enregistrée), boutons « Non » (défaut) et « Oui une fois » ; jamais « Oui, et ne plus demander » ; « Non » ouvre
      un champ de raison facultatif ;
    - `question` : « Question » — choix de l'agent (J7b `QuestionAnswer`) et « Autre réponse… » ;
    - `trust` : « Confiance du dépôt » — « Voir le dépôt » ouvre le dialogue de J7a ;
    - `held` : « Message retenu » — raison, texte **masqué** en police du terminal, « Envoyer la version masquée » /
      « Jeter » (`OutboundHoldAnswer`) ;
    - chaque carte dit son type, l'automatisation (ou le bot) et l'action (a11y) ; « Ouvrir l'exécution » ;
  - `activity/feed.rs` : filtre « Besoin de vous » (lignes `needs_human` + cartes de `NeedsYouList`) ; pastille du rail
    « Activité » qui compte les cartes ouvertes ;
  - `notify.rs` : clic sur la notification d'une carte → la carte dans la page (au lieu du chat seul, J13a T12) ;
  - J13d T14 réutilise `card_view` pour les cartes de bot.
- [ ] **Step 1 : tests rouges** : `card_per_kind` (cinq genres, libellés a11y) ; `permission_default_no` ;
  `permission_no_always` ; `held_shows_masked_only` ; `feed_needs_you_filter` ; `notify_opens_card`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 card_per_kind permission_default
  permission_no_always held_shows feed_needs_you notify_opens_card` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « app : Besoin de vous pour les exécutions ».

### Task 7 : palette, clavier, accessibilité

**Files :** Modify `crates/nyris-app/src/{commands.rs,palette/mod.rs,keymap/defaults.rs,automations/*}` ; Test :
`#[cfg(test)]` de `commands.rs`, `keymap/defaults.rs`, `automations/list.rs`.

**Interfaces :**
- Consumes : table des commandes (J1, J8c `every_command_is_wired`), palette (J4d), contrôle de conflits (J1).
- Produces :
  - commandes « Automatisations », « Nouvelle automatisation… », « Besoin de vous » (filtre du fil) ; **aucun raccourci
    global** ; décomptes de `every_command_is_wired` mis à jour dans la tâche (règle C18 du pré-vol J12) ;
  - contexte de clavier `AutomationsList` (J, K, ←, →, ⌘[ / Alt+←, ⌘F / Ctrl+F) et `GrantModal` (⌘↩ / Ctrl+Entrée) ;
  - accessibilité : `aria_active_descendant` dans les listes ; région vivante de la modale ; cartes au clavier (Tab,
    Entrée, bouton par défaut « Non » pour une permission) ; tous les libellés en français.
- [ ] **Step 1 : tests rouges** : `palette_automation_commands` ; `keymap_no_conflict` (contrôle de J1 et table de J10
  §5.23 ; pas de `ctrl-alt-0`) ; `every_command_is_wired` (décomptes neufs) ; `a11y_labels_french`.
- [ ] **Step 2 :** `nice -n 10 cargo test -j 3 -p nyris-app -- --test-threads=3 palette_automation keymap_no_conflict
  every_command_is_wired a11y_labels` → FAIL.
- [ ] **Step 3 :** implémenter.
- [ ] **Step 4 :** → PASS.
- [ ] **Step 5 :** commit « app : palette, clavier et accessibilité des automatisations ».

### Task 8 : bout en bout, `features.md`

**Files :** Create `crates/nyris-app/tests/automations_page.rs` ; Modify `docs/features.md` ; Test : le fichier créé,
suite complète.

**Interfaces :**
- Consumes : tout ce qui précède.
- Produces :
  - `automations_page.rs` (fenêtre headless, faux démon) : créer depuis l'éditeur → modale → accorder (après 500 ms) →
    la ligne passe « accordée » ; une exécution `waiting{permission}` → carte « Besoin de vous » → « Non » → réponse
    reçue par le faux démon ; page d'exécution J/K ; ⌘[ revient ;
  - `docs/features.md` : table ci-dessous.
- [ ] **Step 1 :** écrire le test → FAIL.
- [ ] **Step 2 :** `features.md`.
- [ ] **Step 3 :** suite complète une fois : `nice -n 10 cargo test -j 3 --workspace -- --test-threads=3`, clippy du
  workspace, `cargo fmt --all --check` → verts.
- [ ] **Step 4 :** commit « J13b : bout en bout, features.md ».

## `docs/features.md` : lignes de J13b

| Ligne | Après J13b | Tâche |
|---|---|---|
| 758 page Automatisations | `[x]` « liste, éditeur avec aperçu, modale d'accord et différence, détail, exécutions, événements externes, registre des webhooks (J13b) » (événements : avec J13c) | 1–5, 8 |
| 743 « Besoin de vous » | `[~]` « cartes des exécutions dans l'app (J13b) ; bots : J13d ; accès : J13f » | 6 |
| 756 automatisations | note « page : J13b » | 8 |

> **Amendement (pré-vol J13, C18)** : la ligne 756 passe à `[x]` « planning, cible, prévérification, grâce, reprise, à la
> demande, historique, annulation, accord par empreinte (J13a) ; page (J13b) ; déclencheurs : l. 759 » (aucun autre plan
> ne la ferme).

## Reports

| Sujet | Plan |
|---|---|
| Champs des déclencheurs GitHub, Linear, webhook dans l'éditeur, alimentés par `TriggerOptions` | J13c T1, T3 (contrat), ici T5 |
| Cartes de bot (accès, caractère, réglage, proposition) avec `card_view` ; accueil du bot | J13d T14 |
| Écrans mobiles des automatisations | J13i, J13j |

## Self-review

- **Couverture** : §5.9 rail → 1 ; liste → 1 ; éditeur → 2 ; détail et page d'exécution → 4 ; événements externes →
  5 ; accords en attente → 3 ; §5.12 cartes des exécutions → 6 ; §5.34 → 4, 7 ; §5.35 → 1–6 ; §5.36 page → 1 ; §5.37 →
  1, 3, 6, 7 ; §6 « App » (page, éditeur, aperçu, accès complet grisé, modale) → 1–3, 8 ; §7 J13b : huit tâches, une
  pour une ; §8 l. 758 → 8.
- **Types** : aucun type de protocole neuf ; `Draft`, `rows`, `card_view`, `open_grant_modal`, `untrusted_box` définis une fois et
  repris par J13d T14.
- **Numéros** : aucun utilisé ; bloc 534–535 et champs 330–339 laissés libres.
- **Review Focus** : cinq lignes, chacune testée dans sa tâche (3 ; 3 ; 4, 7 ; 2 ; 4, 5).
