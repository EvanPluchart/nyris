//! Section « Agents » des réglages (J6b, spec §5.2, §5.5, §5.6) : catalogue (installés d'abord ;
//! « Activé » → `agents.disabled`, « Par défaut » → `agents.default`), « Redétecter », intégrations de
//! Claude et Codex (interrupteur, états en texte), surcharges `agents.<id>.command` et `.args`, et
//! `agents.setupStartup`. Les réglages passent par `save_settings` (fichier relu juste avant, clés
//! inconnues gardées) ; le démon les relit à chaque catalogue et à chaque lancement.
//!
//! Lue seulement montrée (`show`) : à l'ouverture de la section, à chaque connexion et, pour les
//! intégrations, à chaque `AgentIntegrationsChanged`. La section n'existe qu'avec un démon qui sait les
//! agents (`agent.v1`, voir `SettingsView::select`) ; sans lui, la page n'envoie rien.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, Render, Role, SharedString,
    Subscription, Task, Window, div, prelude::*,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use nyris_protocol::v1;
use nyris_runtime::client::Connection;
use serde_json::Value;

use crate::daemon_link::{Link, LinkEvent};
use crate::menus::{AppSettings, save_settings};
use crate::settings::Settings;
use crate::sidebar::{call, error_text};

/// Choix de `agents.setupStartup` : valeur écrite, libellé.
const SETUP_STARTUP: [(&str, &str); 2] = [
    ("start-immediately", "Lancer aussitôt"),
    ("wait-for-setup", "Attendre le setup"),
];

/// Détails du démon que l'état en texte dit déjà (« à approuver : ouvrez Codex », « Windows : J14 »).
const SAID_BY_STATE: [&str; 2] = [
    "Ouvrez Codex : il proposera d'approuver les hooks de Nyris",
    "Hooks sous Windows : J14",
];

/// Un état d'intégration en texte ; `None` : sans objet pour cet agent (non montré). `path` : fichier
/// de réglages de l'intégration.
pub(crate) fn state_text(state: v1::IntegrationState, path: &str) -> Option<String> {
    use v1::IntegrationState as S;
    Some(match state {
        S::Unspecified => return None,
        S::Posed => "posés".into(),
        S::Absent => "absents".into(),
        S::Unreadable => format!("illisible : {path}"),
        S::NeedsApproval => "à approuver : ouvrez Codex".into(),
        S::Unsupported => "Windows : J14".into(),
    })
}

/// Lignes d'état d'une intégration : « Hooks : posés », « Ligne d'état : … » (Claude), « Fonction du
/// shell : … » (Codex).
pub(crate) fn state_lines(item: &v1::AgentIntegration) -> Vec<String> {
    [
        ("Hooks", item.hooks()),
        ("Ligne d'état", item.statusline()),
        ("Fonction du shell", item.shell_function()),
    ]
    .into_iter()
    .filter_map(|(label, state)| Some(format!("{label} : {}", state_text(state, &item.path)?)))
    .collect()
}

/// Le `detail` du démon sans ce que les états disent déjà ; `None` s'il n'ajoute rien.
pub(crate) fn extra_detail(item: &v1::AgentIntegration) -> Option<String> {
    let parts: Vec<&str> = item
        .detail
        .split(" ; ")
        .map(str::trim)
        .filter(|p| !p.is_empty() && !SAID_BY_STATE.contains(p))
        .collect();
    (!parts.is_empty()).then(|| parts.join(" ; "))
}

/// Mots d'une surcharge telle qu'écrite (chaîne coupée aux espaces, ou tableau de chaînes).
fn written_words(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::String(s)) => s.split_whitespace().map(str::to_owned).collect(),
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|i| i.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

/// Nom montré de l'agent `id` (catalogue de `nyris-runtime`), sinon l'identifiant.
fn agent_name(id: &str) -> String {
    nyris_runtime::agents::find(id).map_or_else(|| id.to_owned(), |d| d.name.to_owned())
}

/// Champs « Commande » et « Arguments » de l'agent en cours de modification.
struct Overrides {
    agent: String,
    command: Entity<InputState>,
    args: Entity<InputState>,
    _subs: Vec<Subscription>,
}

pub(crate) struct AgentsPage {
    conn: Option<Arc<Connection>>,
    catalog: Option<v1::AgentCatalog>,
    integrations: Vec<v1::AgentIntegration>,
    detecting: bool,
    /// Relecture demandée pendant une détection forcée : faite à sa fin (un réglage écrit entre-temps).
    reread: bool,
    /// Dernier refus du démon ou échec d'écriture, en français ; effacé au succès suivant.
    error: Option<String>,
    editing: Option<Overrides>,
    /// Lecture ou détection du catalogue en vol ; la remplacer l'annule.
    catalog_read: Task<()>,
    integrations_read: Task<()>,
    /// `AgentIntegrationSet` en vol, par agent, avec son numéro (retiré à sa réponse, sauf remplacé).
    sets: HashMap<String, (u64, Task<()>)>,
    set_seq: u64,
    /// Section affichée : la page se relit à la connexion et aux événements seulement alors.
    visible: bool,
    _link: Option<Subscription>,
}

impl AgentsPage {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let link = Link::global(cx);
        let conn = link.as_ref().and_then(|l| l.read(cx).connection());
        let sub = link.map(|link| {
            cx.subscribe(&link, |page, link, e: &LinkEvent, cx| match e {
                LinkEvent::Connected { .. } => {
                    let conn = link.read(cx).connection();
                    page.connect(conn, cx);
                }
                LinkEvent::Disconnected => page.connect(None, cx),
                LinkEvent::Event(event) => page.on_event(event, cx),
            })
        });
        Self {
            conn,
            catalog: None,
            integrations: Vec::new(),
            detecting: false,
            reread: false,
            error: None,
            editing: None,
            catalog_read: Task::ready(()),
            integrations_read: Task::ready(()),
            sets: HashMap::new(),
            set_seq: 0,
            visible: false,
            _link: sub,
        }
    }

    /// Nouvelle connexion (ou plus aucune) : tout s'efface, et se relit si la section est montrée.
    pub(crate) fn connect(&mut self, conn: Option<Arc<Connection>>, cx: &mut Context<Self>) {
        self.conn = conn;
        self.catalog = None;
        self.integrations.clear();
        self.sets.clear();
        self.detecting = false;
        self.reread = false;
        self.error = None;
        if self.visible {
            self.reload(cx);
        }
        cx.notify();
    }

    /// La section s'affiche : relue, ou détection forcée (« Agents : redétecter »), qui relit aussi
    /// les intégrations — une seule lecture de chaque.
    pub(crate) fn show(&mut self, redetect: bool, cx: &mut Context<Self>) {
        self.visible = true;
        match redetect {
            true => self.redetect(cx),
            false => self.reload(cx),
        }
    }

    /// Une autre section s'affiche : plus aucune lecture jusqu'au prochain `show`.
    pub(crate) fn hide(&mut self) {
        self.visible = false;
    }

    /// Événement du démon : `AgentIntegrationsChanged` fait relire les intégrations (section montrée).
    pub(crate) fn on_event(&mut self, event: &v1::Event, cx: &mut Context<Self>) {
        if let Some(v1::event::Kind::AgentIntegrationsChanged(_)) = event.kind
            && self.visible
        {
            self.read_integrations(cx);
        }
    }

    /// La connexion, si elle sait les agents (`agent.v1`).
    fn usable(&self) -> Option<Arc<Connection>> {
        self.conn
            .clone()
            .filter(|c| c.supports(nyris_protocol::CAP_AGENT))
    }

    /// Relit catalogue et intégrations (ouverture de la section, connexion).
    fn reload(&mut self, cx: &mut Context<Self>) {
        self.read_catalog(false, cx);
        self.read_integrations(cx);
        cx.notify();
    }

    /// « Redétecter » : détection forcée, puis intégrations relues (le démon les vérifie à chaque
    /// détection).
    pub(crate) fn redetect(&mut self, cx: &mut Context<Self>) {
        self.read_catalog(true, cx);
    }

    fn read_catalog(&mut self, force: bool, cx: &mut Context<Self>) {
        // Une détection forcée en vol rend déjà le catalogue à jour : une simple relecture ne la
        // remplace pas (elle l'annulerait).
        if !force && self.detecting {
            self.reread = true;
            return;
        }
        let Some(conn) = self.usable() else {
            return;
        };
        self.detecting = force;
        let read = call(cx, async move {
            match force {
                true => conn.agent_detect(true).await,
                false => conn.agent_catalog().await,
            }
        });
        self.catalog_read = cx.spawn(async move |this, cx| {
            let got = read.await;
            this.update(cx, |page, cx| {
                page.detecting = false;
                if std::mem::take(&mut page.reread) {
                    // Hors de cette tâche-ci, que la relecture remplace.
                    cx.spawn(async move |this, cx| {
                        this.update(cx, |page, cx| page.read_catalog(false, cx))
                            .ok();
                    })
                    .detach();
                }
                match got {
                    Ok(catalog) => {
                        page.catalog = Some(catalog);
                        if force {
                            page.error = None;
                            page.read_integrations(cx);
                            refresh_app_catalog(cx);
                        }
                    }
                    Err(e) => page.error = Some(error_text(&e)),
                }
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    fn read_integrations(&mut self, cx: &mut Context<Self>) {
        let Some(conn) = self.usable() else {
            return;
        };
        let read = call(cx, async move { conn.agent_integrations().await });
        self.integrations_read = cx.spawn(async move |this, cx| {
            let got = read.await;
            this.update(cx, |page, cx| {
                match got {
                    Ok(items) => page.integrations = items,
                    Err(e) => page.error = Some(error_text(&e)),
                }
                cx.notify();
            })
            .ok();
        });
    }

    /// L'interrupteur « Intégration » de `agent` : `AgentIntegrationSet` (compte du système) ; la
    /// réponse remplace les états, un refus est dit en texte et les états sont relus.
    fn set_integration(&mut self, agent: String, enabled: bool, cx: &mut Context<Self>) {
        let Some(conn) = self.usable() else {
            return;
        };
        if let Some(item) = self.integrations.iter_mut().find(|i| i.agent == agent) {
            item.enabled = enabled;
        }
        let asked = agent.clone();
        let set = call(cx, async move {
            conn.agent_integration_set(&asked, "", enabled).await
        });
        self.set_seq += 1;
        let seq = self.set_seq;
        let done = agent.clone();
        let task = cx.spawn(async move |this, cx| {
            let got = set.await;
            this.update(cx, |page, cx| {
                if page.sets.get(&done).is_some_and(|(n, _)| *n == seq) {
                    page.sets.remove(&done);
                }
                match got {
                    Ok(items) => {
                        page.integrations = items;
                        page.error = None;
                    }
                    Err(e) => {
                        page.error = Some(error_text(&e));
                        page.read_integrations(cx);
                    }
                }
                cx.notify();
            })
            .ok();
        });
        self.sets.insert(agent, (seq, task));
        cx.notify();
    }

    /// Écrit `edit` dans `settings.json` (relu juste avant) puis en mémoire ; un échec est dit en
    /// texte. Rend `true` si c'est écrit.
    fn write(&mut self, edit: impl Fn(&mut Settings), cx: &mut Context<Self>) -> bool {
        let path = cx.try_global::<AppSettings>().and_then(|s| s.path.clone());
        let saved = match path {
            Some(path) => save_settings(&path, &edit),
            None => {
                Err("settings.json est invalide ou introuvable : rien n'est enregistré.".into())
            }
        };
        match saved {
            Ok(()) => {
                edit(&mut cx.global_mut::<AppSettings>().settings);
                self.error = None;
                cx.notify();
                true
            }
            Err(message) => {
                tracing::error!("{message}");
                self.error = Some(message);
                cx.notify();
                false
            }
        }
    }

    /// Réglage d'agents écrit : le catalogue de la page et celui des menus sont relus.
    fn written(&mut self, cx: &mut Context<Self>) {
        self.read_catalog(false, cx);
        refresh_app_catalog(cx);
    }

    /// « Activé » de `id` : `agents.disabled` reçoit la liste entière des agents désactivés.
    fn set_enabled(&mut self, id: &str, enabled: bool, cx: &mut Context<Self>) {
        let Some(catalog) = &self.catalog else {
            return;
        };
        let disabled: Vec<Value> = catalog
            .agents
            .iter()
            .filter(|a| if a.id == id { !enabled } else { !a.enabled })
            .map(|a| Value::from(a.id.clone()))
            .collect();
        let edit = |s: &mut Settings| {
            s.set_agent_value(None, "disabled", Some(Value::Array(disabled.clone())))
        };
        if self.write(edit, cx) {
            if let Some(a) = self
                .catalog
                .as_mut()
                .and_then(|c| c.agents.iter_mut().find(|a| a.id == id))
            {
                a.enabled = enabled;
            }
            self.written(cx);
        }
    }

    /// « Par défaut » : `agents.default`.
    fn set_default(&mut self, id: &str, cx: &mut Context<Self>) {
        let edit = |s: &mut Settings| s.set_agent_value(None, "default", Some(Value::from(id)));
        if self.write(edit, cx) {
            if let Some(c) = self.catalog.as_mut() {
                c.default_agent = id.to_owned();
            }
            self.written(cx);
        }
    }

    /// `agents.setupStartup`.
    fn set_setup_startup(&mut self, value: &'static str, cx: &mut Context<Self>) {
        self.write(
            |s| s.set_agent_value(None, "setupStartup", Some(Value::from(value))),
            cx,
        );
    }

    /// Ouvre (ou ferme, si c'est déjà lui) l'édition des surcharges de `id`, champs remplis de ce
    /// qu'écrit `settings.json`.
    fn toggle_overrides(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.take().is_some_and(|e| e.agent == id) {
            cx.notify();
            return;
        }
        let written = |key: &str, cx: &App| {
            cx.try_global::<AppSettings>()
                .map(|s| written_words(s.settings.agent_value(Some(id), key)).join(" "))
                .unwrap_or_default()
        };
        let command_text = written("command", cx);
        let args_text = written("args", cx);
        // Texte grisé : la commande effective que le démon lancerait (surcharges comprises).
        let launch = self
            .catalog
            .as_ref()
            .and_then(|c| c.agents.iter().find(|a| a.id == id))
            .map(|a| a.command.clone())
            .unwrap_or_default();
        let command = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(launch)
                .default_value(command_text)
        });
        let args = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Aucun")
                .default_value(args_text)
        });
        let agent = id.to_owned();
        let on = |key: &'static str| {
            let agent = agent.clone();
            move |page: &mut Self,
                  state: &Entity<InputState>,
                  e: &InputEvent,
                  _: &mut Window,
                  cx: &mut Context<Self>| {
                if matches!(e, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    let text = state.read(cx).value().to_string();
                    page.save_override(&agent, key, &text, cx);
                }
            }
        };
        let subs = vec![
            cx.subscribe_in(&command, window, on("command")),
            cx.subscribe_in(&args, window, on("args")),
        ];
        command.update(cx, |c, cx| c.focus(window, cx));
        self.editing = Some(Overrides {
            agent,
            command,
            args,
            _subs: subs,
        });
        cx.notify();
    }

    /// `agents.<id>.<key>` (`command` ou `args`) : mots séparés par des espaces, écrits en tableau ;
    /// champ vide : clé retirée. Rien d'écrit si les mots ne changent pas.
    fn save_override(&mut self, id: &str, key: &str, text: &str, cx: &mut Context<Self>) {
        let words: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
        let current = cx
            .try_global::<AppSettings>()
            .map(|s| s.settings.agent_value(Some(id), key).cloned());
        let unchanged = match &current {
            Some(v) => written_words(v.as_ref()) == words && (v.is_some() || words.is_empty()),
            None => false,
        };
        if unchanged {
            return;
        }
        let value = (!words.is_empty()).then(|| Value::from(words.clone()));
        if self.write(|s| s.set_agent_value(Some(id), key, value.clone()), cx) {
            self.written(cx);
        }
    }

    fn integrations_el(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let items: Vec<_> = self
            .integrations
            .iter()
            .map(|item| {
                let agent = item.agent.clone();
                let name = agent_name(&agent);
                let unsupported = item.hooks() == v1::IntegrationState::Unsupported;
                let lines = state_lines(item);
                let detail = extra_detail(item);
                let toggled = agent.clone();
                v_flex()
                    .gap_1()
                    .child(div().text_sm().child(name.clone()))
                    .child(
                        div()
                            .debug_selector({
                                let agent = agent.clone();
                                move || format!("agents-integration-{agent}")
                            })
                            .child(
                                Switch::new(SharedString::from(format!("integration-{agent}")))
                                    .label("Intégration")
                                    .accessibility_label(format!("Intégration de {name}"))
                                    .checked(item.enabled)
                                    .disabled(unsupported)
                                    .on_click(cx.listener(move |page, on: &bool, _, cx| {
                                        page.set_integration(toggled.clone(), *on, cx)
                                    })),
                            ),
                    )
                    .child(
                        v_flex()
                            .id(SharedString::from(format!("integration-states-{agent}")))
                            .role(Role::List)
                            .aria_label(format!("États de l'intégration de {name}"))
                            .children(lines.into_iter().enumerate().map(|(i, line)| {
                                div()
                                    .id(SharedString::from(format!("integration-{agent}-{i}")))
                                    .role(Role::ListItem)
                                    .aria_label(line.clone())
                                    .text_sm()
                                    .child(line)
                            })),
                    )
                    .children(detail.map(|d| {
                        div()
                            .debug_selector({
                                let agent = agent.clone();
                                move || format!("agents-detail-{agent}")
                            })
                            .text_sm()
                            .text_color(muted)
                            .child(d)
                    }))
            })
            .collect();
        v_flex()
            .gap_3()
            .child(div().text_base().child("Intégrations"))
            .children(items)
    }

    fn catalog_el(&self, catalog: &v1::AgentCatalog, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let mut agents: Vec<&v1::AgentInfo> = catalog.agents.iter().collect();
        // Installés d'abord, ordre du catalogue gardé.
        agents.sort_by_key(|a| !a.installed);
        let editing = self.editing.as_ref().map(|e| e.agent.clone());
        let rows = agents.into_iter().map(|a| {
            let id = a.id.clone();
            let is_default = a.id == catalog.default_agent;
            let mut said = vec![a.name.clone()];
            said.push(
                if a.installed {
                    "installé"
                } else {
                    "non installé"
                }
                .into(),
            );
            said.push(if a.enabled { "activé" } else { "désactivé" }.into());
            if is_default {
                said.push("par défaut".into());
            }
            let enabled_id = id.clone();
            let default_id = id.clone();
            let edit_id = id.clone();
            let overrides = self
                .editing
                .as_ref()
                .filter(|e| e.agent == a.id)
                .map(|e| overrides_el(&e.command, &e.args, &a.name, muted));
            v_flex()
                .id(SharedString::from(format!("agent-row-{id}")))
                .role(Role::ListItem)
                .aria_label(said.join(", "))
                .py_1()
                .gap_1()
                .child(
                    h_flex()
                        .gap_3()
                        .child(
                            div().w_48().min_w_0().text_sm().child(a.name.clone()).when(
                                !a.installed,
                                |d| {
                                    d.child(div().text_xs().text_color(muted).child("non installé"))
                                },
                            ),
                        )
                        .child(
                            Checkbox::new(SharedString::from(format!("agent-enabled-{id}")))
                                .label("Activé")
                                .accessibility_label(format!("{} activé", a.name))
                                .checked(a.enabled)
                                .on_click(cx.listener(move |page, on: &bool, _, cx| {
                                    page.set_enabled(&enabled_id, *on, cx)
                                })),
                        )
                        .child(
                            Radio::new(SharedString::from(format!("agent-default-{id}")))
                                .label("Par défaut")
                                .accessibility_label(format!("{} par défaut", a.name))
                                .checked(is_default)
                                .disabled(!a.installed || !a.enabled)
                                .on_click(cx.listener(move |page, _: &bool, _, cx| {
                                    page.set_default(&default_id, cx)
                                })),
                        )
                        .child(
                            Button::new(SharedString::from(format!("agent-overrides-{id}")))
                                .label("Commande…")
                                .accessibility_label(format!("Commande et arguments de {}", a.name))
                                .ghost()
                                .aria_expanded(editing.as_deref() == Some(a.id.as_str()))
                                .on_click(cx.listener(move |page, _, window, cx| {
                                    page.toggle_overrides(&edit_id, window, cx)
                                })),
                        ),
                )
                .children(overrides)
        });
        v_flex()
            .gap_2()
            .child(
                h_flex()
                    .gap_3()
                    .child(div().text_base().child("Catalogue"))
                    .child(
                        Button::new("agents-redetect")
                            .label(if self.detecting {
                                "Détection…"
                            } else {
                                "Redétecter"
                            })
                            .disabled(self.detecting)
                            .on_click(cx.listener(|page, _, _, cx| page.redetect(cx))),
                    ),
            )
            .child(
                v_flex()
                    .id("agents-catalog")
                    .debug_selector(|| "agents-catalog".into())
                    .role(Role::List)
                    .aria_label("Agents du catalogue")
                    .children(rows),
            )
            .into_any_element()
    }

    fn setup_startup_el(&self, cx: &mut Context<Self>) -> impl IntoElement {
        // Absent de `settings.json` : aucun choix coché (l'import d'Orca, lu par le démon, peut valoir
        // l'un ou l'autre).
        let chosen = cx
            .try_global::<AppSettings>()
            .and_then(|s| s.settings.agent_value(None, "setupStartup"))
            .and_then(Value::as_str)
            .and_then(|v| SETUP_STARTUP.iter().position(|(key, _)| *key == v));
        let this = cx.entity().downgrade();
        v_flex()
            .gap_2()
            .child(
                div()
                    .text_base()
                    .child("Agent d'un nouvel espace avec setup"),
            )
            .child(
                RadioGroup::vertical("agents-setup-startup")
                    .children(SETUP_STARTUP.map(|(_, label)| {
                        Radio::new(label)
                            .label(label)
                            .accessibility_label(format!("Agent d'un nouvel espace : {label}"))
                    }))
                    .selected_index(chosen)
                    .on_click(move |ix, _, cx| {
                        this.update(cx, |page, cx| {
                            page.set_setup_startup(SETUP_STARTUP[*ix].0, cx)
                        })
                        .ok();
                    }),
            )
    }
}

/// Champs des surcharges d'un agent.
fn overrides_el(
    command: &Entity<InputState>,
    args: &Entity<InputState>,
    name: &str,
    muted: gpui::Hsla,
) -> impl IntoElement {
    let label = |text: &'static str| div().text_sm().text_color(muted).child(text);
    v_flex()
        .debug_selector(|| "agents-overrides".into())
        .pl_4()
        .gap_1()
        .child(label("Commande"))
        .child(Input::new(command).aria_label(format!("Commande de {name}")))
        .child(label("Arguments"))
        .child(Input::new(args).aria_label(format!("Arguments de {name}")))
        .child(
            div()
                .text_xs()
                .text_color(muted)
                .child("Mots séparés par des espaces ; vide : commande par défaut. Entrée ou sortie du champ : enregistré."),
        )
}

/// Le catalogue des menus (▾ du « + », dialogues) relu après un changement.
fn refresh_app_catalog(cx: &mut App) {
    if let Some(catalog) = crate::agents::Catalog::global(cx) {
        catalog.update(cx, |m, cx| m.refresh(cx));
    }
}

impl Render for AgentsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = v_flex()
            .id("agents-page")
            .size_full()
            .overflow_y_scroll()
            .p_6()
            .gap_4()
            .child(div().text_lg().child("Agents"));
        // Sans démon qui sait les agents, la fenêtre quitte la section (`SettingsView::select`) :
        // rien d'autre que le titre le temps d'une image.
        if self.usable().is_none() {
            return page;
        }
        let error = self.error.clone().map(|e| {
            div()
                .id("agents-error")
                .role(Role::Status)
                .aria_label(e.clone())
                .text_sm()
                .text_color(cx.theme().danger)
                .child(e)
        });
        let catalog = self.catalog.clone();
        page.children(error)
            .child(self.integrations_el(cx))
            .children(catalog.map(|c| self.catalog_el(&c, cx)))
            .child(self.setup_startup_el(cx))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use gpui::{TestAppContext, VisualTestContext};
    use gpui_kit::component::Root;
    use nyris_protocol::v1::request::Method;
    use nyris_protocol::v1::response;
    use nyris_runtime::Paths;
    use nyris_ui::ThemeChoice;

    use super::*;
    use crate::test_support::{a11y_role, a11y_tree, fake_daemon_answering};

    fn integration(
        agent: &str,
        hooks: v1::IntegrationState,
        second: v1::IntegrationState,
        detail: &str,
    ) -> v1::AgentIntegration {
        let mut item = v1::AgentIntegration {
            agent: agent.into(),
            enabled: true,
            path: format!("/h/.{agent}/settings.json"),
            detail: detail.into(),
            ..Default::default()
        };
        item.set_hooks(hooks);
        if agent == "claude" {
            item.set_statusline(second);
        } else {
            item.set_shell_function(second);
        }
        item
    }

    struct Fixture<'a> {
        cx: &'a mut VisualTestContext,
        page: Entity<AgentsPage>,
        sets: Arc<Mutex<Vec<v1::AgentIntegrationSet>>>,
        /// Requêtes d'agents reçues par le faux démon, dans l'ordre : `catalog`, `detect`,
        /// `integrations`, `set`.
        requests: Arc<Mutex<Vec<&'static str>>>,
        /// Intégrations que rend le faux démon, modifiables en cours de test.
        items: Arc<Mutex<Vec<v1::AgentIntegration>>>,
        _dir: tempfile::TempDir,
    }

    impl Fixture<'_> {
        fn frame(&mut self) {
            self.cx.update(|window, _| window.refresh());
            self.cx.run_until_parked();
        }

        /// Attend `cond`, E/S réelles.
        fn wait(&mut self, what: &str, mut cond: impl FnMut(&mut Self) -> bool) {
            let deadline = Instant::now() + Duration::from_secs(20);
            loop {
                self.frame();
                if cond(self) {
                    return;
                }
                assert!(Instant::now() < deadline, "jamais : {what}");
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }

    /// La page sur un faux démon aux capacités `caps`, dont les intégrations valent `items` ;
    /// `settings.json` (s'il est donné) écrit avant.
    fn setup<'a>(
        cx: &'a mut TestAppContext,
        caps: &[&str],
        items: Vec<v1::AgentIntegration>,
        settings: Option<&str>,
    ) -> Fixture<'a> {
        cx.executor().allow_parking();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        if let Some(text) = settings {
            std::fs::write(&file, text).unwrap();
        }
        cx.update(|cx| {
            crate::gpui_tokio::init(cx);
            nyris_ui::init(cx, ThemeChoice::System, &dir.path().join("themes"));
            let loaded = match crate::settings::load(&file) {
                crate::settings::Loaded::Ok(s) => s,
                _ => Settings::default(),
            };
            cx.set_global(AppSettings {
                settings: loaded,
                path: Some(file),
            });
        });
        let paths = Paths::from_home(dir.path().join("home")).unwrap();
        let sets = Arc::new(Mutex::new(Vec::new()));
        let seen = sets.clone();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let log = requests.clone();
        let items = Arc::new(Mutex::new(items));
        let served = items.clone();
        let answer = move |method: Option<&Method>| {
            let name = match method {
                Some(Method::AgentCatalogGet(_)) => "catalog",
                Some(Method::AgentDetect(d)) if d.force => "detect",
                Some(Method::AgentDetect(_)) => "detect(sans force)",
                Some(Method::AgentIntegrationGet(_)) => "integrations",
                Some(Method::AgentIntegrationSet(_)) => "set",
                _ => "",
            };
            if !name.is_empty() {
                log.lock().unwrap().push(name);
            }
            let items = served.lock().unwrap().clone();
            match method {
                Some(Method::AgentCatalogGet(_) | Method::AgentDetect(_)) => {
                    response::Result::AgentReply(v1::AgentReply {
                        kind: Some(v1::agent_reply::Kind::Catalog(
                            crate::agents::tests::catalog(),
                        )),
                    })
                }
                Some(Method::AgentIntegrationGet(_)) => {
                    response::Result::AgentIntegrations(v1::AgentIntegrations {
                        items: items.clone(),
                    })
                }
                Some(Method::AgentIntegrationSet(set)) => {
                    seen.lock().unwrap().push(set.clone());
                    let mut items = items.clone();
                    for i in items.iter_mut().filter(|i| i.agent == set.agent) {
                        i.enabled = set.enabled;
                    }
                    response::Result::AgentIntegrations(v1::AgentIntegrations { items })
                }
                _ => response::Result::Ok(v1::Empty {}),
            }
        };
        let conn = cx
            .update(|cx| crate::gpui_tokio::Tokio::handle(cx))
            .block_on(fake_daemon_answering(paths, caps, answer));
        let conn = Arc::new(conn);
        let mut page = None;
        let (_, vcx) = cx.add_window_view(|window, cx| {
            let view = cx.new(AgentsPage::new);
            page = Some(view.clone());
            Root::new(view, window, cx)
        });
        let page = page.unwrap();
        page.update(vcx, |p, cx| {
            p.connect(Some(conn), cx);
            p.show(false, cx);
        });
        Fixture {
            cx: vcx,
            page,
            sets,
            requests,
            items,
            _dir: dir,
        }
    }

    const CAPS: [&str; 2] = ["mux.v1", nyris_protocol::CAP_AGENT];

    fn both_posed() -> Vec<v1::AgentIntegration> {
        use v1::IntegrationState as S;
        vec![
            integration("claude", S::Posed, S::Posed, ""),
            integration("codex", S::Posed, S::Posed, ""),
        ]
    }

    /// L'interrupteur « Intégration » de Codex, cliqué : un `AgentIntegrationSet` (Codex, compte du
    /// système, coupé) ; la réponse du démon remplace les états montrés.
    #[gpui::test]
    fn integration_switch_sends_set(cx: &mut TestAppContext) {
        let mut f = setup(cx, &CAPS, both_posed(), None);
        f.wait("intégrations montrées", |f| {
            f.cx.debug_bounds("agents-integration-codex").is_some()
        });
        let switch = f.cx.debug_bounds("agents-integration-codex").unwrap();
        f.cx.simulate_click(switch.center(), gpui::Modifiers::none());
        f.wait("interrupteur envoyé", |f| {
            !f.sets.lock().unwrap().is_empty()
        });
        assert_eq!(
            *f.sets.lock().unwrap(),
            [v1::AgentIntegrationSet {
                agent: "codex".into(),
                account_id: String::new(),
                enabled: false,
            }]
        );
        f.wait("réponse appliquée", |f| {
            f.page.read_with(f.cx, |p, _| {
                p.integrations
                    .iter()
                    .any(|i| i.agent == "codex" && !i.enabled)
                    && p.integrations
                        .iter()
                        .any(|i| i.agent == "claude" && i.enabled)
            })
        });
    }

    /// Chaque état en texte exact ; la page lit les lignes de chaque intégration (Claude : hooks et
    /// ligne d'état ; Codex : hooks et fonction du shell) ; le détail du démon n'est montré que s'il
    /// ajoute quelque chose.
    #[gpui::test]
    fn states_rendered_as_text(cx: &mut TestAppContext) {
        use v1::IntegrationState as S;
        let path = "/h/.claude/settings.json";
        assert_eq!(state_text(S::Posed, path).as_deref(), Some("posés"));
        assert_eq!(state_text(S::Absent, path).as_deref(), Some("absents"));
        assert_eq!(
            state_text(S::Unreadable, path).as_deref(),
            Some("illisible : /h/.claude/settings.json")
        );
        assert_eq!(
            state_text(S::NeedsApproval, path).as_deref(),
            Some("à approuver : ouvrez Codex")
        );
        assert_eq!(
            state_text(S::Unsupported, path).as_deref(),
            Some("Windows : J14")
        );
        assert_eq!(state_text(S::Unspecified, path), None);

        let items = vec![
            integration(
                "claude",
                S::Absent,
                S::Unreadable,
                "Réglages illisibles, jamais réécrits : /h/.claude/settings.json (EOF)",
            ),
            integration(
                "codex",
                S::NeedsApproval,
                S::Unsupported,
                "Ouvrez Codex : il proposera d'approuver les hooks de Nyris ; Hooks sous Windows : J14",
            ),
        ];
        assert_eq!(
            state_lines(&items[0]),
            [
                "Hooks : absents",
                "Ligne d'état : illisible : /h/.claude/settings.json"
            ]
        );
        assert_eq!(
            state_lines(&items[1]),
            [
                "Hooks : à approuver : ouvrez Codex",
                "Fonction du shell : Windows : J14"
            ]
        );
        assert_eq!(extra_detail(&items[1]), None);

        let mut f = setup(cx, &CAPS, items, None);
        f.wait("intégrations montrées", |f| {
            f.cx.debug_bounds("agents-integration-codex").is_some()
        });
        f.cx.simulate_accessibility_activation();
        f.frame();
        f.frame();
        let (nodes, _) = a11y_tree(f.cx);
        let mut said: Vec<String> = a11y_role(&nodes, "ListItem")
            .into_iter()
            .filter_map(|a| a["label"].as_str().map(str::to_owned))
            .filter(|l| l.contains(" : "))
            .collect();
        said.sort();
        assert_eq!(
            said,
            [
                "Fonction du shell : Windows : J14",
                "Hooks : absents",
                "Hooks : à approuver : ouvrez Codex",
                "Ligne d'état : illisible : /h/.claude/settings.json",
            ]
        );
        assert!(f.cx.debug_bounds("agents-detail-claude").is_some());
        assert!(f.cx.debug_bounds("agents-detail-codex").is_none());
    }

    /// Commande et arguments de Codex : Entrée dans « Commande » écrit `agents.codex.command` en
    /// mots ; « Arguments » vidé retire `agents.codex.args` ; les autres clés restent.
    #[gpui::test]
    fn override_saved_to_settings(cx: &mut TestAppContext) {
        let before = r#"{"theme":"dark","agents":{"codex":{"args":"-c x=1","lastPermission":"accept-edits"},"default":"claude"},"autre":1}"#;
        let mut f = setup(cx, &CAPS, both_posed(), Some(before));
        f.wait("catalogue montré", |f| {
            f.cx.debug_bounds("agents-catalog").is_some()
        });
        f.page.update_in(f.cx, |p, window, cx| {
            p.toggle_overrides("codex", window, cx)
        });
        f.frame();
        assert!(f.cx.debug_bounds("agents-overrides").is_some());
        let args = f.page.read_with(f.cx, |p, cx| {
            p.editing
                .as_ref()
                .unwrap()
                .args
                .read(cx)
                .value()
                .to_string()
        });
        assert_eq!(args, "-c x=1", "valeur écrite montrée");
        // Le focus est dans « Commande ».
        f.cx.simulate_input("/opt/codex  --profile x");
        f.cx.simulate_keystrokes("enter");
        f.frame();
        let file =
            f.cx.update(|_, cx| cx.global::<AppSettings>().path.clone().unwrap());
        let read =
            || -> Value { serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap() };
        let saved = read();
        assert_eq!(
            saved["agents"]["codex"]["command"],
            serde_json::json!(["/opt/codex", "--profile", "x"])
        );
        assert_eq!(saved["agents"]["codex"]["lastPermission"], "accept-edits");
        assert_eq!(saved["agents"]["default"], "claude");
        assert_eq!(saved["autre"], 1);
        assert_eq!(saved["theme"], "dark");

        let args = f
            .page
            .read_with(f.cx, |p, _| p.editing.as_ref().unwrap().args.clone());
        f.page.update_in(f.cx, |_, window, cx| {
            args.update(cx, |a, cx| {
                a.set_value("  ", window, cx);
                a.focus(window, cx);
            })
        });
        f.cx.simulate_keystrokes("enter");
        f.frame();
        let saved = read();
        assert!(saved["agents"]["codex"].get("args").is_none(), "{saved}");
        assert_eq!(saved["agents"]["codex"]["lastPermission"], "accept-edits");
        // En mémoire aussi.
        let memory = f.cx.update(|_, cx| {
            cx.global::<AppSettings>()
                .settings
                .agent_value(Some("codex"), "command")
                .cloned()
        });
        assert_eq!(
            memory,
            Some(serde_json::json!(["/opt/codex", "--profile", "x"]))
        );
    }

    /// « Activé » écrit la liste entière de `agents.disabled` ; « Par défaut » `agents.default` ;
    /// « Attendre le setup » `agents.setupStartup`.
    #[gpui::test]
    fn catalog_choices_saved(cx: &mut TestAppContext) {
        let mut f = setup(cx, &CAPS, both_posed(), Some(r#"{"autre":true}"#));
        f.wait("catalogue montré", |f| {
            f.cx.debug_bounds("agents-catalog").is_some()
        });
        f.page.update(f.cx, |p, cx| {
            p.set_enabled("codex", false, cx);
            p.set_default("omp", cx);
            p.set_setup_startup("wait-for-setup", cx);
        });
        let file =
            f.cx.update(|_, cx| cx.global::<AppSettings>().path.clone().unwrap());
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(
            saved["agents"]["disabled"],
            serde_json::json!(["codex", "aider"])
        );
        assert_eq!(saved["agents"]["default"], "omp");
        assert_eq!(saved["agents"]["setupStartup"], "wait-for-setup");
        assert_eq!(saved["autre"], true);
    }

    /// `AgentIntegrationsChanged` (par `on_event`) : les intégrations sont relues et montrées.
    #[gpui::test]
    fn integrations_reread_on_event(cx: &mut TestAppContext) {
        use v1::IntegrationState as S;
        let mut f = setup(cx, &CAPS, both_posed(), None);
        f.wait("intégrations montrées", |f| {
            f.page.read_with(f.cx, |p, _| p.integrations.len() == 2)
        });
        let before = f.requests.lock().unwrap().len();
        f.items.lock().unwrap()[0].set_hooks(S::Absent);
        let event = v1::Event {
            kind: Some(v1::event::Kind::AgentIntegrationsChanged(
                v1::AgentIntegrationsChanged {},
            )),
        };
        f.page.update(f.cx, |p, cx| p.on_event(&event, cx));
        f.wait("intégrations relues", |f| {
            f.page
                .read_with(f.cx, |p, _| p.integrations[0].hooks() == S::Absent)
        });
        assert_eq!(f.requests.lock().unwrap()[before..], ["integrations"]);
    }

    /// « Redétecter » : `AgentDetect { force: true }`, puis les intégrations relues ; une écriture
    /// pendant la détection ne l'annule pas (relecture du catalogue faite ensuite).
    #[gpui::test]
    fn redetect_detects_then_rereads_integrations(cx: &mut TestAppContext) {
        let mut f = setup(cx, &CAPS, both_posed(), Some("{}"));
        f.wait("catalogue montré", |f| {
            f.cx.debug_bounds("agents-catalog").is_some()
        });
        f.requests.lock().unwrap().clear();
        // Dans la même mise à jour : la réponse ne peut pas arriver entre les deux.
        f.page.update(f.cx, |p, cx| {
            p.redetect(cx);
            assert!(p.detecting);
            p.set_setup_startup("wait-for-setup", cx);
            p.set_default("codex", cx);
            assert!(p.detecting, "détection gardée");
        });
        f.wait("détection et relectures", |f| {
            f.requests.lock().unwrap().len() >= 3
        });
        f.frame();
        // Les deux relectures partent ensemble après la détection, dans un ordre quelconque.
        let mut got = f.requests.lock().unwrap().clone();
        got[1..].sort();
        assert_eq!(got, ["detect", "catalog", "integrations"]);
        assert!(!f.page.read_with(f.cx, |p, _| p.detecting));
    }

    /// Démon sans `agent.v1` : aucune requête d'agents, même montrée, rien que le titre.
    #[gpui::test]
    fn old_daemon_sends_nothing(cx: &mut TestAppContext) {
        let mut f = setup(cx, &["mux.v1"], both_posed(), None);
        f.page.update(f.cx, |p, cx| p.show(true, cx));
        f.frame();
        assert!(f.requests.lock().unwrap().is_empty(), "requêtes d'agents");
        assert!(f.cx.debug_bounds("agents-catalog").is_none());
        assert!(f.cx.debug_bounds("agents-integration-claude").is_none());
    }

    /// Pas de lecture en double : cachée, une connexion ou `AgentIntegrationsChanged` ne lit rien ;
    /// montrée avec « Agents : redétecter », une détection et une lecture des intégrations, sans
    /// relecture du catalogue.
    #[gpui::test]
    fn no_duplicate_reads(cx: &mut TestAppContext) {
        let mut f = setup(cx, &CAPS, both_posed(), None);
        f.wait("lu", |f| f.requests.lock().unwrap().len() == 2);
        let conn = f.page.read_with(f.cx, |p, _| p.conn.clone());
        let changed = v1::Event {
            kind: Some(v1::event::Kind::AgentIntegrationsChanged(
                v1::AgentIntegrationsChanged {},
            )),
        };
        f.requests.lock().unwrap().clear();
        f.page.update(f.cx, |p, cx| {
            p.hide();
            p.connect(conn, cx);
            p.on_event(&changed, cx);
        });
        f.frame();
        assert!(f.requests.lock().unwrap().is_empty(), "cachée : rien");
        f.page.update(f.cx, |p, cx| p.show(true, cx));
        f.wait("détection et intégrations", |f| {
            f.requests.lock().unwrap().len() >= 2
        });
        f.frame();
        assert_eq!(*f.requests.lock().unwrap(), ["detect", "integrations"]);
    }
}
