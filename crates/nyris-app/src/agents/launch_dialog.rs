//! Dialogue « Nouvel agent… » (J6b, spec §5.6) : agent (installés et activés, défaut du catalogue),
//! invite multiligne (Entrée : saut de ligne ; ⌘↩ ou « Lancer » : lancement), modèle, effort et
//! permission. Lancé, un onglet neuf dans la zone d'où vient la commande, par `TerminalCreate.agent`.
//!
//! Modèle et effort sont des champs libres : le catalogue de J6a ne porte pas la liste des modèles
//! d'Orca ; le démon refuse ce qui n'est pas un mot sûr. Champs masqués pour un agent dont le
//! catalogue n'a pas le drapeau (le démon les ignorerait). Permission : Claude et Codex seulement
//! (le démon refuse toute autre que « Défaut » ailleurs) ; le dernier choix est retenu par agent dans
//! `settings.json` (`agents.<id>.lastPermission`).
//!
//! Valeur `full-access` de « Accès complet » reprise d'Orca (MIT, « Copyright (c) 2026 Lovecast Inc. »,
//! commit `aa011193`) : `agentPermissionDefault`. Valeur seulement, code écrit pour Nyris.

use std::sync::Arc;

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, IntoElement, Render, SharedString,
    Subscription, WeakEntity, Window, div, prelude::*,
};
use gpui_kit::component::IndexPath;
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::Connection;
use nyris_ui::zoom::scaled;

use super::launchable;
use crate::menus::{AppSettings, save_settings, show_toast};
use crate::sidebar::form::{self, Form, FormView};
use crate::sidebar::{call, error_text};
use crate::tab_area::TabArea;
use crate::terminal::view::offline_hint;

gpui::actions!(
    agent_fields,
    [
        /// Tab dans un champ d'agent (l'invite multiligne comprise) : champ suivant, jamais une
        /// tabulation (le démon la refuserait).
        NextField,
        /// Maj-Tab : champ précédent.
        PrevField
    ]
);

/// Invite au plus, en caractères (borne du démon, celle des commandes rapides de J2c1).
const PROMPT_MAX: usize = 4000;

/// Choix de permission : valeur envoyée, libellé, valeur gardée dans `lastPermission`.
const PERMISSIONS: [(v1::Permission, &str, &str); 3] = [
    (v1::Permission::Default, "Défaut", "default"),
    (
        v1::Permission::AcceptEdits,
        "Modifications acceptées",
        "accept-edits",
    ),
    (v1::Permission::FullAccess, "Accès complet", "full-access"),
];

/// Avertissement montré sous « Accès complet ».
pub(crate) const FULL_ACCESS_WARNING: &str = "L'agent pourra tout faire sans demander.";

/// Agents dont le démon connaît les drapeaux de permission (Claude, Codex).
fn takes_permission(agent: &str) -> bool {
    matches!(agent, "claude" | "codex")
}

/// L'agent prend un modèle au lancement.
fn takes_model(agent: &str) -> bool {
    nyris_runtime::agents::find(agent).is_some_and(|d| d.model_flag.is_some())
}

/// L'agent prend un effort au lancement (Codex par `-c`, sans drapeau au catalogue).
fn takes_effort(agent: &str) -> bool {
    agent == "codex" || nyris_runtime::agents::find(agent).is_some_and(|d| d.effort_flag.is_some())
}

/// Dernière permission retenue pour `agent` ; inconnue ou absente : « Défaut ».
fn remembered(agent: &str, cx: &App) -> v1::Permission {
    let saved = cx
        .try_global::<AppSettings>()
        .and_then(|s| s.settings.last_permission(agent).map(str::to_owned));
    PERMISSIONS
        .iter()
        .find(|(_, _, key)| saved.as_deref() == Some(*key))
        .map_or(v1::Permission::Default, |(p, ..)| *p)
}

/// Retient `permission` pour `agent`, en mémoire et dans `settings.json` (relu juste avant, comme les
/// autres réglages de l'app) ; un échec d'écriture est dit par un toast, le lancement part quand même.
fn remember(agent: &str, permission: v1::Permission, cx: &mut App) {
    let Some((_, _, key)) = PERMISSIONS.iter().find(|(p, ..)| *p == permission) else {
        return;
    };
    if !cx.has_global::<AppSettings>() {
        return;
    }
    let state = cx.global_mut::<AppSettings>();
    // Déjà retenue, ou « Défaut » sans rien de retenu : rien à écrire.
    match state.settings.last_permission(agent) {
        Some(saved) if saved == *key => return,
        None if permission == v1::Permission::Default => return,
        _ => {}
    }
    let saved = match state.path.clone() {
        Some(path) => save_settings(&path, |s| s.set_last_permission(agent, key)),
        None => Ok(()),
    };
    match saved {
        // En mémoire seulement une fois écrite : la mémoire ne dit jamais plus que le fichier.
        Ok(()) => cx
            .global_mut::<AppSettings>()
            .settings
            .set_last_permission(agent, key),
        Err(message) => {
            tracing::error!("{message}");
            show_toast(
                Notification::error(message).title("Permission non retenue"),
                cx,
            );
        }
    }
}

/// Ouvre le dialogue pour la zone `area` (connexion `conn`) : catalogue relu d'abord ; illisible, un
/// toast. Hors ligne : l'avis habituel ; démon sans `agent.v1` : rien.
pub(crate) fn open(
    area: WeakEntity<TabArea>,
    conn: Option<Arc<Connection>>,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(conn) = conn else {
        offline_hint(cx);
        return;
    };
    if !conn.supports(nyris_protocol::CAP_AGENT) {
        return;
    }
    let asked = call(cx, async move { conn.agent_catalog().await });
    window
        .spawn(cx, async move |cx| {
            let got = asked.await;
            cx.update(|window, cx| match got {
                // Un dialogue ouvert pendant la lecture (deux « Nouvel agent… » rapprochés, un autre
                // dialogue) : on ne l'empile pas.
                Ok(_) if window.has_active_dialog(cx) => {}
                Ok(catalog) => {
                    let view = cx.new(|cx| LaunchDialog::new(area, &catalog, window, cx));
                    #[cfg(test)]
                    tests::OPEN.with(|o| *o.borrow_mut() = Some(view.clone()));
                    let spec = form::Spec {
                        id: "agent-launch",
                        title: "Nouvel agent".into(),
                        submit: "Lancer",
                    };
                    form::show(spec, view.clone(), window, cx);
                    let prompt = view.read(cx).fields.read(cx).prompt.clone();
                    prompt.update(cx, |p, cx| p.focus(window, cx));
                }
                Err(e) => show_toast(
                    Notification::error(error_text(&e)).title("Agents indisponibles"),
                    cx,
                ),
            })
            .ok();
        })
        .detach();
}

/// Une entrée de la liste « Agent ».
#[derive(Clone, Debug, PartialEq)]
struct AgentChoice {
    id: String,
    name: String,
}

impl SearchableListItem for AgentChoice {
    type Value = String;

    fn title(&self) -> SharedString {
        self.name.clone().into()
    }

    fn value(&self) -> &String {
        &self.id
    }
}

/// Ce que les champs d'agent disent à la vue qui les porte.
pub(crate) enum AgentFieldsEvent {
    /// Agent choisi dans la liste.
    Agent(String),
    /// Frappe dans un champ.
    Edited,
    /// ⌘↩ (Ctrl-Entrée hors macOS) dans un champ.
    Submit,
}

/// Champs partagés par « Nouvel agent… » et la section « Agent » de « Nouvel espace » : agent (installés
/// et activés, défaut du catalogue), invite multiligne (Entrée : saut de ligne), modèle, effort ; la
/// règle de l'invite vit ici seulement (`launch`). La permission reste au dialogue « Nouvel agent… ».
pub(crate) struct AgentFields {
    /// Préfixe des sélecteurs de test (`<id>-none`, `<id>-effort`).
    id: &'static str,
    agents: Entity<SelectState<SearchableVec<AgentChoice>>>,
    /// Agent choisi ; vide : aucun agent installé et activé.
    agent: String,
    pub(crate) prompt: Entity<TextareaState>,
    pub(crate) model: Entity<InputState>,
    pub(crate) effort: Entity<InputState>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<AgentFieldsEvent> for AgentFields {}

impl AgentFields {
    pub(crate) fn new(
        id: &'static str,
        catalog: &v1::AgentCatalog,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let choices: Vec<AgentChoice> = launchable(catalog)
            .map(|a| AgentChoice {
                id: a.id.clone(),
                name: a.name.clone(),
            })
            .collect();
        let at = choices
            .iter()
            .position(|c| c.id == catalog.default_agent)
            .or((!choices.is_empty()).then_some(0));
        let agent = at.map(|i| choices[i].id.clone()).unwrap_or_default();
        let agents = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(choices),
                at.map(|i| IndexPath::default().row(i)),
                window,
                cx,
            )
        });
        let prompt = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(4, 12)
                .placeholder("Ce que l'agent doit faire (facultatif)")
        });
        let line = |window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder("Celui de l'agent"))
        };
        let (model, effort) = (line(window, cx), line(window, cx));
        // Entrée seule fait une ligne dans l'invite (le champ la garde) ; ⌘↩ est dit à la vue.
        let on = |_: &mut Self, e: &InputEvent, _: &mut Window, cx: &mut Context<Self>| match e {
            InputEvent::PressEnter {
                secondary: true, ..
            } => cx.emit(AgentFieldsEvent::Submit),
            InputEvent::Change => cx.emit(AgentFieldsEvent::Edited),
            _ => {}
        };
        let subs = vec![
            cx.subscribe_in(&agents, window, |v, _, e: &SelectEvent<_>, _, cx| {
                if let SelectEvent::Confirm(Some(id)) = e {
                    v.set_agent(id.clone(), cx);
                    cx.emit(AgentFieldsEvent::Agent(id.clone()));
                }
            }),
            cx.subscribe_in(&prompt, window, move |v, _, e, w, cx| on(v, e, w, cx)),
            cx.subscribe_in(&model, window, move |v, _, e, w, cx| on(v, e, w, cx)),
            cx.subscribe_in(&effort, window, move |v, _, e, w, cx| on(v, e, w, cx)),
        ];
        Self {
            id,
            agents,
            agent,
            prompt,
            model,
            effort,
            _subs: subs,
        }
    }

    /// Agent choisi ; vide : aucun agent installé et activé.
    pub(crate) fn agent(&self) -> &str {
        &self.agent
    }

    pub(crate) fn set_agent(&mut self, id: String, cx: &mut Context<Self>) {
        self.agent = id;
        cx.notify();
    }

    /// Invite tapée, telle quelle.
    pub(crate) fn prompt_text(&self, cx: &App) -> String {
        self.prompt.read(cx).value().to_string()
    }

    /// Met `text` dans l'invite s'il passe la règle de l'invite, sinon la vide (au démon d'y mettre
    /// sa valeur de repli) ; rend ce qui y est mis.
    pub(crate) fn prefill(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> String {
        let text = match prompt_refusal(text, &self.agent) {
            None => text.to_owned(),
            Some(_) => String::new(),
        };
        let shown = text.clone();
        self.prompt
            .update(cx, |p, cx| p.set_value(shown, window, cx));
        text
    }

    /// Le lancement demandé, permission « Défaut » ; ce que le démon refuserait de l'invite, dit ici.
    pub(crate) fn launch(&self, cx: &App) -> Result<v1::AgentLaunch, &'static str> {
        if self.agent.is_empty() {
            return Err("Aucun agent installé et activé");
        }
        let prompt = clean_prompt(&self.prompt.read(cx).value(), &self.agent)?;
        let field = |shown: bool, state: &Entity<InputState>| match shown {
            true => state.read(cx).value().trim().to_owned(),
            false => String::new(),
        };
        Ok(v1::AgentLaunch {
            agent: self.agent.clone(),
            prompt,
            model: field(takes_model(&self.agent), &self.model),
            effort: field(takes_effort(&self.agent), &self.effort),
            permission: v1::Permission::Default as i32,
            account_id: String::new(),
        })
    }
}

/// Invite `text` pour l'agent `agent` nettoyée (fins de ligne `\r\n` en `\n`, espaces des bouts
/// retirées), ou ce que le démon en refuserait. Règle du dialogue, des champs de « Nouvel espace » et
/// des commandes rapides d'invite.
pub(crate) fn clean_prompt(text: &str, agent: &str) -> Result<String, &'static str> {
    let prompt = text.replace("\r\n", "\n");
    let prompt = prompt.trim();
    match prompt_refusal(prompt, agent) {
        Some(why) => Err(why),
        None => Ok(prompt.to_owned()),
    }
}

/// Ce que le démon refuserait de l'invite `prompt` (déjà nettoyée) pour l'agent `agent` : trop longue,
/// un caractère qu'il ne cite pas pour le shell, ou un `-` en tête pour un agent qui prend l'invite en
/// argument sans `--` devant (elle serait lue comme une option ; agent vide, celui par défaut : non
/// vérifié ici, le démon tranche).
fn prompt_refusal(prompt: &str, agent: &str) -> Option<&'static str> {
    if prompt.chars().count() > PROMPT_MAX {
        return Some("4 000 caractères au plus pour l'invite");
    }
    let bare_argv = nyris_runtime::agents::find(agent)
        .is_some_and(|d| d.prompt == nyris_runtime::agents::PromptMode::Argv && !d.separator);
    if bare_argv && prompt.starts_with('-') {
        return Some("Pour cet agent, l'invite ne peut pas commencer par « - »");
    }
    // Le démon cite l'invite pour le shell : ni tabulation, ni `\`, ni autre caractère de contrôle.
    prompt
        .chars()
        .any(|c| c == '\\' || (c.is_control() && c != '\n'))
        .then_some("L'invite ne peut contenir ni tabulation, ni « \\ », ni caractère de contrôle")
}

impl Render for AgentFields {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let label = |text: &'static str| div().text_sm().text_color(muted).child(text);
        let id = self.id;
        let agent = self.agent.clone();
        let none = agent.is_empty().then(|| {
            div()
                .debug_selector(move || format!("{id}-none"))
                .text_sm()
                .text_color(muted)
                .child(super::NO_AGENT_TEXT)
        });
        let model = takes_model(&agent).then(|| {
            v_flex()
                .gap_1()
                .child(label("Modèle"))
                .child(Input::new(&self.model).aria_label("Modèle"))
        });
        let effort = takes_effort(&agent).then(|| {
            v_flex()
                .debug_selector(move || format!("{id}-effort"))
                .gap_1()
                .child(label("Effort"))
                .child(Input::new(&self.effort).aria_label("Effort"))
        });
        v_flex()
            .key_context("AgentFields")
            .on_action(|_: &NextField, window, cx| window.focus_next(cx))
            .on_action(|_: &PrevField, window, cx| window.focus_prev(cx))
            .gap(scaled(6., cx))
            .child(label("Agent"))
            .child(
                div()
                    .debug_selector(move || format!("{id}-agent"))
                    .child(Select::new(&self.agents).accessibility_label("Agent")),
            )
            .children(none)
            .child(label("Invite"))
            .child(Textarea::new(&self.prompt).aria_label("Invite"))
            .children(model)
            .children(effort)
    }
}

pub(crate) struct LaunchDialog {
    area: WeakEntity<TabArea>,
    pub(crate) fields: Entity<AgentFields>,
    permission: v1::Permission,
    form: Form,
    _subs: Vec<Subscription>,
}

impl LaunchDialog {
    fn new(
        area: WeakEntity<TabArea>,
        catalog: &v1::AgentCatalog,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let fields = cx.new(|cx| AgentFields::new("agent-launch", catalog, window, cx));
        let subs = vec![cx.subscribe_in(
            &fields,
            window,
            |v, _, e: &AgentFieldsEvent, window, cx| match e {
                AgentFieldsEvent::Agent(id) => v.agent_chosen(id, cx),
                AgentFieldsEvent::Submit => v.submit(window, cx),
                AgentFieldsEvent::Edited if v.form.error.take().is_some() => cx.notify(),
                AgentFieldsEvent::Edited => {}
            },
        )];
        let permission = remembered(fields.read(cx).agent(), cx);
        Self {
            area,
            fields,
            permission,
            form: Form::default(),
            _subs: subs,
        }
    }

    /// Agent choisi : sa dernière permission retenue revient.
    fn agent_chosen(&mut self, id: &str, cx: &mut Context<Self>) {
        self.permission = remembered(id, cx);
        self.form.error = None;
        cx.notify();
    }

    fn choose_permission(&mut self, permission: v1::Permission, cx: &mut Context<Self>) {
        self.permission = permission;
        cx.notify();
    }

    /// Le lancement demandé (champs partagés et permission).
    fn request(&self, cx: &App) -> Result<v1::AgentLaunch, &'static str> {
        let launch = self.fields.read(cx).launch(cx)?;
        let permission = match takes_permission(&launch.agent) {
            true => self.permission,
            false => v1::Permission::Default,
        };
        Ok(v1::AgentLaunch {
            permission: permission as i32,
            ..launch
        })
    }
}

impl FormView for LaunchDialog {
    fn form(&mut self) -> &mut Form {
        &mut self.form
    }

    /// « Lancer », ⌘↩ : la permission retenue pour l'agent, l'onglet demandé, le dialogue fermé ; un
    /// refus du démon arrive en toast « Agent non lancé ».
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.blocked() {
            return;
        }
        let launch = match self.request(cx) {
            Ok(launch) => launch,
            Err(why) => {
                self.form.error = Some(why.into());
                cx.notify();
                return;
            }
        };
        if takes_permission(&launch.agent) {
            remember(&launch.agent, launch.permission(), cx);
        }
        self.area
            .update(cx, |a, cx| a.new_agent_tab(launch, cx))
            .ok();
        self.form.close(window, cx);
    }
}

impl Render for LaunchDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let agent = self.fields.read(cx).agent().to_owned();
        let selected = PERMISSIONS.iter().position(|(p, ..)| *p == self.permission);
        let this = cx.weak_entity();
        let warning = (self.permission == v1::Permission::FullAccess).then(|| {
            div()
                .debug_selector(|| "agent-launch-full-access".into())
                .text_sm()
                .text_color(cx.theme().warning)
                .child(FULL_ACCESS_WARNING)
        });
        let permission = takes_permission(&agent).then(|| {
            v_flex()
                .debug_selector(|| "agent-launch-permission".into())
                .gap_1()
                .child(div().text_sm().text_color(muted).child("Permission"))
                .child(
                    RadioGroup::horizontal("agent-launch-permission")
                        .children(PERMISSIONS.iter().enumerate().map(|(ix, (p, text, _))| {
                            // L'avertissement de l'accès complet est lu avec son choix.
                            let read = match p {
                                v1::Permission::FullAccess => {
                                    format!("Permission {text} : {FULL_ACCESS_WARNING}")
                                }
                                _ => format!("Permission {text}"),
                            };
                            Radio::new(*text)
                                .label(*text)
                                .accessibility_label(read)
                                .debug_selector(move || format!("agent-launch-permission-{ix}"))
                        }))
                        .selected_index(selected)
                        .on_click(move |ix, _, cx| {
                            let Some((p, ..)) = PERMISSIONS.get(*ix) else {
                                return;
                            };
                            this.update(cx, |v, cx| v.choose_permission(*p, cx)).ok();
                        }),
                )
                .children(warning)
        });
        v_flex()
            .key_context("AgentLaunch")
            .debug_selector(|| "agent-launch".into())
            .gap(scaled(6., cx))
            .child(self.fields.clone())
            .children(permission)
            .children(self.form.error_el("agent-launch", cx))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;

    use gpui::TestAppContext;

    use super::*;
    use crate::view_slot::daemon_tests::{Fake, fake_with};

    thread_local! {
        pub(crate) static OPEN: RefCell<Option<Entity<LaunchDialog>>> = const { RefCell::new(None) };
    }

    impl LaunchDialog {
        /// Agent choisi comme dans la liste.
        fn choose_agent(&mut self, id: String, cx: &mut Context<Self>) {
            self.fields.update(cx, |f, cx| f.set_agent(id.clone(), cx));
            self.agent_chosen(&id, cx);
        }
    }

    /// Un onglet A{a}.
    const ONE: &str = r#"{"v":2,"tabs":[{"id":"A","tree":{"terminal":"a","active":true}}],
        "active":"A","mru":["A"]}"#;

    /// Faux démon avec `agent.v1`, onglet montré.
    fn setup(cx: &mut TestAppContext) -> Fake<'_> {
        let caps = [
            "mux.v1",
            nyris_protocol::CAP_LAYOUT_TABS,
            nyris_protocol::CAP_AGENT,
        ];
        let mut f = fake_with(cx, ONE, &["a"], &caps);
        f.wait("onglet montré", |f| f.cx.debug_bounds("tab-0").is_some());
        f
    }

    /// Le dialogue ouvert sur la zone de `f`, invite focalisée.
    fn opened(f: &mut Fake) -> Entity<LaunchDialog> {
        OPEN.with(|o| o.borrow_mut().take());
        f.area.update_in(f.cx, |a, window, cx| {
            open(cx.weak_entity(), a.connection(cx), window, cx)
        });
        f.wait("dialogue", |_| OPEN.with(|o| o.borrow().is_some()));
        OPEN.with(|o| o.borrow().clone()).unwrap()
    }

    fn launch_keys() -> &'static str {
        if cfg!(target_os = "macos") {
            "cmd-enter"
        } else {
            "ctrl-enter"
        }
    }

    /// Lancements reçus par le faux démon.
    fn launches(f: &Fake) -> Vec<v1::AgentLaunch> {
        f.created().into_iter().filter_map(|c| c.agent).collect()
    }

    /// Invite sur deux lignes, ⌘↩ : un `TerminalCreate` avec l'agent par défaut du catalogue et
    /// l'invite exacte ; le dialogue se ferme.
    #[gpui::test]
    fn secondary_enter_launches(cx: &mut TestAppContext) {
        let mut f = setup(cx);
        opened(&mut f);
        f.cx.simulate_input("Corrige le test");
        f.cx.simulate_keystrokes("enter");
        f.cx.simulate_input("puis lance-le");
        f.cx.simulate_keystrokes(launch_keys());
        f.wait("lancé", |f| !launches(f).is_empty());
        assert_eq!(
            launches(&f),
            [v1::AgentLaunch {
                agent: "claude".into(),
                prompt: "Corrige le test\npuis lance-le".into(),
                ..Default::default()
            }]
        );
        f.wait("dialogue fermé", |f| {
            f.cx.debug_bounds("agent-launch-submit").is_none()
        });
    }

    /// Au clavier seul : Tab quitte l'invite (aucune tabulation écrite) et, de champ en champ, atteint
    /// « Lancer » ; Entrée dessus lance.
    #[gpui::test]
    fn tab_reaches_launch(cx: &mut TestAppContext) {
        use crate::test_support::a11y_tree;
        let mut f = setup(cx);
        let view = opened(&mut f);
        f.cx.simulate_accessibility_activation();
        f.cx.simulate_input("Corrige");
        let focused_label = |f: &mut Fake| {
            f.frame();
            let (nodes, focus) = a11y_tree(f.cx);
            focus
                .and_then(|k| nodes.get(&k)?["aria"]["label"].as_str().map(str::to_owned))
                .unwrap_or_default()
        };
        let mut seen = Vec::new();
        for _ in 0..12 {
            f.cx.simulate_keystrokes("tab");
            let label = focused_label(&mut f);
            if label == "Lancer" {
                break;
            }
            seen.push(label);
        }
        assert_eq!(
            seen,
            ["Modèle", "Effort", "Permission Défaut", "Annuler"],
            "parcours"
        );
        assert_eq!(focused_label(&mut f), "Lancer");
        let typed = view.read_with(f.cx, |v, cx| v.fields.read(cx).prompt_text(cx));
        assert_eq!(typed, "Corrige", "aucune tabulation dans l'invite");
        // gpui presse le bouton focalisé au relâchement de la touche.
        f.cx.simulate_keystrokes("enter");
        f.cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        f.wait("lancé", |f| !launches(f).is_empty());
        assert_eq!(launches(&f)[0].prompt, "Corrige");
    }

    /// Entrée seule dans l'invite : un saut de ligne, aucun lancement, le dialogue reste.
    #[gpui::test]
    fn enter_inserts_newline(cx: &mut TestAppContext) {
        let mut f = setup(cx);
        let view = opened(&mut f);
        f.cx.simulate_input("une");
        f.cx.simulate_keystrokes("enter");
        f.cx.simulate_input("deux");
        f.frame();
        let typed = view.read_with(f.cx, |v, cx| v.fields.read(cx).prompt_text(cx));
        assert_eq!(typed, "une\ndeux");
        assert!(f.created().is_empty(), "rien de lancé");
        assert!(f.cx.debug_bounds("agent-launch-submit").is_some());
    }

    /// « Accès complet » montre l'avertissement, les autres non ; un agent sans permission au
    /// lancement (omp) n'a pas la section, et part en « Défaut ».
    #[gpui::test]
    fn full_access_warns(cx: &mut TestAppContext) {
        let mut f = setup(cx);
        let view = opened(&mut f);
        f.frame();
        assert!(f.cx.debug_bounds("agent-launch-permission").is_some());
        assert!(f.cx.debug_bounds("agent-launch-full-access").is_none());
        view.update(f.cx, |v, cx| {
            v.choose_permission(v1::Permission::FullAccess, cx)
        });
        f.frame();
        assert!(f.cx.debug_bounds("agent-launch-full-access").is_some());
        view.update(f.cx, |v, cx| {
            v.choose_permission(v1::Permission::AcceptEdits, cx)
        });
        f.frame();
        assert!(f.cx.debug_bounds("agent-launch-full-access").is_none());
        view.update(f.cx, |v, cx| {
            v.choose_permission(v1::Permission::FullAccess, cx);
            v.choose_agent("omp".into(), cx);
        });
        f.frame();
        assert!(f.cx.debug_bounds("agent-launch-permission").is_none());
        assert!(f.cx.debug_bounds("agent-launch-full-access").is_none());
        let launch = view.read_with(f.cx, |v, cx| v.request(cx)).unwrap();
        assert_eq!(launch.permission(), v1::Permission::Default);
        // omp (agent choisi) a un effort au catalogue (`--thinking`) ; un agent sans drapeau d'effort
        // (Aider) n'a pas le champ.
        assert!(f.cx.debug_bounds("agent-launch-effort").is_some());
        assert!(!takes_effort("aider") && takes_effort("codex") && takes_effort("claude"));
    }

    /// Clic sur « Accès complet » : l'avertissement paraît, le lancement part en accès complet ;
    /// Codex choisi par la liste « Agent » au clavier.
    #[gpui::test]
    fn full_access_by_click(cx: &mut TestAppContext) {
        let mut f = setup(cx);
        let view = opened(&mut f);
        f.frame();
        let full =
            f.cx.debug_bounds("agent-launch-permission-2")
                .expect("radio");
        f.cx.simulate_click(full.center(), gpui::Modifiers::none());
        f.frame();
        assert!(f.cx.debug_bounds("agent-launch-full-access").is_some());
        let select = f.cx.debug_bounds("agent-launch-agent").expect("liste");
        f.cx.simulate_click(select.center(), gpui::Modifiers::none());
        f.frame();
        f.cx.simulate_keystrokes("down enter");
        f.frame();
        let agent = view.read_with(f.cx, |v, cx| v.fields.read(cx).agent().to_owned());
        assert_eq!(agent, "codex");
        // Autre agent : sa permission retenue (aucune : « Défaut »).
        assert!(f.cx.debug_bounds("agent-launch-full-access").is_none());
        let full =
            f.cx.debug_bounds("agent-launch-permission-2")
                .expect("radio");
        f.cx.simulate_click(full.center(), gpui::Modifiers::none());
        f.frame();
        let submit = f.cx.debug_bounds("agent-launch-submit").expect("Lancer");
        f.cx.simulate_click(submit.center(), gpui::Modifiers::none());
        f.wait("lancé", |f| !launches(f).is_empty());
        assert_eq!(launches(&f)[0].agent, "codex");
        assert_eq!(launches(&f)[0].permission(), v1::Permission::FullAccess);
    }

    /// Codex lancé en « Modifications acceptées » : retenu dans `settings.json`
    /// (`agents.codex.lastPermission`, les autres clés gardées) ; au dialogue suivant, Codex revient
    /// en « Modifications acceptées », Claude en « Défaut ».
    #[gpui::test]
    fn last_permission_remembered(cx: &mut TestAppContext) {
        let mut f = setup(cx);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(&file, r#"{"agents":{"codex":{"args":["-c","x=1"]}}}"#).unwrap();
        f.cx.update(|_, cx| cx.global_mut::<AppSettings>().path = Some(file.clone()));
        let view = opened(&mut f);
        view.update(f.cx, |v, cx| {
            v.choose_agent("codex".into(), cx);
            v.choose_permission(v1::Permission::AcceptEdits, cx);
        });
        f.cx.simulate_keystrokes(launch_keys());
        f.wait("lancé", |f| !launches(f).is_empty());
        assert_eq!(launches(&f)[0].agent, "codex");
        assert_eq!(launches(&f)[0].permission(), v1::Permission::AcceptEdits);
        let saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(saved["agents"]["codex"]["lastPermission"], "accept-edits");
        assert_eq!(saved["agents"]["codex"]["args"][1], "x=1");
        f.wait("dialogue fermé", |f| {
            f.cx.debug_bounds("agent-launch-submit").is_none()
        });
        let view = opened(&mut f);
        let permission = |agent: &str, f: &mut Fake| {
            view.update(f.cx, |v, cx| {
                v.choose_agent(agent.into(), cx);
                v.permission
            })
        };
        assert_eq!(permission("codex", &mut f), v1::Permission::AcceptEdits);
        assert_eq!(permission("claude", &mut f), v1::Permission::Default);
    }

    /// Invite qui commence par « - » : refusée pour pi (invite en argument, sans `--`), acceptée pour
    /// Claude (`--` devant) et pour l'agent par défaut (le démon tranche).
    #[test]
    fn dash_prompt_refused_without_separator() {
        assert_eq!(
            clean_prompt("-v corrige", "pi"),
            Err("Pour cet agent, l'invite ne peut pas commencer par « - »")
        );
        assert_eq!(
            clean_prompt("-v corrige", "claude").as_deref(),
            Ok("-v corrige")
        );
        assert_eq!(clean_prompt("-v corrige", "").as_deref(), Ok("-v corrige"));
        assert_eq!(
            clean_prompt("corrige -v", "pi").as_deref(),
            Ok("corrige -v")
        );
    }

    /// Ce que le démon refuserait de l'invite est dit dans le dialogue, sans rien envoyer.
    #[gpui::test]
    fn refused_prompt_stays_in_dialog(cx: &mut TestAppContext) {
        let mut f = setup(cx);
        opened(&mut f);
        f.cx.simulate_input("chemin C:\\tmp");
        f.cx.simulate_keystrokes(launch_keys());
        f.frame();
        assert!(f.cx.debug_bounds("agent-launch-error").is_some());
        assert!(f.created().is_empty());
    }
}
