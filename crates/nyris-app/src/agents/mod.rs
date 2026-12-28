//! Lancer un agent depuis l'app (J6b, spec §5.6) : ⌘⌥T, menu ▾ du « + » de la barre d'onglets
//! (`menu`) et dialogue « Nouvel agent… » (`launch_dialog`). L'app ne construit jamais de ligne de
//! commande : elle envoie `TerminalCreate.agent` (`AgentLaunch`) et le démon fait le reste.
//!
//! Tout exige la capacité `agent.v1` : sans elle, commandes masquées de la palette, ⌘⌥T sans effet,
//! menu sans section d'agents (`supported`).

pub(crate) mod launch_dialog;
pub(crate) mod menu;

use std::sync::Arc;

use gpui::{App, AppContext as _, Context, Entity, Global, Task};
use nyris_protocol::v1;
use nyris_runtime::client::{ClientError, Connection};

use crate::commands::CommandInfo;
use crate::daemon_link::Link;
use crate::gpui_tokio::Tokio;
use crate::terminal::header::BannerAction;

/// Catégorie de la palette des commandes d'agents.
pub(crate) const CATEGORY: &str = "Agents";

/// Le démon connecté sait lancer des agents (`agent.v1`).
pub(crate) fn supported(cx: &App) -> bool {
    Link::global(cx)
        .and_then(|l| l.read(cx).connection())
        .is_some_and(|c| c.supports(nyris_protocol::CAP_AGENT))
}

/// La palette montre `command` : toute commande, sauf celles des agents sans `agent.v1`.
pub(crate) fn shown_in_palette(command: &CommandInfo, cx: &App) -> bool {
    command.category != CATEGORY || supported(cx)
}

/// Les agents qu'on peut lancer : installés et activés, dans l'ordre du catalogue.
pub(crate) fn launchable(catalog: &v1::AgentCatalog) -> impl Iterator<Item = &v1::AgentInfo> {
    catalog.agents.iter().filter(|a| a.installed && a.enabled)
}

/// Refus d'un lancement d'agent en français, sous le titre « Agent non lancé » : le démon écrit déjà
/// les siens (`invalid_argument` : « invite de plus de 4 000 caractères », « modèle invalide »…),
/// montrés sur une ligne, majuscule en tête ; les autres codes passent par `error_text`. `agent` :
/// l'agent demandé ; vide (l'agent par défaut) et refusé `agent_not_installed` : aucun agent n'est
/// installé et activé.
pub(crate) fn launch_error_text(e: &ClientError, agent: &str) -> String {
    match e {
        ClientError::Daemon(d) if d.code == "agent_not_installed" && agent.trim().is_empty() => {
            NO_AGENT_TEXT.into()
        }
        ClientError::Daemon(d) if d.code == "invalid_argument" && !d.message.is_empty() => {
            let text = crate::terminal::hyperlink::display(&d.message);
            let mut chars = text.chars();
            chars
                .next()
                .map(|c| c.to_uppercase().chain(chars).collect())
                .unwrap_or_default()
        }
        e => crate::sidebar::error_text(e),
    }
}

/// Aucun agent à lancer (champ « Agent » vide, refus `agent_not_installed` sans agent demandé).
pub(crate) const NO_AGENT_TEXT: &str = "Aucun agent installé et activé : Réglages > Agents";

/// Refus d'un bouton du bandeau d'agent : `not_found` selon l'action (`not_found` vise sinon un
/// dossier) — « Lancer quand même » : rien n'attend (le démon répond ainsi aussi pour un terminal
/// inconnu) ; « Réessayer » : aucune session ouverte (message du démon `aucune session ouverte…`) ou
/// terminal inconnu ; « Fermer » : terminal inconnu. `busy` et `resume_invalid` passent par
/// `error_text`.
pub(crate) fn banner_error_text(e: &ClientError, action: BannerAction) -> String {
    match e {
        ClientError::Daemon(d) if d.code == "not_found" => match action {
            BannerAction::LaunchNow => "Aucun agent en attente".into(),
            BannerAction::Retry if d.message.starts_with("aucune session") => {
                "Aucune session à reprendre".into()
            }
            BannerAction::Retry | BannerAction::Dismiss => "Terminal introuvable".into(),
        },
        e => crate::sidebar::error_text(e),
    }
}

/// Catalogue des agents de l'app, relu à la connexion (démon avec `agent.v1`) et à chaque ouverture
/// du menu ▾ ; vide hors ligne ou sans `agent.v1`. Une relecture à la fois.
pub(crate) struct Catalog {
    conn: Option<Arc<Connection>>,
    catalog: Option<v1::AgentCatalog>,
    reading: Option<Task<()>>,
}

struct CatalogHandle(Entity<Catalog>);

impl Global for CatalogHandle {}

impl Catalog {
    /// Le modèle de l'app, créé au premier appel.
    pub(crate) fn install(cx: &mut App) -> Entity<Catalog> {
        if let Some(catalog) = Self::global(cx) {
            return catalog;
        }
        let catalog = cx.new(|_| Catalog {
            conn: None,
            catalog: None,
            reading: None,
        });
        cx.set_global(CatalogHandle(catalog.clone()));
        catalog
    }

    /// Le modèle de l'app ; `None` avant `install` (tests sans liaison).
    pub(crate) fn global(cx: &App) -> Option<Entity<Catalog>> {
        cx.try_global::<CatalogHandle>().map(|h| h.0.clone())
    }

    /// Dernier catalogue lu ; `None` sans `agent.v1`, hors ligne, ou pas encore lu.
    pub(crate) fn get(&self) -> Option<&v1::AgentCatalog> {
        self.catalog.as_ref()
    }

    /// Nouvelle connexion : relue si elle annonce `agent.v1`, sinon tout s'efface.
    pub(crate) fn connected(&mut self, conn: Arc<Connection>, cx: &mut Context<Self>) {
        self.disconnected(cx);
        if conn.supports(nyris_protocol::CAP_AGENT) {
            self.conn = Some(conn);
            self.refresh(cx);
        }
    }

    /// Connexion perdue : plus d'agents proposés.
    pub(crate) fn disconnected(&mut self, cx: &mut Context<Self>) {
        self.conn = None;
        self.reading = None;
        if self.catalog.take().is_some() {
            cx.notify();
        }
    }

    /// Relecture du catalogue (`AgentCatalogGet`, sans redétecter) ; une déjà en vol suffit.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(conn) = self.conn.clone() else {
            return;
        };
        if self.reading.is_some() {
            return;
        }
        let read = {
            let conn = conn.clone();
            Tokio::spawn(cx, async move { conn.agent_catalog().await })
        };
        self.reading = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |me, cx| {
                // Connexion remplacée entre-temps : sa réponse ne vaut plus.
                if !me.conn.as_ref().is_some_and(|c| Arc::ptr_eq(c, &conn)) {
                    return;
                }
                me.reading = None;
                match read {
                    Ok(Ok(catalog)) => {
                        if me.catalog.as_ref() != Some(&catalog) {
                            me.catalog = Some(catalog);
                            cx.notify();
                        }
                    }
                    Ok(Err(e)) => tracing::warn!("catalogue des agents : {e}"),
                    Err(e) => tracing::warn!("catalogue des agents : {e}"),
                }
            })
            .ok();
        }));
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use nyris_protocol::v1;

    use super::*;

    fn info(id: &str, name: &str, installed: bool, enabled: bool) -> v1::AgentInfo {
        v1::AgentInfo {
            id: id.into(),
            name: name.into(),
            installed,
            enabled,
            command: id.into(),
        }
    }

    /// Catalogue des tests : Claude et Codex installés et activés, omp installé et activé (sans
    /// permission au lancement), Aider installé mais désactivé, Gemini absent ; Claude par défaut.
    pub(crate) fn catalog() -> v1::AgentCatalog {
        v1::AgentCatalog {
            agents: vec![
                info("claude", "Claude", true, true),
                info("codex", "Codex", true, true),
                info("aider", "Aider", true, false),
                info("gemini", "Gemini", false, true),
                info("omp", "omp", true, true),
            ],
            default_agent: "claude".into(),
            detected_at: 1,
        }
    }

    #[test]
    fn launchable_is_installed_and_enabled() {
        let catalog = catalog();
        let ids: Vec<&str> = launchable(&catalog).map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["claude", "codex", "omp"]);
    }

    #[test]
    fn launch_errors_are_french() {
        let refused = |code: &str, message: &str| {
            ClientError::Daemon(v1::Error {
                code: code.into(),
                message: message.into(),
            })
        };
        assert_eq!(
            launch_error_text(&refused("invalid_argument", "modèle invalide"), "claude"),
            "Modèle invalide"
        );
        assert_eq!(
            launch_error_text(
                &refused("agent_not_installed", "Claude n'est pas installé"),
                "claude"
            ),
            "Cet agent n'est pas installé"
        );
        assert_eq!(
            launch_error_text(&refused("agent_not_installed", "aucun agent installé"), ""),
            "Aucun agent installé et activé : Réglages > Agents"
        );
        use BannerAction::{Dismiss, LaunchNow, Retry};
        let not_found = |m: &str| refused("not_found", m);
        assert_eq!(
            banner_error_text(&not_found("terminal t inconnu"), Dismiss),
            "Terminal introuvable"
        );
        assert_eq!(
            banner_error_text(&not_found("terminal t inconnu"), Retry),
            "Terminal introuvable"
        );
        assert_eq!(
            banner_error_text(&not_found("aucune session ouverte dans t"), Retry),
            "Aucune session à reprendre"
        );
        assert_eq!(
            banner_error_text(&not_found("aucun agent en attente dans t"), LaunchNow),
            "Aucun agent en attente"
        );
        assert_eq!(
            banner_error_text(&refused("busy", "reprise déjà en cours"), Retry),
            "Terminal occupé : réessayez"
        );
        assert_eq!(
            banner_error_text(&refused("resume_invalid", "x"), Retry),
            "Session non reprise : identifiant ou dossier invalide"
        );
    }
}
