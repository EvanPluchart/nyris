//! Statuts des espaces réglés dans `settings.json` (`workspaces.statuses`, spec §5.11), relus au
//! montage de la coquille et à chaque ouverture du sélecteur « Statut ». Préséance (décision du
//! planificateur) : ce réglage, puis `statuses` de `ui.sidebar`, puis ceux d'Orca, puis les défauts ;
//! elle se joue dans `ProjectsModel::state`.

use gpui::{App, Entity, Window};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::notification::Notification;
use nyris_protocol::v1;
use serde_json::Value;

use super::menu::request;
use super::model::{self, ProjectsModel};
use super::picker::{PickItem, open_picker};
use super::state::{Status, status_color};
use crate::menus::show_toast;
use crate::settings::{Loaded, Settings, SettingsPath};

/// Statuts de `workspaces.statuses` (`[{ "id", "label", "color" }]`) et avertissements. Une entrée
/// est gardée si `id` et `label` ne sont pas vides, `id` pas déjà pris, `color` en `#rrggbb`. Clé
/// absente : `None`, sans rien dire ; rien de gardé : `None`, les défauts.
pub(crate) fn configured(settings: &Settings) -> (Option<Vec<Status>>, Vec<String>) {
    let mut warnings = Vec::new();
    let value = settings
        .root_value("workspaces")
        .and_then(|w| w.get("statuses"));
    let items = match value {
        None | Some(Value::Null) => return (None, warnings),
        Some(Value::Array(items)) => items,
        Some(_) => {
            warnings.push("workspaces.statuses : liste attendue, statuts par défaut".into());
            return (None, warnings);
        }
    };
    let mut kept: Vec<Status> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        match entry(item, &kept) {
            Ok(status) => kept.push(status),
            Err(why) => warnings.push(format!("workspaces.statuses[{i}] ignoré : {why}")),
        }
    }
    if kept.is_empty() {
        warnings.push("workspaces.statuses vide : statuts par défaut".into());
        return (None, warnings);
    }
    (Some(kept), warnings)
}

fn entry(item: &Value, kept: &[Status]) -> Result<Status, &'static str> {
    let text = |key| {
        item.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let id = text("id").ok_or("id manquant")?;
    let label = text("label").ok_or("libellé manquant")?;
    if kept.iter().any(|s| s.id == id) {
        return Err("id en double");
    }
    // `parse_hex` admet aussi `#rgb` et l'alpha : la forme réglée est la seule `#rrggbb`.
    let color = item
        .get("color")
        .and_then(Value::as_str)
        .filter(|c| c.len() == 7 && nyris_ui::contrast::parse_hex(c).is_some())
        .ok_or("couleur #rrggbb attendue")?;
    Ok(Status {
        id: id.into(),
        label: label.into(),
        color: color.into(),
    })
}

/// Relit `settings.json` (sans `SettingsPath`, les tests : rien) et pose ses statuts dans `model`.
/// Fichier absent : plus de réglage ; invalide : les statuts d'avant restent (le toast des réglages
/// le dit). Avertissements : leur toast à eux, seulement s'ils ont changé (C16).
pub(crate) fn load(model: &Entity<ProjectsModel>, cx: &mut App) {
    let Some(path) = cx.try_global::<SettingsPath>().map(|p| p.0.clone()) else {
        return;
    };
    let settings = match crate::settings::load(&path) {
        Loaded::Ok(settings) => settings,
        Loaded::Missing => Settings::default(),
        Loaded::Invalid(_) => return,
    };
    let (statuses, warnings) = configured(&settings);
    let shown = model.update(cx, |m, cx| {
        m.set_statuses(statuses, cx);
        m.status_warnings(warnings)
    });
    if let Some(warnings) = shown {
        struct StatusToast;
        show_toast(
            Notification::warning(warnings.join("\n"))
                .title("settings.json : statuts")
                .autohide(false)
                .id::<StatusToast>(),
            cx,
        );
    }
}

/// Choix du sélecteur : un par statut, pastille à sa couleur ; `current` coché, inconnu (ou vide) :
/// le premier, là où la barre range l'espace.
pub(crate) fn items(statuses: &[Status], current: &str, light: bool) -> Vec<PickItem> {
    let at = statuses.iter().position(|s| s.id == current).unwrap_or(0);
    statuses
        .iter()
        .enumerate()
        .map(|(i, s)| PickItem {
            id: s.id.clone(),
            label: s.label.clone(),
            detail: String::new(),
            checked: i == at,
            color: Some(status_color(&s.color, light).to_owned()),
        })
        .collect()
}

/// Statut `to` choisi pour l'espace `id` dont le statut est `current` : la mise à jour, rien si
/// c'est déjà lui (vide ou inconnu, le premier choix le rend explicite).
fn status_pick(id: &str, current: &str, to: &str) -> Option<v1::WorkspaceUpdate> {
    (current != to).then(|| v1::WorkspaceUpdate {
        workspace_id: id.to_owned(),
        status: Some(to.to_owned()),
        ..Default::default()
    })
}

/// Sélecteur « Statut » de l'espace `ws`, statuts relus ; le choix part au démon (connexion lue
/// au choix).
pub(crate) fn open(
    model: &Entity<ProjectsModel>,
    ws: &v1::Workspace,
    window: &mut Window,
    cx: &mut App,
) {
    load(model, cx);
    let light = !cx.theme().mode.is_dark();
    let items = items(&model.read(cx).state().statuses, &ws.status, light);
    let (model, workspace_id, current) = (model.clone(), ws.id.clone(), ws.status.clone());
    open_picker(window, cx, "Statut", items, move |status, _, cx| {
        let Some(conn) = model.read(cx).conn() else {
            return crate::terminal::view::offline_hint(cx);
        };
        if !model::supported(&conn) {
            return model::unavailable(cx);
        }
        let Some(update) = status_pick(&workspace_id, &current, status) else {
            return;
        };
        request(
            cx,
            async move { conn.workspace_update(update).await },
            |_| {},
        );
    });
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// Le statut déjà posé choisi : rien d'envoyé ; un autre, ou un premier : la mise à jour.
    #[test]
    fn picking_current_status_sends_nothing() {
        assert_eq!(status_pick("w", "in-review", "in-review"), None);
        let update = status_pick("w", "in-review", "done").unwrap();
        assert_eq!(
            (update.workspace_id.as_str(), update.status.as_deref()),
            ("w", Some("done"))
        );
        assert!(
            status_pick("w", "", "todo").is_some(),
            "premier statut explicite"
        );
    }

    fn settings(value: Value) -> Settings {
        let mut s = Settings::default();
        s.set_root_value("workspaces", value);
        s
    }

    fn status(id: &str, label: &str, color: &str) -> Status {
        Status {
            id: id.into(),
            label: label.into(),
            color: color.into(),
        }
    }

    #[test]
    fn settings_statuses_parsed() {
        let s = settings(json!({"statuses": [
            {"id": "doing", "label": "Doing", "color": "#112233"},
            {"id": "done", "label": "Done", "color": "#AABBCC"},
        ]}));
        assert_eq!(
            configured(&s),
            (
                Some(vec![
                    status("doing", "Doing", "#112233"),
                    status("done", "Done", "#AABBCC")
                ]),
                vec![]
            )
        );
    }

    #[test]
    fn invalid_entries_dropped_with_warning() {
        let s = settings(json!({"statuses": [
            {"id": "a", "label": "A", "color": "#112233"},
            {"id": "a", "label": "Autre", "color": "#112233"},
            {"id": "b", "label": "B", "color": "red"},
            {"id": "c", "label": " ", "color": "#112233"},
        ]}));
        let (kept, warnings) = configured(&s);
        assert_eq!(kept, Some(vec![status("a", "A", "#112233")]));
        assert_eq!(
            warnings,
            [
                "workspaces.statuses[1] ignoré : id en double",
                "workspaces.statuses[2] ignoré : couleur #rrggbb attendue",
                "workspaces.statuses[3] ignoré : libellé manquant",
            ]
        );
    }

    #[test]
    fn empty_list_keeps_defaults() {
        let (kept, warnings) = configured(&settings(json!({"statuses": []})));
        assert_eq!(kept, None);
        assert_eq!(warnings, ["workspaces.statuses vide : statuts par défaut"]);
    }

    /// Pas une liste : un avertissement, les défauts.
    #[test]
    fn not_a_list_keeps_defaults() {
        let (kept, warnings) = configured(&settings(json!({"statuses": {"id": "x"}})));
        assert_eq!(kept, None);
        assert_eq!(
            warnings,
            ["workspaces.statuses : liste attendue, statuts par défaut"]
        );
    }

    /// Ni `workspaces`, ni `statuses` dedans (d'autres clés, si) : rien à dire.
    #[test]
    fn absent_key_is_silent() {
        assert_eq!(configured(&Settings::default()), (None, vec![]));
        let other = settings(json!({"delete_branch": true}));
        assert_eq!(configured(&other), (None, vec![]));
    }

    /// Statut inconnu (retiré du réglage) ou vide : le premier coché, comme la barre le range (C16).
    #[test]
    fn unknown_status_checks_first() {
        let list = [
            status("doing", "Doing", "#112233"),
            status("done", "Done", "#445566"),
        ];
        let checked = |current: &str| -> Vec<bool> {
            items(&list, current, false)
                .iter()
                .map(|i| i.checked)
                .collect()
        };
        assert_eq!(checked("done"), [false, true]);
        assert_eq!(checked("in-review"), [true, false]);
        assert_eq!(checked(""), [true, false]);
        let first = &items(&list, "done", false)[0];
        assert_eq!(
            (first.label.as_str(), first.color.as_deref()),
            ("Doing", Some("#112233"))
        );
    }

    /// Mêmes avertissements à chaque ouverture : un seul toast ; ils changent : un autre ; partis
    /// puis revenus : remontrés (C16).
    #[test]
    fn same_warnings_not_repeated() {
        let mut m = ProjectsModel::new();
        let w = |s: &str| vec![s.to_owned()];
        assert_eq!(m.status_warnings(w("a")), Some(w("a")));
        assert_eq!(m.status_warnings(w("a")), None);
        assert_eq!(m.status_warnings(w("b")), Some(w("b")));
        assert_eq!(m.status_warnings(vec![]), None);
        assert_eq!(m.status_warnings(w("b")), Some(w("b")));
    }
}
